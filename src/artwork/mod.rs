mod print;
pub mod style;
pub use style::{Ball, Body, EyePaint, Frame, GradientKind, Logo, Paint, Style};

use qrcode::{Color, EcLevel, QrCode};

pub struct Artwork {
    matrix: QrCode,
}

fn color_ok(color: &str) -> bool {
    match color.strip_prefix('#') {
        Some(rgb) => rgb.len() == 6 && rgb.bytes().all(|b| b.is_ascii_hexdigit()),
        None => false,
    }
}

// Module coordinates carry the four-module quiet zone offset.
impl Artwork {
    pub fn new(payload: &str) -> Result<Self, &'static str> {
        if payload.is_empty() {
            return Err("Enter content before creating a code.");
        }
        QrCode::with_error_correction_level(payload, EcLevel::H)
            .map(|matrix| Self { matrix })
            .map_err(|_| "Content exceeds QR capacity at high error correction.")
    }

    pub fn width(&self) -> usize {
        self.matrix.width() + 8
    }

    pub fn modules(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        let width = self.matrix.width();
        self.matrix
            .to_colors()
            .into_iter()
            .enumerate()
            .filter_map(move |(i, color)| match color {
                Color::Dark => Some((4 + i % width, 4 + i / width)),
                Color::Light => None,
            })
    }

    fn validate_size(&self, pixels: u32) -> Result<(), &'static str> {
        if !(64..=4096).contains(&pixels)
            || usize::try_from(pixels).map_err(|_| "Invalid size")? < self.width()
        {
            return Err(
                "Choose a resolution between 64 and 4096 pixels with at least one pixel per module.",
            );
        }
        Ok(())
    }

    pub fn svg(&self, pixels: u32, style: &Style) -> Result<String, &'static str> {
        self.validate_size(pixels)?;
        let ink = style.paint.color();
        if !color_ok(ink) {
            return Err("Choose six-digit hexadecimal colors.");
        }
        let eye_color = match &style.eyes {
            EyePaint::Same => ink,
            EyePaint::Solid(color) => color,
        };
        if !color_ok(eye_color) {
            return Err("Choose six-digit hexadecimal colors.");
        }
        if let Some(paper) = &style.paper
            && !color_ok(paper)
        {
            return Err("Choose six-digit hexadecimal colors.");
        }
        if let Some(logo) = &style.logo {
            style::valid_logo(&logo.data)?;
        }
        let n = self.width();
        let w = self.matrix.width();
        let (body_fill, defs) = style::paint_defs(&style.paint, n)?;
        let eye_fill = match &style.eyes {
            EyePaint::Same => body_fill.clone(),
            EyePaint::Solid(color) => format!(r#"fill="{color}""#),
        };
        let mut body = String::new();
        // Only an excavating logo removes modules; otherwise it draws over the code.
        let excavated = style
            .logo
            .as_ref()
            .filter(|logo| logo.excavate)
            .map(|logo| logo.box_on(n));
        for (x, y) in self.modules() {
            // Finder patterns with separators sit in the three 11x11 corners.
            if (x < 11 && y < 11) || (x + 11 >= n && y < 11) || (x < 11 && y + 11 >= n) {
                continue;
            }
            if let Some((ox, oy, side)) = excavated {
                // Invariant: module indexes of a QR matrix always fit u32.
                let (px, py) = (
                    f64::from(u32::try_from(x).expect("module index fits u32")) + 0.5,
                    f64::from(u32::try_from(y).expect("module index fits u32")) + 0.5,
                );
                if px > ox - 0.5 && px < ox + side + 0.5 && py > oy - 0.5 && py < oy + side + 0.5 {
                    continue;
                }
            }
            body.push_str(&style.body.tile(x, y));
        }
        let mut frames = String::new();
        let mut balls = String::new();
        for (ex, ey) in [(4, 4), (w - 3, 4), (4, w - 3)] {
            frames.push_str(&style.frame.ring(ex, ey));
            balls.push_str(&style.ball.core(ex + 2, ey + 2));
        }
        let mut svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{pixels}" height="{pixels}" viewBox="0 0 {n} {n}">{defs}"#
        );
        if let Some(paper) = &style.paper {
            svg.push_str(&format!(
                r#"<rect width="100%" height="100%" fill="{paper}"/>"#
            ));
        }
        svg.push_str(&format!(r#"<path {body_fill} d="{body}"/>"#));
        svg.push_str(&format!(
            r#"<path {eye_fill} fill-rule="evenodd" d="{frames}"/>"#
        ));
        svg.push_str(&format!(
            r#"<path {eye_fill} fill-rule="evenodd" d="{balls}"/>"#
        ));
        if let Some(logo) = &style.logo {
            let (ox, oy, side) = logo.box_on(n);
            if !logo.excavate {
                svg.push_str(&format!(
                    r##"<rect x="{ox}" y="{oy}" width="{side}" height="{side}" rx="{}" fill="#ffffff"/>"##,
                    side * 0.12
                ));
            }
            svg.push_str(&format!(
                r#"<image x="{ox}" y="{oy}" width="{side}" height="{side}" href="{}"/>"#,
                logo.data
            ));
        }
        svg.push_str("</svg>");
        Ok(svg)
    }
}

#[cfg(test)]
mod tests;
