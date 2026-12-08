//! Reusable components of the design system (docs/design/UI_DESIGN_SYSTEM.md,
//! "Components"). Screens build their interface from these instead of styling
//! iced widgets by hand, so that sizes, colors and states stay consistent
//! across the game.

use super::{
    icons,
    tokens::{color, layout, motion, size, space, text},
};
use crate::ui::{
    fonts::IcedFonts as Fonts,
    ice::{Element, IcedRenderer, style, style::container::Block, widget::PixelIcon},
};
use iced::{
    Align, Button, Column, Container, HorizontalAlignment, Length, Row, Space, Text, TextInput,
    VerticalAlignment, button, text_input,
};
use vek::Rgba;

pub use crate::ui::ice::widget::pixel_icon::IconData;

// ---------------------------------------------------------------------------------------------
// Typography

/// Display line (project title): pixel face, `text::DISPLAY`
pub fn display(content: &str, fonts: &Fonts) -> Text<IcedRenderer> {
    Text::new(content)
        .font(fonts.ui_display.id)
        .size(fonts.ui_display.scale(text::DISPLAY))
        .color(color::iced(color::BONE))
}

/// Title of a screen or panel: pixel face, `text::TITLE`
pub fn title(content: &str, fonts: &Fonts) -> Text<IcedRenderer> {
    Text::new(content)
        .font(fonts.ui_display.id)
        .size(fonts.ui_display.scale(text::TITLE))
        .color(color::iced(color::BONE))
}

/// Heading inside a panel (e.g. a server name): bold text face
pub fn heading(content: &str, fonts: &Fonts) -> Text<IcedRenderer> {
    Text::new(content)
        .font(fonts.ui_text_bold.id)
        .size(fonts.ui_text_bold.scale(text::HEADING))
        .color(color::iced(color::BONE))
}

/// Running text
pub fn body(content: &str, fonts: &Fonts) -> Text<IcedRenderer> {
    Text::new(content)
        .font(fonts.ui_text.id)
        .size(fonts.ui_text.scale(text::BODY))
        .color(color::iced(color::BONE))
}

/// Secondary running text
pub fn body_dim(content: &str, fonts: &Fonts) -> Text<IcedRenderer> {
    body(content, fonts).color(color::iced(color::BONE_DIM))
}

/// Label of a control: bold text face, dimmed
pub fn label(content: &str, fonts: &Fonts) -> Text<IcedRenderer> {
    Text::new(content)
        .font(fonts.ui_text_bold.id)
        .size(fonts.ui_text_bold.scale(text::LABEL))
        .color(color::iced(color::BONE_DIM))
}

/// Smallest text: hints, version, footnotes
pub fn caption(content: &str, fonts: &Fonts) -> Text<IcedRenderer> {
    Text::new(content)
        .font(fonts.ui_text.id)
        .size(fonts.ui_text.scale(text::CAPTION))
        .color(color::iced(color::BONE_DIM))
}

// ---------------------------------------------------------------------------------------------
// Buttons

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ButtonKind {
    /// The one main action of a screen: sun-colored, pixel label. At most one
    /// per view.
    Primary,
    /// The confirming action of a dialog or of a small group: sun-colored like
    /// Primary, at the size of the other controls and with a text label
    Confirm,
    /// Other actions: raised earth with a border
    Secondary,
    /// Low-emphasis actions (footer, links, "back"): no surface until hovered
    /// or focused
    Quiet,
}

fn button_style(kind: ButtonKind, focused: bool) -> style::button::Style {
    use color::*;
    let n = size::NOTCH;
    let raised = |c| Block::fill(c).notch(n).shadow(BEDROCK, size::SHADOW);
    let (active, hover, press, disabled, fg, fg_hover) = match kind {
        ButtonKind::Primary | ButtonKind::Confirm => (
            raised(SUN),
            raised(SUN_HOVER),
            Block::fill(SUN_PRESS).notch(n),
            Block::fill(alpha(SUN, 110)).notch(n),
            EARTH,
            EARTH,
        ),
        ButtonKind::Secondary => (
            raised(EARTH_RAISED).border(LINE, size::BORDER),
            raised(EARTH_HIGH).border(LINE_STRONG, size::BORDER),
            Block::fill(EARTH)
                .border(LINE_STRONG, size::BORDER)
                .notch(n),
            Block::fill(alpha(EARTH_RAISED, 140)).notch(n),
            BONE,
            BONE,
        ),
        // No frame of their own, so no ring either: hover lays a soft surface under
        // the label, keyboard focus colors the label and icon sun and underlines them,
        // pressing darkens the surface.
        ButtonKind::Quiet => (
            Block::fill(if focused { EARTH_RAISED } else { TRANSPARENT }).notch(n),
            Block::fill(EARTH_RAISED).notch(n),
            Block::fill(EARTH_HIGH).notch(n),
            Block::fill(TRANSPARENT).notch(n),
            if focused { SUN } else { BONE_DIM },
            if focused { SUN } else { BONE },
        ),
    };
    let style = style::button::Style::block(style::button::BlockStates {
        active,
        hover,
        press,
        disabled,
    })
    .text_color(iced(fg))
    .hover_text_color(iced(fg_hover))
    .disabled_text_color(iced(BONE_FAINT));
    match (focused, kind) {
        (false, _) => style,
        (true, ButtonKind::Quiet) => style.focused(focus_underline()),
        (true, _) => style.focused(focus_ring()),
    }
}

/// The keyboard focus ring of framed controls: sun color, set off by a gap of
/// soil so that it stays visible around sun-colored controls
pub fn focus_ring() -> style::button::FocusRing {
    style::button::FocusRing {
        color: color::SUN,
        width: size::FOCUS,
        gap: Some((color::SOIL, size::FOCUS_GAP)),
        underline: false,
    }
}

/// The keyboard focus mark of quiet controls (footer, "Back", links, icon
/// buttons): a sun bar under the label, which is sun-colored too
pub fn focus_underline() -> style::button::FocusRing {
    style::button::FocusRing {
        color: color::SUN,
        width: size::FOCUS,
        gap: None,
        underline: true,
    }
}

/// A button of the design system, as wide as its label. `on_press: None` shows
/// it disabled.
pub fn button<'a, M: Clone + 'a>(
    state: &'a mut button::State,
    kind: ButtonKind,
    label_text: &str,
    icon: Option<IconData>,
    fonts: &Fonts,
    focused: bool,
    on_press: Option<M>,
) -> Button<'a, M, IcedRenderer> {
    button_impl(
        state, kind, label_text, icon, fonts, focused, on_press, false,
    )
}

/// A button that fills the width of its column, label centered (the primary
/// action of a panel)
pub fn wide_button<'a, M: Clone + 'a>(
    state: &'a mut button::State,
    kind: ButtonKind,
    label_text: &str,
    icon: Option<IconData>,
    fonts: &Fonts,
    focused: bool,
    on_press: Option<M>,
) -> Button<'a, M, IcedRenderer> {
    button_impl(
        state, kind, label_text, icon, fonts, focused, on_press, true,
    )
}

fn button_impl<'a, M: Clone + 'a>(
    state: &'a mut button::State,
    kind: ButtonKind,
    label_text: &str,
    icon: Option<IconData>,
    fonts: &Fonts,
    focused: bool,
    on_press: Option<M>,
    wide: bool,
) -> Button<'a, M, IcedRenderer> {
    let (font, size_text, height, pad) = match kind {
        ButtonKind::Primary => (&fonts.ui_display, text::CTA, size::CTA, space::XL),
        ButtonKind::Confirm => (&fonts.ui_text_bold, text::BODY, size::CONTROL, space::L),
        ButtonKind::Secondary => (&fonts.ui_text_bold, text::BODY, size::CONTROL, space::L),
        ButtonKind::Quiet => (&fonts.ui_text_bold, text::BODY, size::CONTROL, space::S),
    };
    let mut content: Vec<Element<'a, M>> = Vec::with_capacity(2);
    if let Some(icon) = icon {
        content.push(PixelIcon::new(icon, size::ICON).into());
    }
    content.push(
        Text::new(label_text)
            .font(font.id)
            .size(font.scale(size_text))
            .vertical_alignment(VerticalAlignment::Center)
            .into(),
    );
    let mut content = Container::new(
        Row::with_children(content)
            .spacing(space::XS)
            .align_items(Align::Center),
    )
    .height(Length::Fill)
    .center_y();
    if wide {
        content = content.width(Length::Fill).center_x();
    }
    let mut button = Button::new(state, content)
        .style(button_style(kind, focused))
        .height(Length::Units(height))
        .padding([0, pad]);
    if wide {
        button = button.width(Length::Fill);
    }
    match on_press {
        Some(msg) => button.on_press(msg),
        None => button,
    }
}

/// A quiet button that leads to another view: label, then a chevron ("Change
/// ›")
pub fn link_button<'a, M: Clone + 'a>(
    state: &'a mut button::State,
    label_text: &str,
    fonts: &Fonts,
    focused: bool,
    on_press: Option<M>,
) -> Button<'a, M, IcedRenderer> {
    let content = Container::new(
        Row::with_children(vec![
            Text::new(label_text)
                .font(fonts.ui_text_bold.id)
                .size(fonts.ui_text_bold.scale(text::BODY))
                .into(),
            PixelIcon::new(icons::CHEVRON, size::ICON).into(),
        ])
        .spacing(space::XXS)
        .align_items(Align::Center),
    )
    .height(Length::Fill)
    .center_y();
    let button = Button::new(state, content)
        .style(button_style(ButtonKind::Quiet, focused))
        .height(Length::Units(size::CONTROL_COMPACT))
        .padding([0, space::S]);
    match on_press {
        Some(msg) => button.on_press(msg),
        None => button,
    }
}

/// Style of an option in a group (server list, sizes): the selected one is
/// marked with the focus color's border, the others are quiet until hovered.
pub fn choice_style(selected: bool, focused: bool) -> style::button::Style {
    use color::*;
    let n = size::NOTCH;
    let (active, hover) = if selected {
        (
            Block::fill(SOIL).border(SUN, size::BORDER).notch(n),
            Block::fill(EARTH).border(SUN_HOVER, size::BORDER).notch(n),
        )
    } else {
        (
            Block::fill(SOIL).border(LINE, size::BORDER).notch(n),
            Block::fill(EARTH_RAISED)
                .border(LINE_STRONG, size::BORDER)
                .notch(n),
        )
    };
    let style = style::button::Style::block(style::button::BlockStates {
        active,
        hover,
        press: Block::fill(EARTH_HIGH)
            .border(LINE_STRONG, size::BORDER)
            .notch(n),
        // Opaque: a block draws its border under the fill, a translucent fill would show it
        disabled: Block::fill(EARTH).border(LINE_SOFT, size::BORDER).notch(n),
    })
    .text_color(iced(BONE))
    .hover_text_color(iced(BONE))
    .disabled_text_color(iced(BONE_FAINT));
    if focused {
        style.focused(focus_ring())
    } else {
        style
    }
}

/// An option of a group with any content (see `choice_style`)
pub fn choice_button<'a, M: Clone + 'a>(
    state: &'a mut button::State,
    content: Element<'a, M>,
    selected: bool,
    focused: bool,
    on_press: Option<M>,
) -> Button<'a, M, IcedRenderer> {
    let button = Button::new(
        state,
        Container::new(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .center_y(),
    )
    .style(choice_style(selected, focused))
    .min_height(size::CONTROL as u32)
    .padding([space::S, space::M]);
    match on_press {
        Some(msg) => button.on_press(msg),
        None => button,
    }
}

/// One option of a segmented control (see `segmented`)
pub struct Segment<'a, M> {
    pub state: &'a mut button::State,
    pub label: String,
    pub selected: bool,
    pub focused: bool,
    pub on_press: Option<M>,
}

/// Modes of one form side by side ("Log in" / "New player"): options of a
/// group (`choice_style`) in one row, so they look and behave like every other
/// choice of the game. The selected mode has the selection border and a bold
/// label; each segment takes keyboard focus with the regular ring, outside the
/// border, so focus and selection never look alike.
pub fn segmented<'a, M: Clone + 'a>(
    segments: Vec<Segment<'a, M>>,
    fonts: &Fonts,
) -> Element<'a, M> {
    let buttons = segments
        .into_iter()
        .map(|segment| {
            let font = if segment.selected {
                &fonts.ui_text_bold
            } else {
                &fonts.ui_text
            };
            let label = Text::new(segment.label)
                .font(font.id)
                .size(font.scale(text::BODY))
                .horizontal_alignment(HorizontalAlignment::Center)
                .vertical_alignment(VerticalAlignment::Center);
            let button = Button::new(
                segment.state,
                Container::new(label)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .center_x()
                    .center_y(),
            )
            .style(choice_style(segment.selected, segment.focused))
            .width(Length::Fill)
            // Lower than a field: it switches the form, it is not part of what is typed
            .height(Length::Units(size::CONTROL_COMPACT))
            .padding([0, space::S]);
            match segment.on_press {
                Some(msg) => button.on_press(msg).into(),
                None => button.into(),
            }
        })
        .collect();
    Row::with_children(buttons)
        .spacing(space::XS)
        .width(Length::Fill)
        .into()
}

/// A square quiet button with only an icon (steppers, close). Use only where
/// the meaning is clear from the context; otherwise give the button a label.
pub fn icon_button<'a, M: Clone + 'a>(
    state: &'a mut button::State,
    icon: IconData,
    focused: bool,
    on_press: Option<M>,
) -> Button<'a, M, IcedRenderer> {
    let button = Button::new(
        state,
        Container::new(PixelIcon::new(icon, size::ICON))
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x()
            .center_y(),
    )
    .style(button_style(ButtonKind::Quiet, focused))
    .width(Length::Units(size::CONTROL - 8))
    .height(Length::Units(size::CONTROL - 8));
    match on_press {
        Some(msg) => button.on_press(msg),
        None => button,
    }
}

// ---------------------------------------------------------------------------------------------
// Text fields

/// Options of a text field
pub struct FieldOptions<M> {
    pub password: bool,
    pub invalid: bool,
    pub on_submit: Option<M>,
    /// The compact density: `CONTROL_COMPACT` high instead of `CONTROL`
    pub compact: bool,
}

impl<M> Default for FieldOptions<M> {
    fn default() -> Self {
        Self {
            password: false,
            invalid: false,
            on_submit: None,
            compact: false,
        }
    }
}

/// A single-line text field (the sunken surface and the input; put it in
/// `labeled`)
pub fn text_field<'a, M: Clone + 'a>(
    state: &'a mut text_input::State,
    placeholder: &str,
    value: &str,
    on_change: impl 'static + Fn(String) -> M,
    fonts: &Fonts,
    options: FieldOptions<M>,
) -> Element<'a, M> {
    let focused = state.is_focused();
    let (border, width) = if focused {
        (color::SUN, size::FOCUS)
    } else if options.invalid {
        (color::EMBER, size::BORDER)
    } else {
        (color::LINE, size::BORDER)
    };
    let mut input = TextInput::new(state, placeholder, value, on_change)
        .font(fonts.ui_text.id)
        .size(fonts.ui_text.scale(text::LEAD))
        .width(Length::Fill)
        .style(style::text_input::Style {
            text: color::iced(color::BONE),
            placeholder: color::iced(color::BONE_FAINT),
            cursor: color::iced(color::SUN),
            selection: color::iced(color::alpha(color::SUN, 90)),
        });
    if options.password {
        input = input.password();
    }
    if let Some(msg) = options.on_submit {
        input = input.on_submit(msg);
    }
    Container::new(input)
        .style(style::container::Style::block(
            Block::fill(color::SOIL)
                .border(border, width)
                .notch(size::NOTCH),
        ))
        .width(Length::Fill)
        .height(Length::Units(if options.compact {
            size::CONTROL_COMPACT
        } else {
            size::CONTROL
        }))
        .padding([0, space::M])
        .center_y()
        .into()
}

/// What is shown under a field
pub enum Below<'s> {
    Nothing,
    Hint(&'s str),
    Error(&'s str),
}

/// A field with its label above and a hint or an error below. The error
/// replaces the hint, so the layout does not jump while the user types.
pub fn labeled<'a, M: 'a>(
    label_text: &str,
    field: Element<'a, M>,
    below: Below<'_>,
    fonts: &Fonts,
) -> Element<'a, M> {
    labeled_with(label_text, None, field, below, fonts)
}

/// A labeled field with a control at the end of the label row (e.g. "Remember"
/// next to the password's label): the option stays next to what it is about and
/// costs no extra row.
pub fn labeled_with<'a, M: 'a>(
    label_text: &str,
    trailing: Option<Element<'a, M>>,
    field: Element<'a, M>,
    below: Below<'_>,
    fonts: &Fonts,
) -> Element<'a, M> {
    let label_row: Element<'a, M> = match trailing {
        Some(trailing) => Row::with_children(vec![
            label(label_text, fonts).width(Length::Fill).into(),
            trailing,
        ])
        .align_items(Align::Center)
        .spacing(space::S)
        .into(),
        None => label(label_text, fonts).into(),
    };
    let mut col = Column::with_children(vec![label_row, field])
        .spacing(space::XS)
        .width(Length::Fill);
    if let Some(note) = field_note(below, fonts) {
        col = col.push(note);
    }
    col.into()
}

/// The hint or error under a field, on its own: for fields side by side that
/// share one line under them
pub fn field_note<'a, M: 'a>(below: Below<'_>, fonts: &Fonts) -> Option<Element<'a, M>> {
    match below {
        Below::Nothing => None,
        Below::Hint(hint) => Some(caption(hint, fonts).into()),
        Below::Error(error) => Some(
            Row::with_children(vec![
                PixelIcon::new(icons::ERROR, text::CAPTION - 3)
                    .color(color::EMBER)
                    .into(),
                caption(error, fonts)
                    .color(color::iced(color::EMBER))
                    .width(Length::Fill)
                    .into(),
            ])
            .spacing(space::XS)
            .align_items(Align::Center)
            .into(),
        ),
    }
}

/// A checkbox: a box and its label; the whole row is clickable.
pub fn checkbox<'a, M: Clone + 'a>(
    state: &'a mut button::State,
    checked: bool,
    label_text: &str,
    fonts: &Fonts,
    focused: bool,
    on_press: Option<M>,
) -> Element<'a, M> {
    let mark: Element<'a, M> = if checked {
        Container::new(PixelIcon::new(icons::CHECK, 14).color(color::EARTH))
            .style(style::container::Style::block(
                Block::fill(color::SUN).notch(2.0),
            ))
            .width(Length::Units(20))
            .height(Length::Units(20))
            .center_x()
            .center_y()
            .into()
    } else {
        Container::new(Space::new(Length::Fill, Length::Fill))
            .style(style::container::Style::block(
                Block::fill(color::SOIL)
                    .border(color::LINE_STRONG, size::BORDER)
                    .notch(2.0),
            ))
            .width(Length::Units(20))
            .height(Length::Units(20))
            .into()
    };
    let content = Row::with_children(vec![
        mark,
        Text::new(label_text)
            .font(fonts.ui_text.id)
            .size(fonts.ui_text.scale(text::LABEL))
            .into(),
    ])
    .spacing(space::XS)
    .align_items(Align::Center);
    let mut style = button_style(ButtonKind::Quiet, focused);
    if !focused {
        style = style.text_color(color::iced(color::BONE));
    }
    let button = Button::new(state, content)
        .style(style)
        .padding([space::XXS + 2, space::XS]);
    match on_press {
        Some(msg) => button.on_press(msg).into(),
        None => button.into(),
    }
}

// ---------------------------------------------------------------------------------------------
// Status, notices, progress

/// Meaning of a status, a notice or a message
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Neutral,
    Success,
    Warning,
    Error,
}

impl Tone {
    pub fn color(self) -> Rgba<u8> {
        match self {
            Tone::Neutral => color::BONE_DIM,
            Tone::Success => color::LICHEN,
            Tone::Warning => color::SUN,
            Tone::Error => color::EMBER,
        }
    }

    pub fn icon(self) -> IconData {
        match self {
            Tone::Neutral => icons::INFO,
            Tone::Success => icons::CHECK,
            Tone::Warning => icons::WARNING,
            Tone::Error => icons::ERROR,
        }
    }
}

/// A status line: a colored voxel and a short text ("Server online"). `pulse`
/// (0..1) dims the voxel for states in progress.
pub fn status<'a, M: 'a>(
    tone: Tone,
    content: &str,
    fonts: &Fonts,
    pulse: Option<f32>,
) -> Element<'a, M> {
    let c = tone.color();
    let dot_color = match pulse {
        Some(p) => color::alpha(c, (90.0 + 165.0 * p.clamp(0.0, 1.0)) as u8),
        None => c,
    };
    Row::with_children(vec![
        Container::new(Space::new(Length::Fill, Length::Fill))
            .style(style::container::Style::color(dot_color))
            .width(Length::Units(10))
            .height(Length::Units(10))
            .into(),
        Text::new(content)
            .font(fonts.ui_text_bold.id)
            .size(fonts.ui_text_bold.scale(text::LABEL))
            .color(color::iced(if tone == Tone::Neutral {
                color::BONE_DIM
            } else {
                c
            }))
            .into(),
    ])
    .spacing(space::S)
    .align_items(Align::Center)
    .into()
}

/// A tag: one short word in a thin frame after a name ("Test"). It says what
/// kind of thing the name is; it is not a button and never the only place
/// where something important is said.
pub fn tag<'a, M: 'a>(content: &str, tone: Tone, fonts: &Fonts) -> Element<'a, M> {
    let c = tone.color();
    Container::new(
        Text::new(content)
            .font(fonts.ui_text_bold.id)
            .size(fonts.ui_text_bold.scale(text::CAPTION))
            .color(color::iced(c)),
    )
    .style(style::container::Style::block(
        Block::fill(color::SOIL)
            .border(color::alpha(c, 150), size::BORDER)
            .notch(size::NOTCH),
    ))
    .padding([0, space::XS])
    .height(Length::Units(space::L))
    .center_y()
    .into()
}

/// A notice in the flow of a panel: what happened, what it means, what to do.
/// Errors and warnings that need an action use this, not a dialog.
pub fn notice<'a, M: 'a>(
    tone: Tone,
    title_text: &str,
    body_text: Option<&str>,
    mut actions: Vec<Element<'a, M>>,
    fonts: &Fonts,
    compact: bool,
) -> Element<'a, M> {
    let c = tone.color();
    let mut title_row = vec![
        PixelIcon::new(tone.icon(), size::ICON).color(c).into(),
        Text::new(title_text)
            .font(fonts.ui_text_bold.id)
            .size(fonts.ui_text_bold.scale(text::BODY))
            .color(color::iced(color::BONE))
            .width(Length::Fill)
            .into(),
    ];
    let action_row = !compact && !actions.is_empty();
    let inline_actions = compact && !actions.is_empty();
    // Compact: the actions end the title row instead of taking a row of their own
    if compact {
        title_row.append(&mut actions);
    }
    let mut col = Column::with_children(vec![
        Row::with_children(title_row)
            .spacing(space::S)
            .align_items(Align::Center)
            .into(),
    ])
    .spacing(space::XS)
    .width(Length::Fill);
    if let Some(body_text) = body_text {
        col = col.push(Row::with_children(vec![
            Space::new(Length::Units(size::ICON + space::S), Length::Shrink).into(),
            body_dim(body_text, fonts).width(Length::Fill).into(),
        ]));
    }
    if !actions.is_empty() {
        // Quiet buttons whose labels line up with the body text
        let mut row = vec![Space::new(Length::Units(size::ICON), Length::Shrink).into()];
        row.extend(actions);
        col = col.push(
            Row::with_children(row)
                .spacing(space::XXS)
                .align_items(Align::Center),
        );
    }
    // A sunken block with a border in the tone's color: no accent bars or icons in
    // corners, the colored icon before the title carries the meaning.
    Container::new(col)
        .style(style::container::Style::block(
            Block::fill(color::SOIL)
                .border(color::alpha(c, 150), size::BORDER)
                .notch(size::NOTCH),
        ))
        // The quiet action buttons bring their own space; without them the block needs more
        .padding([
            space::S + 2,
            if inline_actions { space::XS } else { space::L },
            if action_row { space::XS } else { space::S + 2 },
            space::M,
        ])
        .width(Length::Fill)
        .into()
}

/// An action inside a notice: a quiet button with an icon
pub fn notice_action<'a, M: Clone + 'a>(
    state: &'a mut button::State,
    label_text: &str,
    icon: IconData,
    fonts: &Fonts,
    focused: bool,
    on_press: M,
) -> Element<'a, M> {
    button(
        state,
        ButtonKind::Quiet,
        label_text,
        Some(icon),
        fonts,
        focused,
        Some(on_press),
    )
    .height(Length::Units(size::CONTROL_COMPACT))
    .into()
}

/// Loading indicator: three voxels lighting up in turn. `time` is the screen
/// time in seconds.
pub fn loader<'a, M: 'a>(time: f64, tone_color: Rgba<u8>) -> Element<'a, M> {
    let step = (time / motion::LOADER_STEP) as usize % 3;
    Row::with_children(
        (0..3)
            .map(|i| {
                let c = if i == step {
                    tone_color
                } else {
                    color::alpha(tone_color, 70)
                };
                Container::new(Space::new(Length::Fill, Length::Fill))
                    .style(style::container::Style::color(c))
                    .width(Length::Units(10))
                    .height(Length::Units(10))
                    .into()
            })
            .collect(),
    )
    .spacing(6)
    .align_items(Align::Center)
    .into()
}

/// Progress bar for work with a known amount (`fraction` 0..1)
pub fn progress<'a, M: 'a>(fraction: f32) -> Element<'a, M> {
    let done = (fraction.clamp(0.0, 1.0) * 1000.0).round() as u16;
    let mut row = Vec::with_capacity(2);
    if done > 0 {
        row.push(
            Container::new(Space::new(Length::Fill, Length::Fill))
                .style(style::container::Style::color(color::SUN))
                .width(Length::FillPortion(done))
                .height(Length::Fill)
                .into(),
        );
    }
    if done < 1000 {
        row.push(Space::new(Length::FillPortion(1000 - done), Length::Fill).into());
    }
    Container::new(Row::with_children(row).height(Length::Fill))
        .style(style::container::Style::color(color::SOIL))
        .width(Length::Fill)
        .height(Length::Units(8))
        .into()
}

/// A thin divider between groups
pub fn divider<'a, M: 'a>() -> Element<'a, M> {
    Container::new(Space::new(Length::Fill, Length::Fill))
        .style(style::container::Style::color(color::LINE_SOFT))
        .width(Length::Fill)
        .height(Length::Units(2))
        .into()
}

// ---------------------------------------------------------------------------------------------
// Dialogs

/// Darkens everything under a dialog and centers it
pub fn scrim<'a, M: 'a>(content: Element<'a, M>) -> Element<'a, M> {
    Container::new(content)
        // Blending happens in linear light: below ~220 a bright sky barely looks dimmed
        .style(style::container::Style::color(color::alpha(color::BEDROCK, 225)))
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x()
        .center_y()
        .into()
}

/// A dialog: title, content, actions (right-aligned, the primary one last). Use
/// only when the game needs a decision before it can go on (e.g. trusting an
/// unknown login server).
pub fn dialog<'a, M: 'a>(
    title_text: &str,
    content: Element<'a, M>,
    actions: Vec<Element<'a, M>>,
    fonts: &Fonts,
) -> Element<'a, M> {
    let col = Column::with_children(vec![
        title(title_text, fonts).into(),
        content,
        Space::new(Length::Shrink, Length::Units(space::XS)).into(),
        Container::new(Row::with_children(actions).spacing(space::M))
            .width(Length::Fill)
            .align_x(Align::End)
            .into(),
    ])
    .spacing(space::L)
    .width(Length::Fill);
    Container::new(col)
        .style(style::container::Style::block(
            Block::fill(color::EARTH)
                .border(color::LINE_SOFT, size::BORDER)
                .notch(size::NOTCH)
                .shadow(color::BEDROCK, 8.0),
        ))
        .padding(space::XL)
        .width(Length::Units(layout::DIALOG))
        .into()
}

/// Horizontal text alignment shortcut for wrapped captions
pub fn centered(t: Text<IcedRenderer>) -> Text<IcedRenderer> {
    t.horizontal_alignment(HorizontalAlignment::Center)
}
