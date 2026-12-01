// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// src/vs/workbench/services/search/node/ripgrepTextSearchEngine.ts:
// getRgArgs, IRgMessage and ripgrep UTF-8 byte columns -> editor UTF-16 positions.
use crate::{
    editor::{
        core::Position,
        search::{multiline, SearchOptions},
    },
    platform::command,
};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, HashSet},
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
fn base(root: &Path, include: &str, exclude: &str) -> Command {
    let binary = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.join("rg.exe")))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| "rg".into());
    let mut cmd = command(binary);
    cmd.current_dir(root).args([
        "--hidden",
        "--no-config",
        "--no-require-git",
        "--color",
        "never",
    ]);
    // Split filters on commas outside brace expressions, as splitGlobAware does.
    for (list, negative) in [(include, false), (exclude, true)] {
        let mut depth = 0;
        let mut from = 0;
        for (i, ch) in list.char_indices().chain([(list.len(), ',')]) {
            match ch {
                '{' => depth += 1,
                '}' => depth -= 1,
                ',' if depth == 0 => {
                    let raw = list[from..i].trim();
                    from = i + 1;
                    if raw.is_empty() {
                        continue;
                    }
                    let anchored = raw.starts_with("./");
                    let g = raw.trim_start_matches("./").trim_end_matches('/');
                    let prefix = if negative { "!" } else { "" };
                    let pat = if anchored {
                        format!("/{g}")
                    } else if g.contains('/') {
                        format!("**/{g}")
                    } else {
                        g.into()
                    };
                    cmd.arg("--glob").arg(format!("{prefix}{pat}"));
                    if !g.contains(['*', '?', '[', '{']) {
                        cmd.arg("--glob").arg(format!("{prefix}{pat}/**"));
                    }
                }
                _ => {}
            }
        }
    }
    cmd.args(["--glob", "!.git", "--glob", "!.svn", "--glob", "!.hg"]);
    cmd
}
pub fn files(root: &Path, include: &str, exclude: &str) -> Result<HashSet<PathBuf>, String> {
    let out = base(root, include, exclude)
        .args(["--files", "--null", "--", "."])
        .output()
        .map_err(|e| format!("ripgrep: {e}"))?;
    if !out.status.success() && out.status.code() != Some(1) {
        return Err(String::from_utf8_lossy(&out.stderr).into());
    }
    Ok(out
        .stdout
        .split(|&b| b == 0)
        .filter(|b| !b.is_empty())
        .filter_map(|b| root.join(std::str::from_utf8(b).ok()?).canonicalize().ok())
        .filter(|p| p.starts_with(root))
        .collect())
}
fn normalize_pattern(source: &str) -> String {
    let mut result = String::new();
    let mut chars = source.chars().peekable();
    let mut class = false;
    let mut lookbehind = vec![];
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                let Some(next) = chars.next() else {
                    result.push(c);
                    break;
                };
                if next == 'u' {
                    let mut probe = chars.clone();
                    let braces = probe.peek() == Some(&'{');
                    if braces {
                        probe.next();
                    }
                    let hex: String = probe.by_ref().take(4).collect();
                    if hex.len() == 4
                        && hex.bytes().all(|b| b.is_ascii_hexdigit())
                        && (!braces || probe.next() == Some('}'))
                    {
                        result += &format!("\\x{{{hex}}}");
                        chars = probe;
                        continue;
                    }
                }
                if next == 'n' && !class && !lookbehind.contains(&true) {
                    result += if matches!(chars.peek(), Some('+' | '*' | '?' | '{')) {
                        "(?:\\r?\\n)"
                    } else {
                        "\\r?\\n"
                    };
                } else {
                    result.push('\\');
                    result.push(next);
                }
            }
            '\n' => result += "\\r?\\n",
            '[' => {
                class = true;
                result.push(c)
            }
            ']' => {
                class = false;
                result.push(c)
            }
            '(' if !class => {
                let ahead: String = chars.clone().take(3).collect();
                lookbehind.push(ahead == "?<=" || ahead == "?<!");
                result.push(c)
            }
            ')' if !class => {
                lookbehind.pop();
                result.push(c)
            }
            _ => result.push(c),
        }
    }
    result
}
pub struct DiskMatch {
    pub start: Position,
    pub end: Position,
    pub text: String,
}
#[derive(Deserialize)]
struct Message {
    #[serde(rename = "type")]
    kind: String,
    data: serde_json::Value,
}
fn advance(mut pos: Position, text: &str) -> Position {
    for c in text.chars() {
        if c == '\n' {
            pos.line += 1;
            pos.column = 1;
        } else {
            pos.column += c.len_utf16();
        }
    }
    pos
}
pub fn matches(
    root: &Path,
    opts: &SearchOptions,
    include: &str,
    exclude: &str,
    open: &HashSet<PathBuf>,
    limit: usize,
) -> Result<(BTreeMap<PathBuf, Vec<DiskMatch>>, bool), String> {
    let mut cmd = base(root, include, exclude);
    cmd.args([
        "--json",
        "--crlf",
        if opts.case {
            "--case-sensitive"
        } else {
            "--ignore-case"
        },
    ]);
    let multi = multiline(&opts.query, opts.regex);
    if opts.word {
        cmd.arg("--word-regexp");
    }
    if opts.regex {
        cmd.args(["--engine", "auto", "--regexp"])
            .arg(normalize_pattern(&opts.query));
    } else if multi {
        let escaped = opts.query.chars().fold(String::new(), |mut s, c| {
            if "\\.^$|?*+()[]{}".contains(c) {
                s.push('\\');
            }
            s.push(c);
            s
        });
        cmd.arg("--regexp").arg(normalize_pattern(&escaped));
    } else {
        cmd.arg("--fixed-strings").arg("--regexp").arg(&opts.query);
    }
    if multi {
        cmd.arg("--multiline");
    }
    let mut child = cmd
        .args(["--", "."])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("ripgrep: {e}"))?;
    let stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let err_thread = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stderr.read_to_string(&mut text);
        text
    });
    let mut results = BTreeMap::<PathBuf, Vec<DiskMatch>>::new();
    let mut count = 0;
    let parse = (|| -> Result<bool, String> {
        for line in BufReader::new(stdout).lines() {
            let message: Message = serde_json::from_str(&line.map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
            if message.kind != "match" {
                continue;
            }
            let d = message.data;
            let Some(name) = d["path"]["text"].as_str() else {
                continue;
            };
            let Ok(path) = root.join(name).canonicalize() else {
                continue;
            };
            if !path.starts_with(root) || open.contains(&path) {
                continue;
            }
            let Some(text) = d["lines"]["text"].as_str() else {
                continue;
            };
            let Some(submatches) = d["submatches"].as_array() else {
                continue;
            };
            let mut pos = Position::new(d["line_number"].as_u64().unwrap_or(1) as usize, 1);
            let mut at = 0;
            for sub in submatches {
                if count >= limit {
                    return Ok(true);
                }
                let a = sub["start"].as_u64().ok_or("Missing ripgrep match start")? as usize;
                let b = sub["end"].as_u64().ok_or("Missing ripgrep match end")? as usize;
                let matched = text.get(a..b).ok_or("Invalid ripgrep byte range")?;
                let start = advance(pos, text.get(at..a).ok_or("Unordered ripgrep matches")?);
                let end = advance(start, matched);
                results.entry(path.clone()).or_default().push(DiskMatch {
                    start,
                    end,
                    text: matched.to_owned(),
                });
                pos = end;
                at = b;
                count += 1;
            }
        }
        Ok(false)
    })();
    if !matches!(parse, Ok(false)) {
        let _ = child.kill();
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let stderr = err_thread.join().unwrap_or_default();
    let truncated = parse?;
    if !truncated && !status.success() && status.code() != Some(1) {
        return Err(stderr);
    }
    Ok((results, truncated))
}
