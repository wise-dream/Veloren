//! Icons of the design system: small voxel grids drawn as rectangles, so they
//! stay crisp at every UI scale and take any color
//! (docs/design/UI_DESIGN_SYSTEM.md, "Icons").
use iced::{Element, Hasher, Layout, Length, Point, Rectangle, Widget, layout};
use std::hash::Hash;
use vek::Rgba;

/// Rows of an icon, top to bottom; `#` is a filled cell, anything else is
/// empty. All rows have the same length.
pub type IconData = &'static [&'static str];

pub struct PixelIcon {
    data: IconData,
    size: u16,
    color: Option<Rgba<u8>>,
}

impl PixelIcon {
    /// `size`: height in UI units (the width follows the grid's aspect ratio).
    /// Without a color the icon takes the current text color (e.g. of the
    /// button it is in).
    pub fn new(data: IconData, size: u16) -> Self {
        Self {
            data,
            size,
            color: None,
        }
    }

    #[must_use]
    pub fn color(mut self, color: Rgba<u8>) -> Self {
        self.color = Some(color);
        self
    }

    fn dims(&self) -> (f32, f32) {
        let rows = self.data.len().max(1) as f32;
        let cols = self.data.first().map_or(1, |r| r.chars().count()).max(1) as f32;
        let h = self.size as f32;
        (h * cols / rows, h)
    }
}

impl<M, R> Widget<M, R> for PixelIcon
where
    R: Renderer,
{
    fn width(&self) -> Length { Length::Units(self.dims().0.round() as u16) }

    fn height(&self) -> Length { Length::Units(self.size) }

    fn layout(&self, _renderer: &R, limits: &layout::Limits) -> layout::Node {
        let (w, h) = self.dims();
        let limits = limits
            .width(<Self as Widget<M, R>>::width(self))
            .height(<Self as Widget<M, R>>::height(self));
        layout::Node::new(limits.resolve(iced::Size::new(w, h)))
    }

    fn draw(
        &self,
        renderer: &mut R,
        defaults: &R::Defaults,
        layout: Layout<'_>,
        _cursor_position: Point,
        _viewport: &Rectangle,
    ) -> R::Output {
        renderer.draw(self.data, self.color, layout.bounds(), defaults)
    }

    fn hash_layout(&self, state: &mut Hasher) {
        struct Marker;
        std::any::TypeId::of::<Marker>().hash(state);
        self.size.hash(state);
        self.data.len().hash(state);
        self.data.first().map(|r| r.len()).hash(state);
    }
}

pub trait Renderer: iced::Renderer {
    fn draw(
        &mut self,
        data: IconData,
        color: Option<Rgba<u8>>,
        bounds: Rectangle,
        defaults: &Self::Defaults,
    ) -> Self::Output;
}

impl<'a, M, R> From<PixelIcon> for Element<'a, M, R>
where
    R: Renderer,
{
    fn from(icon: PixelIcon) -> Element<'a, M, R> { Element::new(icon) }
}
