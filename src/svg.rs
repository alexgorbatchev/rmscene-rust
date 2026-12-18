use crate::{layers::SceneIndex, *};
use std::collections::HashSet;
use std::fmt::Write;

pub const SCREEN_DPI: f64 = 226.0;
pub const SCALE_FACTOR: f64 = 72.0 / SCREEN_DPI;

/// Selects which layers' strokes are included by [`render_to_svg_filtered`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum LayerFilter {
    /// Render every stroke in the scene regardless of layer visibility (matches [`render_to_svg`]).
    #[default]
    All,
    /// Render only strokes whose owning layer is visible (strokes without a layer node remain included).
    VisibleOnly,
    /// Render only strokes belonging to layers matching any of the given names.
    ByNames(Vec<String>),
    /// Render only strokes belonging to layers matching any of the given `Group::node_id` values.
    ByIds(Vec<CrdtId>),
}

impl LayerFilter {
    pub fn by_name(name: impl Into<String>) -> Self {
        Self::ByNames(vec![name.into()])
    }
    pub fn by_names<I, S>(names: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self::ByNames(names.into_iter().map(Into::into).collect())
    }
    pub fn by_id(id: CrdtId) -> Self {
        Self::ByIds(vec![id])
    }
    pub fn by_ids<I: IntoIterator<Item = CrdtId>>(ids: I) -> Self {
        Self::ByIds(ids.into_iter().collect())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SvgOptions {
    pub width_pt: f64,
    pub height_pt: f64,
    pub view_box: Option<String>,
    pub highlighter_opacity: f64,
    pub highlighter_width: f64,
}
impl Default for SvgOptions {
    fn default() -> Self {
        Self {
            width_pt: 447.874,
            height_pt: 595.275,
            view_box: None,
            highlighter_opacity: 0.45,
            highlighter_width: 10.0,
        }
    }
}
fn attr(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub fn render_rm_to_svg(bytes: &[u8], options: &SvgOptions) -> Result<String> {
    if bytes.is_empty() {
        return Ok(render_to_svg(&Scene::default(), options));
    }
    Ok(render_to_svg(&parse(bytes)?, options))
}

pub fn render_to_svg(scene: &Scene, options: &SvgOptions) -> String {
    render_to_svg_filtered(scene, options, &LayerFilter::All)
}

/// Renders a scene to SVG while filtering strokes according to `filter`.
///
/// Always preserves `<g id="highlighters">` before `<g id="pen_strokes">`,
/// Paper Pro BGRA color extraction, and `render_to_svg` output when `filter` is
/// [`LayerFilter::All`].
///
/// ```
/// use rmscene::{LayerFilter, Line, PenColor, PenTool, Point, SceneBuilder, SvgOptions};
///
/// let stroke = Line {
///     tool: PenTool::FINELINER,
///     color: PenColor::BLUE,
///     points: vec![
///         Point { x: 0.0, y: 0.0, ..Point::default() },
///         Point { x: 40.0, y: 20.0, ..Point::default() },
///     ],
///     ..Line::default()
/// };
/// let scene = SceneBuilder::new()
///     .with_layer("Ink", |l| { l.line(stroke.clone()); })
///     .with_layer("Hidden", |l| { l.visible(false).line(stroke); })
///     .build();
/// let svg = scene.to_svg_filtered(&SvgOptions::default(), &LayerFilter::VisibleOnly);
/// assert_eq!(svg.matches("<polyline").count(), 1);
/// ```
pub fn render_to_svg_filtered(scene: &Scene, options: &SvgOptions, filter: &LayerFilter) -> String {
    let view_box = options.view_box.clone().unwrap_or_else(|| {
        format!(
            "{:.3} 0.0 {:.3} {:.3}",
            -options.width_pt / 2.0,
            options.width_pt,
            options.height_pt
        )
    });
    let root = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" height=\"{:.3}\" width=\"{:.3}\" viewBox=\"{}\">",
        options.height_pt,
        options.width_pt,
        attr(&view_box)
    );
    if scene.blocks.is_empty() {
        return format!("{root}</svg>");
    }

    enum Matcher {
        All,
        Visible(SceneIndex),
        Selected(SceneIndex, HashSet<CrdtId>),
    }

    let matcher = match filter {
        LayerFilter::All => Matcher::All,
        LayerFilter::VisibleOnly => Matcher::Visible(SceneIndex::analyze(scene)),
        LayerFilter::ByNames(names) => {
            let idx = SceneIndex::analyze(scene);
            let allowed = idx.layers_by_names(names);
            Matcher::Selected(idx, allowed)
        }
        LayerFilter::ByIds(ids) => {
            let idx = SceneIndex::analyze(scene);
            let allowed = ids.iter().copied().collect();
            Matcher::Selected(idx, allowed)
        }
    };

    let include_item = |item: &LineItem| -> bool {
        match &matcher {
            Matcher::All => true,
            Matcher::Visible(idx) => idx
                .owning_layer(item.parent_id)
                .is_none_or(|layer_id| idx.is_visible(layer_id)),
            Matcher::Selected(idx, allowed) => {
                idx.owning_layer(item.parent_id)
                    .is_some_and(|layer_id| allowed.contains(&layer_id))
                    || allowed.contains(&item.parent_id)
            }
        }
    };

    let mut out =
        format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n{root}\n\t<g id=\"highlighters\">\n");
    for item in scene.line_items() {
        if !include_item(item) {
            continue;
        }
        let Some(line) = &item.item.value else {
            continue;
        };
        if !line.tool.is_highlighter() || line.points.is_empty() {
            continue;
        }
        let color = extract_highlighter_color(&item.extra_value_data, DEFAULT_HIGHLIGHTER_COLOR);
        let opacity = if color.alpha > 0.0 {
            color.alpha
        } else {
            options.highlighter_opacity
        };
        let width = if line.tool.0 == 23 {
            16.0
        } else {
            options.highlighter_width
        };
        write!(out,"\t\t<polyline fill=\"none\" stroke=\"{color}\" stroke-opacity=\"{opacity:.2}\" stroke-width=\"{width:.1}\" stroke-linecap=\"square\" stroke-linejoin=\"round\" points=\"").expect("String write");
        for (i, p) in line.points.iter().enumerate() {
            if i > 0 {
                out.push(' ');
            }
            write!(
                out,
                "{:.3},{:.3}",
                f64::from(p.x) * SCALE_FACTOR,
                f64::from(p.y) * SCALE_FACTOR
            )
            .expect("String write");
        }
        out.push_str("\" />\n");
    }
    out.push_str("\t</g>\n\t<g id=\"pen_strokes\">\n");
    for item in scene.line_items() {
        if !include_item(item) {
            continue;
        }
        let Some(line) = &item.item.value else {
            continue;
        };
        if !line.tool.is_highlighter() {
            render_line(&mut out, line);
        }
    }
    out.push_str("\t</g>\n</svg>\n");
    out
}

fn render_line(out: &mut String, line: &Line) {
    let pen = Pen::new(line.tool, line.color, line.thickness_scale);
    let mut last_width = 0.0;
    let mut previous: Option<&Point> = None;
    for (i, p) in line.points.iter().enumerate() {
        if i % pen.segment_length == 0 {
            if previous.is_some() {
                out.push_str("\" />\n");
            }
            let color = pen.segment_color(p);
            let width = pen.segment_width(p, last_width);
            let opacity = pen.segment_opacity(p);
            write!(out,"\t\t<polyline fill=\"none\" stroke=\"{color}\" stroke-opacity=\"{opacity:.3}\" stroke-width=\"{:.3}\" stroke-linecap=\"{}\" stroke-linejoin=\"round\" points=\"",width*SCALE_FACTOR,pen.linecap).expect("String write");
            if let Some(last) = previous {
                write!(
                    out,
                    "{:.3},{:.3} ",
                    f64::from(last.x) * SCALE_FACTOR,
                    f64::from(last.y) * SCALE_FACTOR
                )
                .expect("String write");
            }
            last_width = width;
        }
        write!(
            out,
            "{:.3},{:.3} ",
            f64::from(p.x) * SCALE_FACTOR,
            f64::from(p.y) * SCALE_FACTOR
        )
        .expect("String write");
        previous = Some(p);
    }
    if previous.is_some() {
        out.push_str("\" />\n");
    }
}
