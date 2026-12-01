use rscode::editor::{
    format::{json, json_edits},
    search::{replacement, SearchOptions},
};
use serde::Deserialize;
#[derive(Deserialize)]
struct Replacement {
    pattern: String,
    groups: Vec<String>,
    preserve: bool,
    result: String,
}
#[test]
fn replace_pattern_matches_the_upstream_provider() {
    let cases: Vec<Replacement> =
        serde_json::from_str(include_str!("fixtures/replace.json")).unwrap();
    for c in cases {
        let opts = SearchOptions {
            regex: true,
            preserve: c.preserve,
            ..Default::default()
        };
        assert_eq!(
            replacement(&c.pattern, &c.groups, &opts),
            c.result,
            "{:?} {:?}",
            c.pattern,
            c.groups
        );
    }
}
#[derive(Deserialize)]
struct JsonCase {
    text: String,
    edits: Vec<(usize, usize, String)>,
    result: String,
}
#[test]
fn json_edits_match_pinned_language_service() {
    let cases: Vec<JsonCase> = serde_json::from_str(include_str!("fixtures/json.json")).unwrap();
    for c in cases {
        let eol = if c.text.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let actual: Vec<_> = json_edits(&c.text, eol)
            .unwrap()
            .into_iter()
            .map(|e| {
                (
                    e.range.start,
                    e.range.end,
                    String::from_utf16_lossy(&e.text),
                )
            })
            .collect();
        assert_eq!(actual, c.edits, "{}", c.text);
        assert_eq!(json(&c.text, eol).unwrap(), c.result);
    }
}
