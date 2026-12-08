//! Views of the login screen, built from the design system
//! (voxygen/src/ui/ice/design): a solid "earth" panel on the left with
//! everything the player needs, the world on the right (docs/design/
//! SCREEN_STANDARDS.md, "Login screen"; concept B in docs/design/CONCEPTS.md).

use super::{
    AuthMode, Channel, Focus, LoginInfo, Message, Phase, SCALE_CHOICES, States, View,
    problem::{Field, Problem, ProblemAction},
};
use crate::{
    menu::main::{DetailedInitializationStage, project, status::Availability},
    ui::{
        fonts::IcedFonts as Fonts,
        ice::{
            Element, IcedRenderer,
            design::{
                self as ds, Below, ButtonKind, FieldOptions, Segment, Tone, color, icons, layout,
                size, space, text,
            },
            style,
            widget::{PixelIcon, image},
        },
    },
};
use client::ClientInitStage;
use i18n::{LanguageMetadata, Localization, fluent_args};
use iced::{Align, Column, Container, HorizontalAlignment, Length, Row, Space, Text};
use vek::{Rgba, Vec2};

/// What the views need to know besides their widget states
pub struct Ctx<'a> {
    pub fonts: &'a Fonts,
    pub i18n: &'a Localization,
    /// Control with keyboard focus, if focus is shown
    pub focus: Option<Focus>,
    pub compact: bool,
    pub time: f64,
}

impl Ctx<'_> {
    fn focused(&self, target: Focus) -> bool { self.focus == Some(target) }

    fn t(&self, key: &str) -> String { self.i18n.get_msg(key).into_owned() }
}

/// Everything shown on the panel
pub struct Data<'d> {
    pub view: &'d View,
    pub phase: &'d Phase,
    pub login: &'d LoginInfo,
    pub problem: Option<&'d Problem>,
    pub statuses: &'d [Availability],
    pub first_visit: bool,
    /// The server's login server has player accounts: the form can create one
    pub accounts: bool,
    pub server_locked: bool,
    pub show_remember: bool,
    pub saved: &'d [String],
    pub languages: &'d [LanguageMetadata],
    pub language: Option<usize>,
    pub scale_choice: Option<usize>,
    pub scale_fits: [bool; SCALE_CHOICES.len()],
    pub fullscreen: bool,
    pub master_volume: f32,
    pub music_volume: f32,
    pub effects_volume: f32,
    pub muted: bool,
    pub client_version: &'d str,
}

/// Which server the panel talks about
enum Target {
    Preset(usize),
    Custom(String),
    Singleplayer,
}

fn target(data: &Data) -> Target {
    if matches!(data.phase, Phase::Connecting {
        singleplayer: true,
        ..
    }) {
        return Target::Singleplayer;
    }
    match project::PRESETS
        .iter()
        .position(|p| project::preset_for(&data.login.server).is_some_and(|q| q.id == p.id))
    {
        Some(i) => Target::Preset(i),
        None => Target::Custom(data.login.server.trim().to_owned()),
    }
}

// ---------------------------------------------------------------------------------------------
// Frame: panel, its stepped edge, the world

/// Width of the panel for a screen width (UI units)
pub fn panel_width(screen_width: f32) -> u16 {
    (screen_width * 0.46).clamp(420.0, layout::PANEL as f32) as u16
}

/// The whole screen: the panel with `content` and `footer`, and the world
/// picture
pub fn frame<'a>(
    content: Element<'a, Message>,
    footer: Element<'a, Message>,
    bg: image::Handle,
    bg_focus: Vec2<f32>,
    viewport: Vec2<f32>,
    compact: bool,
) -> Element<'a, Message> {
    let (pad_v, pad_h, pad_b) = if compact {
        (space::M, space::XL + 8, space::XS)
    } else {
        (space::XL, layout::PANEL_PAD, space::L)
    };
    // The panel's padding leaves room on the left for the surface of quiet buttons
    // (footer, "Back"), so that their labels line up with the content; views
    // indent the rest by `INDENT`.
    let panel = Container::new(
        // The gap keeps the focus ring and hover surface of the footer off the last control
        Column::with_children(vec![
            Container::new(content).height(Length::Fill).into(),
            footer,
        ])
        .spacing(if compact { space::XS } else { space::M })
        .height(Length::Fill),
    )
    .padding([pad_v, pad_h, pad_b, pad_h - space::S])
    .width(Length::Units(panel_width(viewport.x)))
    .height(Length::Fill)
    .style(style::container::Style::Gradient {
        top: color::EARTH,
        bottom: color::SOIL,
    });

    let world = Container::new(
        Row::with_children(vec![
            cliff_edge(),
            Space::new(Length::Fill, Length::Fill).into(),
        ])
        .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .style(style::container::Style::Cover {
        image: bg,
        focus: bg_focus,
        tint: Rgba::white(),
    });

    Row::with_children(vec![panel.into(), world.into()])
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// The panel ends in a stepped "cliff" of voxels instead of a straight line
fn cliff_edge<'a>() -> Element<'a, Message> {
    // Steps in units of 8; a fixed pattern, so the edge never jumps between frames.
    const STEPS: [u16; 18] = [1, 2, 2, 1, 0, 1, 3, 2, 1, 1, 0, 2, 3, 2, 1, 2, 1, 0];
    let n = STEPS.len() as f32;
    Column::with_children(
        STEPS
            .iter()
            .enumerate()
            .map(|(i, &w)| {
                let t = (i as f32 + 0.5) / n;
                let c = Rgba::<f32>::lerp(
                    color::EARTH.map(|e| e as f32),
                    color::SOIL.map(|e| e as f32),
                    t,
                )
                .map(|e| e.round() as u8);
                let block: Element<'a, Message> = if w == 0 {
                    Space::new(Length::Units(0), Length::Fill).into()
                } else {
                    Container::new(Space::new(Length::Fill, Length::Fill))
                        .width(Length::Units(w * 8))
                        .height(Length::Fill)
                        .style(style::container::Style::color(c))
                        .into()
                };
                Container::new(block).height(Length::FillPortion(1)).into()
            })
            .collect(),
    )
    .width(Length::Units(24))
    .height(Length::Fill)
    .into()
}

// ---------------------------------------------------------------------------------------------
// Panel contents

pub fn panel<'a>(
    ctx: &Ctx,
    st: &'a mut States,
    data: &Data,
) -> (Element<'a, Message>, Element<'a, Message>) {
    let States {
        name,
        password,
        repeat,
        address,
        modes,
        remember,
        play,
        cancel,
        change_server,
        notice_a,
        notice_b,
        settings,
        site,
        quit,
        back,
        presets,
        saved,
        use_address,
        singleplayer,
        credits,
        lang_prev,
        lang_next,
        scale,
        display,
        mute,
        master,
        music,
        effects,
        ..
    } = st;

    let connecting = matches!(data.phase, Phase::Connecting { .. } | Phase::Trust { .. });
    let footer = footer(ctx, settings, site, quit, data, connecting);

    let content = match data.view {
        View::Servers => servers_view(
            ctx,
            data,
            back,
            presets,
            saved,
            address,
            use_address,
            singleplayer,
            credits,
        ),
        View::Settings => settings_view(ctx, data, SettingsStates {
            back,
            lang_prev,
            lang_next,
            scale,
            display,
            mute,
            volume: [master, music, effects],
        }),
        _ => home_view(ctx, data, HomeStates {
            name,
            password,
            repeat,
            modes,
            remember,
            play,
            cancel,
            change_server,
            notice_a,
            notice_b,
        }),
    };
    (content, footer)
}

fn footer<'a>(
    ctx: &Ctx,
    settings: &'a mut iced::button::State,
    site: &'a mut iced::button::State,
    quit: &'a mut iced::button::State,
    data: &Data,
    connecting: bool,
) -> Element<'a, Message> {
    let fonts = ctx.fonts;
    let in_settings = matches!(data.view, View::Settings);
    let footer_height = Length::Units(if ctx.compact {
        size::CONTROL_COMPACT
    } else {
        size::CONTROL
    });
    let buttons = Row::with_children(vec![
        ds::button(
            settings,
            ButtonKind::Quiet,
            &ctx.t("login-settings"),
            Some(icons::SETTINGS),
            fonts,
            ctx.focused(Focus::Settings),
            (!connecting && !in_settings).then_some(Message::ShowSettings),
        )
        .height(footer_height)
        .into(),
        ds::button(
            site,
            ButtonKind::Quiet,
            &ctx.t("login-site"),
            Some(icons::GLOBE),
            fonts,
            ctx.focused(Focus::Site),
            Some(Message::OpenUrl(project::SITE)),
        )
        .height(footer_height)
        .into(),
        Space::new(Length::Fill, Length::Shrink).into(),
        ds::button(
            quit,
            ButtonKind::Quiet,
            &ctx.t("login-quit"),
            Some(icons::QUIT),
            fonts,
            ctx.focused(Focus::Quit),
            Some(Message::Quit),
        )
        .height(footer_height)
        .into(),
    ])
    .spacing(space::XXS)
    .align_items(Align::Center);
    buttons.into()
}

/// "Version 0.1.1", at the end of the title row
fn version_caption(ctx: &Ctx, data: &Data) -> Text<IcedRenderer> {
    ds::caption(
        &ctx.i18n.get_msg_ctx(
            "login-version",
            &fluent_args! { "version" => data.client_version },
        ),
        ctx.fonts,
    )
    .color(color::iced(color::BONE_FAINT))
}

struct HomeStates<'a> {
    name: &'a mut iced::text_input::State,
    password: &'a mut iced::text_input::State,
    repeat: &'a mut iced::text_input::State,
    modes: &'a mut [iced::button::State; 2],
    remember: &'a mut iced::button::State,
    play: &'a mut iced::button::State,
    cancel: &'a mut iced::button::State,
    change_server: &'a mut iced::button::State,
    notice_a: &'a mut iced::button::State,
    notice_b: &'a mut iced::button::State,
}

fn home_view<'a>(ctx: &Ctx, data: &Data, st: HomeStates<'a>) -> Element<'a, Message> {
    let fonts = ctx.fonts;
    let target = target(data);
    let connecting = matches!(data.phase, Phase::Connecting { .. } | Phase::Trust { .. });

    // Title
    // The version is up by the title, where a row has room: the bottom of the panel
    // is kept for the form
    let mut col: Vec<Element<'a, Message>> = Vec::new();
    if ctx.compact {
        col.push(
            Row::with_children(vec![
                ds::title(project::NAME, fonts).width(Length::Fill).into(),
                version_caption(ctx, data).into(),
            ])
            .align_items(Align::Center)
            .spacing(space::S)
            .into(),
        );
    } else {
        // The version ends the tagline's row: under the title, out of its way
        col.push(
            Column::with_children(vec![
                ds::display(project::NAME, fonts).into(),
                Row::with_children(vec![
                    Text::new(ctx.t("login-tagline"))
                        .font(fonts.ui_text.id)
                        .size(fonts.ui_text.scale(text::LEAD))
                        .color(color::iced(color::BONE_DIM))
                        .width(Length::Fill)
                        .into(),
                    version_caption(ctx, data).into(),
                ])
                .align_items(Align::Center)
                .spacing(space::S)
                .into(),
            ])
            .spacing(space::XXS)
            .into(),
        );
    }
    // Layout: title and server at the top, the form (or the progress) at the
    // bottom. Whatever arrives later (status notices, problems) goes into the
    // flexible middle, so nothing that is already on the screen moves
    // (docs/design/SCREEN_STANDARDS.md, "Asynchronous data").
    col.push(
        Space::new(
            Length::Shrink,
            Length::Units(if ctx.compact { space::S } else { space::L }),
        )
        .into(),
    );

    // Server: status and name
    col.push(server_block(
        ctx,
        data,
        &target,
        st.change_server,
        connecting,
    ));
    col.push(
        Space::new(
            Length::Shrink,
            Length::Units(if ctx.compact { space::S } else { space::L }),
        )
        .into(),
    );

    if connecting {
        col.push(Space::new(Length::Shrink, Length::Fill).into());
        col.push(progress_block(ctx, data, st.cancel));
        return indent(Column::with_children(col).height(Length::Fill));
    }

    // What went wrong or needs attention
    let preset = matches!(target, Target::Preset(_));
    let creating = data.accounts && data.login.mode == AuthMode::Create;
    let field_error = match data.problem {
        Some(Problem::Field(e)) => Some(e),
        _ => None,
    };
    if let Some(problem) = data.problem.filter(|p| !matches!(p, Problem::Field(_))) {
        let (title, body) = problem.text(ctx.i18n, data.client_version);
        let mut states = [Some(st.notice_a), Some(st.notice_b)].into_iter();
        let actions: Vec<Element<'a, Message>> = problem
            .actions()
            .iter()
            .enumerate()
            .filter_map(|(i, action)| {
                let state = states.next().flatten()?;
                Some(ds::notice_action(
                    state,
                    &ctx.t(action.label_key()),
                    match action {
                        ProblemAction::Retry => icons::RETRY,
                        ProblemAction::Download => icons::DOWNLOAD,
                        ProblemAction::ChangeServer => icons::SERVER,
                    },
                    fonts,
                    ctx.focused(if i == 0 {
                        Focus::NoticeA
                    } else {
                        Focus::NoticeB
                    }),
                    Message::ProblemAction(*action),
                ))
            })
            .collect();
        // Compact: a notice with an action is its title and the action (what happened,
        // what to do); the explanation is left out. One without an action keeps it:
        // there it is what to do (or a reason, a time).
        let has_actions = !actions.is_empty();
        col.push(ds::notice(
            problem.tone(),
            &title,
            body.as_deref().filter(|_| !(ctx.compact && has_actions)),
            actions,
            fonts,
            ctx.compact,
        ));
        col.push(
            Space::new(
                Length::Shrink,
                Length::Units(if ctx.compact { space::XS } else { space::L }),
            )
            .into(),
        );
    } else if let Some(Availability::Known(status)) = preset_status(data, &target)
        && status.online
        && status.same_build_as_client() == Some(false)
        && let Some(server_version) = status.version()
    {
        let body = ctx
            .i18n
            .get_msg_ctx("login-version-differs-body", &fluent_args! {
                "server" => server_version,
                "client" => data.client_version,
            })
            .into_owned();
        let action = ds::notice_action(
            st.notice_a,
            &ctx.t("login-problem-download"),
            icons::DOWNLOAD,
            fonts,
            ctx.focused(Focus::NoticeA),
            Message::OpenUrl(project::DOWNLOAD),
        );
        col.push(ds::notice(
            Tone::Warning,
            &ctx.t("login-version-differs-title"),
            (!ctx.compact).then_some(body.as_str()),
            vec![action],
            fonts,
            ctx.compact,
        ));
        col.push(
            Space::new(
                Length::Shrink,
                Length::Units(if ctx.compact { space::XS } else { space::L }),
            )
            .into(),
        );
    } else if data.first_visit && creating && !ctx.compact {
        col.push(ds::body_dim(&ctx.t("login-first-visit"), fonts).into());
        col.push(Space::new(Length::Shrink, Length::Units(space::L)).into());
    }
    col.push(Space::new(Length::Shrink, Length::Fill).into());

    // Form. It is anchored at the bottom: switching between logging in and creating
    // an account grows or shrinks it upwards, into the flexible gap; "Play" stays
    // put.
    let error_of = |field: Field| field_error.filter(|e| e.field() == field);
    let gap = Length::Units(if ctx.compact { space::XS } else { space::M });
    if data.accounts {
        let [login, create] = st.modes;
        let segment = |state: &'a mut iced::button::State, mode, key: &str, focus| Segment {
            state,
            label: ctx.t(key),
            selected: data.login.mode == mode,
            focused: ctx.focused(focus),
            on_press: Some(Message::Mode(mode)),
        };
        col.push(ds::segmented(
            vec![
                segment(login, AuthMode::Login, "login-mode-login", Focus::Mode(0)),
                segment(
                    create,
                    AuthMode::Create,
                    "login-mode-create",
                    Focus::Mode(1),
                ),
            ],
            fonts,
        ));
        col.push(Space::new(Length::Shrink, gap).into());
    }

    let name_below = match error_of(Field::Name) {
        Some(e) => Some((true, e.text(ctx.i18n))),
        None if ctx.compact => None,
        None => Some((
            false,
            ctx.t(match (preset, creating) {
                (true, true) => "login-name-hint-create",
                (true, false) => "login-name-hint",
                (false, _) => "login-name-hint-other",
            }),
        )),
    };
    let name = ds::text_field(
        st.name,
        "",
        &data.login.username,
        Message::Username,
        fonts,
        FieldOptions {
            invalid: error_of(Field::Name).is_some(),
            on_submit: Some(Message::NameSubmitted),
            compact: ctx.compact,
            ..Default::default()
        },
    );
    col.push(ds::labeled(
        &ctx.t("login-name"),
        name,
        below(&name_below),
        fonts,
    ));
    col.push(Space::new(Length::Shrink, gap).into());

    let password = ds::text_field(
        st.password,
        "",
        &data.login.password,
        Message::Password,
        fonts,
        FieldOptions {
            password: true,
            invalid: error_of(Field::Password).is_some(),
            on_submit: Some(Message::PasswordSubmitted),
            compact: ctx.compact,
        },
    );
    // "Remember" is shown when logging in, on the password's label row. A new
    // account goes without it: the pair of fields has no label row wide enough,
    // and a row of its own does not fit the height budget. It is one setting
    // for every mode, so what the player chose stays in force.
    let remember = (data.show_remember && !creating).then(|| {
        ds::checkbox(
            st.remember,
            data.login.use_secure_service,
            &ctx.t("login-remember"),
            fonts,
            ctx.focused(Focus::Remember),
            Some(Message::Remember(!data.login.use_secure_service)),
        )
    });
    if creating {
        // A new password is typed twice, the two fields side by side (one row
        // less), with one line under both: the error of either, or the rules.
        let repeat = ds::text_field(
            st.repeat,
            "",
            &data.login.repeat,
            Message::Repeat,
            fonts,
            FieldOptions {
                password: true,
                invalid: error_of(Field::Repeat).is_some(),
                on_submit: Some(Message::Play),
                compact: ctx.compact,
            },
        );
        col.push(
            Row::with_children(vec![
                ds::labeled(&ctx.t("login-password"), password, Below::Nothing, fonts),
                ds::labeled(&ctx.t("login-repeat"), repeat, Below::Nothing, fonts),
            ])
            .spacing(space::S)
            .into(),
        );
        // The rules stay even when the screen is short: "cannot be recovered" is said
        // nowhere else
        let note = match error_of(Field::Password).or(error_of(Field::Repeat)) {
            Some(e) => (true, e.text(ctx.i18n)),
            None => (false, ctx.t("login-password-hint-create")),
        };
        if let Some(note) = ds::field_note(below(&Some(note)), fonts) {
            col.push(Space::new(Length::Shrink, Length::Units(space::XS)).into());
            col.push(note);
        }
    } else {
        let password_below = match error_of(Field::Password) {
            Some(e) => Some((true, e.text(ctx.i18n))),
            None if ctx.compact => None,
            None => Some((
                false,
                ctx.t(if preset {
                    "login-password-hint"
                } else {
                    "login-password-hint-other"
                }),
            )),
        };
        // "Remember" sits on the password's label row: it is about the password and
        // costs no row
        col.push(ds::labeled_with(
            &ctx.t(if preset {
                "login-password"
            } else {
                "login-password-other"
            }),
            remember,
            password,
            below(&password_below),
            fonts,
        ));
    }

    col.push(
        Space::new(
            Length::Shrink,
            Length::Units(if ctx.compact { space::S } else { space::L }),
        )
        .into(),
    );
    let play = ds::wide_button(
        st.play,
        ButtonKind::Primary,
        &ctx.t(if creating {
            "login-create"
        } else {
            "login-play"
        }),
        None,
        fonts,
        ctx.focused(Focus::Play),
        Some(Message::Play),
    );
    col.push(
        if ctx.compact {
            play.height(Length::Units(size::CONTROL))
        } else {
            play
        }
        .into(),
    );

    indent(Column::with_children(col).height(Length::Fill))
}

/// Content of a view, lined up with the labels of quiet buttons
const INDENT: u16 = space::S;

fn indent<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    Container::new(content)
        .padding([0, 0, 0, INDENT])
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// A hint (`false`) or an error (`true`) under a field
fn below(text: &Option<(bool, String)>) -> Below<'_> {
    match text {
        Some((true, t)) => Below::Error(t),
        Some((false, t)) => Below::Hint(t),
        None => Below::Nothing,
    }
}

fn preset_status<'d>(data: &'d Data, target: &Target) -> Option<&'d Availability> {
    match target {
        Target::Preset(i) => data.statuses.get(*i),
        _ => None,
    }
}

fn status_line<'a>(ctx: &Ctx, availability: &Availability) -> Element<'a, Message> {
    let (tone, key, pulse) = match availability {
        Availability::Checking => (
            Tone::Neutral,
            "login-status-checking",
            Some((ctx.time * 3.0).sin() as f32 * 0.5 + 0.5),
        ),
        Availability::Known(s) if !s.online => (Tone::Error, "login-status-offline", None),
        Availability::Known(s) if s.auth_online == Some(false) => {
            (Tone::Warning, "login-status-auth-offline", None)
        },
        Availability::Known(_) => (Tone::Success, "login-status-online", None),
        Availability::Unknown => (Tone::Neutral, "login-status-unknown", None),
    };
    ds::status(tone, &ctx.t(key), ctx.fonts, pulse)
}

fn server_block<'a>(
    ctx: &Ctx,
    data: &Data,
    target: &Target,
    change_server: &'a mut iced::button::State,
    connecting: bool,
) -> Element<'a, Message> {
    let fonts = ctx.fonts;
    let name = match target {
        Target::Preset(i) => ctx.t(&format!("login-server-{}-name", project::PRESETS[*i].id)),
        Target::Custom(_) => ctx.t("login-server-custom-name"),
        Target::Singleplayer => ctx.t("login-server-singleplayer-name"),
    };

    // Above the name: the status of a project server, the address of another one.
    // The line keeps its height whatever it says, so nothing moves when the
    // status arrives. What a project server is like is told in the server list,
    // one click away: the panel needs the height for the form.
    let mut col: Vec<Element<'a, Message>> = Vec::new();
    let status: Element<'a, Message> = match (preset_status(data, target), target) {
        (Some(availability), _) => status_line(ctx, availability),
        (None, Target::Custom(address)) => ds::caption(address, fonts).into(),
        (None, _) => Space::new(Length::Shrink, Length::Shrink).into(),
    };
    col.push(
        Container::new(status)
            .height(Length::Units(24))
            .center_y()
            .into(),
    );

    // A test world says so twice: a tag after the name, and under it what that
    // means for the player. Both are there from the first frame, so nothing
    // moves.
    let test = matches!(target, Target::Preset(i) if project::PRESETS[*i].test);
    let mut heading = vec![ds::heading(&name, fonts).into()];
    if test {
        heading.push(ds::tag(
            &ctx.t("login-server-test-tag"),
            Tone::Neutral,
            fonts,
        ));
    }
    heading.push(Space::new(Length::Fill, Length::Shrink).into());
    if !data.server_locked {
        heading.push(
            ds::link_button(
                change_server,
                &ctx.t("login-change-server"),
                fonts,
                ctx.focused(Focus::ChangeServer),
                (!connecting).then_some(Message::ShowServers),
            )
            .into(),
        );
    }
    col.push(
        Row::with_children(heading)
            .align_items(Align::Center)
            .spacing(space::S)
            .into(),
    );
    if test {
        col.push(ds::caption(&ctx.t("login-server-test-note"), fonts).into());
    }
    Column::with_children(col).spacing(space::XXS).into()
}

fn progress_block<'a>(
    ctx: &Ctx,
    data: &Data,
    cancel: &'a mut iced::button::State,
) -> Element<'a, Message> {
    let fonts = ctx.fonts;
    let (stage, retry) = match data.phase {
        Phase::Connecting { stage, retry, .. } => (Some(stage), *retry),
        _ => (None, None),
    };
    let creating = data.accounts && data.login.mode == AuthMode::Create;
    let (stage_text, fraction) = stage_text(ctx, stage, retry, creating);

    let mut col: Vec<Element<'a, Message>> = Vec::new();
    if !matches!(target(data), Target::Singleplayer) && !data.login.username.is_empty() {
        col.push(
            ds::label(
                &ctx.i18n.get_msg_ctx("login-playing-as", &fluent_args! {
                    "name" => data.login.username.trim()
                }),
                fonts,
            )
            .into(),
        );
    }
    col.push(
        Row::with_children(vec![
            ds::loader(ctx.time, color::SUN),
            ds::body(&stage_text, fonts).width(Length::Fill).into(),
        ])
        .spacing(space::M)
        .align_items(Align::Center)
        .into(),
    );
    // A bar only where the amount of work is known; it keeps its place otherwise.
    col.push(match fraction {
        Some(f) => ds::progress(f),
        None => Space::new(Length::Fill, Length::Units(8)).into(),
    });
    col.push(Space::new(Length::Shrink, Length::Units(space::S)).into());
    col.push(
        ds::button(
            cancel,
            ButtonKind::Secondary,
            &ctx.t("login-cancel"),
            Some(icons::ERROR),
            fonts,
            ctx.focused(Focus::Cancel),
            Some(Message::CancelConnect),
        )
        .into(),
    );
    Column::with_children(col)
        .spacing(space::S)
        .width(Length::Fill)
        .into()
}

fn stage_text(
    ctx: &Ctx,
    stage: Option<&DetailedInitializationStage>,
    retry: Option<(u32, u32)>,
    creating: bool,
) -> (String, Option<f32>) {
    if let Some((attempt, total)) = retry
        && matches!(
            stage,
            None | Some(DetailedInitializationStage::StartingMultiplayer)
                | Some(DetailedInitializationStage::Client(
                    ClientInitStage::ConnectionEstablish
                ))
        )
    {
        return (
            ctx.i18n
                .get_msg_ctx("login-stage-retry", &fluent_args! {
                    "attempt" => attempt,
                    "total" => total,
                })
                .into_owned(),
            None,
        );
    }
    use DetailedInitializationStage as D;
    match stage {
        None | Some(D::StartingMultiplayer) => (ctx.t("login-stage-connecting"), None),
        #[cfg(feature = "singleplayer")]
        Some(D::Singleplayer) => (ctx.t("login-stage-singleplayer"), None),
        #[cfg(feature = "singleplayer")]
        Some(D::SingleplayerServer(stage)) => singleplayer_stage(ctx, stage),
        Some(D::Client(stage)) => (
            ctx.t(match stage {
                ClientInitStage::ConnectionEstablish => "login-stage-connecting",
                ClientInitStage::WatingForServerVersion
                | ClientInitStage::ServerVersionArrived(_) => "login-stage-version",
                ClientInitStage::Authentication if creating => "login-stage-create",
                ClientInitStage::Authentication => "login-stage-auth",
                ClientInitStage::LoadingInitData => "login-stage-loading",
                ClientInitStage::StartingClient => "login-stage-starting",
                ClientInitStage::RequestingPlugins => "login-stage-plugins",
            }),
            None,
        ),
        Some(D::CreatingRenderPipeline(done, total)) => (
            ctx.i18n
                .get_msg_ctx("login-stage-graphics", &fluent_args! {
                    "done" => *done,
                    "total" => *total,
                })
                .into_owned(),
            Some(*done as f32 / (*total).max(1) as f32),
        ),
    }
}

#[cfg(feature = "singleplayer")]
fn singleplayer_stage(ctx: &Ctx, stage: &server::ServerInitStage) -> (String, Option<f32>) {
    use server::{ServerInitStage, WorldCivStage, WorldGenerateStage, WorldSimStage};
    let percent = |f: f32| {
        (
            ctx.i18n
                .get_msg_ctx("login-stage-singleplayer-generating", &fluent_args! {
                    "percent" => (f * 100.0).round() as u32
                })
                .into_owned(),
            Some(f),
        )
    };
    match stage {
        ServerInitStage::WorldGen(WorldGenerateStage::WorldSimGenerate(
            WorldSimStage::Erosion { progress, .. },
        )) => percent((*progress as f32 / 100.0).clamp(0.0, 1.0) * 0.8),
        ServerInitStage::WorldGen(WorldGenerateStage::WorldCivGenerate(
            WorldCivStage::CivCreation(generated, total),
        )) => percent(0.8 + 0.1 * *generated as f32 / (*total).max(1) as f32),
        ServerInitStage::WorldGen(WorldGenerateStage::WorldCivGenerate(
            WorldCivStage::SiteGeneration,
        )) => percent(0.9),
        _ => (ctx.t("login-stage-singleplayer"), None),
    }
}

// ---------------------------------------------------------------------------------------------
// Server selection

fn servers_view<'a>(
    ctx: &Ctx,
    data: &Data,
    back: &'a mut iced::button::State,
    presets: &'a mut [iced::button::State; 2],
    saved: &'a mut [(iced::button::State, iced::button::State)],
    address: &'a mut iced::text_input::State,
    use_address: &'a mut iced::button::State,
    #[cfg_attr(not(feature = "singleplayer"), expect(unused_variables))]
    singleplayer: &'a mut iced::button::State,
    credits: &'a mut iced::button::State,
) -> Element<'a, Message> {
    let fonts = ctx.fonts;
    let gap = if ctx.compact { space::M } else { space::L };
    let header = sub_header(ctx, back, "login-servers-title");
    let mut col: Vec<Element<'a, Message>> =
        vec![Space::new(Length::Shrink, Length::Units(gap)).into()];

    // Presets
    let current = target(data);
    let mut preset_rows = Vec::new();
    for (i, state) in presets.iter_mut().enumerate() {
        let preset = project::PRESETS[i];
        let selected = matches!(current, Target::Preset(j) if j == i);
        let mut name_row: Vec<Element<'a, Message>> = vec![
            Text::new(ctx.t(&format!("login-server-{}-name", preset.id)))
                .font(fonts.ui_text_bold.id)
                .size(fonts.ui_text_bold.scale(text::BODY))
                .into(),
        ];
        if preset.test {
            name_row.push(ds::tag(
                &ctx.t("login-server-test-tag"),
                Tone::Neutral,
                fonts,
            ));
        }
        name_row.push(Space::new(Length::Fill, Length::Shrink).into());
        name_row.push(match data.statuses.get(i) {
            Some(a) => status_line(ctx, a),
            None => Space::new(Length::Shrink, Length::Shrink).into(),
        });
        let mut lines: Vec<Element<'a, Message>> = vec![
            Row::with_children(name_row)
                .align_items(Align::Center)
                .spacing(space::S)
                .into(),
        ];
        if !ctx.compact {
            lines.push(
                ds::caption(
                    &ctx.t(&format!("login-server-{}-description", preset.id)),
                    fonts,
                )
                .into(),
            );
        }
        preset_rows.push(
            ds::choice_button(
                state,
                Column::with_children(lines).spacing(space::XXS).into(),
                selected,
                ctx.focused(Focus::Preset(i)),
                Some(Message::SelectServer(preset.address.to_owned())),
            )
            .width(Length::Fill)
            .into(),
        );
    }
    col.push(Column::with_children(preset_rows).spacing(space::XS).into());

    // Saved addresses
    let shown = data.saved.len().min(if ctx.compact { 1 } else { 3 });
    let first = data.saved.len() - shown;
    if shown > 0 {
        col.push(Space::new(Length::Shrink, Length::Units(gap)).into());
        col.push(ds::label(&ctx.t("login-servers-saved"), fonts).into());
        let mut rows = Vec::new();
        for (k, (select, delete)) in saved.iter_mut().enumerate().skip(first).take(shown) {
            let addr = &data.saved[k];
            let selected = matches!(&current, Target::Custom(a) if a == addr.trim());
            rows.push(
                Row::with_children(vec![
                    ds::choice_button(
                        select,
                        ds::body(addr, fonts).into(),
                        selected,
                        ctx.focused(Focus::Saved(k)),
                        Some(Message::SelectServer(addr.clone())),
                    )
                    .width(Length::Fill)
                    .into(),
                    ds::button(
                        delete,
                        ButtonKind::Quiet,
                        &ctx.t("login-servers-delete"),
                        None,
                        fonts,
                        ctx.focused(Focus::DeleteSaved(k)),
                        Some(Message::DeleteServer(k)),
                    )
                    .into(),
                ])
                .spacing(space::XS)
                .align_items(Align::Center)
                .into(),
            );
        }
        col.push(Column::with_children(rows).spacing(space::XS).into());
    }

    // Any address
    col.push(Space::new(Length::Shrink, Length::Units(gap)).into());
    let field = ds::text_field(
        address,
        "",
        &data.login.server_draft,
        Message::Address,
        fonts,
        FieldOptions {
            on_submit: Some(Message::UseAddress),
            compact: ctx.compact,
            ..Default::default()
        },
    );
    let hint = (!ctx.compact).then(|| (false, ctx.t("login-servers-address-hint")));
    col.push(ds::labeled(
        &ctx.t("login-servers-address"),
        field,
        below(&hint),
        fonts,
    ));
    col.push(Space::new(Length::Shrink, Length::Units(space::S)).into());
    col.push(
        ds::button(
            use_address,
            ButtonKind::Secondary,
            &ctx.t("login-servers-use"),
            None,
            fonts,
            ctx.focused(Focus::UseAddress),
            (!data.login.server_draft.trim().is_empty()).then_some(Message::UseAddress),
        )
        .into(),
    );

    col.push(Space::new(Length::Shrink, Length::Fill).into());
    // Singleplayer (if built in), then credits
    let credits: Element<'a, Message> = ds::button(
        credits,
        ButtonKind::Quiet,
        &ctx.t("login-servers-credits"),
        None,
        fonts,
        ctx.focused(Focus::Credits),
        Some(Message::ShowCredits),
    )
    .into();
    #[cfg(feature = "singleplayer")]
    let more = vec![
        ds::button(
            singleplayer,
            ButtonKind::Secondary,
            &ctx.t("login-servers-singleplayer"),
            None,
            fonts,
            ctx.focused(Focus::Singleplayer),
            Some(Message::Singleplayer),
        )
        .into(),
        credits,
    ];
    #[cfg(not(feature = "singleplayer"))]
    let more = vec![credits];
    col.push(
        Row::with_children(more)
            .spacing(space::S)
            .align_items(Align::Center)
            .into(),
    );
    col.push(Space::new(Length::Shrink, Length::Units(space::M)).into());

    Column::with_children(vec![
        header,
        indent(Column::with_children(col).height(Length::Fill)),
    ])
    .height(Length::Fill)
    .into()
}

/// "Back" and the title of a sub-view
fn sub_header<'a>(
    ctx: &Ctx,
    back: &'a mut iced::button::State,
    title_key: &str,
) -> Element<'a, Message> {
    Column::with_children(vec![
        Container::new(ds::button(
            back,
            ButtonKind::Quiet,
            &ctx.t("login-back"),
            Some(icons::BACK),
            ctx.fonts,
            ctx.focused(Focus::Back),
            Some(Message::Back),
        ))
        .padding([0, 0, 0, 0])
        .into(),
        Container::new(ds::title(&ctx.t(title_key), ctx.fonts))
            .padding([0, 0, 0, INDENT])
            .into(),
    ])
    .spacing(if ctx.compact { space::XS } else { space::M })
    .into()
}

// ---------------------------------------------------------------------------------------------
// Settings

struct SettingsStates<'a> {
    back: &'a mut iced::button::State,
    lang_prev: &'a mut iced::button::State,
    lang_next: &'a mut iced::button::State,
    scale: &'a mut [iced::button::State; SCALE_CHOICES.len()],
    display: &'a mut [iced::button::State; 2],
    mute: &'a mut iced::button::State,
    /// Down and up buttons of the master, music and effects volume
    volume: [&'a mut [iced::button::State; 2]; 3],
}

fn settings_view<'a>(ctx: &Ctx, data: &Data, st: SettingsStates<'a>) -> Element<'a, Message> {
    let fonts = ctx.fonts;
    let gap = Length::Units(if ctx.compact { space::M } else { space::L });
    let mut col: Vec<Element<'a, Message>> = vec![sub_header(ctx, st.back, "login-settings-title")];
    let inner = |content: Vec<Element<'a, Message>>| -> Element<'a, Message> {
        Container::new(Column::with_children(content).spacing(space::XS))
            .padding([0, 0, 0, INDENT])
            .into()
    };
    // A setting with one control: its label above it, or beside it when the
    // screen is short
    let setting = |key: &str, control: Element<'a, Message>| -> Element<'a, Message> {
        let label = ds::label(&ctx.t(key), fonts);
        if ctx.compact {
            Container::new(
                Row::with_children(vec![
                    label.width(Length::FillPortion(2)).into(),
                    Container::new(control).width(Length::FillPortion(3)).into(),
                ])
                .spacing(space::S)
                .align_items(Align::Center),
            )
            .padding([0, 0, 0, INDENT])
            .into()
        } else {
            inner(vec![label.into(), control])
        }
    };

    // Language
    let language = data
        .language
        .and_then(|i| data.languages.get(i))
        .map_or_else(String::new, |l| l.language_name.clone());
    col.push(Space::new(Length::Shrink, gap).into());
    col.push(setting(
        "login-settings-language",
        stepper(
            ctx,
            st.lang_prev,
            st.lang_next,
            &language,
            Focus::LangPrev,
            Focus::LangNext,
            Message::Language(-1),
            Message::Language(1),
            icons::CHEVRON_LEFT,
            icons::CHEVRON,
        ),
    ));

    // Interface size
    col.push(Space::new(Length::Shrink, gap).into());
    let choices = st
        .scale
        .iter_mut()
        .enumerate()
        .map(|(i, state)| {
            let label = match SCALE_CHOICES[i] {
                None => ctx.t("login-settings-scale-auto"),
                Some(f) => format!("{}%", (f * 100.0).round()),
            };
            // A size that does not fit is turned off: its label is faint, not just its
            // frame
            let fits = data.scale_fits[i];
            ds::choice_button(
                state,
                Container::new(ds::body(&label, fonts).color(color::iced(if fits {
                    color::BONE
                } else {
                    color::BONE_FAINT
                })))
                .width(Length::Fill)
                .center_x()
                .into(),
                data.scale_choice == Some(i),
                ctx.focused(Focus::Scale(i)),
                fits.then_some(Message::UiScale(i)),
            )
            .width(Length::Fill)
            .into()
        })
        .collect();
    let mut size_col = vec![
        ds::label(&ctx.t("login-settings-scale"), fonts).into(),
        Row::with_children(choices).spacing(space::XS).into(),
    ];
    if !ctx.compact {
        size_col.push(
            ds::caption(
                &ctx.t(if data.scale_fits.iter().all(|f| *f) {
                    "login-settings-scale-hint"
                } else {
                    "login-settings-scale-too-big"
                }),
                fonts,
            )
            .into(),
        );
    }
    col.push(inner(size_col));

    // Display
    col.push(Space::new(Length::Shrink, gap).into());
    let [windowed, fullscreen] = st.display;
    let display_choice = |state: &'a mut iced::button::State,
                          key: &str,
                          selected: bool,
                          i: usize,
                          full: bool|
     -> Element<'a, Message> {
        ds::choice_button(
            state,
            Container::new(ds::body(&ctx.t(key), fonts))
                .width(Length::Fill)
                .center_x()
                .into(),
            selected,
            ctx.focused(Focus::Display(i)),
            Some(Message::Fullscreen(full)),
        )
        .width(Length::Fill)
        .into()
    };
    col.push(setting(
        "login-settings-display",
        Row::with_children(vec![
            display_choice(
                windowed,
                "login-settings-windowed",
                !data.fullscreen,
                0,
                false,
            ),
            display_choice(
                fullscreen,
                "login-settings-fullscreen",
                data.fullscreen,
                1,
                true,
            ),
        ])
        .spacing(space::XS)
        .into(),
    ));

    // Sound: "Sound off" on the section's label row, then the volumes. While the
    // sound is off the volumes stay adjustable, their values faint.
    col.push(Space::new(Length::Shrink, gap).into());
    let mute = ds::checkbox(
        st.mute,
        data.muted,
        &ctx.t("login-settings-mute"),
        fonts,
        ctx.focused(Focus::Mute),
        Some(Message::Mute(!data.muted)),
    );
    let [master, music, effects] = st.volume;
    let mut sound = vec![
        Row::with_children(vec![
            ds::label(&ctx.t("login-settings-sound"), fonts)
                .width(Length::Fill)
                .into(),
            mute,
        ])
        .align_items(Align::Center)
        .spacing(space::S)
        .into(),
    ];
    for (channel, key, volume, states) in [
        (
            Channel::Master,
            "login-settings-master",
            data.master_volume,
            master,
        ),
        (
            Channel::Music,
            "login-settings-music",
            data.music_volume,
            music,
        ),
        (
            Channel::Effects,
            "login-settings-effects",
            data.effects_volume,
            effects,
        ),
    ] {
        sound.push(volume_row(ctx, key, volume, data.muted, states, channel));
    }
    col.push(inner(sound));

    col.push(Space::new(Length::Shrink, Length::Fill).into());
    if !ctx.compact {
        col.push(
            Container::new(ds::caption(&ctx.t("login-settings-more"), fonts))
                .padding([0, 0, space::M, INDENT])
                .into(),
        );
    }
    Column::with_children(col).height(Length::Fill).into()
}

/// A value with buttons to step through its options
fn stepper<'a>(
    ctx: &Ctx,
    prev: &'a mut iced::button::State,
    next: &'a mut iced::button::State,
    value: &str,
    prev_focus: Focus,
    next_focus: Focus,
    prev_msg: Message,
    next_msg: Message,
    prev_icon: ds::IconData,
    next_icon: ds::IconData,
) -> Element<'a, Message> {
    let fonts = ctx.fonts;
    let arrow = |state, icon, focus, msg| -> Element<'a, Message> {
        ds::icon_button(state, icon, ctx.focused(focus), Some(msg)).into()
    };
    Container::new(
        Row::with_children(vec![
            arrow(prev, prev_icon, prev_focus, prev_msg),
            Text::new(value)
                .font(fonts.ui_text.id)
                .size(fonts.ui_text.scale(text::LEAD))
                .color(color::iced(color::BONE))
                .width(Length::Fill)
                .horizontal_alignment(HorizontalAlignment::Center)
                .into(),
            arrow(next, next_icon, next_focus, next_msg),
        ])
        .align_items(Align::Center)
        .spacing(space::XS),
    )
    .style(style::container::Style::block(
        style::container::Block::fill(color::SOIL)
            .border(color::LINE, size::BORDER)
            .notch(size::NOTCH),
    ))
    .padding(space::XXS)
    .width(Length::Fill)
    .height(Length::Units(size::CONTROL))
    .center_y()
    .into()
}

fn volume_row<'a>(
    ctx: &Ctx,
    label_key: &str,
    volume: f32,
    muted: bool,
    states: &'a mut [iced::button::State; 2],
    channel: Channel,
) -> Element<'a, Message> {
    let fonts = ctx.fonts;
    let percent = (volume * 100.0).round() as i32;
    let [down, up] = states;
    Row::with_children(vec![
        ds::body(&ctx.t(label_key), fonts)
            .width(Length::Fill)
            .into(),
        ds::icon_button(
            down,
            icons::MINUS,
            ctx.focused(Focus::Volume(channel, 0)),
            (percent > 0).then_some(Message::Volume { channel, delta: -1 }),
        )
        .into(),
        Text::new(format!("{percent}%"))
            .font(fonts.ui_text_bold.id)
            .size(fonts.ui_text_bold.scale(text::BODY))
            .color(color::iced(if muted {
                color::BONE_FAINT
            } else {
                color::BONE
            }))
            .width(Length::Units(64))
            .horizontal_alignment(HorizontalAlignment::Center)
            .into(),
        ds::icon_button(
            up,
            icons::PLUS,
            ctx.focused(Focus::Volume(channel, 1)),
            (percent < 100).then_some(Message::Volume { channel, delta: 1 }),
        )
        .into(),
    ])
    .align_items(Align::Center)
    .spacing(space::XS)
    .into()
}

// ---------------------------------------------------------------------------------------------
// Dialog

pub fn trust_dialog<'a>(
    ctx: &Ctx,
    auth_server: &str,
    cancel: &'a mut iced::button::State,
    accept: &'a mut iced::button::State,
) -> Element<'a, Message> {
    let fonts = ctx.fonts;
    let host = auth_server
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .to_owned();
    let body = ctx
        .i18n
        .get_msg_ctx("login-trust-body", &fluent_args! { "auth" => host })
        .into_owned();
    ds::scrim(ds::dialog(
        &ctx.t("login-trust-title"),
        Row::with_children(vec![
            PixelIcon::new(icons::WARNING, size::ICON_L)
                .color(color::SUN)
                .into(),
            ds::body(&body, fonts).width(Length::Fill).into(),
        ])
        .spacing(space::M)
        .into(),
        vec![
            ds::button(
                cancel,
                ButtonKind::Secondary,
                &ctx.t("login-cancel"),
                None,
                fonts,
                ctx.focused(Focus::TrustCancel),
                Some(Message::TrustDecline),
            )
            .into(),
            ds::button(
                accept,
                ButtonKind::Confirm,
                &ctx.t("login-trust-accept"),
                None,
                fonts,
                ctx.focused(Focus::TrustAccept),
                Some(Message::TrustAccept),
            )
            .into(),
        ],
        fonts,
    ))
}
