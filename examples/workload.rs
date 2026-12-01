#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use rscode::{
        editor::{
            model::TextModel,
            search::{edit_for, Search, SearchOptions},
        },
        platform::Document,
    };
    use std::{
        fs,
        path::PathBuf,
        sync::{
            atomic::{AtomicBool, AtomicU64, Ordering},
            Arc,
        },
        time::{Duration, Instant},
    };
    use windows_sys::Win32::System::{
        ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX},
        Threading::GetCurrentProcess,
    };
    fn private_bytes() -> u64 {
        unsafe {
            let mut m: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
            m.cb = std::mem::size_of_val(&m) as _;
            GetProcessMemoryInfo(GetCurrentProcess(), &mut m as *mut _ as _, m.cb);
            m.PrivateUsage as u64
        }
    }
    fn measure<T>(f: impl FnOnce() -> T) -> (T, serde_json::Value) {
        let peak = Arc::new(AtomicU64::new(private_bytes()));
        let done = AtomicBool::new(false);
        let start = Instant::now();
        let value = std::thread::scope(|s| {
            s.spawn(|| {
                while !done.load(Ordering::Relaxed) {
                    peak.fetch_max(private_bytes(), Ordering::Relaxed);
                    std::thread::sleep(Duration::from_millis(2));
                }
            });
            let v = f();
            done.store(true, Ordering::Relaxed);
            v
        });
        (
            value,
            serde_json::json!({"ms":start.elapsed().as_secs_f64()*1000.,"peak_private_bytes":peak.load(Ordering::Relaxed).max(private_bytes())}),
        )
    }
    let mut args = std::env::args_os().skip(1);
    let path = PathBuf::from(args.next().ok_or("Supply a generated fixture")?);
    let report = PathBuf::from(args.next().ok_or("Supply an output report path")?);
    let mut open = Vec::new();
    let mut released = Vec::new();
    for _ in 0..5 {
        let (result, sample) = measure(|| Document::open(&path));
        let doc = result?;
        open.push(sample);
        drop(doc);
        released.push(private_bytes());
    }
    let mut doc = Document::open(&path)?;
    let options = SearchOptions {
        query: "rscode-marker".into(),
        case: true,
        ..Default::default()
    };
    let matcher = Search::compile(&options)?;
    let (hits, search) =
        measure(|| matcher.find(&doc.model.buffer, 0..doc.model.buffer.len(), usize::MAX));
    if hits.is_empty() {
        return Err("Benchmark fixture lacks its markers".into());
    }
    let (_, replace) = measure(|| {
        let edits = hits
            .iter()
            .map(|h| edit_for(h, "rscode-replaced", &options, doc.model.buffer.eol))
            .collect();
        doc.model.apply(edits, false).unwrap();
    });
    let copy = report.with_extension("copy.txt");
    if copy.exists() {
        return Err("Benchmark output copy exists".into());
    }
    let (result, save) = measure(|| doc.save(&copy));
    result?;
    doc.model.undo();
    let same = doc.model.buffer.text() == TextModel::new(&fs::read_to_string(&path)?).buffer.text();
    if !same {
        return Err("Undo did not restore the fixture".into());
    }
    fs::remove_file(copy)?;
    fs::write(
        report,
        serde_json::to_vec_pretty(
            &serde_json::json!({"open":open,"after_each_close":released,"search":search,"matches":hits.len(),"replace":replace,"save":save,"undo_verified":same}),
        )?,
    )?;
    Ok(())
}
#[cfg(not(windows))]
fn main() {
    eprintln!("This benchmark measures Windows private bytes.");
}
