use super::*;
fn whitespace(s: &str) -> &str {
    &s[..s.len() - s.trim_start_matches([' ', '\t']).len()]
}
fn spaces(s: &str, tab: usize) -> usize {
    s.bytes()
        .fold(0, |n, c| if c == 9 { n + tab - n % tab } else { n + 1 })
}
fn indent(n: usize, s: &Settings) -> String {
    if s.spaces {
        " ".repeat(n)
    } else {
        "\t".repeat(n / s.tab_size) + &" ".repeat(n % s.tab_size)
    }
}
fn indent_for(previous: Option<&str>, current: &str, s: &Settings) -> Option<usize> {
    let rules = s.language_rules.get("indentationRules")?;
    let matches = |name: &str, text: &str| {
        rules[name]
            .as_str()
            .or_else(|| rules[name]["source"].as_str())
            .and_then(|p| {
                regress::Regex::with_flags(p, rules[name]["flags"].as_str().unwrap_or("")).ok()
            })
            .is_some_and(|r| r.find(text).is_some())
    };
    let Some(prev) = previous else { return Some(0) };
    let mut n = spaces(whitespace(prev), s.tab_size);
    let opening_bracket = s.language_rules["brackets"]
        .as_array()
        .is_some_and(|pairs| {
            pairs
                .iter()
                .any(|p| p[0].as_str().is_some_and(|t| prev.trim_end().ends_with(t)))
        });
    if opening_bracket
        || matches("increaseIndentPattern", prev)
        || matches("indentNextLinePattern", prev)
    {
        n += s.indent_size;
    }
    if matches("decreaseIndentPattern", current) {
        n = n.saturating_sub(s.indent_size);
    }
    Some(n)
}
fn join(b: &PieceTree, cs: &[Cursor], tx: &mut Transaction) {
    let mut sels = cs.to_vec();
    sels.sort_by_key(|c| (c.range().start, c.range().end));
    let mut reduced: Vec<Cursor> = vec![];
    let mut primary = cs[0];
    for c in sels {
        if let Some(prev) = reduced.last_mut() {
            let a = selection(b, *prev).range();
            let z = selection(b, c).range();
            if prev.range().is_empty() && a.end.line == z.start.line {
                if *prev == primary {
                    primary = c;
                }
                *prev = c;
                continue;
            }
            if z.start.line <= a.end.line + usize::from(prev.range().is_empty()) {
                *prev = Cursor {
                    anchor: prev.range().start,
                    active: c.range().end,
                };
                continue;
            }
        }
        reduced.push(c);
    }
    let mut removed = 0;
    let mut first = Target::Position(selection(b, primary));
    for c in reduced {
        let sel = selection(b, c);
        let r = sel.range();
        let a = r.start.line;
        let z = if r.is_single_line() {
            (a + 1).min(b.line_count())
        } else {
            r.end.line
        };
        let mut content = line(b, a);
        let mut delta = 0;
        for i in a + 1..=z {
            let l = line(b, i);
            let rest = l.trim_start_matches([' ', '\t']);
            if rest.is_empty() {
                delta = 0;
                continue;
            }
            let space = !content.is_empty() && !content.ends_with([' ', '\t']);
            if !space && !content.is_empty() {
                content.truncate(
                    content
                        .trim_end_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
                        .len(),
                );
                content.push(' ');
            }
            if space {
                content.push(' ');
            }
            content.push_str(rest);
            delta = length(rest) + usize::from(space);
        }
        let range = b.line_start(a)..b.line_end(z);
        if !range.is_empty() {
            let offset = a - removed;
            let end = length(&content);
            let result = if c.range().is_empty() {
                Selection::at(Position::new(offset, end - delta + 1))
            } else if r.is_single_line() {
                Selection {
                    anchor: Position::new(offset, r.start.column),
                    active: r.end,
                }
            } else {
                let diff = (b.line_end(z) - b.line_start(z)) as isize - r.end.column as isize;
                Selection {
                    anchor: Position::new(offset, r.start.column),
                    active: Position::new(offset, end.saturating_add_signed(-diff)),
                }
            };
            if range.start <= primary.range().end && range.end >= primary.range().start {
                first = Target::Position(result)
            } else {
                tx.targets.push(Target::Position(result))
            }
            tx.edit(b, range, &content);
        }
        removed += z - a;
    }
    tx.targets.insert(0, first);
}
fn delete_boundary(b: &PieceTree, cs: &[Cursor], left: bool, tx: &mut Transaction) {
    let mut ranges: Vec<_> = cs
        .iter()
        .map(|c| {
            let r = selection(b, *c).range();
            let selection = c.range();
            if left {
                if selection.is_empty() && r.start.column == 1 {
                    b.line_end(r.start.line.saturating_sub(1).max(1))
                        .min(selection.start)..selection.start
                } else {
                    b.line_start(r.start.line)..selection.end
                }
            } else if selection.is_empty() {
                selection.start..if selection.end == b.line_end(r.end.line) {
                    b.line_start(r.end.line + 1)
                } else {
                    b.line_end(r.end.line)
                }
            } else {
                selection
            }
        })
        .collect();
    ranges.sort_by_key(|r| (r.start, r.end));
    let mut merged: Vec<Range<usize>> = vec![];
    for r in ranges {
        if let Some(last) = merged.last_mut() {
            if last.end >= r.start {
                last.end = last.end.max(r.end);
                continue;
            }
        }
        merged.push(r);
    }
    let mut deleted = 0;
    let primary = cs[0].range();
    for r in merged {
        let a = b.position_at(r.start);
        let z = b.position_at(r.end);
        let line = if left && z.column == 1 && deleted > 0 {
            a.line.saturating_sub(deleted)
        } else {
            a.line
        };
        let t = Target::Position(Selection::at(Position::new(line, a.column)));
        if r.start <= primary.end && r.end >= primary.start {
            tx.targets.insert(0, t);
        } else {
            tx.targets.push(t);
        }
        deleted += z.line - a.line;
        tx.edit(b, r, "");
    }
}
pub(super) fn build(
    b: &PieceTree,
    cs: &[Cursor],
    action: LineAction,
    s: &Settings,
    tx: &mut Transaction,
) -> Result<(), String> {
    use LineAction::*;
    match action {
        Join => join(b, cs, tx),
        DeleteLeft | DeleteRight => delete_boundary(b, cs, action == DeleteLeft, tx),
        Trim => {
            for i in 1..=b.line_count() {
                let l = line(b, i);
                let end = l.trim_end_matches([' ', '\t']);
                if end.len() != l.len() {
                    tx.edit(b, b.line_start(i) + length(end)..b.line_end(i), "");
                }
            }
            for &c in cs {
                tx.targets.push(Target::Track(c, command_stick(b, c)));
            }
        }
        Transpose => {
            for &c in cs {
                if !c.range().is_empty() {
                    tx.targets.push(Target::Track(c, Stickiness::Always));
                    continue;
                }
                let pos = b.position_at(c.active);
                let from = c.active.saturating_sub(1).max(b.line_start(pos.line));
                let end = b.line_end(pos.line);
                if c.active == end && pos.line == b.line_count() {
                    tx.targets.push(Target::Track(c, Stickiness::Always));
                    continue;
                }
                let to = if c.active == end {
                    b.line_start(pos.line + 1)
                } else {
                    c.active + 1
                };
                let mut units = b.slice(from..to);
                units.reverse();
                let result = normalize_eol(&String::from_utf16_lossy(&units), b.eol);
                tx.edit(b, from..to, &result);
                tx.targets
                    .push(Target::Inserted(from, length(&result), length(&result)));
            }
        }
        CopyUp | CopyDown | Duplicate | MoveUp | MoveDown => {
            let mut copied = HashSet::new();
            for &c in cs {
                let sel = selection(b, c);
                let r = sel.range();
                if action == Duplicate && !c.range().is_empty() {
                    let at = c.range().end;
                    let copy = text(b, c.range());
                    tx.edit(b, at..at, &copy);
                    tx.targets.push(Target::Inserted(at, 0, length(&copy)));
                    continue;
                }
                let down = matches!(action, CopyDown | Duplicate | MoveDown);
                if action == MoveUp && r.start.line == 1
                    || action == MoveDown && r.end.line == b.line_count()
                {
                    tx.targets.push(Target::Track(c, command_stick(b, c)));
                    continue;
                }
                let a = r.start.line;
                let z = r.end.line - usize::from(a < r.end.line && r.end.column == 1);
                let start = b.line_start(a);
                let stop = b.line_end(z);
                if !copied.insert((a, z)) {
                    tx.targets.push(Target::Track(c, command_stick(b, c)));
                    continue;
                }
                if matches!(action, CopyUp | CopyDown | Duplicate) {
                    let value = text(b, start..stop);
                    if down {
                        tx.edit(b, start..start, &(value + b.eol));
                    } else {
                        tx.edit(b, stop..stop, &(b.eol.to_owned() + &value));
                    }
                    let shift = if down {
                        tx.edits.last().unwrap().text.len()
                    } else {
                        0
                    };
                    tx.targets.push(Target::Inserted(
                        start,
                        c.anchor - start + shift,
                        c.active - start + shift,
                    ));
                    continue;
                }
                let other = if down { z + 1 } else { a - 1 };
                let mut moving = line(b, other);
                let mut indent_delta = 0isize;
                if start == stop {
                    let content = b.line_start(other)..b.line_end(other);
                    tx.edit(b, start..start, &moving);
                    tx.edit(b, content, "");
                } else {
                    if s.full_indent && s.language_rules.get("indentationRules").is_some() {
                        let previous = (1..if down { a } else { other })
                            .rev()
                            .map(|l| line(b, l))
                            .find(|s| !s.trim().is_empty());
                        if down {
                            if let Some(w) = indent_for(previous.as_deref(), &moving, s) {
                                let rest = moving.trim_start_matches([' ', '\t']);
                                moving = indent(w, s) + rest;
                            }
                        }
                        let prev = if down {
                            Some(moving.as_str())
                        } else {
                            previous.as_deref()
                        };
                        let first = line(b, a);
                        if let Some(w) = indent_for(prev, &first, s) {
                            indent_delta =
                                w as isize - spaces(whitespace(&first), s.tab_size) as isize;
                        }
                    }
                    if down {
                        tx.edit(b, stop..b.line_end(other), "");
                        tx.edit(b, start..start, &(moving + b.eol));
                    } else {
                        tx.edit(b, b.line_start(other)..start, "");
                        tx.edit(b, stop..stop, &(b.eol.to_owned() + &moving));
                    }
                    if indent_delta != 0 {
                        for n in a..=z {
                            let l = line(b, n);
                            let ws = whitespace(&l);
                            let new = indent(
                                spaces(ws, s.tab_size).saturating_add_signed(indent_delta),
                                s,
                            );
                            if new != ws {
                                tx.edit(b, b.line_start(n)..b.line_start(n) + ws.len(), &new);
                            }
                        }
                    }
                }
                let shifted = |p: Position| {
                    let old = line(b, p.line);
                    let change = if (a..=z).contains(&p.line) && indent_delta != 0 {
                        let old_indent = whitespace(&old);
                        let dest = indent(
                            spaces(old_indent, s.tab_size).saturating_add_signed(indent_delta),
                            s,
                        );
                        dest.len() as isize - old_indent.len() as isize
                    } else {
                        0
                    };
                    p.delta(if down { 1 } else { -1 }, change)
                };
                tx.targets.push(Target::Position(Selection {
                    anchor: shifted(sel.anchor),
                    active: shifted(sel.active),
                }));
            }
        }
        _ => return Err("Unsupported line operation".into()),
    }
    Ok(())
}
