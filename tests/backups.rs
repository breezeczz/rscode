use rscode::{
    backup::{
        read_record,
        tracker::{schedule_delay, HotExit, Shutdown},
        BackupStore, Identifier, Resource,
    },
    session,
};
use serde_json::{json, Value};
use std::{fs, io, path::PathBuf};
fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/backups.json")).unwrap()
}
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "rscode-backup-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[test]
fn upstream_backup_identifiers_and_content() {
    let d = fixture();
    for v in d["ids"].as_array().unwrap() {
        let resource: Resource = serde_json::from_value(v.clone()).unwrap();
        let id = Identifier {
            resource,
            type_id: v["typeId"].as_str().unwrap().into(),
        };
        assert_eq!(id.resource.uri(), v["uri"]);
        if cfg!(windows) {
            assert_eq!(id.hash(), v["hash"], "{v}")
        };
    }
    let dir = Temp::new();
    let mut store = BackupStore::new(dir.0.clone());
    for v in d["backups"].as_array().unwrap() {
        let id = Identifier::text(Resource::parse(v["uri"].as_str().unwrap()).unwrap());
        let body = v["body"].as_str().unwrap().as_bytes();
        let version = v["version"].as_u64();
        let meta = v.get("meta");
        assert!(store
            .backup(&id, version, meta, |out| out.write_all(body))
            .unwrap());
        assert!(!store
            .backup(&id, version, meta, |_| panic!(
                "unchanged version must not be written"
            ))
            .unwrap());
        let records = store.list().unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(
            fs::read(&records[0].path).unwrap(),
            v["bytes"].as_str().unwrap().as_bytes()
        );
        assert_eq!(read_record(&records[0]).unwrap(), body);
        assert_eq!(json!(records[0].meta), v["restoredMeta"]);
    }
}
#[test]
fn upstream_tracker_and_untitled_inputs() {
    let d = fixture();
    for c in d["shutdown"].as_array().unwrap() {
        let mode = HotExit::setting(c["mode"].as_str());
        let reason = match c["reason"].as_str().unwrap() {
            "QUIT" => Shutdown::Quit,
            "CLOSE" => Shutdown::Close,
            "RELOAD" => Shutdown::Reload,
            _ => Shutdown::Load,
        };
        let out: Vec<_> = [0, 2, 4]
            .into_iter()
            .filter(|&cap| {
                mode.backup_on(
                    reason,
                    c["folder"] == true,
                    c["windows"].as_u64().unwrap() as usize,
                    cap == 4,
                )
            })
            .collect();
        assert_eq!(json!(out), c["out"], "{c}");
    }
    for c in d["delays"].as_array().unwrap() {
        assert_eq!(
            schedule_delay(
                c["untitled"] == true,
                c["auto"] == true,
                c["delay"].as_u64()
            )
            .as_millis() as u64,
            c["value"].as_u64().unwrap()
        );
    }
    for c in d["untitled"].as_array().unwrap() {
        let lang = c["lang"].as_str().unwrap();
        let value = session::serialize_untitled(
            7,
            (lang != "plaintext" || c["explicit"] == true).then_some(lang),
            "utf8",
        );
        assert_eq!(
            serde_json::from_str::<Value>(&value.value).unwrap(),
            c["serialized"]
        );
        assert_eq!(session::deserialize_untitled(&value), Some(7));
    }
}
#[test]
fn upstream_backup_model_and_folder_hash() {
    use rscode::backup::{folder_identifier, index::BackupIndex};
    let d = fixture();
    for c in d["workspaceIds"].as_array().unwrap() {
        let r = serde_json::from_value(c["resource"].clone()).unwrap();
        if cfg!(windows) {
            assert_eq!(folder_identifier(&r, c["salt"].as_u64().unwrap()), c["id"]);
        }
    }
    for trace in d["models"].as_array().unwrap() {
        let mut index = BackupIndex::default();
        for step in trace.as_array().unwrap() {
            let a = step[1].as_array().unwrap();
            let p = a
                .first()
                .map(|v| PathBuf::from(v.to_string()))
                .unwrap_or_default();
            let version = a.get(1).and_then(Value::as_u64);
            let meta = a.get(2).filter(|v| !v.is_null());
            let out = match step[0].as_str().unwrap() {
                "add" => {
                    index.add(p, version, meta);
                    Value::Null
                }
                "update" => {
                    index.update(&p, a.get(1));
                    Value::Null
                }
                "remove" => {
                    index.remove(&p);
                    Value::Null
                }
                "clear" => {
                    index.clear();
                    Value::Null
                }
                "count" => json!(index.count()),
                "has" => json!(index.has(&p, version, meta)),
                "get" => json!(index
                    .get()
                    .iter()
                    .map(|p| p.to_string_lossy().parse::<u64>().unwrap())
                    .collect::<Vec<_>>()),
                other => panic!("{other}"),
            };
            assert_eq!(out, step[2], "{step}");
        }
    }
}
#[test]
fn upstream_save_scopes() {
    for c in fixture()["saves"].as_array().unwrap() {
        let groups: Vec<Vec<usize>> = serde_json::from_value(c["groups"].clone()).unwrap();
        let only_group = c["cmd"] == "workbench.files.action.saveAllInGroup";
        let files = c["cmd"] == "workbench.action.files.saveFiles";
        let ids = rscode::backup::tracker::dirty_editors(
            groups
                .iter()
                .take(if only_group { 1 } else { groups.len() })
                .map(Vec::as_slice),
            |id| id != 1 && id != 4 && (!files || id != 2),
        );
        assert_eq!(json!(ids), c["out"]);
    }
}
#[test]
fn scheduler_cancels_stale_versions_and_retries_failed_writes() {
    use rscode::{backup::scheduler::Tracker, platform::Document};
    use std::time::{Duration, Instant};
    let temp = Temp::new();
    let mut t = Tracker::new(temp.0.clone(), || {});
    let mut docs = vec![Some(Document::untitled())];
    let start = Instant::now();
    docs[0]
        .as_mut()
        .unwrap()
        .model
        .insert("old", false)
        .unwrap();
    assert_eq!(t.poll(&docs, start).0, Some(start + Duration::from_secs(1)));
    docs[0]
        .as_mut()
        .unwrap()
        .model
        .insert(" next", false)
        .unwrap();
    assert_eq!(
        t.poll(&docs, start + Duration::from_millis(350)).0,
        Some(start + Duration::from_millis(1350))
    );
    let store = BackupStore::new(temp.0.clone());
    assert!(store.list().unwrap().is_empty());
    fs::write(temp.0.join("untitled"), b"not a directory").unwrap();
    assert!(t.flush(&docs, false).is_err());
    fs::remove_file(temp.0.join("untitled")).unwrap();
    t.flush(&docs, false).unwrap();
    assert_eq!(read_record(&store.list().unwrap()[0]).unwrap(), b"old next");
    docs[0].as_mut().unwrap().model.undo();
    docs[0].as_mut().unwrap().model.undo();
    t.flush(&docs, false).unwrap();
    assert!(store.list().unwrap().is_empty());
    docs[0]
        .as_mut()
        .unwrap()
        .model
        .insert("draft", false)
        .unwrap();
    t.poll(&docs, start);
    let id = Identifier::text(docs[0].as_ref().unwrap().resource().unwrap());
    t.discard_now(&id).unwrap();
    docs[0] = None;
    t.flush(&docs, false).unwrap();
    assert!(store.list().unwrap().is_empty());
}
#[test]
fn backup_stream_bounds_large_edits_without_splitting_surrogates() {
    struct Sink(Vec<u8>);
    impl io::Write for Sink {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            assert!(bytes.len() <= 65536);
            self.0.extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    for text in [
        "a".repeat(256 * 1024),
        format!("{}😀{}", "界".repeat(16383), "中".repeat(128 * 1024)),
    ] {
        let mut doc = rscode::platform::Document::untitled();
        doc.model.insert(&text, false).unwrap();
        let mut sink = Sink(Vec::new());
        doc.model.buffer.write_utf8(&mut sink).unwrap();
        assert_eq!(sink.0, text.as_bytes());
    }
}

#[test]
fn atomic_failure_collision_and_abandoned_temp() {
    let temp = Temp::new();
    let mut store = BackupStore::new(temp.0.clone());
    let ident = |s| Identifier::text(Resource::parse(s).unwrap());
    let a = ident("file:///c%3A/project/Aa");
    let b = ident("file:///c%3A/project/BB");
    assert_eq!(a.hash(), b.hash());
    store
        .backup(&a, Some(1), None, |w| w.write_all(b"old"))
        .unwrap();
    assert!(store
        .backup(&a, Some(2), None, |w| {
            w.write_all(b"incomplete")?;
            Err(io::Error::other("injected write failure"))
        })
        .is_err());
    store
        .backup(&b, Some(1), None, |w| w.write_all(b"other"))
        .unwrap();
    fs::write(
        temp.0.join("file/orphan.vsctmp"),
        b"file:///other\nunfinished",
    )
    .unwrap();
    fs::write(temp.0.join("file/corrupt"), b"incomplete").unwrap();
    let mut errors = Vec::new();
    let found = store.scan(|e| errors.push(e.kind())).unwrap();
    assert_eq!(errors, [io::ErrorKind::InvalidData]);
    assert_eq!(found.len(), 2);
    assert_eq!(
        read_record(found.iter().find(|r| r.id == a).unwrap()).unwrap(),
        b"old"
    );
    store.discard(&a).unwrap();
    drop(store);
    let mut store = BackupStore::new(temp.0.clone());
    store.discard(&b).unwrap();
    assert!(store.list().unwrap().is_empty());
}
