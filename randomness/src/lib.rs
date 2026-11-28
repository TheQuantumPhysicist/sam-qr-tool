pub use rand::RngExt;
pub use rand::prelude::SliceRandom;
pub use rand::{CryptoRng, Rng, SeedableRng, seq};
pub use rand_chacha::ChaCha20Rng;

pub mod distributions {
    pub use rand::distr::{Alphanumeric, Distribution, StandardUniform, weighted::WeightedIndex};

    pub mod uniform {
        pub use rand::distr::uniform::SampleRange;
    }
}

#[must_use]
pub fn make_true_rng() -> impl CryptoRng {
    rand::make_rng::<rand::rngs::StdRng>()
}

#[must_use]
pub fn make_pseudo_rng() -> impl Rng {
    rand::rngs::ThreadRng::default()
}

#[cfg(test)]
mod tests;
