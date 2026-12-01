// Copyright (c) Microsoft Corporation. MIT license.
// Built-in VS Code language registry, file-association detection, language configurations,
// and TextMate grammar bundle synced from pinned microsoft/vscode.
use regress::Regex;
use serde::Deserialize;
use serde_json::Value;
use std::{collections::HashMap, io::Read, path::Path, sync::LazyLock};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawLanguage {
    id: String,
    label: String,
    #[serde(default)]
    aliases: Vec<String>,
    #[serde(default)]
    extensions: Vec<String>,
    #[serde(default)]
    filenames: Vec<String>,
    #[serde(default)]
    filename_patterns: Vec<String>,
    #[serde(default)]
    first_line: Option<String>,
    #[serde(default)]
    grammar: Option<String>,
    #[serde(default)]
    hidden: bool,
    #[serde(default)]
    config: Value,
}

pub struct LanguageInfo {
    pub index: usize,
    pub id: String,
    pub label: String,
    pub aliases: Vec<String>,
    pub extensions: Vec<String>,
    pub filenames: Vec<String>,
    pub filename_patterns: Vec<String>,
    first_line: Option<Regex>,
    pub grammar: Option<String>,
    pub hidden: bool,
    pub config: Value,
}

struct Registry {
    items: Vec<LanguageInfo>,
    by_id: HashMap<String, usize>,
    plaintext: usize,
}

static REGISTRY: LazyLock<Registry> = LazyLock::new(|| {
    let raw: Vec<RawLanguage> =
        serde_json::from_str(include_str!("../assets/languages.json")).expect("languages.json");
    let mut items = Vec::with_capacity(raw.len());
    let mut by_id = HashMap::with_capacity(raw.len());
    let mut plaintext = 0;
    for (index, r) in raw.into_iter().enumerate() {
        if r.id == "plaintext" {
            plaintext = index;
        }
        by_id.insert(r.id.clone(), index);
        let first_line = r.first_line.as_deref().and_then(|s| Regex::new(s).ok());
        items.push(LanguageInfo {
            index,
            id: r.id,
            label: r.label,
            aliases: r.aliases,
            extensions: r
                .extensions
                .into_iter()
                .map(|s| s.to_ascii_lowercase())
                .collect(),
            filenames: r
                .filenames
                .into_iter()
                .map(|s| s.to_ascii_lowercase())
                .collect(),
            filename_patterns: r
                .filename_patterns
                .into_iter()
                .map(|s| s.to_ascii_lowercase())
                .collect(),
            first_line,
            grammar: r.grammar,
            hidden: r.hidden,
            config: r.config,
        });
    }
    Registry {
        items,
        by_id,
        plaintext,
    }
});

pub fn all() -> &'static [LanguageInfo] {
    &REGISTRY.items
}

pub fn plaintext() -> &'static LanguageInfo {
    &REGISTRY.items[REGISTRY.plaintext]
}

pub fn canonical_id(id: &str) -> &str {
    match id {
        "" => "plaintext",
        "rs" => "rust",
        other => other,
    }
}

pub fn by_id(id: &str) -> Option<&'static LanguageInfo> {
    let id = canonical_id(id);
    REGISTRY.by_id.get(id).and_then(|&i| REGISTRY.items.get(i))
}

fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0, 0);
    let (mut star, mut match_ti) = (None, 0);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            match_ti = ti;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            match_ti += 1;
            ti = match_ti;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

pub fn detect(path: Option<&Path>, first_line: Option<&str>) -> &'static LanguageInfo {
    let items = all();
    if let Some(name) = path
        .and_then(Path::file_name)
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
    {
        if let Some(lang) = items
            .iter()
            .find(|l| !l.hidden && l.filenames.iter().any(|f| f == &name))
        {
            return lang;
        }
        if let Some(lang) = items
            .iter()
            .find(|l| !l.hidden && l.filename_patterns.iter().any(|p| glob_match(p, &name)))
        {
            return lang;
        }
        let mut best: Option<(usize, &LanguageInfo)> = None;
        for lang in items.iter().filter(|l| !l.hidden) {
            for ext in &lang.extensions {
                if name.ends_with(ext.as_str()) && best.is_none_or(|(len, _)| ext.len() > len) {
                    best = Some((ext.len(), lang));
                }
            }
        }
        if let Some((_, lang)) = best {
            return lang;
        }
    }
    if let Some(line) = first_line {
        let probe = if line.len() > 1024 {
            &line[..line.floor_char_boundary(1024)]
        } else {
            line
        };
        if let Some(lang) = items.iter().find(|l| {
            !l.hidden
                && l.first_line
                    .as_ref()
                    .is_some_and(|re| re.find(probe).is_some())
        }) {
            return lang;
        }
    }
    plaintext()
}

/// Decompress the bundled VS Code TextMate grammars into `(name, raw_json)` pairs.
pub fn grammars() -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut decoder =
        flate2::read::ZlibDecoder::new(include_bytes!("../assets/grammars.zlib").as_slice());
    let mut raw = Vec::new();
    decoder.read_to_end(&mut raw).map_err(|e| e.to_string())?;
    let map: serde_json::Map<String, Value> =
        serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    let mut out = Vec::with_capacity(map.len());
    for (name, value) in map {
        let bytes = serde_json::to_vec(&value).map_err(|e| e.to_string())?;
        out.push((name, bytes));
    }
    Ok(out)
}
