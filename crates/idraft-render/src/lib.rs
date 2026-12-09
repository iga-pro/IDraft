//! Drawing for IDraft: the scene primitives that the core builds and the
//! window, screenshots, SVG and PDF all draw, plus text outlines and the
//! PNG, SVG and PDF writers.
//!
//! Coordinates are whole nanometres with the y axis pointing down.

pub mod pdf;
pub mod png;
pub mod scene;
pub mod shape;
pub mod svg;
pub mod text;
