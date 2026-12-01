use rscode::editor::{
    folding::{
        model::FoldingModel,
        regions::{FoldRange, FoldingRegions},
        FoldingState, Provider,
    },
    model::{Edit, TextModel},
    piece_tree::PieceTree,
    view_settings::ViewSettings,
};
use serde_json::{json, Value};
fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/folding-state.json")).unwrap()
}
fn strings(v: &Value) -> Vec<String> {
    serde_json::from_value(v.clone()).unwrap()
}
fn regions(v: &Value) -> FoldingRegions {
    let rr: Vec<FoldRange> = serde_json::from_value(v.clone()).unwrap();
    FoldingRegions::from_ranges(&rr).unwrap()
}
#[test]
fn upstream_provider_delay_and_cancellation() {
    use rscode::editor::folding::debounce::FoldingDebounce;
    use std::{cell::Cell, time::Duration};
    let mut timing = FoldingDebounce::default();
    for step in fixture()["delays"].as_array().unwrap() {
        let id = step["id"].as_u64().unwrap();
        let syntax = step["syntax"].as_bool().unwrap();
        if let Some(ms) = step["elapsed"].as_f64() {
            timing.update(id, syntax, Duration::from_secs_f64(ms / 1000.));
        }
        let actual = timing.delay(id, syntax).as_secs_f64() * 1000.;
        assert!(
            (actual - step["delay"].as_f64().unwrap()).abs() < 0.00001,
            "{step}, {actual}"
        );
    }
    let b = PieceTree::new(&"{\n    object\n}\n".repeat(400));
    for provider in [Provider::Syntax, Provider::IndentWithMarkers] {
        let checked = Cell::new(0);
        assert!(provider
            .compute_while(&b, 10, || {
                checked.set(checked.get() + 1);
                checked.get() < 8
            })
            .is_none());
        assert_eq!(checked.get(), 8);
    }
}
#[test]
fn upstream_folding_controller_options_and_range_limits() {
    let data = fixture();
    for c in data["settings"].as_array().unwrap() {
        let mut settings = json!({});
        for (k, v) in c["input"].as_object().unwrap() {
            settings[format!("editor.{k}")] = v.clone();
        }
        let view = ViewSettings::read(&Value::Null, &settings, "json");
        let f = view.folding;
        let strategy = if f.indentation_only {
            "indentation"
        } else {
            "auto"
        };
        assert_eq!(
            json!([
                f.enabled,
                strategy,
                f.maximum_regions,
                f.fold_imports,
                f.unfold_after_line
            ]),
            c["out"]
        );
        assert_eq!(view.layout(8., 8., 19.).folding_controls, f.enabled);
    }
    for c in data["limits"].as_array().unwrap() {
        let text = PieceTree::new(&strings(&c["lines"]).join("\n"));
        let p = Provider::for_extension(c["ext"].as_str().unwrap(), true);
        let rr = p.compute(&text, c["limit"].as_u64().unwrap() as usize);
        assert_eq!(json!(rr.ranges().collect::<Vec<_>>()), c["ranges"]);
    }
}
#[test]
fn upstream_live_folding_mementos_and_restoration() {
    for c in fixture()["sequences"].as_array().unwrap() {
        let mut text = TextModel::new(&strings(&c["lines"]).join(c["eol"].as_str().unwrap()));
        let mut folds = FoldingModel::default();
        let mut imports = false;
        let provider = if c["provider"] == "syntax" {
            Provider::Syntax
        } else {
            Provider::Indent
        };
        for step in c["steps"].as_array().unwrap() {
            let a = &step["args"];
            match a[0].as_str().unwrap() {
                "post" => {
                    folds = FoldingModel::new(regions(&a[1]));
                    assert_eq!(
                        json!(folds.memento(&text.buffer)),
                        step["state"]
                            .get("collapsedRegions")
                            .cloned()
                            .unwrap_or(json!([]))
                    );
                    folds.track(&text.buffer);
                }
                "adjust" => {
                    let before: Vec<[usize; 2]> = serde_json::from_value(a[1].clone()).unwrap();
                    let mut cursors: Vec<_> = before
                        .into_iter()
                        .map(|[anchor, active]| rscode::editor::model::Cursor { anchor, active })
                        .collect();
                    folds.hidden.adjust(&text.buffer, &mut cursors);
                    assert_eq!(
                        json!(cursors
                            .iter()
                            .map(|c| [c.anchor, c.active])
                            .collect::<Vec<_>>()),
                        a[2]
                    );
                }
                "reveal" => {
                    let anchors: Vec<usize> = serde_json::from_value(a[1].clone()).unwrap();
                    if folds.reveal_anchors(anchors) {
                        folds.track(&text.buffer);
                    }
                }
                "supply" => {
                    let selected: Vec<usize> = serde_json::from_value(a[2].clone()).unwrap();
                    folds.update_from_provider(
                        &text.buffer,
                        &regions(&a[1]),
                        &selected,
                        a[3].as_bool().unwrap(),
                        &mut imports,
                    );
                }
                "restore" => {
                    let state: FoldingState = serde_json::from_value(a[1].clone()).unwrap();
                    imports = state.folded_imports.unwrap_or(false);
                    if !state.collapsed_regions.is_empty() {
                        folds.restore(&text.buffer, &state.collapsed_regions);
                    }
                }
                "edit" => {
                    let edits = a[1]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|e| {
                            (
                                Edit {
                                    range: e[0].as_u64().unwrap() as usize
                                        ..e[1].as_u64().unwrap() as usize,
                                    text: e[2].as_str().unwrap().encode_utf16().collect(),
                                },
                                e[3].as_bool().unwrap(),
                            )
                        })
                        .collect();
                    text.apply_with_markers(edits, false).unwrap();
                    folds.accept_event(text.last_event.as_ref().unwrap());
                }
                op => panic!("{op}"),
            }
            assert_eq!(
                json!(folds.regions.ranges().collect::<Vec<_>>()),
                step["regions"],
                "{a}"
            );
            let actual = FoldingState::capture(&folds, &text.buffer, Some(provider), imports);
            assert_eq!(json!(actual), step["state"], "{a}");
        }
    }
}
