//! Reads KiCad symbol (`.kicad_sym`) and footprint (`.kicad_mod`) files.
//! Pure parsing: no file system or network access.

mod common;
pub mod footprint;
pub mod sexpr;
pub mod symbol;
pub mod view;

pub use common::{Fill, Graphic, Property};
