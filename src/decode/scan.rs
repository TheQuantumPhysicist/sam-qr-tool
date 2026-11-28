// Pure camera-frame scan planning: which canvas draws to make, in what order.
// The controller supplies pixels per attempt; everything here is testable
// without a browser, so the detection strategy has no hidden JavaScript.

/// One decode attempt: draw the source rectangle of the original frame into a
/// `canvas_w` x `canvas_h` canvas, then decode those pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attempt {
    pub canvas_w: u32,
    pub canvas_h: u32,
    pub source_x: u32,
    pub source_y: u32,
    pub source_w: u32,
    pub source_h: u32,
}

fn full_attempt(width: u32, height: u32, cap: u32) -> Attempt {
    let max = u64::from(width.max(height));
    let scale = |v: u32| {
        if max > u64::from(cap) {
            // Integer math keeps the conversion total: the product is at most
            // the source dimension, which always fits u32.
            u32::try_from(u64::from(v) * u64::from(cap) / max)
                .expect("scaled dimension is at most the source dimension")
                .max(1)
        } else {
            v
        }
    };
    Attempt {
        canvas_w: scale(width),
        canvas_h: scale(height),
        source_x: 0,
        source_y: 0,
        source_w: width,
        source_h: height,
    }
}

/// The attempt order for a camera frame: the whole frame first (kept at full
/// detail up to 2048 pixels, because dense deposit-address codes need every
/// module pixel), then center crops at increasing magnification relative to
/// that canvas, for codes presented small in front of the camera. Small
/// frames are never upscaled, so a webcam frame decodes at native speed
/// instead of a multi-times blow-up.
pub fn frame_attempts(width: u32, height: u32) -> Vec<Attempt> {
    let full = full_attempt(width, height, 2048);
    let mut attempts = vec![full];
    for denominator in [2_u32, 3] {
        let source_w = (width / denominator).max(1);
        let source_h = (height / denominator).max(1);
        attempts.push(Attempt {
            canvas_w: full.canvas_w,
            canvas_h: full.canvas_h,
            source_x: (width - source_w) / 2,
            source_y: (height - source_h) / 2,
            source_w,
            source_h,
        });
    }
    attempts
}

#[cfg(test)]
mod tests;
