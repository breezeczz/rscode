// Copyright (c) Microsoft Corporation. MIT license.
// CompositionState._deduceOutcome and TypeOperations.compositionEndWithInterceptors.
use super::*;

struct LineState {
    text: Vec<u16>,
    selection: Range<usize>,
}
pub struct Composition(Option<Vec<LineState>>);
struct Outcome {
    deleted: Vec<u16>,
    inserted: Vec<u16>,
    selected: Range<usize>,
}
impl Composition {
    pub fn capture(m: &TextModel) -> Self {
        Self(
            m.cursors
                .iter()
                .map(|c| {
                    let r = c.range();
                    let line = m.buffer.position_at(r.start).line;
                    if m.buffer.position_at(r.end).line != line {
                        return None;
                    }
                    let at = m.buffer.line_start(line);
                    Some(LineState {
                        text: m.buffer.slice(at..m.buffer.line_end(line)),
                        selection: r.start - at..r.end - at,
                    })
                })
                .collect(),
        )
    }
    fn outcome(self, m: &TextModel) -> Option<Vec<Outcome>> {
        let original = self.0?;
        let current = Self::capture(m).0?;
        if original.len() != current.len() {
            return None;
        }
        Some(
            original
                .iter()
                .zip(current)
                .map(|(old, now)| {
                    let prefix = old
                        .text
                        .iter()
                        .zip(&now.text)
                        .take(old.selection.start.min(now.selection.start))
                        .take_while(|(a, b)| a == b)
                        .count();
                    let end = (old.text.len() - old.selection.end)
                        .min(now.text.len() - now.selection.end);
                    let suffix = old
                        .text
                        .iter()
                        .rev()
                        .zip(now.text.iter().rev())
                        .take(end)
                        .take_while(|(a, b)| a == b)
                        .count();
                    Outcome {
                        deleted: old.text[prefix..old.text.len() - suffix].to_vec(),
                        inserted: now.text[prefix..now.text.len() - suffix].to_vec(),
                        selected: old.selection.start - prefix..old.selection.end - prefix,
                    }
                })
                .collect(),
        )
    }
}
impl Input<'_> {
    pub fn composition_end(
        &self,
        m: &mut TextModel,
        closed: &mut Closed,
        before: Composition,
        syntax: &mut impl Syntax,
    ) -> Result<bool, String> {
        let Some(result) = before.outcome(m) else {
            return Ok(false);
        };
        let Some(&ch) = result.first().and_then(|r| r.inserted.first()) else {
            return Ok(false);
        };
        if !self.language.accepts(ch) || result.iter().any(|r| r.inserted.as_slice() != [ch]) {
            return Ok(false);
        }
        if result.iter().any(|r| !r.deleted.is_empty()) {
            let quoted = is_quote(u32::from(ch));
            if matches!(self.config.surround, Surround::Never)
                || self.config.surround == Surround::Quotes && !quoted
                || self.config.surround == Surround::Brackets && quoted
            {
                return Ok(false);
            }
            let Some(pair) = self
                .language
                .surrounding
                .iter()
                .find(|p| p.open.as_slice() == [ch])
            else {
                return Ok(false);
            };
            if m.cursors.iter().any(|c| !c.range().is_empty())
                || result.iter().any(|r| {
                    r.selected != (0..r.deleted.len())
                        || !r.deleted.is_empty() && r.deleted.iter().all(|u| matches!(u, 9 | 32))
                        || quoted && r.deleted.len() == 1 && is_quote(u32::from(r.deleted[0]))
                })
            {
                return Ok(false);
            }
            let commands = m
                .cursors
                .iter()
                .zip(&result)
                .map(|(c, r)| {
                    let mut tx = Transaction::default();
                    let mut text = r.deleted.clone();
                    text.extend(&pair.close);
                    tx.edit(&m.buffer, c.range(), &String::from_utf16_lossy(&text));
                    tx.targets
                        .push(Target::Inserted(c.active, 0, r.deleted.len()));
                    tx
                })
                .collect();
            apply_commands(m, commands)?;
            m.continue_typing_other();
            return Ok(true);
        }
        closed.validate(m, &m.cursors.clone());
        if self.overtype(m, &closed.ranges(m), ch) {
            let commands = m
                .cursors
                .iter()
                .map(|c| {
                    let mut tx = Transaction::default();
                    tx.edit(&m.buffer, c.active..c.active + 1, "");
                    tx.targets.push(Target::Inserted(c.active, 0, 0));
                    tx
                })
                .collect();
            apply_commands(m, commands)?;
            m.continue_typing_other();
            return Ok(true);
        }
        if let Some((_, close)) =
            self.language
                .closing(m, ch, self.config, self.separators, syntax, true)
        {
            self.complete_pair(m, closed, "", &close, true)?;
            return Ok(true);
        }
        Ok(false)
    }
}
