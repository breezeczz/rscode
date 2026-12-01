use crate::editor::model::TextModel;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::{
    fs::{self, File, OpenOptions},
    hash::{DefaultHasher, Hasher},
    io::{self, BufWriter, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
};
pub fn command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    cmd
}
pub fn fingerprint(bytes: &[u8]) -> u64 {
    let mut h = DefaultHasher::new();
    h.write(bytes);
    h.finish()
}
struct FingerprintedFile {
    file: File,
    hash: DefaultHasher,
}
impl Write for FingerprintedFile {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let n = self.file.write(bytes)?;
        self.hash.write(&bytes[..n]);
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}
fn disk_hash(path: &Path) -> io::Result<u64> {
    let mut f = File::open(path)?;
    let mut h = DefaultHasher::new();
    let mut buf = [0; 65536];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.write(&buf[..n]);
    }
    Ok(h.finish())
}
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct DiskStat {
    pub mtime: u64,
    pub ctime: u64,
    pub size: u64,
    pub etag: String,
}
impl DiskStat {
    fn at(path: &Path) -> io::Result<Self> {
        let stat = path.metadata()?;
        let millis = |v: io::Result<std::time::SystemTime>| {
            v.ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |t| t.as_millis() as u64)
        };
        let mtime = millis(stat.modified());
        let size = stat.len();
        let etag = format!("{}{}", radix(mtime, 29), radix(size, 31));
        Ok(Self {
            mtime,
            ctime: millis(stat.created()),
            size,
            etag,
        })
    }
}
fn radix(mut value: u64, base: u64) -> String {
    let mut chars = vec![];
    loop {
        chars.push(char::from_digit((value % base) as u32, base as u32).unwrap());
        value /= base;
        if value == 0 {
            break;
        }
    }
    chars.into_iter().rev().collect()
}
pub struct Document {
    pub untitled_number: u64,
    pub stat: Option<DiskStat>,
    pub path: Option<PathBuf>,
    pub language: Option<String>,
    pub encoding: &'static crate::encoding::Encoding,
    pub model: TextModel,
    pub stamp: Option<u64>,
}
impl Document {
    pub fn language_info(&self) -> &'static crate::languages::LanguageInfo {
        if let Some(lang) = self.language.as_deref() {
            return crate::languages::by_id(lang).unwrap_or_else(crate::languages::plaintext);
        }
        if let Some(path) = self.path.as_deref() {
            let detected = crate::languages::detect(Some(path), None);
            if detected.id != "plaintext" {
                return detected;
            }
        }
        if !self.model.buffer.is_empty() {
            let end = self.model.buffer.line_end(1).min(1024);
            let first = String::from_utf16_lossy(&self.model.buffer.slice(0..end));
            return crate::languages::detect(self.path.as_deref(), Some(&first));
        }
        crate::languages::plaintext()
    }
    pub fn language_id(&self) -> &'static str {
        &self.language_info().id
    }
    pub fn language_ext(&self) -> &str {
        self.language_id()
    }
    pub fn untitled() -> Self {
        Self {
            path: None,
            language: None,
            encoding: crate::encoding::utf8(),
            untitled_number: 1,
            stat: None,
            model: TextModel::new(""),
            stamp: None,
        }
    }
    pub fn open(path: &Path) -> Result<Self, String> {
        let path = fs::canonicalize(path).map_err(|e| e.to_string())?;
        let bytes = fs::read(&path).map_err(|e| e.to_string())?;
        let encoding = crate::encoding::detect(&bytes)?;
        let text = crate::encoding::decode(encoding, &bytes)?;
        let mut model = TextModel::new(&text);
        model.buffer.bom = encoding.has_utf8_bom();
        Ok(Self {
            stat: DiskStat::at(&path).ok(),
            untitled_number: 0,
            path: Some(path),
            language: None,
            encoding,
            model,
            stamp: Some(fingerprint(&bytes)),
        })
    }
    pub fn reopen_with_encoding(
        &mut self,
        encoding: &'static crate::encoding::Encoding,
    ) -> Result<u64, String> {
        let path = self
            .path
            .as_ref()
            .ok_or_else(|| "Unsaved document cannot be reopened from disk".to_string())?;
        let bytes = fs::read(path).map_err(|e| e.to_string())?;
        let text = crate::encoding::decode(encoding, &bytes)?;
        let old_identity = self.model.identity;
        let mut model = TextModel::new(&text);
        model.buffer.bom = encoding.has_utf8_bom();
        self.encoding = encoding;
        self.model = model;
        self.stamp = Some(fingerprint(&bytes));
        self.stat = DiskStat::at(path).ok();
        Ok(old_identity)
    }
    pub fn set_encoding(&mut self, encoding: &'static crate::encoding::Encoding) -> bool {
        if self.encoding == encoding {
            return false;
        }
        self.encoding = encoding;
        self.model.buffer.bom = encoding.has_utf8_bom();
        self.model.mark_dirty();
        true
    }
    pub fn resource(&self) -> Option<crate::backup::Resource> {
        match &self.path {
            Some(p) => crate::backup::Resource::file(p),
            None => Some(crate::backup::Resource::untitled(self.untitled_number)),
        }
    }
    pub fn modified(&self) -> bool {
        self.model.dirty() && (self.path.is_some() || !self.model.buffer.is_empty())
    }
    pub fn view_key(&self) -> PathBuf {
        self.path
            .clone()
            .unwrap_or_else(|| PathBuf::from(format!("untitled:Untitled-{}", self.untitled_number)))
    }
    pub fn backup_meta(&self) -> Option<serde_json::Value> {
        let p = self.path.as_ref()?;
        let mut meta = self
            .stat
            .as_ref()
            .and_then(|s| serde_json::to_value(s).ok())
            .unwrap_or_else(|| serde_json::json!({}));
        meta["orphaned"] = (!p.is_file()).into();
        if let Some(stamp) = self.stamp {
            meta["rsCodeFingerprint"] = format!("{stamp:016x}").into();
        }
        Some(meta)
    }
    pub fn recovered(
        resource: &crate::backup::Resource,
        bytes: &[u8],
        meta: Option<&serde_json::Value>,
    ) -> Result<Self, String> {
        let text = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
        let path = resource.file_path();
        let number = resource.untitled_number().unwrap_or(0);
        if path.is_none() && number == 0 {
            return Err("Unsupported backup resource".into());
        }
        let mut stat = meta.and_then(|m| serde_json::from_value::<DiskStat>(m.clone()).ok());
        let mut stamp = None;
        let path = if let Some(p) = path {
            let path = fs::canonicalize(&p).unwrap_or(p);
            match disk_hash(&path) {
                Ok(current) => {
                    let from_backup = meta
                        .and_then(|m| m["rsCodeFingerprint"].as_str())
                        .and_then(|s| u64::from_str_radix(s, 16).ok());
                    let same_stat = DiskStat::at(&path)
                        .ok()
                        .zip(stat.as_ref())
                        .is_some_and(|(disk, saved)| disk.etag == saved.etag);
                    stamp = if fingerprint(bytes) == current {
                        Some(current)
                    } else {
                        from_backup.or_else(|| same_stat.then_some(current))
                    };
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    stat = None;
                }
                Err(_) => {
                    stamp = meta
                        .and_then(|m| m["rsCodeFingerprint"].as_str())
                        .and_then(|s| u64::from_str_radix(s, 16).ok());
                }
            }
            Some(path)
        } else {
            None
        };
        let mut model = TextModel::new(text);
        model.mark_recovered();
        let encoding = if model.buffer.bom {
            crate::encoding::utf8_bom()
        } else {
            crate::encoding::utf8()
        };
        Ok(Self {
            path,
            language: None,
            encoding,
            model,
            stamp,
            stat,
            untitled_number: number,
        })
    }
    pub fn save(&mut self, to: &Path) -> Result<(), String> {
        let existing = to.try_exists().map_err(|e| e.to_string())?;
        let same_path = self.path.as_deref() == Some(to)
            || (existing && self.path.as_deref() == fs::canonicalize(to).ok().as_deref());
        let expected = if same_path {
            self.stamp
        } else if existing {
            Some(disk_hash(to).map_err(|e| e.to_string())?)
        } else {
            None
        };
        if !existing && self.path.as_deref() == Some(to) && self.stamp.is_some() {
            return Err("The original file was removed on disk".into());
        }
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let name = format!(
            ".rscode-{}-{}.tmp",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let tmp = to.with_file_name(name);
        let staged = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&tmp)
            .map_err(|e| e.to_string())?;
        let result = (|| -> Result<(), String> {
            let mut out = BufWriter::new(FingerprintedFile {
                file: staged,
                hash: DefaultHasher::new(),
            });
            if self.encoding.is_utf8() {
                self.model.buffer.bom = self.encoding.has_utf8_bom();
                self.model
                    .buffer
                    .write_utf8(&mut out)
                    .map_err(|e| e.to_string())?;
            } else {
                let encoded = crate::encoding::encode(self.encoding, &self.model.buffer.text())?;
                out.write_all(&encoded).map_err(|e| e.to_string())?;
            }
            out.flush().map_err(|e| e.to_string())?;
            out.get_ref().file.sync_all().map_err(|e| e.to_string())?;
            let hash = out.get_ref().hash.finish();
            drop(out);
            // Serialize the final comparison and replacement across rsCode windows.
            #[cfg(windows)]
            let _guard = SaveLock::acquire(to).map_err(|e| e.to_string())?;
            let actual = match disk_hash(to) {
                Ok(h) => Some(h),
                Err(e) if e.kind() == io::ErrorKind::NotFound => None,
                Err(e) => return Err(e.to_string()),
            };
            if expected != actual {
                return Err("File changed on disk. Reopen it or save a copy.".into());
            }
            commit(&tmp, to, actual.is_some()).map_err(|e| e.to_string())?;
            self.stamp = Some(hash);
            self.stat = DiskStat::at(to).ok();
            self.path = Some(fs::canonicalize(to).unwrap_or_else(|_| to.to_owned()));
            self.model.mark_saved();
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        result
    }
}
#[cfg(windows)]
struct SaveLock(windows_sys::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl SaveLock {
    fn acquire(path: &Path) -> io::Result<Self> {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::{
            Foundation::{CloseHandle, WAIT_ABANDONED, WAIT_OBJECT_0},
            System::Threading::{CreateMutexW, WaitForSingleObject, INFINITE},
        };
        let absolute = std::path::absolute(path)?;
        let canonical = match absolute.canonicalize() {
            Ok(p) => p,
            Err(e) if e.kind() == io::ErrorKind::NotFound => absolute
                .parent()
                .ok_or(e)?
                .canonicalize()?
                .join(absolute.file_name().unwrap_or_default()),
            Err(e) => return Err(e),
        };
        let digest = md5::compute(
            canonical
                .as_os_str()
                .to_string_lossy()
                .to_lowercase()
                .as_bytes(),
        );
        let key = std::ffi::OsString::from(format!(r"Local\rsCode-save-{digest:x}"));
        let wide: Vec<_> = key.encode_wide().chain(Some(0)).collect();
        unsafe {
            let handle = CreateMutexW(std::ptr::null(), 0, wide.as_ptr());
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            match WaitForSingleObject(handle, INFINITE) {
                WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(Self(handle)),
                _ => {
                    let e = io::Error::last_os_error();
                    CloseHandle(handle);
                    Err(e)
                }
            }
        }
    }
}
#[cfg(windows)]
impl Drop for SaveLock {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::System::Threading::ReleaseMutex(self.0);
            windows_sys::Win32::Foundation::CloseHandle(self.0);
        }
    }
}
#[cfg(windows)]
fn commit(tmp: &Path, to: &Path, exists: bool) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MoveFileExW, ReplaceFileW, MOVEFILE_WRITE_THROUGH,
    };
    let wide = |p: &Path| {
        p.as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect::<Vec<_>>()
    };
    let (tmp, to) = (wide(tmp), wide(to));
    let ok = unsafe {
        if exists {
            ReplaceFileW(
                to.as_ptr(),
                tmp.as_ptr(),
                std::ptr::null(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        } else {
            MoveFileExW(tmp.as_ptr(), to.as_ptr(), MOVEFILE_WRITE_THROUGH)
        }
    };
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}
#[cfg(not(windows))]
fn commit(tmp: &Path, to: &Path, _exists: bool) -> io::Result<()> {
    fs::rename(tmp, to)
}
pub(crate) fn write_state(to: &Path, bytes: &[u8]) -> io::Result<()> {
    atomic_write(to, |w| w.write_all(bytes))
}
pub(crate) fn atomic_write(
    to: &Path,
    write: impl FnOnce(&mut dyn Write) -> io::Result<()>,
) -> io::Result<()> {
    let parent = to
        .parent()
        .ok_or_else(|| io::Error::other("Missing state directory"))?;
    fs::create_dir_all(parent)?;
    static NEXT_STATE: AtomicU64 = AtomicU64::new(0);
    let tmp = parent.join(format!(
        "state-{}-{}.vsctmp",
        std::process::id(),
        NEXT_STATE.fetch_add(1, Ordering::Relaxed)
    ));
    let mut file = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
    let result = (|| {
        {
            let mut out = BufWriter::new(&mut file);
            write(&mut out)?;
            out.flush()?;
        }
        file.sync_all()?;
        drop(file);
        let exists = to.try_exists()?;
        match commit(&tmp, to, exists) {
            Err(e) if !exists && to.is_file() && e.kind() == io::ErrorKind::AlreadyExists => {
                commit(&tmp, to, true)
            }
            other => other,
        }
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
pub fn format_rust(source: &str, path: Option<&Path>) -> Result<String, String> {
    let mut cmd = command("rustfmt");
    let mut edition = "2021".to_string();
    if let Some(dir) = path.and_then(Path::parent) {
        cmd.current_dir(dir);
        for ancestor in dir.ancestors() {
            if let Ok(manifest) = fs::read_to_string(ancestor.join("Cargo.toml")) {
                if let Ok(value) = manifest.parse::<toml::Value>() {
                    if let Some(s) = value
                        .get("package")
                        .and_then(|p| p.get("edition"))
                        .and_then(|e| e.as_str())
                        .or_else(|| {
                            value
                                .get("workspace")?
                                .get("package")?
                                .get("edition")?
                                .as_str()
                        })
                    {
                        edition = s.into();
                        break;
                    }
                }
            }
        }
    }
    let mut child = cmd
        .args(["--edition", &edition, "--emit", "stdout"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("rustfmt: {e}"))?;
    let mut input = child.stdin.take().unwrap();
    std::thread::scope(|s| {
        let writer = s.spawn(move || input.write_all(source.as_bytes()));
        let output = child.wait_with_output().map_err(|e| e.to_string())?;
        let wrote = writer.join().map_err(|_| "rustfmt input thread failed")?;
        if !output.status.success() {
            return Err(String::from_utf8_lossy(&output.stderr).into_owned());
        }
        wrote.map_err(|e| e.to_string())?;
        String::from_utf8(output.stdout).map_err(|e| e.to_string())
    })
}

fn format_with_cli(
    program: &str,
    args: &[&str],
    source: &str,
    path: Option<&Path>,
) -> Result<String, String> {
    let mut cmd = command(program);
    if let Some(dir) = path.and_then(Path::parent) {
        cmd.current_dir(dir);
    }
    let mut child = cmd
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{program}: {e}"))?;
    let mut input = child.stdin.take().unwrap();
    std::thread::scope(|s| {
        let writer = s.spawn(move || input.write_all(source.as_bytes()));
        let output = child.wait_with_output().map_err(|e| e.to_string())?;
        let wrote = writer
            .join()
            .map_err(|_| format!("{program} input thread failed"))?;
        if !output.status.success() {
            return Err(String::from_utf8_lossy(&output.stderr).into_owned());
        }
        wrote.map_err(|e| e.to_string())?;
        String::from_utf8(output.stdout).map_err(|e| e.to_string())
    })
}

/// Format a document according to its VS Code language ID using built-in formatters
/// or standard CLI formatters on PATH.
pub fn format_document(
    lang: &str,
    source: &str,
    path: Option<&Path>,
    eol: &str,
    indent: usize,
    spaces: bool,
) -> Result<crate::editor::format::FormatResult, String> {
    use crate::editor::format::{self, FormatResult};
    match crate::languages::canonical_id(lang) {
        "rust" => format_rust(source, path).map(FormatResult::Document),
        "json" | "jsonc" => {
            format::jsonc_edits_with_options(source, eol, indent, spaces).map(FormatResult::Edits)
        }
        "jsonl" => format::jsonl_format(source, eol).map(FormatResult::Document),
        "html" => {
            format::markup_format(source, eol, indent, spaces, true).map(FormatResult::Document)
        }
        "xml" | "xsl" => {
            format::markup_format(source, eol, indent, spaces, false).map(FormatResult::Document)
        }
        "css" | "scss" | "less" => {
            format::css_format(source, eol, indent, spaces).map(FormatResult::Document)
        }
        "go" => format_with_cli("gofmt", &[], source, path).map(FormatResult::Document),
        "python" => {
            let name = path
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str())
                .unwrap_or("stdin.py");
            format_with_cli(
                "ruff",
                &["format", "--stdin-filename", name, "-"],
                source,
                path,
            )
            .or_else(|_| format_with_cli("black", &["-q", "-"], source, path))
            .map(FormatResult::Document)
        }
        "c" | "cpp" | "csharp" | "java" | "objective-c" | "objective-cpp" | "cuda-cpp" | "hlsl" => {
            let assume = path
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str())
                .map(|n| format!("--assume-filename={n}"));
            let args: Vec<&str> = assume.iter().map(String::as_str).collect();
            format_with_cli("clang-format", &args, source, path).map(FormatResult::Document)
        }
        "javascript" | "typescript" | "javascriptreact" | "typescriptreact" | "yaml"
        | "markdown" => {
            let fallback = match crate::languages::canonical_id(lang) {
                "javascript" => "stdin.js",
                "typescript" => "stdin.ts",
                "javascriptreact" => "stdin.jsx",
                "typescriptreact" => "stdin.tsx",
                "yaml" => "stdin.yaml",
                _ => "stdin.md",
            };
            let filepath = path.and_then(|p| p.to_str()).unwrap_or(fallback);
            format_with_cli("prettier", &["--stdin-filepath", filepath], source, path)
                .map(FormatResult::Document)
        }
        "shellscript" => format_with_cli("shfmt", &[], source, path).map(FormatResult::Document),
        other => {
            let label = crate::languages::by_id(other).map_or(other, |l| l.label.as_str());
            Err(format!("No formatter registered for {label}"))
        }
    }
}
