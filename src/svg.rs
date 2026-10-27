use crate::*;
use std::fmt::Write;

pub const SCREEN_DPI: f64 = 226.0;
pub const SCALE_FACTOR: f64 = 72.0 / SCREEN_DPI;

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
    let mut out =
        format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n{root}\n\t<g id=\"highlighters\">\n");
    for item in scene.line_items() {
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
    for line in scene.lines() {
        render_line(&mut out, line);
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
