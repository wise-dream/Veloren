use super::super::super::widget::image;
use vek::Rgba;

/// Container Border
#[derive(Clone, Copy)]
pub enum Border {
    DoubleCornerless {
        inner: Rgba<u8>,
        outer: Rgba<u8>,
    },
    Image {
        corner: image::Handle,
        edge: image::Handle,
    },
    None,
}

/// A flat block of the design system (docs/design/UI_DESIGN_SYSTEM.md,
/// "Surfaces"): solid fill, optional border, stepped ("voxel") corners and an
/// optional hard shadow below it. Sizes are in UI units.
#[derive(Clone, Copy, PartialEq)]
pub struct Block {
    pub fill: Rgba<u8>,
    /// Border color and width
    pub border: Option<(Rgba<u8>, f32)>,
    /// Size of the square cut out of each corner (0 = square corners)
    pub notch: f32,
    /// Shadow color and vertical offset; drawn under the block
    pub shadow: Option<(Rgba<u8>, f32)>,
}

impl Block {
    pub const fn fill(fill: Rgba<u8>) -> Self {
        Self {
            fill,
            border: None,
            notch: 0.0,
            shadow: None,
        }
    }

    #[must_use]
    pub const fn border(mut self, color: Rgba<u8>, width: f32) -> Self {
        self.border = Some((color, width));
        self
    }

    #[must_use]
    pub const fn notch(mut self, notch: f32) -> Self {
        self.notch = notch;
        self
    }

    #[must_use]
    pub const fn shadow(mut self, color: Rgba<u8>, offset: f32) -> Self {
        self.shadow = Some((color, offset));
        self
    }
}

/// Background of the container
#[derive(Clone, Copy, Default)]
pub enum Style {
    Image(image::Handle, Rgba<u8>),
    Color(Rgba<u8>, Border),
    /// Design system block
    Block(Block),
    /// Image scaled to cover the whole container, cropped around `focus` (0..1
    /// from the top-left corner of the image), so that any aspect ratio
    /// keeps the subject in view.
    Cover {
        image: image::Handle,
        focus: vek::Vec2<f32>,
        tint: Rgba<u8>,
    },
    /// Vertical gradient (scrims over pictures)
    Gradient {
        top: Rgba<u8>,
        bottom: Rgba<u8>,
    },
    #[default]
    None,
}

impl Style {
    /// Shorthand for common case where the color of the image is not modified
    pub fn image(image: image::Handle) -> Self { Self::Image(image, Rgba::broadcast(255)) }

    /// Shorthand for a design system block
    pub fn block(block: Block) -> Self { Self::Block(block) }

    /// Shorthand for a color background with no border
    pub fn color(color: Rgba<u8>) -> Self { Self::Color(color, Border::None) }

    /// Shorthand for a color background with a cornerless border
    pub fn color_with_double_cornerless_border(
        color: Rgba<u8>,
        inner: Rgba<u8>,
        outer: Rgba<u8>,
    ) -> Self {
        Self::Color(color, Border::DoubleCornerless { inner, outer })
    }

    /// Shorthand for a color background with image borders where the corners
    /// are inset
    pub fn color_with_image_border(
        color: Rgba<u8>,
        corner: image::Handle,
        edge: image::Handle,
    ) -> Self {
        Self::Color(color, Border::Image { corner, edge })
    }
}
