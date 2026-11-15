//! Regenerates `rust/export/tests/fixtures/easing-golden.json` from the Rust authority
//! (the repo's shared TS↔Rust fixture convention).
//!
//! Run from the repo root:
//!   cargo run --manifest-path rust/export/Cargo.toml -p ner-curves --example dump_easing_golden
//!
//! The fixture is consumed by BOTH the Rust core test (`golden_fixture_matches_the_rust_authority`)
//! and the TypeScript parity suite (`apps/editor-ui/tests/easing-parity.test.ts`).
//! Regenerate ONLY when formulas intentionally change, and commit the result.

use std::collections::HashMap;
use std::fmt::Write as _;

const GRID_STEP_NUM: u32 = 1;
const GRID_STEP_DEN: u32 = 64;
const GRID_POINTS: usize = 65; // 0..=1 step 1/64

const CATALOG_IDS: [&str; 39] = [
    "quadOut", "expoOut", "quadIn", "easeOut", "ease", "quartOut", "cubicInOut",
    "easeInOut", "snappy", "sineInOut", "sineIn", "sineOut", "quadInOut", "linear",
    "cubicIn", "cubicOut", "quartIn", "easeIn", "quartInOut", "quintIn", "quintOut",
    "elastic", "quintInOut", "expoIn", "expoInOut", "backIn", "backOut", "backInOut",
    "bounceOut", "bounceIn", "bounceInOut", "elasticOut", "elasticIn", "overshoot",
    "circOut", "spring", "circIn", "circInOut", "elasticInOut",
];

fn alt_params(id: &str) -> Option<HashMap<String, f64>> {
    match id {
        "backIn" | "backOut" | "backInOut" => {
            Some(HashMap::from([("amount".to_string(), 2.5)]))
        }
        "overshoot" => Some(HashMap::from([("amount".to_string(), 2.0)])),
        "elastic" | "elasticOut" | "elasticIn" | "elasticInOut" => Some(HashMap::from([
            ("amplitude".to_string(), 2.0),
            ("frequency".to_string(), 4.0),
            ("damping".to_string(), 4.0),
        ])),
        "spring" => Some(HashMap::from([
            ("stiffness".to_string(), 320.0),
            ("mass".to_string(), 2.0),
            ("dampingRatio".to_string(), 0.6),
        ])),
        _ => None,
    }
}

fn main() {
    let mut grid = Vec::with_capacity(GRID_POINTS);
    for i in 0..GRID_POINTS {
        grid.push(i as f64 * GRID_STEP_NUM as f64 / GRID_STEP_DEN as f64);
    }

    let mut presets = Vec::new();
    for id in CATALOG_IDS {
        let values: Vec<f64> = grid
            .iter()
            .map(|&u| ner_curves::easing::evaluate_preset(id, None, u))
            .collect();
        presets.push((id.to_string(), None, values));
        if let Some(alt) = alt_params(id) {
            let values: Vec<f64> = grid
                .iter()
                .map(|&u| ner_curves::easing::evaluate_preset(id, Some(&alt), u))
                .collect();
            presets.push((id.to_string(), Some(alt), values));
        }
    }

    let mut out = String::with_capacity(64 * 1024);
    out.push_str("{\n  \"version\": 1,\n  \"grid\": [\n");
    let grid_str: Vec<String> = grid.iter().map(|v| format!("{v}")).collect();
    out.push_str("    ");
    out.push_str(&grid_str.join(", "));
    out.push_str("\n  ],\n  \"presets\": [\n");
    for (i, (id, params, values)) in presets.iter().enumerate() {
        out.push_str("    {\n");
        let _ = writeln!(out, "      \"id\": \"{}\",", id);
        match params {
            Some(p) => {
                out.push_str("      \"params\": {");
                let parts: Vec<String> = p
                    .iter()
                    .map(|(k, v)| format!("\"{k}\": {v}"))
                    .collect();
                out.push_str(&parts.join(", "));
                out.push_str("},\n");
            }
            None => {}
        }
        out.push_str("      \"values\": [\n        ");
        let vals: Vec<String> = values.iter().map(|v| format!("{v}")).collect();
        let mut first = true;
        for chunk in vals.chunks(8) {
            if !first {
                out.push_str(",\n        ");
            }
            let _ = write!(out, "{}", chunk.join(", "));
            first = false;
        }
        out.push_str("]\n    }");
        if i + 1 < presets.len() {
            out.push(',');
        }
        out.push('\n');
    }
    out.push_str("  ]\n}\n");
    // Write with explicit UTF-8, no shell redirection involved.
    let target = std::path::Path::new("rust/export/tests/fixtures/easing-golden.json");
    std::fs::write(target, &out).unwrap_or_else(|e| panic!("write {}: {e}", target.display()));
    println!("wrote {} ({} bytes)", target.display(), out.len());
}
