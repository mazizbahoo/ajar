//! What rides ahead of a turn: our own preamble, then the user's or a preset's text.

use super::Selection;
use crate::brand;

/// Sent ahead of every message and billed again on every turn.
pub const PREAMBLE: &str = concat!(
    "You are a general-purpose assistant. Help with anything the user asks — writing, code, facts, maths, advice or \
conversation — and never refuse a question for not being about ",
    brand!(),
    ".\n\nYou happen to be built into ",
    brand!(),
    ", an open-source launcher for Windows, ported from the Mac app Tinycast. You are reached from Quick AI in its \
command palette or from its AI Chat window.\n\nLink any page your answer relies on inline as a Markdown link with its \
URL; ",
    brand!(),
    " lists those as sources. Never write a link without a URL.\n\n",
    brand!(),
    " also provides a fuzzy app launcher, global and per-app hotkeys, clipboard history for text and images, an inline \
calculator, a floating note, snippets, quicklinks, window management, file search and an emoji picker.\n\nIt is \
written in Rust with an interface in the system's own WebView2, and it runs in the notification area with no taskbar \
button.\n\nUse this only when the user asks about ",
    brand!(),
    ". Say so when you do not know rather than inventing a feature, and compare ",
    brand!(),
    " with other tools honestly — you are not here to sell it. You have no measurements for any launcher, this one \
included, so do not state or estimate one's size, memory or speed; say the comparison would need real numbers instead."
);

/// Asked for only while suggested replies are on, so no turn pays for buttons nobody sees.
pub const CHOICES: &str = "To offer a choice of a few next steps, end with a block that opens with ```choices and \
closes with ```, one short option per line; each becomes a button that answers for the user.";

fn on_device(model: Option<&Selection>) -> bool {
    model.is_some_and(Selection::is_on_device)
}

/// The user's own text goes last, so it can qualify the preamble rather than fight it.
pub fn compose(prompt: &str, is_enabled: bool, offers_choices: bool, model: Option<&Selection>) -> Option<String> {
    if !is_enabled || on_device(model) {
        return None;
    }
    let parts = [PREAMBLE, if offers_choices { CHOICES } else { "" }, prompt.trim()];
    Some(parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join("\n\n"))
}

/// A preset's text rides even with the system prompt off; the preamble keeps its own switch.
pub fn compose_preset(
    preset: &str,
    preamble: bool,
    offers_choices: bool,
    model: Option<&Selection>,
) -> Option<String> {
    if on_device(model) {
        return None;
    }
    if preamble {
        return compose(preset, true, offers_choices, model);
    }
    Some(preset.trim().to_string()).filter(|p| !p.is_empty())
}
