// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// src/vs/editor/common/model/pieceTreeTextBuffer/{pieceTreeBase,pieceTreeTextBufferBuilder}.ts
use super::{
    core::Position,
    rb_tree::{Piece, Tree},
};
use std::io::{self, Write};
use std::ops::Range;

const AVERAGE_BUFFER_SIZE: usize = 65535;
#[derive(Clone)]
enum Units {
    Ascii(Vec<u8>),
    Wide(Vec<u16>),
}
#[derive(Clone)]
struct StringBuffer {
    units: Units,
    line_starts: Vec<u32>,
}
impl StringBuffer {
    fn new(text: &str) -> Self {
        let units = if text.is_ascii() {
            Units::Ascii(text.as_bytes().to_vec())
        } else {
            Units::Wide(text.encode_utf16().collect())
        };
        let mut buf = Self {
            units,
            line_starts: vec![0],
        };
        let mut i = 0;
        while i < buf.len() {
            let c = buf.get(i);
            i += 1;
            if c == 13 && i < buf.len() && buf.get(i) == 10 {
                i += 1;
            }
            if c == 10 || c == 13 {
                buf.line_starts.push(i as u32);
            }
        }
        buf
    }
    fn len(&self) -> usize {
        match &self.units {
            Units::Ascii(v) => v.len(),
            Units::Wide(v) => v.len(),
        }
    }
    fn get(&self, i: usize) -> u16 {
        match &self.units {
            Units::Ascii(v) => v[i] as u16,
            Units::Wide(v) => v[i],
        }
    }
    fn index(&self, offset: usize) -> usize {
        self.line_starts.partition_point(|&v| v as usize <= offset) - 1
    }
    fn append_to(&self, r: Range<usize>, out: &mut Vec<u16>) {
        match &self.units {
            Units::Ascii(v) => out.extend(v[r].iter().map(|&b| b as u16)),
            Units::Wide(v) => out.extend_from_slice(&v[r]),
        }
    }
}
use std::sync::Arc;
#[derive(Clone)]
pub struct PieceTree {
    tree: Tree,
    buffers: Vec<Arc<StringBuffer>>,
    pub bom: bool,
    pub eol: &'static str,
}
impl PieceTree {
    pub fn new(text: &str) -> Self {
        let (bom, text) = if let Some(t) = text.strip_prefix('\u{feff}') {
            (true, t)
        } else {
            (false, text)
        };
        let bytes = text.as_bytes();
        let mut i = 0;
        let (mut cr, mut lf, mut crlf) = (0, 0, 0);
        while i < bytes.len() {
            match bytes[i] {
                13 if bytes.get(i + 1) == Some(&10) => {
                    crlf += 1;
                    i += 1;
                }
                13 => cr += 1,
                10 => lf += 1,
                _ => {}
            }
            i += 1;
        }
        let eol = if cr + lf + crlf == 0 || cr + crlf > lf {
            "\r\n"
        } else {
            "\n"
        };
        let normalize = cr > 0 || (lf > 0 && eol == "\r\n") || (crlf > 0 && eol == "\n");
        let mut model = Self::empty(eol);
        model.bom = bom;
        let mut last = 0;
        let mut start = 0;
        while start < text.len() {
            let mut end = (start + AVERAGE_BUFFER_SIZE).min(text.len());
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            if end < text.len() && bytes[end - 1] == 13 && bytes[end] == 10 {
                end -= 1;
            }
            let chunk = &text[start..end];
            let normalized;
            let chunk = if normalize {
                normalized = normalize_eol(chunk, eol);
                normalized.as_str()
            } else {
                chunk
            };
            let buffer = model.buffers.len();
            model.buffers.push(Arc::new(StringBuffer::new(chunk)));
            let p = model.piece(buffer, 0, model.buffers[buffer].len());
            last = model.tree.insert_after(last, p);
            start = end;
        }
        model
    }
    fn empty(eol: &'static str) -> Self {
        Self {
            tree: Tree::default(),
            buffers: vec![Arc::new(StringBuffer {
                units: Units::Wide(vec![]),
                line_starts: vec![0],
            })],
            bom: false,
            eol,
        }
    }
    pub fn len(&self) -> usize {
        self.tree.totals(self.tree.root).0
    }
    pub fn is_empty(&self) -> bool {
        self.tree.root == 0
    }
    pub fn line_count(&self) -> usize {
        self.tree.totals(self.tree.root).1 + 1
    }
    fn piece(&self, buffer: usize, start: usize, end: usize) -> Piece {
        let b = &self.buffers[buffer];
        Piece {
            buffer,
            start,
            len: end - start,
            lf: b.index(end) - b.index(start),
        }
    }
    // nodeAt selects the piece on the right of an interior boundary.
    fn node_at(&self, mut offset: usize) -> (usize, usize) {
        let mut x = self.tree.root;
        while x != 0 {
            let n = self.tree.nodes[x];
            if offset < n.size_left {
                x = n.left;
            } else if offset < n.size_left + n.piece.len {
                return (x, offset - n.size_left);
            } else {
                offset -= n.size_left + n.piece.len;
                x = n.right;
            }
        }
        (0, 0)
    }
    pub fn unit(&self, offset: usize) -> Option<u16> {
        let (x, i) = self.node_at(offset);
        if x == 0 {
            return None;
        }
        let p = self.tree.nodes[x].piece;
        Some(self.buffers[p.buffer].get(p.start + i))
    }
    pub fn line_start(&self, line: usize) -> usize {
        if line <= 1 {
            return 0;
        }
        let mut remaining = line - 1;
        let mut accumulated = 0;
        let mut x = self.tree.root;
        while x != 0 {
            let n = self.tree.nodes[x];
            let p = n.piece;
            if remaining <= n.lf_left {
                x = n.left;
                continue;
            }
            remaining -= n.lf_left;
            accumulated += n.size_left;
            if remaining <= p.lf {
                let buf = &self.buffers[p.buffer];
                return accumulated
                    + (buf.line_starts[buf.index(p.start) + remaining] as usize - p.start);
            }
            remaining -= p.lf;
            accumulated += p.len;
            x = n.right;
        }
        accumulated
    }
    pub fn line_end(&self, line: usize) -> usize {
        if line >= self.line_count() {
            return self.len();
        }
        let mut end = self.line_start(line + 1);
        if end > 0 && self.unit(end - 1) == Some(10) {
            end -= 1;
        }
        if end > 0 && self.unit(end - 1) == Some(13) {
            end -= 1;
        }
        end
    }
    pub(crate) fn valid_cursor_offset(&self, offset: usize) -> usize {
        let offset = offset.min(self.len());
        let pos = self.position_at(offset);
        let offset = offset.min(self.line_end(pos.line));
        if offset > 0
            && self
                .unit(offset - 1)
                .is_some_and(|u| (0xd800..=0xdbff).contains(&u))
        {
            offset - 1
        } else {
            offset
        }
    }
    pub fn position_at(&self, offset: usize) -> Position {
        let offset = offset.min(self.len());
        let mut rest = offset;
        let mut lf = 0;
        let mut x = self.tree.root;
        while x != 0 {
            let n = self.tree.nodes[x];
            let p = n.piece;
            if rest < n.size_left {
                x = n.left;
                continue;
            }
            rest -= n.size_left;
            lf += n.lf_left;
            if rest <= p.len {
                let buf = &self.buffers[p.buffer];
                lf += buf.index(p.start + rest) - buf.index(p.start);
                break;
            }
            rest -= p.len;
            lf += p.lf;
            x = n.right;
        }
        Position::new(lf + 1, offset - self.line_start(lf + 1) + 1)
    }
    pub fn offset_at(&self, p: Position) -> usize {
        if p.line == 0 {
            return 0;
        }
        if p.line > self.line_count() {
            return self.len();
        }
        let line = p.line;
        (self.line_start(line) + p.column.saturating_sub(1)).min(self.line_end(line))
    }
    pub fn slice(&self, r: Range<usize>) -> Vec<u16> {
        let mut out = Vec::with_capacity(r.end.saturating_sub(r.start).min(self.len()));
        let (mut x, mut i) = self.node_at(r.start);
        let mut remaining = r.end.saturating_sub(r.start);
        while x != 0 && remaining > 0 {
            let p = self.tree.nodes[x].piece;
            let count = (p.len - i).min(remaining);
            self.buffers[p.buffer].append_to(p.start + i..p.start + i + count, &mut out);
            remaining -= count;
            x = self.tree.next(x);
            i = 0;
        }
        out
    }
    pub fn visit_lines(&self, r: Range<usize>, mut visit: impl FnMut(usize, &[u16]) -> bool) {
        let (mut node, mut inner) = self.node_at(r.start);
        let mut offset = r.start;
        let mut line_start = offset;
        let mut line = Vec::new();
        let mut chunk = Vec::new();
        while node != 0 && offset < r.end {
            let p = self.tree.nodes[node].piece;
            let n = (p.len - inner).min(r.end - offset);
            chunk.clear();
            self.buffers[p.buffer].append_to(p.start + inner..p.start + inner + n, &mut chunk);
            let mut start = 0;
            for (i, &u) in chunk.iter().enumerate() {
                if u == 10 {
                    line.extend_from_slice(&chunk[start..i]);
                    if line.last() == Some(&13) {
                        line.pop();
                    }
                    if !visit(line_start, &line) {
                        return;
                    }
                    line.clear();
                    start = i + 1;
                    line_start = offset + start;
                }
            }
            line.extend_from_slice(&chunk[start..]);
            offset += n;
            inner = 0;
            node = self.tree.next(node);
        }
        visit(line_start, &line);
    }
    pub fn text(&self) -> String {
        String::from_utf16_lossy(&self.slice(0..self.len()))
    }
    pub fn write_utf8(&self, mut writer: impl Write) -> io::Result<()> {
        if self.bom {
            writer.write_all(&[0xef, 0xbb, 0xbf])?;
        }
        let mut x = self.tree.leftmost(self.tree.root);
        // Edits validated by TextModel never split a Unicode scalar in the saved document.
        let mut pending = None;
        while x != 0 {
            let p = self.tree.nodes[x].piece;
            let b = &self.buffers[p.buffer];
            match &b.units {
                Units::Ascii(text) => {
                    if pending.take().is_some() {
                        writer.write_all("�".as_bytes())?;
                    }
                    for chunk in text[p.start..p.start + p.len].chunks(65536) {
                        writer.write_all(chunk)?;
                    }
                }
                Units::Wide(text) => {
                    for chunk in text[p.start..p.start + p.len].chunks(16384) {
                        let mut units = Vec::with_capacity(chunk.len() + 1);
                        units.extend(pending.take());
                        units.extend_from_slice(chunk);
                        if units.last().is_some_and(|u| (0xd800..=0xdbff).contains(u)) {
                            pending = units.pop();
                        }
                        writer.write_all(String::from_utf16_lossy(&units).as_bytes())?;
                    }
                }
            }
            x = self.tree.next(x);
        }
        if pending.is_some() {
            writer.write_all("�".as_bytes())?;
        }
        Ok(())
    }
    fn split_at(&mut self, offset: usize) -> usize {
        let (x, i) = self.node_at(offset);
        if x == 0 || i == 0 {
            return x;
        }
        let p = self.tree.nodes[x].piece;
        let left = self.piece(p.buffer, p.start, p.start + i);
        let right = self.piece(p.buffer, p.start + i, p.start + p.len);
        self.tree.set_piece(x, left);
        self.tree.insert_after(x, right)
    }
    fn append_units(&mut self, mut after: usize, units: &[u16]) {
        let mut rest = units;
        while !rest.is_empty() {
            let mut n = rest.len().min(AVERAGE_BUFFER_SIZE);
            if n < rest.len() && (rest[n - 1] == 13 || (0xd800..=0xdbff).contains(&rest[n - 1])) {
                n -= 1;
            }
            // Keep offsets within u32 for the change buffer's local line index.
            let buf = Arc::make_mut(&mut self.buffers[0]);
            let Units::Wide(values) = &mut buf.units else {
                unreachable!()
            };
            let start = values.len();
            values.extend_from_slice(&rest[..n]);
            let mut i = 0;
            while i < n {
                let c = rest[i];
                i += 1;
                if c == 13 && i < n && rest[i] == 10 {
                    i += 1;
                }
                if c == 10 || c == 13 {
                    buf.line_starts.push((start + i) as u32);
                }
            }
            let piece = self.piece(0, start, start + n);
            if after != 0 {
                let old = self.tree.nodes[after].piece;
                if old.buffer == 0
                    && old.start + old.len == start
                    && old.len + n <= AVERAGE_BUFFER_SIZE
                {
                    self.tree.set_piece(
                        after,
                        Piece {
                            len: old.len + n,
                            lf: old.lf + piece.lf,
                            ..old
                        },
                    );
                    rest = &rest[n..];
                    continue;
                }
            }
            after = self.tree.insert_after(after, piece);
            rest = &rest[n..];
        }
    }
    pub fn replace(&mut self, range: Range<usize>, value: &[u16]) {
        if self.is_empty() && value.is_empty() {
            return;
        }
        assert!(range.start <= range.end && range.end <= self.len());
        if range.is_empty() && value.is_empty() {
            return;
        }
        // Keep a CRLF in a single piece, including CR/LF pairs formed across old boundaries.
        let mut start = range.start;
        let mut end = range.end;
        let left = start > 0 && self.unit(start - 1) == Some(13);
        let right = self.unit(end) == Some(10);
        let joined;
        let units = if left || right {
            let mut local = Vec::with_capacity(value.len() + 2);
            if left {
                start -= 1;
                local.push(13);
            }
            local.extend_from_slice(value);
            if right {
                end += 1;
                local.push(10);
            }
            joined = local;
            &joined[..]
        } else {
            value
        };
        let stop = self.split_at(end);
        let mut x = self.split_at(start);
        while x != stop {
            let next = self.tree.next(x);
            self.tree.delete(x);
            x = next;
        }
        let after = if start == 0 {
            0
        } else {
            self.node_at(start - 1).0
        };
        self.append_units(after, units);
    }
}
pub fn normalize_eol(text: &str, eol: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            out.push_str(eol);
        } else if c == '\n' {
            out.push_str(eol);
        } else {
            out.push(c);
        }
    }
    out
}
#[cfg(test)]
mod invariants {
    use super::*;
    fn check(tree: &Tree, x: usize, parent: usize) -> (usize, usize, usize) {
        if x == 0 {
            return (0, 0, 1);
        }
        let n = tree.nodes[x];
        assert_eq!(n.parent, parent);
        let (ll, lf, lb) = check(tree, n.left, x);
        let (rl, rf, rb) = check(tree, n.right, x);
        assert_eq!(lb, rb);
        assert_eq!((n.size_left, n.lf_left), (ll, lf));
        if n.red {
            assert!(!tree.nodes[n.left].red && !tree.nodes[n.right].red);
        }
        (
            ll + rl + n.piece.len,
            lf + rf + n.piece.lf,
            lb + usize::from(!n.red),
        )
    }
    #[test]
    fn rb_rotations_and_metadata_under_edits() {
        let mut tree = PieceTree::new("");
        let mut plain = vec![];
        let mut seed = 0x661626d0u32;
        let mut draw = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            seed as usize
        };
        for _ in 0..5000 {
            let a = draw() % (plain.len() + 1);
            let z = (a + draw() % 7).min(plain.len());
            let symbols = [0x61u16, 0x62, 13, 10, 0x4e2d, 0xd83d, 0xde03];
            let text: Vec<u16> = (0..(draw() % 9))
                .map(|_| symbols[draw() % symbols.len()])
                .collect();
            tree.replace(a..z, &text);
            plain.splice(a..z, text);
            assert!(!tree.tree.nodes[tree.tree.root].red);
            let (len, lf, _) = check(&tree.tree, tree.tree.root, 0);
            assert_eq!(len, plain.len());
            let mut starts = vec![0];
            let mut i = 0;
            while i < plain.len() {
                let c = plain[i];
                i += 1;
                if c == 13 && plain.get(i) == Some(&10) {
                    i += 1
                }
                if c == 13 || c == 10 {
                    starts.push(i);
                }
            }
            assert_eq!(lf + 1, starts.len());
            assert_eq!(tree.slice(0..tree.len()), plain);
            for (i, offset) in starts.into_iter().enumerate() {
                assert_eq!(tree.line_start(i + 1), offset);
            }
        }
    }
}
