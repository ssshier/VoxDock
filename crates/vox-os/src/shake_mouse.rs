use std::collections::VecDeque;

/// Platform-agnostic shake-mouse gesture detector: triggers when the pointer makes
/// rapid horizontal direction reversals within a short sliding window, with cooldown
/// to avoid accidental double triggers.
#[derive(Debug, Clone)]
pub struct ShakeMouseDetector {
    window_ms: u64,
    min_reversals: usize,
    min_delta_px: f32,
    cooldown_ms: u64,
    last_x: Option<f32>,
    last_dir: i8,
    reversals: VecDeque<u64>,
    last_trigger_ms: Option<u64>,
}

impl Default for ShakeMouseDetector {
    fn default() -> Self {
        Self::new(450, 3, 28.0, 1200)
    }
}

impl ShakeMouseDetector {
    pub fn new(window_ms: u64, min_reversals: usize, min_delta_px: f32, cooldown_ms: u64) -> Self {
        Self {
            window_ms,
            min_reversals: min_reversals.max(2),
            min_delta_px,
            cooldown_ms,
            last_x: None,
            last_dir: 0,
            reversals: VecDeque::new(),
            last_trigger_ms: None,
        }
    }

    /// Feeds a pointer `(x, y)` sample at `now_ms`. Returns `true` when a shake gesture fires.
    pub fn push_sample(&mut self, x: f32, _y: f32, now_ms: u64) -> bool {
        if let Some(last) = self.last_trigger_ms
            && now_ms.saturating_sub(last) < self.cooldown_ms
        {
            self.last_x = Some(x);
            return false;
        }

        let Some(prev_x) = self.last_x else {
            self.last_x = Some(x);
            return false;
        };

        let dx = x - prev_x;
        if dx.abs() < self.min_delta_px {
            return false;
        }
        self.last_x = Some(x);

        let dir = if dx > 0.0 { 1 } else { -1 };
        if self.last_dir != 0 && dir != self.last_dir {
            self.reversals.push_back(now_ms);
        }
        self.last_dir = dir;

        while let Some(&ts) = self.reversals.front() {
            if now_ms.saturating_sub(ts) > self.window_ms {
                self.reversals.pop_front();
            } else {
                break;
            }
        }

        if self.reversals.len() >= self.min_reversals {
            self.reversals.clear();
            self.last_dir = 0;
            self.last_trigger_ms = Some(now_ms);
            return true;
        }
        false
    }

    pub fn reset(&mut self) {
        self.last_x = None;
        self.last_dir = 0;
        self.reversals.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn triggers_on_rapid_reversals_and_respects_cooldown() {
        let mut det = ShakeMouseDetector::default();
        assert!(!det.push_sample(100.0, 100.0, 0));
        assert!(!det.push_sample(160.0, 100.0, 50));
        assert!(!det.push_sample(100.0, 100.0, 100)); // rev 1
        assert!(!det.push_sample(165.0, 100.0, 150)); // rev 2
        assert!(det.push_sample(95.0, 100.0, 200)); // rev 3 -> fire!

        // Within cooldown: must not re-trigger immediately.
        assert!(!det.push_sample(170.0, 100.0, 250));
        assert!(!det.push_sample(90.0, 100.0, 300));
        assert!(!det.push_sample(175.0, 100.0, 350));
    }

    #[test]
    fn ignores_linear_or_slow_movement() {
        let mut det = ShakeMouseDetector::default();
        for i in 0..10 {
            assert!(!det.push_sample(100.0 + i as f32 * 50.0, 200.0, i * 40));
        }
    }
}
