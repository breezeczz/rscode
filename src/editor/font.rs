// Editor typography from fontInfo.ts, editorOptions.ts, and model decoration font options.
use serde_json::Value;
use std::{
    hash::{Hash, Hasher},
    sync::Arc,
};
#[derive(Clone, Debug, PartialEq)]
pub struct BaseFont {
    pub family: Arc<str>,
    pub weight: u16,
    pub size: f32,
    pub features: Arc<str>,
    pub variations: Arc<str>,
    pub spacing: f32,
}
impl Default for BaseFont {
    fn default() -> Self {
        Self {
            family: Arc::from("Consolas, 'Courier New', monospace"),
            weight: 400,
            size: 14.,
            features: Arc::from(FEATURES_OFF),
            variations: Arc::from("normal"),
            spacing: 0.,
        }
    }
}
// Font sizes in these keys have been validated as finite positive values.
impl Eq for BaseFont {}
impl Hash for BaseFont {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.family.hash(state);
        self.weight.hash(state);
        self.size.to_bits().hash(state);
        self.features.hash(state);
        self.variations.hash(state);
        self.spacing.to_bits().hash(state);
    }
}
pub const FEATURES_OFF: &str = r#""liga" off, "calt" off"#;
const FEATURES_ON: &str = r#""liga" on, "calt" on"#;
fn validated(value: &Value, on: &str, off: &str) -> Arc<str> {
    Arc::from(match value {
        Value::String(s) if s == "true" => on,
        Value::String(s) if s == "false" || s.is_empty() => off,
        Value::String(s) => s,
        Value::Bool(false) | Value::Null => off,
        Value::Number(n) if n.as_f64() == Some(0.) => off,
        _ => on,
    })
}
impl BaseFont {
    pub fn apply(&mut self, values: &Value) {
        if let Some(s) = values["editor.fontFamily"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
        {
            self.family = Arc::from(s);
        }
        if let Some(n) = number(&values["editor.fontSize"]) {
            self.size = n.clamp(6., 100.) as f32;
        }
        let numeric_weight = values
            .get("editor.fontWeight")
            .and_then(|v| {
                v.as_f64().or_else(|| {
                    let s = v.as_str()?.trim_start();
                    let sign = usize::from(s.starts_with(['+', '-']));
                    let n = s[sign..].bytes().take_while(u8::is_ascii_digit).count();
                    s[..sign + n].parse::<f64>().ok()
                })
            })
            .map(|n| n.clamp(1., 1000.) as u16);
        if let Some(v) = values.get("editor.fontWeight") {
            self.weight = if v == "bold" {
                700
            } else {
                numeric_weight.unwrap_or(400)
            };
        }
        if let Some(v) = values.get("editor.fontLigatures") {
            self.features = validated(v, FEATURES_ON, FEATURES_OFF);
        }
        if let Some(v) = values.get("editor.fontVariations") {
            self.variations = validated(v, "translate", "normal");
            if &*self.variations == "translate" {
                if numeric_weight.is_none() {
                    self.variations = Arc::from("normal");
                } else {
                    self.variations = Arc::from(format!("'wght' {}", self.weight));
                    self.weight = 400;
                }
            }
        }
        if let Some(n) = number(&values["editor.letterSpacing"]) {
            self.spacing = if n == 0. {
                0.
            } else {
                n.clamp(-5., 20.) as f32
            };
        }
    }
}
/// The browser validates the raw CSS strings during measurement. DirectWrite receives the
/// equivalent tag values. Reject the whole declaration when any comma-separated item is invalid.
fn setting_tags<T>(
    css: &str,
    mut value: impl FnMut(&mut cssparser::Parser<'_>) -> Option<T>,
) -> Vec<(u32, T)> {
    if css == "normal" {
        return vec![];
    }
    let mut parser = cssparser::Parser::new(css);
    let parsed = parser
        .parse_comma_separated(|p| {
            let tag = p.expect_string()?.as_bytes().try_into().ok();
            let Some(bytes): Option<[u8; 4]> = tag else {
                return Err(p.new_error_for_next_token::<()>());
            };
            if !bytes.iter().all(|b| (32..=126).contains(b)) {
                return Err(p.new_error_for_next_token::<()>());
            }
            let Some(v) = value(p) else {
                return Err(p.new_error_for_next_token::<()>());
            };
            Ok((u32::from_le_bytes(bytes), v))
        })
        .unwrap_or_default();
    let mut tags: Vec<(u32, T)> = vec![];
    for (tag, value) in parsed {
        if let Some((_, old)) = tags.iter_mut().find(|(key, _)| *key == tag) {
            *old = value;
        } else {
            tags.push((tag, value));
        }
    }
    tags
}
pub fn feature_tags(css: &str) -> Vec<(u32, u32)> {
    setting_tags(css, |p| {
        if p.is_exhausted() || p.try_parse(|p| p.expect_ident_matching("on")).is_ok() {
            Some(1)
        } else if p.try_parse(|p| p.expect_ident_matching("off")).is_ok() {
            Some(0)
        } else {
            u32::try_from(p.expect_integer().ok()?).ok()
        }
    })
}
pub fn axis_tags(css: &str) -> Vec<(u32, f32)> {
    setting_tags(css, |p| p.expect_number().ok())
}
pub fn number(v: &Value) -> Option<f64> {
    if let Some(n) = v.as_f64() {
        return Some(n);
    }
    let s = v.as_str()?.trim_start();
    let sign = usize::from(s.starts_with(['-', '+']));
    if s[sign..].starts_with("Infinity") {
        return Some(if s.starts_with('-') {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        });
    }
    let bytes = s.as_bytes();
    let mut end = sign;
    while bytes.get(end).is_some_and(u8::is_ascii_digit) {
        end += 1;
    }
    if bytes.get(end) == Some(&b'.') {
        end += 1;
        while bytes.get(end).is_some_and(u8::is_ascii_digit) {
            end += 1;
        }
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let mut exponent = end + 1;
        if matches!(bytes.get(exponent), Some(b'+' | b'-')) {
            exponent += 1;
        }
        let first = exponent;
        while bytes.get(exponent).is_some_and(u8::is_ascii_digit) {
            exponent += 1;
        }
        if exponent > first {
            end = exponent;
        }
    }
    s[..end].parse().ok()
}
pub fn font_weight(v: &Value, parent: u16) -> Option<u16> {
    match v.as_str() {
        Some("normal") => Some(400),
        Some("bold") => Some(700),
        Some("lighter") => Some(if parent < 600 {
            100
        } else if parent < 800 {
            400
        } else {
            700
        }),
        Some("bolder") => Some(if parent < 400 {
            400
        } else if parent < 600 {
            700
        } else {
            900
        }),
        _ => number(v).map(|n| n.clamp(1., 1000.) as u16),
    }
}
pub fn css_size(v: &Value, base: f32) -> Option<f32> {
    let s = v.as_str()?.trim();
    let (value, factor) = if let Some(n) = s.strip_suffix("rem") {
        (n, 16.)
    } else if let Some(n) = s.strip_suffix("em") {
        (n, base)
    } else if let Some(n) = s.strip_suffix('%') {
        (n, base / 100.)
    } else if let Some(n) = s.strip_suffix("pt") {
        (n, 96. / 72.)
    } else if let Some(n) = s.strip_suffix("px") {
        (n, 1.)
    } else if s == "0" {
        (s, 1.)
    } else {
        return None;
    };
    let result = value.trim().parse::<f32>().ok()? * factor;
    (result.is_finite() && result > 0.).then_some(result)
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    pub half: f32,
    pub full: f32,
    pub digit: f32,
    pub space: f32,
    pub monospace: bool,
}
impl Default for Metrics {
    fn default() -> Self {
        Self {
            half: 7.7,
            full: 15.4,
            digit: 7.7,
            space: 7.7,
            monospace: true,
        }
    }
}
