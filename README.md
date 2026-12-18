`rmscene` reads, writes and renders reMarkable version 6 `.rm` scene files for Rust applications that work with native tablet strokes.

# What It Does

- **Binary scenes**: Decodes and constructs tagged blocks, CRDT identifiers, last-writer-wins values and version 1/2 stroke points, including high-level `SceneBuilder`/`LayerBuilder` construction and layer extraction/merge helpers.
- **Metadata preservation**: Retains unknown blocks, trailing fields, timestamps, optional attributes and duplicate author records.
- **Stroke rendering**: Applies pressure, speed and tilt curves across eleven tool families and exports full or layer-filtered SVG with highlighters beneath pen ink.
- **Paper Pro colors**: Encodes and extracts BGRA highlighter colors and alpha on native stroke extensions.

# How It Works

1. Pass file bytes to `parse`, or a reader to `parse_reader`.
2. Inspect or edit the returned scene and its blocks.
3. Call `to_bytes` for native binary output or `to_svg` for a vector preview.

# How it Really Works

- Parsing and rendering run synchronously. `parse_reader` reads its input to completion; parsed scenes own their data. Calls keep no shared mutable state and read no environment variables, network services or files themselves.
- Parsing rejects invalid headers, overflowing varints, truncated envelopes, invalid UTF-8 labels and point lengths that do not match their format. Inner block readers cannot consume bytes from a following block.
- Unknown block types and unknown line/group value types remain opaque and writable. Known blocks preserve trailing bytes, including nested string, LWW and author extensions. Known fields must appear in their format-defined order.
- Version 1 point telemetry is converted to the same integer model as version 2. Arbitrary floating-point telemetry therefore undergoes quantization; this is not a byte-preserving editor for every possible version 1 encoding.
- SVG uses 72/226 points per tablet coordinate. All highlighters, including shaders, precede ordinary ink. Output is a preview of the stored stroke items; it does not resolve CRDT deletion/reordering, render text/glyph blocks or reconstruct document backgrounds.
- Writes propagate I/O failures and handle partial writes. Subblocks and top-level blocks are buffered before their lengths are emitted. A failing output sink can still contain a partial scene; the library makes no filesystem writes or atomic-save guarantees.

# Installation

From a sibling Rust application's directory, add the local package:

```sh
cargo add rmscene --path ../rmscene
```

# Quick Start

```rust
use rmscene::{Block, BlockData, Item, Line, LineItem, Point, Scene, SvgOptions};

fn main() -> rmscene::Result<()> {
    let line = Line {
        points: vec![
            Point { x: 0.0, y: 0.0, ..Point::default() },
            Point { x: 100.0, y: 50.0, ..Point::default() },
        ],
        ..Line::default()
    };
    let scene = Scene {
        blocks: vec![Block::new(BlockData::Line(LineItem {
            item: Item { value: Some(line), ..Item::default() },
            ..LineItem::default()
        }))],
    };
    let bytes = scene.to_bytes()?;
    let parsed = rmscene::parse(&bytes)?;
    assert_eq!(parsed.lines().count(), 1);
    let svg = parsed.to_svg(&SvgOptions::default());
    assert!(svg.contains("<polyline"));
    Ok(())
}
```

# API

| Entry point | Result | Purpose |
| :--- | :--- | :--- |
| `parse(&[u8])` | `Result<Scene>` | Validates the header and decodes a complete scene. |
| `parse_reader(impl Read)` | `Result<Scene>` | Reads and decodes a scene, propagating reader failures. |
| `SceneBuilder` / `LayerBuilder` | `Scene` | Constructs valid v6 scenes with author/migration metadata, root/named layers and CRDT-linked strokes. |
| `Scene::to_bytes()` | `Result<Vec<u8>>` | Encodes every block with its envelope metadata. |
| `Scene::to_svg(&SvgOptions)` | `String` | Renders the scene's stroke items. |
| `Scene::to_svg_filtered(&SvgOptions, &LayerFilter)` | `String` | Renders strokes filtered by visibility, layer names or layer node IDs. |
| `Scene::layers()` / `extract_layer_*` / `merge_layer` / `replace_layer_*` | `Vec<LayerInfo>` / `Option<Scene>` | Inspects, extracts, merges, replaces or removes layers while preserving CRDT structure and unknown blocks. |
| `Scene::lines()` / `highlighters()` | Iterators over `&Line` | Separates ordinary strokes and highlighter tools. |
| `DataStream` / `DataWriter` | Tagged binary reader/writer | Reads or constructs individual primitives, values, points and blocks. |
| `Pen::new(PenTool, PenColor, f64)` | `Pen` | Calculates segment width, color and opacity from point telemetry. |
| `encode_highlighter_rgba` / `extract_highlighter_color` | `[u8; 6]` / `Color` | Symmetrically encodes and decodes Paper Pro BGRA color extensions. |

Public fields expose envelope versions, timestamps and preserved extension bytes. `LwwValue::value_is_ascii` preserves the binary string encoding flag; it applies to string values. Palette and tool IDs use open numeric types so unrecognized identifiers survive decoding.

# Configuration

| `SvgOptions` field | Type | Default | Purpose |
| :--- | :--- | :--- | :--- |
| `width_pt` | `f64` | `447.874` | SVG width in points. |
| `height_pt` | `f64` | `595.275` | SVG height in points. |
| `view_box` | `Option<String>` | Centered A5 view box | Explicit view box, escaped as an XML attribute. |
| `highlighter_opacity` | `f64` | `0.45` | Opacity when no native color extension supplies alpha. |
| `highlighter_width` | `f64` | `10.0` | Highlighter width; shader strokes use `16.0`. |

Use finite dimensions and valid SVG view-box coordinates. Native BGRA alpha values from 1 through 254 override configured opacity; 0 and 255 select the native-color fallback opacity.

# Compatibility

The supported format and stroke curves derive from [go-rmscene](https://github.com/alexgorbatchev/go-rmscene). The Rust API uses owned structs, enums, iterators and typed errors. It has no external dependencies. Typed decoding covers migration, scene tree, tree node, group item, line item, author IDs, page info and scene info blocks; other types are opaque.

The parser rejects partial block-size prefixes and actual 64-bit varint overflow. It preserves metadata that the Go parser discards, escapes custom SVG attributes and accepts unknown item kinds as opaque blocks. SVG segment boundaries handle actual coordinates of `-1`; brush pressure interpolates from white to the selected palette color, including colored ink at full pressure.

# License

[MIT](LICENSE), copyright 2026 Alex Gorbatchev and upstream contributors.
