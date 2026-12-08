use super::{super::super::widget::image, container::Block};
use iced::Color;
use vek::Rgba;

/// How a focused button is marked: a ring around it, or a bar along its
/// bottom edge (`underline`, for quiet buttons that have no frame of their own)
#[derive(Clone, Copy)]
pub struct FocusRing {
    pub color: Rgba<u8>,
    pub width: f32,
    /// Ring only: color and width of the gap between ring and button
    pub gap: Option<(Rgba<u8>, f32)>,
    pub underline: bool,
}

/// Design system button surfaces per interaction state
/// (docs/design/UI_DESIGN_SYSTEM.md, "Buttons").
#[derive(Clone, Copy)]
pub struct BlockStates {
    pub active: Block,
    pub hover: Block,
    pub press: Block,
    pub disabled: Block,
}

#[derive(Clone, Copy)]
struct Background {
    default: image::Handle,
    hover: image::Handle,
    press: image::Handle,
    color: Rgba<u8>,
}

impl Background {
    fn new(image: image::Handle) -> Self {
        Self {
            default: image,
            hover: image,
            press: image,
            color: Rgba::white(),
        }
    }
}
// TODO: consider a different place for this
// Note: for now all buttons have an image background
#[derive(Clone, Copy)]
pub struct Style {
    background: Option<Background>,
    block: Option<BlockStates>,
    enabled_text: Color,
    disabled_text: Color,
    hover_text: Option<Color>,
    /// Keyboard focus ring: color, width and the gap between ring and button
    /// (color, width)
    focus: Option<FocusRing>,
}

impl Style {
    pub fn new(image: image::Handle) -> Self {
        Self {
            background: Some(Background::new(image)),
            ..Default::default()
        }
    }

    /// A button drawn as design system blocks instead of images
    pub fn block(states: BlockStates) -> Self {
        Self {
            block: Some(states),
            ..Default::default()
        }
    }

    #[must_use]
    pub fn hover_text_color(mut self, color: Color) -> Self {
        self.hover_text = Some(color);
        self
    }

    /// Draw the keyboard focus ring around this button
    #[must_use]
    pub fn focused(mut self, ring: FocusRing) -> Self {
        self.focus = Some(ring);
        self
    }

    pub fn focus(&self) -> Option<FocusRing> { self.focus }

    /// The block to draw for a state, if this is a block button
    pub fn block_for(&self, disabled: bool, hovered: bool, pressed: bool) -> Option<Block> {
        self.block.map(|b| {
            if disabled {
                b.disabled
            } else if hovered && pressed {
                b.press
            } else if hovered {
                b.hover
            } else {
                b.active
            }
        })
    }

    #[must_use]
    pub fn hover_image(mut self, image: image::Handle) -> Self {
        self.background = Some(match self.background {
            Some(mut background) => {
                background.hover = image;
                background
            },
            None => Background::new(image),
        });
        self
    }

    #[must_use]
    pub fn press_image(mut self, image: image::Handle) -> Self {
        self.background = Some(match self.background {
            Some(mut background) => {
                background.press = image;
                background
            },
            None => Background::new(image),
        });
        self
    }

    // TODO: this needs to be refactored since the color isn't used if there is no
    // background
    #[must_use]
    pub fn image_color(mut self, color: Rgba<u8>) -> Self {
        if let Some(background) = &mut self.background {
            background.color = color;
        }
        self
    }

    #[must_use]
    pub fn text_color(mut self, color: Color) -> Self {
        self.enabled_text = color;
        self
    }

    #[must_use]
    pub fn disabled_text_color(mut self, color: Color) -> Self {
        self.disabled_text = color;
        self
    }

    pub fn disabled(&self) -> (Option<(image::Handle, Rgba<u8>)>, Color) {
        (
            self.background.as_ref().map(|b| (b.default, b.color)),
            self.disabled_text,
        )
    }

    pub fn pressed(&self) -> (Option<(image::Handle, Rgba<u8>)>, Color) {
        (
            self.background.as_ref().map(|b| (b.press, b.color)),
            self.enabled_text,
        )
    }

    pub fn hovered(&self) -> (Option<(image::Handle, Rgba<u8>)>, Color) {
        (
            self.background.as_ref().map(|b| (b.hover, b.color)),
            self.hover_text.unwrap_or(self.enabled_text),
        )
    }

    pub fn active(&self) -> (Option<(image::Handle, Rgba<u8>)>, Color) {
        (
            self.background.as_ref().map(|b| (b.default, b.color)),
            self.enabled_text,
        )
    }
}

impl Default for Style {
    fn default() -> Self {
        Self {
            background: None,
            block: None,
            enabled_text: Color::WHITE,
            disabled_text: Color::from_rgb(0.5, 0.5, 0.5),
            hover_text: None,
            focus: None,
        }
    }
}
