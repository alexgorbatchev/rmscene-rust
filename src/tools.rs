use crate::{Color, PenColor, PenTool, Point};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PenKind {
    Fineliner,
    Ballpoint,
    Marker,
    Pencil,
    MechanicalPencil,
    Paintbrush,
    Calligraphy,
    Highlighter,
    Shader,
    Eraser,
    EraserArea,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pen {
    pub kind: PenKind,
    pub color: Color,
    pub width: f64,
    pub segment_length: usize,
    pub linecap: &'static str,
    pub opacity: f64,
}
impl Pen {
    pub fn new(tool: PenTool, color: PenColor, scale: f64) -> Self {
        let kind = match tool.0 {
            0 | 12 => PenKind::Paintbrush,
            1 | 14 => PenKind::Pencil,
            2 | 15 => PenKind::Ballpoint,
            3 | 16 => PenKind::Marker,
            5 | 18 => PenKind::Highlighter,
            6 => PenKind::Eraser,
            7 | 13 => PenKind::MechanicalPencil,
            8 => PenKind::EraserArea,
            21 => PenKind::Calligraphy,
            23 => PenKind::Shader,
            _ => PenKind::Fineliner,
        };
        let (width, segment_length, linecap, opacity) = match kind {
            PenKind::Fineliner => (scale * 1.8, 1000, "round", 1.0),
            PenKind::Ballpoint => (scale, 5, "round", 1.0),
            PenKind::Marker => (scale, 3, "round", 1.0),
            PenKind::Pencil | PenKind::Paintbrush | PenKind::Calligraphy => {
                (scale, 2, "round", 1.0)
            }
            PenKind::MechanicalPencil => (scale * scale, 1000, "round", 0.7),
            PenKind::Highlighter => (15.0, 1000, "square", 0.3),
            PenKind::Shader => (12.0, 1000, "round", 0.1),
            PenKind::Eraser => (scale * 2.0, 1000, "square", 1.0),
            PenKind::EraserArea => (scale, 1000, "square", 0.0),
        };
        Self {
            kind,
            color: if matches!(kind, PenKind::Eraser | PenKind::EraserArea) {
                Color::new(255, 255, 255)
            } else {
                color.rgb()
            },
            width,
            segment_length,
            linecap,
            opacity,
        }
    }
    pub fn segment_width(&self, p: &Point, last: f64) -> f64 {
        let pressure = f64::from(p.pressure) / 255.0;
        let width = f64::from(p.width) / 4.0;
        let speed = f64::from(p.speed) / 4.0;
        let tilt = f64::from(p.direction) * std::f64::consts::TAU / 255.0;
        match self.kind {
            PenKind::Ballpoint => ((0.5 + pressure) + width - 0.5 * (speed / 50.0)).max(0.1),
            PenKind::Marker => (0.9 * (width - 0.4 * tilt) + 0.1 * last).max(0.1),
            PenKind::Pencil => (0.7
                * ((0.8 * self.width + 0.5 * pressure) * width
                    - 0.25 * tilt.powf(1.8)
                    - 0.6 * speed / 50.0))
                .min(self.width * 10.0)
                .max(0.1),
            PenKind::Paintbrush => {
                (0.7 * ((1.0 + 1.4 * pressure) * width - 0.5 * tilt - speed / 50.0)).max(0.1)
            }
            PenKind::Calligraphy => {
                (0.9 * ((1.0 + pressure) * width - 0.3 * tilt) + 0.1 * last).max(0.1)
            }
            _ => self.width,
        }
    }
    pub fn segment_color(&self, p: &Point) -> Color {
        let pressure = f64::from(p.pressure) / 255.0;
        let speed = f64::from(p.speed) / 4.0;
        match self.kind {
            PenKind::Ballpoint => {
                let intensity = (0.1 * (-speed / 35.0) + 1.2 * pressure + 0.5).clamp(0.0, 1.0);
                let value = ((intensity - 1.0).abs() * 255.0).min(60.0) as u8;
                Color::new(value, value, value)
            }
            PenKind::Paintbrush => {
                let intensity = ((pressure.powf(1.5) - 0.2 * speed / 50.0) * 1.5).clamp(0.0, 1.0);
                let reversed = (intensity - 1.0).abs();
                Color::new(
                    (f64::from(self.color.r) + reversed * f64::from(255 - self.color.r)) as u8,
                    (f64::from(self.color.g) + reversed * f64::from(255 - self.color.g)) as u8,
                    (f64::from(self.color.b) + reversed * f64::from(255 - self.color.b)) as u8,
                )
            }
            _ => self.color,
        }
    }
    pub fn segment_opacity(&self, p: &Point) -> f64 {
        if self.kind == PenKind::Pencil {
            ((0.1 * (-(f64::from(p.speed) / 4.0) / 35.0) + f64::from(p.pressure) / 255.0)
                .clamp(0.0, 1.0)
                - 0.1)
                .max(0.0)
        } else {
            self.opacity
        }
    }
}
