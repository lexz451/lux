//! When to ask for a finger again. The wait for it is a check of its own, beside the
//! password's, so the reader never holds that up.

use std::time::Duration;

/// Refused ones, as on a Mac. Then only the password unlocks.
const MOST_REFUSED: u32 = 5;
/// Waits that end at once, one after another: no reader, or no finger enrolled.
const MOST_USELESS: u32 = 5;
/// A wait shorter than this wasn't one.
const SHORT: Duration = Duration::from_secs(2);

#[derive(Debug, Default)]
pub struct Tries {
    refused: u32,
    useless: u32,
}

#[derive(Debug, PartialEq)]
pub enum Next {
    /// Wait again after this long.
    Again(Duration),
    /// The same, and say that the finger was refused.
    Refused(Duration),
    /// The last one was refused.
    TooMany,
    /// Not before the next password or the next sleep.
    GiveUp,
}

impl Tries {
    /// A wait has ended without the right finger. `refused` if there was a wrong one.
    pub fn ended(&mut self, refused: bool, lasted: Duration) -> Next {
        if refused {
            self.useless = 0;
            self.refused += 1;
            return match self.over() {
                true => Next::TooMany,
                // The same touch mustn't count twice.
                false => Next::Refused(Duration::from_secs(1)),
            };
        }
        if lasted > SHORT {
            // Nobody touched it.
            self.useless = 0;
            return Next::Again(Duration::from_millis(10));
        }
        // The reader may need a moment, as after the computer slept.
        self.useless += 1;
        match self.useless < MOST_USELESS {
            true => Next::Again(Duration::from_millis(500 << self.useless)),
            false => Next::GiveUp,
        }
    }

    pub fn over(&self) -> bool {
        self.refused >= MOST_REFUSED
    }

    /// It's worth trying again: a password was typed, or the computer slept.
    pub fn renew(&mut self) {
        self.useless = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONG: Duration = Duration::from_secs(40);
    const AT_ONCE: Duration = Duration::from_millis(30);

    #[test]
    fn five_wrong_fingers_are_enough() {
        let mut tries = Tries::default();
        for _ in 0..4 {
            assert_eq!(
                tries.ended(true, LONG),
                Next::Refused(Duration::from_secs(1))
            );
            // Nobody touching it in between, or a password, doesn't take them back.
            assert!(matches!(tries.ended(false, LONG), Next::Again(_)));
            tries.renew();
            assert!(!tries.over());
        }
        assert_eq!(tries.ended(true, AT_ONCE), Next::TooMany);
        assert!(tries.over());
    }

    #[test]
    fn a_missing_reader_is_left_alone() {
        let mut tries = Tries::default();
        let waits: Vec<_> = (0..5).map(|_| tries.ended(false, AT_ONCE)).collect();
        let again = |ms| Next::Again(Duration::from_millis(ms));
        let expected = [
            again(1000),
            again(2000),
            again(4000),
            again(8000),
            Next::GiveUp,
        ];
        assert_eq!(waits, expected);
        tries.renew();
        assert_eq!(tries.ended(false, AT_ONCE), again(1000));
        // One that worked in between counts from the start.
        tries.ended(false, LONG);
        assert_eq!(tries.ended(false, AT_ONCE), again(1000));
        assert!(!tries.over());
    }
}
