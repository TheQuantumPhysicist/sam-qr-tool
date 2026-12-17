pub mod scan;

use rqrr::PreparedImage;

/// A finder pattern was detected but error correction failed: the scanner
/// should tell the user they are close and to hold steady.
pub const UNREADABLE: &str = "QR pattern found but unreadable";

pub fn rgba(width: u32, height: u32, pixels: &[u8]) -> Result<Option<String>, &'static str> {
    let w = usize::try_from(width).map_err(|_| "Invalid width")?;
    let h = usize::try_from(height).map_err(|_| "Invalid height")?;
    // The absolute ceiling is generous (a 4K camera frame fits); anything
    // above 1200 is downscaled right after the luma conversion so each
    // scan attempt stays sub-second in wasm.
    if w == 0 || h == 0 || w > 6144 || h > 6144 || pixels.len() != 4 * w * h {
        return Err("Invalid scan dimensions");
    }
    let mut luma = vec![0u8; w * h];
    for y in 0..h {
        for x in 0..w {
            let [r, g, b, a] = pixels
                .get(4 * (y * w + x)..)
                .and_then(|p| p.first_chunk::<4>())
                .expect("validated raster coordinates")
                .map(u32::from);
            let gray = (77 * r + 150 * g + 29 * b) / 256;
            luma[y * w + x] = u8::try_from((gray * a + 255 * (255 - a)) / 255)
                .expect("weighted average of bytes");
        }
    }
    let (luma, w, h) = downscale(&luma, w, h, 800);
    let mut damaged = false;
    if let Some(text) = try_readers(luma.clone(), w, h, &mut damaged, true, false) {
        return Ok(Some(text));
    }
    // Diamond finder frames leave their bbox corners empty, which poisons
    // grid sampling in all three readers; a 45-degree rotation turns them
    // back into axis-aligned squares and the readers handle the tilt.
    let (small, sw, sh) = downscale(&luma, w, h, 640);
    let (rotated, rw, rh) = rotate45(&small, sw, sh);
    if let Some(text) = try_readers(rotated, rw, rh, &mut damaged, false, false) {
        return Ok(Some(text));
    }
    // Last stage: a deliberately small copy where quircs runs safely.
    let (tiny, tw, th) = downscale(&luma, w, h, 600);
    match try_readers(tiny, tw, th, &mut damaged, false, true) {
        Some(text) => Ok(Some(text)),
        None if damaged => Err(UNREADABLE),
        None => Ok(None),
    }
}

/// Box-averages a luma buffer down to at most `cap` on the long side.
/// Big camera uploads would otherwise explode the rotated pass into
/// tens of megapixels and freeze the page.
fn downscale(luma: &[u8], w: usize, h: usize, cap: usize) -> (Vec<u8>, usize, usize) {
    if w <= cap && h <= cap {
        return (luma.to_vec(), w, h);
    }
    let scale = (w.max(h) as f64 / cap as f64).ceil().max(1.0) as usize;
    let (dw, dh) = (w / scale, h / scale);
    let mut out = vec![0u8; dw * dh];
    for (oy, orow) in out.chunks_mut(dw).enumerate() {
        for (ox, cell) in orow.iter_mut().enumerate() {
            let (mut sum, mut count) = (0u32, 0u32);
            for y in oy * scale..(oy + 1).min(dh) * scale {
                for x in ox * scale..(ox + 1).min(dw) * scale {
                    sum += u32::from(luma[y * w + x]);
                    count += 1;
                }
            }
            *cell = u8::try_from(sum / count).unwrap_or(255);
        }
    }
    (out, dw, dh)
}

/// Rotates a luma buffer by 45 degrees around its center onto a larger
/// square canvas. Diamond finder frames become axis-aligned squares, so
/// grid sampling no longer lands on the empty corners of their bbox.
fn rotate45(luma: &[u8], w: usize, h: usize) -> (Vec<u8>, usize, usize) {
    let n = w + h;
    let (cx_out, cy_out) = (n as f64 / 2.0, n as f64 / 2.0);
    let (cx_in, cy_in) = (w as f64 / 2.0, h as f64 / 2.0);
    // Precomputed 1/sqrt(2), the cos and sin of 45 degrees.
    const C: f64 = std::f64::consts::FRAC_1_SQRT_2;
    let mut out = vec![255u8; n * n];
    for (y, row) in out.chunks_mut(n).enumerate() {
        for (x, cell) in row.iter_mut().enumerate() {
            let dx = x as f64 - cx_out;
            let dy = y as f64 - cy_out;
            let sx = cx_in + dx * C + dy * C;
            let sy = cy_in - dx * C + dy * C;
            let Ok(sx) = usize::try_from(sx as i64) else {
                continue;
            };
            let Ok(sy) = usize::try_from(sy as i64) else {
                continue;
            };
            if sx < w && sy < h {
                *cell = luma[sy * w + sx];
            }
        }
    }
    (out, n, n)
}

/// Runs rqrr, quircs and rxing over one preprocessed luma buffer,
/// marking damage. `with_rqrr` is false for the rotated variant: the
/// strict reader gains nothing from rotation and 2048-square rqrr
/// preparation dominates the attempt budget.
fn try_readers(
    luma: Vec<u8>,
    w: usize,
    h: usize,
    damaged: &mut bool,
    with_rqrr: bool,
    with_quircs: bool,
) -> Option<String> {
    if with_rqrr {
        let mut image = PreparedImage::prepare_from_greyscale(w, h, |x, y| luma[y * w + x]);
        for grid in image.detect_grids() {
            match grid.decode() {
                Ok((_, text)) => return Some(text),
                Err(_) => *damaged = true,
            }
        }
    }
    // quircs is a C port whose internals trap in wasm on big canvases
    // (stack exhaustion reads as an unreachable instruction), so it only
    // runs on deliberately small buffers.
    if with_quircs {
        for code in quircs::Quirc::default().identify(w, h, &luma).flatten() {
            match code.decode() {
                Ok(data) => return Some(String::from_utf8_lossy(&data.payload).into_owned()),
                Err(_) => *damaged = true,
            }
        }
    }
    use rxing::Reader as _;
    // TryHarder and the non-QR detectors (data-matrix, pdf417, ...) take
    // recursive detection paths that trap in wasm under the tiny stack;
    // restricting to QRCode keeps the tolerant reader and skips them.
    let hints = rxing::DecodeHints {
        PossibleFormats: Some({
            let mut set = std::collections::HashSet::new();
            set.insert(rxing::BarcodeFormat::QR_CODE);
            set
        }),
        ..Default::default()
    };
    let mut reader = rxing::MultiFormatReader::default();
    let source = rxing::Luma8LuminanceSource::new(luma, w as u32, h as u32)
        .map_err(|_| UNREADABLE)
        .ok()?;
    let mut bitmap = rxing::BinaryBitmap::new(rxing::common::HybridBinarizer::new(source));
    match reader.decode_with_hints(&mut bitmap, &hints) {
        Ok(result) => Some(result.getText().to_string()),
        // A miss from the tolerant reader is a miss, not damage; only
        // rqrr and quircs saw a finder pattern to fail on.
        Err(_) => None,
    }
}

#[cfg(test)]
mod tests;
