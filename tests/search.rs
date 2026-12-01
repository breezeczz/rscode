use rscode::editor::{
    piece_tree::PieceTree,
    search::{replacement, Search, SearchOptions},
};
use serde::Deserialize;
#[derive(Deserialize)]
struct Case {
    name: String,
    text: String,
    query: String,
    regex: bool,
    case: bool,
    word: bool,
    scope: [usize; 2],
    limit: usize,
    hits: Vec<[usize; 2]>,
}
#[test]
fn upstream_search_ranges() {
    let cases: Vec<Case> = serde_json::from_str(include_str!("fixtures/search.json")).unwrap();
    assert!(cases.len() >= 35);
    for c in cases {
        let b = PieceTree::new(&c.text);
        let opts = SearchOptions {
            query: c.query,
            regex: c.regex,
            case: c.case,
            word: c.word,
            ..Default::default()
        };
        let hits = Search::compile(&opts)
            .map(|q| q.find(&b, c.scope[0]..c.scope[1], c.limit))
            .unwrap_or_default();
        let positions: Vec<_> = hits.iter().map(|h| [h.range.start, h.range.end]).collect();
        assert_eq!(
            positions, c.hits,
            "{}: {:?} input {:?}",
            c.name, opts, c.text
        );
    }
}
#[test]
fn replacement_groups_and_case() {
    let opts = SearchOptions {
        regex: true,
        ..Default::default()
    };
    let groups = ["Example", "xYz"].map(String::from);
    for (p, s) in [
        (r"\U$1", "XYZ"),
        ("$12", "xYz2"),
        ("$&", "Example"),
        ("$0", "Example"),
        ("$$", "$"),
        ("$99", "$99"),
    ] {
        assert_eq!(replacement(p, &groups, &opts), s);
    }
}
