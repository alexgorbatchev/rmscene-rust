use crate::Color;

/// Leading LEB128 tag bytes preceding a Paper Pro BGRA color extension.
pub const HIGHLIGHTER_COLOR_TAG: [u8; 2] = [0x84, 0x01];

pub const DEFAULT_HIGHLIGHTER_COLOR: Color = Color::new(255, 235, 59);

/// Encodes a Paper Pro RGBA highlighter extension as `[0x84, 0x01, B, G, R, A]`.
///
/// Alpha values `1..=254` encode explicit opacity `a / 255.0`; `0` and `255`
/// select the renderer's fallback opacity in [`extract_highlighter_color`].
///
/// ```
/// use rmscene::{Color, encode_highlighter_rgba, extract_highlighter_color};
///
/// let encoded = encode_highlighter_rgba(242, 158, 255, 128);
/// assert_eq!(encoded, [0x84, 0x01, 255, 158, 242, 128]);
/// let decoded = extract_highlighter_color(&encoded, Color::new(0, 0, 0));
/// assert_eq!((decoded.r, decoded.g, decoded.b), (242, 158, 255));
/// assert!((decoded.alpha - 128.0 / 255.0).abs() < 1e-9);
/// ```
pub const fn encode_highlighter_rgba(r: u8, g: u8, b: u8, a: u8) -> [u8; 6] {
    [
        HIGHLIGHTER_COLOR_TAG[0],
        HIGHLIGHTER_COLOR_TAG[1],
        b,
        g,
        r,
        a,
    ]
}

/// Encodes a [`Color`] as a Paper Pro BGRA highlighter extension.
///
/// Non-positive or non-finite alpha encodes `0` (fallback opacity), alpha `>= 1.0`
/// encodes `255`, and fractional alpha in `(0.0, 1.0)` quantizes into `1..=254`.
pub fn encode_highlighter_color(color: Color) -> [u8; 6] {
    let alpha = if !color.alpha.is_finite() || color.alpha <= 0.0 {
        0
    } else if color.alpha >= 1.0 {
        255
    } else {
        (color.alpha * 255.0).round().clamp(1.0, 254.0) as u8
    };
    encode_highlighter_rgba(color.r, color.g, color.b, alpha)
}

/// Writes or updates the Paper Pro RGBA extension inside `LineItem::extra_value_data`,
/// preserving unrelated extension bytes.
pub fn set_highlighter_rgba(extra_value_data: &mut Vec<u8>, r: u8, g: u8, b: u8, a: u8) {
    let encoded = encode_highlighter_rgba(r, g, b, a);
    if let Some(index) = extra_value_data
        .windows(2)
        .position(|w| w == HIGHLIGHTER_COLOR_TAG)
    {
        if let Some(slot) = extra_value_data.get_mut(index..index + 6) {
            slot.copy_from_slice(&encoded);
            return;
        }
        extra_value_data.truncate(index);
    }
    extra_value_data.extend_from_slice(&encoded);
}

/// Writes or updates a [`Color`] as a Paper Pro RGBA extension inside `LineItem::extra_value_data`.
pub fn set_highlighter_color(extra_value_data: &mut Vec<u8>, color: Color) {
    let [_, _, b, g, r, a] = encode_highlighter_color(color);
    set_highlighter_rgba(extra_value_data, r, g, b, a);
}

pub fn extract_highlighter_color(data: &[u8], fallback: Color) -> Color {
    let Some(index) = data.windows(2).position(|w| w == HIGHLIGHTER_COLOR_TAG) else {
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
