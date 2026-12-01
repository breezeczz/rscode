use rscode::editor::{
    decorations::{Stickiness, TrackedRange},
    folding::{
        indent::{compute, Markers},
        model::{FoldCommand, FoldingModel, HiddenLines},
        regions::{sanitize_and_merge, FoldRange, FoldingRegions},
        syntax::{self, ProviderRange},
    },
    piece_tree::PieceTree,
};
use serde_json::Value;
fn cases() -> Value {
    serde_json::from_str(include_str!("fixtures/folding.json")).unwrap()
}
fn ranges(v: &Value) -> Vec<FoldRange> {
    serde_json::from_value(v.clone()).unwrap()
}
fn n(v: &Value) -> usize {
    v.as_u64().map_or(usize::MAX, |n| n as usize)
}
fn nums(v: &Value) -> Vec<usize> {
    v.as_array()
        .map_or_else(Vec::new, |v| v.iter().map(n).collect())
}
fn buffer(v: &Value) -> PieceTree {
    PieceTree::new(
        &v.as_array()
            .unwrap()
            .iter()
            .map(|s| s.as_str().unwrap())
            .collect::<Vec<_>>()
            .join("\n"),
    )
}
fn yes(v: &Value) -> bool {
    v.as_bool().unwrap()
}
#[test]
fn upstream_indent_provider_and_parents() {
    let c = cases();
    for t in c["indent"].as_array().unwrap() {
        let b = buffer(&t["lines"]);
        let markers = t["markers"].as_array().map(|m| {
            Markers::compile(
                m[0][0].as_str().unwrap(),
                m[0][1].as_str().unwrap(),
                m[1][0].as_str().unwrap(),
                m[1][1].as_str().unwrap(),
            )
            .unwrap()
        });
        let r = compute(
            &b,
            n(&t["tabSize"]),
            yes(&t["offSide"]),
            markers.as_ref(),
            n(&t["limit"]),
        );
        assert_eq!(
            r.ranges().collect::<Vec<_>>(),
            ranges(&t["regions"]),
            "{}",
            t["name"]
        );
        for (i, p) in t["parents"].as_array().unwrap().iter().enumerate() {
            assert_eq!(r.parent(i).map_or(-1, |x| x as i64), p.as_i64().unwrap());
        }
        for (i, p) in t["containing"].as_array().unwrap().iter().enumerate() {
            assert_eq!(r.find(i + 1).map_or(-1, |x| x as i64), p.as_i64().unwrap());
        }
    }
}
#[test]
fn upstream_merges_hidden_ranges_and_view_projection() {
    let c = cases();
    for t in c["merge"].as_array().unwrap() {
        assert_eq!(
            sanitize_and_merge(
                &ranges(&t["provided"]),
                &ranges(&t["previous"]),
                n(&t["maximum"]),
                &nums(&t["selected"])
            ),
            ranges(&t["result"]),
            "{}",
            t["name"]
        );
    }
    for t in c["hidden"].as_array().unwrap() {
        let h = HiddenLines::from_regions(
            &FoldingRegions::from_ranges(&ranges(&t["regions"])).unwrap(),
        );
        let exp: Vec<(usize, usize)> = serde_json::from_value(t["hidden"].clone()).unwrap();
        assert_eq!(h.spans().collect::<Vec<_>>(), exp);
        let mut row = 0;
        for line in 1..=n(&t["total"]) {
            if !exp.iter().any(|&(a, b)| a <= line && line <= b) {
                row += 1;
                assert_eq!(h.model_line(row), line);
            }
            assert_eq!(h.view_line(line), row);
        }
    }
}
#[test]
fn upstream_syntax_and_json_ranges() {
    let c = cases();
    for t in c["syntax"].as_array().unwrap() {
        let input = t["ranges"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| ProviderRange {
                start: n(&r["start"]),
                end: n(&r["end"]),
                rank: n(&r["rank"]),
                kind: r["kind"]["value"].as_str().map(str::to_owned),
            })
            .collect();
        assert_eq!(
            syntax::sanitize(input, n(&t["limit"]))
                .ranges()
                .collect::<Vec<_>>(),
            ranges(&t["result"])
        );
    }
    for t in c["json"].as_array().unwrap() {
        assert_eq!(
            syntax::json_folding(&PieceTree::new(t["text"].as_str().unwrap()), 5000)
                .ranges()
                .collect::<Vec<_>>(),
            ranges(&t["result"])
        );
    }
}
#[test]
fn upstream_folding_commands() {
    let c = cases();
    for t in c["actions"].as_array().unwrap() {
        let mut model =
            FoldingModel::new(FoldingRegions::from_ranges(&ranges(&t["before"])).unwrap());
        let a = &t["args"];
        let op = t["op"].as_str().unwrap();
        match op {
            "getParentFoldLine" | "getPreviousFoldLine" | "getNextFoldLine" => {
                let cmd = match op {
                    "getParentFoldLine" => FoldCommand::Parent,
                    "getPreviousFoldLine" => FoldCommand::Previous,
                    _ => FoldCommand::Next,
                };
                assert_eq!(
                    model.navigate(cmd, n(&a[0])),
                    t["returned"].as_u64().map(|n| n as usize),
                    "{op} {a}"
                );
            }
            "setCollapseStateAtLevel" => model.at_level(n(&a[0]), yes(&a[1]), &nums(&a[2])),
            "setCollapseStateForRest" => model.except(yes(&a[0]), &nums(&a[1])),
            "setCollapseStateUp" => model.nearest_up(yes(&a[0]), &nums(&a[1])),
            "setCollapseStateLevelsDown" => model.levels_down(yes(&a[0]), n(&a[1]), &nums(&a[2])),
            "setCollapseStateLevelsUp" => model.levels_up(yes(&a[0]), n(&a[1]), &nums(&a[2])),
            "setCollapseStateForMatchingLines" => model.matching(
                &buffer(&t["lines"]),
                &regress::Regex::with_flags(
                    a[0]["regex"].as_str().unwrap(),
                    a[0]["flags"].as_str().unwrap(),
                )
                .unwrap(),
                yes(&a[1]),
            ),
            _ => panic!("unhandled upstream operation {op}"),
        }
        assert_eq!(
            model.regions.ranges().collect::<Vec<_>>(),
            ranges(&t["after"]),
            "{} {op}",
            t["name"]
        );
    }
}
#[test]
fn upstream_node_accept_edit() {
    let c = cases();
    for t in c["markers"].as_array().unwrap() {
        let before = nums(&t["before"]);
        let mut marker = TrackedRange {
            range: before[0]..before[1],
            stickiness: [
                Stickiness::Always,
                Stickiness::Never,
                Stickiness::Before,
                Stickiness::After,
            ][n(&t["stick"])],
            collapse_on_replace: yes(&t["collapse"]),
        };
        let a = &t["edit"];
        marker.accept_edit(n(&a[0])..n(&a[1]), n(&a[2]), yes(&a[3]));
        let z = nums(&t["after"]);
        assert_eq!(marker.range, z[0]..z[1], "{t}");
    }
}
