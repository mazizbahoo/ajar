//! What a rewrite changed, word by word, so that nobody has to look for it.

use serde::Serialize;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "k", content = "text", rename_all = "lowercase")]
pub enum Chunk {
    Equal(String),
    Inserted(String),
    Deleted(String),
}
use Chunk::*;

/// The way back is quadratic even packed, and a running score still has to fit a `u16`.
pub const MAX_TOKENS: usize = 4_000;

pub fn diff(original: &str, modified: &str) -> Vec<Chunk> {
    if original == modified {
        return if original.is_empty() { vec![] } else { vec![Equal(original.into())] };
    }
    if original.is_empty() {
        return vec![Inserted(modified.into())];
    }
    if modified.is_empty() {
        return vec![Deleted(original.into())];
    }
    let (old, new) = (tokens(original), tokens(modified));
    if old.len() > MAX_TOKENS || new.len() > MAX_TOKENS {
        return vec![Deleted(original.into()), Inserted(modified.into())];
    }
    let inserts = insertions(&old, &new);
    let (mut i, mut j) = (old.len(), new.len());
    let mut back = vec![];
    while i > 0 || j > 0 {
        if i > 0 && j > 0 && old[i - 1] == new[j - 1] {
            back.push(Equal(old[i - 1].into()));
            (i, j) = (i - 1, j - 1);
        } else if j > 0 && (i == 0 || inserts((i - 1) * new.len() + j - 1)) {
            back.push(Inserted(new[j - 1].into()));
            j -= 1;
        } else {
            back.push(Deleted(old[i - 1].into()));
            i -= 1;
        }
    }
    back.into_iter().rev().fold(vec![], joined)
}

/// Words, and the runs between them, so that a change starts and ends at a word.
fn tokens(text: &str) -> Vec<&str> {
    let mut all = vec![];
    let (mut start, mut in_word) = (0, false);
    for (at, character) in text.grapheme_indices(true) {
        let is_word = character.chars().next().is_some_and(char::is_alphanumeric);
        if is_word != in_word && at > start {
            all.push(&text[start..at]);
            start = at;
        }
        in_word = is_word;
    }
    all.push(&text[start..]);
    all
}

/// Which places are reached by an insertion. Equal words show by themselves, so one bit is enough.
fn insertions(old: &[&str], new: &[&str]) -> impl Fn(usize) -> bool {
    let mut scores = vec![0u16; new.len() + 1];
    let mut bits = vec![0u8; (old.len() * new.len()).div_ceil(8)];
    for (i, word) in old.iter().enumerate() {
        let mut diagonal = 0;
        for (j, other) in new.iter().enumerate() {
            let above = scores[j + 1];
            if word == other {
                scores[j + 1] = diagonal + 1;
            } else if scores[j] >= above {
                scores[j + 1] = scores[j];
                let at = i * new.len() + j;
                bits[at >> 3] |= 1 << (at & 7);
            }
            diagonal = above;
        }
    }
    move |at| bits[at >> 3] & (1 << (at & 7)) != 0
}

/// Neighbours of one kind become one: a phrase that changed, not five words.
fn joined(mut all: Vec<Chunk>, next: Chunk) -> Vec<Chunk> {
    match (all.last_mut(), &next) {
        (Some(Equal(a)), Equal(b)) | (Some(Inserted(a)), Inserted(b)) | (Some(Deleted(a)), Deleted(b)) => a.push_str(b),
        _ => all.push(next),
    }
    all
}
