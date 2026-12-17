use super::{Attempt, frame_attempts};
use crate::artwork::Artwork;
use crate::decode::rgba;

// Renders a synthetic camera frame: a plain gray backdrop plus the QR code
// (with its quiet zone) stamped as dark squares of `side` pixels at `offset`,
// rotated in quarter turns. Pure pixels, no browser.
fn code_frame(
    payload: &str,
    frame_w: u32,
    frame_h: u32,
    side: u32,
    offset: (u32, u32),
    quarter_turns: usize,
) -> Vec<u8> {
    let art = Artwork::new(payload).unwrap();
    let n = u32::try_from(art.width()).unwrap();
    let module = (side / n).max(1);
    let mut pixels =
        vec![160u8; usize::try_from(u64::from(frame_w) * u64::from(frame_h) * 4).unwrap()];
    for (mx, my) in art.modules() {
        let (mx, my) = (u32::try_from(mx).unwrap(), u32::try_from(my).unwrap());
        let (rx, ry) = match quarter_turns % 4 {
            0 => (mx, my),
            1 => (n - 1 - my, mx),
            2 => (n - 1 - mx, n - 1 - my),
            _ => (my, n - 1 - mx),
        };
        for dy in 0..module {
            for dx in 0..module {
                let x = offset.0 + rx * module + dx;
                let y = offset.1 + ry * module + dy;
                let at = usize::try_from((u64::from(y) * u64::from(frame_w) + u64::from(x)) * 4)
                    .unwrap();
                pixels[at..at + 4].copy_from_slice(&[40, 40, 40, 255]);
            }
        }
    }
    pixels
}

// Nearest-neighbor sampling of the attempt's source rectangle into the
// attempt's canvas size: the pure equivalent of the controller's canvas draw.
fn draw_attempt(frame: &[u8], frame_w: u32, attempt: &Attempt) -> Vec<u8> {
    let (cw, ch) = (u64::from(attempt.canvas_w), u64::from(attempt.canvas_h));
    let mut out = vec![0u8; usize::try_from(cw * ch * 4).unwrap()];
    for dy in 0..ch {
        let sy = u64::from(attempt.source_y) + dy * u64::from(attempt.source_h) / ch;
        for dx in 0..cw {
            let sx = u64::from(attempt.source_x) + dx * u64::from(attempt.source_w) / cw;
            let src = usize::try_from((sy * u64::from(frame_w) + sx) * 4).unwrap();
            let dst = usize::try_from((dy * cw + dx) * 4).unwrap();
            out[dst..dst + 4].copy_from_slice(&frame[src..src + 4]);
        }
    }
    out
}

// The controller's loop, runnable in pure Rust.
fn scan_frame(frame: &[u8], frame_w: u32, frame_h: u32) -> Option<String> {
    for attempt in frame_attempts(frame_w, frame_h) {
        let pixels = draw_attempt(frame, frame_w, &attempt);
        match rgba(attempt.canvas_w, attempt.canvas_h, &pixels).unwrap() {
            Some(text) => return Some(text),
            None => continue,
        }
    }
    None
}

#[test]
fn plan_never_upscales_and_crops_stay_centered() {
    // A webcam-size frame decodes at native size: the old path blew 640x480
    // up to 2048x1536 and made every attempt take seconds.
    let small = frame_attempts(640, 480);
    assert_eq!(small[0].canvas_w, 640);
    assert_eq!(small[0].canvas_h, 480);
    // A large frame downscales to the 2048 decode ceiling.
    let large = frame_attempts(4096, 3072);
    assert_eq!(large[0].canvas_w, 2048);
    assert_eq!(large[0].canvas_h, 1536);
    // Every attempt shares the canvas; crops shrink around the center, which
    // magnifies small codes relative to the whole-frame attempt.
    for attempt in &large {
        assert_eq!((attempt.canvas_w, attempt.canvas_h), (2048, 1536));
        assert!(attempt.source_x + attempt.source_w <= 4096);
        assert!(attempt.source_y + attempt.source_h <= 3072);
    }
    let half = &large[1];
    assert_eq!((half.source_w, half.source_h), (2048, 1536));
    assert_eq!((half.source_x, half.source_y), (1024, 768));
}

#[test]
fn full_frame_decodes_native_size() {
    let frame = code_frame("Sam QR camera check", 640, 480, 320, (160, 80), 0);
    assert_eq!(
        scan_frame(&frame, 640, 480),
        Some("Sam QR camera check".to_owned())
    );
}

#[test]
fn small_code_is_found_on_the_center_crop() {
    // On a 4K camera frame a 200-px code is ~3 px per module: too fine for
    // the whole-frame attempt after its downscale to 2048.
    let frame = code_frame("Sam QR tiny code", 4096, 3072, 200, (1948, 1436), 0);
    let attempts = frame_attempts(4096, 3072);
    let whole = draw_attempt(&frame, 4096, &attempts[0]);
    // The whole frame downscales to 800 px for the attempt budget, too
    // fine for a 200-px code; the magnified center crop is what recovers it.
    assert_eq!(
        rgba(attempts[0].canvas_w, attempts[0].canvas_h, &whole).unwrap(),
        None
    );
    // The magnified center crop recovers it.
    assert_eq!(
        scan_frame(&frame, 4096, 3072),
        Some("Sam QR tiny code".to_owned())
    );
}

#[test]
fn quarter_turned_codes_decode() {
    for turns in [1, 2, 3] {
        let frame = code_frame("Sam QR turned", 1024, 1024, 300, (262, 262), turns);
        assert_eq!(
            scan_frame(&frame, 1024, 1024),
            Some("Sam QR turned".to_owned()),
            "quarter turn {turns}"
        );
    }
}

#[test]
fn kraken_style_deposit_addresses_decode() {
    // Real deposit addresses are long: a 46-char bech32 lands at version 6,
    // a 95-char Monero-style address near version 12 at error correction H.
    // Every earlier test used tiny version 1-2 codes.
    let cases = [
        (
            "bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq",
            500,
            (390, 110),
        ), // ~V6
        (
            "4AAAxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxBAAA",
            520,
            (380, 100),
        ), // ~V12
    ];
    for (payload, side, offset) in cases {
        let art = Artwork::new(payload).unwrap();
        let modules = art.width() - 8;
        let frame = code_frame(payload, 1280, 720, side, offset, 0);
        assert_eq!(
            scan_frame(&frame, 1280, 720),
            Some(payload.to_owned()),
            "modules {modules}, side {side}"
        );
    }
}

#[test]
fn damaged_pattern_is_unreadable_not_invisible() {
    // A code with the finders intact but a wide destroyed band: rqrr detects
    // the pattern, error correction fails, and the scanner must know the
    // difference so it can tell the user to hold steady.
    let mut frame = code_frame("Sam QR damaged", 1024, 1024, 600, (212, 212), 0);
    // White out a horizontal band through the middle of the code: it erases
    // about a third of the data modules, just past level H recovery, so the
    // finders stay detectable while the payload is lost. If a future rqrr
    // decodes it, shrink the band further.
    let top = 212u32 + 300;
    for y in top..top + 120 {
        for x in 300u32..724 {
            let at = usize::try_from((u64::from(y) * 1024u64 + u64::from(x)) * 4).unwrap();
            frame[at..at + 4].copy_from_slice(&[160, 160, 160, 255]);
        }
    }
    let attempts = frame_attempts(1024, 1024);
    let whole = draw_attempt(&frame, 1024, &attempts[0]);
    assert_eq!(
        rgba(attempts[0].canvas_w, attempts[0].canvas_h, &whole),
        Err(crate::decode::UNREADABLE)
    );
}

#[test]
fn blank_frame_finds_nothing() {
    let frame = vec![160u8; 1280 * 720 * 4];
    assert_eq!(scan_frame(&frame, 1280, 720), None);
}
