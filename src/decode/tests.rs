use super::rgba;
use crate::artwork::Artwork;
use randomness::{ChaCha20Rng, RngExt, SeedableRng, make_true_rng};
use rstest::rstest;

#[rstest]
#[case(42)]
#[case(make_true_rng().random())]
#[trace]
fn decode_rgba(#[case] seed: u64) {
    let text = format!(
        "Scan me: {}",
        ChaCha20Rng::seed_from_u64(seed).random::<u64>()
    );
    let art = Artwork::new(&text).unwrap();
    let n = art.width() * 4;
    let mut p = vec![0; 4 * n * n];
    for (x, y) in art.modules() {
        for j in 0..4 {
            for i in 0..4 {
                p[4 * ((4 * y + j) * n + 4 * x + i) + 3] = 255;
            }
        }
    }
    let n = u32::try_from(n).unwrap();
    assert_eq!(rgba(n, n, &p).unwrap(), Some(text));
    assert!(rgba(n, n, &[]).is_err());
}
