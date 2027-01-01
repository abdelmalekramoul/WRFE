//! Whether the pointer rests on something or only passes over it.

/// How far the pointer may drift (units at 100 %), and for how long it has to keep within that, before it counts as having come: a
/// pointer that means a place slows down on it. At a look every 16 ms a pointer faster than about 100 units a second leaves the 5
/// units before the 50 ms are over.
pub const INTENT_SLACK: f32 = 5.0;
pub const INTENT_MS: u64 = 50;

/// Where the pointer has been resting, and since when.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Intent {
    rest: Option<(i32, i32, u64)>,
}

impl Intent {
    /// One look at the pointer at `now` (ms) while it is over the place. True once it has kept within `slack` px of one spot for
    /// [`INTENT_MS`].
    pub fn inside(&mut self, now: u64, x: i32, y: i32, slack: i32) -> bool {
        match self.rest {
            Some((rx, ry, since)) if (x - rx).abs() <= slack && (y - ry).abs() <= slack => now.saturating_sub(since) >= INTENT_MS,
            _ => {
                self.rest = Some((x, y, now));
                false
            }
        }
    }

    /// The pointer is not there: the next coming is measured anew.
    pub fn outside(&mut self) {
        self.rest = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pointer_that_passes_is_not_one_that_rests() {
        let mut i = Intent::default();
        for (n, x) in (0..10).map(|n| (n, n as i32 * 20)) {
            assert!(!i.inside(n * 16, x, 0, 5), "it moves on");
        }
        assert!(!i.inside(200, 300, 0, 5));
        assert!(!i.inside(230, 302, 1, 5));
        assert!(i.inside(250, 301, 0, 5), "50 ms within 5 px");
        i.outside();
        assert!(!i.inside(260, 301, 0, 5), "measured anew");
    }
}
