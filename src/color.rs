use crate::Color;

pub const DEFAULT_HIGHLIGHTER_COLOR: Color = Color::new(255, 235, 59);

pub fn extract_highlighter_color(data: &[u8], fallback: Color) -> Color {
    let Some(index) = data.windows(2).position(|w| w == [0x84, 0x01]) else {
        return fallback;
    };
    let Some(bgra) = data.get(index + 2..index + 6) else {
        return fallback;
    };
    let alpha = match bgra[3] {
        1..=254 => f64::from(bgra[3]) / 255.0,
        _ if fallback.alpha != 0.0 => fallback.alpha,
        _ => 0.45,
    };
    Color {
        r: bgra[2],
        g: bgra[1],
        b: bgra[0],
        alpha,
    }
}
