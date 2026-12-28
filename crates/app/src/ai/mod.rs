//! AI at work: the routes a reply comes from, and the chats that show it.

mod bridge;
pub mod chats;
pub mod codex;
pub mod command;
mod files;
pub mod gauge;
pub mod http;
pub mod state;
pub(crate) mod usage;
pub mod view;

use ajar_core::ai::{Event, Tool, ToolCall, ToolResult};
use ajar_platform::commands::Stop;
use std::sync::Arc;

/// Takes each event of a reply as it comes.
pub type Out<'a> = dyn FnMut(Event) + 'a;
/// Whether a command may call this tool of this server. Waits for the user, but not past the turn's end.
pub type Consent = Arc<dyn Fn(&str, &str, &Stop) -> bool + Send + Sync>;
/// The tools one turn may call through us.
#[derive(Clone)]
pub struct Toolbox {
    pub tools: Vec<Tool>,
    pub most: Option<usize>,
    pub invoke: Arc<dyn Fn(&ToolCall, &Stop) -> ToolResult + Send + Sync>,
}
