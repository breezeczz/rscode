// Copyright (c) Microsoft Corporation. MIT license.
// ShiftCommand, TabOperation, EnterOperation and the editor's indentation actions.
use super::super::{
    navigation::{column_from_visible, visible},
    value_replace::js_space,
};
use super::*;
use regress::Regex;
use serde_json::Value;
pub mod paste;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Tab,
    Indent,
    Outdent,
    Convert(bool),
    Reindent(bool),
    Enter(bool),
    LineBefore,
    LineAfter,
}
#[derive(Clone, Default)]
pub struct Tokens {
    pub ignored: Vec<Range<usize>>,
    pub strings: Vec<Range<usize>>,
}
fn ws(s: &str) -> &str {
    &s[..s.len() - s.trim_start_matches([' ', '\t']).len()]
}
fn width(s: &str, tab: usize) -> usize {
    s.bytes()
        .fold(0, |n, c| if c == 9 { n + tab - n % tab } else { n + 1 })
}
fn shifted(s: &str, up: bool, o: &Settings) -> String {
    let n = width(s, o.tab_size);
    let size = if o.spaces { o.indent_size } else { o.tab_size };
    let count = if up {
        n / size + 1
    } else {
        n.saturating_sub(1) / size
    };
    if o.spaces {
        " ".repeat(count * size)
    } else {
        "\t".repeat(count)
    }
}
fn normalize(s: &str, o: &Settings) -> String {
    let prefix = ws(s);
    let n = width(prefix, o.indent_size);
    let mut text = if o.spaces {
        " ".repeat(n)
    } else {
        "\t".repeat(n / o.indent_size) + &" ".repeat(n % o.indent_size)
    };
    text.push_str(&s[prefix.len()..]);
    text
}
fn regex(v: &Value) -> Option<Regex> {
    let pattern = v
        .as_str()
        .or_else(|| v["source"].as_str())
        .or_else(|| v["pattern"].as_str())?;
    Regex::with_flags(pattern, v["flags"].as_str().unwrap_or("")).ok()
}
struct OnEnter {
    before: Option<Regex>,
    after: Option<Regex>,
    previous: Option<Regex>,
    action: u8,
    append: String,
    remove: usize,
}
struct Rules {
    increase: Option<Regex>,
    decrease: Option<Regex>,
    next: Option<Regex>,
    ignore: Option<Regex>,
    has_rules: bool,
    on_enter: Vec<OnEnter>,
    brackets: Vec<(String, String)>,
}
impl Rules {
    fn new(config: &Value) -> Self {
        let r = &config["indentationRules"];
        let brackets = config["brackets"]
            .as_array()
            .map(|pairs| {
                pairs
                    .iter()
                    .filter_map(|p| Some((p[0].as_str()?.into(), p[1].as_str()?.into())))
                    .collect()
            })
            .unwrap_or_else(|| {
                vec![
                    ("(".into(), ")".into()),
                    ("[".into(), "]".into()),
                    ("{".into(), "}".into()),
                ]
            });
        let on_enter = config["onEnterRules"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|r| {
                let a = &r["action"];
                let action = a["indentAction"]
                    .as_u64()
                    .map(|n| n as u8)
                    .unwrap_or_else(|| match a["indent"].as_str() {
                        Some("indent") => 1,
                        Some("indentOutdent") => 2,
                        Some("outdent") => 3,
                        _ => 0,
                    });
                OnEnter {
                    before: regex(&r["beforeText"]),
                    after: regex(&r["afterText"]),
                    previous: regex(&r["previousLineText"]),
                    action,
                    append: a["appendText"].as_str().unwrap_or("").into(),
                    remove: a["removeText"].as_u64().unwrap_or(0) as usize,
                }
            })
            .collect();
        Self {
            increase: regex(&r["increaseIndentPattern"]),
            decrease: regex(&r["decreaseIndentPattern"]),
            next: regex(&r["indentNextLinePattern"]),
            ignore: regex(&r["unIndentedLinePattern"]),
            has_rules: r.is_object(),
            on_enter,
            brackets,
        }
    }
    fn test(r: &Option<Regex>, s: &str) -> bool {
        r.as_ref().is_some_and(|r| r.find(s).is_some())
    }
    fn on_enter(
        &self,
        auto: u8,
        previous: &str,
        before: &str,
        after: &str,
    ) -> Option<(u8, String, usize)> {
        if auto >= 3 {
            if let Some(rule) = self.on_enter.iter().find(|r| {
                [
                    (&r.before, before),
                    (&r.after, after),
                    (&r.previous, previous),
                ]
                .iter()
                .all(|(r, s)| r.as_ref().is_none_or(|r| r.find(s).is_some()))
            }) {
                return Some((rule.action, rule.append.clone(), rule.remove));
            }
        }
        if auto >= 2 {
            let before = before.trim_end();
            let after = after.trim_start();
            let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
            let open = |s: &str| {
                before
                    .strip_suffix(s)
                    .is_some_and(|prefix| !s.starts_with(word) || !prefix.ends_with(word))
            };
            if self.brackets.iter().any(|(a, z)| {
                open(a)
                    && after
                        .strip_prefix(z)
                        .is_some_and(|suffix| !z.ends_with(word) || !suffix.starts_with(word))
            }) {
                return Some((2, String::new(), 0));
            }
            if self.brackets.iter().any(|(a, _)| open(a)) {
                return Some((1, String::new(), 0));
            }
        }
        None
    }
}
pub fn processed_text(
    b: &PieceTree,
    n: usize,
    range: Range<usize>,
    tokens: Tokens,
    brackets: &[(String, String)],
) -> String {
    let start = b.line_start(n);
    let end = b.line_end(n) - start;
    let range = range.start.min(end)..range.end.min(end);
    if tokens.ignored.is_empty() {
        return text(b, start + range.start..start + range.end);
    }
    let mut out = String::new();
    let mut at = range.start;
    for span in tokens.ignored {
        let a = span.start.max(at);
        let z = span.end.min(range.end);
        if a >= z {
            continue;
        }
        out += &text(b, start + at..start + a);
        let slice = text(b, start + a..start + z);
        let mut rest = slice.as_str();
        while !rest.is_empty() {
            if let Some(bracket) = brackets
                .iter()
                .flat_map(|(a, b)| [a, b])
                .filter(|s| !s.is_empty() && rest.starts_with(s.as_str()))
                .max_by_key(|s| s.len())
            {
                rest = &rest[bracket.len()..];
            } else {
                let c = rest.chars().next().unwrap();
                out.push(c);
                rest = &rest[c.len_utf8()..];
            }
        }
        at = z;
    }
    out += &text(b, start + at..start + range.end);
    out
}
struct Inherited {
    indent: String,
    increase: bool,
    line: Option<usize>,
}
struct Context<'a, F> {
    virtual_line: Option<(usize, String)>,
    m: &'a TextModel,
    o: &'a Settings,
    rules: Rules,
    tokens: F,
    auto: u8,
    stops: bool,
}
impl<F: FnMut(&TextModel, usize) -> Tokens> Context<'_, F> {
    fn raw(&self, n: usize) -> String {
        self.virtual_line
            .as_ref()
            .filter(|(at, _)| *at == n)
            .map_or_else(|| line(&self.m.buffer, n), |(_, s)| s.clone())
    }
    fn processed(&mut self, n: usize, range: Range<usize>) -> String {
        processed_text(
            &self.m.buffer,
            n,
            range,
            (self.tokens)(self.m, n),
            &self.rules.brackets,
        )
    }
    fn processed_line(&mut self, n: usize) -> String {
        self.processed(n, 0..usize::MAX)
    }
    fn enter_action(&mut self, a: Position, z: Position) -> Option<(String, u8, String, usize)> {
        let previous = if a.line > 1 {
            self.processed_line(a.line - 1)
        } else {
            String::new()
        };
        let before = self.processed(a.line, 0..a.column - 1);
        let after = self.processed(z.line, z.column - 1..usize::MAX);
        let (action, mut append, remove) =
            self.rules.on_enter(self.auto, &previous, &before, &after)?;
        if action == 1 || action == 2 && append.is_empty() {
            append.insert(0, '\t');
        }
        let raw = self.raw(a.line);
        let prefix = ws(&raw);
        let len = prefix.len().min(a.column - 1).saturating_sub(remove);
        Some((prefix[..len].into(), action, append, remove))
    }
    // getInheritIndentForLine; a virtual prefix models the split line during Enter.
    fn inherited(
        &mut self,
        n: usize,
        honor: bool,
        virtual_prefix: Option<&str>,
    ) -> Option<Inherited> {
        if self.auto < 4 || !self.rules.has_rules {
            return None;
        }
        let empty = || Inherited {
            indent: String::new(),
            increase: false,
            line: None,
        };
        if n <= 1 {
            return Some(empty());
        }
        let processed = |s: &mut Self, i| {
            if let Some(s) = virtual_prefix.filter(|_| i + 1 == n) {
                s.to_owned()
            } else {
                s.processed_line(i)
            }
        };
        let mut preceding = None;
        let mut all_empty = true;
        for i in (1..n).rev() {
            let s = processed(self, i);
            let raw = virtual_prefix
                .filter(|_| i + 1 == n)
                .map_or_else(|| self.raw(i), str::to_owned);
            all_empty &= raw.is_empty();
            if !raw.trim_matches(js_space).is_empty() && !Rules::test(&self.rules.ignore, &s) {
                preceding = Some((i, s));
                break;
            }
        }
        let Some((at, s)) = preceding else {
            return all_empty.then(empty);
        };
        let inherit = |s: &Self, i, increase| {
            let indent = if let Some(s) = virtual_prefix.filter(|_| i + 1 == n) {
                ws(s).to_owned()
            } else {
                ws(&s.raw(i)).to_owned()
            };
            Some(Inherited {
                indent,
                increase,
                line: Some(i),
            })
        };
        if Rules::test(&self.rules.increase, &s) || Rules::test(&self.rules.next, &s) {
            return inherit(self, at, true);
        }
        if Rules::test(&self.rules.decrease, &s) || at == 1 {
            return inherit(self, at, false);
        }
        let prior = self.raw(at - 1);
        if !Rules::test(&self.rules.increase, &prior)
            && !Rules::test(&self.rules.decrease, &prior)
            && Rules::test(&self.rules.next, &prior)
        {
            let mut i = at - 1;
            while i > 1 {
                let s = self.processed_line(i - 1);
                if !Rules::test(&self.rules.next, &s) {
                    break;
                }
                i -= 1;
            }
            return inherit(self, i, false);
        }
        if honor {
            return inherit(self, at, false);
        }
        for i in (1..=at).rev() {
            let s = processed(self, i);
            if Rules::test(&self.rules.increase, &s) {
                return inherit(self, i, true);
            }
            if Rules::test(&self.rules.next, &s) {
                break;
            }
            if Rules::test(&self.rules.decrease, &s) {
                return inherit(self, i, false);
            }
        }
        inherit(self, 1, false)
    }
    fn shift(&mut self, c: Cursor, up: bool) -> Transaction {
        let b = &self.m.buffer;
        let r = selection(b, c).range();
        let end = r.end.line - usize::from(r.start.line != r.end.line && r.end.column == 1);
        let mut tx = Transaction::default();
        let mut stay = false;
        let mut extra = 0;
        let first = self.raw(r.start.line);
        let cursor_to_end = c.range().is_empty()
            && if self.stops {
                first.trim_matches(js_space).is_empty()
            } else {
                up && first.is_empty()
            };
        for n in r.start.line..=end {
            let raw = self.raw(n);
            let prefix = ws(&raw);
            let mut size = prefix.len();
            if raw.is_empty() && (end != r.start.line || !up) {
                continue;
            }
            let new = if self.stops {
                let prior_extra = extra;
                extra = 0;
                if n > 1 && !width(prefix, self.o.tab_size).is_multiple_of(self.o.indent_size) {
                    let at = Position::new(n - 1, b.line_end(n - 1) - b.line_start(n - 1) + 1);
                    if let Some((_, _, append, remove)) = self.enter_action(at, at) {
                        extra = (prior_extra + append.bytes().take_while(|&c| c == 32).count())
                            .min(self.o.indent_size)
                            .saturating_sub(remove);
                        for _ in 0..extra {
                            if size == 0 || prefix.as_bytes()[size - 1] != 32 {
                                break;
                            }
                            size -= 1;
                        }
                    }
                }
                if !up && size == 0 {
                    continue;
                }
                if n == r.start.line && !c.range().is_empty() {
                    stay = r.start.column <= size + 1;
                }
                shifted(&prefix[..size], up, self.o)
            } else if up {
                if n == r.start.line && !c.range().is_empty() {
                    stay = r.start.column == 1;
                }
                size = 0;
                if self.o.spaces {
                    " ".repeat(self.o.indent_size)
                } else {
                    "\t".into()
                }
            } else {
                if size == 0 {
                    continue;
                }
                size = size.min(self.o.indent_size);
                if let Some(i) = prefix[..size].find('\t') {
                    size = i + 1;
                }
                String::new()
            };
            tx.edit(b, b.line_start(n)..b.line_start(n) + size, &new);
        }
        let target = if let Some(e) = tx.edits.first().filter(|_| cursor_to_end) {
            Target::Inserted(e.range.start, e.text.len(), e.text.len())
        } else if stay {
            Target::FixedStart(c, command_stick(b, c), r.start.column)
        } else {
            Target::Track(c, command_stick(b, c))
        };
        tx.targets.push(target);
        tx
    }
    fn tab(&mut self, c: Cursor) -> Transaction {
        let b = &self.m.buffer;
        let r = selection(b, c).range();
        let mut range = c.range();
        let raw = self.raw(r.start.line);
        let mut blank_indent = None;
        if range.is_empty() && raw.trim_matches(js_space).is_empty() && !self.m.large {
            let good = if let Some(Inherited {
                mut indent,
                increase,
                ..
            }) = self.inherited(r.start.line, false, None)
            {
                if increase {
                    indent = shifted(&indent, true, self.o);
                }
                indent
            } else if let Some(n) = (1..r.start.line)
                .rev()
                .find(|&n| !self.raw(n).trim_matches(js_space).is_empty())
            {
                let end = Position::new(n, b.line_end(n) - b.line_start(n) + 1);
                self.enter_action(end, end)
                    .map_or_else(String::new, |(indent, _, append, _)| indent + &append)
            } else {
                String::new()
            };
            let wanted = normalize(if good.is_empty() { "\t" } else { &good }, self.o);
            if !raw.starts_with(&wanted) {
                range = b.line_start(r.start.line)..b.line_end(r.start.line);
                blank_indent = Some(wanted);
            }
        } else if !range.is_empty()
            && (r.start.line != r.end.line
                || r.start.column == 1 && range.end == b.line_end(r.start.line))
        {
            return self.shift(c, true);
        }
        let value = blank_indent.unwrap_or_else(|| {
            if self.o.spaces {
                let col = visible(
                    &b.slice(b.line_start(r.start.line)..range.start),
                    r.start.column,
                    self.o.tab_size,
                );
                " ".repeat(self.o.indent_size - col % self.o.indent_size)
            } else {
                "\t".into()
            }
        });
        replacement(b, range, &value, length(&value))
    }
    fn enter(&mut self, c: Cursor, keep: bool) -> Transaction {
        let b = &self.m.buffer;
        let r = selection(b, c).range();
        let mut range = c.range();
        let nl = b.eol;
        let raw = self.raw(r.start.line);
        let prefix = ws(&raw);
        let head = &prefix[..prefix.len().min(r.start.column - 1)];
        let (s, at) = if self.auto == 0 {
            (nl.to_owned(), nl.len())
        } else if self.auto == 1 || self.m.large {
            let s = nl.to_owned() + &normalize(head, self.o);
            let at = length(&s);
            (s, at)
        } else if let Some((indent, action, append, _)) = self.enter_action(r.start, r.end) {
            let base = if action == 3 {
                shifted(&indent, false, self.o)
            } else {
                indent.clone()
            };
            let mut s = nl.to_owned() + &normalize(&(base + &append), self.o);
            let at = length(&s);
            if action == 2 {
                s += nl;
                s += &normalize(&indent, self.o);
            }
            (s, at)
        } else if self.auto == 4 && self.rules.has_rules {
            let before = self.processed(r.start.line, 0..r.start.column - 1);
            let after = self.processed(r.end.line, r.end.column - 1..usize::MAX);
            let mut indent = self
                .inherited(r.start.line + 1, true, Some(&before))
                .map_or_else(
                    || ws(&before).to_owned(),
                    |i| {
                        if i.increase {
                            shifted(&i.indent, true, self.o)
                        } else {
                            i.indent
                        }
                    },
                );
            if Rules::test(&self.rules.decrease, &after) {
                indent = shifted(&indent, false, self.o);
            }
            let indent = normalize(&indent, self.o);
            let last = self.raw(r.end.line);
            let leading = ws(&last);
            let old_visible = visible(
                &b.slice(b.line_start(r.end.line)..range.end),
                r.end.column,
                self.o.tab_size,
            );
            range.end = range.end.max(b.line_start(r.end.line) + leading.len());
            let at = if !keep && leading.len() < last.len() && r.end.column <= leading.len() + 1 {
                length(&indent).min(if self.o.spaces {
                    old_visible
                } else {
                    old_visible.div_ceil(self.o.indent_size)
                })
            } else {
                length(&indent)
            };
            (nl.to_owned() + &indent, nl.len() + at)
        } else {
            let s = nl.to_owned() + &normalize(head, self.o);
            let at = length(&s);
            (s, at)
        };
        replacement(b, range, &s, if keep { 0 } else { at })
    }
    fn decrease_for_type(&mut self, c: Cursor, ch: &str) -> Option<Transaction> {
        let m = self.m;
        let b = &m.buffer;
        let r = selection(b, c).range();
        let before = self.processed(r.start.line, 0..r.start.column - 1);
        let after = self.processed(r.end.line, r.end.column - 1..usize::MAX);
        if Rules::test(&self.rules.decrease, &(before.clone() + &after))
            || !Rules::test(&self.rules.decrease, &(before + ch + &after))
        {
            return None;
        }
        let Inherited {
            indent: base,
            increase,
            ..
        } = self.inherited(r.start.line, false, None)?;
        let target = if increase {
            base
        } else {
            shifted(&base, false, self.o)
        };
        let raw = self.raw(r.start.line);
        let leading = ws(&raw);
        if target == normalize(&leading[..leading.len().min(r.start.column - 1)], self.o) {
            return None;
        }
        let mut value = normalize(&target, self.o);
        if leading.len() < raw.len() {
            let a = leading.len();
            let z = r.start.column - 1;
            let start = b.line_start(r.start.line);
            value += &text(b, start + a.min(z)..start + a.max(z));
        }
        value += ch;
        let at = length(&value);
        Some(replacement(
            b,
            b.line_start(r.start.line)..c.range().end,
            &value,
            at,
        ))
    }
    fn reindent(&mut self, start: usize, end: usize, edits: &mut Vec<Edit>) {
        if !self.rules.has_rules {
            return;
        }
        let mut start = start;
        while start <= end {
            let s = self.processed_line(start);
            if !Rules::test(&self.rules.ignore, &s) {
                break;
            }
            start += 1;
        }
        if start >= end {
            return;
        }
        let first = self.raw(start);
        let mut global = ws(&first).to_owned();
        let mut ideal = global.clone();
        let s = self.processed_line(start);
        if Rules::test(&self.rules.increase, &s) {
            global = shifted(&global, true, self.o);
            ideal = global.clone();
        } else if Rules::test(&self.rules.next, &s) {
            ideal = shifted(&ideal, true, self.o);
        }
        for n in start + 1..=end {
            if (self.tokens)(self.m, n)
                .strings
                .first()
                .is_some_and(|r| r.start == 0)
            {
                continue;
            }
            let raw = self.raw(n);
            let old = ws(&raw);
            let processed = self.processed_line(n);
            let temp = ideal.clone() + processed.trim_start_matches([' ', '\t']);
            if Rules::test(&self.rules.decrease, &temp) {
                ideal = shifted(&ideal, false, self.o);
                global = shifted(&global, false, self.o);
            }
            if old != ideal {
                let offset = self.m.buffer.line_start(n);
                edits.push(Edit {
                    range: offset..offset + old.len(),
                    text: normalize(&ideal, self.o).encode_utf16().collect(),
                });
            }
            if Rules::test(&self.rules.ignore, &processed) {
                continue;
            }
            if Rules::test(&self.rules.increase, &temp) {
                global = shifted(&global, true, self.o);
                ideal = global.clone();
            } else if Rules::test(&self.rules.next, &temp) {
                ideal = shifted(&ideal, true, self.o);
            } else {
                ideal = global.clone();
            }
        }
    }
}
fn replacement(b: &PieceTree, range: Range<usize>, s: &str, at: usize) -> Transaction {
    let mut tx = Transaction::default();
    tx.targets.push(Target::Inserted(range.start, at, at));
    tx.edit(b, range, s);
    tx
}
/// CursorDeleteOperations.getDeleteLeftRange within leading whitespace.
pub fn backspace_indent(
    b: &PieceTree,
    at: usize,
    o: super::super::indentation::ModelOptions,
) -> Option<usize> {
    let start = b.line_start(b.position_at(at).line);
    if at <= start || !matches!(b.unit(at - 1), Some(9 | 32)) {
        return None;
    }
    let units = b.slice(start..at);
    if !units.iter().all(|u| matches!(u, 9 | 32)) {
        return None;
    }
    let from = visible(&units, units.len() + 1, o.tab_size);
    let goal = from.saturating_sub(1) / o.indent() * o.indent();
    Some(start + column_from_visible(&units, goal, o.tab_size) - 1)
}

// InterceptorElectricCharOperation runs after AutoIndentOperation and gets its own trailing undo stop.
pub fn electric(
    m: &mut TextModel,
    ch: &str,
    o: &Settings,
    mut find: impl FnMut(&TextModel, usize, u16) -> Option<usize>,
) -> Result<bool, String> {
    let [cursor] = m.cursors.as_slice() else {
        return Ok(false);
    };
    if m.large || !cursor.range().is_empty() {
        return Ok(false);
    }
    let opening = match ch {
        "}" => 123,
        "]" => 91,
        ")" => 40,
        _ => return Ok(false),
    };
    if o.language_rules["brackets"]
        .as_array()
        .is_some_and(|pairs| !pairs.iter().any(|pair| pair[1] == ch))
    {
        return Ok(false);
    }
    let b = &m.buffer;
    let pos = b.position_at(cursor.active);
    let start = b.line_start(pos.line);
    let head = text(b, start..cursor.active);
    if !head.chars().all(js_space) {
        return Ok(false);
    }
    let end = b.line_end(pos.line);
    let Some(matched) = find(m, end, opening) else {
        return Ok(false);
    };
    let other = b.position_at(matched).line;
    if pos.line == other {
        return Ok(false);
    }
    let raw = line(b, pos.line);
    let leading = ws(&raw);
    let first = if leading.len() == raw.len() {
        pos.column - 1
    } else {
        leading.len()
    };
    let mut insert = normalize(ws(&line(b, other)), o);
    insert += &text(
        b,
        start + first.min(pos.column - 1)..start + first.max(pos.column - 1),
    );
    insert += ch;
    m.apply(
        vec![Edit {
            range: start..cursor.active,
            text: insert.encode_utf16().collect(),
        }],
        true,
    )?;
    m.stop_group();
    Ok(true)
}
pub fn type_decrease(
    m: &mut TextModel,
    ch: &str,
    o: &Settings,
    auto: u8,
    tokens: impl FnMut(&TextModel, usize) -> Tokens,
) -> Result<bool, String> {
    if auto < 4 || m.large || !matches!(ch, "}" | "]" | ")") {
        return Ok(false);
    }
    let mut ctx = Context {
        virtual_line: None,
        m,
        o,
        rules: Rules::new(&o.language_rules),
        tokens,
        auto,
        stops: true,
    };
    let commands: Option<Vec<_>> = m
        .cursors
        .iter()
        .copied()
        .map(|c| ctx.decrease_for_type(c, ch))
        .collect();
    if let Some(commands) = commands {
        apply_commands(m, commands)?;
        m.continue_typing_other();
        Ok(true)
    } else {
        Ok(false)
    }
}
pub fn execute(
    m: &mut TextModel,
    action: Action,
    o: &Settings,
    stops: bool,
    auto: u8,
    tokens: impl FnMut(&TextModel, usize) -> Tokens,
) -> Result<(), String> {
    let mut ctx = Context {
        virtual_line: None,
        m,
        o,
        rules: Rules::new(&o.language_rules),
        tokens,
        auto,
        stops,
    };
    match action {
        Action::Convert(spaces) => {
            let mut tx = Transaction::default();
            let pad = " ".repeat(o.tab_size);
            let b = &m.buffer;
            b.visit_lines(0..b.len(), |at, units| {
                let n = units.iter().take_while(|&&u| matches!(u, 9 | 32)).count();
                if n > 0 {
                    let old = String::from_utf16_lossy(&units[..n]);
                    tx.edit(
                        b,
                        at..at + n,
                        &if spaces {
                            old.replace('\t', &pad)
                        } else {
                            old.replace(&pad, "\t")
                        },
                    );
                }
                true
            });
            let c = m.cursors[0];
            tx.targets.push(Target::Track(c, command_stick(b, c)));
            apply_commands(m, vec![tx])?;
            m.indentation.insert_spaces = spaces;
            Ok(())
        }
        Action::Reindent(selected) => {
            let mut edits = vec![];
            if selected {
                for c in m.cursors.iter().copied() {
                    let r = selection(&m.buffer, c).range();
                    let end =
                        r.end.line - usize::from(r.start.line != r.end.line && r.end.column == 1);
                    ctx.reindent(r.start.line.saturating_sub(1).max(1), end, &mut edits);
                }
            } else {
                ctx.reindent(1, m.buffer.line_count(), &mut edits);
            }
            if edits.is_empty() {
                return Ok(());
            }
            edits.sort_by_key(|e| (e.range.start, e.range.end));
            let mut cursors = m.cursors.clone();
            for c in &mut cursors {
                let mut marker = TrackedRange {
                    range: c.range(),
                    stickiness: Stickiness::Always,
                    collapse_on_replace: false,
                };
                for e in edits.iter().rev() {
                    marker.accept_edit(e.range.clone(), e.text.len(), true);
                }
                let r = marker.range;
                *c = if c.active < c.anchor {
                    Cursor {
                        anchor: r.end,
                        active: r.start,
                    }
                } else if c.active == c.anchor {
                    Cursor::at(r.end)
                } else {
                    Cursor {
                        anchor: r.start,
                        active: r.end,
                    }
                };
            }
            m.stop_group();
            m.apply_with_markers(edits.into_iter().map(|e| (e, true)).collect(), false)?;
            m.cursors = multicursor::normalize(cursors);
            m.record_final_selection();
            m.stop_group();
            Ok(())
        }
        _ => {
            let commands = m
                .cursors
                .iter()
                .copied()
                .map(|c| match action {
                    Action::Tab => ctx.tab(c),
                    Action::Enter(keep) => ctx.enter(c, keep),
                    Action::LineBefore | Action::LineAfter => {
                        let n = m.buffer.position_at(c.active).line;
                        if action == Action::LineBefore && n == 1 {
                            replacement(&m.buffer, 0..0, m.buffer.eol, 0)
                        } else {
                            let at = m.buffer.line_end(if action == Action::LineBefore {
                                n - 1
                            } else {
                                n
                            });
                            ctx.enter(Cursor::at(at), false)
                        }
                    }
                    Action::Indent => ctx.shift(c, true),
                    Action::Outdent => ctx.shift(c, false),
                    _ => unreachable!(),
                })
                .collect();
            apply_commands(m, commands)
        }
    }
}
