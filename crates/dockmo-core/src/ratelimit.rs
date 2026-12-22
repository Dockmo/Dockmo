//! Sliding-window rate limiter keyed by IP (or any key).

use std::collections::{HashMap, VecDeque};
use std::hash::Hash;

pub struct RateLimiter<K> {
    max: usize,
    window_ms: u64,
    hits: HashMap<K, VecDeque<u64>>,
}

impl<K: Eq + Hash + Clone> RateLimiter<K> {
    pub fn new(max: usize, window_ms: u64) -> Self {
        Self {
            max,
            window_ms,
            hits: HashMap::new(),
        }
    }

    /// Records a hit at `now` and returns whether it is within the limit.
    pub fn check(&mut self, key: &K, now: u64) -> bool {
        // Keep the map from growing without bound.
        if self.hits.len() > 4096 {
            let w = self.window_ms;
            self.hits
                .retain(|_, q| q.back().is_some_and(|t| now.saturating_sub(*t) < w));
        }
        let q = self.hits.entry(key.clone()).or_default();
        while q
            .front()
            .is_some_and(|t| now.saturating_sub(*t) >= self.window_ms)
        {
            q.pop_front();
        }
        if q.len() >= self.max {
            return false;
        }
        q.push_back(now);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_and_recovers() {
        let mut r = RateLimiter::new(3, 1000);
        assert!(r.check(&1, 0));
        assert!(r.check(&1, 10));
        assert!(r.check(&1, 20));
        assert!(!r.check(&1, 30));
        assert!(r.check(&2, 30), "other keys unaffected");
        assert!(r.check(&1, 1001));
    }
}
