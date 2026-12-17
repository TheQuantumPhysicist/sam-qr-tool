use super::*;
use randomness::{ChaCha20Rng, RngExt, SeedableRng, make_true_rng};
use rstest::rstest;
use std::collections::HashSet;

// Skipped by default because the rasterization needs the ghostscript (gs)
// binary; restored to a plain test whenever gs is present by running
// `cargo nextest run --all -- --ignored` (CI does exactly that).
// TODO(ci-gs): make gs a hard CI dependency and drop the ignore.
#[test]
#[ignore = "requires the ghostscript (gs) binary"]
fn print_render_check() {
    let payload = "https://example.com/print-check";
    let art = Artwork::new(payload).unwrap();
    let classic = Style::classic("#102030", "#ffffff");
    let dir = std::env::temp_dir().join(format!("qr-print-check-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (name, bytes) in [
        ("check.pdf", art.pdf(300, &classic).unwrap().into_bytes()),
        ("check.eps", art.eps(300, &classic).unwrap().into_bytes()),
    ] {
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        let pgm = dir.join(format!("{name}.pgm"));
        let status = std::process::Command::new("gs")
            .args([
                "-dQUIET",
                "-dNOPAUSE",
                "-dBATCH",
                "-sDEVICE=pgmraw",
                "-r144",
                "-o",
            ])
            .arg(&pgm)
            .arg(&path)
            .status()
            .expect("ghostscript must be installed for this check");
        assert!(status.success(), "gs failed for {name}");
        let raw = std::fs::read(&pgm).unwrap();
        let (w, h, gray) = pgm_raster(&raw);
        assert_eq!(
            gray.len(),
            usize::try_from(w * h).unwrap(),
            "pgm raster size"
        );
        let mut rgba = Vec::with_capacity(gray.len() * 4);
        for g in gray {
            rgba.extend_from_slice(&[*g, *g, *g, 255]);
        }
        assert_eq!(
            crate::decode::rgba(w, h, &rgba).unwrap(),
            Some(payload.to_owned()),
            "{name} must decode after rasterization"
        );
    }
    // Cleanup only: a leftover temp dir must not fail an otherwise green read.
    let _ = std::fs::remove_dir_all(&dir);
}

// Binary PGM header: magic, width, height, maxval, then one whitespace and raw bytes.
// '#' comments run to end of line and may appear between tokens.
fn pgm_raster(raw: &[u8]) -> (u32, u32, &[u8]) {
    let mut spans = Vec::new();
    let mut i = 0;
    while spans.len() < 4 {
        while i < raw.len() {
            if raw[i] == b'#' {
                i = raw[i..]
                    .iter()
                    .position(|b| *b == b'\n')
                    .map_or(raw.len(), |p| i + p);
            } else if raw[i].is_ascii_whitespace() {
                i += 1;
            } else {
                break;
            }
        }
        let start = i;
        while i < raw.len() && !raw[i].is_ascii_whitespace() {
            i += 1;
        }
        spans.push(start..i);
    }
    let value = |span: std::ops::Range<usize>| {
        std::str::from_utf8(&raw[span])
            .expect("pgm header is ascii")
            .parse::<u32>()
            .expect("pgm header number")
    };
    assert_eq!(&raw[spans[0].clone()], b"P5", "not a binary PGM");
    (
        value(spans[1].clone()),
        value(spans[2].clone()),
        &raw[spans[3].end + 1..],
    )
}

#[rstest]
#[case(7)]
#[case(make_true_rng().random())]
#[trace]
fn round_trip(#[case] seed: u64) {
    let payload = format!(
        "Local QR {}",
        ChaCha20Rng::seed_from_u64(seed).random::<u64>()
    );
    let art = Artwork::new(&payload).unwrap();
    let dark: HashSet<_> = art.modules().collect();
    let size = art.width() * 5;
    let mut raster =
        rqrr::PreparedImage::prepare_from_bitmap(size, size, |x, y| dark.contains(&(x / 5, y / 5)));
    assert_eq!(
        raster.detect_grids().first().unwrap().decode().unwrap().1,
        payload
    );
    let classic = Style::classic("#102030", "#ffffff");
    let plain = art.svg(512, &classic).unwrap();
    assert!(plain.contains("h1v1h-1z"));
    assert!(
        art.svg(512, &Style::classic("url(external)", "#ffffff"))
            .is_err()
    );
    assert!(art.svg(0, &classic).is_err());
    let pdf = art.pdf(512, &classic).unwrap();
    let offset = pdf
        .split("startxref\n")
        .nth(1)
        .unwrap()
        .lines()
        .next()
        .unwrap()
        .parse::<usize>()
        .unwrap();
    assert!(pdf.get(offset..).unwrap().starts_with("xref\n0 5"));
    let eps = art.eps(512, &classic).unwrap();
    assert!(eps.contains("%%BoundingBox: 0 0 512 512"));
    assert_eq!(eps.matches("1 1 rectfill").count(), dark.len());
}

#[test]
fn styled_svg() {
    let art = Artwork::new("Style checks").unwrap();
    let dark = art.modules().count();
    // Three finder patterns: 24 ring modules and 9 core modules each.
    let non_eye = dark - 3 * 33;
    let dot = Style {
        body: Body::Dot,
        ..Style::classic("#102030", "#ffffff")
    };
    let svg = art.svg(512, &dot).unwrap();
    assert_eq!(svg.matches("<path").count(), 3);
    assert_eq!(svg.matches("a0.42 0.42 0 1 0 0.84 0").count(), non_eye);
    let gradient = Style {
        paint: Paint::Gradient {
            from: "#000000".into(),
            to: "#ffffff".into(),
            kind: GradientKind::Linear,
        },
        eyes: EyePaint::Solid("#123456".into()),
        ..Style::classic("#000000", "#ffffff")
    };
    let svg = art.svg(512, &gradient).unwrap();
    assert!(svg.contains("<linearGradient") && svg.contains(r##"fill="#123456""##));
    let transparent = Style {
        paper: None,
        ..Style::classic("#102030", "#ffffff")
    };
    assert!(!art.svg(512, &transparent).unwrap().contains("<rect"));
    let logo = Style {
        logo: Some(Logo {
            data: "data:image/png;base64,AAAA".into(),
            fraction: 0.2,
            mode: LogoMode::Excavate,
            bubble: Bubble::None,
        }),
        ..Style::classic("#102030", "#ffffff")
    };
    let plain = Style::classic("#102030", "#ffffff");
    let plain_body = plain_body_length(&art, &plain);
    assert!(plain_body_length(&art, &logo) < plain_body);
    let boxed = Style {
        logo: Some(Logo {
            data: "data:image/png;base64,AAAA".into(),
            fraction: 0.2,
            mode: LogoMode::Overlay,
            bubble: Bubble::Rounded,
        }),
        ..Style::classic("#102030", "#ffffff")
    };
    assert!(
        art.svg(512, &boxed)
            .unwrap()
            .contains(r##"fill="#ffffff""##)
    );
    assert_eq!(plain_body_length(&art, &boxed), plain_body);
    assert!(
        art.svg(
            512,
            &Style {
                logo: Some(Logo {
                    data: "not-a-url".into(),
                    fraction: 0.2,
                    mode: LogoMode::Excavate,
                    bubble: Bubble::None
                }),
                ..plain
            }
        )
        .is_err()
    );
    let radial = Style {
        paint: Paint::Gradient {
            from: "#000000".into(),
            to: "#ffffff".into(),
            kind: GradientKind::Radial,
        },
        ..Style::classic("#000000", "#ffffff")
    };
    assert!(art.svg(512, &radial).unwrap().contains("<radialGradient"));
}

// Length of the body path element, compared across styles for the same artwork.
fn plain_body_length(art: &Artwork, style: &Style) -> usize {
    let svg = art.svg(512, style).unwrap();
    svg.split(r#"d=""#)
        .nth(1)
        .unwrap()
        .split(r#""/>"#)
        .next()
        .unwrap()
        .len()
}

#[test]
fn diamond_frame_forces_diamond_balls() {
    let art = Artwork::new("sam").unwrap();
    let mut style = Style::classic("#000000", "#ffffff");
    style.frame = Frame::Diamond;
    style.ball = Ball::Square;
    let svg = art.svg(256, &style).unwrap();
    // Square cores would overflow the diamond ring's hole; every rendered
    // ball must be the diamond shape.
    assert!(svg.contains(&Ball::Diamond.core(6, 6)));
    assert!(!svg.contains(&Ball::Square.core(6, 6)));
}
