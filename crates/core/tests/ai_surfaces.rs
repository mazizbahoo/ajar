//! Chats being written, and the two surfaces that share them, with the original's cases.

use ajar_core::ai::chat::*;
use ajar_core::ai::history::History;
use ajar_core::ai::live::*;
use ajar_core::ai::policy::{NewChatAfter, OpensTo};
use ajar_core::ai::presets::Preset;
use ajar_core::ai::*;
use tempfile::TempDir;
use uuid::Uuid;

const NOW: f64 = 1_000_000.0;

struct Rig {
    folder: TempDir,
    history: History,
    chats: Surfaces,
}
impl Rig {
    fn new() -> Self {
        let folder = TempDir::new().unwrap();
        let mut history = History::new(folder.path());
        history.load();
        Self { folder, history, chats: Surfaces::new(NOW) }
    }
    fn reopened(&self) -> History {
        let mut history = History::new(self.folder.path());
        history.load();
        history
    }
    fn saved(&mut self, text: &str, at: f64) -> Uuid {
        let mut session = Session::new(at);
        session.append(ChatMessage::new(Role::User, text, at));
        session.append(ChatMessage::new(Role::Assistant, "answer", at));
        self.history.save(&session);
        session.id
    }
    /// Sends in the window and leaves the reply arriving.
    fn ask(&mut self, text: &str) -> Request {
        self.chats.window().send(text, Asking::default(), &mut self.history, NOW).unwrap()
    }
    fn events(&mut self, events: Vec<Event>) -> bool {
        let mut is_whole = false;
        for event in events {
            is_whole = self.chats.window().receive(event, &mut self.history, NOW);
        }
        is_whole
    }
    fn answer(&mut self, question: &str, reply: &str) -> Request {
        let request = self.ask(question);
        self.events(vec![Event::Text(reply.into()), Event::Finished]);
        request
    }
    fn policy(&mut self, opens: OpensTo, after: NewChatAfter, now: f64) {
        self.chats.apply_open_policy(opens, after, &mut self.history, now);
    }
    fn on_recent(&mut self) -> Uuid {
        let recent = self.saved("last question", NOW - 60.0);
        self.policy(OpensTo::Recent, NewChatAfter::FiveMinutes, NOW);
        assert!(self.chats.window().holds(recent));
        recent
    }
}
fn texts(session: &Session) -> Vec<&str> {
    session.messages.iter().map(|m| m.text.as_str()).collect()
}
fn asked(request: &Request) -> Vec<&str> {
    request.messages.iter().map(|m| m.text.as_str()).collect()
}
fn image(stamp: u8) -> Attachment {
    let image = Image { data: vec![0x89, stamp], mime: "image/png".into() };
    Attachment::new(Payload::Image(image), &format!("shot-{stamp}.png"))
}
fn opus() -> Selection {
    Selection::installed(Installed::Claude, "opus", Some("high"))
}
fn seo() -> Preset {
    let mut preset = Preset::new("SEO", "Review for SEO.", NOW);
    preset.model = Some(opus());
    preset.tool_scope.toggle("files");
    preset
}

// ---- Turns

#[test]
fn regenerating_replaces_the_reply_and_asks_the_same_question() {
    let mut r = Rig::new();
    r.answer("Why?", "First");
    assert_eq!(r.chats.window().last_reply(), Some("First"));
    let request = r.chats.window().regenerate(Asking::default(), &mut r.history, NOW).unwrap();
    assert_eq!(asked(&request), ["Why?"]);
    r.events(vec![Event::Text("Second".into()), Event::Finished]);
    let id = r.chats.window().session.id;
    assert_eq!(texts(&r.chats.window().session), ["Why?", "Second"]);
    assert_eq!(texts(&r.reopened().session(id).unwrap()), ["Why?", "Second"]);
}
#[test]
fn follow_ups_name_their_conversation_but_a_new_chat_does_not() {
    let mut r = Rig::new();
    let id = Some(r.chats.window().session.id);
    let first = r.answer("Research", "First");
    let second = r.answer("Elaborate", "Second");
    assert_eq!([first.conversation, second.conversation], [id, id]);
    assert_eq!(first.continuing(vec![], vec![]).conversation, id);
    r.chats.new_window_chat(NOW);
    assert_ne!(r.answer("Again", "x").conversation, id);
}
#[test]
fn a_whole_reply_is_told_apart_from_a_failed_one() {
    let mut r = Rig::new();
    r.ask("Hi");
    assert!(r.events(vec![Event::Text("Yo".into()), Event::Finished]));
    r.ask("Fails");
    assert!(!r.events(vec![Event::Text("Half".into())]));
    r.chats.window().ended(None, &mut r.history, NOW);
    let last = r.chats.window().session.messages.last().unwrap().clone();
    assert_eq!(last.state, State::Failed);
    assert_eq!(last.text, "Half\n\nThe response ended unexpectedly.");
    r.ask("Refused");
    r.chats.window().ended(Some("API key rejected".into()), &mut r.history, NOW);
    assert_eq!(r.chats.window().last_reply(), Some("API key rejected"));
    r.ask("Stopped");
    r.chats.window().cancel(&mut r.history, NOW);
    assert_eq!(r.chats.window().last_reply(), Some("Cancelled"));
    r.ask("Empty");
    r.events(vec![Event::Finished]);
    assert_eq!(r.chats.window().last_reply(), Some("No response"));
    assert!(r.chats.window().send("  ", Asking::default(), &mut r.history, NOW).is_none());
}
#[test]
fn a_reply_keeps_what_its_route_reported() {
    let mut r = Rig::new();
    let usage = Usage { input_tokens: Some(10), context_window: Some(200_000), ..Default::default() };
    r.ask("Hi");
    r.events(vec![Event::Text("Yo".into()), Event::Usage(usage.clone()), Event::Finished]);
    assert_eq!(r.chats.window().usage(), Some(&usage));
    let id = r.chats.window().session.id;
    let mut again = Live::new(NOW);
    assert!(again.open(id, &mut r.reopened(), NOW));
    assert_eq!(again.usage(), Some(&usage));
}
#[test]
fn thinking_folds_into_blocks_and_never_into_the_answer() {
    let mut r = Rig::new();
    r.ask("Why?");
    let think = |t: &str| Event::Reasoning(t.into());
    r.events(vec![
        Event::Thinking,
        think("\n\n"),
        think("Let me "),
        think("see."),
        Event::Text("Answer".into()),
        think("Checking."),
        Event::Text(" more".into()),
        Event::Finished,
    ]);
    let id = r.chats.window().session.id;
    let reply = r.chats.window().session.messages[1].clone();
    let blocks: Vec<_> = reply.thoughts.iter().map(|t| (t.text.as_str(), t.offset)).collect();
    assert_eq!(blocks, [("Let me see.", 0), ("Checking.", 6)]);
    assert!(reply.thoughts.iter().all(|t| t.duration.is_some()));
    assert_eq!(reply.text, "Answer more");
    assert_eq!(r.reopened().session(id).unwrap().messages[1].thoughts, reply.thoughts);
    assert_eq!(asked(&r.ask("And?")), ["Why?", "Answer more", "And?"]);
}
#[test]
fn a_search_between_two_calls_parts_them_live_and_after_reopening() {
    let mut r = Rig::new();
    r.ask("go");
    let call = |id: &str| Event::Call { id: id.into(), origin: "Files".into(), title: "read".into() };
    let result = |id: &str| Event::Result { id: id.into(), is_error: false };
    r.events(vec![
        call("a"),
        result("a"),
        Event::Searching(Some("news".into())),
        Event::Searched(Some("news".into())),
        call("b"),
        result("b"),
        Event::Text("Done.".into()),
        Event::Finished,
    ]);
    let shape = |message: &ChatMessage| -> Vec<String> {
        message
            .segments()
            .iter()
            .map(|s| match s {
                Segment::Text(t) => format!("text {t}"),
                Segment::Search(s) => format!("search {}", s.query.as_deref().unwrap_or("")),
                Segment::Tools(u) => {
                    format!("tools {}", u.iter().map(|u| u.call_id.as_str()).collect::<Vec<_>>().join(","))
                }
                Segment::Thought(t) => format!("reasoning {}", t.text),
            })
            .collect()
    };
    let expected = ["tools a", "search news", "tools b", "text Done."];
    let id = r.chats.window().session.id;
    assert_eq!(shape(&r.chats.window().session.messages[1]), expected);
    assert_eq!(shape(&r.reopened().session(id).unwrap().messages[1]), expected);
    let db = rusqlite::Connection::open(r.folder.path().join("ai-chats.sqlite3")).unwrap();
    db.execute_batch(
        "UPDATE message_searches SET position = 0; UPDATE message_tools SET position = 1 WHERE call_id = 'b';",
    )
    .unwrap();
    let older = r.reopened().session(id).unwrap();
    assert_eq!(shape(&older.messages[1]), ["search news", "tools a,b", "text Done."]);
}

// ---- Staged files

#[test]
fn staged_files_go_with_their_chat() {
    let mut r = Rig::new();
    let saved = r.saved("Stored", NOW);
    let chat = r.chats.window();
    chat.attach(image(1)).unwrap();
    let staging = chat.staging;
    assert!(chat.open(saved, &mut r.history, NOW));
    assert!(chat.staged.is_empty() && chat.staging != staging);
    chat.attach(image(1)).unwrap();
    let staging = chat.staging;
    assert!(chat.open(saved, &mut r.history, NOW));
    chat.delete(Uuid::new_v4(), &mut r.history, NOW);
    assert_eq!((chat.staged.len(), chat.staging), (1, staging), "the chat on screen keeps its files");
    chat.delete(saved, &mut r.history, NOW);
    assert!(chat.staged.is_empty());
    chat.attach(image(1)).unwrap();
    chat.start_new(&mut r.history, NOW);
    assert!(chat.staged.is_empty());
    for stamp in 0..MAX_ATTACHMENTS {
        chat.attach(image(stamp as u8)).unwrap();
    }
    assert_eq!(chat.attach(image(9)), Err(Refusal::Count));
    r.chats.delete_all(&mut r.history, NOW);
    assert!(r.chats.window().staged.is_empty());
}

// ---- Models and presets

#[test]
fn a_chat_keeps_its_own_model() {
    let mut r = Rig::new();
    r.chats.window().set_model(opus(), &mut r.history);
    assert_eq!(r.chats.window().session.model, Some(opus()));
    r.answer("Hi", "Yo");
    let id = r.chats.window().session.id;
    assert_eq!(r.reopened().session(id).unwrap().model, Some(opus()));
    let sonnet = Selection::installed(Installed::Claude, "sonnet", None);
    r.chats.window().set_model(sonnet.clone(), &mut r.history);
    assert_eq!(r.reopened().session(id).unwrap().model, Some(sonnet));
}
#[test]
fn an_empty_chat_follows_its_preset_and_a_started_one_keeps_it() {
    let mut r = Rig::new();
    let preset = seo();
    let edited = Preset { instructions: "Review for tone.".into(), ..preset.clone() };
    let chat = r.chats.window();
    assert!(chat.use_preset(Some(&preset)));
    assert_eq!(chat.session.model, Some(opus()));
    assert!(!chat.tool_scope.allows("files"));
    chat.follow_preset(preset.id, Some(&edited));
    assert_eq!(chat.session.preset.as_ref().unwrap().instructions, "Review for tone.");
    chat.tool_scope.toggle("files");
    r.answer("Hi", "Yo");
    let chat = r.chats.window();
    assert!(!chat.use_preset(None));
    chat.follow_preset(preset.id, None);
    assert!(chat.session.preset.is_some());
    let id = chat.session.id;
    let mut history = r.reopened();
    let mut again = Live::new(NOW);
    assert!(again.open(id, &mut history, NOW));
    assert_eq!(again.session.preset.as_ref().unwrap().instructions, "Review for tone.");
    assert!(again.tool_scope.allows("files"));
    again.tool_scope.toggle("web");
    again.start_new(&mut history, NOW);
    assert!(again.session.preset.is_none() && again.tool_scope.allows("web"));
}
#[test]
fn an_empty_window_chat_with_a_preset_is_not_traded_for_a_saved_one() {
    let mut r = Rig::new();
    r.saved("last question", NOW - 60.0);
    let (empty, preset) = (r.chats.window, seo());
    r.chats.window().use_preset(Some(&preset));
    r.policy(OpensTo::Recent, NewChatAfter::FiveMinutes, NOW);
    assert_eq!(r.chats.window, empty);
    r.chats.follow_preset(preset.id, None);
    assert!(r.chats.window().session.preset.is_none());
    r.chats.window().use_preset(Some(&preset));
    r.chats.new_window_chat(NOW);
    assert_eq!(r.chats.window, empty);
    assert!(r.chats.window().session.preset.is_none());
}

// ---- What the window opens on

#[test]
fn unsent_text_is_never_traded_for_a_saved_chat() {
    let mut r = Rig::new();
    let first = r.chats.window;
    r.policy(OpensTo::Recent, NewChatAfter::FiveMinutes, NOW);
    assert_eq!(r.chats.window, first, "with nothing saved it opens on its own empty chat");
    let recent = r.saved("last question", NOW - 60.0);
    r.chats.window().draft = "half a line".into();
    r.policy(OpensTo::Recent, NewChatAfter::FiveMinutes, NOW);
    assert_eq!(r.chats.window, first);
    r.chats.window().draft.clear();
    r.policy(OpensTo::Recent, NewChatAfter::FiveMinutes, NOW);
    assert!(r.chats.window().holds(recent));
}
#[test]
fn a_chat_with_an_unsent_line_or_a_staged_file_is_kept() {
    for (opens, after, with_line) in [
        (OpensTo::Recent, NewChatAfter::FiveMinutes, true),
        (OpensTo::Recent, NewChatAfter::FiveMinutes, false),
        (OpensTo::New, NewChatAfter::FiveMinutes, true),
        (OpensTo::New, NewChatAfter::FiveMinutes, false),
        (OpensTo::Recent, NewChatAfter::Never, true),
    ] {
        let mut r = Rig::new();
        r.on_recent();
        let shown = r.chats.window;
        if with_line {
            r.chats.window().draft = "a follow-up".into();
        } else {
            r.chats.window().attach(image(1)).unwrap();
        }
        r.policy(opens, after, NOW + 600.0);
        assert_eq!(r.chats.window, shown);
    }
}
#[test]
fn an_idle_chat_gives_way_to_a_new_one_unless_told_never_to() {
    let mut r = Rig::new();
    let recent = r.on_recent();
    r.policy(OpensTo::Recent, NewChatAfter::Never, NOW + 600.0);
    assert!(r.chats.window().holds(recent));
    r.policy(OpensTo::Recent, NewChatAfter::FiveMinutes, NOW + 600.0);
    assert!(r.chats.window().session.messages.is_empty());
    let mut r = Rig::new();
    r.on_recent();
    r.policy(OpensTo::New, NewChatAfter::Never, NOW);
    assert!(r.chats.window().session.messages.is_empty());
    let blank = r.chats.window;
    r.chats.window().draft = "kept".into();
    r.policy(OpensTo::New, NewChatAfter::FiveMinutes, NOW);
    assert_eq!((r.chats.window, r.chats.window().draft.as_str()), (blank, "kept"));
}
#[test]
fn a_reply_still_arriving_is_not_replaced() {
    let mut r = Rig::new();
    r.ask("Still going");
    let answering = r.chats.window;
    r.policy(OpensTo::New, NewChatAfter::FiveMinutes, NOW);
    assert_eq!(r.chats.window, answering);
}

// ---- One live surface for each chat

#[test]
fn a_quick_ai_chat_continues_in_the_window_reply_and_all() {
    let mut r = Rig::new();
    r.chats.quick().send("Quick question", Asking::default(), &mut r.history, NOW).unwrap();
    let quick = r.chats.quick;
    assert!(r.chats.continue_in_window("", NOW));
    assert_eq!(r.chats.window, quick);
    assert!(r.chats.window().is_streaming && r.chats.quick().session.messages.is_empty());
    assert!(!r.chats.continue_in_window("", NOW));
    let id = r.chats.window().session.id;
    assert!(!r.chats.open_in_quick(id, &mut r.history, NOW));
    r.chats.window().draft = "Half-written".into();
    assert!(!r.chats.continue_in_window("foo", NOW));
    assert_eq!(r.chats.window().draft, "Half-written\nfoo");
}
#[test]
fn leaving_a_chat_mid_reply_neither_cancels_nor_loses_it() {
    let mut r = Rig::new();
    r.ask("Quick question");
    let (answering, id) = (r.chats.window, r.chats.window().session.id);
    r.chats.new_window_chat(NOW);
    assert_ne!(r.chats.window, answering);
    assert!(r.chats.get(answering).unwrap().is_streaming);
    assert!(r.chats.answering().contains(&id));
    assert_eq!(r.chats.holder(id), Some(answering));
    assert!(r.chats.open_in_window(id, &mut r.history, NOW));
    assert_eq!(r.chats.window, answering);
}
#[test]
fn a_chat_quick_ai_holds_is_left_there_or_moved_whole() {
    let mut r = Rig::new();
    let recent = r.saved("last question", NOW - 60.0);
    let blank = r.chats.window;
    assert!(r.chats.open_in_quick(recent, &mut r.history, NOW));
    r.policy(OpensTo::Recent, NewChatAfter::Never, NOW);
    assert_eq!(r.chats.window, blank);
    assert!(r.chats.quick().holds(recent));
    assert!(r.chats.open_in_window(recent, &mut r.history, NOW));
    assert!(r.chats.quick().session.messages.is_empty());
}
#[test]
fn delete_all_leaves_a_pinned_chat_open() {
    let mut r = Rig::new();
    r.answer("Question", "Yo");
    let answered = r.chats.window().session.id;
    let pinned = r.saved("older", 1_000.0);
    assert!(r.chats.open_in_window(pinned, &mut r.history, NOW));
    r.history.set_pinned(pinned, true);
    r.chats.quick().send("Going", Asking::default(), &mut r.history, NOW).unwrap();
    r.chats.delete_all(&mut r.history, NOW);
    assert!(r.chats.window().holds(pinned));
    assert_eq!(r.history.conversations.len(), 1, "a cancelled reply does not come back");
    assert!(r.history.get(answered).is_none());
}
#[test]
fn a_chat_that_grew_on_another_pc_is_carried_on_and_not_cut() {
    use ajar_core::ai::chat::SyncedChat;
    let mut r = Rig::new();
    let id = r.saved("first", NOW - 60.0);
    assert!(r.chats.open_in_window(id, &mut r.history, NOW));
    let grow = |r: &mut Rig, words: &str| {
        let mut elsewhere = r.history.session(id).unwrap();
        elsewhere.append(ChatMessage::new(Role::User, words, NOW));
        elsewhere.append(ChatMessage::new(Role::Assistant, "theirs", NOW));
        let mut summary = r.history.get(id).unwrap().clone();
        summary.count = elsewhere.messages.len();
        assert!(r.history.apply_synced(&SyncedChat::new(&elsewhere, &summary)));
    };
    grow(&mut r, "from there");
    r.chats.reload(id, &mut r.history, NOW);
    r.answer("from here", "mine");
    let texts = |r: &Rig| r.reopened().session(id).unwrap().messages.iter().map(|m| m.text.clone()).collect::<Vec<_>>();
    assert_eq!(texts(&r), ["first", "answer", "from there", "theirs", "from here", "mine"]);
    // Even unknown to the surface, two chats are never spliced into one that nobody had.
    grow(&mut r, "again there");
    r.answer("again here", "mine too");
    assert_eq!(texts(&r), ["first", "answer", "from there", "theirs", "from here", "mine", "again here", "mine too"]);
    // Removed there, it is not brought back from here.
    r.history.remove(id);
    r.chats.reload(id, &mut r.history, NOW);
    assert!(r.chats.window().session.messages.is_empty());
    r.answer("a new one", "yes");
    assert!(r.reopened().session(id).is_none());
}
