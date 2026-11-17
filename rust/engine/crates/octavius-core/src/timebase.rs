//! Shared rational timebase conforming to §C3 of VCS Production Architecture.

use serde::{Deserialize, Serialize};

/// Shared rational timebase conforming to §C3 of VCS Production Architecture.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct SequenceTimebase {
    pub num: u32,
    pub den: u32,
}

impl SequenceTimebase {
    pub fn new(num: u32, den: u32) -> Result<Self, TimebaseError> {
        if num == 0 {
            return Err(TimebaseError::ZeroNumerator);
        }
        if den == 0 {
            return Err(TimebaseError::ZeroDenominator);
        }
        Ok(Self { num, den })
    }

    pub fn canonical(num: u32, den: u32) -> Result<Self, TimebaseError> {
        let base = Self::new(num, den)?;
        let g = gcd_u32(base.num, base.den);
        Ok(Self {
            num: base.num / g,
            den: base.den / g,
        })
    }
}

pub fn gcd_u32(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        let t = b;
        b = a % b;
        a = t;
    }
    if a == 0 {
        1
    } else {
        a
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TimebaseError {
    #[error("Zero numerator in timebase: frame rate numerator must be positive")]
    ZeroNumerator,
    #[error("Zero denominator in timebase: frame rate denominator must be positive")]
    ZeroDenominator,
    #[error("Legacy ambiguous frame rate: fps has no exact rational representation and timebase was not persisted")]
    LegacyAmbiguousRate,
    #[error("Inexact frame rate: {0}")]
    InexactRate(String),
    #[error("Temporal overflow: frame or tick calculation exceeded numeric capacity")]
    TemporalOverflow,
}

/// Derives exact rational FrameRate from floating-point FPS presets (§C3).
pub fn derive_timebase_from_fps(fps: f64) -> Result<crate::time::FrameRate, TimebaseError> {
    const PRESETS: [(f64, i64, i64); 12] = [
        (24.0, 24, 1),
        (25.0, 25, 1),
        (25.5, 51, 2),
        (30.0, 30, 1),
        (48.0, 48, 1),
        (50.0, 50, 1),
        (60.0, 60, 1),
        (120.0, 120, 1),
        (23.976, 24000, 1001),
        (29.97, 30000, 1001),
        (59.94, 60000, 1001),
        (23.98, 24000, 1001),
    ];

    for &(preset_fps, num, den) in &PRESETS {
        if (preset_fps - fps).abs() < 0.0005 || ((num as f64 / den as f64) - fps).abs() < 1e-6 {
            return Ok(crate::time::FrameRate { num, den });
        }
    }

    Err(TimebaseError::LegacyAmbiguousRate)
}
