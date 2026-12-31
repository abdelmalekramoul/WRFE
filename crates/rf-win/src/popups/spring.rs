//! The movement of a spring, for the animations: pure arithmetic.

use std::f32::consts::TAU;

/// The most bounce a spring may have here (a spring that hardly comes to rest is a toy, not an interface).
pub const MAX_BOUNCE: f32 = 0.6;

/// A spring: how fast (`omega`, rad per ms) and how damped (`zeta`: 1 critically, less swings past the target).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    omega: f32,
    zeta: f32,
}

impl Spring {
    /// `duration_ms`: the time the motion is felt to take (at least 1); `bounce`: 0 (none) to [`MAX_BOUNCE`].
    pub fn new(duration_ms: f32, bounce: f32) -> Spring {
        let d = if duration_ms.is_finite() { duration_ms.max(1.0) } else { 1.0 };
        let b = if bounce.is_finite() { bounce.clamp(0.0, MAX_BOUNCE) } else { 0.0 };
        Spring { omega: TAU / d, zeta: 1.0 - b }
    }

    /// Where the spring is `t_ms` after it was `e0` away from its target (`x - target`) and moving at `v0` (per ms): the distance
    /// left and the speed. Exact for any `t_ms`; a time that is not a number, or before the start, is the start.
    pub fn at(&self, e0: f32, v0: f32, t_ms: f32) -> (f32, f32) {
        let t = if t_ms.is_finite() { t_ms.max(0.0) } else { 0.0 };
        let (w, z) = (self.omega, self.zeta);
        if z >= 1.0 {
            // critically damped: (e0 + c t) e^(-w t)
            let c = v0 + w * e0;
            let decay = (-w * t).exp();
            return ((e0 + c * t) * decay, (v0 - w * c * t) * decay);
        }
        let wd = w * (1.0 - z * z).sqrt();
        let decay = (-z * w * t).exp();
        let (s, c) = (wd * t).sin_cos();
        let b = (v0 + z * w * e0) / wd;
        (decay * (e0 * c + b * s), decay * (v0 * c - (w * w * e0 + z * w * v0) / wd * s))
    }

}

/// How much of the spring's way [`curve`] holds: the spring released at rest is cut at `w t = CURVE_REACH` (a spring without
/// bounce is 99.66 % there) and the rest is stretched away. It makes the curve as quick as the cubic ease-out it took the place of
/// (half the time is 90 % of the way) with a start that picks up speed instead of leaving at full speed.
pub const CURVE_REACH: f32 = 7.854;

/// The spring's way from 0 to 1 over a fixed time: `x` 0 to 1 is the time, the answer the place (0 at 0, exactly 1 at 1, and for
/// `bounce` 0 never above 1 and never falling). With bounce it swings past 1 on the way and comes back.
pub fn curve_with(x: f32, bounce: f32) -> f32 {
    if !x.is_finite() || x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    // (a spring of period 1 ms, asked at w t = CURVE_REACH x)
    let s = Spring::new(1.0, bounce);
    let reach = CURVE_REACH / s.omega;
    let at = |x: f32| 1.0 + s.at(-1.0, 0.0, reach * x).0;
    at(x) / at(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_closed_form_is_the_same_whatever_the_steps_are() {
        // one step of 300 ms, or 300 steps of 1 ms each started from where the last one ended: the same place and the same speed
        for bounce in [0.0f32, 0.15, 0.3] {
            let s = Spring::new(240.0, bounce);
            let whole = s.at(1.0, 0.0, 300.0);
            let (mut e, mut v) = (1.0f32, 0.0f32);
            for _ in 0..300 {
                (e, v) = s.at(e, v, 1.0);
            }
            assert!((e - whole.0).abs() < 2e-4 && (v - whole.1).abs() < 2e-5, "bounce {bounce}: {e} {v} vs {whole:?}");
        }
    }

    #[test]
    fn a_curve_with_bounce_swings_past_1_and_ends_on_it() {
        let top = (0..=1000).map(|i| curve_with(i as f32 / 1000.0, 0.3)).fold(0.0, f32::max);
        assert!(top > 1.02 && top < 1.08, "{top}");
        assert_eq!(curve_with(1.0, 0.3), 1.0);
        assert!((curve_with(0.999, 0.3) - 1.0).abs() < 0.01);
    }
}
