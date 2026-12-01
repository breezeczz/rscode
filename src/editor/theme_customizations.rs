// Code - OSS ColorThemeData.addCustomTokenColors and getThemeSpecificColors.
use serde_json::{json, Map, Value};
fn truth(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::String(s) => !s.is_empty(),
        Value::Number(n) => n.as_f64() != Some(0.),
        _ => true,
    }
}
fn scope_match(name: &str, s: &str) -> bool {
    let first = s.strip_prefix('*');
    let last = s.strip_suffix('*');
    name == s
        || (first.is_some()
            && last.is_some()
            && name.contains(first.unwrap().strip_suffix('*').unwrap_or("")))
        || last.is_some_and(|p| name.starts_with(p))
        || first.is_some_and(|p| name.ends_with(p))
}
fn rules(layer: &Map<String, Value>, out: &mut Vec<Value>) {
    let groups: &[(&str, &[&str])] = &[
        ("comments", &["comment", "punctuation.definition.comment"]),
        ("strings", &["string", "meta.embedded.assembly"]),
        (
            "keywords",
            &[
                "keyword - keyword.operator",
                "keyword.control",
                "storage",
                "storage.type",
            ],
        ),
        ("numbers", &["constant.numeric"]),
        (
            "types",
            &[
                "entity.name.type",
                "entity.name.class",
                "support.type",
                "support.class",
            ],
        ),
        ("functions", &["entity.name.function", "support.function"]),
        ("variables", &["variable", "entity.name.variable"]),
    ];
    for &(key, scopes) in groups {
        if let Some(value) = layer.get(key) {
            let style = if value.is_string() {
                json!({"foreground":value})
            } else {
                value.clone()
            };
            if style.is_object() {
                for scope in scopes {
                    out.push(json!({"scope":scope,"settings":style}));
                }
            }
        }
    }
    if let Some(list) = layer.get("textMateRules").and_then(Value::as_array) {
        out.extend(
            list.iter()
                .filter(|v| v["scope"].is_string() || v["scope"].is_array())
                .cloned(),
        );
    }
}
pub fn token_rules(user: &Value, workspace: &Value, name: &str) -> Vec<Value> {
    fn merge(dst: &mut Map<String, Value>, src: &Map<String, Value>) {
        for (k, v) in src {
            if let (Some(existing), Some(new)) =
                (dst.get_mut(k).and_then(Value::as_object_mut), v.as_object())
            {
                merge(existing, new);
            } else {
                dst.insert(k.clone(), v.clone());
            }
        }
    }
    let mut merged = Map::new();
    for source in [user, workspace] {
        if let Some(v) = source["editor.tokenColorCustomizations"].as_object() {
            merge(&mut merged, v);
        }
    }
    let mut out = vec![];
    rules(&merged, &mut out);
    let mut specific = Map::new();
    for (k, v) in &merged {
        if !k.starts_with('[') || !k.ends_with(']') {
            continue;
        }
        let mut remaining = k.as_str();
        while let Some((_, tail)) = remaining.split_once('[') {
            let Some((id, rest)) = tail.split_once(']') else {
                break;
            };
            remaining = rest;
            if id.is_empty() || !scope_match(name, id) {
                continue;
            }
            if let Some(v) = v.as_object() {
                for (k, v) in v {
                    if let (Some(old), Some(new)) = (
                        specific.get_mut(k).and_then(Value::as_array_mut),
                        v.as_array(),
                    ) {
                        old.extend(new.clone());
                    } else {
                        if truth(v) {
                            specific.insert(k.clone(), v.clone());
                        }
                    }
                }
            }
        }
    }
    rules(&specific, &mut out);
    out
}
