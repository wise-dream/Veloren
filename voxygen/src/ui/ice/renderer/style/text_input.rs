use iced::Color;

/// Colors of a text input; the field's surface (fill, border, focus) is drawn
/// by the container around it (docs/design/UI_DESIGN_SYSTEM.md, "Text fields").
#[derive(Clone, Copy)]
pub struct Style {
    pub text: Color,
    pub placeholder: Color,
    pub cursor: Color,
    pub selection: Color,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            text: Color::WHITE,
            placeholder: Color::from_rgba(1.0, 1.0, 1.0, 0.3),
            cursor: Color::WHITE,
            selection: Color::from_rgba(1.0, 0.0, 1.0, 0.2),
        }
    }
}
