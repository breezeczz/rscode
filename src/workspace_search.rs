// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// workbench/services/search/node/ripgrepTextSearchEngine.ts and search view results.
use crate::{
    editor::search::{edit_for, Hit, Search, SearchOptions},
    platform::Document,
};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Revision {
    Disk(u64),
    Open(u64, u64),
}
#[derive(Clone, Debug)]
pub struct FileMatches {
    pub path: PathBuf,
    pub revision: Revision,
    pub hits: Vec<Hit>,
    pub lines: Vec<(usize, String)>,
}
pub struct Preview {
    pub files: Vec<FileMatches>,
    pub options: SearchOptions,
    pub truncated: bool,
}
pub type OpenBuffers = HashMap<PathBuf, (u64, u64, crate::editor::piece_tree::PieceTree)>;
pub fn search(
    root: &Path,
    opts: SearchOptions,
    include: &str,
    exclude: &str,
    mut open: OpenBuffers,
) -> Result<Preview, String> {
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let matcher = Search::compile(&opts)?;
    let open_paths = open.keys().cloned().collect();
    let (mut disk, mut truncated) =
        crate::ripgrep::matches(&root, &opts, include, exclude, &open_paths, 20001)?;
    let mut candidates: Vec<_> = disk.keys().cloned().collect();
    if !open.is_empty() {
        let available = crate::ripgrep::files(&root, include, exclude)?;
        candidates.extend(open.keys().filter(|p| available.contains(*p)).cloned());
    }
    candidates.sort();
    let mut files = Vec::new();
    let mut remaining = 20000;
    for path in candidates {
        let (buffer, revision, hits) = if let Some((identity, version, buffer)) = open.remove(&path)
        {
            let hits = matcher.find(&buffer, 0..buffer.len(), remaining + 1);
            (buffer, Revision::Open(identity, version), hits)
        } else {
            let doc = Document::open(&path)?;
            let buffer = doc.model.buffer;
            let mut hits = Vec::new();
            let candidates = disk.remove(&path).unwrap_or_default();
            let mut captures = if opts.regex {
                matcher
                    .find(&buffer, 0..buffer.len(), 20001)
                    .into_iter()
                    .map(|h| ((h.range.start, h.range.end), h.groups))
                    .collect::<HashMap<_, _>>()
            } else {
                HashMap::new()
            };
            for h in candidates {
                let a = buffer.offset_at(h.start);
                let b = buffer.offset_at(h.end);
                let raw = String::from_utf16_lossy(&buffer.slice(a..b));
                let expected = crate::editor::piece_tree::normalize_eol(&h.text, buffer.eol);
                if raw != expected {
                    return Err(format!("{} changed during search", path.display()));
                }
                let groups = captures.remove(&(a, b)).unwrap_or_else(|| vec![h.text]);
                hits.push(Hit {
                    range: a..b,
                    groups,
                });
            }
            (buffer, Revision::Disk(doc.stamp.unwrap()), hits)
        };
        let mut hits = hits;
        if hits.len() > remaining {
            hits.truncate(remaining);
            truncated = true;
        }
        if !hits.is_empty() {
            let lines = hits
                .iter()
                .map(|h| {
                    let pos = buffer.position_at(h.range.start);
                    let start = buffer.line_start(pos.line);
                    let from = start.max(h.range.start.saturating_sub(40));
                    let end = buffer.line_end(pos.line).min(from + 160);
                    (pos.line, String::from_utf16_lossy(&buffer.slice(from..end)))
                })
                .collect();
            remaining -= hits.len();
            files.push(FileMatches {
                path,
                revision,
                hits,
                lines,
            });
        }
        if remaining == 0 && truncated {
            break;
        }
    }
    Ok(Preview {
        files,
        options: opts,
        truncated,
    })
}
pub fn replace_file(
    doc: &mut Document,
    file: &FileMatches,
    opts: &SearchOptions,
    replacement: &str,
) -> Result<(), String> {
    let current = match file.revision {
        Revision::Disk(h) => doc.stamp == Some(h) && !doc.model.dirty(),
        Revision::Open(identity, v) => doc.model.identity == identity && doc.model.version == v,
    };
    if !current {
        return Err("File changed since the search preview".into());
    }
    let edits = file
        .hits
        .iter()
        .map(|h| edit_for(h, replacement, opts, doc.model.buffer.eol))
        .collect();
    doc.model.apply(edits, false)?;
    doc.model.cursors.truncate(1);
    Ok(())
}
