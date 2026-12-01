use rscode::editor::token_theme::TokenTheme;
use serde_json::{json, Value};
#[test]
fn original_theme_specific_customizations() {
    let data: Value = serde_json::from_str(include_str!("fixtures/preferences.json")).unwrap();
    for c in data["tokenColors"].as_array().unwrap() {
        let base = json!({"editor.tokenColorCustomizations":c["u"]});
        let local = json!({"editor.tokenColorCustomizations":c["w"]});
        assert_eq!(
            json!(rscode::editor::theme_customizations::token_rules(
                &base,
                &local,
                c["name"].as_str().unwrap()
            )),
            c["rules"]
        );
    }
}
#[test]
fn original_textmate_scope_matches() {
    let fixture: Value = serde_json::from_str(include_str!("fixtures/token-fonts.json")).unwrap();
    for c in fixture["matches"].as_array().unwrap() {
        let theme = TokenTheme::parse(c["rules"].as_array().unwrap());
        let stack: Vec<String> = serde_json::from_value(c["stack"].clone()).unwrap();
        let style = theme.matched(&stack);
        let actual = style
            .map(|v| {
                json!([
                    v.flags,
                    v.foreground,
                    v.background,
                    v.family.as_deref(),
                    v.size,
                    v.height
                ])
            })
            .unwrap_or(Value::Null);
        assert_eq!(actual, c["out"], "{stack:?}");
    }
}
