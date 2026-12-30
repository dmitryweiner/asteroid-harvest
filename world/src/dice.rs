//! Случайность мира: генератор с неизменной последовательностью, который сохраняется вместе с миром.

use rand_chacha::ChaCha8Rng;
use rand_chacha::rand_core::{Rng, SeedableRng};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dice(ChaCha8Rng);

/// Миллиардные доли: в них считаются вероятности.
pub const BILLION: i64 = 1_000_000_000;

impl Dice {
    pub fn new(seed: u64) -> Dice {
        Dice(ChaCha8Rng::seed_from_u64(seed))
    }

    /// Целое от `low` до `high` включительно.
    pub fn between(&mut self, low: i64, high: i64) -> i64 {
        debug_assert!(low <= high);
        let span = (high - low) as u128 + 1;
        low + ((self.0.next_u64() as u128 * span) >> 64) as i64
    }

    /// Случается с вероятностью `billionths` миллиардных.
    pub fn happens(&mut self, billionths: i64) -> bool {
        billionths > 0 && self.between(0, BILLION - 1) < billionths
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn between_reaches_both_ends_and_nothing_else() {
        let mut dice = Dice::new(1);
        let rolls: Vec<i64> = (0..1000).map(|_| dice.between(-1, 1)).collect();
        for side in -1..=1 {
            assert!(rolls.contains(&side));
        }
        assert!(rolls.iter().all(|roll| (-1..=1).contains(roll)));
    }

    #[test]
    fn sequence_never_changes() {
        // Если число поменялось, старые сохранения поведут себя иначе.
        let mut dice = Dice::new(812);
        let rolls: Vec<i64> = (0..5).map(|_| dice.between(0, 999)).collect();
        assert_eq!(rolls, FIRST_ROLLS);
    }

    const FIRST_ROLLS: [i64; 5] = [238, 806, 270, 848, 830];
}
