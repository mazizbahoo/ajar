//! Makes a transcript fit the text it goes into.

/// The text around the caret.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Context {
    trailing: Option<char>,
    last_visible: Option<char>,
    new_paragraph: bool,
    following: Option<char>,
}
impl Context {
    pub fn new(before: &str, after: &str) -> Self {
        let visible = before.trim_end();
        Self {
            trailing: before.chars().last(),
            last_visible: visible.chars().last(),
            new_paragraph: before[visible.len()..].contains(['\n', '\r', '\u{2028}', '\u{2029}']),
            following: after.chars().next(),
        }
    }
}

/// Drops the words at the start that were already written: every piece hears the end of the one before again.
pub fn strip_echo(text: &str, previous: &str) -> String {
    let plain = |w: &str| w.to_lowercase().trim_matches(|c: char| !c.is_alphanumeric()).to_owned();
    let words = |t: &str| t.split(' ').filter(|w| !w.is_empty()).map(plain).collect::<Vec<_>>();
    let (head, tail) = (words(text), words(previous));
    let tail = &tail[tail.len().saturating_sub(8)..];
    let mut drop = 0;
    // The first words may be the rest of one that was cut in two.
    for skip in 0..head.len().min(3) {
        let least = if skip == 0 { 1 } else { skip + 1 };
        let most = tail.len().min(head.len() - skip);
        let run = (least..=most).rev().find(|run| head[skip..skip + run] == tail[tail.len() - run..]);
        drop = drop.max(run.map_or(0, |run| skip + run));
    }
    let mut rest = text;
    for _ in 0..drop {
        rest = rest.trim_start();
        rest = &rest[rest.find(char::is_whitespace).unwrap_or(rest.len())..];
    }
    if rest.trim().is_empty() { String::new() } else { rest.to_owned() }
}

pub fn format(transcript: &str, context: Option<&Context>, adapts_capitals: bool) -> String {
    let mut text = transcript.trim().to_owned();
    let (Some(context), Some(first)) = (context, text.chars().next()) else { return text };
    if adapts_capitals && first.is_alphabetic() {
        let starts = context.new_paragraph || context.last_visible.is_none_or(|c| ".!?".contains(c));
        let new: String = if starts { first.to_uppercase().collect() } else { first.to_lowercase().collect() };
        text.replace_range(..first.len_utf8(), &new);
    }
    const CLOSES: &str = ".,!?;:)]}/\"'”";
    let leads = |c: char| !c.is_whitespace() && !"([{/\"'‘’“—-".contains(c);
    if context.trailing.is_some_and(leads) && !text.starts_with(|c| CLOSES.contains(c)) {
        text.insert(0, ' ');
    }
    if context.following.is_some_and(|c| !c.is_whitespace() && !CLOSES.contains(c)) && !text.ends_with(char::is_whitespace) {
        text.push(' ');
    }
    text
}
