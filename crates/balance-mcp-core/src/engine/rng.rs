//! Independent random streams for every run and purpose.

use rand_xoshiro::Xoshiro256PlusPlus;
use rand_xoshiro::rand_core::{Rng, SeedableRng};

/// One stream of random numbers.
///
/// Conversions to floats and indices are done here rather than with the `rand`
/// crate, whose algorithms may change between versions and alter results.
#[derive(Debug, Clone)]
pub(super) struct Stream(Xoshiro256PlusPlus);

impl Stream {
    /// Creates the stream for one purpose within one run.
    pub fn new(seed: u64, run: u64, purpose: u64) -> Self {
        let key = mix(mix(mix(seed) ^ run) ^ purpose);
        Self(Xoshiro256PlusPlus::seed_from_u64(key))
    }

    /// A number in `[0, 1)`.
    #[inline]
    pub fn unit(&mut self) -> f64 {
        const SCALE: f64 = 1.0 / (1_u64 << 53) as f64;
        (self.0.next_u64() >> 11) as f64 * SCALE
    }

    /// An index in `0..len`.
    #[inline]
    pub fn index(&mut self, len: usize) -> usize {
        ((self.unit() * len as f64) as usize).min(len.saturating_sub(1))
    }
}

/// Draws an index by weight. `total` is the sum of the weights and above 0.
pub(super) fn weighted(stream: &mut Stream, weights: &[f64], total: f64) -> Option<usize> {
    let mut left = stream.unit() * total;
    let mut picked = None;
    for (i, weight) in weights.iter().enumerate() {
        if *weight > 0.0 {
            // Kept if rounding lets the loop run past the last weight.
            picked = Some(i);
            if left < *weight {
                break;
            }
            left -= weight;
        }
    }
    picked
}

/// SplitMix64 finaliser. It is a bijection, so for a fixed seed every run gets a
/// different key, and nearby seeds share no runs in practice.
fn mix(value: u64) -> u64 {
    let mut z = value.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// Turns a name into a stream purpose (FNV-1a). Using names rather than rule
/// positions keeps streams stable when rules are added or reordered.
pub(super) fn purpose(kind: &str, name: &str) -> u64 {
    [kind, "/", name]
        .iter()
        .flat_map(|part| part.bytes())
        .fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        })
}
