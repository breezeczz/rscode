// Copyright (c) Microsoft Corporation. MIT license.
// WorkingCopyBackupServiceImpl and hashIdentifier, workingCopyBackupService.ts.
pub mod index;
pub mod scheduler;
pub mod tracker;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::HashMap,
    fs::{self, File},
    io::{self, BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Default, Serialize, Deserialize, Hash, PartialEq, Eq)]
#[serde(default)]
pub struct Resource {
    pub scheme: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub authority: String,
    pub path: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub query: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub fragment: String,
}
impl Resource {
    pub fn file(path: &Path) -> Option<Self> {
        if !path.is_absolute() {
            return None;
        }
        let raw = path.to_str()?;
        let raw = raw.strip_prefix(r"\\?\").unwrap_or(raw).replace('\\', "/");
        let (authority, path) =
            if let Some(unc) = raw.strip_prefix("UNC/").or_else(|| raw.strip_prefix("//")) {
                let (host, tail) = unc.split_once('/').unwrap_or((unc, ""));
                (host.to_owned(), format!("/{tail}"))
            } else if raw.starts_with('/') {
                (String::new(), raw)
            } else {
                (String::new(), format!("/{raw}"))
            };
        Some(Self {
            scheme: "file".into(),
            authority,
            path,
            ..Default::default()
        })
    }
    pub fn untitled(n: u64) -> Self {
        Self {
            scheme: "untitled".into(),
            path: format!("Untitled-{n}"),
            ..Default::default()
        }
    }
    pub fn untitled_number(&self) -> Option<u64> {
        (self.scheme == "untitled"
            && self.authority.is_empty()
            && self.query.is_empty()
            && self.fragment.is_empty())
        .then(|| self.path.strip_prefix("Untitled-")?.parse().ok())
        .flatten()
        .filter(|&n| n > 0)
    }
    pub fn file_path(&self) -> Option<PathBuf> {
        if self.scheme != "file" || !self.query.is_empty() || !self.fragment.is_empty() {
            return None;
        }
        let p = if !self.authority.is_empty() {
            PathBuf::from(format!("//{}{}", self.authority, self.path))
        } else {
            let s = if cfg!(windows) && drive(&self.path) {
                &self.path[1..]
            } else {
                self.path.as_str()
            };
            PathBuf::from(s)
        };
        p.is_absolute().then_some(p)
    }
    pub fn uri(&self) -> String {
        let mut s = format!("{}:", self.scheme);
        if !self.authority.is_empty() || self.scheme == "file" {
            s.push_str("//");
            s.push_str(&authority(&self.authority));
        }
        let mut path = self.path.clone();
        if drive(&path) {
            path[1..2].make_ascii_lowercase();
        } else if path.as_bytes().get(1) == Some(&b':') && path.as_bytes()[0].is_ascii_alphabetic()
        {
            path[0..1].make_ascii_lowercase();
        }
        s.push_str(&encode(&path, true));
        for (sep, part) in [('?', &self.query), ('#', &self.fragment)] {
            if !part.is_empty() {
                s.push(sep);
                s.push_str(&encode(part, false));
            }
        }
        s
    }
    pub fn parse(s: &str) -> Option<Self> {
        let (scheme, rest) = s.split_once(':')?;
        if !valid_scheme(scheme) {
            return None;
        }
        let (rest, fragment) = rest.split_once('#').unwrap_or((rest, ""));
        let (rest, query) = rest.split_once('?').unwrap_or((rest, ""));
        let (auth, p) = if let Some(tail) = rest.strip_prefix("//") {
            match tail.find('/') {
                Some(i) => (&tail[..i], &tail[i..]),
                None => (tail, ""),
            }
        } else {
            ("", rest)
        };
        Some(Self {
            scheme: scheme.into(),
            authority: decode(auth)?,
            path: decode(p)?,
            query: decode(query)?,
            fragment: decode(fragment)?,
        })
    }
    fn fs_path(&self) -> String {
        let s = if self.scheme == "file" && !self.authority.is_empty() && self.path.len() > 1 {
            format!("//{}{}", self.authority, self.path)
        } else if drive(&self.path) {
            let mut p = self.path[1..].to_owned();
            p[..1].make_ascii_lowercase();
            p
        } else {
            self.path.clone()
        };
        if cfg!(windows) {
            s.replace('/', r"\")
        } else {
            s
        }
    }
}
fn drive(s: &str) -> bool {
    let b = s.as_bytes();
    b.first() == Some(&b'/')
        && b.get(1).is_some_and(u8::is_ascii_alphabetic)
        && b.get(2) == Some(&b':')
}
fn valid_scheme(s: &str) -> bool {
    s.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.' | b'_'))
}
fn encode(s: &str, slash: bool) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') || slash && b == b'/'
        {
            out.push(char::from(b));
        } else {
            write!(out, "%{b:02X}").unwrap();
        }
    }
    out
}
fn authority(s: &str) -> String {
    let mut out = String::new();
    let host = if let Some((user, host)) = s.rsplit_once('@') {
        if let Some((name, pass)) = user.split_once(':') {
            out += &encode(name, false);
            out.push(':');
            out += &encode(pass, false);
        } else {
            out += &encode(user, false);
        }
        out.push('@');
        host
    } else {
        s
    };
    for c in host.to_lowercase().chars() {
        if matches!(c, '[' | ']' | ':') {
            out.push(c)
        } else {
            out += &encode(&c.to_string(), false);
        }
    }
    out
}
fn decode(s: &str) -> Option<String> {
    let mut v = Vec::new();
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(a), Some(b)) = (
                (bytes[i + 1] as char).to_digit(16),
                (bytes[i + 2] as char).to_digit(16),
            ) {
                v.push((a * 16 + b) as u8);
                i += 3;
                continue;
            }
        }
        v.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(v).ok()
}
/// platform/workspaces/node/workspaces.ts: stable folder id including its creation-time salt on Windows.
pub fn folder_identifier(resource: &Resource, salt: u64) -> String {
    let mut hasher = md5::Context::new();
    if resource.scheme == "file" {
        hasher.consume(resource.fs_path());
        if salt != 0 {
            hasher.consume(salt.to_string());
        }
    } else {
        hasher.consume(resource.uri());
    }
    format!("{:x}", hasher.finalize())
}
fn hash_string(s: &str) -> String {
    let n = s.encode_utf16().fold(149417i32, |h, c| {
        h.wrapping_mul(31).wrapping_add(i32::from(c))
    });
    if n < 0 {
        format!("-{:x}", n.unsigned_abs())
    } else {
        format!("{n:x}")
    }
}
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Identifier {
    pub resource: Resource,
    pub type_id: String,
}
impl Identifier {
    pub fn text(resource: Resource) -> Self {
        Self {
            resource,
            type_id: String::new(),
        }
    }
    pub fn hash(&self) -> String {
        let mut r = self.resource.clone();
        if !self.type_id.is_empty() {
            let tag = hash_string(&self.type_id);
            r.path = if r.path.is_empty() {
                tag
            } else {
                format!("{}/{tag}", r.path.trim_end_matches('/'))
            };
        }
        hash_string(&if r.scheme == "file" || r.scheme == "untitled" {
            r.fs_path()
        } else {
            r.uri()
        })
    }
    pub fn same(&self, b: &Self) -> bool {
        self.type_id == b.type_id
            && (self.resource.uri() == b.resource.uri()
                || cfg!(windows)
                    && self.resource.scheme == "file"
                    && b.resource.scheme == "file"
                    && self.resource.fs_path().to_lowercase()
                        == b.resource.fs_path().to_lowercase()
                    && self.resource.query == b.resource.query
                    && self.resource.fragment == b.resource.fragment)
    }
    pub fn preamble(&self, metadata: Option<&Value>) -> Vec<u8> {
        let mut meta = metadata
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        meta.insert("typeId".into(), self.type_id.clone().into());
        let uri = self.resource.uri();
        let first = format!("{uri} {}\n", Value::Object(meta));
        if first.encode_utf16().count() < 10000 {
            first.into_bytes()
        } else {
            format!("{uri} {}\n", serde_json::json!({"typeId":self.type_id})).into_bytes()
        }
    }
}
#[derive(Clone, Debug)]
pub struct Record {
    pub id: Identifier,
    pub meta: Option<Value>,
    pub path: PathBuf,
}
fn header(path: &Path) -> io::Result<(Record, BufReader<File>)> {
    let mut file = BufReader::new(File::open(path)?);
    let mut bytes = Vec::new();
    file.by_ref()
        .take(64 * 1024)
        .read_until(b'\n', &mut bytes)?;
    if bytes.pop() != Some(b'\n') {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Incomplete backup header",
        ));
    }
    let line =
        std::str::from_utf8(&bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let (uri, raw) = line.split_once(' ').unwrap_or((line, ""));
    let resource = Resource::parse(uri)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Invalid backup resource"))?;
    let mut meta = serde_json::from_str::<Value>(raw).ok();
    let type_id = meta
        .as_ref()
        .and_then(|v| v.get("typeId"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    if type_id.is_some() {
        if let Some(map) = meta.as_mut().and_then(Value::as_object_mut) {
            map.remove("typeId");
            if map.is_empty() {
                meta = None;
            }
        }
    }
    let type_id = type_id.unwrap_or_default();
    Ok((
        Record {
            id: Identifier { resource, type_id },
            meta,
            path: path.into(),
        },
        file,
    ))
}
pub fn read_record(record: &Record) -> io::Result<Vec<u8>> {
    let (current, mut file) = header(&record.path)?;
    if !current.id.same(&record.id) {
        return Err(io::Error::other("Backup identifier changed"));
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(bytes)
}
pub struct BackupStore {
    root: PathBuf,
    versions: index::BackupIndex,
    locations: Option<HashMap<(String, String), PathBuf>>,
}
impl BackupStore {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            versions: Default::default(),
            locations: None,
        }
    }
    pub fn list(&self) -> io::Result<Vec<Record>> {
        self.scan(|_| {})
    }
    pub fn scan(&self, mut warn: impl FnMut(io::Error)) -> io::Result<Vec<Record>> {
        let mut records = vec![];
        let dirs = match fs::read_dir(&self.root) {
            Ok(d) => d,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(records),
            Err(e) => return Err(e),
        };
        for dir in dirs {
            let entries = dir.and_then(|dir| {
                if dir.file_type()?.is_dir() {
                    fs::read_dir(dir.path()).map(Some)
                } else {
                    Ok(None)
                }
            });
            let entries = match entries {
                Ok(Some(entries)) => entries,
                Ok(None) => continue,
                Err(e) => {
                    warn(e);
                    continue;
                }
            };
            for entry in entries {
                let record = entry.and_then(|entry| {
                    if entry.file_name().to_string_lossy().ends_with(".vsctmp")
                        || !entry.file_type()?.is_file()
                    {
                        return Ok(None);
                    }
                    header(&entry.path()).map(|(record, _)| Some(record))
                });
                match record {
                    Ok(Some(record)) => records.push(record),
                    Ok(None) => {}
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    Err(e) => warn(e),
                }
            }
        }
        records.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(records)
    }
    fn key(id: &Identifier) -> (String, String) {
        let r = &id.resource;
        let uri = if cfg!(windows) && r.scheme == "file" {
            let mut normalized = r.clone();
            normalized.path = normalized.path.to_lowercase();
            normalized.uri()
        } else {
            r.uri()
        };
        (uri, id.type_id.clone())
    }
    fn location(&mut self, id: &Identifier) -> io::Result<PathBuf> {
        if !valid_scheme(&id.resource.scheme) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Invalid backup scheme",
            ));
        }
        if self.locations.is_none() {
            let mut paths = HashMap::new();
            for r in self.list()? {
                self.versions.add(r.path.clone(), None, None);
                paths.insert(Self::key(&r.id), r.path);
            }
            self.locations = Some(paths);
        }
        let key = Self::key(id);
        let known = self.locations.as_mut().unwrap();
        if let Some(p) = known.get(&key) {
            match header(p) {
                Ok((r, _)) if r.id.same(id) => return Ok(p.clone()),
                Err(e)
                    if !matches!(
                        e.kind(),
                        io::ErrorKind::NotFound | io::ErrorKind::InvalidData
                    ) =>
                {
                    return Err(e)
                }
                _ => {
                    self.versions.remove(p);
                }
            }
        }
        let folder = self.root.join(&id.resource.scheme);
        let hash = id.hash();
        for collision in 0u32.. {
            let p = folder.join(if collision == 0 {
                hash.clone()
            } else {
                format!("{hash}.{collision}")
            });
            match header(&p) {
                Ok((r, _)) if !r.id.same(id) => continue,
                Err(e) if e.kind() == io::ErrorKind::InvalidData => continue,
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {
                    known.insert(key, p.clone());
                    return Ok(p);
                }
            }
        }
        unreachable!()
    }
    pub fn backup(
        &mut self,
        id: &Identifier,
        version: Option<u64>,
        meta: Option<&Value>,
        body: impl FnOnce(&mut dyn Write) -> io::Result<()>,
    ) -> io::Result<bool> {
        let p = self.location(id)?;
        if self.versions.has(&p, version, meta) {
            return Ok(false);
        }
        let preamble = id.preamble(meta);
        if preamble.len() > 64 * 1024 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Backup header is too large",
            ));
        }
        crate::platform::atomic_write(&p, |w| {
            w.write_all(&preamble)?;
            body(w)
        })?;
        self.versions.add(p, version, meta);
        Ok(true)
    }
    pub fn resolve(&mut self, id: &Identifier) -> io::Result<Option<(Record, BufReader<File>)>> {
        let p = self.location(id)?;
        match header(&p) {
            Ok((r, file)) if r.id.same(id) => {
                self.versions.update(&p, r.meta.as_ref());
                Ok(Some((r, file)))
            }
            Ok(_) => Ok(None),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }
    pub fn discard(&mut self, id: &Identifier) -> io::Result<()> {
        let p = self.location(id)?;
        match fs::remove_file(&p) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        self.versions.remove(&p);
        if let Some(known) = &mut self.locations {
            known.remove(&Self::key(id));
        }
        Ok(())
    }
}
