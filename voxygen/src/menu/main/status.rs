//! Availability of a project server for the login screen: an HTTPS request for
//! the server's public status (status.json, written by `vdist status`),
//! repeated while the menu is open. It never blocks the interface: until the
//! first answer the screen shows "checking".

use bytes::Bytes;
use http_body_util::{BodyExt, Empty, Limited};
use hyper_util::{client::legacy, rt::TokioExecutor};
use serde::Deserialize;
use std::{sync::Arc, time::Duration};
use tokio::{runtime::Runtime, sync::mpsc, task::JoinHandle};
use tracing::{debug, warn};

/// No answer within this time counts as "status unknown"
const TIMEOUT: Duration = Duration::from_secs(6);
/// How often the status is asked again while the menu is open
const REFRESH: Duration = Duration::from_secs(30);
/// Status older than this is not shown as current (the site updates it every
/// minute)
const STALE_AFTER: chrono::TimeDelta = chrono::TimeDelta::minutes(15);
const MAX_BODY: usize = 16 * 1024;

/// What status.json says about a server
#[derive(Clone, Debug, Deserialize, Default)]
pub struct ServerStatus {
    pub online: bool,
    #[serde(default)]
    pub checked_at: Option<String>,
    #[serde(default)]
    pub git_hash: Option<String>,
    #[serde(default)]
    pub git_date: Option<String>,
    #[serde(default)]
    pub auth_online: Option<bool>,
    #[serde(default)]
    pub stable_version: Option<String>,
    #[serde(default)]
    pub matches_stable: bool,
}

impl ServerStatus {
    /// Version the server runs, as players know it: the release number if it
    /// runs the stable release, otherwise its commit
    pub fn version(&self) -> Option<String> {
        match (&self.stable_version, self.matches_stable, &self.git_hash) {
            (Some(stable), true, _) => Some(stable.clone()),
            (_, _, Some(hash)) => Some(match &self.git_date {
                Some(date) => format!("dev {hash} [{date}]"),
                None => format!("dev {hash}"),
            }),
            _ => None,
        }
    }

    /// Does the server run exactly this client's build? `None` if it does not
    /// say.
    pub fn same_build_as_client(&self) -> Option<bool> {
        self.git_hash
            .as_ref()
            .map(|hash| hash.eq_ignore_ascii_case(&super::project::client_hash()))
    }

    fn is_stale(&self) -> bool {
        self.checked_at
            .as_deref()
            .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
            .is_some_and(|t| chrono::Utc::now().signed_duration_since(t) > STALE_AFTER)
    }
}

#[derive(Clone, Debug)]
pub enum Availability {
    /// No answer yet
    Checking,
    Known(ServerStatus),
    /// The status could not be read (no internet, site down) or is outdated:
    /// say nothing about the server, the player can still try to connect.
    Unknown,
}

/// Watches the status of one server while it is selected
pub struct StatusWatcher {
    rx: mpsc::UnboundedReceiver<Option<ServerStatus>>,
    task: JoinHandle<()>,
    availability: Availability,
}

impl StatusWatcher {
    pub fn new(url: &'static str, runtime: &Arc<Runtime>) -> Self {
        let (tx, rx) = mpsc::unbounded_channel();
        let task = runtime.spawn(async move {
            let client = match http_client() {
                Ok(client) => client,
                Err(error) => {
                    warn!(
                        ?error,
                        "Cannot create the HTTPS client for the server status"
                    );
                    let _ = tx.send(None);
                    return;
                },
            };
            loop {
                let status = match tokio::time::timeout(TIMEOUT, fetch(&client, url)).await {
                    Ok(Ok(status)) => Some(status),
                    Ok(Err(error)) => {
                        debug!(%url, %error, "Server status unavailable");
                        None
                    },
                    Err(_) => {
                        debug!(%url, "Server status timed out");
                        None
                    },
                };
                if tx.send(status).is_err() {
                    return;
                }
                tokio::time::sleep(REFRESH).await;
            }
        });
        Self {
            rx,
            task,
            availability: Availability::Checking,
        }
    }

    /// Take in new answers; call every frame
    pub fn poll(&mut self) {
        while let Ok(status) = self.rx.try_recv() {
            self.availability = match status {
                Some(status) if !status.is_stale() => Availability::Known(status),
                _ => Availability::Unknown,
            };
        }
    }

    pub fn availability(&self) -> &Availability { &self.availability }
}

impl Drop for StatusWatcher {
    fn drop(&mut self) { self.task.abort(); }
}

type Client =
    legacy::Client<hyper_rustls::HttpsConnector<legacy::connect::HttpConnector>, Empty<Bytes>>;

fn http_client() -> Result<Client, std::io::Error> {
    // The game client installs the same provider before it connects; whichever runs
    // first wins.
    let _ = rustls::crypto::ring::default_provider().install_default();
    let https = hyper_rustls::HttpsConnectorBuilder::new()
        .with_native_roots()?
        .https_only()
        .enable_http1()
        .build();
    Ok(legacy::Client::builder(TokioExecutor::new()).build(https))
}

async fn fetch(client: &Client, url: &str) -> Result<ServerStatus, String> {
    let request = hyper::Request::get(url)
        .header(hyper::header::USER_AGENT, "veloren-voxygen")
        .body(Empty::new())
        .map_err(|e| e.to_string())?;
    let response = client.request(request).await.map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status()));
    }
    let body = Limited::new(response.into_body(), MAX_BODY)
        .collect()
        .await
        .map_err(|e| e.to_string())?
        .to_bytes();
    serde_json::from_slice(&body).map_err(|e| e.to_string())
}
