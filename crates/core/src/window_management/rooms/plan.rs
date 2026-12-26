// Adapted from Rooms (MIT) by Sara Gordić: https://github.com/saragordic/rooms/blob/main/LICENSE
//! What entering a room does, decided before the first window is touched, and what an arrangement made by hand is.

use super::layout::{self, Area, Cell, RoomLayout, Size};
use super::{Room, RoomWindow};
use crate::text::fold;
use crate::window_management::layouts::LiveDisplay;
use crate::window_management::Rect;
use std::collections::{BTreeMap, HashMap, HashSet};

/// A window that is open.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Open {
    pub window: isize,
    pub app: String,
    pub app_name: String,
    pub title: String,
    pub frame: Rect,
    pub is_minimized: bool,
}
/// Each app's least size, in points.
pub type Minimums = HashMap<String, Size>;

fn minimum(minimums: &Minimums, app: &str, scale: f64) -> Size {
    minimums.get(app).map_or((0.0, 0.0), |m| (m.0 * scale, m.1 * scale))
}

// ---- Which open window is which of the room's

/// By place in the room, the place in `open`. No window is used twice, and those of other rooms come last.
pub fn assign(windows: &[RoomWindow], open: &[Open], claimed: &HashSet<isize>) -> BTreeMap<usize, usize> {
    let mut out = BTreeMap::new();
    let is_free = |o: &Open| !claimed.contains(&o.window);
    let passes: [&dyn Fn(&RoomWindow, &Open) -> bool; 5] = [
        &|w, o| w.window == Some(o.window),
        &|w, o| !w.title.is_empty() && w.title == o.title,
        // A title that only looks alike never takes another room's window.
        &|w, o| is_similar(&w.title, &o.title) && is_free(o),
        // Titles follow the tab one is on, so in the end any window of the app will do.
        &|_, o| is_free(o),
        &|_, _| true,
    ];
    for accepts in passes {
        for (i, w) in windows.iter().enumerate() {
            if out.contains_key(&i) {
                continue;
            }
            let fits = |(at, o): &(usize, &Open)| !out.values().any(|u| u == at) && o.app == w.app && accepts(w, o);
            if let Some((at, _)) = open.iter().enumerate().find(fits) {
                out.insert(i, at);
            }
        }
    }
    out
}
/// Titles that share most of what they say, such as two drafts of one report.
pub fn is_similar(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (fold(a).chars().collect(), fold(b).chars().collect());
    let shorter = a.len().min(b.len());
    if shorter < 4 {
        return false;
    }
    let holds = |x: &[char], y: &[char]| x.windows(y.len()).any(|part| part == y);
    let common = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    holds(&a, &b) || holds(&b, &a) || common >= 12.min(shorter * 2 / 3)
}

// ---- Entering

#[derive(Debug, Clone, PartialEq)]
pub struct Placement {
    /// Its place in the room.
    pub index: usize,
    pub window: isize,
    pub frame: Rect,
}
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Plan {
    /// In the room's order, the main window first. Raised from the end, that one is in front.
    pub placements: Vec<Placement>,
    pub missing: Vec<usize>,
    /// The other windows of the room's apps.
    pub parks: Vec<isize>,
    /// Every other app steps back.
    pub keeps: HashSet<String>,
    pub can_hide_apps: bool,
}
impl Plan {
    pub fn new(
        room: &Room, open: &[Open], on: &LiveDisplay, gap: f64, minimums: &Minimums, claimed: &HashSet<isize>,
        unavailable: &HashSet<String>,
    ) -> Self {
        let assigned = assign(&room.windows, open, claimed);
        let found: Vec<usize> = assigned.keys().copied().collect();
        let sizes: Vec<Size> = found.iter().map(|i| minimum(minimums, &room.windows[*i].app, on.screen.scale)).collect();
        let kind = room.layout_on(Some(&on.display.uuid));
        let frames = frames(room, &found, kind, &Area::new(&on.screen, gap), &sizes);
        let placements: Vec<Placement> = assigned
            .iter()
            .zip(frames)
            .map(|((index, at), frame)| Placement { index: *index, window: open[*at].window, frame })
            .collect();
        let members: HashSet<String> = room.windows.iter().map(|w| w.app.clone()).collect();
        let can_hide_apps = !placements.is_empty() && members.is_disjoint(unavailable);
        let is_placed = |o: &Open| placements.iter().any(|p| p.window == o.window);
        let is_in_room = |o: &Open| placements.iter().any(|p| room.windows[p.index].app == o.app);
        let parks = open.iter().filter(|o| can_hide_apps && !o.is_minimized && !is_placed(o) && is_in_room(o));
        Self {
            missing: (0..room.windows.len()).filter(|i| !assigned.contains_key(i)).collect(),
            parks: parks.map(|o| o.window).collect(),
            keeps: members.union(unavailable).cloned().collect(),
            placements,
            can_hide_apps,
        }
    }
}
/// Where the windows at `indices` go. A layout that no longer fits becomes Auto.
pub fn frames(room: &Room, indices: &[usize], kind: RoomLayout, area: &Area, minimums: &[Size]) -> Vec<Rect> {
    let count = indices.len();
    let own = match kind {
        RoomLayout::Saved => {
            let visible = area.visible;
            let place = |i: &usize| brought_onto(room.windows[*i].frame(&visible), &visible).clamped(&visible);
            Some(indices.iter().map(place).collect::<Vec<_>>()).filter(|all| all.iter().all(|f| visible.contains(f)))
        }
        RoomLayout::Custom => {
            let cells: Vec<Cell> = indices.iter().filter_map(|i| room.windows[*i].cell).collect();
            let is_whole = cells.len() == count && count == room.windows.len();
            is_whole.then(|| layout::clean_grid(&cells, area, minimums)).flatten()
        }
        kind => layout::fits(count, kind, area, minimums).then(|| layout::frames(count, kind, area, minimums)),
    };
    own.unwrap_or_else(|| layout::frames(count, RoomLayout::Auto, area, minimums))
}
/// One that is nowhere to be seen comes to the middle, no larger than there is room.
pub fn brought_onto(frame: Rect, visible: &Rect) -> Rect {
    if frame.overlap(visible).area() > 0.0 {
        return frame;
    }
    let (width, height) = (frame.width.min(visible.width), frame.height.min(visible.height));
    Rect::new(visible.mid_x() - width / 2.0, visible.mid_y() - height / 2.0, width, height).rounded()
}

/// What Tab goes through here: every layout that fits and looks unlike the others.
pub fn choices(
    room: &Room, open: &[Open], on: &LiveDisplay, gap: f64, minimums: &Minimums, claimed: &HashSet<isize>,
) -> Vec<RoomLayout> {
    let area = Area::new(&on.screen, gap);
    let present: Vec<usize> = assign(&room.windows, open, claimed).into_keys().collect();
    let count = present.len();
    let current = room.layout_on(Some(&on.display.uuid));
    if count < 2 {
        return if current == RoomLayout::Auto { vec![current] } else { vec![RoomLayout::Auto, current] };
    }
    let sizes: Vec<Size> = present.iter().map(|i| minimum(minimums, &room.windows[*i].app, on.screen.scale)).collect();
    let mut seen: Vec<Vec<Rect>> = vec![];
    let mut out = vec![];
    for kind in RoomLayout::ALL {
        let is_offered = match kind {
            RoomLayout::Custom => {
                let whole = count == room.windows.len() && present.iter().all(|i| room.windows[*i].cell.is_some());
                whole && frames(room, &present, kind, &area, &sizes) != seen[0]
            }
            // Only Remember Arrangement makes one, so it is never come across by accident.
            RoomLayout::Saved => current == kind,
            _ if !layout::fits(count, kind, &area, &sizes) => false,
            _ => {
                let all = layout::frames(count, kind, &area, &sizes);
                let is_new = !seen.contains(&all);
                if is_new {
                    seen.push(all);
                }
                is_new
            }
        };
        if is_offered {
            out.push(kind);
        }
    }
    // Overlapping cards only when nothing tidier fits.
    use RoomLayout::{Columns, Focus, Grid, Stack};
    if current != Stack && out.iter().any(|k| matches!(k, Focus | Columns | Grid)) {
        out.retain(|k| *k != Stack);
    }
    out
}
/// The one after `current`, round and round. None when there is no other.
pub fn next_layout(current: RoomLayout, choices: &[RoomLayout], backwards: bool) -> Option<RoomLayout> {
    let n = choices.len();
    let at = choices.iter().position(|k| *k == current).unwrap_or(0);
    (n > 1).then(|| choices[(at + if backwards { n - 1 } else { 1 }) % n])
}

// ---- Reading an arrangement made by hand

#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    pub kind: RoomLayout,
    /// The windows in the room's order for that layout, the main one first.
    pub order: Vec<usize>,
    /// Of each window in `order`, for a Custom one.
    pub cells: Option<Vec<Cell>>,
}
/// How far, in points, a window may be from its spot on average over its four edges.
const TOLERANCE: f64 = 40.0;

pub fn read(frames: &[Rect], area: &Area, scale: f64, minimums: &[Size]) -> Reading {
    let order: Vec<usize> = (0..frames.len()).collect();
    if order.len() < 2 {
        let kind = if order.is_empty() { RoomLayout::Saved } else { RoomLayout::Focus };
        return Reading { kind, order, cells: None };
    }
    let mut best = (f64::INFINITY, RoomLayout::Saved, order.clone());
    for kind in [RoomLayout::Focus, RoomLayout::Stack, RoomLayout::Columns, RoomLayout::Grid] {
        let (mut left, mut taken, mut worst) = (order.clone(), vec![], 0f64);
        for spot in layout::frames(frames.len(), kind, area, minimums) {
            let far = |i: usize| distance(&frames[left[i]], &spot);
            let nearest = (0..left.len()).min_by(|a, b| far(*a).total_cmp(&far(*b))).unwrap();
            worst = worst.max(far(nearest));
            taken.push(left.remove(nearest));
        }
        // Every window has to fit, or three neat thirds would hide what is beneath them.
        if worst < best.0 {
            best = (worst, kind, taken);
        }
    }
    if best.0 <= TOLERANCE * scale {
        return Reading { kind: best.1, order: best.2, cells: None };
    }
    let cells = layout::cells(frames, area);
    Reading { kind: if cells.is_some() { RoomLayout::Custom } else { RoomLayout::Saved }, order, cells }
}
fn distance(a: &Rect, b: &Rect) -> f64 {
    [a.x - b.x, a.y - b.y, a.right() - b.right(), a.bottom() - b.bottom()].iter().map(|d| d.abs()).sum::<f64>() / 4.0
}

pub struct Learning<'a> {
    pub windows: &'a [Open],
    /// Members no open window stands for.
    pub kept: &'a [RoomWindow],
    pub on: &'a LiveDisplay,
    /// The windows come from several displays, so there is no arrangement to read.
    pub spans_displays: bool,
    pub gap: f64,
    pub minimums: &'a Minimums,
    /// The windows are in the order that was picked.
    pub keeps_order: bool,
}
/// The room made anew from open windows, and how they were arranged.
pub fn learn(room: &Room, from: &Learning) -> (Room, RoomLayout) {
    let screen = &from.on.screen;
    let sizes: Vec<Size> = from.windows.iter().map(|w| minimum(from.minimums, &w.app, screen.scale)).collect();
    let frames: Vec<Rect> = from.windows.iter().map(|w| w.frame).collect();
    let mut reading = read(&frames, &Area::new(screen, from.gap), screen.scale, &sizes);
    if from.spans_displays || from.keeps_order && reading.kind == RoomLayout::Saved {
        reading = Reading { kind: RoomLayout::Auto, order: (0..frames.len()).collect(), cells: None };
    }
    let order = if from.keeps_order { (0..frames.len()).collect() } else { reading.order };
    let member = |(place, i): (usize, &usize)| {
        let w = &from.windows[*i];
        RoomWindow {
            window: Some(w.window),
            title: w.title.clone(),
            app_name: w.app_name.clone(),
            unit: RoomWindow::unit_of(&w.frame, &screen.visible),
            cell: reading.cells.as_ref().map(|c| c[place]),
            ..RoomWindow::new(&w.app)
        }
    };
    let mut learned = room.clone();
    learned.windows = order.iter().enumerate().map(member).chain(from.kept.iter().cloned()).collect();
    learned.layouts_by_display.insert(from.on.display.uuid.to_lowercase(), reading.kind);
    (learned, reading.kind)
}
