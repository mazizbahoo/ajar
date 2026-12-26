//! A note nobody has named shows its first line, without the Markdown in it. The interface reads the same Markdown
//! for the editor (`ui/src/notes/markdown.ts`); both are held to the cases in `ui/tests/notes-parsing.json`.

use unicode_segmentation::UnicodeSegmentation;

const UNTITLED: &str = "Untitled";
/// Enough of a file for the characters looked at, even where each takes four bytes.
pub(super) const HEAD: usize = 4096;
const LOOKED_AT: usize = 1024;
const SHOWN: usize = 120;

/// Only the names we give ourselves: `Untitled`, `Untitled 2` and so on.
pub fn is_unnamed(title: &str) -> bool {
    let Some(rest) = title.strip_prefix(UNTITLED) else { return false };
    rest.is_empty() || rest.strip_prefix(' ').is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}
pub fn display_name(title: &str) -> String {
    if !is_unnamed(title) {
        return title.into();
    }
    format!("{}{}", tr!("Untitled"), &title[UNTITLED.len()..])
}

/// The first line with anything to read on it.
pub fn first_line(source: &str) -> Option<String> {
    let end = source.grapheme_indices(true).nth(LOOKED_AT).map_or(source.len(), |(i, _)| i);
    let head = source[..end].replace("\r\n", "\n");
    let lines: Vec<&str> = head.split(['\n', '\r', '\u{85}', '\u{2028}', '\u{2029}']).collect();
    let mut fence: Option<(u8, usize)> = None;
    let mut table = 0;
    for (n, line) in lines.iter().enumerate() {
        let body = line.trim_start_matches([' ', '\t']);
        let columns: usize = line[..line.len() - body.len()].bytes().map(|b| if b == b'\t' { 4 } else { 1 }).sum();
        let shown = if let Some((mark, length)) = fence {
            let run = body.bytes().take_while(|b| *b == mark).count();
            if columns <= 3 && run >= length && is_blank(&body[run..]) {
                fence = None;
                continue;
            }
            line.to_string()
        } else if let Some(open) = fence_of(body).filter(|_| columns <= 3) {
            fence = Some(open);
            continue;
        } else if n < table || (is_plain(body, columns) && is_table(line, lines.get(n + 1).copied())) {
            table = table.max(n + 2);
            line.to_string()
        } else {
            match content(body, columns) {
                Some(content) => unmarked(if is_plain(body, columns) { line } else { content }),
                None => continue,
            }
        };
        let shown = shown.trim();
        if !shown.is_empty() {
            return Some(shown.graphemes(true).take(SHOWN).collect());
        }
    }
    None
}
fn is_blank(s: &str) -> bool {
    s.bytes().all(|b| b == b' ' || b == b'\t')
}
fn fence_of(body: &str) -> Option<(u8, usize)> {
    let mark = *body.as_bytes().first().filter(|b| matches!(b, b'`' | b'~'))?;
    let length = body.bytes().take_while(|b| *b == mark).count();
    (length >= 3 && !(mark == b'`' && body[length..].contains('`'))).then_some((mark, length))
}
fn is_plain(body: &str, columns: usize) -> bool {
    content(body, columns).is_some_and(|c| c.len() == body.len())
}
/// What follows a line's own marker; none where the line is nothing but syntax.
fn content(body: &str, columns: usize) -> Option<&str> {
    let bytes = body.as_bytes();
    let spaced = |at: usize| bytes.get(at).is_none_or(|b| matches!(b, b' ' | b'\t'));
    if columns <= 3 {
        if let Some(mark) = bytes.first().filter(|b| matches!(b, b'-' | b'*' | b'_')) {
            if bytes.iter().filter(|b| *b == mark).count() >= 3 && bytes.iter().all(|b| b == mark || matches!(b, b' ' | b'\t')) {
                return None;
            }
        }
        let hashes = bytes.iter().take_while(|b| **b == b'#').count();
        if (1..=6).contains(&hashes) && spaced(hashes) {
            return Some(&body[(hashes + 1).min(body.len())..]);
        }
        if let Some(mut quoted) = body.strip_prefix('>') {
            loop {
                quoted = quoted.strip_prefix(' ').unwrap_or(quoted);
                match quoted.strip_prefix('>') {
                    Some(deeper) => quoted = deeper,
                    None => return Some(quoted),
                }
            }
        }
    }
    if matches!(bytes, [b'-' | b'*' | b'+', b' ', b'[', b' ' | b'x' | b'X', b']', ..]) && spaced(5) {
        return Some(&body[6.min(body.len())..]);
    }
    if matches!(bytes, [b'-' | b'*' | b'+', b' ' | b'\t', ..]) {
        return Some(&body[2..]);
    }
    let digits = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
    if (1..=9).contains(&digits) && matches!(bytes[digits..], [b'.' | b')', b' ' | b'\t', ..]) {
        return Some(&body[digits + 2..]);
    }
    Some(body)
}
/// A header and the row of dashes under it, with as many cells.
fn is_table(line: &str, next: Option<&str>) -> bool {
    let Some((head, rule)) = cells(line).zip(next.and_then(cells)) else { return false };
    let is_rule = |c: &str| {
        let c = c.trim_matches([' ', '\t']);
        let dashes = c.strip_prefix(':').unwrap_or(c);
        let dashes = dashes.strip_suffix(':').unwrap_or(dashes);
        !dashes.is_empty() && dashes.bytes().all(|b| b == b'-')
    };
    head.len() == rule.len() && rule.iter().all(|c| is_rule(c))
}
fn cells(line: &str) -> Option<Vec<String>> {
    let row = line.trim_matches([' ', '\t']);
    let mut cells = vec![String::new()];
    let mut letters = row.chars();
    while let Some(c) = letters.next() {
        match c {
            '|' => cells.push(String::new()),
            '\\' => cells.last_mut()?.extend(letters.next()),
            c => cells.last_mut()?.push(c),
        }
    }
    if cells.len() == 1 {
        return None;
    }
    if row.starts_with('|') {
        cells.remove(0);
    }
    if row.ends_with('|') && row.len() > 1 {
        cells.pop();
    }
    Some(cells)
}

/// The text without the marks around emphasis, code and links.
fn unmarked(text: &str) -> String {
    let t: Vec<char> = text.chars().collect();
    let mut hidden = vec![false; t.len()];
    scan(&t, 0, t.len(), false, &mut hidden);
    t.iter().zip(&hidden).filter(|(_, h)| !**h).map(|(c, _)| c).collect()
}
fn hide(hidden: &mut [bool], from: usize, to: usize) {
    hidden[from..to].fill(true);
}
fn run(t: &[char], from: usize, end: usize) -> usize {
    t[from..end].iter().take_while(|c| **c == t[from]).count()
}
fn scan(t: &[char], start: usize, end: usize, in_label: bool, hidden: &mut [bool]) {
    let mut literal = vec![false; t.len()];
    let mut i = start;
    while i < end {
        let next = match t[i] {
            '\\' if i + 1 < end && t[i + 1].is_ascii_punctuation() => i + 2,
            '`' => code(t, i, end, hidden),
            '[' if !in_label => match link(t, i, end) {
                Some((label, close)) => {
                    if i > start && t[i - 1] == '!' {
                        literal[i - 1] = true;
                    } else {
                        hide(hidden, i, i + 1);
                        hide(hidden, label, close);
                        scan(t, i + 1, label, true, hidden);
                    }
                    close
                }
                None => i,
            },
            'h' | 'H' if !in_label && (i == start || !t[i - 1].is_alphanumeric()) => address(t, i, end),
            _ => i,
        };
        if next > i {
            literal[i..next].fill(true);
            i = next;
        } else {
            i += 1;
        }
    }
    emphasis(t, start, end, &literal, hidden);
}
fn code(t: &[char], start: usize, end: usize, hidden: &mut [bool]) -> usize {
    let length = run(t, start, end);
    let mut i = start + length;
    while i < end {
        if t[i] != '`' {
            i += 1;
            continue;
        }
        let close = run(t, i, end);
        if close == length {
            hide(hidden, start, start + length);
            hide(hidden, i, i + close);
            return i + close;
        }
        i += close;
    }
    start + length
}
/// Where the label ends and where the whole link does.
fn link(t: &[char], open: usize, end: usize) -> Option<(usize, usize)> {
    let (mut depth, mut i) = (0, open);
    let label = loop {
        match t.get(i).filter(|_| i < end)? {
            '\\' => i += 1,
            '[' => depth += 1,
            ']' if depth == 1 => break i,
            ']' => depth -= 1,
            _ => {}
        }
        i += 1;
    };
    if label + 1 >= end || t[label + 1] != '(' {
        return None;
    }
    (depth, i) = (0, label + 2);
    while i < end {
        match t[i] {
            c if c.is_whitespace() => return None,
            '\\' => i += 1,
            '(' => depth += 1,
            ')' if depth == 0 => return Some((label, i + 1)),
            ')' => depth -= 1,
            _ => {}
        }
        i += 1;
    }
    None
}
fn address(t: &[char], start: usize, end: usize) -> usize {
    let word: String = t[start..end].iter().take_while(|c| !c.is_whitespace()).collect();
    let scheme = ["https://", "http://"].into_iter().find(|s| word.get(..s.len()).is_some_and(|w| w.eq_ignore_ascii_case(s)));
    let Some(scheme) = scheme else { return start };
    let mut link = &word[scheme.len()..];
    let count = |s: &str, c| s.matches(c).count();
    while link.ends_with(['.', ',', ';', ':', '!', '?', '*', '_', '~']) || (link.ends_with(')') && count(link, ')') > count(link, '(')) {
        link = &link[..link.len() - 1];
    }
    if link.is_empty() { start } else { start + scheme.len() + link.chars().count() }
}
fn emphasis(t: &[char], start: usize, end: usize, literal: &[bool], hidden: &mut [bool]) {
    let mut open: Vec<(char, usize, usize)> = vec![];
    let mut i = start;
    while i < end {
        let c = t[i];
        if literal[i] || !matches!(c, '*' | '_' | '~') {
            i += 1;
            continue;
        }
        let mut from = i;
        while i < end && t[i] == c && !literal[i] {
            i += 1;
        }
        let mut to = i;
        if c == '~' && to - from != 2 {
            continue;
        }
        let before = (from > start).then(|| t[from - 1]);
        let after = t.get(to).filter(|_| to < end).copied();
        let mut opens = after.is_some_and(|a| !a.is_whitespace());
        let mut closes = before.is_some_and(|b| !b.is_whitespace());
        if c == '_' {
            opens &= !before.is_some_and(char::is_alphanumeric);
            closes &= !after.is_some_and(char::is_alphanumeric);
        }
        if to - from > 3 && opens != closes {
            if opens { from = to - 3 } else { to = from + 3 }
        }
        while closes && to > from {
            let Some(at) = open.iter().rposition(|o| o.0 == c) else { break };
            let (_, o_from, o_to) = open[at];
            let used = if c == '~' { 2 } else { (o_to - o_from).min(to - from).min(3) };
            hide(hidden, o_to - used, o_to);
            hide(hidden, from, from + used);
            open[at].2 -= used;
            from += used;
            open.truncate(if open[at].2 > o_from { at + 1 } else { at });
        }
        if opens && to > from {
            open.push((c, from, to));
        }
    }
}
