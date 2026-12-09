//! Reads KiCad symbol (`.kicad_sym`) and footprint (`.kicad_mod`) files.
//! Pure parsing: no file system or network access.

mod common;
pub mod sexpr;
pub mod symbol;

pub use common::{Fill, Graphic, Property};
