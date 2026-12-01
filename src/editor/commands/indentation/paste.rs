// Copyright (c) Microsoft Corporation. MIT license.
// AutoIndentOnPaste, AutoIndentOnPasteCommand, getGoodIndentForLine and indentUtils.
use super::*;
use crate::editor::core::Range as ModelRange;

fn space_count(indent: &str, tab: usize) -> usize {
    indent.bytes().map(|c| if c == 9 { tab } else { 1 }).sum()
}
fn generate(count: usize, o: &Settings) -> String {
    if o.spaces {
        " ".repeat(count)
    } else {
        "\t".repeat(count / o.tab_size) + &" ".repeat(count % o.tab_size)
    }
}
impl<F: FnMut(&TextModel, usize) -> Tokens> Context<'_, F> {
    fn good_indent(&mut self, n: usize) -> Option<String> {
        let inherited = self.inherited(n, true, None)?;
        let current = self.processed_line(n);
        let decrease = Rules::test(&self.rules.decrease, &current);
        if let Some(prev) = inherited.line.filter(|&prev| {
            (prev..n.saturating_sub(1)).all(|i| self.raw(i).trim_matches(js_space).is_empty())
        }) {
            let raw = self.raw(prev);
            if let Some((action, append, remove)) = self.rules.on_enter(self.auto, "", &raw, "") {
                let old = ws(&raw);
                let mut indent = old[..old.len().saturating_sub(remove)].to_owned();
                match action {
                    1 | 2 => indent = shifted(&indent, true, self.o),
                    3 => indent = shifted(&indent, false, self.o),
                    _ => {}
                }
                if decrease {
                    indent = shifted(&indent, false, self.o);
                }
                indent += &append;
                return Some(ws(&indent).to_owned());
            }
        }
        Some(match (inherited.increase, decrease) {
            (true, false) => shifted(&inherited.indent, true, self.o),
            (false, true) => shifted(&inherited.indent, false, self.o),
            _ => inherited.indent,
        })
    }
    fn in_string(&mut self, p: Position) -> bool {
        let b = &self.m.buffer;
        let at = (p.column - 1).min((b.line_end(p.line) - b.line_start(p.line)).saturating_sub(1));
        (self.tokens)(self.m, p.line)
            .strings
            .iter()
            .any(|r| r.contains(&at))
    }
    fn paste_edits(&mut self, r: ModelRange, within_string: bool) -> Transaction {
        let b = &self.m.buffer;
        let mut tx = Transaction::default();
        let only_whitespace = (r.start.line..=r.end.line).all(|n| {
            let first = if n == r.start.line {
                b.offset_at(r.start)
            } else {
                b.line_start(n)
            };
            let end = if n == r.end.line {
                b.offset_at(r.end)
            } else {
                b.line_end(n)
            };
            let part = text(b, first..end);
            if n == r.start.line || n == r.end.line {
                part.trim_matches(js_space).is_empty()
            } else {
                ws(&part) == part
            }
        });
        if only_whitespace || (!within_string && (self.in_string(r.start) || self.in_string(r.end)))
        {
            return tx;
        }
        let first = r.start.line;
        let raw = self.raw(first);
        let preceding = text(b, b.line_start(first)..b.offset_at(r.start));
        if preceding.trim_matches(js_space).is_empty() {
            if let Some(wanted) = self.good_indent(first) {
                let old = ws(&raw);
                let count = space_count(&wanted, self.o.tab_size);
                if space_count(old, self.o.tab_size) != count {
                    let new = generate(count, self.o);
                    let start = b.line_start(first);
                    tx.edit(b, start..start + old.len(), &new);
                    self.virtual_line = Some((first, new + &raw[old.len()..]));
                } else if ![&self.rules.increase, &self.rules.decrease, &self.rules.next]
                    .iter()
                    .any(|rule| Rules::test(rule, &raw))
                {
                    return tx;
                }
            }
        }
        let Some(second) =
            (first + 1..=r.end.line).find(|&n| !self.raw(n).trim_matches(js_space).is_empty())
        else {
            return tx;
        };
        if let Some(wanted) = self.good_indent(second) {
            let tab = self.o.tab_size;
            let delta = space_count(&wanted, tab) as isize
                - space_count(ws(&self.raw(second)), tab) as isize;
            if delta != 0 {
                for n in second..=r.end.line {
                    let raw = self.raw(n);
                    let old = ws(&raw);
                    let new = generate(space_count(old, tab).saturating_add_signed(delta), self.o);
                    if new != old {
                        let start = b.line_start(n);
                        tx.edit(b, start..start + old.len(), &new);
                    }
                }
            }
        }
        tx
    }
}
pub fn adjust(
    m: &mut TextModel,
    range: ModelRange,
    o: &Settings,
    auto: u8,
    within_string: bool,
    cheap: bool,
    tokens: impl FnMut(&TextModel, usize) -> Tokens,
) -> Result<(), String> {
    let [cursor] = m.cursors.as_slice() else {
        return Ok(());
    };
    let cursor = *cursor;
    if !cheap || auto < 4 {
        return Ok(());
    }
    let mut ctx = Context {
        m,
        o,
        tokens,
        auto,
        stops: true,
        rules: Rules::new(&o.language_rules),
        virtual_line: None,
    };
    if !ctx.rules.has_rules {
        return Ok(());
    }
    let mut tx = ctx.paste_edits(range, within_string);
    if tx.edits.is_empty() {
        return Ok(());
    }
    let mut sticky = command_stick(&m.buffer, cursor);
    if let [edit] = tx.edits.as_slice() {
        if cursor.anchor == cursor.active {
            if edit.range.start == cursor.active {
                sticky = Stickiness::Before;
            } else if edit.range.end == cursor.active {
                sticky = Stickiness::After;
            }
        }
    }
    tx.targets.push(Target::Track(cursor, sticky));
    apply_commands(m, vec![tx])
}
