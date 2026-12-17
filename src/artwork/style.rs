use strum::{AsRefStr, EnumIter, EnumString};

#[derive(Clone, Copy, Debug, PartialEq, Eq, AsRefStr, EnumIter, EnumString)]
pub enum Body {
    Square,
    Dot,
    Circle,
    Rounded,
    Diamond,
    Star,
    Leaf,
    Mosaic,
    #[strum(serialize = "Stripes")]
    Stripes,
    #[strum(serialize = "Stripes vertical")]
    StripesVertical,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, AsRefStr, EnumIter, EnumString)]
pub enum Frame {
    Square,
    Rounded,
    Circle,
    Diamond,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, AsRefStr, EnumIter, EnumString)]
pub enum Ball {
    Square,
    Dot,
    Rounded,
    Diamond,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, AsRefStr, EnumIter, EnumString)]
pub enum GradientKind {
    Linear,
    Radial,
}

#[derive(Clone, PartialEq)]
pub enum Paint {
    Solid(String),
    Gradient {
        from: String,
        to: String,
        kind: GradientKind,
    },
}

impl Paint {
    pub fn color(&self) -> &str {
        match self {
            Paint::Solid(color) => color,
            Paint::Gradient { from, .. } => from,
        }
    }
}

#[derive(Clone, PartialEq)]
pub enum EyePaint {
    Same,
    Solid(String),
}

pub enum LogoMode {
    Overlay,
    Excavate,
}

pub struct Logo {
    pub data: String,
    pub fraction: f64,
    pub mode: LogoMode,
    pub bubble: Bubble,
}

// Plate drawn behind the logo image; strum parses the select value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, strum::AsRefStr, strum::EnumString)]
pub enum Bubble {
    None,
    Square,
    Rounded,
    Circle,
}
impl Bubble {
    // The plate pads the logo box; the circle radius covers the box corners.
    pub fn plate(&self, ox: f64, oy: f64, side: f64) -> Option<String> {
        let pad = side * 0.075;
        let (x, y, wide) = (ox - pad, oy - pad, side + 2.0 * pad);
        match self {
            Self::None => None,
            Self::Square => Some(format!(
                r##"<rect x="{x}" y="{y}" width="{wide}" height="{wide}" fill="#ffffff"/>"##
            )),
            Self::Rounded => Some(format!(
                r##"<rect x="{x}" y="{y}" width="{wide}" height="{wide}" rx="{}" fill="#ffffff"/>"##,
                wide * 0.25
            )),
            Self::Circle => Some(format!(
                r##"<circle cx="{}" cy="{}" r="{}" fill="#ffffff"/>"##,
                ox + side / 2.0,
                oy + side / 2.0,
                side * 0.71 + pad
            )),
        }
    }
}

// A data URL under 500 KB keeps generated SVG and PDF strings bounded.
pub const MAX_LOGO_DATA: usize = 500_000;

impl Logo {
    pub fn box_on(&self, total: usize) -> (f64, f64, f64) {
        let n = module_size(total);
        let side = n * self.fraction;
        ((n - side) / 2.0, (n - side) / 2.0, side)
    }
}

pub struct Style {
    pub paint: Paint,
    pub eyes: EyePaint,
    pub paper: Option<String>,
    pub body: Body,
    pub frame: Frame,
    pub ball: Ball,
    pub logo: Option<Logo>,
}

impl Style {
    pub fn classic(ink: &str, paper: &str) -> Self {
        Self {
            paint: Paint::Solid(ink.into()),
            eyes: EyePaint::Same,
            paper: Some(paper.into()),
            body: Body::Square,
            frame: Frame::Square,
            ball: Ball::Square,
            logo: None,
        }
    }
}

// The single color validation owner for every rendered format (svg, pdf,
// eps): validates once and returns the bare hex digits after the '#'.
pub fn hex(color: &str) -> Result<&str, &'static str> {
    match color.strip_prefix('#') {
        Some(rgb) if rgb.len() == 6 && rgb.bytes().all(|b| b.is_ascii_hexdigit()) => Ok(rgb),
        _ => Err("Choose six-digit hexadecimal colors."),
    }
}

pub fn valid_logo(data: &str) -> Result<(), &'static str> {
    if data.starts_with("data:image/") && !data.contains('"') && data.len() <= MAX_LOGO_DATA {
        Ok(())
    } else {
        Err("Use an image file up to 500 KB for the logo.")
    }
}

// Returns the fill attribute for a paint and any gradient definitions.
pub fn paint_defs(paint: &Paint, total: usize) -> Result<(String, String), &'static str> {
    Ok(match paint {
        Paint::Solid(color) => (format!(r##"fill="#{}""##, hex(color)?), String::new()),
        Paint::Gradient { from, to, kind } => {
            let (from, to) = (hex(from)?, hex(to)?);
            let n = module_size(total);
            // One match decides both the element tag and its span.
            let (tag, span) = match kind {
                GradientKind::Linear => (
                    "linearGradient",
                    format!(r#"x1="0" y1="0" x2="{n}" y2="{n}""#),
                ),
                // A radial gradient centered on the code with a generous radius.
                GradientKind::Radial => (
                    "radialGradient",
                    format!(r#"cx="{}" cy="{}" r="{}""#, n / 2.0, n / 2.0, n * 0.7),
                ),
            };
            (
                r#"fill="url(#body-paint)""#.into(),
                format!(
                    r##"<{tag} id="body-paint" gradientUnits="userSpaceOnUse" {span}><stop offset="0" stop-color="#{from}"/><stop offset="1" stop-color="#{to}"/></{tag}>"##
                ),
            )
        }
    })
}

fn center(x: usize, y: usize) -> (f64, f64) {
    (module_at(x) + 0.5, module_at(y) + 0.5)
}

// Invariant: QR module indexes and artwork widths are a few hundred at most,
// so usize to f64 through u32 is lossless; a panic here means a corrupt matrix.
fn module_size(total: usize) -> f64 {
    f64::from(u32::try_from(total).expect("artwork width fits u32"))
}

fn module_at(index: usize) -> f64 {
    module_size(index)
}

impl Body {
    // A tile path for one dark module. Patterns swap shapes instead of
    // dropping modules, so error correction stays fully available.
    pub fn tile(self, x: usize, y: usize) -> String {
        match self {
            Body::Square => format!("M{x} {y}h1v1h-1z"),
            // Deterministic scatter: a fifth of the modules shrink to dots.
            Body::Mosaic => {
                if (x.wrapping_mul(73_856_093) ^ y.wrapping_mul(19_349_663)) % 10 >= 8 {
                    Self::dot(x, y, 0.36)
                } else {
                    format!("M{x} {y}h1v1h-1z")
                }
            }
            // Alternating columns and rows of squares and dots.
            Body::Stripes => {
                if x.is_multiple_of(2) {
                    format!("M{x} {y}h1v1h-1z")
                } else {
                    Self::dot(x, y, 0.42)
                }
            }
            Body::StripesVertical => {
                if y.is_multiple_of(2) {
                    format!("M{x} {y}h1v1h-1z")
                } else {
                    Self::dot(x, y, 0.42)
                }
            }
            Body::Dot => Self::dot(x, y, 0.42),
            Body::Circle => Self::dot(x, y, 0.5),
            Body::Rounded => {
                let (cx, cy) = center(x, y);
                format!(
                    "M{} {}h.5a.25 .25 0 0 1 .25 .25v.5a.25 .25 0 0 1 -.25 .25h-.5a.25 .25 0 0 1 -.25 -.25v-.5a.25 .25 0 0 1 .25 -.25z",
                    cx - 0.5,
                    cy - 0.5
                )
            }
            Body::Diamond => {
                let (cx, cy) = center(x, y);
                format!(
                    "M{cx} {}L{} {cy}L{cx} {}L{} {cy}z",
                    cy - 0.5,
                    cx + 0.5,
                    cy + 0.5,
                    cx - 0.5
                )
            }
            Body::Star => {
                let (cx, cy) = center(x, y);
                let mut path = String::new();
                for i in 0..10 {
                    let radius = if i % 2 == 0 { 0.5 } else { 0.34 };
                    let angle =
                        std::f64::consts::FRAC_PI_2 + f64::from(i) * std::f64::consts::PI / 5.0;
                    let px = cx + radius * angle.cos();
                    let py = cy - radius * angle.sin();
                    path.push_str(&if i == 0 {
                        format!("M{px} {py}")
                    } else {
                        format!("L{px} {py}")
                    });
                }
                path.push('z');
                path
            }
            Body::Leaf => format!(
                "M{x} {}A1 1 0 0 1 {} {y}L{} {}Z",
                y + 1,
                x + 1,
                x + 1,
                y + 1
            ),
        }
    }

    // A dot module path with the given radius around the module center.
    fn dot(x: usize, y: usize, radius: f64) -> String {
        let (cx, cy) = center(x, y);
        format!(
            "M{} {cy}a{radius} {radius} 0 1 0 {} 0a{radius} {radius} 0 1 0 {} 0",
            cx - radius,
            2.0 * radius,
            -(2.0 * radius)
        )
    }
}

impl Frame {
    // The 7 by 7 finder ring at the given top-left module, hole punched with evenodd.
    pub fn ring(self, x: usize, y: usize) -> String {
        let (x, y) = (module_at(x), module_at(y));
        match self {
            Frame::Square => format!("M{x} {y}h7v7h-7zM{} {}h5v5h-5z", x + 1.0, y + 1.0),
            Frame::Rounded => format!(
                "M{} {y}h3a2 2 0 0 1 2 2v3a2 2 0 0 1 -2 2h-3a2 2 0 0 1 -2 -2v-3a2 2 0 0 1 2 -2zM{} {}h3a1 1 0 0 1 1 1v3a1 1 0 0 1 -1 1h-3a1 1 0 0 1 -1 -1v-3a1 1 0 0 1 1 -1z",
                x + 2.0,
                x + 2.0,
                y + 1.0
            ),
            Frame::Circle => format!(
                "M{} {y}a3.5 3.5 0 1 0 0 7a3.5 3.5 0 1 0 0 -7zM{} {}a2.5 2.5 0 1 0 0 5a2.5 2.5 0 1 0 0 -5z",
                x + 3.5,
                x + 3.5,
                y + 1.0
            ),
            Frame::Diamond => format!(
                "M{} {y}L{} {}L{} {}L{x} {}zM{} {}L{} {}L{} {}L{} {}z",
                x + 3.5,
                x + 7.0,
                y + 3.5,
                x + 3.5,
                y + 7.0,
                y + 3.5,
                x + 3.5,
                y + 1.0,
                x + 6.0,
                y + 3.5,
                x + 3.5,
                y + 6.0,
                x + 1.0,
                y + 3.5
            ),
        }
    }
}

impl Ball {
    // The 3 by 3 finder center at the given top-left module.
    pub fn core(self, x: usize, y: usize) -> String {
        let (x, y) = (module_at(x), module_at(y));
        match self {
            Ball::Square => format!("M{x} {y}h3v3h-3z"),
            Ball::Dot => format!(
                "M{} {}a1.1 1.1 0 1 0 2.2 0a1.1 1.1 0 1 0 -2.2 0z",
                x + 0.4,
                y + 1.5
            ),
            Ball::Rounded => format!(
                "M{} {y}h1a1 1 0 0 1 1 1v1a1 1 0 0 1 -1 1h-1a1 1 0 0 1 -1 -1v-1a1 1 0 0 1 1 -1z",
                x + 1.0
            ),
            Ball::Diamond => format!(
                "M{} {y}L{} {}L{} {}L{x} {}z",
                x + 1.5,
                x + 3.0,
                y + 1.5,
                x + 1.5,
                y + 3.0,
                y + 1.5
            ),
        }
    }
}

#[cfg(test)]
mod tests;
