pub(crate) mod client_init;
pub(crate) mod project;
mod status;
mod ui;

use super::{char_selection::CharSelectionState, dummy_scene::Scene, server_info::ServerInfoState};
#[cfg(feature = "singleplayer")]
use crate::singleplayer::SingleplayerState;
use crate::{
    Direction, GlobalState, PlayState, PlayStateResult, hud,
    render::{Drawer, GlobalsBindGroup},
    session::SessionState,
    settings::Settings,
    window::Event,
};
use chrono::{DateTime, Local, Utc};
use client::{
    Client, ClientInitStage, ServerInfo,
    addr::ConnectionArgs,
    error::{InitProtocolError, NetworkConnectError, NetworkError},
};
use client_init::{ClientInit, Error as InitError, InitOutMsg};
use common::{comp, event::UpdateCharacterMetadata};
use common_base::span;
use common_net::msg::ClientType;
#[cfg(feature = "plugins")]
use common_state::plugin::PluginMgr;
use credentialstore::*;
use i18n::{LocalizationGuard, LocalizationHandle, fluent_args};
#[cfg(feature = "singleplayer")]
use server::ServerInitStage;
#[cfg(any(feature = "singleplayer", feature = "plugins"))]
use specs::WorldExt;
use std::{cell::RefCell, path::Path, rc::Rc, sync::Arc};
use tokio::{
    runtime,
    sync::mpsc,
    time::{Duration, interval},
};
use tracing::error;
use ui::{
    Event as MainMenuEvent, MainMenuUi,
    problem::{FieldError, Problem, wait_minutes},
};

pub use ui::rand_bg_image_spec;

pub enum CredentialResponse {
    Status(CredentialStatus),
    Password(Result<String, CredentialError>),
}

#[derive(Debug)]
pub enum DetailedInitializationStage {
    #[cfg(feature = "singleplayer")]
    Singleplayer,
    #[cfg(feature = "singleplayer")]
    SingleplayerServer(ServerInitStage),
    StartingMultiplayer,
    Client(ClientInitStage),
    CreatingRenderPipeline(usize, usize),
}

enum InitState {
    None,
    // Waiting on the client initialization
    Client(ClientInit),
    // Client initialized but still waiting on Renderer pipeline creation
    Pipeline(Box<Client>, hud::PersistedHudState),
}

impl InitState {
    fn client(&self) -> Option<&ClientInit> {
        if let Self::Client(client_init) = &self {
            Some(client_init)
        } else {
            None
        }
    }
}

pub struct MainMenuState {
    main_menu_ui: MainMenuUi,
    init: InitState,
    scene: Scene,
    secure_service: SecureService,
    secure_service_rx: Option<mpsc::UnboundedReceiver<CredentialResponse>>,
    secure_service_tx: Option<mpsc::Sender<(String, String)>>,
    // Last (login server, name) a remembered password was asked for
    secure_lookup: Option<(String, String)>,
    pending_credentials: Option<Credentials>,
}

impl MainMenuState {
    /// Create a new `MainMenuState`.
    pub fn new(global_state: &mut GlobalState) -> Self {
        Self {
            main_menu_ui: MainMenuUi::new(global_state),
            init: InitState::None,
            scene: Scene::new(global_state.window.renderer_mut()),
            secure_service: SecureService::default(),
            secure_service_rx: None,
            secure_service_tx: None,
            secure_lookup: None,
            pending_credentials: None,
        }
    }

    /// Watch the system password store while the login form is shown, to offer
    /// "Remember password" and to fill in a remembered one (Linux Secret
    /// Service only).
    fn start_secure_service(&mut self, runtime: &runtime::Runtime) {
        if !self.secure_service.is_supported() || self.secure_service_rx.is_some() {
            return;
        }
        let service = self.secure_service.clone();
        let (command_tx, mut command_rx) = mpsc::channel::<(String, String)>(1);
        let (updates_tx, updates_rx) = mpsc::unbounded_channel::<CredentialResponse>();
        self.secure_service_rx = Some(updates_rx);
        self.secure_service_tx = Some(command_tx);
        self.secure_lookup = None;
        runtime.spawn(async move {
            let mut interval = interval(Duration::from_secs(2));
            let mut status = CredentialStatus::Disabled;
            while !updates_tx.is_closed() {
                tokio::select! {
                    _ = interval.tick() => {
                        let new_status = service.status().await;
                        if new_status != status {
                            status = new_status;
                            let _ = updates_tx.send(CredentialResponse::Status(status));
                        }
                    },
                    command = command_rx.recv() => match command {
                        Some((auth_server, username)) => {
                            let password = service.load(auth_server, username).await;
                            let _ = updates_tx.send(CredentialResponse::Password(password));
                        },
                        None => break,
                    }
                }
            }
        });
    }

    fn stop_secure_service(&mut self) {
        self.secure_service_rx = None;
        self.secure_service_tx = None;
        self.secure_lookup = None;
    }
}

impl PlayState for MainMenuState {
    fn enter(&mut self, global_state: &mut GlobalState, _: Direction) {
        // Kick off title music
        if global_state.settings.audio.output.is_enabled() && global_state.audio.music_enabled() {
            global_state.audio.play_title_music();
        }

        // Reset singleplayer server if it was running already
        #[cfg(feature = "singleplayer")]
        {
            global_state.singleplayer = SingleplayerState::None;
        }

        // Updated localization in case the selected language was changed
        self.main_menu_ui
            .update_language(global_state.i18n, &global_state.settings);
        // Set scale mode in case it was change
        self.main_menu_ui
            .set_scale_mode(global_state.settings.interface.ui_scale);
        self.start_secure_service(&global_state.tokio_runtime);

        #[cfg(feature = "discord")]
        global_state.discord.enter_main_menu();
    }

    fn tick(&mut self, global_state: &mut GlobalState, events: Vec<Event>) -> PlayStateResult {
        span!(_guard, "tick", "<MainMenuState as PlayState>::tick");

        // Poll the credential store status to auto-fill password on unlock.
        // Update UI on status changes.
        if let Some(receiver) = &mut self.secure_service_rx
            && let Some(transmitter) = &mut self.secure_service_tx
        {
            let mut ready = None;
            while let Ok(response) = receiver.try_recv() {
                match response {
                    CredentialResponse::Status(status) => {
                        self.main_menu_ui.update_secure_service_status(status);
                        ready = Some(status == CredentialStatus::Ready);
                        if status != CredentialStatus::Ready {
                            self.secure_lookup = None;
                        }
                    },
                    CredentialResponse::Password(Ok(password)) => {
                        self.main_menu_ui.set_password(password)
                    },
                    CredentialResponse::Password(Err(error)) => {
                        tracing::debug!(?error, "{error}")
                    },
                }
            }
            // Ask for a remembered password whenever the server or the name changes
            let lookup = self.main_menu_ui.credential_lookup();
            if global_state.settings.interface.use_secure_service
                && ready != Some(false)
                && lookup.is_some()
                && lookup != self.secure_lookup
                && transmitter.try_send(lookup.clone().unwrap()).is_ok()
            {
                self.secure_lookup = lookup;
            }
        }

        // Pull in localizations
        let localized_strings = &global_state.i18n.read();

        // Poll server creation
        #[cfg(feature = "singleplayer")]
        {
            if let Some(singleplayer) = global_state.singleplayer.as_running() {
                if let Ok(stage_update) = singleplayer.init_stage_receiver.try_recv() {
                    self.main_menu_ui.update_stage(
                        DetailedInitializationStage::SingleplayerServer(stage_update),
                    );
                }

                match singleplayer.receiver.try_recv() {
                    Ok(Ok(())) => {
                        // Attempt login after the server is finished initializing
                        attempt_login(
                            ConnectionArgs::Mpsc(14004),
                            &mut self.init,
                            &global_state.tokio_runtime,
                            global_state.settings.language.send_to_server.then_some(
                                global_state.settings.language.selected_language.clone(),
                            ),
                            &global_state.config_dir,
                            global_state.args.client_type.0,
                        );
                    },
                    Ok(Err(e)) => {
                        error!(?e, "Could not start server");
                        global_state.singleplayer = SingleplayerState::None;
                        self.init = InitState::None;
                        self.main_menu_ui.cancel_connection();
                        let server_err = match e {
                            server::Error::NetworkErr(e) => localized_strings
                                .get_msg_ctx("main-servers-network_error", &i18n::fluent_args! {
                                    "raw_error" => e.to_string()
                                })
                                .into_owned(),
                            server::Error::ParticipantErr(e) => localized_strings
                                .get_msg_ctx(
                                    "main-servers-participant_error",
                                    &i18n::fluent_args! {
                                        "raw_error" => e.to_string()
                                    },
                                )
                                .into_owned(),
                            server::Error::StreamErr(e) => localized_strings
                                .get_msg_ctx("main-servers-stream_error", &i18n::fluent_args! {
                                    "raw_error" => e.to_string()
                                })
                                .into_owned(),
                            server::Error::DatabaseErr(e) => localized_strings
                                .get_msg_ctx("main-servers-database_error", &i18n::fluent_args! {
                                    "raw_error" => e.to_string()
                                })
                                .into_owned(),
                            server::Error::PersistenceErr(e) => localized_strings
                                .get_msg_ctx(
                                    "main-servers-persistence_error",
                                    &i18n::fluent_args! {
                                        "raw_error" => e.to_string()
                                    },
                                )
                                .into_owned(),
                            server::Error::RtsimError(e) => localized_strings
                                .get_msg_ctx("main-servers-rtsim_error", &i18n::fluent_args! {
                                    "raw_error" => e.to_string(),
                                })
                                .into_owned(),
                            server::Error::Other(e) => localized_strings
                                .get_msg_ctx("main-servers-other_error", &i18n::fluent_args! {
                                    "raw_error" => e,
                                })
                                .into_owned(),
                        };
                        global_state.info_message = Some(
                            localized_strings
                                .get_msg_ctx(
                                    "main-servers-singleplayer_error",
                                    &i18n::fluent_args! {
                                        "sp_error" => server_err
                                    },
                                )
                                .into_owned(),
                        );
                    },
                    Err(_) => (),
                }
            }
        }
        // Handle window events.
        for event in events {
            // Pass all events to the ui first.
            if self.main_menu_ui.handle_event(event.clone()) {
                continue;
            }

            // Shutdown on Close, ignore all other events.
            if matches!(event, Event::Close) {
                return PlayStateResult::Shutdown;
            }
        }

        if let Some(client_stage_update) = self.init.client().and_then(|init| init.stage_update()) {
            self.main_menu_ui
                .update_stage(DetailedInitializationStage::Client(client_stage_update));
        }

        // Poll client creation.
        if let Some(clientinit) = self.init.client() {
            match clientinit.poll() {
                Some(InitOutMsg::Done(Ok(mut client))) => {
                    // Stop secure service tasks and save pending credentials.
                    self.stop_secure_service();
                    if let Some(credentials) = self.pending_credentials.take() {
                        let service = self.secure_service.clone();
                        global_state.tokio_runtime.spawn(async move {
                            let _ = service
                                .save(credentials)
                                .await
                                .map_err(|error| tracing::warn!(?error, "{error}"));
                        });
                    }
                    // load local plugins needed by the server
                    #[cfg(feature = "plugins")]
                    for path in client.take_local_plugins().drain(..) {
                        if let Err(e) = client
                            .state_mut()
                            .ecs_mut()
                            .write_resource::<PluginMgr>()
                            .load_server_plugin(path)
                        {
                            tracing::error!(?e, "load local plugin");
                        }
                    }
                    // Register voxygen components / resources
                    crate::ecs::init(client.state_mut().ecs_mut());
                    self.init =
                        InitState::Pipeline(Box::new(client), hud::PersistedHudState::default());
                },
                Some(InitOutMsg::Done(Err(e))) => {
                    self.init = InitState::None;
                    // The raw error stays in the log; the screen says what to do about it.
                    error!(?e, "Client Init failed");
                    self.main_menu_ui.show_problem(problem_from_init_error(e));
                },
                Some(InitOutMsg::Retrying(attempt, of)) => {
                    self.main_menu_ui.retrying(attempt, of);
                },
                Some(InitOutMsg::IsAuthTrusted(auth_server)) => {
                    if project::is_project_auth(&auth_server)
                        || global_state
                            .settings
                            .networking
                            .trusted_auth_servers
                            .contains(&auth_server)
                    {
                        clientinit.auth_trust(auth_server, true);
                    } else {
                        // Show warning that auth server is not trusted and prompt for approval
                        self.main_menu_ui.auth_trust_prompt(auth_server);
                    }
                },
                Some(InitOutMsg::RequestCredentials(auth_server)) => {
                    // The player entered name and password before connecting: answer at once.
                    let credentials = self.main_menu_ui.credentials(auth_server.is_some());
                    self.pending_credentials = match (&auth_server, &credentials) {
                        (
                            Some(auth_server),
                            client::Credentials::UsernamePassword(name, pass)
                            | client::Credentials::NewAccount(name, pass),
                        ) if global_state.settings.interface.use_secure_service =>
                        {
                            Some(Credentials {
                                auth_server: auth_server.clone(),
                                username: name.clone(),
                                password: pass.clone(),
                            })
                        },
                        _ => None,
                    };
                    clientinit.provide_credentials(auth_server, Ok(credentials));
                },
                None => {},
            }
        }

        // Tick the client to keep the connection alive if we are waiting on pipelines
        if let InitState::Pipeline(client, _) = &mut self.init {
            match client.tick(
                comp::ControllerInputs::default(),
                global_state.clock.game_dt(),
            ) {
                Ok(events) => {
                    for event in events {
                        match event {
                            client::Event::SetViewDistance(_vd) => {},
                            client::Event::Disconnect => {
                                self.main_menu_ui.show_problem(Problem::Shutdown);
                                self.init = InitState::None;
                            },
                            client::Event::Chat(m) => {
                                if let InitState::Pipeline(client, persisted_state) = &mut self.init
                                {
                                    persisted_state.message_backlog.new_message(
                                        client,
                                        &global_state.profile,
                                        m,
                                    )
                                }
                            },
                            client::Event::MapMarker(marker_event) => {
                                if let InitState::Pipeline(_client, persisted_state) =
                                    &mut self.init
                                {
                                    persisted_state.location_markers.update(marker_event);
                                }
                            },
                            #[cfg_attr(not(feature = "plugins"), expect(unused_variables))]
                            client::Event::PluginDataReceived(data) => {
                                #[cfg(feature = "plugins")]
                                {
                                    tracing::info!("plugin data {}", data.len());
                                    if let InitState::Pipeline(client, _) = &mut self.init {
                                        let hash = client
                                            .state()
                                            .ecs()
                                            .write_resource::<PluginMgr>()
                                            .cache_server_plugin(&global_state.config_dir, data);
                                        match hash {
                                            Ok(hash) => {
                                                if client.plugin_received(hash) == 0 {
                                                    // now load characters (plugins might contain
                                                    // items)
                                                    client.load_character_list();
                                                }
                                            },
                                            Err(e) => tracing::error!(?e, "cache_server_plugin"),
                                        }
                                    }
                                }
                            },
                            _ => {},
                        }
                    }
                },
                Err(err) => {
                    error!(?err, "[main menu] Failed to tick the client");
                    self.main_menu_ui
                        .show_problem(problem_from_client_error(err, None));
                    self.init = InitState::None;
                },
            }
        }

        // Poll renderer pipeline creation
        if let InitState::Pipeline(..) = &self.init {
            if let Some((done, total)) = &global_state.window.renderer().pipeline_creation_status()
            {
                self.main_menu_ui.update_stage(
                    DetailedInitializationStage::CreatingRenderPipeline(*done, *total),
                );
            // If complete go to char select screen
            } else {
                // Always succeeds since we check above
                if let InitState::Pipeline(mut client, persisted_state) =
                    core::mem::replace(&mut self.init, InitState::None)
                {
                    self.main_menu_ui.connected();

                    // If the client cannot enter the game but spectate, skip from the character
                    // menu directly to spectating.
                    if client.client_type().can_spectate()
                        && !client.client_type().can_enter_character()
                    {
                        client.request_spectate(global_state.settings.graphics.view_distances());

                        return PlayStateResult::Push(Box::new(SessionState::new(
                            global_state,
                            UpdateCharacterMetadata::default(),
                            Rc::new(RefCell::new(*client)),
                            Rc::new(RefCell::new(persisted_state)),
                        )));
                    }

                    let server_info = client.server_info().clone();
                    let server_description = client.server_description().clone();

                    let char_select = CharSelectionState::new(
                        global_state,
                        Rc::new(RefCell::new(*client)),
                        Rc::new(RefCell::new(persisted_state)),
                    );

                    let new_state = ServerInfoState::try_from_server_info(
                        global_state,
                        self.main_menu_ui.bg_img_spec(),
                        char_select,
                        server_info,
                        server_description,
                        false,
                    )
                    .map(|s| Box::new(s) as _)
                    .unwrap_or_else(|s| Box::new(s) as _);

                    return PlayStateResult::Push(new_state);
                }
            }
        }

        // Maintain the UI.
        for event in self
            .main_menu_ui
            .maintain(global_state, global_state.clock.real_dt())
        {
            match event {
                MainMenuEvent::LoginAttempt { server_address } => {
                    let username = self.main_menu_ui.username().trim().to_owned();
                    let net_settings = &mut global_state.settings.networking;
                    net_settings.username = username;
                    let use_srv = net_settings.use_srv;
                    let use_quic = net_settings.use_quic;
                    let validate_tls = net_settings.validate_tls;
                    net_settings.default_server.clone_from(&server_address);
                    if !server_address.is_empty()
                        && project::preset_for(&server_address).is_none()
                        && !net_settings.servers.contains(&server_address)
                    {
                        net_settings.servers.push(server_address.clone());
                    }
                    global_state
                        .settings
                        .save_to_file_warn(&global_state.config_dir);

                    let connection_args = if use_srv {
                        ConnectionArgs::Srv {
                            hostname: server_address,
                            prefer_ipv6: false,
                            validate_tls,
                            use_quic,
                        }
                    } else if use_quic {
                        ConnectionArgs::Quic {
                            hostname: server_address,
                            prefer_ipv6: false,
                            validate_tls,
                        }
                    } else {
                        ConnectionArgs::Tcp {
                            hostname: server_address,
                            prefer_ipv6: false,
                        }
                    };
                    attempt_login(
                        connection_args,
                        &mut self.init,
                        &global_state.tokio_runtime,
                        global_state
                            .settings
                            .language
                            .send_to_server
                            .then_some(global_state.settings.language.selected_language.clone()),
                        &global_state.config_dir,
                        global_state.args.client_type.0,
                    );
                },
                MainMenuEvent::CancelLoginAttempt => {
                    // init contains InitState::Client(ClientInit), which spawns a thread which
                    // contains a TcpStream::connect() call This call is
                    // blocking TODO fix when the network rework happens
                    #[cfg(feature = "singleplayer")]
                    {
                        global_state.singleplayer = SingleplayerState::None;
                    }
                    self.init = InitState::None;
                    self.main_menu_ui.cancel_connection();
                },
                MainMenuEvent::ChangeLanguage(new_language) => {
                    global_state.settings.language.selected_language =
                        new_language.language_identifier;
                    global_state.i18n = LocalizationHandle::load_expect(
                        &global_state.settings.language.selected_language,
                    );
                    global_state
                        .i18n
                        .set_english_fallback(global_state.settings.language.use_english_fallback);
                    self.main_menu_ui
                        .update_language(global_state.i18n, &global_state.settings);
                },
                #[cfg(feature = "singleplayer")]
                MainMenuEvent::StartSingleplayer => {
                    global_state.singleplayer.run(
                        &global_state.tokio_runtime,
                        &global_state.settings.language.selected_language,
                        &global_state.i18n,
                    );
                },
                #[cfg(feature = "singleplayer")]
                MainMenuEvent::InitSingleplayer => {
                    global_state.singleplayer = SingleplayerState::init();
                },
                #[cfg(feature = "singleplayer")]
                MainMenuEvent::SinglePlayerChange(change) => {
                    if let SingleplayerState::Init(ref mut init) = global_state.singleplayer {
                        match change {
                            ui::WorldsChange::SetActive(world) => init.current = world,
                            ui::WorldsChange::Delete(world) => init.remove(world),
                            ui::WorldsChange::Regenerate(world) => init.delete_map_file(world),
                            ui::WorldsChange::AddNew => init.new_world(),
                            ui::WorldsChange::CurrentWorldChange(change) => {
                                if let Some(world) = init.current.map(|i| &mut init.worlds[i]) {
                                    change.apply(world);
                                    init.save_current_meta();
                                }
                            },
                        }
                    }
                },
                MainMenuEvent::Quit => return PlayStateResult::Shutdown,
                // Note: Keeping in case we re-add the disclaimer
                /*MainMenuEvent::DisclaimerAccepted => {
                    global_state.settings.show_disclaimer = false
                },*/
                MainMenuEvent::AuthServerTrust(auth_server, trust) => {
                    if trust {
                        global_state
                            .settings
                            .networking
                            .trusted_auth_servers
                            .insert(auth_server.clone());
                        global_state
                            .settings
                            .save_to_file_warn(&global_state.config_dir);
                    }
                    self.init
                        .client()
                        .map(|init| init.auth_trust(auth_server, trust));
                },
                MainMenuEvent::DeleteServer { server_index } => {
                    let net_settings = &mut global_state.settings.networking;
                    net_settings.servers.remove(server_index);

                    global_state
                        .settings
                        .save_to_file_warn(&global_state.config_dir);
                },
                MainMenuEvent::UseSecureService(enabled) => {
                    global_state.settings.interface.use_secure_service = enabled;
                    global_state
                        .settings
                        .save_to_file_warn(&global_state.config_dir);
                    // Load credentials immediately when "Remember password" is enabled. Calls with
                    // the same values will be rejected inside the task and the queue is limited.
                    if enabled {
                        self.secure_lookup = None;
                    }
                },
                MainMenuEvent::SelectServer(address) => {
                    global_state.settings.networking.default_server = address;
                    global_state
                        .settings
                        .save_to_file_warn(&global_state.config_dir);
                },
                MainMenuEvent::OpenUrl(url) => {
                    if let Err(error) = open::that_detached(url) {
                        tracing::warn!(?error, %url, "Could not open the browser");
                    }
                },
                MainMenuEvent::SetUiScale(mode) => {
                    global_state.settings.interface.ui_scale = mode;
                    self.main_menu_ui.set_scale_mode(mode);
                    global_state
                        .settings
                        .save_to_file_warn(&global_state.config_dir);
                },
                MainMenuEvent::SetFullscreen(enabled) => {
                    if global_state.window.is_fullscreen() != enabled {
                        global_state.window.toggle_fullscreen(
                            &mut global_state.settings,
                            &global_state.config_dir,
                        );
                    }
                },
                MainMenuEvent::SetVolume { channel, volume } => {
                    let audio = &mut global_state.settings.audio;
                    match channel {
                        ui::Channel::Master => {
                            audio.master_volume.volume = volume;
                            global_state
                                .audio
                                .set_master_volume(audio.master_volume.get_checked());
                        },
                        ui::Channel::Music => {
                            audio.music_volume.volume = volume;
                            global_state
                                .audio
                                .set_music_volume(audio.music_volume.get_checked());
                        },
                        ui::Channel::Effects => {
                            audio.sfx_volume.volume = volume;
                            global_state
                                .audio
                                .set_sfx_volume(audio.sfx_volume.get_checked());
                        },
                    }
                    global_state
                        .settings
                        .save_to_file_warn(&global_state.config_dir);
                },
                // "Sound off" is the master volume's mute, the same switch as in the game's
                // sound settings
                MainMenuEvent::SetMuted(muted) => {
                    let master = &mut global_state.settings.audio.master_volume;
                    master.muted = muted;
                    global_state.audio.set_master_volume(master.get_checked());
                    global_state
                        .settings
                        .save_to_file_warn(&global_state.config_dir);
                },
            }
        }

        if let Some(info) = global_state.info_message.take() {
            self.main_menu_ui.show_info(info);
        }

        PlayStateResult::Continue
    }

    fn name(&self) -> &'static str { "Title" }

    fn capped_fps(&self) -> bool { true }

    fn globals_bind_group(&self) -> &GlobalsBindGroup { self.scene.global_bind_group() }

    fn render(&self, drawer: &mut Drawer<'_>, _: &Settings) {
        // Draw the UI to the screen.
        let mut third_pass = drawer.third_pass();
        if let Some(mut ui_drawer) = third_pass.draw_ui() {
            self.main_menu_ui.render(&mut ui_drawer);
        };
    }

    fn egui_enabled(&self) -> bool { false }
}

pub(crate) fn get_client_msg_error(
    error: client::Error,
    mismatched_server_info: Option<ServerInfo>,
    localization: &LocalizationGuard,
) -> String {
    // When a network error is received and there is a mismatch between the client
    // and server version it is almost definitely due to this mismatch rather than
    // a true networking error.
    let net_error = |error: String, mismatched_server_info: Option<ServerInfo>| -> String {
        if let Some(server_info) = mismatched_server_info.filter(|info| {
            info.git_hash != *common::util::GIT_HASH
                || info.git_timestamp != *common::util::GIT_TIMESTAMP
        }) {
            format!(
                "{} {}: {} {}: {}",
                localization.get_msg("main-login-network_wrong_version"),
                localization.get_msg("main-login-client_version"),
                *common::util::DISPLAY_VERSION,
                localization.get_msg("main-login-server_version"),
                common::util::make_display_version(server_info.git_hash, server_info.git_timestamp),
            )
        } else {
            format!(
                "{}: {}",
                localization.get_msg("main-login-network_error"),
                error
            )
        }
    };

    use client::Error;
    match error {
        Error::SpecsErr(e) => {
            format!(
                "{}: {}",
                localization.get_msg("main-login-internal_error"),
                e
            )
        },
        Error::AuthErr(e) => format!(
            "{}: {}",
            localization.get_msg("main-login-authentication_error"),
            e
        ),
        Error::Kicked(reason) => localization
            .get_msg_ctx("main-login-kicked", &fluent_args! {
                "reason" => reason,
            })
            .into(),
        Error::TooManyPlayers => localization.get_msg("main-login-server_full").into(),
        Error::AuthServerNotTrusted => localization
            .get_msg("main-login-untrusted_auth_server")
            .into(),
        Error::CredentialsNotProvided => localization
            .get_msg("main-login-credentials_not_provided")
            .into(),
        Error::ServerTimeout => localization.get_msg("main-login-timeout").into(),
        Error::ServerShutdown => localization.get_msg("main-login-server_shut_down").into(),
        Error::NotOnWhitelist => localization.get_msg("main-login-not_on_whitelist").into(),
        Error::Banned(ban_info) => if let Some(end_time) = ban_info
            .until
            .and_then(|timestamp| DateTime::<Utc>::from_timestamp(timestamp, 0))
        {
            let end_date = end_time.with_timezone(&Local);
            let end_date_str = end_date.format("%Y-%m-%d %H:%M").to_string();

            localization.get_msg_ctx("main-login-banned_until", &fluent_args! {
                "reason" => ban_info.reason,
                "end_date" => end_date_str,
            })
        } else {
            localization.get_msg_ctx("main-login-banned", &fluent_args! {
                "reason" => ban_info.reason
            })
        }
        .into(),
        Error::InvalidCharacter => localization.get_msg("main-login-invalid_character").into(),
        Error::NetworkErr(NetworkError::ConnectFailed(NetworkConnectError::Handshake(
            InitProtocolError::WrongVersion(_),
        ))) => net_error(
            localization
                .get_msg("main-login-network_wrong_version")
                .into_owned(),
            mismatched_server_info,
        ),
        Error::NetworkErr(e) => net_error(e.to_string(), mismatched_server_info),
        Error::ParticipantErr(e) => net_error(e.to_string(), mismatched_server_info),
        Error::StreamErr(e) => net_error(e.to_string(), mismatched_server_info),
        Error::RustlsErr(e) => net_error(e.to_string(), mismatched_server_info),
        Error::HostnameLookupFailed(e) => {
            format!(
                "{}: {}",
                localization.get_msg("main-login-server_not_found"),
                e
            )
        },
        Error::Other(e) => {
            format!("{}: {}", localization.get_msg("common-error"), e)
        },
        Error::AuthClientError(e) | Error::RegisterFailed(e) => match e {
            // TODO: remove parentheses
            client::AuthClientError::RequestError(e) => format!(
                "{}: {}",
                localization.get_msg("main-login-failed_sending_request"),
                e
            ),
            client::AuthClientError::ResponseError(e) => format!(
                "{}: {}",
                localization.get_msg("main-login-failed_sending_request"),
                e
            ),
            client::AuthClientError::CertificateLoad(e) => format!(
                "{}: {}",
                localization.get_msg("main-login-failed_sending_request"),
                e
            ),
            client::AuthClientError::JsonError(e) => format!(
                "{}: {}",
                localization.get_msg("main-login-failed_sending_request"),
                e
            ),
            client::AuthClientError::InsecureSchema => localization
                .get_msg("main-login-insecure_auth_scheme")
                .into(),
            client::AuthClientError::ServerError(_, e) => String::from_utf8_lossy(&e).into(),
        },
        Error::AuthServerUrlInvalid(e) => {
            format!(
                "{}: https://{}",
                localization.get_msg("main-login-failed_auth_server_url_invalid"),
                e
            )
        },
    }
}

/// What a failed login means for the player (docs/design/UI_DESIGN_SYSTEM.md,
/// "Errors")
fn problem_from_init_error(error: client_init::Error) -> Problem {
    match error {
        InitError::ClientError {
            error,
            mismatched_server_info,
        } => problem_from_client_error(error, mismatched_server_info),
        InitError::ClientCrashed => Problem::Other,
        InitError::ServerNotFound => Problem::Unreachable,
        InitError::Timeout => Problem::Timeout,
    }
}

fn problem_from_client_error(error: client::Error, server_info: Option<ServerInfo>) -> Problem {
    use client::{AuthClientError, Error};
    // A broken connection to a server of another version is almost always caused by
    // the version difference.
    let mismatched = server_info.filter(|info| {
        info.git_hash != *common::util::GIT_HASH
            || info.git_timestamp != *common::util::GIT_TIMESTAMP
    });
    let server_version =
        |info: &ServerInfo| common::util::make_display_version(info.git_hash, info.git_timestamp);
    let network = |mismatched: Option<ServerInfo>| match mismatched {
        Some(info) => Problem::Version(Some(server_version(&info))),
        None => Problem::Lost,
    };
    match error {
        // Answers of the login server: authd.py (distribution/server/auth) and, for other
        // servers, the official one
        Error::AuthClientError(AuthClientError::ServerError(status, body)) => {
            let body = String::from_utf8_lossy(&body);
            match status {
                401 => Problem::Field(FieldError::PasswordWrong),
                403 => Problem::Field(FieldError::NameReserved),
                404 => Problem::Field(FieldError::NoAccount),
                400 if body.contains("password") => Problem::Other,
                400 => Problem::Field(FieldError::NameRejected),
                429 => Problem::RateLimited(wait_minutes(&body)),
                _ => Problem::AuthDown,
            }
        },
        Error::RegisterFailed(AuthClientError::ServerError(status, body)) => {
            let body = String::from_utf8_lossy(&body);
            match status {
                409 => Problem::Field(FieldError::NameTaken),
                403 if body.contains("reserved") => Problem::Field(FieldError::NameReserved),
                // A login server without accounts (shared password) or without registration
                403 | 404 | 405 => Problem::NoRegistration,
                400 if body.contains("password") => Problem::Other,
                400 => Problem::Field(FieldError::NameRejected),
                429 => Problem::RateLimited(wait_minutes(&body)),
                _ => Problem::AuthDown,
            }
        },
        Error::AuthClientError(_) | Error::RegisterFailed(_) => Problem::AuthDown,
        Error::AuthServerNotTrusted => Problem::Untrusted,
        Error::Kicked(reason) => Problem::Kicked(reason),
        Error::TooManyPlayers => Problem::Full,
        Error::ServerTimeout => Problem::Timeout,
        Error::ServerShutdown => Problem::Shutdown,
        Error::NotOnWhitelist => Problem::Whitelist,
        Error::Banned(ban_info) => Problem::Banned {
            reason: ban_info.reason,
            until: ban_info
                .until
                .and_then(|timestamp| DateTime::<Utc>::from_timestamp(timestamp, 0))
                .map(|end| {
                    end.with_timezone(&Local)
                        .format("%Y-%m-%d %H:%M")
                        .to_string()
                }),
        },
        Error::NetworkErr(NetworkError::ConnectFailed(NetworkConnectError::Handshake(
            InitProtocolError::WrongVersion(_),
        ))) => Problem::Version(mismatched.as_ref().map(server_version)),
        Error::NetworkErr(NetworkError::ConnectFailed(NetworkConnectError::Io(_))) => {
            Problem::Unreachable
        },
        Error::NetworkErr(_)
        | Error::ParticipantErr(_)
        | Error::StreamErr(_)
        | Error::RustlsErr(_) => network(mismatched),
        Error::HostnameLookupFailed(_) => Problem::NotFound,
        Error::AuthErr(_)
        | Error::AuthServerUrlInvalid(_)
        | Error::CredentialsNotProvided
        | Error::InvalidCharacter
        | Error::Other(_)
        | Error::SpecsErr(_) => Problem::Other,
    }
}

fn attempt_login(
    connection_args: ConnectionArgs,
    init: &mut InitState,
    runtime: &Arc<runtime::Runtime>,
    locale: Option<String>,
    config_dir: &Path,
    client_type: ClientType,
) {
    // Don't try to connect if there is already a connection in progress.
    if let InitState::None = init {
        *init = InitState::Client(ClientInit::new(
            connection_args,
            Arc::clone(runtime),
            locale,
            config_dir,
            client_type,
        ));
    }
}
