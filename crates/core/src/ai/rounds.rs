//! Lets a route call tools: it asks again until the model stops calling or a limit ends the turn.

use super::{bounded, Event, Message, Request, Role, Tool, ToolCall, ToolResult, Trouble, MAX_TURN_HISTORY_BYTES};
use serde_json::Value;

/// Asks one route once, handing on each event as it comes.
pub type Ask<'a> = dyn FnMut(&Request, &mut dyn FnMut(Event)) -> Result<(), Trouble> + 'a;

pub struct Loop<'a> {
    pub ask: &'a mut Ask<'a>,
    pub tools: Vec<Tool>,
    pub max_rounds: Option<usize>,
    pub invoke: &'a mut dyn FnMut(&ToolCall) -> ToolResult,
    pub is_stopped: &'a dyn Fn() -> bool,
}

#[derive(Default)]
struct Round {
    text: String,
    calls: Vec<ToolCall>,
    items: Vec<Value>,
}

impl Loop<'_> {
    pub fn run(self, request: &Request, out: &mut dyn FnMut(Event)) -> Result<(), Trouble> {
        let mut messages = request.messages.clone();
        let (mut spent, mut carried, mut rounds) = (0, 0, 0);
        while carried < MAX_TURN_HISTORY_BYTES && self.max_rounds.is_none_or(|max| rounds < max) {
            rounds += 1;
            let mut round = Round::default();
            // Text goes straight to the transcript; calls are collected.
            (self.ask)(&request.continuing(messages.clone(), self.tools.clone()), &mut |event| match event {
                Event::Text(text) => {
                    round.text += &text;
                    out(Event::Text(text));
                }
                Event::CallRequested(call) => round.calls.push(call),
                Event::ResponseOutput(items) => round.items = items,
                // Ours to send, once the model has stopped asking for tools.
                Event::Finished => {}
                event => out(event),
            })?;
            if (self.is_stopped)() {
                return Ok(());
            }
            if round.calls.is_empty() {
                out(Event::Finished);
                return Ok(());
            }
            carried += if round.items.is_empty() {
                round.text.len() + round.calls.iter().map(|c| c.arguments.len()).sum::<usize>()
            } else {
                serde_json::to_vec(&round.items).map_or(0, |all| all.len())
            };
            messages.push(Message {
                calls: round.calls.clone(),
                response_items: round.items,
                ..Message::new(Role::Assistant, &round.text)
            });
            for call in round.calls {
                let tool = self.tools.iter().find(|t| t.name == call.name);
                out(Event::Call {
                    id: call.id.clone(),
                    origin: tool.map_or(String::new(), |t| t.origin.clone()),
                    title: tool.map_or(&call.name, |t| &t.title).clone(),
                });
                let result = bounded((self.invoke)(&call), &mut spent);
                if (self.is_stopped)() {
                    return Ok(());
                }
                out(Event::Result { id: call.id, is_error: result.is_error });
                carried += result.content.len();
                messages.push(Message::result(result));
            }
        }
        Err(Trouble::Failed(if carried >= MAX_TURN_HISTORY_BYTES {
            tr!("Stopped because this turn's tool history is too large.")
        } else {
            tr!("Stopped after %@ rounds of tool calls.", rounds.to_string())
        }))
    }
}
