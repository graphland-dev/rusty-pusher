//! The drivers backed by AWS services.

use crate::{
    app_manager::By,
    config::AwsOptions,
    namespace::to_json,
    server::Server,
    util::value_to_string,
    webhooks::Job,
};
use anyhow::{Context, Result, bail, ensure};
use aws_config::{BehaviorVersion, Region, SdkConfig};
use aws_sdk_dynamodb::types::AttributeValue;
use aws_sdk_lambda::types::InvocationType;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, sync::Arc, time::Duration};

/// Credentials come from the standard AWS chain unless `client_options` contains its own.
async fn sdk(region: &str, endpoint: Option<&str>, client_options: &Value) -> SdkConfig {
    let option = |name: &str| value_to_string(&client_options[name]);
    let region = option("region").unwrap_or_else(|| region.to_owned());
    let mut loader = aws_config::defaults(BehaviorVersion::latest()).region(Region::new(region));
    if let Some(endpoint) = option("endpoint").or(endpoint.map(str::to_owned)) {
        loader = loader.endpoint_url(endpoint);
    }
    let credentials = &client_options["credentials"];
    let key = |name: &str| option(name).or_else(|| value_to_string(&credentials[name]));
    if let (Some(id), Some(secret)) = (key("accessKeyId"), key("secretAccessKey")) {
        let credentials = aws_sdk_dynamodb::config::Credentials::new(id, secret, key("sessionToken"), None, "rustypusher");
        loader = loader.credentials_provider(credentials);
    }
    loader.load().await
}

pub struct AppTable {
    client: aws_sdk_dynamodb::Client,
    table: String,
}

impl AppTable {
    pub async fn connect(o: &AwsOptions) -> Self {
        let config = sdk(&o.dynamodb_region, o.dynamodb_endpoint.as_deref(), &Value::Null).await;
        Self { client: aws_sdk_dynamodb::Client::new(&config), table: o.dynamodb_table.clone() }
    }

    pub async fn find(&self, by: By, value: &str) -> Result<Option<Value>> {
        let value = AttributeValue::S(value.to_owned());
        let item = match by {
            By::Id => self.client.get_item().table_name(&self.table).key("AppId", value).send().await?.item,
            By::Key => {
                let query = self
                    .client
                    .query()
                    .table_name(&self.table)
                    .index_name("AppKeyIndex")
                    .scan_index_forward(false)
                    .limit(1)
                    .key_condition_expression("AppKey = :app_key")
                    .expression_attribute_values(":app_key", value);
                query.send().await?.items.unwrap_or_default().into_iter().next()
            }
        };
        Ok(item.map(item_to_json))
    }
}

fn item_to_json(item: HashMap<String, AttributeValue>) -> Value {
    Value::Object(item.into_iter().map(|(name, value)| (name, attribute_to_json(value))).collect::<Map<_, _>>())
}

fn attribute_to_json(value: AttributeValue) -> Value {
    match value {
        AttributeValue::S(text) => text.into(),
        AttributeValue::N(number) => serde_json::from_str(&number).unwrap_or(Value::Null),
        AttributeValue::Bool(b) => b.into(),
        // The documented schema stores booleans as binary text, such as `true`.
        AttributeValue::B(blob) => String::from_utf8_lossy(blob.as_ref()).into_owned().into(),
        AttributeValue::L(items) => items.into_iter().map(attribute_to_json).collect(),
        AttributeValue::M(map) => item_to_json(map),
        AttributeValue::Ss(items) => items.into(),
        _ => Value::Null,
    }
}

pub struct JobQueue {
    client: aws_sdk_sqs::Client,
    url: String,
    batch_size: i32,
    wait_seconds: i32,
}

impl JobQueue {
    pub async fn connect(o: &AwsOptions) -> Result<Self> {
        ensure!(!o.sqs_queue_url.is_empty(), "the SQS queue needs `queue.sqs.queueUrl`");
        let config = sdk(&o.sqs_region, o.sqs_endpoint.as_deref(), &o.sqs_client_options).await;
        Ok(Self {
            client: aws_sdk_sqs::Client::new(&config),
            url: o.sqs_queue_url.clone(),
            batch_size: o.sqs_batch_size,
            wait_seconds: o.sqs_wait_seconds,
        })
    }

    pub fn push(&self, job: Job) {
        let body = to_json(&job);
        let mut request = self.client.send_message().queue_url(&self.url);
        if self.url.ends_with(".fifo") {
            request = request
                .message_deduplication_id(hex::encode(Sha256::digest(&body)))
                .message_group_id(format!("{}_webhooks", job.app_id));
        }
        let request = request.message_body(body);
        tokio::spawn(async move {
            if let Err(error) = request.send().await {
                tracing::error!("cannot queue a webhook in SQS: {:#}", anyhow::Error::from(error));
            }
        });
    }

    pub fn work(&self, server: &Arc<Server>) {
        let (client, url, server) = (self.client.clone(), self.url.clone(), Arc::downgrade(server));
        let (batch_size, wait_seconds) = (self.batch_size, self.wait_seconds);
        tokio::spawn(async move {
            loop {
                let request = client
                    .receive_message()
                    .queue_url(&url)
                    .max_number_of_messages(batch_size)
                    .wait_time_seconds(wait_seconds);
                let messages = match request.send().await {
                    Ok(reply) => reply.messages.unwrap_or_default(),
                    Err(error) => {
                        tracing::error!("cannot read from SQS: {:#}", anyhow::Error::from(error));
                        tokio::time::sleep(Duration::from_secs(5)).await;
                        continue;
                    }
                };
                let Some(server) = server.upgrade() else { return };
                if messages.is_empty() && wait_seconds == 0 {
                    // Without long polling, an empty queue answers immediately.
                    tokio::time::sleep(Duration::from_millis(250)).await;
                }
                let (client, url, server) = (&client, &url, &server);
                let deliveries = messages.into_iter().map(|message| async move {
                    match message.body.as_deref().and_then(|body| serde_json::from_str::<Job>(body).ok()) {
                        Some(job) => server.webhooks.process(server, &job).await,
                        None => tracing::warn!("dropping an unreadable webhook job"),
                    }
                    let delete = client.delete_message().queue_url(url).set_receipt_handle(message.receipt_handle);
                    if let Err(error) = delete.send().await {
                        tracing::error!("cannot delete a message from SQS: {:#}", anyhow::Error::from(error));
                    }
                });
                futures_util::future::join_all(deliveries).await;
            }
        });
    }
}

pub async fn invoke_lambda(
    function: &str,
    is_async: bool,
    region: &str,
    client_options: &Value,
    event: String,
) -> Result<()> {
    let client = aws_sdk_lambda::Client::new(&sdk(region, None, client_options).await);
    let kind = if is_async { InvocationType::Event } else { InvocationType::RequestResponse };
    let reply = client
        .invoke()
        .function_name(function)
        .invocation_type(kind)
        .payload(event.into_bytes().into())
        .send()
        .await
        .context("cannot invoke the Lambda function")?;
    if let Some(error) = reply.function_error {
        bail!("the Lambda function failed: {error}");
    }
    Ok(())
}
