use super::super::{super::widget::pixel_icon, Defaults, IcedRenderer, Primitive};
use common::util::srgba_to_linear;
use iced::{Rectangle, mouse};
use vek::Rgba;

impl pixel_icon::Renderer for IcedRenderer {
    fn draw(
        &mut self,
        data: pixel_icon::IconData,
        color: Option<Rgba<u8>>,
        bounds: Rectangle,
        defaults: &Defaults,
    ) -> Self::Output {
        let color = color.unwrap_or_else(|| {
            let c = defaults.text_color;
            Rgba::new(c.r, c.g, c.b, c.a).map(|e| (e * 255.0).round() as u8)
        });
        let rows = data.len().max(1) as f32;
        let cols = data.first().map_or(1, |r| r.chars().count()).max(1) as f32;
        let (cw, ch) = (bounds.width / cols, bounds.height / rows);
        let linear_color = srgba_to_linear(color.map(|e| e as f32 / 255.0));
        let mut primitives = Vec::new();
        for (y, row) in data.iter().enumerate() {
            // one rectangle per horizontal run of filled cells
            let mut run: Option<usize> = None;
            let cells: Vec<bool> = row.chars().map(|c| c == '#').collect();
            for x in 0..=cells.len() {
                let filled = cells.get(x).copied().unwrap_or(false);
                match (filled, run) {
                    (true, None) => run = Some(x),
                    (false, Some(start)) => {
                        primitives.push(Primitive::Rectangle {
                            bounds: Rectangle {
                                x: bounds.x + start as f32 * cw,
                                y: bounds.y + y as f32 * ch,
                                width: (x - start) as f32 * cw,
                                height: ch,
                            },
                            linear_color,
                        });
                        run = None;
                    },
                    _ => {},
                }
            }
        }
        (
            Primitive::Group { primitives },
            mouse::Interaction::default(),
        )
    }
}
