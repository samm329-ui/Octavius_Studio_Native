//! Targeted text edits. Resolve against the current clip while the store owns
//! the transaction. Existing project fields remain the serialization format.
use crate::commands::{TextEdit, TextStyleField as Field, TextWordRole};
use crate::model::{ClipType, Project};
use serde_json::{json, Map, Value};

fn global_key(field: Field) -> Option<&'static str> {
    Some(match field {
        Field::Color => "color",
        Field::FontWeight => "fontWeight",
        Field::FontStyle => "fontStyle",
        Field::FontFamily => "fontFamily",
        Field::FontSize => "fontSize",
        Field::TextDecoration => "textDecoration",
        Field::LetterSpacing => "letterSpacing",
        Field::WordSpacing => "wordSpacing",
        Field::LineHeight => "lineHeight",
        Field::Opacity => "opacity",
        Field::TextTransform => "textTransform",
        Field::TextAlign => "textAlign",
        Field::TextGradient => "textGradient",
        Field::BoxBackgroundEnabled => "boxBackgroundEnabled",
        Field::BoxColor => "boxColor",
        Field::BoxOpacity => "boxOpacity",
        Field::BoxPaddingX => "boxPaddingX",
        Field::BoxPaddingY => "boxPaddingY",
        Field::BoxRadius => "boxRadius",
        Field::BoxRadiusTl => "boxRadiusTL",
        Field::BoxRadiusTr => "boxRadiusTR",
        Field::BoxRadiusBl => "boxRadiusBL",
        Field::BoxRadiusBr => "boxRadiusBR",
        Field::BoxRadiusLinked => "boxRadiusLinked",
        Field::BoxBorderWidth => "boxBorderWidth",
        Field::BoxBorderColor => "boxBorderColor",
        Field::BoxStyle => "boxStyle",
        Field::BoxBlur => "boxBlur",
        Field::BoxShadow2 => "boxShadow2",
        Field::BoxGradientColorA => "boxGradientColorA",
        Field::BoxGradientColorB => "boxGradientColorB",
        Field::BoxGradientAngle => "boxGradientAngle",
        Field::BoxGradientType => "boxGradientType",
        Field::WordX | Field::WordY | Field::WordRotation | Field::WordScale => return None,
    })
}

fn word_key(field: Field) -> Option<&'static str> {
    Some(match field {
        Field::Color => "wordColors",
        Field::FontWeight => "wordWeights",
        Field::FontStyle => "wordFontStyles",
        Field::FontFamily => "wordFontFamilies",
        Field::FontSize => "wordSizes",
        Field::TextDecoration => "wordDecorations",
        Field::LetterSpacing => "wordLetterSpacings",
        Field::WordSpacing => "wordWordSpacings",
        Field::Opacity => "wordOpacities",
        Field::TextTransform => "wordTextTransforms",
        Field::TextAlign => "wordTextAligns",
        Field::TextGradient => "wordGradients",
        Field::WordX => "wordXs",
        Field::WordY => "wordYs",
        Field::WordRotation => "wordRotations",
        Field::WordScale => "wordScales",
        _ if global_key(field)?.starts_with("box") => "wordBackgrounds",
        _ => return None,
    })
}

fn valid_value(field: Field, value: &Value) -> bool {
    let number = || value.as_f64().is_some_and(f64::is_finite);
    match field {
        Field::Opacity | Field::BoxOpacity => value
            .as_f64()
            .is_some_and(|n| n.is_finite() && (0.0..=1.0).contains(&n)),
        Field::FontSize | Field::WordScale | Field::LineHeight => {
            value.as_f64().is_some_and(|n| n.is_finite() && n > 0.0)
        }
        Field::BoxPaddingX
        | Field::BoxPaddingY
        | Field::BoxRadius
        | Field::BoxRadiusTl
        | Field::BoxRadiusTr
        | Field::BoxRadiusBl
        | Field::BoxRadiusBr
        | Field::BoxBorderWidth
        | Field::BoxBlur => value.as_f64().is_some_and(|n| n.is_finite() && n >= 0.0),
        Field::BoxGradientAngle => number(),
        Field::BoxGradientType => matches!(value.as_str(), Some("linear" | "radial")),
        Field::BoxShadow2 => value.is_string() || value.is_object() || value.is_boolean(),
        Field::WordX
        | Field::WordY
        | Field::WordRotation
        | Field::LetterSpacing
        | Field::WordSpacing => number(),
        Field::BoxBackgroundEnabled | Field::BoxRadiusLinked => value.is_boolean(),
        Field::TextGradient => value.as_object().is_some_and(|o| {
            o.get("enabled").is_none_or(Value::is_boolean)
                && o.get("type")
                    .is_none_or(|v| matches!(v.as_str(), Some("linear" | "radial")))
                && o.get("angle")
                    .is_none_or(|v| v.as_f64().is_some_and(f64::is_finite))
                && o.get("colorA").is_none_or(Value::is_string)
                && o.get("colorB").is_none_or(Value::is_string)
        }),
        Field::FontStyle => matches!(value.as_str(), Some("normal" | "italic" | "oblique")),
        Field::TextAlign => matches!(
            value.as_str(),
            Some("left" | "center" | "right" | "justify" | "start" | "end")
        ),
        Field::TextTransform => matches!(
            value.as_str(),
            Some("none" | "uppercase" | "lowercase" | "capitalize")
        ),
        Field::FontWeight => {
            value.as_str().is_some_and(|s| {
                matches!(s, "normal" | "bold")
                    || s.parse::<u16>().is_ok_and(|n| (1..=1000).contains(&n))
            }) || value.as_u64().is_some_and(|n| (1..=1000).contains(&n))
        }
        _ => value
            .as_str()
            .is_some_and(|s| !s.is_empty() && s.len() <= 1024),
    }
}

fn stored_value(field: Field, value: Value) -> Value {
    match field {
        Field::LetterSpacing | Field::WordSpacing => match value.as_f64() {
            Some(n) => json!(format!("{n}px")),
            None => value,
        },
        Field::LineHeight => match value.as_f64() {
            Some(n) => json!(n.to_string()),
            None => value,
        },
        _ => value,
    }
}

fn property_value_valid(field: Field, value: &Value) -> bool {
    match field {
        Field::LetterSpacing | Field::WordSpacing => {
            value
                .as_str()
                .and_then(|s| s.strip_suffix("px"))
                .and_then(|s| s.parse::<f64>().ok())
                .is_some_and(f64::is_finite)
                || valid_value(field, value)
        }
        Field::LineHeight => {
            value.as_str().is_some_and(|s| {
                s == "normal" || s.parse::<f64>().is_ok_and(|n| n.is_finite() && n > 0.0)
            }) || valid_value(field, value)
        }
        _ => valid_value(field, value),
    }
}

fn apply_property(
    details: &mut Map<String, Value>,
    field: Field,
    value: Value,
    indices: Option<&[usize]>,
) -> bool {
    if !property_value_valid(field, &value) {
        return false;
    }
    if let Some(indices) = indices {
        let Some(key) = word_key(field) else {
            return false;
        };
        let mut map = match details.get(key) {
            None | Some(Value::Null) => Map::new(),
            Some(Value::Object(map)) => map.clone(),
            _ => return false,
        };
        for &index in indices {
            let index = index.to_string();
            if key == "wordBackgrounds" {
                let Some(field_key) = global_key(field) else {
                    return false;
                };
                let mut entry = match map.get(&index) {
                    None | Some(Value::Null) => Map::new(),
                    Some(Value::Object(o)) => o.clone(),
                    _ => return false,
                };
                entry.insert(field_key.into(), value.clone());
                map.insert(index, Value::Object(entry));
            } else {
                map.insert(index, value.clone());
            }
        }
        details.insert(key.into(), Value::Object(map));
    } else {
        let Some(key) = global_key(field) else {
            return false;
        };
        details.insert(key.into(), stored_value(field, value.clone()));
        if field == Field::BoxRadius
            && details.get("boxRadiusLinked").and_then(Value::as_bool) != Some(false)
        {
            for corner in ["boxRadiusTL", "boxRadiusTR", "boxRadiusBL", "boxRadiusBR"] {
                details.insert(corner.into(), value.clone());
            }
        }
    }
    true
}

fn apply_effects(
    details: &mut Map<String, Value>,
    patch: &Value,
    indices: Option<&[usize]>,
) -> bool {
    fn valid_layer(layer: &Value) -> bool {
        let Some(layer) = layer.as_object() else {
            return false;
        };
        for key in ["x", "y", "blur", "width", "intensity", "spread", "opacity"] {
            if let Some(value) = layer.get(key) {
                let Some(n) = value.as_f64().filter(|n| n.is_finite()) else {
                    return false;
                };
                if matches!(key, "blur" | "width" | "intensity") && n < 0.0 {
                    return false;
                }
                if key == "opacity" && !(0.0..=1.0).contains(&n) {
                    return false;
                }
            }
        }
        layer.get("enabled").is_none_or(Value::is_boolean)
            && layer
                .get("color")
                .is_none_or(|v| v.as_str().is_some_and(|s| s.len() <= 128))
    }
    let Some(patch) = patch.as_object() else {
        return false;
    };
    for (kind, value) in patch {
        let key = match kind.as_str() {
            "shadow" => "wordShadows",
            "glow" => "wordGlows",
            "stroke" => "wordStrokes",
            "outline" => "wordOutlines",
            _ => return false,
        };
        if !(value.is_object() || value.is_array() || value.is_null()) {
            return false;
        }
        if value.get("enabled").is_some_and(|v| !v.is_boolean()) {
            return false;
        }
        if let Some(layers) = value
            .as_array()
            .or_else(|| value.get("layers").and_then(Value::as_array))
        {
            if layers.len() > 64 || !layers.iter().all(valid_layer) {
                return false;
            }
        } else if !value.is_null() && !valid_layer(value) {
            return false;
        }
        if let Some(indices) = indices {
            let mut map = match details.get(key) {
                None | Some(Value::Null) => Map::new(),
                Some(Value::Object(map)) => map.clone(),
                _ => return false,
            };
            let layers = if let Some(a) = value.as_array() {
                a.clone()
            } else if let Some(a) = value.get("layers").and_then(Value::as_array) {
                a.clone()
            } else if value.is_null() {
                vec![]
            } else {
                vec![value.clone()]
            };
            if layers.iter().any(|layer| !layer.is_object()) {
                return false;
            }
            let layers: Vec<Value> = layers
                .into_iter()
                .map(|mut layer| {
                    if value.get("enabled").and_then(Value::as_bool) == Some(false) {
                        layer
                            .as_object_mut()
                            .unwrap()
                            .insert("enabled".into(), json!(false));
                    }
                    layer
                })
                .collect();
            for index in indices {
                map.insert(index.to_string(), json!(layers));
            }
            details.insert(key.into(), Value::Object(map));
        } else {
            let mut effects = match details.get("effects") {
                None | Some(Value::Null) => Map::new(),
                Some(Value::Object(map)) => map.clone(),
                _ => return false,
            };
            // Preserve legacy metadata on the effect envelope when a panel
            // changes its known fields. Layer arrays are explicit replacements.
            let next = if let Some(patch) = value.as_object() {
                let mut existing = effects
                    .get(kind)
                    .and_then(Value::as_object)
                    .cloned()
                    .unwrap_or_default();
                for (key, value) in patch {
                    existing.insert(key.clone(), value.clone());
                }
                Value::Object(existing)
            } else {
                value.clone()
            };
            effects.insert(kind.clone(), next);
            details.insert("effects".into(), Value::Object(effects));
        }
    }
    true
}

fn resolve_font(details: &mut Map<String, Value>) {
    let Some(family) = details.get("fontFamily").and_then(Value::as_str) else {
        return;
    };
    let Some(family) = crate::fonts::family_by_name(family) else {
        return;
    };
    let weight = details
        .get("fontWeight")
        .map(|v| {
            v.as_u64()
                .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
                .unwrap_or_else(|| if v.as_str() == Some("bold") { 700 } else { 400 })
        })
        .unwrap_or(400);
    let italic = details.get("fontStyle").and_then(Value::as_str) == Some("italic");
    let face = family.faces.iter().min_by_key(|face| {
        let w = crate::fonts::infer_weight_from_name(face.post_script_name, face.full_name) as u64;
        let i =
            crate::fonts::infer_style_from_name(face.post_script_name, face.full_name) == "italic";
        (i != italic, w.abs_diff(weight))
    });
    if let Some(face) = face {
        // Keep the requested style while recording the best available file.
        details.insert("fontUrl".into(), json!(face.url));
        details.insert("postScriptName".into(), json!(face.post_script_name));
        details.insert("fontFamily".into(), json!(face.family));
    }
}

fn apply_animation_property(details: &mut Map<String, Value>, key: &str, value: &Value) -> bool {
    let valid = match key {
        "animDurationMs" => value.as_f64().is_some_and(|n| n.is_finite() && n > 0.0),
        "perWordStaggerMs" => value.as_f64().is_some_and(|n| n.is_finite() && n >= 0.0),
        "impactIntensity" | "motionVariability" => value
            .as_f64()
            .is_some_and(|n| n.is_finite() && (0.0..=1.0).contains(&n)),
        "animatedWordIndices" => value.as_array().is_some_and(|a| {
            let count = details.get("words").and_then(Value::as_array).map_or_else(
                || {
                    details
                        .get("text")
                        .and_then(Value::as_str)
                        .map_or(0, |text| crate::reducer::text_edit::tokens(text).len())
                },
                Vec::len,
            );
            a.iter()
                .all(|v| v.as_u64().is_some_and(|n| (n as usize) < count))
        }),
        "animations" => value.as_object().is_some_and(|o| {
            o.iter().all(|(phase, spec)| {
                matches!(phase.as_str(), "in" | "out" | "loop")
                    && (spec.is_null()
                        || spec.as_object().is_some_and(|s| {
                            s.get("name").and_then(Value::as_str).is_some_and(|name| {
                                crate::text::text_animations::gallery_by_key(name).is_some()
                            })
                        }))
            })
        }),
        _ => false,
    };
    if valid {
        details.insert(key.into(), value.clone());
    }
    valid
}

// Expand the catalog entry against the current word roles without replacing
// authored text, timing, or word identity.
fn caption_template_patch(id: &str, words: Option<&Vec<Value>>) -> Option<Map<String, Value>> {
    let template = crate::caption_templates::template_by_id(id)?;
    let mut patch = crate::caption_templates::template_details_patch(id, "")
        .as_object()?
        .clone();
    for key in [
        "text",
        "containerPaddingX",
        "containerPaddingY",
        "muted",
        "glowColor",
        "animation",
        "animationDuration",
    ] {
        patch.remove(key);
    }
    let layout = &template["layout"];
    let colors = &template["colors"];
    let animation = &template["animation"];
    let typography = &template["typography"];
    let behavior = &template["wordBehavior"];
    let size = typography["fontSize"].as_f64().unwrap_or(120.0);
    let mut effects = Map::new();
    for kind in ["shadow", "glow", "stroke", "outline"] {
        let source = &template["effects"][kind];
        let mut layers = Vec::new();
        if source.is_object() {
            let entries = source
                .get("layers")
                .and_then(Value::as_array)
                .filter(|a| !a.is_empty())
                .cloned()
                .unwrap_or_else(|| vec![source.clone()]);
            for entry in entries {
                let mut layer = Map::new();
                for key in match kind {
                    "shadow" => &["x", "y", "blur", "color"][..],
                    "glow" => &["color", "blur", "intensity", "spread"][..],
                    _ => &["color", "width"][..],
                } {
                    let value = match *key {
                        "blur" if kind == "glow" => entry
                            .get("blur")
                            .or_else(|| entry.get("radius"))
                            .cloned()
                            .unwrap_or(json!(18)),
                        "blur" => entry.get("blur").cloned().unwrap_or(json!(0)),
                        "intensity" => entry.get("intensity").cloned().unwrap_or(json!(1)),
                        "spread" => entry.get("spread").cloned().unwrap_or(json!(0)),
                        "width" => {
                            let width = entry.get("width").and_then(Value::as_f64).unwrap_or(0.0);
                            json!(if width < 1.0 { width * size } else { width })
                        }
                        _ => entry.get(*key).cloned().unwrap_or(Value::Null),
                    };
                    layer.insert((*key).into(), value);
                }
                layer.insert(
                    "opacity".into(),
                    entry.get("opacity").cloned().unwrap_or(json!(1)),
                );
                layer.insert("enabled".into(), json!(true));
                layers.push(Value::Object(layer));
            }
        }
        effects.insert(
            kind.into(),
            json!({"enabled": !layers.is_empty(), "layers": layers}),
        );
    }
    patch.insert("effects".into(), Value::Object(effects));
    let entry = animation
        .get("entry")
        .and_then(Value::as_str)
        .unwrap_or("none");
    patch.insert(
        "animations".into(),
        if entry == "none" {
            json!({"in": null, "out": null, "loop": null})
        } else {
            json!({"in": {"name": entry}, "out": null, "loop": null})
        },
    );
    patch.insert(
        "animDurationMs".into(),
        animation.get("durationMs").cloned().unwrap_or(json!(200)),
    );
    patch.insert(
        "perWordStaggerMs".into(),
        animation
            .get("perWordStaggerMs")
            .cloned()
            .unwrap_or(json!(0)),
    );
    let background = colors
        .get("background")
        .and_then(Value::as_str)
        .filter(|s| *s != "transparent");
    patch.insert("boxBackgroundEnabled".into(), json!(background.is_some()));
    patch.insert(
        "boxColor".into(),
        json!(background.unwrap_or("transparent")),
    );
    patch.insert(
        "boxOpacity".into(),
        layout.get("boxOpacity").cloned().unwrap_or(json!(0.8)),
    );
    patch.insert("boxStyle".into(), json!("solid"));
    patch.insert("boxRadiusLinked".into(), json!(true));
    let radius = layout.get("borderRadius").cloned().unwrap_or(json!(8));
    for key in [
        "boxRadius",
        "boxRadiusTL",
        "boxRadiusTR",
        "boxRadiusBL",
        "boxRadiusBR",
    ] {
        patch.insert(key.into(), radius.clone());
    }
    patch.insert(
        "boxPaddingX".into(),
        layout
            .get("containerPaddingX")
            .cloned()
            .unwrap_or(json!(16)),
    );
    patch.insert(
        "boxPaddingY".into(),
        layout.get("containerPaddingY").cloned().unwrap_or(json!(8)),
    );
    patch.insert("backgroundColor".into(), json!("transparent"));
    patch.insert("background".into(), json!("transparent"));
    patch.insert("textDecoration".into(), json!("none"));
    let text_color = colors.get("text").cloned().unwrap_or(json!("#FFFFFF"));
    patch.insert(
        "activeColor".into(),
        behavior
            .get("activeWordColor")
            .or_else(|| colors.get("highlight"))
            .cloned()
            .unwrap_or_else(|| text_color.clone()),
    );
    patch.insert(
        "appearedColor".into(),
        colors.get("muted").cloned().unwrap_or(text_color),
    );
    patch.insert(
        "activeFillColor".into(),
        behavior
            .get("highlightBackground")
            .cloned()
            .unwrap_or(json!("transparent")),
    );
    patch.insert(
        "isKeywordColor".into(),
        colors
            .get("highlight")
            .cloned()
            .unwrap_or(json!("transparent")),
    );
    let blur = template["effects"]["blur"]
        .get("amount")
        .cloned()
        .unwrap_or(json!(0));
    if behavior.get("mode").and_then(Value::as_str) == Some("blurInactive") {
        patch.insert("blur".into(), json!(0));
        patch.insert("wordBlurAmount".into(), blur);
    } else {
        patch.insert("blur".into(), blur);
        patch.insert("wordBlurAmount".into(), Value::Null);
    }
    patch.insert(
        "backdropBlur".into(),
        template["effects"]
            .get("backdropBlur")
            .cloned()
            .unwrap_or(json!(0)),
    );
    patch.insert("boxShadow".into(), Value::Null);
    patch.insert("glow".into(), Value::Null);
    patch.insert("borderWidth".into(), json!(0));
    patch.insert("borderColor".into(), json!("transparent"));
    patch.insert(
        "letterSpacing".into(),
        typography
            .get("letterSpacing")
            .and_then(Value::as_f64)
            .filter(|n| *n != 0.0)
            .map_or(json!("normal"), |n| json!(format!("{n}px"))),
    );
    for key in [
        "wordColors",
        "wordWeights",
        "wordFontStyles",
        "wordFontFamilies",
        "wordDecorations",
        "wordSizes",
        "wordLetterSpacings",
        "wordWordSpacings",
        "wordTextTransforms",
        "wordTextAligns",
        "wordGradients",
        "wordShadows",
        "wordGlows",
        "wordStrokes",
        "wordOutlines",
        "wordBackgrounds",
        "wordXs",
        "wordYs",
        "wordRotations",
        "wordScales",
        "wordOpacities",
        "wordBoxes",
    ] {
        patch.insert(key.into(), json!({}));
    }
    let active = &template["wordBehavior"]["activeTypography"];
    if let Some(words) = words {
        for (index, word) in words.iter().enumerate() {
            if word["is_power"] != true && word["is_keyword"] != true {
                continue;
            }
            for (source, target) in [
                ("fontFamily", "wordFontFamilies"),
                ("fontWeight", "wordWeights"),
                ("fontStyle", "wordFontStyles"),
                ("fontSize", "wordSizes"),
                ("textTransform", "wordTextTransforms"),
                ("gradient", "wordGradients"),
            ] {
                if let Some(value) = active.get(source) {
                    let value = if source == "fontSize" {
                        json!((size * value.as_f64().unwrap_or(1.0)).round())
                    } else {
                        value.clone()
                    };
                    patch
                        .get_mut(target)?
                        .as_object_mut()?
                        .insert(index.to_string(), value);
                }
            }
        }
    }
    Some(patch)
}

fn text_preset_patch(index: usize) -> Option<Map<String, Value>> {
    let catalog: Value = serde_json::from_str(include_str!("../text_presets.json")).ok()?;
    let preset = catalog.as_array()?.get(index)?;
    let background = preset["backgroundColor"].as_str().unwrap_or("transparent");
    let radius = preset["borderRadius"].as_f64().unwrap_or(0.0);
    let width = preset["borderWidth"].as_f64().unwrap_or(0.0);
    let mut patch = json!({
        "color": preset["color"], "boxBackgroundEnabled": background != "transparent",
        "boxColor": background, "boxOpacity": 1, "boxStyle": "solid",
        "boxRadius": radius, "boxRadiusLinked": true, "boxRadiusTL": radius,
        "boxRadiusTR": radius, "boxRadiusBL": radius, "boxRadiusBR": radius,
        "backgroundColor": "transparent", "borderWidth": 0, "borderColor": "transparent",
        "boxBorderWidth": 0, "boxBorderColor": "transparent", "boxShadow2": null,
        "boxBlur": 0, "backdropBlur": 0,
        "wordBackgrounds": {}, "wordBoxes": {}, "wordShadows": {}, "wordGlows": {},
        "wordStrokes": {}, "wordOutlines": {}
    })
    .as_object()?
    .clone();
    if index != 0 {
        patch.insert("fontWeight".into(), json!("bold"));
    }
    let stroke = if width > 0.0 {
        json!({"enabled": true, "layers": [{"color": preset["borderColor"], "width": width, "opacity": 1}]})
    } else {
        json!({"enabled": false, "layers": []})
    };
    let shadow = if let Some(s) = preset.get("boxShadow") {
        let x = s["x"].as_f64().unwrap_or(0.0);
        let y = s["y"].as_f64().unwrap_or(0.0);
        let blur = s["blur"].as_f64().unwrap_or(0.0);
        json!({"enabled": true, "layers": [{"x": x / 8.0, "y": y / 8.0, "blur": blur / 8.0,
            "color": s["color"], "opacity": 1}]})
    } else {
        json!({"enabled": false, "layers": []})
    };
    patch.insert(
        "effects".into(),
        json!({"stroke": stroke, "shadow": shadow,
        "glow": {"enabled": false, "layers": []}, "outline": {"enabled": false, "layers": []}}),
    );
    Some(patch)
}

fn quick_style_patch(id: &str) -> Option<Map<String, Value>> {
    let patch = match id {
        "title" => json!({"color":"#ffffff","fontWeight":"700","textTransform":"uppercase"}),
        "heading" => json!({"color":"#ffffff","fontWeight":"700","textTransform":"none"}),
        "subtitle" => json!({"color":"#aaaaaa","fontWeight":"500","textTransform":"none"}),
        "body" => json!({"color":"#ffffff","fontWeight":"400","textTransform":"none"}),
        "impact" => json!({"color":"#ffffff","fontWeight":"900","textTransform":"uppercase"}),
        "elegant" => {
            json!({"color":"#d4af37","fontWeight":"300","fontStyle":"italic","textTransform":"none"})
        }
        "bold-white" => json!({"color":"#ffffff","fontWeight":"700","textTransform":"none"}),
        "uppercase" => json!({"fontWeight":"700","textTransform":"uppercase"}),
        "glow-border" | "red-border" => {
            let color = if id == "glow-border" {
                "#00ffff"
            } else {
                "#ff3333"
            };
            let width = if id == "glow-border" { 2 } else { 4 };
            json!({"color": if id == "glow-border" { color } else { "#ffffff" },
                "effects":{"stroke":{"enabled":true,"layers":[{"color":color,"width":width,"opacity":1}]},
                    "shadow":{"enabled":false,"layers":[]},"glow":{"enabled":false,"layers":[]},
                    "outline":{"enabled":false,"layers":[]}}})
        }
        "yellow-highlight" => json!({"color":"#000000","fontWeight":"700",
            "boxBackgroundEnabled":true,"boxColor":"#ffde00","boxOpacity":1,"boxStyle":"solid",
            "boxRadiusLinked":true,"backgroundColor":"transparent",
            "effects":{"stroke":{"enabled":false,"layers":[]},"shadow":{"enabled":false,"layers":[]},
                "glow":{"enabled":false,"layers":[]},"outline":{"enabled":false,"layers":[]}}}),
        _ => return None,
    };
    patch.as_object().cloned()
}

fn words_match(
    details: &Value,
    expected_text: &str,
    expected_words: &[String],
    indices: &[usize],
) -> bool {
    if details.get("text").and_then(Value::as_str) != Some(expected_text) || indices.is_empty() {
        return false;
    }
    let Some(words) = details.get("words").and_then(Value::as_array) else {
        return false;
    };
    words.len() == expected_words.len()
        && words
            .iter()
            .zip(expected_words)
            .all(|(w, expected)| w.get("word").and_then(Value::as_str) == Some(expected.as_str()))
        && indices.iter().all(|&index| index < words.len())
}

/// Returns false on invalid input, stale targets, unknown IDs or unchanged
/// state. All changes are staged before writing the clip.
pub fn edit_text(project: &mut Project, clip_id: &str, edit: TextEdit) -> bool {
    edit_text_checked(project, clip_id, edit).unwrap_or(false)
}

/// Distinguishes invalid edits from valid edits that already match the clip.
pub fn edit_text_checked(project: &mut Project, clip_id: &str, edit: TextEdit) -> Result<bool, ()> {
    let Some(clip) = project.clips.get(clip_id) else {
        return Err(());
    };
    if !matches!(clip.clip_type, ClipType::Text | ClipType::Caption) {
        return Err(());
    }
    let Some(mut details) = clip.details.as_object().cloned() else {
        return Err(());
    };
    let mut transform = clip.transform.clone();
    match edit {
        TextEdit::FontFace { face_id } => {
            let Some(next) = crate::text::set_font_details(clip, &face_id) else {
                return Err(());
            };
            let Some(object) = next.as_object() else {
                return Err(());
            };
            details = object.clone();
        }
        TextEdit::Animation { animation_id } => {
            let patch = match animation_id {
                Some(id) => match crate::text::text_animation_details(&id) {
                    Some(patch) => patch,
                    None => return Err(()),
                },
                None => crate::text::clear_text_animation_details(),
            };
            let Some(object) = patch.as_object() else {
                return Err(());
            };
            for (key, value) in object {
                details.insert(key.clone(), value.clone());
            }
        }
        TextEdit::CaptionTemplate { template_id } => {
            if clip.clip_type != ClipType::Caption
                || crate::caption_templates::template_by_id(&template_id).is_none()
            {
                return Err(());
            }
            let words = clip.details.get("words").and_then(Value::as_array);
            let Some(patch) = caption_template_patch(&template_id, words) else {
                return Err(());
            };
            for (key, value) in &patch {
                // A style preset never replaces authored text or word timing.
                if key != "text" && key != "words" {
                    details.insert(key.clone(), value.clone());
                }
            }
            resolve_font(&mut details);
        }
        TextEdit::TextPreset { preset_index } => {
            if clip.clip_type != ClipType::Text {
                return Err(());
            }
            let Some(patch) = text_preset_patch(preset_index) else {
                return Err(());
            };
            for (key, value) in patch {
                details.insert(key, value);
            }
            resolve_font(&mut details);
        }
        TextEdit::QuickStyle { preset_id } => {
            if clip.clip_type != ClipType::Text {
                return Err(());
            }
            let Some(patch) = quick_style_patch(&preset_id) else {
                return Err(());
            };
            for (key, value) in patch {
                details.insert(key, value);
            }
            if preset_id == "yellow-highlight"
                && !details.get("boxRadius").is_some_and(Value::is_number)
            {
                details.insert("boxRadius".into(), json!(8));
            }
            resolve_font(&mut details);
        }
        TextEdit::Properties { patch, target } => {
            if let Some(target) = &target {
                if !words_match(
                    &clip.details,
                    &target.expected_text,
                    &target.expected_words,
                    &target.indices,
                ) {
                    return Err(());
                }
            }
            let Some(patch) = patch.as_object() else {
                return Err(());
            };
            let indices = target.as_ref().map(|t| t.indices.as_slice());
            for (key, value) in patch {
                if key == "effects" {
                    if !apply_effects(&mut details, value, indices) {
                        return Err(());
                    }
                    continue;
                }
                if indices.is_none()
                    && matches!(
                        key.as_str(),
                        "animations"
                            | "animDurationMs"
                            | "perWordStaggerMs"
                            | "impactIntensity"
                            | "motionVariability"
                            | "animatedWordIndices"
                    )
                {
                    if !apply_animation_property(&mut details, key, value) {
                        return Err(());
                    }
                    continue;
                }
                let field_key = match key.as_str() {
                    "transform.x" => "wordX",
                    "transform.y" => "wordY",
                    "transform.rotate" => "wordRotation",
                    "transform.scaleX" => "wordScale",
                    _ => key,
                };
                let Ok(field) = serde_json::from_value::<Field>(json!(field_key)) else {
                    return Err(());
                };
                if field == Field::Opacity && indices.is_none() {
                    if !valid_value(field, value) {
                        return Err(());
                    }
                    transform.opacity = value.as_f64().unwrap();
                    continue;
                }
                if !apply_property(&mut details, field, value.clone(), indices) {
                    return Err(());
                }
            }
            if indices.is_none()
                && ["fontFamily", "fontWeight", "fontStyle"]
                    .iter()
                    .any(|key| patch.contains_key(*key))
            {
                resolve_font(&mut details);
            }
        }
        TextEdit::Style { field, value } => {
            if field == Field::Opacity {
                if !valid_value(field, &value) {
                    return Err(());
                }
                transform.opacity = value.as_f64().unwrap();
            } else {
                let Some(key) = global_key(field) else {
                    return Err(());
                };
                if !valid_value(field, &value) {
                    return Err(());
                }
                details.insert(key.into(), stored_value(field, value.clone()));
                if field == Field::BoxRadius
                    && details.get("boxRadiusLinked").and_then(Value::as_bool) != Some(false)
                {
                    for corner in ["boxRadiusTL", "boxRadiusTR", "boxRadiusBL", "boxRadiusBR"] {
                        details.insert(corner.into(), value.clone());
                    }
                }
            }
        }
        TextEdit::WordStyle {
            expected_text,
            expected_words,
            indices,
            field,
            value,
        } => {
            if !words_match(&clip.details, &expected_text, &expected_words, &indices)
                || !valid_value(field, &value)
            {
                return Err(());
            }
            let Some(key) = word_key(field) else {
                return Err(());
            };
            let mut map = match details.get(key) {
                None | Some(Value::Null) => Map::new(),
                Some(Value::Object(map)) => map.clone(),
                _ => return Err(()),
            };
            for index in indices {
                let index = index.to_string();
                if key == "wordBackgrounds" {
                    let Some(field_key) = global_key(field) else {
                        return Err(());
                    };
                    let mut entry = match map.get(&index) {
                        None | Some(Value::Null) => Map::new(),
                        Some(Value::Object(o)) => o.clone(),
                        _ => return Err(()),
                    };
                    entry.insert(field_key.into(), value.clone());
                    map.insert(index, Value::Object(entry));
                } else {
                    map.insert(index, value.clone());
                }
            }
            details.insert(key.into(), Value::Object(map));
        }
        TextEdit::WordRole {
            expected_text,
            expected_words,
            indices,
            role,
            enabled,
        } => {
            if clip.clip_type != ClipType::Caption
                || !words_match(&clip.details, &expected_text, &expected_words, &indices)
            {
                return Err(());
            }
            let key = match role {
                TextWordRole::Power => "is_power",
                TextWordRole::Keyword => "is_keyword",
            };
            let Some(words) = details.get_mut("words").and_then(Value::as_array_mut) else {
                return Err(());
            };
            for index in indices {
                let Some(word) = words[index].as_object_mut() else {
                    return Err(());
                };
                word.insert(key.into(), json!(enabled));
            }
        }
        TextEdit::Layout { patch } => {
            if clip.clip_type != ClipType::Caption {
                return Err(());
            }
            let Some(patch) = patch.as_object() else {
                return Err(());
            };
            if patch.is_empty()
                || patch.iter().any(|(key, value)| match key.as_str() {
                    "layoutMode" => !matches!(value.as_str(), Some("straight" | "break")),
                    "breakMode" => !matches!(value.as_str(), Some("centre" | "splash")),
                    "isolatePower" | "balance" => !value.is_boolean(),
                    "breakRowScale" => !value
                        .as_f64()
                        .is_some_and(|v| v.is_finite() && v > 0.0 && v <= 1.0),
                    _ => true,
                })
            {
                return Err(());
            }
            let mut behavior = match details.get("wordBehavior") {
                None | Some(Value::Null) => Map::new(),
                Some(Value::Object(o)) => o.clone(),
                _ => return Err(()),
            };
            for (key, value) in patch {
                behavior.insert(key.clone(), value.clone());
            }
            if let Some(mode) = patch.get("layoutMode") {
                behavior.insert("mode".into(), mode.clone());
            }
            details.insert("wordBehavior".into(), Value::Object(behavior));
        }
        TextEdit::UniformScale { percent } => {
            if !percent.is_finite() || percent <= 0.0 {
                return Err(());
            }
            let scale = percent / 100.0;
            let clip = project.clips.get_mut(clip_id).unwrap();
            if clip.transform.scale_x == scale && clip.transform.scale_y == scale {
                return Ok(false);
            }
            clip.transform.scale_x = scale;
            clip.transform.scale_y = scale;
            return Ok(true);
        }
    }
    let next = Value::Object(details);
    if next == clip.details && transform == clip.transform {
        return Ok(false);
    }
    let clip = project.clips.get_mut(clip_id).unwrap();
    clip.details = next;
    clip.transform = transform;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::TextWordTarget;
    use crate::model::create_empty_project;

    fn project(caption: bool) -> Project {
        let mut project = create_empty_project("semantic text");
        let mut clip = crate::reducer::text::make_text_clip("t", 0.0, true);
        clip.id = "c".into();
        clip.clip_type = if caption {
            ClipType::Caption
        } else {
            ClipType::Text
        };
        clip.details = json!({"text": "one two", "words": [
            {"word":"one","start":0,"end":500,"is_power":true},
            {"word":"two","start":500,"end":1000}
        ], "effects": {"glow":{"enabled":true,"layers":[]}}, "wordColors":{"0":"red"}});
        project.clips.insert("c".into(), clip);
        project
    }

    fn properties(patch: Value, target: Option<TextWordTarget>) -> TextEdit {
        TextEdit::Properties { patch, target }
    }

    fn target() -> TextWordTarget {
        TextWordTarget {
            expected_text: "one two".into(),
            expected_words: vec!["one".into(), "two".into()],
            indices: vec![1],
        }
    }

    #[test]
    fn word_edits_merge_current_state_and_reject_stale_targets_atomically() {
        let mut p = project(true);
        assert!(edit_text(
            &mut p,
            "c",
            properties(json!({"color":"blue", "boxRadiusTL":4}), Some(target()))
        ));
        assert_eq!(
            p.clips["c"].details["wordColors"],
            json!({"0":"red","1":"blue"})
        );
        assert_eq!(
            p.clips["c"].details["wordBackgrounds"]["1"]["boxRadiusTL"],
            4
        );
        let before = p.clone();
        let mut stale = target();
        stale.expected_words[1] = "three".into();
        assert!(!edit_text(
            &mut p,
            "c",
            properties(json!({"color":"green"}), Some(stale))
        ));
        assert_eq!(p, before);
        assert!(!edit_text(
            &mut p,
            "c",
            properties(json!({"color":"green","unknown":2}), None)
        ));
        assert_eq!(p, before);
    }

    #[test]
    fn effect_and_layout_updates_preserve_siblings_and_timing() {
        let mut p = project(true);
        p.clips.get_mut("c").unwrap().details["effects"]["shadow"] =
            json!({"enabled":false,"layers":[],"legacyMetadata":"retain"});
        assert!(edit_text(
            &mut p,
            "c",
            properties(
                json!({"effects":{"shadow":{"enabled":true,"layers":[{"x":2}]}}}),
                None
            )
        ));
        assert_eq!(p.clips["c"].details["effects"]["glow"]["enabled"], true);
        assert_eq!(
            p.clips["c"].details["effects"]["shadow"]["legacyMetadata"],
            "retain"
        );
        assert!(edit_text(
            &mut p,
            "c",
            properties(
                json!({"effects":{"shadow":{"enabled":false,"layers":[{"x":2}]}}}),
                Some(target())
            )
        ));
        assert_eq!(
            p.clips["c"].details["wordShadows"]["1"][0]["enabled"],
            false
        );
        assert!(edit_text(
            &mut p,
            "c",
            TextEdit::Layout {
                patch: json!({"layoutMode":"break","balance":false})
            }
        ));
        assert_eq!(p.clips["c"].details["wordBehavior"]["mode"], "break");
        assert!(edit_text(
            &mut p,
            "c",
            TextEdit::WordRole {
                expected_text: "one two".into(),
                expected_words: vec!["one".into(), "two".into()],
                indices: vec![1],
                role: TextWordRole::Keyword,
                enabled: true
            }
        ));
        assert_eq!(p.clips["c"].details["words"][1]["start"], 500);
        assert_eq!(p.clips["c"].details["words"][1]["is_keyword"], true);
    }

    #[test]
    fn quick_styles_apply_the_displayed_typography_and_treatments() {
        let mut p = project(false);
        assert!(edit_text(&mut p, "c", TextEdit::QuickStyle { preset_id: "elegant".into() }));
        let details = &p.clips["c"].details;
        assert_eq!(details["fontStyle"], "italic");
        assert_eq!(details["fontWeight"], "300");
        assert_eq!(details["color"], "#d4af37");
        for (id, color, width) in [("glow-border", "#00ffff", 2), ("red-border", "#ff3333", 4)] {
            assert!(edit_text(&mut p, "c", TextEdit::QuickStyle { preset_id: id.into() }));
            let stroke = &p.clips["c"].details["effects"]["stroke"]["layers"][0];
            assert_eq!(stroke["color"], color);
            assert_eq!(stroke["width"], width);
        }
    }

    #[test]
    fn catalog_presets_keep_authored_words_and_clear_overrides() {
        let mut p = project(true);
        let words = p.clips["c"].details["words"].clone();
        assert!(edit_text(
            &mut p,
            "c",
            TextEdit::CaptionTemplate {
                template_id: crate::caption_templates::default_template_id().into()
            }
        ));
        assert_eq!(p.clips["c"].details["words"], words);
        assert_eq!(p.clips["c"].details["wordColors"], json!({}));
        assert!(p.clips["c"].details["animations"].is_object());
        assert!(!edit_text(
            &mut p,
            "c",
            TextEdit::TextPreset { preset_index: 1 }
        ));
        let mut p = project(false);
        assert!(edit_text(
            &mut p,
            "c",
            TextEdit::TextPreset { preset_index: 7 }
        ));
        assert_eq!(p.clips["c"].details["effects"]["shadow"]["enabled"], true);
        assert!(!edit_text(
            &mut p,
            "c",
            TextEdit::TextPreset {
                preset_index: usize::MAX
            }
        ));
    }

    #[test]
    fn wire_format_and_scale_are_native() {
        let command: crate::commands::EditorCommand = serde_json::from_value(json!({
            "type":"EDIT_TEXT","payload":{"clipId":"c","edit":{"kind":"properties",
                "patch":{"boxRadiusTL":8},"target":null}}
        }))
        .unwrap();
        assert_eq!(serde_json::to_value(command).unwrap()["type"], "EDIT_TEXT");
        let mut p = project(false);
        assert!(edit_text(
            &mut p,
            "c",
            TextEdit::UniformScale { percent: 125.0 }
        ));
        assert_eq!(p.clips["c"].transform.scale_x, 1.25);
        assert_eq!(p.clips["c"].transform.scale_y, 1.25);
        assert!(!edit_text(
            &mut p,
            "c",
            TextEdit::UniformScale { percent: f64::NAN }
        ));
    }

    #[test]
    fn every_caption_catalog_entry_preserves_word_identity() {
        for template in crate::caption_templates::all_templates() {
            let mut p = project(true);
            let before = p.clips["c"].details["words"].clone();
            let id = template["id"].as_str().unwrap().to_owned();
            assert!(
                edit_text(
                    &mut p,
                    "c",
                    TextEdit::CaptionTemplate {
                        template_id: id.clone()
                    }
                ),
                "{id}"
            );
            let details = &p.clips["c"].details;
            assert_eq!(details["words"], before, "{id}");
            assert_eq!(details["appliedTemplateId"], id, "{id}");
            assert!(details["effects"]["stroke"]["layers"].is_array(), "{id}");
            assert!(details["animations"].is_object(), "{id}");
        }
    }

    #[test]
    fn opacity_updates_transform_and_invalid_patch_is_atomic() {
        let mut p = project(false);
        assert!(edit_text(
            &mut p,
            "c",
            properties(json!({"opacity":0.4,"color":"blue"}), None)
        ));
        assert_eq!(p.clips["c"].transform.opacity, 0.4);
        assert!(p.clips["c"].details.get("opacity").is_none());
        let before = p.clone();
        assert!(!edit_text(
            &mut p,
            "c",
            properties(json!({"opacity":0.2,"fontSize":-1}), None)
        ));
        assert_eq!(p, before);
    }

    #[test]
    fn caption_catalog_matches_frozen_panel_reference() {
        fn equivalent(a: &Value, b: &Value) -> bool {
            match (a, b) {
                (Value::Number(_), Value::Number(_)) => {
                    (a.as_f64().unwrap() - b.as_f64().unwrap()).abs() < 1e-8
                }
                (Value::Array(a), Value::Array(b)) => {
                    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| equivalent(a, b))
                }
                (Value::Object(a), Value::Object(b)) => {
                    a.len() == b.len()
                        && a.iter()
                            .all(|(k, v)| b.get(k).is_some_and(|w| equivalent(v, w)))
                }
                _ => a == b,
            }
        }
        let reference: Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/caption_template_reference.json"
        ))
        .unwrap();
        let words = vec![
            json!({"word":"one","start":0,"end":500,"is_power":true}),
            json!({"word":"two","start":500,"end":1000}),
        ];
        let mut differences = Vec::new();
        for entry in reference.as_array().unwrap() {
            let id = entry["id"].as_str().unwrap();
            let patch = caption_template_patch(id, Some(&words)).unwrap();
            for (key, expected) in entry["expected"].as_object().unwrap() {
                if !patch
                    .get(key)
                    .is_some_and(|actual| equivalent(actual, expected))
                {
                    differences.push(format!("{id}: {key}"));
                }
            }
        }
        assert!(differences.is_empty(), "{}", differences.join(", "));
    }
}
