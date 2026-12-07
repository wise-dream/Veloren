//! Design system of the game interface: tokens, icons, components and keyboard
//! focus.
//!
//! The standard itself, with the rules for using all of this, is
//! docs/design/UI_DESIGN_SYSTEM.md; screen layout rules are
//! docs/design/SCREEN_STANDARDS.md. Every new or redesigned screen is built
//! from these parts.
pub mod components;
pub mod focus;
pub mod icons;
pub mod tokens;

pub use components::*;
pub use focus::FocusRing;
pub use tokens::{color, layout, motion, size, space, text};
