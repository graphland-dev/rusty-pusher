//! Shared state, listeners and the shutdown sequence.

use crate::{
    app::App,
    app_manager::{AppManager, By},
    cache::Cache,
    cluster::Cluster,
    config::Options,
    debugger::Debugger,
    http,
    limiter::Limiter,
    metrics::Metrics,
    namespace::{self, Namespace},
    webhooks::Webhooks,
};
use ahash::RandomState;
use anyhow::{Context, Result};
use dashmap::DashMap;
use hyper::{server::conn::http1, service::service_fn};
use hyper_util::rt::{TokioIo, TokioTimer};
use std::{
    collections::BTreeSet,
    net::SocketAddr,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering::{Relaxed, SeqCst}},
    },
    time::Duration,
};
use tokio::net::{TcpListener, TcpSocket, TcpStream, lookup_host};
use tokio_rustls::{
    TlsAcceptor,
    rustls::{
        self,
        pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject},
    },
};

pub struct Server {
    pub options: Options,
    pub cache: Cache,
    pub limiter: Limiter,
    pub cluster: Option<Arc<Cluster>>,
    pub webhooks: Webhooks,
    pub metrics: Arc<Metrics>,
    pub cors: http::Cors,
    pub debugger: Option<Debugger>,
    apps: AppManager,
    namespaces: DashMap<String, Arc<Namespace>, RandomState>,
    closing: AtomicBool,
    last_key: AtomicU64,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Listener {
    Api,
    Metrics,
}

impl Server {
    /// Connect to every configured service, then start serving.
    pub async fn start(options: Options) -> Result<Arc<Self>> {
        let metrics = Arc::new(Metrics::new(options.metrics_enabled, &options.metrics_prefix, options.port));
        // Bind first: a port conflict should surface before anything else is touched.
        let api = bind(&options.host, options.port).await?;
        let internal = bind(&options.metrics_host, options.metrics_port).await?;
        let tls = tls_acceptor(&options)?;

        let server = Arc::new(Self {
            cache: Cache::connect(&options).await?,
            limiter: Limiter::connect(&options).await?,
            cluster: Cluster::connect(&options, metrics.clone()).await?,
            webhooks: Webhooks::connect(&options).await?,
            apps: AppManager::connect(&options).await?,
            cors: http::Cors::new(&options)?,
            debugger: options.debugger.as_deref().map(Debugger::new),
            metrics,
            namespaces: DashMap::default(),
            closing: AtomicBool::new(false),
            last_key: AtomicU64::new(0),
            options,
        });
        if let Some(cluster) = &server.cluster {
            cluster.listen(&server).await?;
        }
        server.webhooks.work(&server.options, &server).await?;

        tokio::spawn(server.clone().accept(api, tls, Listener::Api));
        tokio::spawn(server.clone().accept(internal, None, Listener::Metrics));
        Ok(server)
    }

    pub fn is_closing(&self) -> bool {
        self.closing.load(SeqCst)
    }

    pub fn next_key(&self) -> u64 {
        self.last_key.fetch_add(1, Relaxed)
    }

    pub async fn find_app(&self, by: By, value: &str) -> Result<Option<Arc<App>>> {
        self.apps.find(by, value, &self.cache).await
    }

    pub fn namespace(&self, app_id: &str) -> Arc<Namespace> {
        if let Some(ns) = self.existing_namespace(app_id) {
            return ns;
        }
        let create = || Arc::new(Namespace::new(self.metrics.app(app_id)));
        self.namespaces.entry(app_id.to_owned()).or_insert_with(create).clone()
    }

    pub fn existing_namespace(&self, app_id: &str) -> Option<Arc<Namespace>> {
        self.namespaces.get(app_id).map(|ns| ns.clone())
    }

    /// Ids of the configured apps, and of those that had a connection. Others exist only in a database.
    pub fn known_apps(&self) -> BTreeSet<String> {
        let connected = self.namespaces.iter().map(|ns| ns.key().clone());
        self.apps.configured().map(|app| app.id.clone()).chain(connected).collect()
    }

    /// Where the last event of a caching channel is stored.
    pub fn cache_key(app_id: &str, channel: &str) -> String {
        format!("app:{app_id}:channel:{channel}:cache_miss")
    }

    /// Deliver a message to a channel on every node.
    pub fn send(&self, app_id: &str, channel: &str, message: &str, except: Option<&str>) {
        if let Some(cluster) = &self.cluster {
            cluster.broadcast(app_id, channel, message, except);
        }
        if let Some(ns) = self.existing_namespace(app_id) {
            ns.broadcast(channel, message, except);
        }
    }

    pub fn terminate_user(&self, app_id: &str, user: &str) {
        if let Some(cluster) = &self.cluster {
            cluster.terminate_user(app_id, user);
        }
        if let Some(ns) = self.existing_namespace(app_id) {
            ns.terminate_user(user);
        }
    }

    async fn accept(self: Arc<Self>, listener: TcpListener, tls: Option<TlsAcceptor>, kind: Listener) {
        loop {
            let stream = match listener.accept().await {
                Ok((stream, _)) => stream,
                Err(error) => {
                    // Typically out of file descriptors; retrying at once would only burn CPU.
                    tracing::error!(%error, "cannot accept a connection");
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    continue;
                }
            };
            let _ = stream.set_nodelay(true);
            let (server, tls) = (self.clone(), tls.clone());
            tokio::spawn(async move {
                let Some(tls) = tls else { return server.serve(TokioIo::new(stream), kind).await };
                if let Ok(Ok(stream)) = tokio::time::timeout(Duration::from_secs(10), tls.accept(stream)).await {
                    server.serve(TokioIo::new(stream), kind).await;
                }
            });
        }
    }

    async fn serve<I>(self: Arc<Self>, io: TokioIo<I>, kind: Listener)
    where
        I: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
    {
        let service = service_fn(move |request| http::handle(self.clone(), request, kind));
        let connection = http1::Builder::new()
            .timer(TokioTimer::new())
            .header_read_timeout(Duration::from_secs(60))
            .serve_connection(io, service)
            .with_upgrades();
        if let Err(error) = connection.await {
            tracing::debug!(%error, "HTTP connection failed");
        }
    }

    /// Ask all clients to reconnect elsewhere, then allow the grace period for webhooks, running
    /// requests and the other nodes to settle.
    pub async fn stop(&self) {
        self.closing.store(true, SeqCst);
        let message = namespace::error(None, 4200, "Server closed. Please reconnect shortly.");
        for ns in self.namespaces.iter() {
            ns.each_conn(|conn| {
                conn.send_text(&message);
                conn.close(4200);
            });
        }
        tokio::time::sleep(self.options.shutdown_grace).await;
        if let Some(cluster) = &self.cluster {
            cluster.leave().await;
        }
    }
}

async fn bind(host: &str, port: u16) -> Result<TcpListener> {
    let context = || format!("cannot listen on {host}:{port}");
    let address: SocketAddr = lookup_host((host, port)).await.with_context(context)?.next().with_context(context)?;
    let socket = if address.is_ipv4() { TcpSocket::new_v4() } else { TcpSocket::new_v6() }?;
    socket.set_reuseaddr(true)?;
    socket.bind(address).with_context(context)?;
    // Long enough for the burst of reconnections that follows a deployment.
    socket.listen(8192).with_context(context)
}

fn tls_acceptor(o: &Options) -> Result<Option<TlsAcceptor>> {
    if o.ssl_cert.is_empty() {
        return Ok(None);
    }
    let certificates = CertificateDer::pem_file_iter(&o.ssl_cert)
        .and_then(|certificates| certificates.collect::<Result<Vec<_>, _>>())
        .with_context(|| format!("cannot read the certificate {}", o.ssl_cert))?;
    let key = PrivateKeyDer::from_pem_file(&o.ssl_key)
        .with_context(|| format!("cannot read the private key {}", o.ssl_key))?;
    let mut config = rustls::ServerConfig::builder_with_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(certificates, key)
        .context("invalid certificate or private key")?;
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(Some(TlsAcceptor::from(Arc::new(config))))
}

/// The concrete stream types a WebSocket can run on.
pub type Plain = TokioIo<TcpStream>;
pub type Tls = TokioIo<tokio_rustls::server::TlsStream<TcpStream>>;
