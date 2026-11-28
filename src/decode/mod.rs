use rqrr::PreparedImage;

/// A finder pattern was detected but error correction failed: the scanner
/// should tell the user they are close and to hold steady.
pub const UNREADABLE: &str = "QR pattern found but unreadable";

pub fn rgba(width: u32, height: u32, pixels: &[u8]) -> Result<Option<String>, &'static str> {
    let w = usize::try_from(width).map_err(|_| "Invalid width")?;
    let h = usize::try_from(height).map_err(|_| "Invalid height")?;
    if w == 0 || h == 0 || w > 2048 || h > 2048 || pixels.len() != 4 * w * h {
        return Err("Invalid scan dimensions");
    }
    let mut image = PreparedImage::prepare_from_greyscale(w, h, |x, y| {
        // Coordinates come from the validated raster dimensions.
        let [r, g, b, a] = pixels
            .get(4 * (y * w + x)..)
            .and_then(|p| p.first_chunk::<4>())
            .expect("validated raster coordinates")
            .map(u32::from);
        let gray = (77 * r + 150 * g + 29 * b) / 256;
        u8::try_from((gray * a + 255 * (255 - a)) / 255).expect("weighted average of bytes")
    });
    let mut damaged = false;
    for grid in image.detect_grids() {
        match grid.decode() {
            Ok((_, text)) => return Ok(Some(text)),
            Err(_) => damaged = true,
        }
    }
    if damaged { Err(UNREADABLE) } else { Ok(None) }
}

pub mod scan;

#[cfg(test)]
mod tests;
