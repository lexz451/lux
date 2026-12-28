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
            return match self.refused() {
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

    /// One more was refused. Whether that was the last one.
    pub fn refused(&mut self) -> bool {
        self.refused += 1;
        self.over()
    }

    pub fn over(&self) -> bool {
        self.refused >= MOST_REFUSED
    }

    /// It's worth trying again: a password was typed, or the computer slept.
    pub fn renew(&mut self) {
        self.useless = 0;
    }
}

/// The fingers refused after Enter on the empty field, where PAM's rules for the password
/// ask for one, three times before they end. They're told apart by what PAM says: it asks
/// again after each one that was refused.
#[derive(Debug, Default)]
pub struct AfterEnter {
    asked: Option<String>,
    /// Something was said since: that it was refused, or to touch it for longer.
    answered: bool,
}

impl AfterEnter {
    /// Whether this means that one was refused.
    pub fn said(&mut self, text: &str) -> bool {
        let again = self.asked.as_deref() == Some(text);
        self.answered = self.asked.is_some() && !again;
        self.asked.get_or_insert_with(|| text.to_owned());
        again
    }

    /// The same when it has ended, by PAM or before that by the user. In doubt it was:
    /// a key pressed at the right moment mustn't give another try.
    pub fn ended(self, by_pam: bool) -> bool {
        self.asked.is_some() && (by_pam || self.answered)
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
    fn each_finger_after_enter_counts() {
        let (ask, no) = ("Place your finger on the reader", "Failed to match");
        let refused = |said: &[&str], by_pam| {
            let mut enter = AfterEnter::default();
            let again = said.iter().filter(|text| enter.said(text)).count();
            again + usize::from(enter.ended(by_pam))
        };
        assert_eq!(refused(&[ask, no, ask, no, ask, no], true), 3);
        // Ended by a key: while it waits, and just after a refused one.
        assert_eq!(refused(&[ask], false), 0);
        assert_eq!(refused(&[ask, no], false), 1);
        assert_eq!(refused(&[ask, no, ask], false), 1);
        // No reader.
        assert_eq!(refused(&[], true), 0);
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
