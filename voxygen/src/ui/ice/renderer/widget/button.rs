use super::super::{super::Rotation, Defaults, IcedRenderer, Primitive, style};
use iced::{Element, Layout, Point, Rectangle, button, mouse};

impl button::Renderer for IcedRenderer {
    // TODO: what if this gets large enough to not be copied around?
    type Style = style::button::Style;

    const DEFAULT_PADDING: iced::Padding = iced::Padding::ZERO;

    fn draw<M>(
        &mut self,
        _defaults: &Self::Defaults,
        bounds: Rectangle,
        cursor_position: Point,
        is_disabled: bool,
        is_pressed: bool,
        style: &Self::Style,
        content: &Element<'_, M, Self>,
        content_layout: Layout<'_>,
    ) -> Self::Output {
        let is_mouse_over = bounds.contains(cursor_position);

        let (maybe_image, text_color) = if is_disabled {
            style.disabled()
        } else if is_mouse_over {
            if is_pressed {
                style.pressed()
            } else {
                style.hovered()
            }
        } else {
            style.active()
        };

        let (content, _) = content.draw(
            self,
            &Defaults { text_color },
            content_layout,
            cursor_position,
            &bounds,
        );

        let block = style.block_for(is_disabled, is_mouse_over, is_pressed);
        let primitive = if let Some(block) = block {
            let mut primitives = Vec::with_capacity(9);
            let ring = style.focus();
            if let Some(ring) = ring.filter(|r| !r.underline) {
                primitives.push(super::super::block::focus_outline(
                    bounds,
                    block.notch,
                    ring.color,
                    ring.width,
                    ring.gap,
                ));
            }
            primitives.extend(super::super::block::block_primitives(bounds, &block));
            if let Some(ring) = ring.filter(|r| r.underline) {
                primitives.push(super::super::block::focus_underline(
                    bounds,
                    block.notch,
                    ring.color,
                    ring.width,
                ));
            }
            primitives.push(content);
            Primitive::Group { primitives }
        } else if let Some((handle, color)) = maybe_image {
            let background = Primitive::Image {
                handle: (handle, Rotation::None),
                bounds,
                color,
                source_rect: None,
            };

            Primitive::Group {
                primitives: vec![background, content],
            }
        } else {
            content
        };

        let mouse_interaction = if is_mouse_over {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        };

        (primitive, mouse_interaction)
    }
}
