//! Looks up apps by id (REST API) or key (WebSockets) in the configured store.

use crate::{
    app::App,
    cache::Cache,
    config::{AppDefaults, AppDriver, Options, SqlOptions, StoreDriver},
};
use anyhow::{Context, Result, bail};
use dashmap::DashMap;
use serde_json::{Map, Value};
use sqlx::{
    AssertSqlSafe, Column, Row, TypeInfo, ValueRef,
    mysql::{MySqlConnectOptions, MySqlPool, MySqlPoolOptions, MySqlRow},
    postgres::{PgConnectOptions, PgPool, PgPoolOptions},
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum By {
    Id,
    Key,
}

impl By {
    fn column(self) -> &'static str {
        match self {
            Self::Id => "id",
            Self::Key => "key",
        }
    }
    fn matches(self, app: &App, value: &str) -> bool {
        match self {
            Self::Id => app.id == value,
            Self::Key => app.key == value,
        }
    }
}

enum Store {
    Array(Vec<Arc<App>>),
    Mysql { pool: MySqlPool, table: String },
    Postgres { pool: PgPool, table: String },
    #[cfg(feature = "aws")]
    Dynamodb(crate::aws::AppTable),
}

/// Cached apps, with the time they expire at.
type AppCache = DashMap<(By, String), (Arc<App>, Option<Instant>)>;

pub struct AppManager {
    store: Store,
    defaults: AppDefaults,
    /// `None` when caching is disabled; the TTL is in seconds and zero or less never expires.
    cache_ttl: Option<i64>,
    /// Used instead of the shared cache when that is in memory, sparing the JSON round trip.
    local: Option<AppCache>,
}

impl AppManager {
    pub async fn connect(o: &Options) -> Result<Self> {
        let store = match o.app_driver {
            AppDriver::Array => {
                let apps: Vec<_> = o
                    .apps
                    .iter()
                    .filter_map(|v| App::from_value(v, &o.app_defaults).map(Arc::new))
                    .collect();
                if apps.len() != o.apps.len() {
                    bail!("every app in `appManager.array.apps` needs an `id`, a `key` and a `secret`");
                }
                Store::Array(apps)
            }
            AppDriver::Mysql => Store::Mysql { pool: mysql(&o.sql).await?, table: quote(&o.sql.table, '`') },
            AppDriver::Postgres => Store::Postgres { pool: postgres(&o.sql).await?, table: quote(&o.sql.table, '"') },
            #[cfg(feature = "aws")]
            AppDriver::Dynamodb => Store::Dynamodb(crate::aws::AppTable::connect(&o.aws).await),
            #[cfg(not(feature = "aws"))]
            AppDriver::Dynamodb => bail!("this build does not include the `aws` feature needed for DynamoDB"),
        };
        // Apps from the configuration are in memory already.
        let cached = o.app_cache_enabled && o.app_driver != AppDriver::Array;
        Ok(Self {
            store,
            defaults: o.app_defaults.clone(),
            cache_ttl: cached.then_some(o.app_cache_ttl),
            local: (cached && o.cache == StoreDriver::Memory).then(DashMap::new),
        })
    }

    pub fn configured(&self) -> impl Iterator<Item = &Arc<App>> {
        let apps: &[_] = if let Store::Array(apps) = &self.store { apps } else { &[] };
        apps.iter()
    }

    pub async fn find(&self, by: By, value: &str, cache: &Cache) -> Result<Option<Arc<App>>> {
        let Some(ttl) = self.cache_ttl else { return self.load(by, value).await };

        if let Some(local) = &self.local {
            let key = (by, value.to_owned());
            if let Some(entry) = local.get(&key).filter(|e| e.1.is_none_or(|at| at > Instant::now())) {
                return Ok(Some(entry.0.clone()));
            }
            let app = self.load(by, value).await?;
            if let Some(app) = &app {
                let expires = (ttl > 0).then(|| Instant::now() + Duration::from_secs(ttl as u64));
                local.insert(key, (app.clone(), expires));
            }
            return Ok(app);
        }

        let cache_key = format!("app:{value}");
        if let Some(text) = cache.get(&cache_key).await
            && let Some(app) = serde_json::from_str(&text).ok().and_then(|v| App::from_value(&v, &self.defaults))
            // Ids and keys share one key space in the original's cache; never mix them up.
            && by.matches(&app, value)
        {
            return Ok(Some(Arc::new(app)));
        }
        let app = self.load(by, value).await?;
        if let Some(app) = &app {
            cache.set(&cache_key, app.to_json(), ttl).await;
        }
        Ok(app)
    }

    async fn load(&self, by: By, value: &str) -> Result<Option<Arc<App>>> {
        let column = by.column();
        let record = match &self.store {
            Store::Array(apps) => return Ok(apps.iter().find(|app| by.matches(app, value)).cloned()),
            Store::Mysql { pool, table } => {
                let sql = format!("SELECT * FROM {table} WHERE `{column}` = ? LIMIT 1");
                let row = sqlx::query(AssertSqlSafe(sql)).bind(value).fetch_optional(pool).await?;
                row.map(|row| mysql_row(&row)).transpose()?
            }
            Store::Postgres { pool, table } => {
                // The cast also supports integer and uuid columns, and still uses a varchar index.
                let sql = format!("SELECT row_to_json(t)::text FROM {table} t WHERE t.\"{column}\"::text = $1 LIMIT 1");
                let row: Option<String> = sqlx::query_scalar(AssertSqlSafe(sql)).bind(value).fetch_optional(pool).await?;
                row.map(|text| serde_json::from_str(&text)).transpose()?
            }
            #[cfg(feature = "aws")]
            Store::Dynamodb(table) => table.find(by, value).await?,
        };
        let Some(record) = record else { return Ok(None) };
        let app = App::from_value(&record, &self.defaults);
        if app.is_none() {
            tracing::error!("the app with {column} `{value}` has no id, key or secret; ignoring it");
        }
        Ok(app.map(Arc::new))
    }
}

/// Quote a possibly schema-qualified identifier.
fn quote(name: &str, q: char) -> String {
    let parts: Vec<_> = name.split('.').map(|p| format!("{q}{}{q}", p.replace(q, &format!("{q}{q}")))).collect();
    parts.join(".")
}

async fn mysql(o: &SqlOptions) -> Result<MySqlPool> {
    let options = MySqlConnectOptions::new()
        .host(&o.host)
        .port(o.port)
        .username(&o.user)
        .password(&o.password)
        .database(&o.database);
    MySqlPoolOptions::new()
        .min_connections(o.pool_min)
        .max_connections(o.pool_max)
        .acquire_timeout(Duration::from_secs(10))
        .connect_with(options)
        .await
        .with_context(|| format!("cannot connect to MySQL at {}:{}", o.host, o.port))
}

async fn postgres(o: &SqlOptions) -> Result<PgPool> {
    let options = PgConnectOptions::new_without_pgpass()
        .host(&o.host)
        .port(o.port)
        .username(&o.user)
        .password(&o.password)
        .database(&o.database);
    PgPoolOptions::new()
        .min_connections(o.pool_min)
        .max_connections(o.pool_max)
        .acquire_timeout(Duration::from_secs(10))
        .connect_with(options)
        .await
        .with_context(|| format!("cannot connect to Postgres at {}:{}", o.host, o.port))
}

/// MySQL cannot serialize a row of unknown columns to JSON itself, so map the types an app can use.
fn mysql_row(row: &MySqlRow) -> Result<Value> {
    let mut record = Map::new();
    for column in row.columns() {
        let i = column.ordinal();
        let raw = row.try_get_raw(i)?;
        let value = if raw.is_null() {
            Value::Null
        } else {
            match raw.type_info().name() {
                "BOOLEAN" | "TINYINT" | "SMALLINT" | "MEDIUMINT" | "INT" | "BIGINT" => {
                    row.try_get_unchecked::<i64, _>(i)?.into()
                }
                "TINYINT UNSIGNED" | "SMALLINT UNSIGNED" | "MEDIUMINT UNSIGNED" | "INT UNSIGNED" | "BIGINT UNSIGNED" => {
                    row.try_get_unchecked::<u64, _>(i)?.into()
                }
                "FLOAT" => row.try_get_unchecked::<f32, _>(i)?.into(),
                "DOUBLE" => row.try_get_unchecked::<f64, _>(i)?.into(),
                "DECIMAL" | "CHAR" | "VARCHAR" | "TINYTEXT" | "TEXT" | "MEDIUMTEXT" | "LONGTEXT" | "ENUM" | "JSON"
                | "BINARY" | "VARBINARY" | "TINYBLOB" | "BLOB" | "MEDIUMBLOB" | "LONGBLOB" => {
                    match String::from_utf8(row.try_get_unchecked::<Vec<u8>, _>(i)?) {
                        Ok(text) => text.into(),
                        Err(_) => continue,
                    }
                }
                _ => continue, // Timestamps and the like are not part of an app.
            }
        };
        record.insert(column.name().to_owned(), value);
    }
    Ok(Value::Object(record))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_identifiers() {
        assert_eq!(quote("apps", '"'), "\"apps\"");
        assert_eq!(quote("public.apps", '"'), "\"public\".\"apps\"");
        assert_eq!(quote("a`; DROP", '`'), "`a``; DROP`");
    }
}
