use super::*;
use rstest::rstest;

#[rstest]
#[case(0)]
#[case(make_true_rng().random())]
#[trace]
fn replay(#[case] seed: u64) {
    let mut first = ChaCha20Rng::seed_from_u64(seed);
    let mut repeat = ChaCha20Rng::seed_from_u64(seed);
    assert_eq!(first.random::<[u8; 32]>(), repeat.random::<[u8; 32]>());
    assert!(make_pseudo_rng().random_range(2..7) < 7);
}
