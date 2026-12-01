use rscode::{
    editor::search::SearchOptions,
    platform::{format_rust, Document},
    workspace_search::{self, OpenBuffers},
};
use std::{fs, path::PathBuf};
struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "rscode-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[test]
fn project_search_preview_and_conflicts() {
    let f = Fixture::new();
    let a = f.0.join("a.rs");
    let b = f.0.join("b.rs");
    let skip = f.0.join("skip.rs");
    fs::write(&a, "nothing\n").unwrap();
    fs::write(&b, "word\r\nword\r\n").unwrap();
    fs::write(skip, "word").unwrap();
    fs::write(f.0.join(".gitignore"), "skip.rs\n").unwrap();
    let mut open = Document::open(&a).unwrap();
    open.model.select(0, 7);
    open.model.insert("word", false).unwrap();
    let mut buffers = OpenBuffers::new();
    buffers.insert(
        open.path.clone().unwrap(),
        (
            open.model.identity,
            open.model.version,
            open.model.buffer.clone(),
        ),
    );
    let opts = SearchOptions {
        query: "word".into(),
        ..Default::default()
    };
    let p = workspace_search::search(&f.0, opts, "", "", buffers).unwrap();
    assert_eq!(p.files.len(), 2);
    workspace_search::replace_file(&mut open, &p.files[0], &p.options, "新").unwrap();
    assert_eq!(open.model.buffer.text(), "新\n");
    assert_eq!(fs::read_to_string(&a).unwrap(), "nothing\n");
    assert!(workspace_search::replace_file(&mut open, &p.files[0], &p.options, "stale").is_err());
    let explicit =
        workspace_search::search(&f.0, p.options.clone(), "*.rs", "", OpenBuffers::new()).unwrap();
    assert!(
        explicit.files.iter().any(|f| f.path.ends_with("skip.rs")),
        "Explicit -g includes take precedence over .gitignore in the pinned ripgrep"
    );
    let filtered = workspace_search::search(
        &f.0,
        p.options.clone(),
        "*.rs",
        "skip.rs",
        OpenBuffers::new(),
    )
    .unwrap();
    assert_eq!(filtered.files.len(), 1);
    let mut disk = Document::open(&b).unwrap();
    workspace_search::replace_file(&mut disk, &p.files[1], &p.options, "新").unwrap();
    fs::write(&b, "external edit").unwrap();
    assert!(disk.save(&b).is_err());
    assert_eq!(fs::read_to_string(&b).unwrap(), "external edit");
    open.save(&a).unwrap();
    assert_eq!(fs::read_to_string(&a).unwrap(), "新\n");
}
#[test]
fn saved_fingerprint_matches_disk_after_streamed_unicode_edits() {
    let f = Fixture::new();
    let file = f.0.join("unicode.txt");
    let text = format!("\u{feff}{}\r\n{}", "界😀".repeat(16385), "a".repeat(70001));
    fs::write(&file, text.as_bytes()).unwrap();
    let mut doc = Document::open(&file).unwrap();
    for change in ["x", "😀", "\r\n"] {
        doc.model.insert(change, false).unwrap();
        doc.save(&file).unwrap();
        let actual = fs::read(&file).unwrap();
        assert_eq!(doc.stamp, Some(rscode::platform::fingerprint(&actual)));
        assert!(actual.starts_with(&[0xef, 0xbb, 0xbf]));
    }
}
#[cfg(windows)]
#[test]
fn simultaneous_saves_preserve_the_losing_working_copy() {
    let f = Fixture::new();
    let path = f.0.join("shared.rs");
    fs::write(&path, "original").unwrap();
    let start = std::sync::Barrier::new(2);
    let results = std::thread::scope(|scope| {
        let mut workers = vec![];
        for ch in ['x', 'y'] {
            let mut doc = Document::open(&path).unwrap();
            let text = ch.to_string().repeat(1 << 20);
            doc.model.insert(&text, false).unwrap();
            let (path, start) = (&path, &start);
            workers.push(scope.spawn(move || {
                start.wait();
                let saved = doc.save(path).is_ok();
                assert_eq!(doc.modified(), !saved);
                (saved, text)
            }));
        }
        workers
            .into_iter()
            .map(|w| w.join().unwrap())
            .collect::<Vec<_>>()
    });
    assert_eq!(results.iter().filter(|(ok, _)| *ok).count(), 1);
    let (_, text) = results.into_iter().find(|(ok, _)| *ok).unwrap();
    assert_eq!(fs::read_to_string(path).unwrap(), text + "original");
}
#[test]
fn rustfmt_uses_project_edition() {
    let f = Fixture::new();
    fs::write(
        f.0.join("Cargo.toml"),
        "[package]\nname='fixture'\nversion='0.1.0'\nedition='2024'\n",
    )
    .unwrap();
    let result = format_rust("async fn main(){let _x=1;}", Some(&f.0.join("main.rs"))).unwrap();
    assert!(result.contains("let _x = 1;"));
}
