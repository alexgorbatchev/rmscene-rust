//! Parse, construct and render reMarkable version 6 scene files.
#![doc = include_str!("../README.md")]

mod codec;
mod color;
mod error;
mod model;
mod stream;
mod svg;
mod tools;
mod writer;

pub use codec::{HEADER_V6, parse, parse_reader};
pub use color::{DEFAULT_HIGHLIGHTER_COLOR, extract_highlighter_color};
pub use error::{Error, Result};
pub use model::*;
pub use stream::DataStream;
pub use svg::{SCALE_FACTOR, SCREEN_DPI, SvgOptions, render_rm_to_svg, render_to_svg};
pub use tools::{Pen, PenKind};
pub use writer::DataWriter;
