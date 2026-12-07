use client::{
    Client, ClientInitStage, CredentialProvider, Credentials, ServerInfo,
    addr::ConnectionArgs,
    error::{Error as ClientError, NetworkConnectError, NetworkError},
};
use common_net::msg::ClientType;
use crossbeam_channel::{Receiver, Sender, TryRecvError, unbounded};
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::runtime;
use tracing::{trace, warn};

/// Connection attempts when the server refuses the connection
const ATTEMPTS: u32 = 3;
const RETRY_DELAY: Duration = Duration::from_secs(3);
/// Time for the server to answer a connection with its version
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug)]
#[expect(clippy::enum_variant_names)] //TODO: evaluate ClientError ends with Enum name
pub enum Error {
    ClientError {
        error: ClientError,
        mismatched_server_info: Option<ServerInfo>,
    },
    ClientCrashed,
    /// Nothing answered at the address: refused or no route, on every attempt
    ServerNotFound,
    /// The server did not answer the connection within `CONNECT_TIMEOUT`
    Timeout,
}

#[expect(clippy::large_enum_variant)]
pub enum InitOutMsg {
    /// A connection attempt failed and the next one starts (attempt number, of
    /// how many)
    Retrying(u32, u32),
    IsAuthTrusted(String),
    RequestCredentials(Option<String>),
    Done(Result<Client, Error>),
}

pub struct AuthResponseMsg(String, bool);
pub struct CredentialsResponseMsg(Option<String>, Result<Credentials, ()>);

struct UiCredentialProvider {
    singleplayer: bool,
    request_tx: Sender<InitOutMsg>,
    auth_response_rx: Receiver<AuthResponseMsg>,
    credentials_response_rx: Receiver<CredentialsResponseMsg>,
}

impl CredentialProvider for UiCredentialProvider {
    fn auth_trusted(&self, auth_provider: &Option<String>) -> bool {
        match auth_provider {
            None => true, //acccept servers without auth
            Some(auth_provider) => {
                let _ = self
                    .request_tx
                    .send(InitOutMsg::IsAuthTrusted(auth_provider.clone()));

                self.auth_response_rx
                    .recv()
                    .map(|AuthResponseMsg(server, trust)| trust && server == *auth_provider)
                    .unwrap_or(false)
            },
        }
    }

    async fn get_credentials(&self, auth_provider: &Option<String>) -> Result<Credentials, ()> {
        if self.singleplayer {
            return Ok(Credentials::Username("singleplayer".to_string()));
        }

        let _ = self
            .request_tx
            .send(InitOutMsg::RequestCredentials(auth_provider.clone()));

        let response = self.credentials_response_rx.recv().map_err(|_| ())?;
        if &response.0 == auth_provider {
            response.1
        } else {
            Err(())
        }
    }
}

// Used to asynchronously parse the server address, resolve host names,
// and create the client (which involves establishing a connection to the
// server).
pub struct ClientInit {
    rx: Receiver<InitOutMsg>,
    stage_rx: Receiver<ClientInitStage>,
    auth_tx: Sender<AuthResponseMsg>,
    credentials_tx: Sender<CredentialsResponseMsg>,
    cancel: Arc<AtomicBool>,
}
impl ClientInit {
    pub fn new(
        connection_args: ConnectionArgs,
        runtime: Arc<runtime::Runtime>,
        locale: Option<String>,
        config_dir: &Path,
        client_type: ClientType,
    ) -> Self {
        let (tx, rx) = unbounded();
        let (auth_tx, auth_rx) = unbounded();
        let (credentials_tx, credentials_rx) = unbounded();
        let (init_stage_tx, init_stage_rx) = unbounded();
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel2 = Arc::clone(&cancel);

        let runtime2 = Arc::clone(&runtime);
        let config_dir = config_dir.to_path_buf();

        runtime.spawn(async move {
            let credential_provider = UiCredentialProvider {
                singleplayer: matches!(connection_args, ConnectionArgs::Mpsc(_)),
                request_tx: tx.clone(),
                auth_response_rx: auth_rx,
                credentials_response_rx: credentials_rx,
            };

            let mut last_err = None;
            let singleplayer = matches!(connection_args, ConnectionArgs::Mpsc(_));

            // A refused connection is tried a few times (the server may be restarting),
            // then the player is told; they can try again from the login
            // screen.
            let attempts = if singleplayer { 1 } else { ATTEMPTS };
            'tries: for attempt in 1..=attempts {
                if cancel2.load(Ordering::Relaxed) {
                    break;
                }
                if attempt > 1 {
                    let _ = tx.send(InitOutMsg::Retrying(attempt, attempts));
                }
                let mismatched_server_info: Arc<std::sync::Mutex<Option<ServerInfo>>> =
                    Default::default();
                // Set once the server has answered with its version: from then on the login
                // may wait for the player (login server approval), so no time limit applies.
                let answered = Arc::new(AtomicBool::new(false));
                let answered2 = Arc::clone(&answered);

                let on_stage = |stage| {
                    if let ClientInitStage::ServerVersionArrived(ref info) = stage {
                        *mismatched_server_info.lock().unwrap() = Some(info.clone());
                        answered2.store(true, Ordering::Relaxed);
                    }
                    let _ = init_stage_tx.send(stage);
                };
                let client = Client::new(
                    connection_args.clone(),
                    Arc::clone(&runtime2),
                    locale.clone(),
                    &credential_provider,
                    &on_stage,
                    crate::ecs::sys::add_local_systems,
                    config_dir.clone(),
                    client_type,
                );
                let watchdog = async {
                    tokio::time::sleep(CONNECT_TIMEOUT).await;
                    if singleplayer || answered.load(Ordering::Relaxed) {
                        std::future::pending::<()>().await;
                    }
                };
                let result = tokio::select! {
                    result = client => result,
                    () = watchdog => {
                        warn!("The server did not answer within {CONNECT_TIMEOUT:?}");
                        last_err = Some(Error::Timeout);
                        break 'tries;
                    },
                };

                match result {
                    Ok(client) => {
                        let _ = tx.send(InitOutMsg::Done(Ok(client)));
                        tokio::task::block_in_place(move || drop(runtime2));
                        return;
                    },
                    Err(ClientError::NetworkErr(NetworkError::ConnectFailed(
                        NetworkConnectError::Io(e),
                    ))) => {
                        warn!(?e, "Failed to connect to the server. Retrying...");
                    },
                    Err(e) => {
                        trace!(?e, "Aborting server connection attempt");
                        let mismatched_server_info = mismatched_server_info.lock().unwrap().take();
                        last_err = Some(Error::ClientError {
                            error: e,
                            mismatched_server_info,
                        });
                        break 'tries;
                    },
                }
                if attempt < attempts {
                    tokio::time::sleep(RETRY_DELAY).await;
                }
            }

            // Parsing/host name resolution successful but no connection succeeded
            // If last_err is None this typically means there was no server up at the input
            // address and all the attempts timed out.
            let _ = tx.send(InitOutMsg::Done(Err(
                last_err.unwrap_or(Error::ServerNotFound)
            )));

            // Safe drop runtime
            tokio::task::block_in_place(move || drop(runtime2));
        });

        ClientInit {
            rx,
            stage_rx: init_stage_rx,
            auth_tx,
            credentials_tx,
            cancel,
        }
    }

    /// Poll if the thread is complete.
    /// Returns None if the thread is still running, otherwise returns the
    /// Result of client creation.
    pub fn poll(&self) -> Option<InitOutMsg> {
        match self.rx.try_recv() {
            Ok(msg) => Some(msg),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(InitOutMsg::Done(Err(Error::ClientCrashed))),
        }
    }

    /// Poll for connection stage updates from the client
    pub fn stage_update(&self) -> Option<ClientInitStage> { self.stage_rx.try_recv().ok() }

    /// Answer a request, by giving the trust status for a requested auth_server
    pub fn auth_trust(&self, auth_server: String, trusted: bool) {
        let _ = self.auth_tx.send(AuthResponseMsg(auth_server, trusted));
    }

    /// Answer a request, by giving the credentials for a requested auth_server
    pub fn provide_credentials(
        &self,
        auth_server: Option<String>,
        credentials: Result<Credentials, ()>,
    ) {
        let _ = self
            .credentials_tx
            .send(CredentialsResponseMsg(auth_server, credentials));
    }

    pub fn cancel(&mut self) { self.cancel.store(true, Ordering::Relaxed); }
}

impl Drop for ClientInit {
    fn drop(&mut self) { self.cancel(); }
}
