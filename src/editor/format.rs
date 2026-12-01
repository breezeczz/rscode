// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// microsoft/node-jsonc-parser 4.0.0-next.1, impl/format.ts, whole-document JSON path.
use super::{
    model::{Edit, TextModel},
    piece_tree::normalize_eol,
};
use serde::Deserialize;
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Object,
    Array,
    EndObject,
    EndArray,
    Comma,
    Colon,
    Value,
}
pub fn json_edits(source: &str, eol: &str) -> Result<Vec<Edit>, String> {
    json_edits_with_options(source, eol, 4, true)
}
pub fn json_edits_with_options(
    source: &str,
    eol: &str,
    indent: usize,
    spaces: bool,
) -> Result<Vec<Edit>, String> {
    let indent = indent.max(1);
    let unit = if spaces {
        " ".repeat(indent)
    } else {
        "\t".into()
    };
    let mut validator = serde_json::Deserializer::from_str(source);
    serde::de::IgnoredAny::deserialize(&mut validator).map_err(|e| e.to_string())?;
    validator.end().map_err(|e| e.to_string())?;
    let b = source.as_bytes();
    let mut edits = Vec::new();
    let mut prev_byte = 0;
    let mut prev_unit = 0;
    let initial = source
        .chars()
        .take_while(|c| matches!(c, ' ' | '\t'))
        .map(|c| if c == '\t' { indent } else { 1 })
        .sum::<usize>()
        / indent;
    let mut i = 0;
    let mut first = None;
    let mut level = initial;
    while i < b.len() {
        if b[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        let start = i;
        let token = match b[i] {
            b'{' => Kind::Object,
            b'}' => Kind::EndObject,
            b'[' => Kind::Array,
            b']' => Kind::EndArray,
            b',' => Kind::Comma,
            b':' => Kind::Colon,
            _ => Kind::Value,
        };
        if b[i] == b'"' {
            i += 1;
            while i < b.len() {
                let c = b[i];
                i += 1;
                if c == b'\\' {
                    i += 1;
                } else if c == b'"' {
                    break;
                }
            }
        } else if token == Kind::Value {
            while i < b.len() && !b[i].is_ascii_whitespace() && !b",]}".contains(&b[i]) {
                i += 1;
            }
        } else {
            i += 1;
        }
        let empty = matches!(
            (first, token),
            (Some(Kind::Object), Kind::EndObject) | (Some(Kind::Array), Kind::EndArray)
        );
        let closing = matches!(token, Kind::EndObject | Kind::EndArray);
        if closing && !empty {
            level = level.saturating_sub(1);
        }
        let opening = matches!(first, Some(Kind::Object | Kind::Array));
        if opening && !empty {
            level += 1;
        }
        let whitespace = if first.is_none() {
            unit.repeat(initial)
        } else if !empty && (closing || opening || first == Some(Kind::Comma)) {
            format!("{eol}{}", unit.repeat(level))
        } else if first == Some(Kind::Colon) {
            " ".into()
        } else {
            String::new()
        };
        let gap = &source[prev_byte..start];
        let start_unit = prev_unit + gap.encode_utf16().count();
        if gap != whitespace {
            edits.push(Edit {
                range: prev_unit..start_unit,
                text: whitespace.encode_utf16().collect(),
            });
        }
        prev_byte = i;
        prev_unit = start_unit + source[start..i].encode_utf16().count();
        first = Some(token);
    }
    if prev_byte < b.len() {
        edits.push(Edit {
            range: prev_unit..prev_unit + source[prev_byte..].encode_utf16().count(),
            text: vec![],
        });
    }
    Ok(edits)
}
pub fn json(source: &str, eol: &str) -> Result<String, String> {
    let mut units: Vec<u16> = source.encode_utf16().collect();
    for e in json_edits(source, eol)?.into_iter().rev() {
        units.splice(e.range, e.text);
    }
    Ok(String::from_utf16_lossy(&units))
}
pub enum FormatResult {
    Document(String),
    Edits(Vec<Edit>),
}
pub fn apply_result(
    model: &mut TextModel,
    version: u64,
    result: FormatResult,
) -> Result<(), String> {
    match result {
        FormatResult::Document(s) => apply_formatted(model, version, &s),
        FormatResult::Edits(edits) => {
            if version != model.version {
                return Err("Document changed while formatting".into());
            }
            if edits.is_empty() {
                return Ok(());
            }
            let mut cursors = model.cursors.clone();
            let map = |offset: usize| {
                let mut delta = 0isize;
                for e in &edits {
                    if offset < e.range.start {
                        break;
                    }
                    if offset < e.range.end {
                        return e.range.start.checked_add_signed(delta).unwrap() + e.text.len();
                    }
                    delta += e.text.len() as isize - e.range.len() as isize;
                }
                offset.checked_add_signed(delta).unwrap()
            };
            for c in &mut cursors {
                c.anchor = map(c.anchor);
                c.active = map(c.active);
            }
            model.apply(edits, false)?;
            model.cursors = cursors;
            model.record_final_selection();
            Ok(())
        }
    }
}
pub fn apply_formatted(model: &mut TextModel, version: u64, text: &str) -> Result<(), String> {
    if model.version != version {
        return Err("Document changed while formatting".into());
    }
    let old = model.buffer.slice(0..model.buffer.len());
    let new: Vec<_> = normalize_eol(text, model.buffer.eol)
        .encode_utf16()
        .collect();
    let mut prefix = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    if prefix == old.len() && prefix == new.len() {
        return Ok(());
    }
    if prefix > 0 && (0xd800..=0xdbff).contains(&old[prefix - 1]) {
        prefix -= 1;
    }
    let mut suffix = old[prefix..]
        .iter()
        .rev()
        .zip(new[prefix..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    if suffix > 0 && (0xdc00..=0xdfff).contains(&old[old.len() - suffix]) {
        suffix -= 1;
    }
    let positions: Vec<_> = model
        .cursors
        .iter()
        .map(|c| {
            (
                model.buffer.position_at(c.anchor),
                model.buffer.position_at(c.active),
            )
        })
        .collect();
    model.apply(
        vec![Edit {
            range: prefix..old.len() - suffix,
            text: new[prefix..new.len() - suffix].to_vec(),
        }],
        false,
    )?;
    model.cursors = positions
        .into_iter()
        .map(|(a, b)| super::model::Cursor {
            anchor: model.buffer.offset_at(a),
            active: model.buffer.offset_at(b),
        })
        .collect();
    model.record_final_selection();
    Ok(())
}

fn indent_unit(indent: usize, spaces: bool) -> String {
    if spaces {
        " ".repeat(indent.max(1))
    } else {
        "\t".into()
    }
}

/// Format JSON / JSONC using the token-based `microsoft/node-jsonc-parser` algorithm (`impl/format.ts`).
/// Handles comments, trailing commas, multiple root JSON values (separated by spaces, commas, or
/// newlines), and partial/malformed fragments without aborting valid regions.
pub fn jsonc_edits_with_options(
    source: &str,
    eol: &str,
    indent: usize,
    spaces: bool,
) -> Result<Vec<Edit>, String> {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Kind {
        OpenBrace,
        CloseBrace,
        OpenBracket,
        CloseBracket,
        Comma,
        Colon,
        Null,
        True,
        False,
        String,
        Number,
        LineComment,
        BlockComment,
        LineBreak,
        Trivia,
        Unknown,
        Eof,
    }
    struct Scanner {
        u: Vec<u16>,
        pos: usize,
        token_offset: usize,
        token_len: usize,
        error: bool,
    }
    impl Scanner {
        fn is_ws(c: u16) -> bool {
            matches!(c, 0x20 | 0x09 | 0x0B | 0x0C | 0xA0 | 0xFEFF)
        }
        fn is_eol(c: u16) -> bool {
            matches!(c, 0x0A | 0x0D)
        }
        fn is_digit(c: u16) -> bool {
            (0x30..=0x39).contains(&c)
        }
        fn is_hex(c: u16) -> bool {
            Self::is_digit(c) || (0x41..=0x46).contains(&c) || (0x61..=0x66).contains(&c)
        }
        fn scan(&mut self) -> Kind {
            self.token_offset = self.pos;
            self.error = false;
            let len = self.u.len();
            if self.pos >= len {
                self.token_len = 0;
                return Kind::Eof;
            }
            let c = self.u[self.pos];
            if Self::is_ws(c) {
                self.pos += 1;
                while self.pos < len && Self::is_ws(self.u[self.pos]) {
                    self.pos += 1;
                }
                self.token_len = self.pos - self.token_offset;
                return Kind::Trivia;
            }
            if Self::is_eol(c) {
                self.pos += 1;
                if c == 0x0D && self.pos < len && self.u[self.pos] == 0x0A {
                    self.pos += 1;
                }
                self.token_len = self.pos - self.token_offset;
                return Kind::LineBreak;
            }
            let kind = match c {
                0x7B => {
                    self.pos += 1;
                    Kind::OpenBrace
                }
                0x7D => {
                    self.pos += 1;
                    Kind::CloseBrace
                }
                0x5B => {
                    self.pos += 1;
                    Kind::OpenBracket
                }
                0x5D => {
                    self.pos += 1;
                    Kind::CloseBracket
                }
                0x3A => {
                    self.pos += 1;
                    Kind::Colon
                }
                0x2C => {
                    self.pos += 1;
                    Kind::Comma
                }
                0x22 => {
                    self.pos += 1;
                    let mut closed = false;
                    while self.pos < len {
                        let ch = self.u[self.pos];
                        if ch == 0x22 {
                            self.pos += 1;
                            closed = true;
                            break;
                        }
                        if ch == 0x5C {
                            self.pos += 1;
                            if self.pos >= len {
                                self.error = true;
                                break;
                            }
                            let esc = self.u[self.pos];
                            self.pos += 1;
                            if esc == 0x75 {
                                for _ in 0..4 {
                                    if self.pos < len && Self::is_hex(self.u[self.pos]) {
                                        self.pos += 1;
                                    } else {
                                        self.error = true;
                                        break;
                                    }
                                }
                            } else if !matches!(
                                esc,
                                0x22 | 0x5C | 0x2F | 0x62 | 0x66 | 0x6E | 0x72 | 0x74
                            ) {
                                self.error = true;
                            }
                        } else if Self::is_eol(ch) {
                            self.error = true;
                            break;
                        } else {
                            if ch < 0x20 {
                                self.error = true;
                            }
                            self.pos += 1;
                        }
                    }
                    if !closed {
                        self.error = true;
                    }
                    Kind::String
                }
                0x2F if self.pos + 1 < len && self.u[self.pos + 1] == 0x2F => {
                    self.pos += 2;
                    while self.pos < len && !Self::is_eol(self.u[self.pos]) {
                        self.pos += 1;
                    }
                    Kind::LineComment
                }
                0x2F if self.pos + 1 < len && self.u[self.pos + 1] == 0x2A => {
                    self.pos += 2;
                    let mut closed = false;
                    while self.pos + 1 < len {
                        if self.u[self.pos] == 0x2A && self.u[self.pos + 1] == 0x2F {
                            self.pos += 2;
                            closed = true;
                            break;
                        }
                        self.pos += 1;
                    }
                    if !closed {
                        self.pos = len;
                        self.error = true;
                    }
                    Kind::BlockComment
                }
                0x2D | 0x30..=0x39 => {
                    if c == 0x2D {
                        self.pos += 1;
                        if self.pos >= len || !Self::is_digit(self.u[self.pos]) {
                            self.error = true;
                            self.token_len = self.pos - self.token_offset;
                            return Kind::Unknown;
                        }
                    }
                    if self.u[self.pos] == 0x30 {
                        self.pos += 1;
                    } else {
                        while self.pos < len && Self::is_digit(self.u[self.pos]) {
                            self.pos += 1;
                        }
                    }
                    if self.pos < len && self.u[self.pos] == 0x2E {
                        self.pos += 1;
                        if self.pos >= len || !Self::is_digit(self.u[self.pos]) {
                            self.error = true;
                        } else {
                            while self.pos < len && Self::is_digit(self.u[self.pos]) {
                                self.pos += 1;
                            }
                        }
                    }
                    if self.pos < len && matches!(self.u[self.pos], 0x65 | 0x45) {
                        self.pos += 1;
                        if self.pos < len && matches!(self.u[self.pos], 0x2B | 0x2D) {
                            self.pos += 1;
                        }
                        if self.pos >= len || !Self::is_digit(self.u[self.pos]) {
                            self.error = true;
                        } else {
                            while self.pos < len && Self::is_digit(self.u[self.pos]) {
                                self.pos += 1;
                            }
                        }
                    }
                    Kind::Number
                }
                _ => {
                    self.pos += 1;
                    while self.pos < len {
                        let ch = self.u[self.pos];
                        if Self::is_ws(ch)
                            || Self::is_eol(ch)
                            || matches!(ch, 0x7B | 0x7D | 0x5B | 0x5D | 0x3A | 0x2C | 0x22 | 0x2F)
                        {
                            break;
                        }
                        self.pos += 1;
                    }
                    let slice = &self.u[self.token_offset..self.pos];
                    if slice == [0x74, 0x72, 0x75, 0x65] {
                        Kind::True
                    } else if slice == [0x66, 0x61, 0x6C, 0x73, 0x65] {
                        Kind::False
                    } else if slice == [0x6E, 0x75, 0x6C, 0x6C] {
                        Kind::Null
                    } else {
                        Kind::Unknown
                    }
                }
            };
            self.token_len = self.pos - self.token_offset;
            kind
        }
    }

    let units: Vec<u16> = source.encode_utf16().collect();
    let format_start = usize::from(units.first() == Some(&0xFEFF));
    let indent_val = indent_unit(indent, spaces);
    let mut scanner = Scanner {
        u: units,
        pos: format_start,
        token_offset: format_start,
        token_len: 0,
        error: false,
    };
    let mut number_line_breaks = 0usize;
    let mut indent_level = 0usize;
    let mut has_error = false;
    let mut edits: Vec<Edit> = Vec::new();

    let scan_next =
        |scanner: &mut Scanner, number_line_breaks: &mut usize, has_error: &mut bool| -> Kind {
            let mut token = scanner.scan();
            *number_line_breaks = 0;
            while matches!(token, Kind::Trivia | Kind::LineBreak) {
                if token == Kind::LineBreak {
                    *number_line_breaks = 1;
                }
                token = scanner.scan();
            }
            *has_error = token == Kind::Unknown || scanner.error;
            token
        };

    let add_edit = |edits: &mut Vec<Edit>,
                    units: &[u16],
                    has_error: bool,
                    text: &str,
                    start: usize,
                    end: usize| {
        if has_error {
            return;
        }
        let encoded: Vec<u16> = text.encode_utf16().collect();
        if units[start..end] != encoded[..] {
            edits.push(Edit {
                range: start..end,
                text: encoded,
            });
        }
    };

    let mut first_token = scan_next(&mut scanner, &mut number_line_breaks, &mut has_error);
    if first_token != Kind::Eof {
        let first_start = scanner.token_offset;
        add_edit(
            &mut edits,
            &scanner.u,
            has_error,
            "",
            format_start,
            first_start,
        );
    }

    while first_token != Kind::Eof {
        let mut first_end = scanner.token_offset + scanner.token_len;
        let mut second_token = scan_next(&mut scanner, &mut number_line_breaks, &mut has_error);
        let mut replace = String::new();
        let mut needs_line_break = false;

        while number_line_breaks == 0
            && matches!(second_token, Kind::LineComment | Kind::BlockComment)
        {
            let comment_start = scanner.token_offset;
            add_edit(
                &mut edits,
                &scanner.u,
                has_error,
                " ",
                first_end,
                comment_start,
            );
            first_end = scanner.token_offset + scanner.token_len;
            needs_line_break = second_token == Kind::LineComment;
            replace = if needs_line_break {
                format!("{eol}{}", indent_val.repeat(indent_level))
            } else {
                String::new()
            };
            second_token = scan_next(&mut scanner, &mut number_line_breaks, &mut has_error);
        }

        if second_token == Kind::CloseBrace {
            if first_token != Kind::OpenBrace {
                indent_level = indent_level.saturating_sub(1);
                replace = format!("{eol}{}", indent_val.repeat(indent_level));
            }
        } else if second_token == Kind::CloseBracket {
            if first_token != Kind::OpenBracket {
                indent_level = indent_level.saturating_sub(1);
                replace = format!("{eol}{}", indent_val.repeat(indent_level));
            }
        } else {
            match first_token {
                Kind::OpenBracket | Kind::OpenBrace => {
                    indent_level += 1;
                    replace = format!("{eol}{}", indent_val.repeat(indent_level));
                }
                Kind::Comma | Kind::LineComment => {
                    replace = format!("{eol}{}", indent_val.repeat(indent_level));
                }
                Kind::BlockComment => {
                    if number_line_breaks > 0 {
                        replace = format!("{eol}{}", indent_val.repeat(indent_level));
                    } else if !needs_line_break {
                        replace = " ".into();
                    }
                }
                Kind::Colon => {
                    if !needs_line_break {
                        replace = " ".into();
                    }
                }
                Kind::String => {
                    if second_token == Kind::Colon && !needs_line_break {
                        replace = String::new();
                    } else if !matches!(
                        second_token,
                        Kind::Comma | Kind::Eof | Kind::LineComment | Kind::BlockComment
                    ) {
                        has_error = true;
                    }
                }
                Kind::Null
                | Kind::True
                | Kind::False
                | Kind::Number
                | Kind::CloseBrace
                | Kind::CloseBracket => {
                    if matches!(second_token, Kind::LineComment | Kind::BlockComment)
                        && !needs_line_break
                    {
                        replace = " ".into();
                    } else if second_token != Kind::Comma && second_token != Kind::Eof {
                        has_error = true;
                    }
                }
                Kind::Unknown => {
                    has_error = true;
                }
                _ => {}
            }
            if number_line_breaks > 0
                && matches!(second_token, Kind::LineComment | Kind::BlockComment)
            {
                replace = format!("{eol}{}", indent_val.repeat(indent_level));
            }
        }

        if second_token == Kind::Eof {
            replace = String::new();
        }
        let second_start = scanner.token_offset;
        add_edit(
            &mut edits,
            &scanner.u,
            has_error,
            &replace,
            first_end,
            second_start,
        );
        first_token = second_token;
    }

    Ok(edits)
}

/// Format JSON Lines (`.jsonl`), validating each non-empty line and normalizing spacing.
pub fn jsonl_format(source: &str, eol: &str) -> Result<String, String> {
    let trailing_newline = source.ends_with('\n') || source.ends_with('\r');
    let mut out = Vec::new();
    for (idx, raw) in source.lines().enumerate() {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            out.push(String::new());
            continue;
        }
        let val: serde_json::Value =
            serde_json::from_str(trimmed).map_err(|e| format!("Line {}: {e}", idx + 1))?;
        out.push(serde_json::to_string(&val).map_err(|e| e.to_string())?);
    }
    let mut joined = out.join(eol);
    if trailing_newline && !joined.is_empty() {
        joined.push_str(eol);
    }
    Ok(joined)
}

const HTML_VOID_TAGS: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];
const HTML_RAW_TAGS: &[&str] = &["script", "style", "pre", "textarea"];

/// Format HTML or XML/XSL documents with tag-aware indentation.
pub fn markup_format(
    source: &str,
    eol: &str,
    indent: usize,
    spaces: bool,
    is_html: bool,
) -> Result<String, String> {
    enum Node<'a> {
        Open { raw: &'a str, name: String },
        Close { raw: &'a str, name: String },
        SelfClosing(&'a str),
        RawBlock(&'a str),
        Special(&'a str),
        Text(&'a str),
    }
    fn tag_name(tag: &str) -> String {
        let inner = tag
            .trim_start_matches('<')
            .trim_start_matches('/')
            .trim_start();
        inner
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':' | '.'))
            .collect::<String>()
            .to_ascii_lowercase()
    }
    fn find_tag_end(s: &str, from: usize) -> Option<usize> {
        let b = s.as_bytes();
        let mut i = from;
        let mut quote = 0u8;
        while i < b.len() {
            let c = b[i];
            if quote != 0 {
                if c == quote {
                    quote = 0;
                }
            } else if c == b'"' || c == b'\'' {
                quote = c;
            } else if c == b'>' {
                return Some(i + 1);
            }
            i += 1;
        }
        None
    }
    let mut nodes = Vec::new();
    let mut i = 0;
    let len = source.len();
    while i < len {
        if source.as_bytes()[i] == b'<' {
            let rest = &source[i..];
            if rest.starts_with("<!--") {
                let end = rest.find("-->").map_or(len, |p| i + p + 3);
                nodes.push(Node::Special(&source[i..end]));
                i = end;
            } else if rest.starts_with("<![CDATA[") {
                let end = rest.find("]]>").map_or(len, |p| i + p + 3);
                nodes.push(Node::Special(&source[i..end]));
                i = end;
            } else if rest.starts_with("<?") {
                let end = rest.find("?>").map_or(len, |p| i + p + 2);
                nodes.push(Node::Special(&source[i..end]));
                i = end;
            } else if rest.starts_with("<!") {
                let end = find_tag_end(source, i + 2).unwrap_or(len);
                nodes.push(Node::Special(&source[i..end]));
                i = end;
            } else if let Some(end) = find_tag_end(source, i + 1) {
                let raw = &source[i..end];
                if raw.starts_with("</") {
                    nodes.push(Node::Close {
                        raw,
                        name: tag_name(raw),
                    });
                    i = end;
                } else {
                    let name = tag_name(raw);
                    let self_closing = raw.trim_end().ends_with("/>")
                        || (is_html && HTML_VOID_TAGS.contains(&name.as_str()));
                    if self_closing {
                        nodes.push(Node::SelfClosing(raw));
                        i = end;
                    } else if is_html && HTML_RAW_TAGS.contains(&name.as_str()) {
                        let needle = format!("</{name}");
                        let lower = source[end..].to_ascii_lowercase();
                        if let Some(rel) = lower.find(&needle) {
                            let close_start = end + rel;
                            let close_end =
                                find_tag_end(source, close_start + 2).unwrap_or(source.len());
                            nodes.push(Node::RawBlock(&source[i..close_end]));
                            i = close_end;
                        } else {
                            nodes.push(Node::RawBlock(&source[i..]));
                            i = len;
                        }
                    } else {
                        nodes.push(Node::Open { raw, name });
                        i = end;
                    }
                }
            } else {
                nodes.push(Node::Text(&source[i..]));
                break;
            }
        } else {
            let next = source[i..].find('<').map_or(len, |p| i + p);
            let text = &source[i..next];
            if !text.trim().is_empty() {
                nodes.push(Node::Text(text));
            }
            i = next;
        }
    }
    let unit = indent_unit(indent, spaces);
    let mut lines = Vec::new();
    let mut level = 0usize;
    let mut k = 0;
    while k < nodes.len() {
        match &nodes[k] {
            Node::Open { raw, name } => {
                // Keep simple inline `<tag>text</tag>` on one line.
                if k + 2 < nodes.len() {
                    if let (
                        Node::Text(txt),
                        Node::Close {
                            raw: close,
                            name: cn,
                        },
                    ) = (&nodes[k + 1], &nodes[k + 2])
                    {
                        let trimmed = txt.trim();
                        if cn == name && !trimmed.contains('\n') && !trimmed.contains('\r') {
                            lines.push(format!("{}{raw}{trimmed}{close}", unit.repeat(level)));
                            k += 3;
                            continue;
                        }
                    }
                }
                if k + 1 < nodes.len() {
                    if let Node::Close {
                        raw: close,
                        name: cn,
                    } = &nodes[k + 1]
                    {
                        if cn == name {
                            lines.push(format!("{}{raw}{close}", unit.repeat(level)));
                            k += 2;
                            continue;
                        }
                    }
                }
                lines.push(format!("{}{raw}", unit.repeat(level)));
                level += 1;
            }
            Node::Close { raw, .. } => {
                level = level.saturating_sub(1);
                lines.push(format!("{}{raw}", unit.repeat(level)));
            }
            Node::SelfClosing(raw) | Node::Special(raw) | Node::RawBlock(raw) => {
                lines.push(format!("{}{raw}", unit.repeat(level)));
            }
            Node::Text(txt) => {
                for l in txt.lines() {
                    let t = l.trim();
                    if !t.is_empty() {
                        lines.push(format!("{}{t}", unit.repeat(level)));
                    }
                }
            }
        }
        k += 1;
    }
    let mut out = lines.join(eol);
    if (source.ends_with('\n') || source.ends_with('\r')) && !out.is_empty() {
        out.push_str(eol);
    }
    Ok(out)
}

/// Format CSS, SCSS, and Less stylesheets while preserving strings and comments.
pub fn css_format(source: &str, eol: &str, indent: usize, spaces: bool) -> Result<String, String> {
    let unit = indent_unit(indent, spaces);
    let b = source.as_bytes();
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut level = 0usize;
    let mut paren_depth = 0usize;
    let mut i = 0;
    let flush_decl = |cur: &mut String, lines: &mut Vec<String>, level: usize, unit: &str| {
        let trimmed = cur.trim();
        if trimmed.is_empty() {
            cur.clear();
            return;
        }
        let formatted = if let Some(colon) = trimmed.find(':') {
            let prop = trimmed[..colon].trim();
            let val = trimmed[colon + 1..].trim();
            if !prop.is_empty()
                && !prop.starts_with('@')
                && !prop.contains(' ')
                && !val.starts_with(':')
            {
                format!("{prop}: {val}")
            } else {
                trimmed.to_string()
            }
        } else {
            trimmed.to_string()
        };
        lines.push(format!("{}{formatted}", unit.repeat(level)));
        cur.clear();
    };
    while i < b.len() {
        match b[i] {
            b'"' | b'\'' => {
                let q = b[i];
                let start = i;
                i += 1;
                while i < b.len() {
                    let c = b[i];
                    i += 1;
                    if c == b'\\' && i < b.len() {
                        i += 1;
                    } else if c == q {
                        break;
                    }
                }
                cur.push_str(&source[start..i]);
            }
            b'/' if i + 1 < b.len() && b[i + 1] == b'*' => {
                let start = i;
                i += 2;
                while i + 1 < b.len() {
                    if b[i] == b'*' && b[i + 1] == b'/' {
                        i += 2;
                        break;
                    }
                    i += 1;
                }
                let comment = source[start..i].trim();
                if cur.trim().is_empty() {
                    lines.push(format!("{}{comment}", unit.repeat(level)));
                    cur.clear();
                } else {
                    cur.push(' ');
                    cur.push_str(comment);
                }
            }
            b'/' if i + 1 < b.len() && b[i + 1] == b'/' => {
                let start = i;
                i += 2;
                while i < b.len() && b[i] != b'\n' && b[i] != b'\r' {
                    i += 1;
                }
                let comment = source[start..i].trim();
                if cur.trim().is_empty() {
                    lines.push(format!("{}{comment}", unit.repeat(level)));
                    cur.clear();
                } else {
                    flush_decl(&mut cur, &mut lines, level, &unit);
                    lines.push(format!("{}{comment}", unit.repeat(level)));
                }
            }
            b'(' => {
                paren_depth += 1;
                cur.push('(');
                i += 1;
            }
            b')' => {
                paren_depth = paren_depth.saturating_sub(1);
                cur.push(')');
                i += 1;
            }
            b'{' if paren_depth == 0 => {
                let header = cur.trim();
                if header.is_empty() {
                    lines.push(format!("{}{{", unit.repeat(level)));
                } else {
                    lines.push(format!("{}{header} {{", unit.repeat(level)));
                }
                cur.clear();
                level += 1;
                i += 1;
            }
            b'}' if paren_depth == 0 => {
                flush_decl(&mut cur, &mut lines, level, &unit);
                level = level.saturating_sub(1);
                lines.push(format!("{}}}", unit.repeat(level)));
                i += 1;
            }
            b';' if paren_depth == 0 => {
                cur.push(';');
                flush_decl(&mut cur, &mut lines, level, &unit);
                i += 1;
            }
            c if c.is_ascii_whitespace() => {
                if !cur.is_empty() && !cur.ends_with(' ') {
                    cur.push(' ');
                }
                i += 1;
            }
            _ => {
                let ch = source[i..].chars().next().unwrap();
                cur.push(ch);
                i += ch.len_utf8();
            }
        }
    }
    flush_decl(&mut cur, &mut lines, level, &unit);
    let mut out = lines.join(eol);
    if (source.ends_with('\n') || source.ends_with('\r')) && !out.is_empty() {
        out.push_str(eol);
    }
    Ok(out)
}
