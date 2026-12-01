// Copyright (c) Microsoft Corporation. MIT license.
// BasicInplaceReplace, EditorWorker.$navigateValueSet and InPlaceReplaceCommand.
use super::{
    core::Range as ModelRange,
    decoration_store::{DecorationId, Delta, Options},
    model::{Cursor, Edit, TextModel},
    piece_tree::PieceTree,
    word_helper::word_at,
};
use std::{
    ops::Range,
    sync::{Arc, LazyLock},
    time::{Duration, Instant},
};
const SETS: &[&[&str]] = &[
    &["true", "false"],
    &["True", "False"],
    &[
        "Private",
        "Public",
        "Friend",
        "ReadOnly",
        "Partial",
        "Protected",
        "WriteOnly",
    ],
    &["public", "protected", "private"],
];
pub(super) fn js_space(c: char) -> bool {
    matches!(c,'\u{9}'..='\u{d}'|' '|'\u{a0}'|'\u{1680}'|'\u{2000}'..='\u{200a}'|'\u{2028}'|'\u{2029}'|'\u{202f}'|'\u{205f}'|'\u{3000}'|'\u{feff}')
}
// Numeric strings for which both Number and parseFloat yield the same, non-NaN value.
fn number(value: &str) -> Option<f64> {
    let s = value.trim_matches(js_space);
    match s {
        "Infinity" | "+Infinity" => return Some(f64::INFINITY),
        "-Infinity" => return Some(f64::NEG_INFINITY),
        _ => {}
    }
    if let Some(digits) = ["0x", "0X", "0o", "0O", "0b", "0B"]
        .iter()
        .find_map(|p| s.strip_prefix(p))
    {
        return (!digits.is_empty() && digits.bytes().all(|c| c == b'0')).then_some(0.);
    }
    if !s
        .bytes()
        .all(|c| matches!(c, b'0'..=b'9' | b'.' | b'-' | b'+' | b'e' | b'E'))
    {
        return None;
    }
    s.parse().ok()
}
fn js_string(n: f64) -> String {
    if n.is_nan() {
        return "NaN".into();
    }
    if n == f64::INFINITY {
        return "Infinity".into();
    }
    if n == f64::NEG_INFINITY {
        return "-Infinity".into();
    }
    if n == 0. {
        return "0".into();
    }
    let shortest = serde_json::to_string(&n.abs()).unwrap();
    let (mantissa, exp) = shortest
        .split_once(['E', 'e'])
        .map_or((shortest.as_str(), 0), |(a, b)| {
            (a, b.parse::<i32>().unwrap())
        });
    let mut k = mantissa.find('.').unwrap_or(mantissa.len()) as i32 + exp;
    let digits = mantissa.replace('.', "");
    let significant = digits.trim_start_matches('0');
    k -= (digits.len() - significant.len()) as i32;
    let digits = significant.trim_end_matches('0');
    let mut out = if n < 0. {
        "-".to_owned()
    } else {
        String::new()
    };
    if (1..=21).contains(&k) {
        let split = (k as usize).min(digits.len());
        out.push_str(&digits[..split]);
        if split < digits.len() {
            out.push('.');
            out.push_str(&digits[split..]);
        } else {
            out.extend(std::iter::repeat_n('0', k as usize - split));
        }
    } else if (-5..=0).contains(&k) {
        out.push_str("0.");
        out.extend(std::iter::repeat_n('0', (-k) as usize));
        out.push_str(digits);
    } else {
        out.push_str(&digits[..1]);
        if digits.len() > 1 {
            out.push('.');
            out.push_str(&digits[1..]);
        }
        out.push('e');
        if k > 0 {
            out.push('+');
        }
        out.push_str(&(k - 1).to_string());
    }
    out
}
pub fn next_value(value: &str, next: bool) -> Option<String> {
    if let Some(n) = number(value) {
        if n == 0. && !next {
            return None;
        }
        let places = value
            .rsplit_once('.')
            .map_or(value, |(_, r)| r)
            .encode_utf16()
            .count();
        // V8 Math.pow(10,23) rounds one ULP above decimal 1e23.
        let precision = match places {
            0..=22 => 10u128.pow(places as u32) as f64,
            23 => f64::from_bits(1e23f64.to_bits() + 1),
            24..=308 => format!("1e{places}").parse::<f64>().unwrap(),
            _ => f64::INFINITY,
        };
        let scaled = (n * precision).floor();
        return Some(js_string(
            (scaled + if next { precision } else { -precision }) / precision,
        ));
    }
    SETS.iter().find_map(|set| {
        let i = set.iter().position(|v| *v == value)?;
        let n = if next {
            (i + 1) % set.len()
        } else {
            (i + set.len() - 1) % set.len()
        };
        Some(set[n].to_owned())
    })
}
#[derive(Clone, Copy)]
pub struct Request {
    pub identity: u64,
    version: u64,
    selection: Cursor,
}
pub struct Replacement {
    range: Range<usize>,
    text: Vec<u16>,
}
impl Request {
    pub fn capture(m: &TextModel) -> Option<Self> {
        let c = *m.cursors.first()?;
        (!m.too_large_for_sync
            && m.buffer.position_at(c.anchor).line == m.buffer.position_at(c.active).line)
            .then_some(Self {
                identity: m.identity,
                version: m.version,
                selection: c,
            })
    }
    pub fn resolve(&self, b: &PieceTree, next: bool) -> Option<Replacement> {
        let mut selected = self.selection.range();
        let p = b.position_at(selected.start);
        let word = word_at(b, p, None)?;
        if selected.is_empty() {
            selected.end = (selected.end + 1).min(b.line_end(p.line));
        }
        for range in [selected, word] {
            let old = String::from_utf16_lossy(&b.slice(range.clone()));
            if let Some(s) = next_value(&old, next) {
                return Some(Replacement {
                    range,
                    text: s.encode_utf16().collect(),
                });
            }
        }
        None
    }
    pub fn apply(
        &self,
        m: &mut TextModel,
        edit: Replacement,
    ) -> Result<Option<ModelRange>, String> {
        if self.identity != m.identity
            || self.version != m.version
            || m.cursors
                .first()
                .is_none_or(|c| c.active != self.selection.active)
        {
            return Ok(None);
        }
        let start = edit.range.start;
        let end = start + edit.text.len();
        let select = !self.selection.range().is_empty() || edit.text.len() > 1;
        let primary = m.cursors[0];
        let before = std::mem::replace(&mut m.cursors, vec![primary]);
        m.stop_group();
        if let Err(error) = m.apply(
            vec![Edit {
                range: edit.range,
                text: edit.text,
            }],
            false,
        ) {
            m.cursors = before;
            return Err(error);
        }
        m.cursors = vec![if select {
            Cursor {
                anchor: start,
                active: end,
            }
        } else {
            Cursor::at(self.selection.active.min(end))
        }];
        m.record_final_selection();
        m.stop_group();
        Ok(Some(ModelRange::new(
            m.buffer.position_at(start),
            m.buffer.position_at(end),
        )))
    }
}
static MARK: LazyLock<Arc<Options>> = LazyLock::new(|| {
    Arc::new(Options::new(
        serde_json::json!({"description":"in-place-replace","className":"valueSetReplacement"}),
    ))
});
pub struct Highlight {
    pub id: DecorationId,
    pub deadline: Instant,
}
impl Highlight {
    pub fn install(
        m: &mut TextModel,
        owner: u64,
        range: ModelRange,
        now: Instant,
        old: Option<Self>,
    ) -> Self {
        let old = old.map(|o| o.id);
        let id = m.decorations.delta(
            &m.buffer,
            owner,
            old.as_slice(),
            &[Delta {
                range,
                options: MARK.clone(),
            }],
            false,
        )[0];
        Self {
            id,
            deadline: now + Duration::from_millis(350),
        }
    }
    pub fn clear(&self, m: &mut TextModel, owner: u64) {
        m.decorations
            .delta(&m.buffer, owner, &[self.id], &[], false);
    }
}
