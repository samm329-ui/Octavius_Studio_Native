//! Numeric-ABI WebAssembly facade for `ner-curves`.
//!
//! The editor UI compiles this same source to `wasm32-unknown-unknown` and
//! links against it directly — the easing/bezier math in the curve panel is
//! the exact same Rust, compiled for the browser, not a mirror.
//!
//! ABI: plain `f64`/`u32` arguments, no strings. Parameter slots are passed
//! raw (`amount, amplitude, frequency, damping, stiffness, mass, dampingRatio`);
//! the Rust side selects what each preset family actually reads and ignores the rest.
//!
//! The id → index mapping below is a static table in the exact order of
//! TypeScript's EASING_PRESETS catalog. TypeScript hard-codes the same order
//! and the parity tests assert both agree (via easing-golden.json).

use std::collections::HashMap;

use ner_curves::{
    evaluate_preset, evaluate_preset_derivative, solve_cubic_bezier, solve_cubic_bezier_derivative,
};

/// Canonical preset ids in EASING_PRESETS (TS) / CATALOG order, 0-based.
/// TYPESCRIPT MUST MIRROR THIS ORDER — tests lock it via the parity fixture.
const IDS: [&str; 39] = [
    "quadOut", "expoOut", "quadIn", "easeOut", "ease", "quartOut", "cubicInOut",
    "easeInOut", "snappy", "sineInOut", "sineIn", "sineOut", "quadInOut", "linear",
    "cubicIn", "cubicOut", "quartIn", "easeIn", "quartInOut", "quintIn", "quintOut",
    "elastic", "quintInOut", "expoIn", "expoInOut", "backIn", "backOut", "backInOut",
    "bounceOut", "bounceIn", "bounceInOut", "elasticOut", "elasticIn", "overshoot",
    "circOut", "spring", "circIn", "circInOut", "elasticInOut",
];

fn pack_params(
    id: &str,
    amount: f64,
    amplitude: f64,
    frequency: f64,
    damping: f64,
    stiffness: f64,
    mass: f64,
    damping_ratio: f64,
) -> Option<HashMap<String, f64>> {
    match id {
        "backIn" | "backOut" | "backInOut" | "overshoot" => {
            Some(HashMap::from([("amount".to_string(), amount)]))
        }
        "elastic" | "elasticIn" | "elasticOut" | "elasticInOut" => Some(HashMap::from([
            ("amplitude".to_string(), amplitude),
            ("frequency".to_string(), frequency),
            ("damping".to_string(), damping),
        ])),
        "spring" => Some(HashMap::from([
            ("stiffness".to_string(), stiffness),
            ("damping".to_string(), damping),
            ("mass".to_string(), mass),
            ("dampingRatio".to_string(), damping_ratio),
        ])),
        _ => None,
    }
}

/// Number of presets in the static table.
#[no_mangle]
pub extern "C" fn oct_preset_count() -> u32 {
    IDS.len() as u32
}

/// Evaluate a preset at u ∈ [0, 1]. Unknown indices return exactly `u`.
#[no_mangle]
pub extern "C" fn oct_eval_preset(
    idx: u32,
    u: f64,
    amount: f64,
    amplitude: f64,
    frequency: f64,
    damping: f64,
    stiffness: f64,
    mass: f64,
    damping_ratio: f64,
) -> f64 {
    let id = match IDS.get(idx as usize) {
        Some(id) => *id,
        None => return u,
    };
    evaluate_preset(
        id,
        pack_params(id, amount, amplitude, frequency, damping, stiffness, mass, damping_ratio).as_ref(),
        u,
    )
}

/// Evaluate a preset's first derivative at u ∈ [0, 1].
#[no_mangle]
pub extern "C" fn oct_eval_preset_derivative(
    idx: u32,
    u: f64,
    amount: f64,
    amplitude: f64,
    frequency: f64,
    damping: f64,
    stiffness: f64,
    mass: f64,
    damping_ratio: f64,
) -> f64 {
    let id = match IDS.get(idx as usize) {
        Some(id) => *id,
        None => return 1.0,
    };
    evaluate_preset_derivative(
        id,
        pack_params(id, amount, amplitude, frequency, damping, stiffness, mass, damping_ratio).as_ref(),
        u,
    )
}

/// Cubic-bezier progress — identical semantics to `solve_cubic_bezier`.
#[no_mangle]
pub extern "C" fn oct_solve_cubic_bezier(x1: f64, y1: f64, x2: f64, y2: f64, x: f64) -> f64 {
    solve_cubic_bezier(x1, y1, x2, y2, x)
}

/// Derivative dy/dx of the cubic bezier at normalized x.
#[no_mangle]
pub extern "C" fn oct_solve_cubic_bezier_derivative(x1: f64, y1: f64, x2: f64, y2: f64, x: f64) -> f64 {
    solve_cubic_bezier_derivative(x1, y1, x2, y2, x)
}

/// ABI sanity check — returns the magic 0x5441_5455 for version probes.
#[no_mangle]
pub extern "C" fn oct_magic() -> u32 {
    0x5441_5455
}
