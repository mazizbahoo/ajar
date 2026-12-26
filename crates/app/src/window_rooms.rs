// Adapted from Rooms (MIT) by Sara Gordić: https://github.com/saragordic/rooms/blob/main/LICENSE
//! Walking into a room: its windows take their places on one display and everything else steps back.

use crate::dialog::{Dialog, Role, Tone};
use crate::window_layouts::{app_of, Run};
use crate::Core;
use ajar_core::launcher::fuzzy::{FuzzyQuery, SearchAlias, SearchRelevance};
use ajar_core::launcher::{AppEntry, Icon, IconTint, Kind};
use ajar_core::palette::PaletteMode;
use ajar_core::settings::Key;
use ajar_core::tr;
use ajar_core::window_management::layouts::LiveDisplay;
use ajar_core::window_management::placement::{self, Anchor};
use ajar_core::window_management::rooms::layout::{self, Area, RoomLayout, Size};
use ajar_core::window_management::rooms::plan::{self, Learning, Minimums, Open, Placement, Plan};
use ajar_core::window_management::rooms::{
    learn_minimum, minimums, raise_minimum, Ledger, Parked, Room, RoomError, RoomStore, RoomWindow, SYMBOL,
};
use ajar_core::window_management::Rect;
use ajar_platform::{Place, Platform};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use uuid::Uuid;

/// Long enough for a cold app to draw, short enough that a stuck one can't hold the room.
const LAUNCH: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(200);
/// Some apps are still on their way this soon after they were asked to resize.
const SETTLE: Duration = Duration::from_millis(150);
/// Long enough for a late or bounced frame to show before the one correction.
const VERIFY: Duration = Duration::from_millis(250);
/// One new minimum can reveal another in a narrower slot.
const PASSES: usize = 2;
/// Slack for an app's own rounding, such as a terminal's whole cells. In points.
const SLACK: f64 = 4.0;
const RESIZE_SLACK: f64 = 16.0;
/// Of apps in the picker that have no window.
const APPS: usize = 30;
const HUD_APPS: usize = 6;

/// One member of the room being picked.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Pick {
    Window(isize),
    /// Without naming a window: it is opened with the room.
    App(String),
}
/// A row of Switch Room.
#[derive(Debug, Clone, PartialEq)]
pub enum RoomRow {
    Room(Room),
    /// The typed name is a room's already: choose its windows again.
    Edit(Room),
    Create(String),
}
/// A row of the picker.
#[derive(Debug, Clone, PartialEq)]
pub enum PickerRow {
    Window(Open),
    App { app: String, name: String },
}
impl PickerRow {
    pub fn pick(&self) -> Pick {
        match self {
            Self::Window(w) => Pick::Window(w.window),
            Self::App { app, .. } => Pick::App(app.clone()),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Destination {
    Room(Uuid),
    Previous,
    Current,
}
enum Job {
    /// With the display it was asked for on, where that is known.
    Enter(Destination, Option<String>),
    /// Every window rooms have put away comes back.
    Restore,
}
/// What the preview draws, and the room it stands for.
struct Preview {
    room: Option<Uuid>,
    view: Value,
}

pub struct Rooms {
    pub store: RoomStore,
    /// The one entered last and not left since.
    pub current: Option<Uuid>,
    ledger: Arc<Mutex<Ledger>>,
    /// Windows of other apps that rooms minimized, so that never one put away by hand comes back.
    hidden: HashSet<isize>,
    /// One at a time and in order: two at once would undo each other.
    queue: VecDeque<Job>,
    is_busy: bool,
    runs: Arc<AtomicU64>,
    /// Held through a whole run.
    turn: Arc<Mutex<()>>,
    /// The desktop as it was when a Rooms screen opened.
    desk: Option<Arc<Desk>>,
    is_reading: bool,
    /// The display rooms land on, as last read.
    here: Option<String>,
    pub picked: Vec<Pick>,
    editing: Option<Uuid>,
    /// The picker's field filters, so the name is kept here.
    pub picking_name: String,
    /// Its windows start out picked once the desktop has been read.
    preselects: Option<Uuid>,
    preview: Option<Preview>,
    /// The preview stays up while the windows move in under it.
    holds_preview: bool,
}
impl Rooms {
    pub fn new(data: &Path) -> Self {
        Self {
            store: RoomStore::default(),
            current: None,
            ledger: Arc::new(Mutex::new(Ledger::open(data.join("parked-windows.json")))),
            hidden: HashSet::new(),
            queue: VecDeque::new(),
            is_busy: false,
            runs: Arc::default(),
            turn: Arc::default(),
            desk: None,
            is_reading: false,
            here: None,
            picked: vec![],
            editing: None,
            picking_name: String::new(),
            preselects: None,
            preview: None,
            holds_preview: false,
        }
    }
    pub fn is_read(&self) -> bool {
        self.desk.is_some()
    }
    /// Whether windows are on their way somewhere.
    pub fn is_busy(&self) -> bool {
        self.is_busy
    }
    pub fn layout_of(&self, room: &Room) -> RoomLayout {
        room.layout_on(self.here.as_deref())
    }
}
fn open_ledger(ledger: &Mutex<Ledger>) -> MutexGuard<'_, Ledger> {
    ledger.lock().unwrap_or_else(|e| e.into_inner())
}

/// What the launcher knows about each app, by what identifies it.
struct App {
    name: String,
    target: String,
}
type Apps = HashMap<String, App>;

/// Every window a room could hold, read at once.
struct Desk {
    /// From front to back.
    windows: Vec<Open>,
    resizes: HashSet<isize>,
    displays: Vec<LiveDisplay>,
    /// Apps with a window out of reach, and why.
    unavailable: HashMap<String, String>,
    here: Option<String>,
}
impl Desk {
    fn read(p: &dyn Platform, apps: &Apps, under_pointer: bool) -> Self {
        let displays = p.displays();
        let id = p.display_in_use(under_pointer);
        let here = displays.iter().find(|d| Some(d.screen.id) == id).or(displays.first());
        let mut desk = Self {
            windows: vec![],
            resizes: HashSet::new(),
            here: here.map(|d| d.display.uuid.clone()),
            unavailable: HashMap::new(),
            displays,
        };
        for w in p.open_windows() {
            let app = app_of(&w, |i| apps.contains_key(i));
            if let Some(why) = w.blocked {
                desk.unavailable.insert(app, why);
                continue;
            }
            // Splash screens and floating readouts are smaller than this.
            let is_small = w.frame.width < 100.0 || w.frame.height < 60.0;
            if is_small || w.is_elsewhere || w.is_fullscreen || !w.can_move {
                continue;
            }
            if w.can_resize {
                desk.resizes.insert(w.window);
            }
            desk.windows.push(Open {
                window: w.window,
                app_name: apps.get(&app).map_or(w.app_name, |a| a.name.clone()),
                app,
                title: w.title,
                frame: w.frame,
                is_minimized: w.is_minimized,
            });
        }
        desk
    }
    fn window(&self, window: isize) -> Option<&Open> {
        self.windows.iter().find(|w| w.window == window)
    }
    /// The first one there is, when that display is gone.
    fn display(&self, uuid: Option<&str>) -> Option<&LiveDisplay> {
        self.displays.iter().find(|d| Some(&*d.display.uuid) == uuid).or(self.displays.first())
    }
}

impl Core {
    pub(crate) fn publish_rooms(&mut self) {
        let listed =
            self.defaults.bool(Key::WindowManagementEnabled) && self.defaults.bool(Key::WindowRoomsShowInLauncher);
        let entry = |r: &Room| {
            let mut e = AppEntry::new(r.entry_id(), r.name.clone(), Kind::WindowRoom, Icon::tile(SYMBOL, IconTint::Mint));
            e.subtitle = Some(r.summary());
            e
        };
        let entries = if listed { self.rooms.store.all().iter().map(entry).collect() } else { vec![] };
        self.index.set(Kind::WindowRoom, entries);
    }
    /// Switched off, every window rooms have put away comes back.
    pub(crate) fn rooms_setting_changed(&mut self) {
        self.publish_rooms();
        if self.defaults.bool(Key::WindowManagementEnabled) {
            return;
        }
        if matches!(self.palette.mode(), PaletteMode::Rooms | PaletteMode::RoomWindows) {
            self.palette.prepare(PaletteMode::Launcher);
        }
        self.rooms.current = None;
        self.in_turn(Job::Restore);
    }
    /// What a crash left behind in the taskbar.
    pub(crate) fn recover_parked_windows(&mut self) {
        if !open_ledger(&self.rooms.ledger).is_empty() {
            self.in_turn(Job::Restore);
        }
    }
    pub(crate) fn room_name(&self, id: Uuid) -> String {
        self.rooms.store.get(id).map_or_else(|| tr!("Room"), |r| r.name.clone())
    }
    fn room_apps(&self) -> Apps {
        let apps = self.index.entries().iter().filter(|e| e.kind == Kind::Application);
        apps.filter_map(|e| Some((e.bundle_id.clone()?, App { name: e.name.clone(), target: e.target.clone() }))).collect()
    }
    /// An app's own icon, even one the launcher doesn't list.
    pub(crate) fn icon_of_app(&self, app: &str) -> Option<Icon> {
        self.app_named(app).map(|a| a.1).or_else(|| app.ends_with(".exe").then(|| Icon::file(app)))
    }

    // ---- Switch Room

    pub fn show_rooms(&mut self) {
        if self.defaults.bool(Key::WindowManagementEnabled) {
            self.toggle_palette(Some(PaletteMode::Rooms));
        }
    }
    fn is_rooms_screen_open(&self) -> bool {
        self.palette.is_visible() && matches!(self.palette.mode(), PaletteMode::Rooms | PaletteMode::RoomWindows)
    }
    /// Reads the desktop when a Rooms screen opens, keeps the preview on what is highlighted there, and lets
    /// go of both when the screens close.
    pub(crate) fn sync_rooms(&mut self) {
        if self.palette.mode() != PaletteMode::RoomWindows {
            self.rooms.picked.clear();
            self.rooms.picking_name.clear();
            (self.rooms.editing, self.rooms.preselects) = (None, None);
        }
        if !self.is_rooms_screen_open() {
            self.rooms.desk = None;
            if !self.rooms.holds_preview {
                self.set_preview(None, None, false);
            }
            return;
        }
        self.rooms.holds_preview = false;
        let Some(desk) = self.rooms.desk.clone() else { return self.read_desk() };
        let rooms_row = || match self.room_rows().into_iter().nth(self.selection()) {
            Some(RoomRow::Room(room)) => Some(room),
            _ => None,
        };
        let shown = match self.palette.mode() {
            PaletteMode::Rooms => rooms_row().map(|room| (Some(room.id), self.cards_of_room(&room, &desk))),
            _ => Some((None, self.cards_of_picked(&desk))),
        };
        match shown.filter(|(_, cards)| !cards.is_empty()) {
            Some((room, cards)) => {
                let displays: Vec<Value> = desk
                    .displays
                    .iter()
                    .map(|d| json!({ "frame": d.screen.frame, "scale": d.screen.scale }))
                    .collect();
                self.set_preview(room, Some(json!({ "displays": displays, "cards": cards })), false);
            }
            None => self.set_preview(None, None, false),
        }
    }
    fn read_desk(&mut self) {
        if std::mem::replace(&mut self.rooms.is_reading, true) {
            return;
        }
        let (apps, under_pointer) = (self.room_apps(), self.defaults.bool(Key::OpenOnCursorScreen));
        self.background(
            move |p| Desk::read(p, &apps, under_pointer),
            |c, desk| {
                c.rooms.is_reading = false;
                c.rooms.here = desk.here.clone();
                if c.is_rooms_screen_open() {
                    c.rooms.desk = Some(Arc::new(desk));
                    c.preselect();
                }
            },
        );
    }
    pub fn room_rows(&self) -> Vec<RoomRow> {
        let typed = self.palette.query().trim();
        let mut recent: Vec<&Room> = self.rooms.store.all().iter().collect();
        recent.sort_by(|a, b| a.by_entry(b));
        let query = FuzzyQuery::new(typed);
        if !query.is_empty() {
            let quality = |r: &Room| {
                let apps = r.windows.iter().map(|w| SearchAlias::owner(&w.app_name));
                let fields: Vec<_> = std::iter::once(SearchAlias::name(&r.name)).chain(apps).collect();
                SearchRelevance::quality(&query, &fields)
            };
            let mut found: Vec<_> = recent.into_iter().filter_map(|r| Some((quality(r)?, r))).collect();
            // Those that match as well stay in the order they were entered.
            found.sort_by_key(|(quality, _)| std::cmp::Reverse(*quality));
            recent = found.into_iter().map(|(_, r)| r).collect();
        }
        let mut rows: Vec<RoomRow> = recent.into_iter().cloned().map(RoomRow::Room).collect();
        if !typed.is_empty() {
            let named = self.rooms.store.named(typed).cloned();
            rows.push(named.map_or_else(|| RoomRow::Create(typed.into()), RoomRow::Edit));
        }
        rows
    }
    /// The next layout that fits here. The preview glides to it.
    pub fn cycle_room_layout(&mut self, id: Uuid, backwards: bool) {
        let (Some(desk), Some(room)) = (self.rooms.desk.clone(), self.rooms.store.get(id)) else { return };
        let Some(on) = desk.display(self.rooms.here.as_deref()) else { return };
        let claimed = self.rooms.store.claimed(Some(id));
        let choices = plan::choices(room, &desk.windows, on, self.room_gap(), &minimums(&self.defaults), &claimed);
        let uuid = &on.display.uuid;
        match plan::next_layout(room.layout_on(Some(uuid)), &choices, backwards) {
            Some(next) => self.rooms.store.set_layout(&mut self.defaults, id, uuid, next),
            None => self.hud("neutral", &tr!("Only one layout fits these windows here")),
        }
    }
    fn room_gap(&self) -> f64 {
        self.defaults.int(Key::WindowGap) as f64
    }

    // ---- The preview

    fn cards_of_room(&self, room: &Room, desk: &Desk) -> Vec<Value> {
        let Some(on) = desk.display(self.rooms.here.as_deref()) else { return vec![] };
        let claimed = self.rooms.store.claimed(Some(room.id));
        let none = HashSet::new();
        let plan = Plan::new(room, &desk.windows, on, self.room_gap(), &minimums(&self.defaults), &claimed, &none);
        // From back to front, so the main window's card ends up on top, as the window itself will.
        let cards = plan.placements.iter().rev();
        cards.filter_map(|p| Some(self.card_of(desk.window(p.window)?, &p.frame, on))).collect()
    }
    /// The room the picked members would make here: Auto, in the order they were picked.
    fn cards_of_picked(&self, desk: &Desk) -> Vec<Value> {
        let Some(on) = desk.display(self.rooms.here.as_deref()) else { return vec![] };
        let member = |pick: &Pick| match pick {
            Pick::Window(w) => desk.window(*w).cloned(),
            Pick::App(app) => {
                let app_name = self.name_of_app(app);
                Some(Open { app: app.clone(), app_name, ..Default::default() })
            }
        };
        let members: Vec<Open> = self.rooms.picked.iter().filter_map(member).collect();
        let (known, scale) = (minimums(&self.defaults), on.screen.scale);
        let least = |m: &Open| known.get(&m.app).map_or((0.0, 0.0), |s| (s.0 * scale, s.1 * scale));
        let sizes: Vec<Size> = members.iter().map(least).collect();
        let area = Area::new(&on.screen, self.room_gap());
        let frames = layout::frames(members.len(), RoomLayout::Auto, &area, &sizes);
        members.iter().zip(&frames).rev().map(|(m, frame)| self.card_of(m, frame, on)).collect()
    }
    /// The same window keeps the same id, so that its card can glide.
    fn card_of(&self, w: &Open, frame: &Rect, on: &LiveDisplay) -> Value {
        let id = if w.window == 0 { format!("app:{}", w.app) } else { w.window.to_string() };
        json!({
            "id": id, "frame": frame, "scale": on.screen.scale, "app": w.app_name, "title": w.title,
            "icon": self.icon_of_app(&w.app),
        })
    }
    fn name_of_app(&self, app: &str) -> String {
        self.app_named(app).map(|a| a.0).unwrap_or_else(|| {
            let rooms = self.rooms.store.all().iter().flat_map(|r| &r.windows);
            rooms.into_iter().find(|w| w.app == app).map_or_else(|| app.into(), |w| w.app_name.clone())
        })
    }
    fn set_preview(&mut self, room: Option<Uuid>, view: Option<Value>, settles: bool) {
        match view {
            Some(view) => {
                if self.rooms.preview.as_ref().is_none_or(|p| p.view != view) {
                    self.cx.host.emit("preview", "preview", view.clone());
                }
                self.rooms.preview = Some(Preview { room, view });
            }
            None if self.rooms.preview.take().is_some() => {
                self.cx.host.emit("preview", "preview", json!({ "leaves": if settles { "settle" } else { "exit" } }));
            }
            None => {}
        }
    }

    // ---- Entering

    pub fn enter_room(&mut self, id: Uuid) {
        self.go_to_room(Destination::Room(id));
    }
    pub fn enter_previous_room(&mut self) {
        self.go_to_room(Destination::Previous);
    }
    /// Entering again puts every window back in its place, and the rest back out of the way.
    pub fn tidy_current_room(&mut self) {
        self.go_to_room(Destination::Current);
    }
    fn go_to_room(&mut self, destination: Destination) {
        let display = self.rooms.desk.as_ref().and_then(|d| d.here.clone());
        self.in_turn(Job::Enter(destination, display));
    }
    fn in_turn(&mut self, job: Job) {
        self.rooms.queue.push_back(job);
        self.next_turn();
    }
    fn next_turn(&mut self) {
        while !self.rooms.is_busy {
            let Some(job) = self.rooms.queue.pop_front() else { return };
            match job {
                Job::Restore => self.bring_back(),
                Job::Enter(..) if !self.defaults.bool(Key::WindowManagementEnabled) => {}
                Job::Enter(to, display) => {
                    let (store, current) = (&self.rooms.store, self.rooms.current);
                    let room = match to {
                        Destination::Room(id) => store.get(id),
                        Destination::Previous => Room::previous(current, store.all()),
                        Destination::Current => current.and_then(|id| store.get(id)),
                    };
                    match (room.cloned(), to) {
                        (Some(room), _) => self.walk_into(room, display),
                        (None, Destination::Previous) => self.hud("neutral", &tr!("No room to go back to")),
                        (None, Destination::Current) => self.hud("neutral", &tr!("Enter a room first")),
                        (None, Destination::Room(_)) => {}
                    }
                }
            }
        }
    }
    fn turn_ended(&mut self) {
        self.rooms.is_busy = false;
        self.next_turn();
    }
    fn walk_into(&mut self, room: Room, display: Option<String>) {
        self.rooms.is_busy = true;
        let is_previewed = self.rooms.preview.as_ref().is_some_and(|p| p.room == Some(room.id));
        self.rooms.holds_preview = is_previewed;
        if !is_previewed {
            self.set_preview(None, None, false);
        }
        // The room's main window takes the focus itself.
        self.hide_palette(false);
        let runner = Runner {
            run: Run::new(&self.rooms.runs),
            turn: self.rooms.turn.clone(),
            apps: self.room_apps(),
            under_pointer: self.defaults.bool(Key::OpenOnCursorScreen),
            display,
            gap: self.room_gap(),
            claimed: self.rooms.store.claimed(Some(room.id)),
            minimums: minimums(&self.defaults),
            ledger: self.rooms.ledger.clone(),
            done: Outcome { hidden: self.rooms.hidden.clone(), ..Default::default() },
        };
        let r = room.clone();
        self.background(move |p| runner.enter(p, &r), move |c, done| c.entered(&room, done, is_previewed));
    }
    fn entered(&mut self, room: &Room, done: Outcome, was_previewed: bool) {
        // Opened again meanwhile, the screen has its preview back.
        if std::mem::take(&mut self.rooms.holds_preview) {
            self.set_preview(None, None, true);
        }
        self.rooms.hidden = done.hidden.clone();
        for (app, size) in &done.learned {
            learn_minimum(&mut self.defaults, app, *size);
        }
        let still = self.defaults.bool(Key::WindowManagementEnabled) && self.rooms.store.get(room.id).is_some();
        if still && !done.is_over {
            if done.placed > 0 {
                self.rooms.current = Some(room.id);
                let now = self.now();
                self.rooms.store.mark_entered(&mut self.defaults, room.id, now);
            }
            self.report_room(room, &done);
            if done.is_clean() && !was_previewed {
                self.room_hud(room);
            }
        }
        self.turn_ended();
    }
    fn report_room(&mut self, room: &Room, done: &Outcome) {
        let told = match &done.blocked {
            Some(why) => Some(why.clone()),
            None if done.placed == 0 => Some(tr!("None of its windows are open. Open them, then choose them again.")),
            None => None,
        };
        if let Some(message) = told {
            let dialog = Dialog::notice(tr!("Couldn't Enter “%@”", room.name), message, SYMBOL, Tone::Danger);
            return self.ask(dialog, |_, _, _| {});
        }
        let mut missing = done.missing.clone();
        missing.sort();
        missing.dedup();
        if !missing.is_empty() {
            self.hud("neutral", &tr!("%@ — %@ not open", room.name, missing.join(", ")));
        }
    }
    /// Names the room just entered when no preview did.
    fn room_hud(&self, room: &Room) {
        let mut apps: Vec<&String> = vec![];
        for w in &room.windows {
            if !apps.contains(&&w.app) {
                apps.push(&w.app);
            }
        }
        let icons: Vec<Icon> = apps.into_iter().take(HUD_APPS).filter_map(|a| self.icon_of_app(a)).collect();
        let view = json!({ "tone": "room", "message": room.name, "symbol": SYMBOL, "icons": icons });
        self.cx.host.emit("hud", "hud", view);
    }
    fn bring_back(&mut self) {
        self.rooms.is_busy = true;
        let hidden = std::mem::take(&mut self.rooms.hidden);
        let (ledger, turn) = (self.rooms.ledger.clone(), self.rooms.turn.clone());
        self.background(
            move |p| {
                let _turn = turn.lock().unwrap_or_else(|e| e.into_inner());
                return_hidden(p, hidden);
                return_parked(p, &ledger);
            },
            |c, ()| c.turn_ended(),
        );
    }

    // ---- Making and editing rooms

    /// Goes on to the picker with a name, and to Switch Room for one without.
    pub fn create_room(&mut self, name: &str) {
        if !self.defaults.bool(Key::WindowManagementEnabled) {
            return;
        }
        let name = name.trim();
        if !name.is_empty() {
            return self.open_picker(None, name);
        }
        if self.palette.is_visible() && self.palette.mode() == PaletteMode::Rooms {
            self.hud("neutral", &tr!("Type a name for the room first"));
        } else {
            self.show_rooms();
        }
    }
    pub fn edit_room_windows(&mut self, id: Uuid) {
        if let Some(name) = self.rooms.store.get(id).map(|r| r.name.clone()) {
            self.open_picker(Some(id), &name);
        }
    }
    fn open_picker(&mut self, editing: Option<Uuid>, name: &str) {
        match self.palette.is_visible() {
            true => self.navigate(PaletteMode::RoomWindows),
            false => self.show_palette(PaletteMode::RoomWindows, false, None),
        }
        self.rooms.picked.clear();
        self.rooms.picking_name = name.into();
        (self.rooms.editing, self.rooms.preselects) = (editing, editing);
        self.preselect();
    }
    /// An edited room's windows start out picked, in its order.
    fn preselect(&mut self) {
        let Some(desk) = self.rooms.desk.clone() else { return };
        let Some(room) = self.rooms.preselects.take().and_then(|id| self.rooms.store.get(id)) else { return };
        let assigned = plan::assign(&room.windows, &desk.windows, &self.rooms.store.claimed(Some(room.id)));
        let mut picked: Vec<Pick> = vec![];
        for (i, w) in room.windows.iter().enumerate() {
            // One that is not open stays in the room as its app, and two of those as one.
            let pick = assigned.get(&i).map_or_else(|| Pick::App(w.app.clone()), |at| Pick::Window(desk.windows[*at].window));
            if !picked.contains(&pick) {
                picked.push(pick);
            }
        }
        self.rooms.picked = picked;
    }
    pub fn toggle_pick(&mut self, pick: Pick) {
        let picked = &mut self.rooms.picked;
        match picked.iter().position(|p| *p == pick) {
            Some(at) => drop(picked.remove(at)),
            None => picked.push(pick),
        }
    }
    /// The open windows, then apps without one: those join as their app.
    pub fn picker_rows(&self) -> Vec<PickerRow> {
        let Some(desk) = &self.rooms.desk else { return vec![] };
        let typed = self.palette.query().trim().to_lowercase();
        let says = |text: &str| text.to_lowercase().contains(&typed);
        // What can be seen first, then what rooms put away, then the rest of the taskbar.
        let ledger = open_ledger(&self.rooms.ledger);
        let parked: HashSet<isize> = ledger.all().map(|p| p.window).collect();
        let tier = |w: &Open| match w.is_minimized {
            true if parked.contains(&w.window) => 1,
            true => 2,
            false => 0,
        };
        let mut windows: Vec<&Open> = desk.windows.iter().collect();
        windows.sort_by_key(|w| tier(w));
        let found = windows.iter().filter(|w| says(&w.title) || says(&w.app_name));
        let mut rows: Vec<PickerRow> = found.map(|w| PickerRow::Window((*w).clone())).collect();
        if typed.is_empty() {
            let apps = self.rooms.picked.iter().filter_map(|p| if let Pick::App(app) = p { Some(app) } else { None });
            rows.extend(apps.map(|app| PickerRow::App { app: app.clone(), name: self.name_of_app(app) }));
        } else {
            let is_open = |app: &String| desk.windows.iter().any(|w| w.app == *app);
            let apps = self.index.of(Kind::Application).filter(|e| says(&e.name));
            let apps = apps.filter_map(|e| Some((e.bundle_id.clone().filter(|b| !is_open(b))?, e.name.clone())));
            rows.extend(apps.take(APPS).map(|(app, name)| PickerRow::App { app, name }));
        }
        rows
    }
    /// What was picked becomes the room, in that order, and is walked into.
    pub fn save_picked(&mut self) {
        let Some(desk) = self.rooms.desk.clone() else { return };
        let picks = self.rooms.picked.clone();
        if picks.is_empty() {
            return self.hud("neutral", &tr!("Pick at least one window or app for the room"));
        }
        let name = self.rooms.picking_name.clone();
        let editing = self.rooms.editing;
        let base = editing.and_then(|id| self.rooms.store.get(id).cloned()).unwrap_or_else(|| Room::new(&name, vec![]));
        // An app out of reach may stand for several windows of the room, until it is taken out by hand.
        let is_stand_in = |p: &Pick| {
            matches!(p, Pick::App(app) if desk.unavailable.contains_key(app) && base.windows.iter().any(|w| w.app == *app))
        };
        if picks.iter().any(is_stand_in) {
            return self.hud("danger", &tr!("Couldn't save the room"));
        }
        let window = |p: &Pick| if let Pick::Window(w) = p { desk.window(*w).cloned() } else { None };
        let windows: Vec<Open> = picks.iter().filter_map(window).collect();
        let mut room = base.clone();
        let mut learned = vec![];
        if !windows.is_empty() {
            let Some((made, _)) = self.learn_room(&base, &windows, &[], &desk, true) else { return };
            (learned, room) = (made.windows.clone(), made);
        }
        let mut learned = learned.into_iter();
        let member = |p: &Pick| match p {
            Pick::Window(w) => desk.window(*w).and_then(|_| learned.next()),
            Pick::App(app) => Some(RoomWindow { app_name: self.name_of_app(app), ..RoomWindow::new(app) }),
        };
        room.windows = picks.iter().filter_map(member).collect();
        room.name = name;
        let saved = match editing {
            None => self.add_room(&room).map(drop),
            Some(_) => self.update_room(&room),
        };
        if let Err(e) = saved {
            return self.hud("danger", &e.message());
        }
        if let Some(p) = &mut self.rooms.preview {
            p.room = Some(room.id);
        }
        self.enter_room(room.id);
    }
    /// Takes over how the room's open windows stand now: as the nearest layout, or exactly so.
    pub fn remember_room(&mut self, id: Uuid) {
        let (Some(desk), Some(room)) = (self.rooms.desk.clone(), self.rooms.store.get(id).cloned()) else { return };
        let assigned = plan::assign(&room.windows, &desk.windows, &self.rooms.store.claimed(Some(id)));
        let up = |i: usize| assigned.get(&i).map(|at| &desk.windows[*at]).filter(|w| !w.is_minimized);
        let all = 0..room.windows.len();
        let windows: Vec<Open> = all.clone().filter_map(|i| up(i).cloned()).collect();
        let kept: Vec<RoomWindow> = all.filter(|i| up(*i).is_none()).map(|i| room.windows[i].clone()).collect();
        if windows.is_empty() {
            return self.hud("neutral", &tr!("None of %@’s windows are open", room.name));
        }
        let Some((learned, kind)) = self.learn_room(&room, &windows, &kept, &desk, false) else { return };
        match self.update_room(&learned) {
            Ok(()) => self.hud("success", &tr!("%@ — remembered as %@", room.name, kind.title())),
            Err(e) => self.hud("danger", &e.message()),
        }
    }
    /// Read on the display most of the windows are on, which is where their arrangement is.
    fn learn_room(&self, room: &Room, windows: &[Open], kept: &[RoomWindow], desk: &Desk, keeps_order: bool) -> Option<(Room, RoomLayout)> {
        let screens: Vec<_> = desk.displays.iter().map(|d| d.screen).collect();
        let hosts: Vec<i64> = windows.iter().filter_map(|w| placement::screen_of(&w.frame, &screens)).map(|s| s.id).collect();
        let count = |id: i64| hosts.iter().filter(|h| **h == id).count();
        let host = desk.displays.iter().rev().filter(|d| count(d.screen.id) > 0).max_by_key(|d| count(d.screen.id));
        let on = host.or_else(|| desk.display(self.rooms.here.as_deref()))?;
        let spans_displays = hosts.iter().any(|h| *h != hosts[0]);
        let minimums = minimums(&self.defaults);
        Some(plan::learn(room, &Learning { windows, kept, on, spans_displays, gap: self.room_gap(), minimums: &minimums, keeps_order }))
    }

    // ---- The library

    pub fn add_room(&mut self, draft: &Room) -> Result<Room, RoomError> {
        let added = self.rooms.store.add(&mut self.defaults, draft)?;
        self.publish_rooms();
        Ok(added)
    }
    pub fn update_room(&mut self, draft: &Room) -> Result<(), RoomError> {
        self.rooms.store.update(&mut self.defaults, draft)?;
        self.publish_rooms();
        Ok(())
    }
    pub fn delete_room(&mut self, id: Uuid) {
        let Some(room) = self.rooms.store.get(id) else { return };
        let dialog = Dialog::confirm(tr!("Delete “%@”?", room.name), tr!("Delete"), Role::Destructive)
            .message(tr!("Its windows stay open. Its shortcut goes with it."))
            .symbol(SYMBOL, Tone::Danger);
        self.confirm(dialog, move |c| {
            if let Some(gone) = c.rooms.store.remove(&mut c.defaults, id) {
                c.rooms.current = c.rooms.current.filter(|current| *current != id);
                c.forget_entries([gone.entry_id()].into());
                c.publish_rooms();
            }
        });
    }
    /// All of them at once, as a backup brings them.
    pub fn replace_rooms(&mut self, incoming: &[Room]) -> usize {
        let ids = |c: &Core| c.rooms.store.all().iter().map(Room::entry_id).collect::<HashSet<_>>();
        let before = ids(self);
        let count = self.rooms.store.replace(&mut self.defaults, incoming);
        let now = ids(self);
        self.forget_entries(before.difference(&now).cloned().collect());
        self.publish_rooms();
        count
    }
}

impl crate::App {
    /// Before the process goes: no window may be left where only a room would have found it.
    pub fn bring_back_parked_windows(&self) {
        let (platform, ledger, turn) = self.with(|c| {
            c.rooms.queue.clear();
            // Ends a run that is under way.
            let _ = Run::new(&c.rooms.runs);
            c.rooms.holds_preview = false;
            c.set_preview(None, None, false);
            (c.cx.platform.clone(), c.rooms.ledger.clone(), c.rooms.turn.clone())
        });
        let _turn = turn.lock().unwrap_or_else(|e| e.into_inner());
        return_parked(&*platform, &ledger);
    }
}

/// Windows other apps had up, unless someone else has brought them back or closed them meanwhile.
fn return_hidden(p: &dyn Platform, hidden: HashSet<isize>) {
    // From back to front, so that they stand as they did.
    for w in p.open_windows().iter().rev().filter(|w| w.is_minimized && hidden.contains(&w.window)) {
        let _ = p.restore_window(w.window);
    }
}
fn return_parked(p: &dyn Platform, ledger: &Mutex<Ledger>) {
    let mut ledger = open_ledger(ledger);
    if ledger.is_empty() {
        return;
    }
    let mut stay = HashSet::new();
    for w in p.open_windows().iter().rev().filter(|w| w.is_minimized) {
        // A number can come to belong to another app's window.
        let is_parked = ledger.all().any(|e| e.window == w.window && w.is_of(&e.app));
        if is_parked && p.restore_window(w.window).is_err() {
            stay.insert(w.window);
        }
    }
    // One whose app wouldn't answer keeps its way back.
    ledger.keep(|e| stay.contains(&e.window));
}

#[derive(Default)]
struct Outcome {
    placed: usize,
    /// By name.
    missing: Vec<String>,
    /// Why some of the room's windows were left alone. Then nothing else is put away either.
    blocked: Option<String>,
    /// Every window of other apps that rooms have put away by now.
    hidden: HashSet<isize>,
    /// Sizes apps refused to go under, in points.
    learned: Vec<(String, Size)>,
    is_over: bool,
}
impl Outcome {
    fn is_clean(&self) -> bool {
        self.placed > 0 && self.missing.is_empty() && self.blocked.is_none()
    }
}

struct Runner {
    run: Run,
    turn: Arc<Mutex<()>>,
    apps: Apps,
    under_pointer: bool,
    display: Option<String>,
    gap: f64,
    claimed: HashSet<isize>,
    minimums: Minimums,
    ledger: Arc<Mutex<Ledger>>,
    done: Outcome,
}
impl Runner {
    fn enter(mut self, p: &dyn Platform, room: &Room) -> Outcome {
        let turn = self.turn.clone();
        let _turn = turn.lock().unwrap_or_else(|e| e.into_inner());
        self.go(p, room);
        self.done.is_over = self.run.is_over();
        self.done
    }
    fn go(&mut self, p: &dyn Platform, room: &Room) {
        let opened = self.open_missing(p, room);
        let mut desk = self.read(p);
        let Some(mut plan) = self.plan(room, &desk) else { return };
        let end = Instant::now() + LAUNCH;
        let is_awaited = |plan: &Plan| plan.missing.iter().any(|i| opened.contains(&room.windows[*i].app));
        while is_awaited(&plan) && Instant::now() < end && !self.run.is_over() {
            std::thread::sleep(POLL);
            desk = self.read(p);
            let Some(next) = self.plan(room, &desk) else { return };
            plan = next;
        }
        if self.run.is_over() {
            return;
        }
        let name = |i: &usize| room.windows[*i].app_name.clone();
        self.note_blocked(room, &desk);
        self.done.missing = plan.missing.iter().map(name).collect();
        if plan.placements.is_empty() {
            return;
        }
        self.place(p, &plan.placements, &desk);
        for _ in 0..PASSES {
            std::thread::sleep(SETTLE);
            if self.run.is_over() || !self.learn_minimums(p, &plan, &desk) {
                break;
            }
            desk = self.read(p);
            let Some(next) = self.plan(room, &desk) else { return };
            plan = next;
            self.place(p, &plan.placements, &desk);
        }
        self.note_blocked(room, &desk);
        self.done.placed = plan.placements.len();
        self.done.missing = plan.missing.iter().map(name).collect();
        if self.run.is_over() || !plan.can_hide_apps || self.done.blocked.is_some() {
            return;
        }
        self.park(p, &plan, &desk);
        let windows: Vec<isize> = plan.placements.iter().map(|p| p.window).collect();
        let _ = p.stack_windows(&windows);
        if self.run.is_over() {
            return;
        }
        self.hide_others(p, &plan);
        std::thread::sleep(VERIFY);
        if !self.run.is_over() {
            self.verify(p, &plan, &desk);
            open_ledger(&self.ledger).keep(|e| !windows.contains(&e.window));
        }
    }
    fn read(&self, p: &dyn Platform) -> Desk {
        Desk::read(p, &self.apps, self.under_pointer)
    }
    fn plan(&self, room: &Room, desk: &Desk) -> Option<Plan> {
        let on = desk.display(self.display.as_deref().or(desk.here.as_deref()))?;
        let unavailable = desk.unavailable.keys().cloned().collect();
        Some(Plan::new(room, &desk.windows, on, self.gap, &self.minimums, &self.claimed, &unavailable))
    }
    fn note_blocked(&mut self, room: &Room, desk: &Desk) {
        self.done.blocked = room.windows.iter().find_map(|w| desk.unavailable.get(&w.app)).cloned();
    }
    /// Starts the room's apps that show no window at all, and says which.
    fn open_missing(&self, p: &dyn Platform, room: &Room) -> HashSet<String> {
        let all = p.open_windows();
        let mut opened = HashSet::new();
        for w in &room.windows {
            if opened.contains(&w.app) || all.iter().any(|o| o.is_of(&w.app)) {
                continue;
            }
            if self.apps.get(&w.app).is_some_and(|a| p.open(&a.target).is_ok()) {
                opened.insert(w.app.clone());
            }
        }
        opened
    }
    fn place(&self, p: &dyn Platform, all: &[Placement], desk: &Desk) {
        let areas: Vec<Rect> = desk.displays.iter().map(|d| d.screen.visible.rounded()).collect();
        for to in all {
            if self.run.is_over() {
                return;
            }
            let _ = p.place_window(to.window, &Place {
                frame: to.frame,
                anchor: Anchor::TOP_LEADING,
                canvas: None,
                resizes: desk.resizes.contains(&to.window),
                whole: areas.contains(&to.frame.rounded()),
            });
        }
    }
    /// No app says how small it can get, so one that refused has told us. Asked twice, for it may just be slow.
    fn learn_minimums(&mut self, p: &dyn Platform, plan: &Plan, desk: &Desk) -> bool {
        let mut learned = false;
        let size = |to: &Placement| p.look_at_window(to.window).ok().flatten().map(|s| (s.frame.width, s.frame.height));
        let scale = |to: &Placement| desk.displays.iter().find(|d| d.screen.frame.contains(&to.frame)).map_or(1.0, |d| d.screen.scale);
        let over = |to: &Placement| {
            let (now, slack) = (size(to)?, SLACK * scale(to));
            let (w, h) = (now.0 > to.frame.width + slack, now.1 > to.frame.height + slack);
            (w || h).then(|| (if w { now.0 } else { 0.0 }, if h { now.1 } else { 0.0 }))
        };
        let refusing: Vec<Placement> =
            plan.placements.iter().filter(|t| desk.resizes.contains(&t.window) && over(t).is_some()).cloned().collect();
        if refusing.is_empty() {
            return false;
        }
        self.place(p, &refusing, desk);
        std::thread::sleep(SETTLE);
        for to in &refusing {
            let (Some(least), Some(w)) = (over(to), desk.window(to.window)) else { continue };
            let points = (least.0 / scale(to), least.1 / scale(to));
            if raise_minimum(&mut self.minimums, &w.app, points) {
                self.done.learned.push((w.app.clone(), points));
                learned = true;
            }
        }
        learned
    }
    /// The other windows of the room's apps go to the taskbar, each written down before it does.
    fn park(&mut self, p: &dyn Platform, plan: &Plan, desk: &Desk) {
        let mut ledger = open_ledger(&self.ledger);
        for w in plan.parks.iter().filter_map(|w| desk.window(*w)) {
            let entry = Parked { window: w.window, app: w.app.clone(), title: w.title.clone() };
            if !self.run.is_over() && ledger.record(entry) {
                let _ = p.minimize_window(w.window);
            }
        }
        // Windows of an app that is no longer in the room stay away with all others of that app.
        let leaving = ledger.all().filter(|e| !plan.keeps.contains(&e.app)).map(|e| e.window);
        self.done.hidden.extend(leaving);
        ledger.keep(|e| plan.keeps.contains(&e.app));
    }
    fn hide_others(&mut self, p: &dyn Platform, plan: &Plan) {
        for w in p.open_windows() {
            if w.is_minimized {
                continue;
            }
            // Up again, whoever brought it back.
            self.done.hidden.remove(&w.window);
            let stays = plan.keeps.iter().any(|k| w.is_of(k)) || w.is_elsewhere || w.blocked.is_some() || !w.can_minimize;
            if !stays && p.minimize_window(w.window).is_ok() {
                self.done.hidden.insert(w.window);
            }
        }
    }
    /// One correction for a window that came late or bounced back. A second would make it jitter.
    fn verify(&self, p: &dyn Platform, plan: &Plan, desk: &Desk) {
        let is_off = |to: &&Placement| {
            let Ok(Some(now)) = p.look_at_window(to.window) else { return false };
            let scale = desk.displays.iter().find(|d| d.screen.frame.contains(&to.frame)).map_or(1.0, |d| d.screen.scale);
            let least = desk.window(to.window).and_then(|w| self.minimums.get(&w.app)).copied().unwrap_or_default();
            let (slack, rounding) = (SLACK * scale, RESIZE_SLACK * scale);
            let fits = |now: f64, to: f64, least: f64| (now - to).abs() <= rounding || now <= to.max(least * scale) + slack;
            let lands = fits(now.frame.width, to.frame.width, least.0)
                && fits(now.frame.height, to.frame.height, least.1)
                && (now.frame.x - to.frame.x).abs() <= slack
                && (now.frame.y - to.frame.y).abs() <= slack;
            !lands
        };
        let off: Vec<Placement> = plan.placements.iter().filter(is_off).cloned().collect();
        self.place(p, &off, desk);
    }
}
