use rscode::editor::{
    core::{Position, Range},
    decoration_store::{DecorationId, Delta, Filter, Options},
    model::TextModel,
};
use serde_json::Value;
use std::{collections::HashMap, sync::Arc};
#[test]
fn model_delta_decorations_reuses_ids_and_normalizes_options() {
    let oracle: Value = serde_json::from_str(include_str!("fixtures/decorations.json")).unwrap();
    for case in oracle["deltas"].as_array().unwrap() {
        let mut m = TextModel::new(case["text"].as_str().unwrap());
        let b = &m.buffer;
        let mut ids = HashMap::new();
        for old in case["before"].as_array().unwrap() {
            let a = old["a"].as_u64().unwrap() as usize;
            let z = old["b"].as_u64().unwrap() as usize;
            let delta = Delta {
                range: Range::new(b.position_at(a), b.position_at(z)),
                options: Arc::new(Options::new(old["opts"].clone())),
            };
            let id = m
                .decorations
                .delta(b, old["owner"].as_u64().unwrap(), &[], &[delta], true)[0];
            ids.insert(old["id"].as_str().unwrap().to_string(), id);
        }
        let old: Vec<_> = case["old"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| {
                ids.get(s.as_str().unwrap())
                    .copied()
                    .unwrap_or(DecorationId { model: 0, local: 0 })
            })
            .collect();
        let changes: Vec<_> = case["changes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| {
                let r = &v["range"];
                let n = |i: usize| r[i].as_u64().unwrap() as usize;
                Delta {
                    range: Range::new(Position::new(n(0), n(1)), Position::new(n(2), n(3))),
                    options: Arc::new(Options::new(v["opts"].clone())),
                }
            })
            .collect();
        let new = m.decorations.delta(
            b,
            case["owner"].as_u64().unwrap(),
            &old,
            &changes,
            case["suppress"].as_bool().unwrap(),
        );
        assert_eq!(new.len(), case["result"].as_array().unwrap().len());
        for (id, name) in new.iter().zip(case["result"].as_array().unwrap()) {
            let previous = ids.insert(name.as_str().unwrap().to_string(), *id);
            if let Some(prev) = previous {
                assert_eq!(prev, *id, "{}", case["name"]);
            }
        }
        let after = case["after"].as_array().unwrap();
        assert_eq!(
            after.len(),
            m.decorations.query(0..b.len(), Filter::default()).len()
        );
        for d in after {
            let got = m.decorations.get(ids[d["id"].as_str().unwrap()]).unwrap();
            assert_eq!(got.owner, d["owner"].as_u64().unwrap());
            assert_eq!(
                got.range,
                d["a"].as_u64().unwrap() as usize..d["b"].as_u64().unwrap() as usize
            );
            for (k, v) in d["opts"].as_object().unwrap() {
                assert_eq!(
                    &got.options.attributes()[k],
                    v,
                    "{} option {k}",
                    case["name"]
                );
            }
        }
    }
}
