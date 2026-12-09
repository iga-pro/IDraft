//! Reads KiCad symbol (`.kicad_sym`), footprint (`.kicad_mod`) and schematic
//! (`.kicad_sch`) files.
//! Pure parsing: no file system or network access.

mod common;
pub mod footprint;
pub mod schematic;
pub mod sexpr;
pub mod symbol;
pub mod view;

pub use common::{Fill, Graphic, Property};
