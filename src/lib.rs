//! Parse, construct and render reMarkable version 6 scene files.
#![doc = include_str!("../README.md")]

mod builder;
mod codec;
mod color;
mod error;
mod layers;
mod model;
mod stream;
mod svg;
mod tools;
mod writer;

pub use builder::{DEFAULT_AUTHOR_UUID, LayerBuilder, SceneBuilder};
pub use codec::{HEADER_V6, parse, parse_reader};
pub use color::{
    DEFAULT_HIGHLIGHTER_COLOR, HIGHLIGHTER_COLOR_TAG, encode_highlighter_color,
    encode_highlighter_rgba, extract_highlighter_color, set_highlighter_color,
    set_highlighter_rgba,
};
pub use error::{Error, Result};
pub use layers::{
    LayerInfo, extract_layer_by_id, extract_layer_by_name, find_layer_by_id, find_layer_by_name,
    layer_line_items, list_layers, merge_layer, merge_scene, remove_layer_by_id,
    remove_layer_by_name, replace_layer_by_id, replace_layer_by_name,
};
pub use model::*;
pub use stream::DataStream;
pub use svg::{
    LayerFilter, SCALE_FACTOR, SCREEN_DPI, SvgOptions, render_rm_to_svg, render_to_svg,
    render_to_svg_filtered,
};
pub use tools::{Pen, PenKind};
pub use writer::DataWriter;
