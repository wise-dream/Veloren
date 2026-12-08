//! Drawing of the design system's flat "voxel" blocks: stepped corners, borders
//! and hard shadows built from plain rectangles
//! (docs/design/UI_DESIGN_SYSTEM.md, "Surfaces").

use super::{Primitive, style::container::Block};
use common::util::srgba_to_linear;
use iced::Rectangle;
use vek::Rgba;

fn linear(color: Rgba<u8>) -> Rgba<f32> { srgba_to_linear(color.map(|e| e as f32 / 255.0)) }

/// A rectangle with a `notch` x `notch` square cut out of each corner, as up to
/// three rectangles.
fn stepped(bounds: Rectangle, notch: f32, color: Rgba<f32>, out: &mut Vec<Primitive>) {
    if bounds.width <= 0.0 || bounds.height <= 0.0 || color.a == 0.0 {
        return;
    }
    let n = notch
        .min(bounds.width / 2.0)
        .min(bounds.height / 2.0)
        .max(0.0);
    if n <= 0.0 {
        out.push(Primitive::Rectangle {
            bounds,
            linear_color: color,
        });
        return;
    }
    out.push(Primitive::Rectangle {
        bounds: Rectangle {
            x: bounds.x,
            y: bounds.y + n,
            width: bounds.width,
            height: bounds.height - 2.0 * n,
        },
        linear_color: color,
    });
    for y in [bounds.y, bounds.y + bounds.height - n] {
        out.push(Primitive::Rectangle {
            bounds: Rectangle {
                x: bounds.x + n,
                y,
                width: bounds.width - 2.0 * n,
                height: n,
            },
            linear_color: color,
        });
    }
}

/// Primitives of a block (shadow, border, fill) for `bounds`; the content goes
/// on top.
pub fn block_primitives(bounds: Rectangle, block: &Block) -> Vec<Primitive> {
    let mut out = Vec::with_capacity(9);
    if let Some((color, offset)) = block.shadow {
        stepped(
            Rectangle {
                y: bounds.y + offset,
                ..bounds
            },
            block.notch,
            linear(color),
            &mut out,
        );
    }
    match block.border {
        Some((color, width)) if width > 0.0 => {
            stepped(bounds, block.notch, linear(color), &mut out);
            stepped(
                Rectangle {
                    x: bounds.x + width,
                    y: bounds.y + width,
                    width: bounds.width - 2.0 * width,
                    height: bounds.height - 2.0 * width,
                },
                block.notch,
                linear(block.fill),
                &mut out,
            );
        },
        _ => stepped(bounds, block.notch, linear(block.fill), &mut out),
    }
    out
}

/// A focus ring: the stepped shape of `bounds` grown by `gap + width`, with the
/// `gap` filled with `gap_color`, drawn *under* an opaque element. The gap
/// keeps the ring visible around elements of the ring's own color (the primary
/// button).
pub fn focus_outline(
    bounds: Rectangle,
    notch: f32,
    color: Rgba<u8>,
    width: f32,
    gap: Option<(Rgba<u8>, f32)>,
) -> Primitive {
    let grow = |by: f32| Rectangle {
        x: bounds.x - by,
        y: bounds.y - by,
        width: bounds.width + 2.0 * by,
        height: bounds.height + 2.0 * by,
    };
    let mut out = Vec::with_capacity(6);
    let gap_width = gap.map_or(0.0, |(_, w)| w);
    stepped(
        grow(gap_width + width),
        notch + gap_width + width,
        linear(color),
        &mut out,
    );
    if let Some((gap_color, gap_width)) = gap {
        stepped(
            grow(gap_width),
            notch + gap_width,
            linear(gap_color),
            &mut out,
        );
    }
    Primitive::Group { primitives: out }
}

/// A focus bar along the bottom edge inside `bounds`, clear of the stepped
/// corners, drawn over the block and under the content
pub fn focus_underline(bounds: Rectangle, notch: f32, color: Rgba<u8>, width: f32) -> Primitive {
    Primitive::Rectangle {
        bounds: Rectangle {
            x: bounds.x + notch,
            y: bounds.y + bounds.height - width,
            width: (bounds.width - 2.0 * notch).max(0.0),
            height: width,
        },
        linear_color: linear(color),
    }
}
