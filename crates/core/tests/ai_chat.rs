//! Chats: segments, what a request carries, choices, titles, sources and the store, with the original's cases.

use ajar_core::ai::attachments::{self, Kind};
use ajar_core::ai::chat::*;
use ajar_core::ai::choices::split;
use ajar_core::ai::history::History;
use ajar_core::ai::policy::Retention;
use ajar_core::ai::presets::{Preset, Presets, Problem};
use ajar_core::ai::*;
use tempfile::TempDir;
use uuid::Uuid;

const NOW: f64 = 100.0;
const DAY: f64 = 86_400.0;

fn picture() -> Image {
    Image { data: vec![1, 2, 3], mime: "image/png".into() }
}
fn document(name: &str, mime: &str, data: &str) -> Document {
    Document { data: data.into(), mime: mime.into(), name: name.into() }
}
fn user(text: &str) -> ChatMessage {
    ChatMessage::new(Role::User, text, NOW)
}
fn reply(text: &str) -> ChatMessage {
    ChatMessage::new(Role::Assistant, text, NOW)
}
fn chat(messages: Vec<ChatMessage>) -> Session {
    let mut session = Session::new(NOW);
    messages.into_iter().for_each(|m| session.append(m));
    session
}
fn texts(messages: &[Message]) -> Vec<&str> {
    messages.iter().map(|m| m.text.as_str()).collect()
}
fn search(query: Option<&str>, is_complete: bool, offset: usize, sequence: usize) -> Search {
    Search { query: query.map(Into::into), is_complete, offset, sequence }
}
fn used(id: &str, title: &str, state: UseState, offset: usize, sequence: usize) -> ToolUse {
    ToolUse { call_id: id.into(), origin: "Files".into(), title: title.into(), state, offset, sequence }
}

// ---- Segments

use Segment::{Search as Searched, Text, Tools};
use UseState::{Completed, Failed, Running};

fn text(t: &str) -> Segment {
    Text(t.into())
}
#[test]
fn a_reply_is_split_where_things_happened() {
    let call = used("1", "read", Completed, 2, 0);
    let looked = search(Some("q"), true, 4, 1);
    let message = ChatMessage { searches: vec![looked.clone()], uses: vec![call.clone()], ..reply("abcdef") };
    let expected = [text("ab"), Tools(vec![call]), text("cd"), Searched(looked), text("ef")];
    assert_eq!(message.segments(), expected);

    let live = search(Some("india news"), false, 3, 0);
    let message = ChatMessage { searches: vec![live.clone()], state: State::Streaming, ..reply("Partial") };
    assert_eq!(message.segments(), [text("Par"), Searched(live), text("tial")]);

    let (first, late) = (search(None, true, 0, 0), search(Some("late"), true, 99, 1));
    let message = ChatMessage { searches: vec![first.clone(), late.clone()], ..reply("abc") };
    assert_eq!(message.segments(), [Searched(first), text("abc"), Searched(late)]);
    assert!(reply("").segments().is_empty());
}
#[test]
fn calls_in_a_row_form_one_run() {
    let calls = vec![
        used("1", "read", Completed, 2, 0),
        used("2", "list", Failed, 2, 1),
        used("3", "find", Running, 2, 2),
    ];
    let message = ChatMessage { uses: calls.clone(), ..reply("abcd") };
    assert_eq!(message.segments(), [text("ab"), Tools(calls), text("cd")]);

    let (first, last) = (used("1", "read", Completed, 0, 0), used("2", "list", Completed, 0, 3));
    let looked = vec![search(Some("one"), true, 0, 1), search(Some("two"), true, 0, 2)];
    let message =
        ChatMessage { searches: looked.clone(), uses: vec![first.clone(), last.clone()], ..reply("") };
    let expected =
        [Tools(vec![first.clone()]), Searched(looked[0].clone()), Searched(looked[1].clone()), Tools(vec![last])];
    assert_eq!(message.segments(), expected);

    let apart = used("2", "list", Completed, 1, 1);
    let message = ChatMessage { uses: vec![first.clone(), apart.clone()], ..reply(" ") };
    assert_eq!(message.segments(), [Tools(vec![first]), text(" "), Tools(vec![apart])]);
}
#[test]
fn a_run_says_what_it_does_and_counts_its_failures() {
    let mut calls = vec![
        used("1", "read", Running, 0, 0),
        used("2", "list", Running, 0, 1),
        used("3", "find", Failed, 0, 2),
    ];
    assert_eq!(calls[0].label(), "Calling Files · read");
    assert_eq!(running_call(&calls), Some(&calls[1]));
    assert_eq!(failed_count(&calls), 1);
    calls[1].state = Completed;
    assert_eq!(running_call(&calls), Some(&calls[0]));
    calls[0].state = Completed;
    assert_eq!(running_call(&calls), None);
    assert_eq!(completed_label(&calls), "Called 3 tools · 1 failed");
    calls[2].state = Completed;
    assert_eq!(completed_label(&calls), "Called 3 tools");
}

// ---- Requests

#[test]
fn a_summary_collapses_the_first_question_and_shows_the_latest_message() {
    let session = chat(vec![
        user("  Explain   the\nlauncher action layout  "),
        reply("It uses one primary action."),
        ChatMessage { state: State::Failed, ..reply("Provider failed") },
    ]);
    assert_eq!(session.title(), "Explain the launcher action layout");
    assert_eq!(session.preview(), "Provider failed");
    let request = session.request_messages(TEXT_BUDGET);
    assert_eq!(request.len(), 2);
    assert_eq!(request[1].role, Role::Assistant);
    assert_eq!(Request::new(vec![]).conversation, None);
}
#[test]
fn only_the_newest_turn_keeps_its_pictures_within_the_limit() {
    let mut session = chat(vec![
        ChatMessage { images: vec![picture()], ..user("First") },
        reply("Reply"),
        ChatMessage { images: vec![picture()], ..user("Second") },
    ]);
    let request = session.request_messages(TEXT_BUDGET);
    assert_eq!(request.len(), 3);
    assert!(request[0].images.is_empty());
    assert_eq!(request[2].images, [picture()]);
    session.messages[2].images = vec![picture(); MAX_ATTACHMENTS + 3];
    assert_eq!(session.request_messages(TEXT_BUDGET)[2].images.len(), MAX_ATTACHMENTS);
}
#[test]
fn the_budget_drops_whole_turns_but_never_the_newest_question() {
    let big = "a".repeat(100_001);
    let session = chat(vec![user(&big), reply("Reply"), user("Second")]);
    assert_eq!(texts(&session.request_messages(TEXT_BUDGET)), ["Second"]);
    assert_eq!(chat(vec![user(&big)]).request_messages(TEXT_BUDGET)[0].text, big);
    let messages = vec![
        Message::new(Role::User, "aaaaa"),
        Message::new(Role::Assistant, "bbbbb"),
        Message::new(Role::User, "cc"),
    ];
    assert_eq!(texts(&bounded_context(messages.clone(), 10)), ["aaaaa", "bbbbb", "cc"]);
    assert_eq!(texts(&bounded_context(messages, 9)), ["cc"]);
}
#[test]
fn the_gauge_counts_what_the_request_would_send() {
    let session = chat(vec![user(&"a".repeat(40)), reply(&"b".repeat(40)), user("Now?")]);
    for budget in [10, 50, 100, 1_000] {
        assert_eq!(session.sent_count(budget), session.request_messages(budget).len(), "{budget}");
    }
}
#[test]
fn a_transcript_names_each_speaker_and_file() {
    let mut session = chat(vec![
        ChatMessage { documents: vec![document("a.txt", "text/plain", "x")], ..user("Summarise this") },
        reply("It says x."),
    ]);
    let expected = "# Notes\n\n**You** _(attached: a.txt)_\n\nSummarise this\n\n**AI**\n\nIt says x.";
    assert_eq!(session.transcript("Notes"), expected);
    assert_eq!(session.history_bytes(), "Summarise this".len() + "It says x.".len());
    assert!(session.drop_trailing_reply());
    assert!(!session.drop_trailing_reply(), "a question with no reply keeps the question");
    assert!(!Session::new(NOW).drop_trailing_reply());
}

// ---- Attachments

#[test]
fn one_message_carries_a_limited_number_of_files_and_bytes() {
    let small = Image { data: vec![7; 1_024], mime: "image/png".into() };
    let heavy = Image { data: vec![7; MAX_ATTACHED_BYTES], ..small.clone() };
    let pdf = Document { data: vec![3; 1_024], mime: attachments::PDF.into(), name: "a.pdf".into() };
    let full = vec![small.clone(); MAX_ATTACHMENTS];
    assert!(!admits(&full, &[], 1_024));
    assert!(admits(&full[1..], &[], 1_024));
    assert!(!admits(&full[1..], std::slice::from_ref(&pdf), 1_024));
    assert!(admits(&[], &[], MAX_ATTACHED_BYTES));
    assert!(!admits(std::slice::from_ref(&small), &[], MAX_ATTACHED_BYTES));
    assert!(!admits(&[], std::slice::from_ref(&pdf), MAX_ATTACHED_BYTES));
    let (images, documents) = bounded_attachments(&[full, vec![small.clone()]].concat(), std::slice::from_ref(&pdf));
    assert_eq!((images.len(), documents.len()), (MAX_ATTACHMENTS, 0));
    assert_eq!(bounded_attachments(&[small.clone(), heavy.clone(), small.clone()], &[]).0, [small]);
    assert!(bounded_attachments(&[heavy], &[pdf]).1.is_empty());
}
#[test]
fn attached_text_goes_into_the_request_only() {
    let csv = document("rows.csv", "text/csv", "col_a,col_b\n1,2");
    let session = chat(vec![ChatMessage { documents: vec![csv], ..user("what is this?") }]);
    assert_eq!(session.messages[0].text, "what is this?");
    let sent = &session.request_messages(TEXT_BUDGET)[0].text;
    assert!(sent.contains("Attached file: rows.csv") && sent.contains("col_a,col_b"));
    assert!(sent.ends_with("what is this?"));
    let pdf = document("b.pdf", attachments::PDF, "%PDF");
    let both = vec![document("a.txt", "text/plain", "hi"), pdf.clone()];
    let session = chat(vec![ChatMessage { documents: both, ..user("read these") }]);
    assert_eq!(session.request_messages(TEXT_BUDGET)[0].documents, [pdf]);
    let nested = document("notes.md", "text/markdown", "```swift\nlet a = 1\n```");
    assert!(attachments::prompt("", &[nested]).contains("````md"));
    assert!(!attachments::sanitized("a\nb\u{2028}").contains(['\n', '\u{2028}']));
    assert!(attachments::sanitized(&"a".repeat(99)).chars().count() <= 64);
}
#[test]
fn a_files_name_says_what_it_is() {
    for (name, kind) in [
        ("a.PNG", Some(Kind::Image)),
        ("a.pdf", Some(Kind::Pdf)),
        ("a.md", Some(Kind::Text)),
        ("a.swift", Some(Kind::Text)),
        ("a.zip", None),
        ("a.mp4", None),
        ("README", None),
    ] {
        assert_eq!(attachments::kind(name), kind, "{name}");
    }
    assert_eq!([attachments::mime("a.pdf"), attachments::mime("a.csv")], [attachments::PDF, "text/plain"]);
}

// ---- Choices

#[test]
fn a_choice_list_comes_out_of_the_reply() {
    let cases: [(&str, &[&str], Option<&str>); 10] = [
        (
            "Which one?\n\n```choices\n- Summarise it\n2. Translate it\n\n```\nThanks.",
            &["Summarise it", "Translate it"],
            Some("Which one?\n\nThanks."),
        ),
        ("Pick:\n```choices\nA\nB", &["A", "B"], Some("Pick:")),
        (
            "Here are a few ways I can help:\n\n* Open it\n\nchoices\n\n- Open Quick AI\n- Open AI Chat\n",
            &["Open Quick AI", "Open AI Chat"],
            Some("Here are a few ways I can help:\n\n* Open it"),
        ),
        ("**Choices:**\n1. Yes\n2. No", &["Yes", "No"], None),
        (
            "```markdown\n- Intro\n```\n```\nchoices\n1. Open it\n2. Close it\n```\n```",
            &["Open it", "Close it"],
            Some("```markdown\n- Intro\n```"),
        ),
        ("Intro\n```\nchoices\n- A", &["A"], Some("Intro")),
        ("Pick:\n```choices\nA\nB\n```\n```", &["A", "B"], Some("Pick:")),
        ("Use:\n```swift\nlet a = 1\n```\n\n```choices\nA\n```", &["A"], Some("Use:\n```swift\nlet a = 1\n```")),
        ("````markdown\n```\n````\n```choices\nA\n```", &["A"], Some("````markdown\n```\n````")),
        ("````markdown\n```\n````\nchoices\n- A\n- B", &["A", "B"], Some("````markdown\n```\n````")),
    ];
    for (reply, choices, text) in cases {
        let found = split(reply);
        assert_eq!(found.1, choices, "{reply}");
        if let Some(text) = text {
            assert_eq!(found.0, text, "{reply}");
        }
    }
}
#[test]
fn what_only_looks_like_a_choice_list_is_not_one() {
    let example = "```markdown\nchoices\n- A\n- B\n```";
    for reply in [
        "Use this:\n```swift\nlet choices = 1\n```",
        "Say ```choices``` to me",
        "```python\nx = 1\nchoices\n- a",
        "choices\n- A\n- B\n\nThat is all.",
        "Your choices matter.\n- A",
        example,
    ] {
        assert!(split(reply).1.is_empty(), "{reply}");
    }
    assert_eq!(split(example).0, example);
}

// ---- Sources

#[test]
fn references_are_the_links_a_reply_cites() {
    let reply = "See [the Swift book](https://www.swift.org/documentation/tspl/) and \
        https://forums.swift.org/t/example/42. Also https://www.swift.org/documentation/tspl.\n\n\
        ```sh\ncurl https://example.com/not-a-source\n```";
    let found = references::extract(reply);
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].title, "the Swift book");
    assert_eq!(references::short_host(&found[0].url).as_deref(), Some("swift.org"));
    assert_eq!(found[1].url, "https://forums.swift.org/t/example/42");
    assert!(references::extract("No links here.").is_empty());
}

// ---- Sidebar and tools

#[test]
fn pins_lead_the_sidebar_and_steps_wrap() {
    let row = |is_pinned| Conversation { is_pinned, ..Session::new(0.0).summary() };
    let all = [row(false), row(true), row(false)];
    let ordered = pinned_first(&all);
    let ids: Vec<_> = ordered.iter().map(|c| c.id).collect();
    assert_eq!(ids, [all[1].id, all[0].id, all[2].id]);
    for (from, step, to) in [(Some(0), 1, 1), (Some(2), 1, 0), (Some(0), -1, 2), (None, 1, 0), (None, -1, 2)] {
        let id = from.map_or_else(Uuid::new_v4, |i: usize| ids[i]);
        assert_eq!(adjacent(&ordered, id, step).map(|c| c.id), Some(ids[to]));
    }
    assert_eq!(adjacent(&ordered[..1], ids[0], 1), None);
    assert_eq!(adjacent(&[], ids[0], 1), None);
}
#[test]
fn a_chats_tools_switch_one_server_at_a_time_or_all_off() {
    let mut scope = ToolScope::default();
    assert!(scope.allows("files"));
    scope.toggle("files");
    assert!(!scope.allows("files") && scope.allows("web"));
    scope.toggle("files");
    scope.is_enabled = false;
    assert!(!scope.allows("web"));
}

// ---- Titles

#[test]
fn a_generated_title_loses_its_wrapping() {
    let clean = |raw| sanitize_title(raw);
    let plan = "Title: \"Weekend Hiking Trip Plan.\"\nmore";
    assert_eq!(clean(plan).as_deref(), Some("Weekend Hiking Trip Plan"));
    assert_eq!(clean("## Trip plan").as_deref(), Some("Trip plan"));
    assert_eq!(clean("  \n "), None);
    assert_eq!(clean(&"x".repeat(99)).unwrap().chars().count(), TITLE_LENGTH);
}
#[test]
fn a_title_is_asked_for_from_the_first_question_and_answer() {
    let mut session = Session::new(NOW);
    assert_eq!(title_request(&session), None);
    session.append(user("Is 1001 prime?"));
    assert_eq!(title_request(&session).as_deref(), Some("User: Is 1001 prime?"));
    session.append(reply("No: 7 × 11 × 13."));
    assert_eq!(title_request(&session).as_deref(), Some("User: Is 1001 prime?\nAssistant: No: 7 × 11 × 13."));
}

// ---- The store

struct Disk {
    folder: TempDir,
    store: History,
}
impl Disk {
    fn new() -> Self {
        let folder = TempDir::new().unwrap();
        let store = History::new(folder.path());
        Self { folder, store }
    }
    fn reopened(&self) -> History {
        let mut store = History::new(self.folder.path());
        store.load();
        store
    }
    fn saved(&mut self, text: &str, at: f64, images: Vec<Image>) -> Uuid {
        let mut session = Session::new(at);
        session.append(ChatMessage { images, ..ChatMessage::new(Role::User, text, at) });
        session.append(ChatMessage::new(Role::Assistant, "answer", at));
        assert!(self.store.save(&session));
        session.id
    }
    fn sql(&self) -> rusqlite::Connection {
        rusqlite::Connection::open(self.folder.path().join("ai-chats.sqlite3")).unwrap()
    }
    fn count(&self, table: &str) -> i64 {
        self.sql().query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0)).unwrap()
    }
}
fn interrupted() -> Session {
    let mut live = ChatMessage { state: State::Streaming, ..reply("Partial") };
    live.searches = vec![search(Some("india news"), false, 3, 0)];
    chat(vec![ChatMessage { images: vec![picture()], ..user("Hello") }, live])
}
#[test]
fn a_chat_survives_reopening_with_an_interrupted_reply_repaired() {
    let mut disk = Disk::new();
    let session = interrupted();
    disk.store.save(&session);
    assert_eq!(disk.store.conversations.len(), 1);
    assert_eq!(disk.store.search("hello")[0].id, session.id);
    let mut reopened = disk.reopened();
    assert_eq!(reopened.conversations, disk.store.conversations);
    let loaded = reopened.session(session.id).unwrap();
    assert_eq!(loaded.messages.len(), 2);
    assert_eq!(loaded.messages[0].images, [picture()]);
    let last = &loaded.messages[1];
    assert_eq!(last.state, State::Failed);
    assert_eq!(last.text, "Partial\n\nResponse interrupted.");
    assert_eq!(last.searches, [search(Some("india news"), true, 3, 0)]);
    reopened.save(&loaded);
    assert_eq!(disk.reopened().session(session.id), Some(loaded));
    reopened.remove(session.id);
    assert!(reopened.conversations.is_empty() && reopened.session(session.id).is_none());
    assert_eq!(disk.count("messages"), 0);
}
fn saved_twice_after_tampering(disk: &mut Disk) -> Session {
    let mut session = chat(vec![ChatMessage { images: vec![picture()], ..user("First") }, reply("Reply one")]);
    disk.store.save(&session);
    disk.sql()
        .execute_batch(
            "UPDATE messages SET text = 'tampered' WHERE position = 0;
             UPDATE message_images SET mime_type = 'tampered/x';",
        )
        .unwrap();
    session.append(user("Second"));
    session.append(ChatMessage { state: State::Streaming, ..reply("") });
    disk.store.save(&session);
    let mut last = session.messages[3].clone();
    last.text = "Reply two".into();
    last.state = State::Complete;
    last.searches = vec![search(Some("docs"), true, 0, 0)];
    session.replace_last(last, NOW);
    disk.store.save(&session);
    disk.store.save(&session);
    session
}
#[test]
fn repeated_saves_write_only_the_tail() {
    let mut disk = Disk::new();
    let session = saved_twice_after_tampering(&mut disk);
    let loaded = disk.reopened().session(session.id).unwrap();
    assert_eq!(loaded.messages.len(), 4);
    assert_eq!(loaded.messages[0].text, "tampered", "settled rows are never written again");
    assert_eq!(loaded.messages[0].images[0].mime, "tampered/x");
    assert_eq!(loaded.messages[3].text, "Reply two");
    assert_eq!(loaded.messages[3].searches, [search(Some("docs"), true, 0, 0)]);
    let ghost = "INSERT INTO messages VALUES('ghost', ?, 9, 'assistant', 'ghost', 'complete', 0)";
    disk.sql().execute(ghost, [session.id.to_string()]).unwrap();
    disk.store.save(&session);
    let whole = disk.reopened().session(session.id).unwrap();
    assert_eq!((whole.messages.len(), whole.messages[0].text.as_str()), (4, "First"));
}
#[test]
fn everything_a_reply_did_is_kept() {
    let mut disk = Disk::new();
    let mut session = chat(vec![user("go"), reply("working")]);
    let last = session.messages.last_mut().unwrap();
    last.uses = vec![used("c1", "read", Completed, 3, 0), used("c2", "write", Running, 7, 1)];
    last.thoughts = vec![Thought { text: "Hm".into(), offset: 0, duration: Some(1.5) }];
    last.usage = Some(Usage {
        input_tokens: Some(10),
        output_tokens: Some(59),
        cached_input_tokens: Some(6_401),
        reasoning_tokens: Some(51),
        context_window: Some(200_000),
        cost_usd: Some(0.0009),
    });
    session.append(ChatMessage { tool_scope: Some("github".into()), ..user("list my PRs") });
    session.append(reply("Two open."));
    session.model = Some(Selection::installed(Installed::Claude, "opus", Some("high")));
    session.preset = Some(Preset::new("SEO", "Review for SEO.", NOW).stamp());
    disk.store.save(&session);
    let mut expected = session.clone();
    expected.messages[1].uses[1].state = Failed;
    assert_eq!(disk.reopened().session(session.id), Some(expected));
    assert_eq!(session.messages[1].usage.as_ref().unwrap().context_tokens(), Some(6_470));
}
#[test]
fn retention_spares_what_is_new_or_pinned() {
    let mut disk = Disk::new();
    let now = 100.0 * DAY;
    let stale = disk.saved("question", now - 40.0 * DAY, vec![picture()]);
    let pinned = disk.saved("a keeper", now - 90.0 * DAY, vec![]);
    let fresh = disk.saved("question", now - 2.0 * DAY, vec![]);
    disk.store.set_pinned(pinned, true);
    let cutoff = Retention::Month.cutoff(now).unwrap();
    assert_eq!(disk.store.prune(cutoff), 1);
    assert_eq!(disk.store.conversations.iter().map(|c| c.id).collect::<Vec<_>>(), [fresh, pinned]);
    assert!(disk.store.session(stale).is_none());
    assert_eq!((disk.count("messages"), disk.count("message_images")), (4, 0));
    assert_eq!(disk.store.prune(cutoff), 0);
    disk.store.rename(fresh, "Trip planning");
    disk.store.clear();
    assert_eq!(disk.store.conversations.iter().map(|c| c.id).collect::<Vec<_>>(), [pinned]);
    assert_eq!(disk.count("conversation_details"), 1);
}
#[test]
fn a_rename_wins_over_every_other_title_and_survives() {
    let mut disk = Disk::new();
    let id = disk.saved("a fresh question", NOW, vec![]);
    let title = |store: &History| store.get(id).unwrap().display_title().to_string();
    disk.store.set_generated_title(id, "Prime factors of 1001");
    assert_eq!(title(&disk.store), "Prime factors of 1001");
    disk.store.rename(id, "  Trip planning  ");
    assert_eq!(disk.store.search("trip")[0].id, id);
    let mut continued = disk.store.session(id).unwrap();
    continued.append(user("and hotels?"));
    disk.store.save(&continued);
    assert_eq!(title(&disk.store), "Trip planning");
    assert_eq!(title(&disk.reopened()), "Trip planning");
    disk.store.rename(id, "   ");
    assert_eq!(title(&disk.reopened()), "Prime factors of 1001");
}
#[test]
fn a_synced_chat_keeps_the_files_added_on_this_pc() {
    let mut disk = Disk::new();
    let id = disk.saved("question", NOW, vec![picture()]);
    disk.store.set_pinned(id, true);
    let mut travelling = SyncedChat::new(&disk.store.session(id).unwrap(), disk.store.get(id).unwrap());
    let written = serde_json::to_string(&travelling).unwrap();
    assert_eq!(serde_json::from_str::<SyncedChat>(&written).unwrap(), travelling);
    travelling.messages[1].text = "better".into();
    travelling.custom_title = Some("Named".into());
    travelling.is_pinned = false;
    assert!(disk.store.apply_synced(&travelling));
    let mut store = disk.reopened();
    let session = store.session(id).unwrap();
    assert_eq!(session.messages[0].images, [picture()]);
    assert_eq!(session.messages[1].text, "better");
    let row = store.get(id).unwrap();
    assert_eq!((row.display_title(), row.is_pinned), ("Named", false));
}
#[test]
fn a_store_that_cannot_open_says_so() {
    let folder = TempDir::new().unwrap();
    std::fs::create_dir(folder.path().join("ai-chats.sqlite3")).unwrap();
    let mut store = History::new(folder.path());
    store.load();
    assert!(!store.is_available);
    assert!(!store.save(&interrupted()));
}

// ---- Presets

#[test]
fn presets_are_checked_kept_in_order_and_never_written_over() {
    let folder = TempDir::new().unwrap();
    let mut store = Presets::new(folder.path());
    let draft = Preset::new("  SEO ", " Review for SEO. ", 2.0);
    assert_eq!(store.add(draft.clone()), Err(Problem::Storage), "off, nothing is saved");
    store.load();
    let saved = store.add(draft).unwrap();
    assert_eq!((saved.name.as_str(), saved.instructions.as_str()), ("SEO", "Review for SEO."));
    let first = store.add(Preset::new("Tone", "Review for tone.", 1.0)).unwrap();
    for (name, text, problem) in
        [(" ", "x", Problem::EmptyName), ("x", " ", Problem::EmptyInstructions), ("a\0b", "x", Problem::InvalidCharacter)]
    {
        assert_eq!(store.add(Preset::new(name, text, 3.0)), Err(problem));
    }
    store.update(Preset { name: "Search".into(), ..saved.clone() }).unwrap();
    let mut again = Presets::new(folder.path());
    again.load();
    assert_eq!(again.all.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Tone", "Search"]);
    assert_eq!(again.remove(first.id).unwrap().unwrap().name, "Tone");
    std::fs::write(folder.path().join("chat-presets.json"), "not json").unwrap();
    again.load();
    assert!(!again.is_available);
    assert_eq!(again.add(saved), Err(Problem::Storage));
    assert_eq!(std::fs::read_to_string(folder.path().join("chat-presets.json")).unwrap(), "not json");
}
