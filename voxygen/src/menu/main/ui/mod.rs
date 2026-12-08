//! Main menu: the login screen (docs/design/SCREEN_STANDARDS.md, "Login
//! screen"), its server and settings views, credits and the singleplayer world
//! selector.

mod credits;
mod login;
pub mod problem;
#[cfg(feature = "singleplayer")]
mod world_selector;

use super::{
    DetailedInitializationStage, project,
    status::{Availability, StatusWatcher},
};
use crate::{
    GlobalState,
    credits::Credits,
    render::UiDrawer,
    settings::Settings,
    ui::{
        self, Graphic, ScaleMode,
        fonts::IcedFonts as Fonts,
        ice::{
            Element, IcedUi as Ui,
            design::{self as ds, FocusRing, layout},
            load_font, style,
            widget::{self, Overlay},
        },
        img_ids::ImageGraphic,
    },
    window,
};
use client::Credentials;
use common::assets::{AssetExt, Image, Ron};
use credentialstore::CredentialStatus;
use i18n::{LanguageMetadata, LocalizationHandle};
use iced::{Container, Length, button, text_input};
use problem::{Field, FieldError, Problem, ProblemAction};
use rand::{rng, seq::IndexedRandom};
use std::{sync::Arc, time::Duration};
use tokio::runtime::Runtime;
use vek::Vec2;

image_ids_ice! {
    struct Imgs {
        <ImageGraphic>
        banner_top: "voxygen.element.ui.generic.frames.banner_top",
        input_bg: "voxygen.element.ui.generic.textbox",
        selection: "voxygen.element.ui.generic.frames.selection",
        selection_hover: "voxygen.element.ui.generic.frames.selection_hover",
        selection_press: "voxygen.element.ui.generic.frames.selection_press",

        #[cfg(feature = "singleplayer")]
        slider_range: "voxygen.element.ui.generic.slider.track",
        #[cfg(feature = "singleplayer")]
        slider_indicator: "voxygen.element.ui.generic.slider.indicator",
    }
}

/// Backgrounds of the menu: screenshots where the world reads well when cropped
/// to the right part of the screen, with the point to keep in view (0..1 from
/// the top left).
const BACKDROPS: [(&str, [f32; 2]); 8] = [
    ("voxygen.background.bg_28", [0.42, 0.6]),
    ("voxygen.background.bg_15", [0.72, 0.5]),
    ("voxygen.background.bg_21", [0.62, 0.45]),
    ("voxygen.background.bg_14", [0.32, 0.5]),
    ("voxygen.background.bg_9", [0.45, 0.45]),
    ("voxygen.background.bg_36", [0.5, 0.6]),
    ("voxygen.background.bg_3", [0.5, 0.55]),
    ("voxygen.background.bg_34", [0.4, 0.5]),
];

/// Share of the width taken by the world list of the singleplayer world
/// selector
pub const FILL_FRAC_TWO: f32 = 0.53;

/// Interface sizes offered in the settings: `None` follows the window height
const SCALE_CHOICES: [Option<f64>; 4] = [None, Some(1.0), Some(1.25), Some(1.5)];
const AUTO_SCALE: ScaleMode = ScaleMode::RelativeToWindow(Vec2::new(1920.0, 1080.0));

#[cfg(feature = "singleplayer")]
#[derive(Clone)]
pub enum WorldChange {
    Name(String),
    Seed(u32),
    DayLength(f64),
    SizeX(u32),
    SizeY(u32),
    Scale(f64),
    MapKind(common::resources::MapKind),
    ErosionQuality(f32),
    DefaultGenOps,
}

#[cfg(feature = "singleplayer")]
impl WorldChange {
    pub fn apply(self, world: &mut crate::singleplayer::SingleplayerWorld) {
        let mut def = Default::default();
        let gen_opts = world.gen_opts.as_mut().unwrap_or(&mut def);
        match self {
            WorldChange::Name(name) => world.name = name,
            WorldChange::Seed(seed) => world.seed = seed,
            WorldChange::DayLength(d) => world.day_length = d,
            WorldChange::SizeX(s) => gen_opts.x_lg = s,
            WorldChange::SizeY(s) => gen_opts.y_lg = s,
            WorldChange::Scale(scale) => gen_opts.scale = scale,
            WorldChange::MapKind(kind) => gen_opts.map_kind = kind,
            WorldChange::ErosionQuality(q) => gen_opts.erosion_quality = q,
            WorldChange::DefaultGenOps => world.gen_opts = Some(Default::default()),
        }
    }
}

#[cfg(feature = "singleplayer")]
#[derive(Clone)]
pub enum WorldsChange {
    SetActive(Option<usize>),
    Delete(usize),
    Regenerate(usize),
    AddNew,
    CurrentWorldChange(WorldChange),
}

pub enum Event {
    LoginAttempt {
        server_address: String,
    },
    CancelLoginAttempt,
    ChangeLanguage(LanguageMetadata),
    #[cfg(feature = "singleplayer")]
    StartSingleplayer,
    #[cfg(feature = "singleplayer")]
    InitSingleplayer,
    #[cfg(feature = "singleplayer")]
    SinglePlayerChange(WorldsChange),
    Quit,
    AuthServerTrust(String, bool),
    DeleteServer {
        server_index: usize,
    },
    UseSecureService(bool),
    /// The selected server changed (saved as the default)
    SelectServer(String),
    OpenUrl(&'static str),
    SetUiScale(ScaleMode),
    SetFullscreen(bool),
    SetVolume {
        channel: Channel,
        volume: f32,
    },
    /// Sound off (`true`) or on
    SetMuted(bool),
}

/// Volume controls of the settings view
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Channel {
    Master,
    Music,
    Effects,
}

/// Shortest password of a new account. The login server sees only a hash of
/// the password, so the client checks this (docs/design/ACCOUNTS.md).
pub const PASSWORD_MIN: usize = 8;

/// What the login form does on a server with player accounts
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AuthMode {
    /// Log in to an existing account
    Login,
    /// Create an account, then log in
    Create,
}

pub struct LoginInfo {
    pub username: String,
    pub password: String,
    /// "Repeat password" of a new account
    pub repeat: String,
    pub mode: AuthMode,
    pub server: String,
    /// Text of the address field in the server view
    pub server_draft: String,
    pub use_secure_service: bool,
    pub secure_service_status: CredentialStatus,
}

/// What the panel shows. Only one exists at a time, so the size of the largest
/// variant does not matter (`allow`, not `expect`: without the singleplayer
/// feature the lint does not fire)
#[allow(clippy::large_enum_variant)]
pub enum View {
    Home,
    Servers,
    Settings,
    Credits {
        screen: credits::Screen,
    },
    #[cfg(feature = "singleplayer")]
    WorldSelector {
        screen: world_selector::Screen,
    },
}

/// Where the login stands
pub enum Phase {
    Idle,
    Connecting {
        stage: DetailedInitializationStage,
        /// Connection attempt after a refused one: (attempt, of)
        retry: Option<(u32, u32)>,
        singleplayer: bool,
    },
    /// The server announced a login server the player has not approved yet
    Trust {
        auth_server: String,
    },
}

/// Controls that keyboard focus can reach
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Focus {
    ChangeServer,
    NoticeA,
    NoticeB,
    Mode(usize),
    Name,
    Password,
    Repeat,
    Remember,
    Play,
    Cancel,
    Settings,
    Site,
    Quit,
    Back,
    Preset(usize),
    Saved(usize),
    DeleteSaved(usize),
    Address,
    UseAddress,
    Singleplayer,
    Credits,
    LangPrev,
    LangNext,
    Scale(usize),
    Display(usize),
    Mute,
    Volume(Channel, usize),
    TrustCancel,
    TrustAccept,
}

#[derive(Default)]
pub struct States {
    name: text_input::State,
    password: text_input::State,
    repeat: text_input::State,
    address: text_input::State,
    modes: [button::State; 2],
    remember: button::State,
    play: button::State,
    cancel: button::State,
    change_server: button::State,
    notice_a: button::State,
    notice_b: button::State,
    settings: button::State,
    site: button::State,
    quit: button::State,
    back: button::State,
    presets: [button::State; 2],
    saved: Vec<(button::State, button::State)>,
    use_address: button::State,
    singleplayer: button::State,
    credits: button::State,
    lang_prev: button::State,
    lang_next: button::State,
    scale: [button::State; SCALE_CHOICES.len()],
    display: [button::State; 2],
    mute: button::State,
    master: [button::State; 2],
    music: [button::State; 2],
    effects: [button::State; 2],
}

/// Buttons of the login server dialog, apart from the panel's
#[derive(Default)]
struct DialogStates {
    cancel: button::State,
    accept: button::State,
}

#[derive(Clone)]
pub enum Message {
    Username(String),
    Password(String),
    Repeat(String),
    Address(String),
    Mode(AuthMode),
    NameSubmitted,
    PasswordSubmitted,
    Play,
    CancelConnect,
    ProblemAction(ProblemAction),
    Remember(bool),
    ShowServers,
    ShowSettings,
    ShowCredits,
    Back,
    SelectServer(String),
    DeleteServer(usize),
    UseAddress,
    OpenUrl(&'static str),
    Quit,
    Language(isize),
    UiScale(usize),
    Fullscreen(bool),
    Volume {
        channel: Channel,
        delta: i32,
    },
    Mute(bool),
    TrustAccept,
    TrustDecline,
    #[cfg(feature = "singleplayer")]
    Singleplayer,
    #[cfg(feature = "singleplayer")]
    SingleplayerPlay,
    #[cfg(feature = "singleplayer")]
    WorldChanged(WorldsChange),
    #[cfg(feature = "singleplayer")]
    WorldCancelConfirmation,
    #[cfg(feature = "singleplayer")]
    WorldConfirmation(world_selector::Confirmation),
}

/// Settings the panel shows, read from the game settings every frame
#[derive(Default)]
struct Shown {
    saved: Vec<String>,
    scale_choice: Option<usize>,
    fullscreen: bool,
    master_volume: f32,
    music_volume: f32,
    effects_volume: f32,
    muted: bool,
    language: Option<usize>,
}

pub struct Controls {
    fonts: Fonts,
    imgs: Imgs,
    bg: widget::image::Handle,
    bg_focus: Vec2<f32>,
    i18n: LocalizationHandle,
    credits: Credits,
    client_version: String,

    // A server given on the command line cannot be changed in the menu
    server_locked: bool,
    login_info: LoginInfo,
    first_visit: bool,

    view: View,
    phase: Phase,
    problem: Option<Problem>,
    focus: FocusRing<Focus>,
    // Focus is drawn only after the keyboard was used (like :focus-visible on the web)
    keyboard: bool,
    states: States,
    dialog: DialogStates,
    // What the last frame showed (for keys handled between frames)
    shown: Shown,
    // Messages produced by keys, handled with the next frame's messages
    pending: Vec<Message>,

    statuses: Vec<Availability>,
    viewport: Vec2<f32>,
    physical: Vec2<u32>,
    time: f64,
}

impl Controls {
    fn new(
        fonts: Fonts,
        imgs: Imgs,
        bg: (widget::image::Handle, Vec2<f32>),
        i18n: LocalizationHandle,
        settings: &Settings,
        server: Option<String>,
    ) -> Self {
        let credits = Ron::<Credits>::load_expect_cloned("credits").into_inner();
        let server_locked = server.is_some();
        let first_visit = settings.networking.username.trim().is_empty();
        let login_info = LoginInfo {
            username: settings.networking.username.clone(),
            password: String::new(),
            repeat: String::new(),
            // Someone without a name yet most likely has no account either
            mode: if first_visit {
                AuthMode::Create
            } else {
                AuthMode::Login
            },
            server: server.unwrap_or_else(|| settings.networking.default_server.clone()),
            server_draft: String::new(),
            use_secure_service: settings.interface.use_secure_service,
            secure_service_status: CredentialStatus::Disabled,
        };
        let mut controls = Self {
            fonts,
            imgs,
            bg: bg.0,
            bg_focus: bg.1,
            i18n,
            credits,
            client_version: project::client_version(),
            server_locked,
            login_info,
            first_visit,
            view: View::Home,
            phase: Phase::Idle,
            problem: None,
            focus: FocusRing::default(),
            keyboard: false,
            states: States::default(),
            dialog: DialogStates::default(),
            shown: Shown::default(),
            pending: Vec::new(),
            statuses: project::PRESETS
                .iter()
                .map(|_| Availability::Checking)
                .collect(),
            viewport: Vec2::new(1600.0, 900.0),
            physical: Vec2::new(1920, 1080),
            time: 0.0,
        };
        controls.focus_form();
        controls
    }

    /// Put the text cursor where the player most likely types next
    fn focus_form(&mut self) {
        let target = if self.login_info.username.trim().is_empty() {
            Focus::Name
        } else {
            Focus::Password
        };
        self.set_focus(Some(target));
    }

    fn set_focus(&mut self, target: Option<Focus>) {
        self.focus.set(target);
        let st = &mut self.states;
        for (field, state) in [
            (Focus::Name, &mut st.name),
            (Focus::Password, &mut st.password),
            (Focus::Repeat, &mut st.repeat),
            (Focus::Address, &mut st.address),
        ] {
            if target == Some(field) {
                if !state.is_focused() {
                    *state = text_input::State::focused();
                    state.move_cursor_to_end();
                }
            } else {
                state.unfocus();
            }
        }
    }

    fn read_shown(&self, settings: &Settings, languages: &[LanguageMetadata]) -> Shown {
        let net = &settings.networking;
        Shown {
            saved: net
                .servers
                .iter()
                .filter(|s| !s.trim().is_empty() && project::preset_for(s).is_none())
                .cloned()
                .collect(),
            scale_choice: SCALE_CHOICES.iter().position(|c| match c {
                None => matches!(settings.interface.ui_scale, ScaleMode::RelativeToWindow(_)),
                Some(f) => settings.interface.ui_scale == ScaleMode::Absolute(*f),
            }),
            fullscreen: settings.graphics.fullscreen.enabled,
            master_volume: settings.audio.master_volume.volume,
            music_volume: settings.audio.music_volume.volume,
            effects_volume: settings.audio.sfx_volume.volume,
            muted: settings.audio.master_volume.muted,
            language: languages
                .iter()
                .position(|l| l.language_identifier == settings.language.selected_language),
        }
    }

    /// Does an interface size leave enough room for the menu in this window?
    fn scale_fits(&self) -> [bool; SCALE_CHOICES.len()] {
        SCALE_CHOICES.map(|choice| match choice {
            None => true,
            Some(f) => self.physical.y as f64 / (f * 1.2) >= layout::MIN_HEIGHT as f64,
        })
    }

    fn focus_order(&self, shown: &Shown) -> Vec<Focus> {
        let mut order = Vec::new();
        if let Phase::Trust { .. } = self.phase {
            return vec![Focus::TrustCancel, Focus::TrustAccept];
        }
        let connecting = matches!(self.phase, Phase::Connecting { .. });
        match &self.view {
            View::Home => {
                if connecting {
                    order.push(Focus::Cancel);
                } else {
                    if !self.server_locked {
                        order.push(Focus::ChangeServer);
                    }
                    let actions = match &self.problem {
                        Some(Problem::Field(_)) => 0,
                        Some(problem) => problem.actions().len(),
                        None => self.version_notice_shown() as usize,
                    };
                    order.extend([Focus::NoticeA, Focus::NoticeB].into_iter().take(actions));
                    if self.accounts() {
                        order.extend([Focus::Mode(0), Focus::Mode(1)]);
                    }
                    order.extend([Focus::Name, Focus::Password]);
                    // "Remember" is on the login form only (login.rs)
                    if self.creating() {
                        order.push(Focus::Repeat);
                    } else if self.show_remember() {
                        order.push(Focus::Remember);
                    }
                    order.push(Focus::Play);
                }
            },
            View::Servers => {
                order.push(Focus::Back);
                order.extend((0..project::PRESETS.len()).map(Focus::Preset));
                let shown_saved = shown.saved.len().min(if self.compact() { 1 } else { 3 });
                for k in shown.saved.len() - shown_saved..shown.saved.len() {
                    order.extend([Focus::Saved(k), Focus::DeleteSaved(k)]);
                }
                order.extend([Focus::Address, Focus::UseAddress]);
                #[cfg(feature = "singleplayer")]
                order.push(Focus::Singleplayer);
                order.push(Focus::Credits);
            },
            View::Settings => {
                order.extend([Focus::Back, Focus::LangPrev, Focus::LangNext]);
                let fits = self.scale_fits();
                order.extend(
                    (0..SCALE_CHOICES.len())
                        .filter(|i| fits[*i])
                        .map(Focus::Scale),
                );
                order.extend([Focus::Display(0), Focus::Display(1), Focus::Mute]);
                for channel in [Channel::Master, Channel::Music, Channel::Effects] {
                    order.extend([Focus::Volume(channel, 0), Focus::Volume(channel, 1)]);
                }
            },
            _ => return order,
        }
        if !connecting && !matches!(self.view, View::Settings) {
            order.push(Focus::Settings);
        }
        order.extend([Focus::Site, Focus::Quit]);
        order
    }

    /// The message a focused button sends on Enter or Space
    fn focus_message(&self, focus: Focus, shown: &Shown) -> Option<Message> {
        Some(match focus {
            Focus::ChangeServer => Message::ShowServers,
            Focus::Mode(i) => Message::Mode(if i == 0 {
                AuthMode::Login
            } else {
                AuthMode::Create
            }),
            Focus::NoticeA | Focus::NoticeB => {
                let i = (focus == Focus::NoticeB) as usize;
                match &self.problem {
                    Some(problem) => Message::ProblemAction(*problem.actions().get(i)?),
                    None => Message::OpenUrl(project::DOWNLOAD),
                }
            },
            Focus::Remember => Message::Remember(!self.login_info.use_secure_service),
            Focus::Play => Message::Play,
            Focus::Cancel => Message::CancelConnect,
            Focus::Settings => Message::ShowSettings,
            Focus::Site => Message::OpenUrl(project::SITE),
            Focus::Quit => Message::Quit,
            Focus::Back => Message::Back,
            Focus::Preset(i) => Message::SelectServer(project::PRESETS[i].address.to_owned()),
            Focus::Saved(k) => Message::SelectServer(shown.saved.get(k)?.clone()),
            Focus::DeleteSaved(k) => Message::DeleteServer(k),
            Focus::UseAddress => Message::UseAddress,
            #[cfg(feature = "singleplayer")]
            Focus::Singleplayer => Message::Singleplayer,
            #[cfg(not(feature = "singleplayer"))]
            Focus::Singleplayer => return None,
            Focus::Credits => Message::ShowCredits,
            Focus::LangPrev => Message::Language(-1),
            Focus::LangNext => Message::Language(1),
            Focus::Scale(i) => Message::UiScale(i),
            Focus::Display(i) => Message::Fullscreen(i == 1),
            Focus::Mute => Message::Mute(!shown.muted),
            Focus::Volume(channel, i) => Message::Volume {
                channel,
                delta: if i == 0 { -1 } else { 1 },
            },
            Focus::TrustCancel => Message::TrustDecline,
            Focus::TrustAccept => Message::TrustAccept,
            Focus::Name | Focus::Password | Focus::Repeat | Focus::Address => return None,
        })
    }

    /// Is the "your version differs" notice on the screen? (login::home_view
    /// decides the same)
    fn version_notice_shown(&self) -> bool {
        let Some(i) = project::PRESETS.iter().position(|p| {
            project::preset_for(&self.login_info.server).is_some_and(|q| q.id == p.id)
        }) else {
            return false;
        };
        matches!(self.statuses.get(i), Some(Availability::Known(status))
            if status.online
                && status.same_build_as_client() == Some(false)
                && status.version().is_some())
    }

    /// Is the server's login server one of the project's, with player
    /// accounts? Only there the form offers to create an account.
    fn accounts(&self) -> bool { project::preset_for(&self.login_info.server).is_some() }

    /// Does "Play" create an account?
    fn creating(&self) -> bool { self.accounts() && self.login_info.mode == AuthMode::Create }

    fn show_remember(&self) -> bool {
        self.login_info.secure_service_status > CredentialStatus::Disabled
    }

    fn compact(&self) -> bool { self.viewport.y < layout::COMPACT_HEIGHT }

    fn view(
        &mut self,
        settings: &Settings,
        dt: f32,
        #[cfg(feature = "singleplayer")] worlds: &crate::singleplayer::SingleplayerWorlds,
    ) -> Element<'_, Message> {
        self.time += dt as f64;
        let languages = i18n::list_localizations();
        let shown = self.read_shown(settings, &languages);

        // Keep the focus ring in step with what is on the screen and with mouse clicks
        // into text fields
        let order = self.focus_order(&shown);
        self.focus.set_order(order);
        for (field, state) in [
            (Focus::Name, &self.states.name),
            (Focus::Password, &self.states.password),
            (Focus::Repeat, &self.states.repeat),
            (Focus::Address, &self.states.address),
        ] {
            if state.is_focused() && self.focus.current() != Some(field) {
                self.focus.set(Some(field));
            }
        }
        self.states
            .saved
            .resize_with(shown.saved.len(), Default::default);

        self.shown = self.read_shown(settings, &languages);
        let compact = self.compact();
        let i18n = self.i18n.read();

        // Old screens that are not redesigned yet (docs/design/UI_ROADMAP.md)
        let legacy = match self.view {
            View::Credits { .. } => true,
            #[cfg(feature = "singleplayer")]
            View::WorldSelector { .. } => true,
            _ => false,
        };
        if legacy {
            let legacy_button = ds::choice_style(false, false);
            let content = match &mut self.view {
                View::Credits { screen } => {
                    screen.view(&self.fonts, &i18n, &self.credits, legacy_button)
                },
                #[cfg(feature = "singleplayer")]
                View::WorldSelector { screen } => {
                    screen.view(&self.fonts, &self.imgs, worlds, &i18n, legacy_button)
                },
                _ => unreachable!(),
            };
            return Container::new(content)
                .style(style::container::Style::Cover {
                    image: self.bg,
                    focus: self.bg_focus,
                    tint: vek::Rgba::new(150, 150, 150, 255),
                })
                .into();
        }

        let ctx = login::Ctx {
            fonts: &self.fonts,
            i18n: &i18n,
            focus: self.keyboard.then(|| self.focus.current()).flatten(),
            compact,
            time: self.time,
        };
        let data = login::Data {
            view: &self.view,
            phase: &self.phase,
            login: &self.login_info,
            problem: self.problem.as_ref(),
            statuses: &self.statuses,
            first_visit: self.first_visit,
            accounts: self.accounts(),
            server_locked: self.server_locked,
            show_remember: self.login_info.secure_service_status > CredentialStatus::Disabled,
            saved: &shown.saved,
            languages: &languages,
            language: shown.language,
            scale_choice: shown.scale_choice,
            scale_fits: {
                let physical = self.physical.y as f64;
                SCALE_CHOICES.map(|choice| match choice {
                    None => true,
                    Some(f) => physical / (f * 1.2) >= layout::MIN_HEIGHT as f64,
                })
            },
            fullscreen: shown.fullscreen,
            master_volume: shown.master_volume,
            music_volume: shown.music_volume,
            effects_volume: shown.effects_volume,
            muted: shown.muted,
            client_version: &self.client_version,
        };

        let (content, footer) = login::panel(&ctx, &mut self.states, &data);
        let screen = login::frame(
            content,
            footer,
            self.bg,
            self.bg_focus,
            self.viewport,
            compact,
        );

        match &self.phase {
            Phase::Trust { auth_server } => Overlay::new(
                login::trust_dialog(
                    &ctx,
                    auth_server,
                    &mut self.dialog.cancel,
                    &mut self.dialog.accept,
                ),
                screen,
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .into(),
            _ => screen,
        }
    }

    fn update(&mut self, message: Message, events: &mut Vec<Event>, settings: &Settings) {
        let languages = i18n::list_localizations();
        let shown = self.read_shown(settings, &languages);
        match message {
            Message::Username(value) => {
                self.login_info.username = value;
                self.clear_field_error(Field::Name);
            },
            Message::Password(value) => {
                self.login_info.password = value;
                self.clear_field_error(Field::Password);
                // A mismatch is about both fields
                if matches!(
                    &self.problem,
                    Some(Problem::Field(FieldError::RepeatMismatch))
                ) {
                    self.problem = None;
                }
            },
            Message::Repeat(value) => {
                self.login_info.repeat = value;
                self.clear_field_error(Field::Repeat);
            },
            Message::Address(value) => self.login_info.server_draft = value,
            Message::Mode(mode) => {
                if matches!(self.phase, Phase::Idle) && self.login_info.mode != mode {
                    self.login_info.mode = mode;
                    self.login_info.repeat.clear();
                    // Errors of the form belong to the other mode
                    if matches!(
                        &self.problem,
                        Some(Problem::Field(_) | Problem::NoRegistration)
                    ) {
                        self.problem = None;
                    }
                    if !self.keyboard {
                        self.focus_form();
                    }
                }
            },
            Message::NameSubmitted => self.set_focus(Some(Focus::Password)),
            Message::PasswordSubmitted => {
                if self.creating() {
                    self.set_focus(Some(Focus::Repeat));
                } else {
                    self.update(Message::Play, events, settings);
                }
            },
            Message::Play => {
                if !matches!(self.phase, Phase::Idle) || !matches!(self.view, View::Home) {
                    return;
                }
                match self.validate() {
                    Ok(()) => {
                        self.problem = None;
                        self.start_connecting(false);
                        events.push(Event::LoginAttempt {
                            server_address: self.login_info.server.trim().to_owned(),
                        });
                    },
                    Err(error) => {
                        let field = error.field();
                        self.problem = Some(Problem::Field(error));
                        self.set_focus(Some(field_focus(field)));
                    },
                }
            },
            Message::CancelConnect => {
                self.exit_connecting();
                events.push(Event::CancelLoginAttempt);
            },
            Message::ProblemAction(action) => match action {
                ProblemAction::Retry => {
                    self.problem = None;
                    self.update(Message::Play, events, settings);
                },
                ProblemAction::Download => events.push(Event::OpenUrl(project::DOWNLOAD)),
                ProblemAction::ChangeServer => self.update(Message::ShowServers, events, settings),
            },
            Message::Remember(value) => {
                self.login_info.use_secure_service = value;
                events.push(Event::UseSecureService(value));
            },
            Message::ShowServers => {
                if matches!(self.phase, Phase::Idle) && !self.server_locked {
                    self.login_info.server_draft =
                        if project::preset_for(&self.login_info.server).is_some() {
                            String::new()
                        } else {
                            self.login_info.server.clone()
                        };
                    self.view = View::Servers;
                    self.set_focus(None);
                }
            },
            Message::ShowSettings => {
                if matches!(self.phase, Phase::Idle) {
                    self.view = View::Settings;
                    self.set_focus(None);
                }
            },
            Message::ShowCredits => {
                self.view = View::Credits {
                    screen: credits::Screen::new(),
                };
            },
            Message::Back => {
                let from_servers = matches!(self.view, View::Servers);
                self.view = View::Home;
                self.set_focus(if from_servers {
                    Some(Focus::ChangeServer)
                } else {
                    Some(Focus::Settings)
                });
                if !self.keyboard {
                    self.focus_form();
                }
            },
            Message::SelectServer(address) => {
                if self.login_info.server.trim() != address.trim() {
                    self.problem = None;
                }
                self.login_info.server = address.clone();
                events.push(Event::SelectServer(address));
                self.view = View::Home;
                self.focus_form();
            },
            Message::DeleteServer(k) => {
                if let Some(address) = shown.saved.get(k)
                    && let Some(server_index) = settings
                        .networking
                        .servers
                        .iter()
                        .position(|s| s == address)
                {
                    events.push(Event::DeleteServer { server_index });
                    self.set_focus(Some(Focus::Address));
                }
            },
            Message::UseAddress => {
                let address = self.login_info.server_draft.trim().to_owned();
                if !address.is_empty() {
                    self.update(Message::SelectServer(address), events, settings);
                }
            },
            Message::OpenUrl(url) => events.push(Event::OpenUrl(url)),
            Message::Quit => events.push(Event::Quit),
            Message::Language(delta) => {
                if !languages.is_empty() {
                    let n = languages.len() as isize;
                    let current = shown.language.unwrap_or(0) as isize;
                    let next = (current + delta).rem_euclid(n) as usize;
                    let mut languages = languages;
                    events.push(Event::ChangeLanguage(languages.swap_remove(next)));
                }
            },
            Message::UiScale(i) => {
                if self.scale_fits()[i] {
                    let mode = match SCALE_CHOICES[i] {
                        None => AUTO_SCALE,
                        Some(f) => ScaleMode::Absolute(f),
                    };
                    events.push(Event::SetUiScale(mode));
                }
            },
            Message::Fullscreen(enabled) => events.push(Event::SetFullscreen(enabled)),
            Message::Volume { channel, delta } => {
                let current = match channel {
                    Channel::Master => shown.master_volume,
                    Channel::Music => shown.music_volume,
                    Channel::Effects => shown.effects_volume,
                };
                let volume = ((current * 10.0).round() + delta as f32).clamp(0.0, 10.0) / 10.0;
                events.push(Event::SetVolume { channel, volume });
            },
            Message::Mute(muted) => events.push(Event::SetMuted(muted)),
            msg @ (Message::TrustAccept | Message::TrustDecline) => {
                if let Phase::Trust { auth_server } = &mut self.phase {
                    let auth_server = std::mem::take(auth_server);
                    let accepted = matches!(msg, Message::TrustAccept);
                    self.phase = Phase::Connecting {
                        stage: DetailedInitializationStage::StartingMultiplayer,
                        retry: None,
                        singleplayer: false,
                    };
                    self.set_focus(Some(Focus::Cancel));
                    events.push(Event::AuthServerTrust(auth_server, accepted));
                }
            },
            #[cfg(feature = "singleplayer")]
            Message::Singleplayer => {
                self.view = View::WorldSelector {
                    screen: world_selector::Screen::default(),
                };
                events.push(Event::InitSingleplayer);
            },
            #[cfg(feature = "singleplayer")]
            Message::SingleplayerPlay => {
                self.view = View::Home;
                self.problem = None;
                self.start_connecting(true);
                events.push(Event::StartSingleplayer);
            },
            #[cfg(feature = "singleplayer")]
            Message::WorldChanged(change) => {
                if let WorldsChange::Delete(_) | WorldsChange::Regenerate(_) = change
                    && let View::WorldSelector {
                        screen: world_selector::Screen { confirmation, .. },
                    } = &mut self.view
                {
                    *confirmation = None;
                }
                events.push(Event::SinglePlayerChange(change))
            },
            #[cfg(feature = "singleplayer")]
            Message::WorldCancelConfirmation => {
                if let View::WorldSelector {
                    screen: world_selector::Screen { confirmation, .. },
                } = &mut self.view
                {
                    *confirmation = None;
                }
            },
            #[cfg(feature = "singleplayer")]
            Message::WorldConfirmation(new_confirmation) => {
                if let View::WorldSelector {
                    screen: world_selector::Screen { confirmation, .. },
                } = &mut self.view
                {
                    *confirmation = Some(new_confirmation);
                }
            },
        }
    }

    /// Check the form before connecting. Project servers use the rule of their
    /// login server (3 to 32 Latin letters, digits, _ and -) and, for a new
    /// account, a password of `PASSWORD_MIN` characters typed twice; other
    /// servers the game's own name rule.
    fn validate(&self) -> Result<(), FieldError> {
        let name = self.login_info.username.trim();
        let preset = project::preset_for(&self.login_info.server).is_some();
        if name.is_empty() {
            return Err(FieldError::NameEmpty);
        }
        match common::comp::Player::alias_validate(name) {
            Err(common::comp::AliasError::ForbiddenCharacters) => {
                return Err(FieldError::NameChars);
            },
            Err(common::comp::AliasError::TooLong) => {
                return Err(FieldError::NameLong(common::comp::MAX_ALIAS_LEN));
            },
            Ok(()) => {},
        }
        if preset {
            if !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            {
                return Err(FieldError::NameChars);
            }
            if name.chars().count() < 3 {
                return Err(FieldError::NameShort(3));
            }
            if name.chars().count() > 32 {
                return Err(FieldError::NameLong(32));
            }
            if self.login_info.password.is_empty() {
                return Err(FieldError::PasswordEmpty);
            }
            if self.creating() {
                if self.login_info.password.chars().count() < PASSWORD_MIN {
                    return Err(FieldError::PasswordShort(PASSWORD_MIN));
                }
                if self.login_info.repeat.is_empty() {
                    return Err(FieldError::RepeatEmpty);
                }
                if self.login_info.repeat != self.login_info.password {
                    return Err(FieldError::RepeatMismatch);
                }
            }
        }
        Ok(())
    }

    /// Typing into a field clears the error shown under it
    fn clear_field_error(&mut self, field: Field) {
        if matches!(&self.problem, Some(Problem::Field(e)) if e.field() == field) {
            self.problem = None;
        }
    }

    fn start_connecting(&mut self, singleplayer: bool) {
        self.phase = Phase::Connecting {
            stage: if singleplayer {
                #[cfg(feature = "singleplayer")]
                {
                    DetailedInitializationStage::Singleplayer
                }
                #[cfg(not(feature = "singleplayer"))]
                {
                    DetailedInitializationStage::StartingMultiplayer
                }
            } else {
                DetailedInitializationStage::StartingMultiplayer
            },
            retry: None,
            singleplayer,
        };
        self.set_focus(Some(Focus::Cancel));
    }

    fn exit_connecting(&mut self) {
        if !matches!(self.phase, Phase::Idle) {
            self.phase = Phase::Idle;
            self.view = View::Home;
            self.focus_form();
        }
    }

    /// Show a state of the screen without a server, for the visual check of
    /// states that are hard to produce on purpose
    /// (docs/design/SCREEN_STANDARDS.md, "Visual check"):
    /// `VELOREN_LOGIN_PREVIEW=problem:
    /// version|unreachable|timeout|auth-down|rate|banned|full|
    /// not-found|lost|other|kicked|wrong-password|name-reserved|name-taken|
    /// no-account|password-short|repeat-mismatch|no-registration`, `trust`,
    /// `connecting`, `graphics`, `servers`, `settings`, `first-visit`,
    /// `remember`, `login` and `create` (mode of the form); several separated
    /// by commas. It changes only what is displayed.
    fn preview(&mut self, what: &str) {
        let problem = |kind: &str| -> Option<Problem> {
            Some(match kind {
                "version" => Problem::Version(Some("0.1.0".to_owned())),
                "unreachable" => Problem::Unreachable,
                "timeout" => Problem::Timeout,
                "auth-down" => Problem::AuthDown,
                "rate" => Problem::RateLimited(Some(5)),
                "banned" => Problem::Banned {
                    reason: "Griefing near the spawn town.".to_owned(),
                    until: Some("2026-12-14 18:00".to_owned()),
                },
                "full" => Problem::Full,
                "not-found" => Problem::NotFound,
                "lost" => Problem::Lost,
                "other" => Problem::Other,
                "kicked" => Problem::Kicked("Server restart for an update.".to_owned()),
                "wrong-password" => Problem::Field(FieldError::PasswordWrong),
                "name-reserved" => Problem::Field(FieldError::NameReserved),
                "name-taken" => Problem::Field(FieldError::NameTaken),
                "no-account" => Problem::Field(FieldError::NoAccount),
                "password-short" => Problem::Field(FieldError::PasswordShort(PASSWORD_MIN)),
                "repeat-mismatch" => Problem::Field(FieldError::RepeatMismatch),
                "no-registration" => Problem::NoRegistration,
                _ => return None,
            })
        };
        for what in what.split(',') {
            match what.split_once(':') {
                Some(("problem", kind)) => self.problem = problem(kind),
                _ => match what {
                    "remember" => {
                        self.login_info.secure_service_status = CredentialStatus::Ready;
                    },
                    "first-visit" => self.first_visit = true,
                    "login" => self.login_info.mode = AuthMode::Login,
                    "create" => self.login_info.mode = AuthMode::Create,
                    "trust" => {
                        self.phase = Phase::Trust {
                            auth_server: "https://auth.example.org".to_owned(),
                        };
                        self.set_focus(Some(Focus::TrustCancel));
                    },
                    "connecting" => self.start_connecting(false),
                    "graphics" => {
                        self.start_connecting(false);
                        if let Phase::Connecting { stage, .. } = &mut self.phase {
                            *stage = DetailedInitializationStage::CreatingRenderPipeline(37, 112);
                        }
                    },
                    "servers" => self.view = View::Servers,
                    "settings" => self.view = View::Settings,
                    _ => tracing::warn!(%what, "Unknown VELOREN_LOGIN_PREVIEW"),
                },
            }
        }
    }

    /// Escape: close the dialog, cancel, or go back
    fn escape(&mut self) {
        match (&self.phase, &self.view) {
            (Phase::Trust { .. }, _) => self.pending.push(Message::TrustDecline),
            (Phase::Connecting { .. }, _) => self.pending.push(Message::CancelConnect),
            (_, View::Servers | View::Settings) => self.pending.push(Message::Back),
            (_, View::Credits { .. }) => self.view = View::Home,
            _ => {
                if self.problem.is_some() {
                    self.problem = None;
                }
            },
        }
    }
}

pub struct MainMenuUi {
    ui: Ui,
    controls: Controls,
    bg_img_spec: &'static str,
    runtime: Arc<Runtime>,
    watchers: Vec<StatusWatcher>,
    /// Scale mode chosen by the player; the menu may use a smaller one to fit
    /// the window
    scale_mode: ScaleMode,
}

impl MainMenuUi {
    pub fn new(global_state: &mut GlobalState) -> Self {
        let i18n = &global_state.i18n.read();
        // TODO: don't add default font twice
        let font = load_font(&i18n.fonts().get("cyri").unwrap().asset_key);

        let mut ui = Ui::new(
            &mut global_state.window,
            font,
            global_state.settings.interface.ui_scale,
        )
        .unwrap();

        let fonts = Fonts::load(i18n.fonts(), &mut ui).expect("Impossible to load fonts");

        // The first visit shows the picture of the project site; later visits vary
        let first_visit = global_state.settings.networking.username.trim().is_empty();
        let (bg_img_spec, focus) = if first_visit {
            BACKDROPS[0]
        } else {
            *BACKDROPS.choose(&mut rng()).unwrap()
        };
        let bg_img = Image::load_expect(bg_img_spec).read().to_image();
        let mut controls = Controls::new(
            fonts,
            Imgs::load(&mut ui).expect("Failed to load images"),
            (
                ui.add_graphic(Graphic::Image(bg_img, None)),
                Vec2::from(focus),
            ),
            global_state.i18n,
            &global_state.settings,
            global_state.args.server.clone(),
        );
        if let Ok(preview) = std::env::var("VELOREN_LOGIN_PREVIEW") {
            controls.preview(&preview);
        }

        Self {
            ui,
            controls,
            bg_img_spec,
            runtime: Arc::clone(&global_state.tokio_runtime),
            watchers: Vec::new(),
            scale_mode: global_state.settings.interface.ui_scale,
        }
    }

    pub fn bg_img_spec(&self) -> &'static str { self.bg_img_spec }

    pub fn username(&self) -> String { self.controls.login_info.username.clone() }

    /// Login server and player name to look up a remembered password for
    pub fn credential_lookup(&self) -> Option<(String, String)> {
        let preset = project::preset_for(&self.controls.login_info.server)?;
        let username = self.controls.login_info.username.trim();
        (!username.is_empty()).then(|| (preset.auth_servers[0].to_owned(), username.to_owned()))
    }

    pub fn update_secure_service_status(&mut self, status: CredentialStatus) {
        self.controls.login_info.secure_service_status = status;
    }

    /// A remembered password arrived: use it unless the player already typed
    /// one
    pub fn set_password(&mut self, password: String) {
        if self.controls.login_info.password.is_empty() {
            self.controls.login_info.password = password;
        }
    }

    /// Credentials for the login server the game server asked for
    pub fn credentials(&self, with_password: bool) -> Credentials {
        let username = self.controls.login_info.username.trim().to_owned();
        let password = self.controls.login_info.password.clone();
        if !with_password {
            Credentials::Username(username)
        } else if self.controls.creating() {
            Credentials::NewAccount(username, password)
        } else {
            Credentials::UsernamePassword(username, password)
        }
    }

    pub fn update_language(&mut self, i18n: LocalizationHandle, _settings: &Settings) {
        self.controls.i18n = i18n;
        let i18n = &i18n.read();
        let font = load_font(&i18n.fonts().get("cyri").unwrap().asset_key);
        self.ui.clear_fonts(font);
        self.controls.fonts =
            Fonts::load(i18n.fonts(), &mut self.ui).expect("Impossible to load fonts!");
    }

    pub fn auth_trust_prompt(&mut self, auth_server: String) {
        if matches!(self.controls.phase, Phase::Connecting { .. }) {
            self.controls.phase = Phase::Trust { auth_server };
            self.controls.set_focus(Some(Focus::TrustCancel));
        }
    }

    /// A connection attempt failed and another one starts
    pub fn retrying(&mut self, attempt: u32, of: u32) {
        if let Phase::Connecting { retry, .. } = &mut self.controls.phase {
            *retry = Some((attempt, of));
        }
    }

    /// The login failed: back to the form with what went wrong
    pub fn show_problem(&mut self, problem: Problem) {
        self.controls.exit_connecting();
        if let Problem::Field(error) = &problem {
            // A wrong password is of no use in a masked field: clear it for retyping
            if *error == FieldError::PasswordWrong {
                self.controls.login_info.password.clear();
            }
            self.controls.set_focus(Some(field_focus(error.field())));
        } else if !problem.actions().is_empty() {
            self.controls.set_focus(Some(Focus::NoticeA));
        }
        self.controls.problem = Some(problem);
    }

    /// A message from another part of the game, e.g. why the last session ended
    pub fn show_info(&mut self, msg: String) { self.show_problem(Problem::Message(msg)); }

    pub fn update_stage(&mut self, new_stage: DetailedInitializationStage) {
        tracing::trace!(?new_stage, "Updating stage");
        if let Phase::Connecting { stage, retry, .. } = &mut self.controls.phase {
            if !matches!(
                new_stage,
                DetailedInitializationStage::Client(client::ClientInitStage::ConnectionEstablish)
            ) {
                *retry = None;
            }
            *stage = new_stage;
        }
    }

    /// The game was entered: stop asking for server status until the menu shows
    /// again
    pub fn connected(&mut self) {
        self.controls.exit_connecting();
        self.controls.problem = None;
        // The account exists now: next time the form logs in to it
        self.controls.login_info.mode = AuthMode::Login;
        self.controls.login_info.repeat.clear();
        self.watchers.clear();
    }

    pub fn cancel_connection(&mut self) { self.controls.exit_connecting(); }

    pub fn handle_event(&mut self, event: window::Event) -> bool {
        match event {
            // Pass events to ui.
            window::Event::IcedUi(event) => {
                self.handle_ui_event(event);
                true
            },
            window::Event::ScaleFactorChanged(s) => {
                self.ui.scale_factor_changed(s);
                false
            },
            _ => false,
        }
    }

    pub fn handle_ui_event(&mut self, event: ui::ice::Event) {
        use iced::{keyboard, mouse};
        let c = &mut self.controls;
        match &event {
            iced::Event::Keyboard(keyboard::Event::KeyPressed {
                key_code,
                modifiers,
            }) => match key_code {
                keyboard::KeyCode::Tab => {
                    c.keyboard = true;
                    let next = c.focus.step(modifiers.shift);
                    c.set_focus(next);
                    return;
                },
                keyboard::KeyCode::Escape => {
                    c.keyboard = true;
                    c.escape();
                    return;
                },
                keyboard::KeyCode::Enter
                | keyboard::KeyCode::NumpadEnter
                | keyboard::KeyCode::Space => {
                    let enter = *key_code != keyboard::KeyCode::Space;
                    match c.focus.current() {
                        // Text fields handle these keys themselves
                        Some(Focus::Name | Focus::Password | Focus::Repeat | Focus::Address) => {},
                        Some(focus) => {
                            c.keyboard = true;
                            if let Some(msg) = c.focus_message(focus, &c.shown) {
                                c.pending.push(msg);
                            }
                            return;
                        },
                        // Nothing focused: Enter plays from the login form
                        None if enter
                            && matches!(c.view, View::Home)
                            && matches!(c.phase, Phase::Idle) =>
                        {
                            c.pending.push(Message::Play);
                            return;
                        },
                        None => {},
                    }
                },
                _ => {},
            },
            iced::Event::Mouse(mouse::Event::ButtonPressed(_)) => {
                c.keyboard = false;
                if !matches!(
                    c.focus.current(),
                    Some(Focus::Name | Focus::Password | Focus::Repeat | Focus::Address)
                ) {
                    c.focus.set(None);
                }
            },
            _ => {},
        }

        self.ui.handle_event(event);
    }

    pub fn set_scale_mode(&mut self, scale_mode: ui::ScaleMode) {
        self.scale_mode = scale_mode;
        self.ui.set_scaling_mode(scale_mode);
    }

    /// Use the player's interface size unless the menu would not fit the window
    /// with it
    fn fit_scale(&mut self) {
        let physical = self.ui.physical_resolution();
        let factor = match self.scale_mode {
            ScaleMode::Absolute(f) => f * 1.2,
            ScaleMode::RelativeToWindow(dims) => physical.y as f64 / dims.y * 1.2,
            ScaleMode::DpiFactor => 1.2,
        };
        let fits = physical.y as f64 / factor >= layout::MIN_HEIGHT as f64;
        let mode = if fits {
            self.scale_mode
        } else {
            ScaleMode::RelativeToWindow(Vec2::new(1920.0, layout::MIN_HEIGHT as f64 * 1.2))
        };
        self.ui.set_scaling_mode(mode);
    }

    pub fn maintain(&mut self, global_state: &mut GlobalState, dt: Duration) -> Vec<Event> {
        let mut events = Vec::new();

        // Server status: asked while the menu is shown
        if self.watchers.is_empty() {
            self.watchers = project::PRESETS
                .iter()
                .map(|p| StatusWatcher::new(p.status_url, &self.runtime))
                .collect();
        }
        for (watcher, status) in self.watchers.iter_mut().zip(&mut self.controls.statuses) {
            watcher.poll();
            *status = watcher.availability().clone();
        }

        self.fit_scale();
        self.controls.viewport = self.ui.scaled_resolution();
        self.controls.physical = self.ui.physical_resolution();

        #[cfg(feature = "singleplayer")]
        let worlds_default = crate::singleplayer::SingleplayerWorlds::default();
        #[cfg(feature = "singleplayer")]
        let worlds = global_state
            .singleplayer
            .as_init()
            .unwrap_or(&worlds_default);

        let pending = std::mem::take(&mut self.controls.pending);
        for message in pending {
            self.controls
                .update(message, &mut events, &global_state.settings);
        }

        let (messages, _) = self.ui.maintain(
            self.controls.view(
                &global_state.settings,
                dt.as_secs_f32(),
                #[cfg(feature = "singleplayer")]
                worlds,
            ),
            global_state.window.renderer_mut(),
            None,
            &mut global_state.clipboard,
        );

        messages.into_iter().for_each(|message| {
            self.controls
                .update(message, &mut events, &global_state.settings)
        });

        events
    }

    pub fn render<'a>(&'a self, drawer: &mut UiDrawer<'_, 'a>) { self.ui.render(drawer); }
}

/// The control to put the cursor in for an error of a field
fn field_focus(field: Field) -> Focus {
    match field {
        Field::Name => Focus::Name,
        Field::Password => Focus::Password,
        Field::Repeat => Focus::Repeat,
    }
}

/// A background for screens that follow the menu (e.g. the server info screen)
pub fn rand_bg_image_spec() -> &'static str { BACKDROPS.choose(&mut rng()).unwrap().0 }
