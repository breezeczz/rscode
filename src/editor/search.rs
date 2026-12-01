// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// textModelSearch.ts, replacePattern.ts, vs/base/common/search.ts.
use super::{
    model::Edit,
    piece_tree::{normalize_eol, PieceTree},
};
use regress::Regex;
use std::ops::Range;
#[derive(Default, Debug, Clone)]
pub struct SearchOptions {
    pub query: String,
    pub regex: bool,
    pub case: bool,
    pub word: bool,
    pub preserve: bool,
}
#[derive(Clone, Debug)]
pub struct Hit {
    pub range: Range<usize>,
    pub groups: Vec<String>,
}
fn separator(c: u16) -> bool {
    c < 128 && (b" `~!@#$%^&*()-=+[{]}\\|;:'\",.<>/?\t\r\n".contains(&(c as u8)))
}
pub fn multiline(q: &str, regex: bool) -> bool {
    let mut cs = q.chars();
    while let Some(c) = cs.next() {
        if c == '\n' || (regex && c == '\\' && matches!(cs.next(), Some('r' | 'n' | 'W'))) {
            return true;
        }
    }
    false
}
pub struct Search {
    regex: Regex,
    word: bool,
    multi: bool,
}
impl Search {
    pub fn compile(opts: &SearchOptions) -> Result<Self, String> {
        if opts.query.is_empty() {
            return Err("Enter a search term".into());
        }
        let mut escaped = String::new();
        for c in opts.query.chars() {
            if !opts.regex && "\\^$.*+?()[]{}|".contains(c) {
                escaped.push('\\');
            }
            escaped.push(c);
        }
        let multi = multiline(&opts.query, opts.regex);
        let mut flags = String::from("u");
        if !opts.case {
            flags.push('i');
        }
        if multi {
            flags.push('m');
        }
        let regex = Regex::with_flags(&escaped, flags.as_str()).map_err(|e| e.to_string())?;
        Ok(Self {
            regex,
            word: opts.word,
            multi,
        })
    }
    fn scan(&self, text: &[u16], offset: usize, cr: &[usize], out: &mut Vec<Hit>, limit: usize) {
        let map = |i| offset + i + cr.partition_point(|&p| p < i);
        let mut previous_end = None;
        for m in self.regex.find_from_utf16(text, 0) {
            if previous_end == Some(text.len()) {
                break;
            }
            previous_end = Some(m.end());
            let r = m.range();
            let a = r.start;
            let b = r.end;
            let left = a == 0 || separator(text[a - 1]) || (a < b && separator(text[a]));
            let right = b == text.len() || separator(text[b]) || (a < b && separator(text[b - 1]));
            if self.word && !(left && right) {
                continue;
            }
            let groups = (0..=m.captures.len())
                .map(|i| {
                    m.group(i)
                        .map(|r| String::from_utf16_lossy(&text[r]))
                        .unwrap_or_default()
                })
                .collect();
            out.push(Hit {
                range: map(a)..map(b),
                groups,
            });
            if out.len() >= limit {
                break;
            }
        }
    }
    pub fn find(&self, b: &PieceTree, scope: Range<usize>, limit: usize) -> Vec<Hit> {
        self.find_while(b, scope, limit, || true)
    }
    pub fn find_while(
        &self,
        b: &PieceTree,
        scope: Range<usize>,
        limit: usize,
        keep: impl Fn() -> bool,
    ) -> Vec<Hit> {
        let mut out = vec![];
        if limit == 0 {
            return out;
        }
        if self.multi {
            let mut text = b.slice(scope.clone());
            let mut cr = Vec::new();
            if b.eol == "\r\n" {
                let mut w = 0;
                let mut i = 0;
                while i < text.len() {
                    if text[i] == 13 && text.get(i + 1) == Some(&10) {
                        cr.push(w);
                        i += 1;
                    }
                    text[w] = text[i];
                    w += 1;
                    i += 1;
                }
                text.truncate(w);
            }
            self.scan(&text, scope.start, &cr, &mut out, limit);
        } else {
            b.visit_lines(scope, |start, line| {
                if !keep() {
                    return false;
                }
                self.scan(line, start, &[], &mut out, limit);
                out.len() < limit
            });
        }
        out
    }
}
fn preserve_case(m: &str, s: &str) -> String {
    if m.is_empty() {
        return s.into();
    }
    let same_parts = |c| m.contains(c) && m.split(c).count() == s.split(c).count();
    let hyph = same_parts('-');
    let under = same_parts('_');
    if hyph != under {
        let sep = if hyph { '-' } else { '_' };
        return m
            .split(sep)
            .zip(s.split(sep))
            .map(|(a, b)| preserve_case(a, b))
            .collect::<Vec<_>>()
            .join(&sep.to_string());
    }
    if m == m.to_uppercase() {
        return s.to_uppercase();
    }
    if m == m.to_lowercase() {
        return s.to_lowercase();
    }
    let mut cs = s.chars();
    let Some(first) = cs.next() else {
        return String::new();
    };
    let c = m.chars().next().unwrap();
    if c.is_uppercase() {
        first.to_uppercase().to_string() + cs.as_str()
    } else if c.is_lowercase() {
        first.to_lowercase().to_string() + cs.as_str()
    } else {
        s.into()
    }
}
pub fn replacement(pattern: &str, groups: &[String], opts: &SearchOptions) -> String {
    if !opts.regex {
        return if opts.preserve {
            preserve_case(&groups[0], pattern)
        } else {
            pattern.into()
        };
    }
    let mut result = String::new();
    let mut ops = Vec::new();
    let mut dynamic = false;
    let mut cs = pattern.chars().peekable();
    while let Some(c) = cs.next() {
        if c == '\\' {
            match cs.next() {
                Some('n') => result.push('\n'),
                Some('t') => result.push('\t'),
                Some('\\') => result.push('\\'),
                Some(op @ ('u' | 'U' | 'l' | 'L')) => ops.push(op),
                Some(x) => {
                    result.push(c);
                    result.push(x)
                }
                None => result.push(c),
            }
            continue;
        }
        if c != '$' {
            result.push(c);
            continue;
        }
        let mut index = match cs.peek().copied() {
            Some('$') => {
                cs.next();
                result.push('$');
                continue;
            }
            Some('&' | '0') => {
                cs.next();
                0
            }
            Some('1'..='9') => {
                let mut n = cs.next().unwrap().to_digit(10).unwrap() as usize;
                if let Some(d) = cs.peek().and_then(|c| c.to_digit(10)) {
                    cs.next();
                    n = n * 10 + d as usize;
                }
                n
            }
            _ => {
                result.push('$');
                continue;
            }
        };
        dynamic = true;
        let mut suffix = String::new();
        while index >= groups.len() && index > 0 {
            suffix.insert(0, char::from(b'0' + (index % 10) as u8));
            index /= 10;
        }
        let value = if index == 0 && !suffix.is_empty() {
            format!("${suffix}")
        } else {
            groups.get(index).cloned().unwrap_or_default() + &suffix
        };
        let mut op = 0;
        for ch in value.chars() {
            match ops.get(op) {
                Some('u') => {
                    result.extend(ch.to_uppercase());
                    op += 1
                }
                Some('U') => result.extend(ch.to_uppercase()),
                Some('l') => {
                    result.extend(ch.to_lowercase());
                    op += 1
                }
                Some('L') => result.extend(ch.to_lowercase()),
                _ => result.push(ch),
            }
        }
        ops.clear();
    }
    if opts.preserve && !dynamic {
        preserve_case(&groups[0], &result)
    } else {
        result
    }
}
pub fn edit_for(hit: &Hit, pattern: &str, options: &SearchOptions, eol: &str) -> Edit {
    Edit {
        range: hit.range.clone(),
        text: normalize_eol(&replacement(pattern, &hit.groups, options), eol)
            .encode_utf16()
            .collect(),
    }
}
