//! Design tokens of the game interface. The values and the rules for using them
//! are described in docs/design/UI_DESIGN_SYSTEM.md; keep both in step.
//!
//! Units: UI units of the iced interface. With the default scale ("relative to
//! 1920x1080") the screen is always 900 units high (1 unit = 1.2 px at 1080p,
//! 0.8 px at 720p, 1.6 px at 1440p), whatever its width.

/// Colors, sRGB. One family with the project site (distribution/site): the
/// world is the picture, the interface is the ground under it.
pub mod color {
    use vek::Rgba;

    const fn rgb(r: u8, g: u8, b: u8) -> Rgba<u8> { Rgba::new(r, g, b, 255) }

    /// Primary action, keyboard focus, links. Text on it: `EARTH`.
    pub const SUN: Rgba<u8> = rgb(0xf2, 0xc4, 0x7e);
    pub const SUN_HOVER: Rgba<u8> = rgb(0xf8, 0xd6, 0x9e);
    pub const SUN_PRESS: Rgba<u8> = rgb(0xd9, 0xa9, 0x5e);
    /// Panels
    pub const EARTH: Rgba<u8> = rgb(0x2a, 0x1f, 0x15);
    /// Raised surfaces: secondary buttons, hover of quiet controls, notices
    pub const EARTH_RAISED: Rgba<u8> = rgb(0x3a, 0x2b, 0x1e);
    pub const EARTH_HIGH: Rgba<u8> = rgb(0x4a, 0x38, 0x27);
    /// Sunken surfaces: text fields, tracks
    pub const SOIL: Rgba<u8> = rgb(0x1d, 0x15, 0x0e);
    /// Hard shadows and scrims
    pub const BEDROCK: Rgba<u8> = rgb(0x0f, 0x12, 0x14);
    /// Text
    pub const BONE: Rgba<u8> = rgb(0xf3, 0xe6, 0xce);
    /// Secondary text (contrast 8.3:1 on EARTH)
    pub const BONE_DIM: Rgba<u8> = rgb(0xc8, 0xb8, 0x9c);
    /// Version, disabled text, placeholders (4.9:1 on EARTH, 5.5:1 on SOIL);
    /// not for content
    pub const BONE_FAINT: Rgba<u8> = rgb(0x9a, 0x8c, 0x76);
    /// Borders of controls at rest (3.2:1 on EARTH, 3.6:1 on SOIL: the edge of
    /// a field must be visible, WCAG 1.4.11)
    pub const LINE: Rgba<u8> = rgb(0x86, 0x6b, 0x4d);
    /// Borders of hovered controls
    pub const LINE_STRONG: Rgba<u8> = rgb(0xa4, 0x8a, 0x68);
    /// Dividers and other lines that only group content
    pub const LINE_SOFT: Rgba<u8> = rgb(0x5a, 0x46, 0x32);
    /// Online, success
    pub const LICHEN: Rgba<u8> = rgb(0x9c, 0xc5, 0x9a);
    /// Error, offline
    pub const EMBER: Rgba<u8> = rgb(0xec, 0x84, 0x55);
    pub const TRANSPARENT: Rgba<u8> = Rgba::new(0, 0, 0, 0);

    pub const fn alpha(c: Rgba<u8>, a: u8) -> Rgba<u8> { Rgba::new(c.r, c.g, c.b, a) }

    /// For iced text colors
    pub fn iced(c: Rgba<u8>) -> iced::Color {
        iced::Color::from_rgba8(c.r, c.g, c.b, c.a as f32 / 255.0)
    }
}

/// Spacing scale: every gap and padding is one of these.
pub mod space {
    pub const XXS: u16 = 4;
    pub const XS: u16 = 8;
    pub const S: u16 = 12;
    pub const M: u16 = 16;
    pub const L: u16 = 24;
    pub const XL: u16 = 32;
    pub const XXL: u16 = 48;
    pub const XXXL: u16 = 64;
}

/// Type scale (UI units). `DISPLAY`, `TITLE` and `CTA` use the pixel display
/// face: they are multiples of 40 so the pixel grid stays sharp at 720p, 1080p,
/// 1440p and 2160p. The rest use the text face; nothing is smaller than
/// `CAPTION` (13.6 px at 720p).
pub mod text {
    pub const DISPLAY: u16 = 80;
    pub const TITLE: u16 = 40;
    pub const CTA: u16 = 40;
    pub const HEADING: u16 = 28;
    pub const LEAD: u16 = 23;
    pub const BODY: u16 = 21;
    pub const LABEL: u16 = 19;
    pub const CAPTION: u16 = 17;
}

/// Sizes of controls and surfaces
pub mod size {
    /// Height of text fields and regular buttons
    pub const CONTROL: u16 = 48;
    /// Height of quiet buttons (links, notice actions, the footer) and of
    /// mode switches; of text fields too in the compact density
    pub const CONTROL_COMPACT: u16 = 40;
    /// Height of the primary action
    pub const CTA: u16 = 60;
    /// Corner step of blocks ("voxel" corners)
    pub const NOTCH: f32 = 4.0;
    /// Hard shadow under raised blocks
    pub const SHADOW: f32 = 4.0;
    pub const BORDER: f32 = 2.0;
    /// Keyboard focus ring and its distance from the control
    pub const FOCUS: f32 = 3.0;
    pub const FOCUS_GAP: f32 = 2.0;
    /// Icons: 12x12 grids, so 18 = 1.5 units per cell, 24 = 2 units per cell
    pub const ICON: u16 = 18;
    pub const ICON_L: u16 = 24;
}

/// Screen layout (docs/design/SCREEN_STANDARDS.md)
pub mod layout {
    /// Width of the side panel of full-screen menus
    pub const PANEL: u16 = 560;
    /// Inner padding of the side panel
    pub const PANEL_PAD: u16 = 56;
    /// Below this height the compact density is used (smaller gaps, no tagline)
    pub const COMPACT_HEIGHT: f32 = 880.0;
    /// Smallest supported screen in UI units (e.g. 1280x720 at UI scale 1.0).
    /// Everything must fit and stay usable down to this size; the menu does
    /// not offer a UI scale that would go below it, and smaller windows are
    /// scaled down to it.
    pub const MIN_WIDTH: f32 = 680.0;
    pub const MIN_HEIGHT: f32 = 600.0;
    /// Width of dialogs
    pub const DIALOG: u16 = 600;
}

/// Motion: durations in seconds. Motion answers an action or shows that
/// something is in progress; nothing moves on its own just for decoration.
pub mod motion {
    /// One step of the loading indicator (three blocks lighting up in turn)
    pub const LOADER_STEP: f64 = 0.22;
}
