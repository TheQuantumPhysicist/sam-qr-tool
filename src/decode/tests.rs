use super::rgba;
use crate::artwork::Artwork;
use randomness::{ChaCha20Rng, RngExt, SeedableRng, make_true_rng};
use rstest::rstest;

/// Renders `text` into a 4x-scaled RGBA bitmap for the decode round trips.
fn raster_of(text: &str) -> (u32, Vec<u8>) {
    let art = Artwork::new(text).unwrap();
    let n = art.width() * 4;
    let mut p = vec![0; 4 * n * n];
    for (x, y) in art.modules() {
        for j in 0..4 {
            for i in 0..4 {
                p[4 * ((4 * y + j) * n + 4 * x + i) + 3] = 255;
            }
        }
    }
    (u32::try_from(n).unwrap(), p)
}

#[rstest]
#[case(42)]
#[case(make_true_rng().random())]
#[trace]
fn decode_rgba(#[case] seed: u64) {
    let text = format!(
        "Scan me: {}",
        ChaCha20Rng::seed_from_u64(seed).random::<u64>()
    );
    let (n, p) = raster_of(&text);
    assert_eq!(rgba(n, n, &p).unwrap(), Some(text));
    assert!(rgba(n, n, &[]).is_err());
}

#[test]
fn multiline_text_survives_the_round_trip() {
    let text = "First line\nSecond line\n\nFourth after an empty one";
    let (n, p) = raster_of(text);
    assert_eq!(rgba(n, n, &p).unwrap(), Some(text.to_owned()));
}

// Ground truth for the owner's requirement: every styled template we
// generate must be readable by our own scanner. resvg rasterizes the
// exact SVG the app exports, so the battery needs no browser.
mod render {
    pub fn svg_to_rgba(svg: &str, size: u32) -> (u32, Vec<u8>) {
        let tree = resvg::usvg::Tree::from_str(svg, &resvg::usvg::Options::default()).unwrap();
        let scale = size as f32 / tree.size().width();
        let mut pixmap = resvg::tiny_skia::Pixmap::new(size, size).unwrap();
        resvg::render(
            &tree,
            resvg::tiny_skia::Transform::from_scale(scale, scale),
            &mut pixmap.as_mut(),
        );
        let w = pixmap.width();
        (w, pixmap.data().to_vec())
    }
}

#[test]
fn every_styled_template_scans() {
    use crate::artwork::style::{Ball, Body, EyePaint, Frame, Paint, Style};
    use strum::IntoEnumIterator;
    const TEXT: &str = "styled battery 2026";
    let mut failures = Vec::new();
    let mut total = 0;
    for body in Body::iter() {
        for frame in Frame::iter() {
            for ball in Ball::iter() {
                if matches!(
                    (&body, &frame, &ball),
                    (Body::Square, Frame::Square, Ball::Square)
                ) {
                    continue; // the classic style is covered elsewhere
                }
                total += 1;
                let style = Style {
                    paint: Paint::Solid("#111111".into()),
                    eyes: EyePaint::Same,
                    paper: Some("#ffffff".into()),
                    body,
                    frame,
                    ball,
                    logo: None,
                };
                let art = Artwork::new(TEXT).unwrap();
                let svg = art.svg(1024, &style).unwrap();
                let (w, px) = render::svg_to_rgba(&svg, 1024);
                match rgba(w, w, &px) {
                    Ok(Some(text)) if text == TEXT => {}
                    other => failures.push(format!(
                        "{body:?}/{frame:?}/{ball:?}: {}",
                        match other {
                            Ok(Some(t)) => format!("wrong text {t:?}"),
                            Ok(None) => "no QR found".into(),
                            Err(e) => format!("error {e:?}"),
                        }
                    )),
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} styled configs unreadable:\n{}",
        failures.len(),
        total,
        failures.join("\n")
    );
}

/// Decodes a PNG (encoded by the export path) back into RGBA pixels.
fn png_to_rgba(bytes: &[u8]) -> (u32, Vec<u8>) {
    let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    let mut reader = decoder.read_info().unwrap();
    let mut out = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut out).unwrap();
    let w = info.width;
    let h = info.height;
    let samples = match info.color_type {
        png::ColorType::Rgba => 4,
        png::ColorType::Rgb => 3,
        png::ColorType::Grayscale => 1,
        other => panic!("unexpected png color type: {other:?}"),
    };
    let mut rgba = vec![0u8; 4 * w as usize * h as usize];
    for (chunk, src) in rgba
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(out.as_chunks::<4>().0.iter())
    {
        match samples {
            4 => *chunk = *src,
            3 => *chunk = [src[0], src[1], src[2], 255],
            _ => *chunk = [src[0], src[0], src[0], 255],
        }
    }
    (w, rgba)
}

#[test]
fn every_template_round_trips_through_png() {
    use crate::artwork::style::{Ball, Body, EyePaint, Frame, Paint, Style};
    use strum::IntoEnumIterator;
    const TEXT: &str = "png battery 2026";
    let mut failures = Vec::new();
    let mut total = 0;
    for body in Body::iter() {
        for frame in Frame::iter() {
            for ball in Ball::iter() {
                if matches!(
                    (&body, &frame, &ball),
                    (Body::Square, Frame::Square, Ball::Square)
                ) {
                    continue;
                }
                total += 1;
                let style = Style {
                    paint: Paint::Solid("#111111".into()),
                    eyes: EyePaint::Same,
                    paper: Some("#ffffff".into()),
                    body,
                    frame,
                    ball,
                    logo: None,
                };
                let art = Artwork::new(TEXT).unwrap();
                let svg = art.svg(1024, &style).unwrap();
                let (w, px) = render::svg_to_rgba(&svg, 1024);
                let mut pixmap = resvg::tiny_skia::Pixmap::new(w, w).unwrap();
                pixmap.data_mut().copy_from_slice(&px);
                // The exported PNG file, exactly what an upload carries.
                let file = pixmap.encode_png().unwrap();
                let (pw, pix) = png_to_rgba(&file);
                match rgba(pw, pw, &pix) {
                    Ok(Some(text)) if text == TEXT => {}
                    other => failures.push(format!(
                        "{body:?}/{frame:?}/{ball:?}: {}",
                        match other {
                            Ok(Some(t)) => format!("wrong text {t:?}"),
                            Ok(None) => "no QR found".into(),
                            Err(e) => format!("error {e:?}"),
                        }
                    )),
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} PNG round trips unreadable:\n{}",
        failures.len(),
        total,
        failures.join("\n")
    );
}

#[test]
fn styled_code_survives_large_upload() {
    use crate::artwork::style::{Ball, Body, EyePaint, Frame, Paint, Style};
    // Diamond/diamond exercises the rotated pass; 3000 px forces the
    // downscale that keeps the rotation cheap. This was the case that
    // spun forever before the downscale existed.
    for (frame, ball, pixels) in [
        (Frame::Diamond, Ball::Diamond, 3000),
        (Frame::Square, Ball::Dot, 3400),
    ] {
        let style = Style {
            paint: Paint::Solid("#111111".into()),
            eyes: EyePaint::Same,
            paper: Some("#ffffff".into()),
            body: Body::Square,
            frame,
            ball,
            logo: None,
        };
        let art = Artwork::new("large upload 2026").unwrap();
        let svg = art.svg(pixels, &style).unwrap();
        let (w, px) = render::svg_to_rgba(&svg, pixels);
        let mut pixmap = resvg::tiny_skia::Pixmap::new(w, w).unwrap();
        pixmap.data_mut().copy_from_slice(&px);
        let file = pixmap.encode_png().unwrap();
        let (pw, pix) = png_to_rgba(&file);
        assert_eq!(
            rgba(pw, pw, &pix).unwrap(),
            Some("large upload 2026".to_owned()),
            "{frame:?}/{ball:?} at {pixels} px"
        );
    }
}
