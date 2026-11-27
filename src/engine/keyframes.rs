use serde::{Deserialize, Serialize};

/// Rich motion interpolation curve between two keyframes (supports exact CSS/After-Effects `cubic-bezier(x1,y1,x2,y2)`!).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum CurveEasing {
    Linear,
    EaseIn,
    EaseOut,
    EaseInOut,
    ExpoOut,
    BackBounce,
    ElasticOut,
    Hold,
    /// Custom cubic Bezier control points `[x1, y1, x2, y2]` where `x1, x2 in [0..1]`, `y1, y2 in [-0.6..1.6]`!
    CubicBezier([f32; 4]),
}

impl Default for CurveEasing {
    fn default() -> Self {
        Self::EaseInOut
    }
}

impl CurveEasing {
    pub const PRESETS: [Self; 8] = [
        Self::Linear,
        Self::EaseIn,
        Self::EaseOut,
        Self::EaseInOut,
        Self::ExpoOut,
        Self::BackBounce,
        Self::ElasticOut,
        Self::Hold,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Linear => "Linear",
            Self::EaseIn => "Ease In (Accelerate)",
            Self::EaseOut => "Ease Out (Decelerate)",
            Self::EaseInOut => "Smooth Ease In-Out",
            Self::ExpoOut => "Expo Snap",
            Self::BackBounce => "Overshoot Bounce",
            Self::ElasticOut => "Elastic Spring",
            Self::Hold => "Hold (Step)",
            Self::CubicBezier(_) => "Custom Bezier Curve",
        }
    }

    pub fn to_bezier_handles(self) -> [f32; 4] {
        match self {
            Self::Linear => [0.25, 0.25, 0.75, 0.75],
            Self::EaseIn => [0.55, 0.0, 0.90, 0.35],
            Self::EaseOut => [0.10, 0.65, 0.45, 1.0],
            Self::EaseInOut => [0.42, 0.0, 0.58, 1.0],
            Self::ExpoOut => [0.16, 1.0, 0.30, 1.0],
            Self::BackBounce => [0.34, 1.45, 0.64, 1.0],
            Self::ElasticOut => [0.20, 1.35, 0.50, 0.85],
            Self::Hold => [1.0, 0.0, 1.0, 0.0],
            Self::CubicBezier(h) => h,
        }
    }

    /// Evaluate the eased progress for normalized time `t in [0..1]`.
    pub fn eval(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        if t <= 0.0 {
            return 0.0;
        }
        if t >= 1.0 {
            return 1.0;
        }
        match self {
            Self::Linear => t,
            Self::EaseIn => t * t * t,
            Self::EaseOut => 1.0 - (1.0 - t).powi(3),
            Self::EaseInOut => {
                if t < 0.5 {
                    4.0 * t * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(3) * 0.5
                }
            }
            Self::ExpoOut => 1.0 - 2.0f32.powf(-10.0 * t),
            Self::BackBounce => {
                let c1 = 1.70158;
                let c3 = c1 + 1.0;
                1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
            }
            Self::ElasticOut => {
                2.0f32.powf(-10.0 * t)
                    * ((t * 10.0 - 0.75) * (2.0 * std::f32::consts::PI / 3.0)).sin()
                    + 1.0
            }
            Self::Hold => 0.0,
            Self::CubicBezier([x1, y1, x2, y2]) => eval_cubic_bezier(x1, y1, x2, y2, t),
        }
    }
}

/// Exact Newton-Raphson + bisection solver for `cubic-bezier(x1, y1, x2, y2)` at `x = t`.
pub fn eval_cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32, x: f32) -> f32 {
    let x1 = x1.clamp(0.0, 1.0);
    let x2 = x2.clamp(0.0, 1.0);
    let sample_x = |u: f32| {
        let inv = 1.0 - u;
        3.0 * inv * inv * u * x1 + 3.0 * inv * u * u * x2 + u * u * u
    };
    let sample_dx = |u: f32| {
        let inv = 1.0 - u;
        3.0 * inv * inv * x1 + 6.0 * inv * u * (x2 - x1) + 3.0 * u * u * (1.0 - x2)
    };
    let sample_y = |u: f32| {
        let inv = 1.0 - u;
        3.0 * inv * inv * u * y1 + 3.0 * inv * u * u * y2 + u * u * u
    };

    let mut u = x;
    for _ in 0..6 {
        let err = sample_x(u) - x;
        if err.abs() < 1e-5 {
            return sample_y(u);
        }
        let d = sample_dx(u);
        if d.abs() < 1e-5 {
            break;
        }
        u = (u - err / d).clamp(0.0, 1.0);
    }
    // Bisection fallback guarantees monotonic convergence
    let mut lo = 0.0f32;
    let mut hi = 1.0f32;
    for _ in 0..10 {
        let mid = 0.5 * (lo + hi);
        if sample_x(mid) < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    sample_y(0.5 * (lo + hi))
}
