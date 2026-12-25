//! How long someone has worked without a break, from idle times alone.
//! Kept in memory only.

#[derive(Default, Debug)]
pub struct Sitting {
    /// Start of this stretch of work (ms), or None during a break.
    since: Option<u64>,
    last: Option<u64>,
}

impl Sitting {
    /// Takes the time now (ms) and the seconds since the last input. Returns
    /// the seconds worked since the last break of at least `break_s`.
    pub fn update(&mut self, now: u64, idle_s: u64, break_s: u64) -> u64 {
        // The PC slept or was off: that was a break too.
        let gap = self
            .last
            .is_some_and(|l| now.saturating_sub(l) > break_s * 1000);
        self.last = Some(now);
        if idle_s >= break_s {
            self.since = None;
            return 0;
        }
        if gap {
            self.since = None;
        }
        let s = *self.since.get_or_insert(now);
        now.saturating_sub(s) / 1000
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const MIN: u64 = 60_000;

    #[test]
    fn counts_until_a_real_break() {
        let mut s = Sitting::default();
        assert_eq!(s.update(0, 0, 300), 0);
        for m in 1..=50 {
            // Reading for four minutes without touching anything is no break.
            assert_eq!(s.update(m * MIN, 60 * (m % 5), 300), m * 60);
        }
        assert_eq!(s.update(55 * MIN, 300, 300), 0);
        assert_eq!(s.update(56 * MIN, 0, 300), 0);
        assert_eq!(s.update(57 * MIN, 0, 300), 60);
    }

    #[test]
    fn sleeping_pc_is_a_break() {
        let mut s = Sitting::default();
        s.update(0, 0, 300);
        s.update(MIN, 0, 300);
        assert_eq!(s.update(60 * MIN, 0, 300), 0);
    }
}
