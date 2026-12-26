// Adapted from Rooms (MIT) by Sara Gordić: https://github.com/saragordic/rooms/blob/main/LICENSE
//! Where a room's windows go.

use crate::window_management::placement::{canvas, gap_on, Screen};
use crate::window_management::Rect;
use serde::{Deserialize, Serialize};

/// A width and a height.
pub type Size = (f64, f64);

/// How a room arranges its windows. `ALL` is the order Tab goes through.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RoomLayout {
    /// Focus, Columns or Grid, whichever gives every window a comfortable size, and otherwise Stack.
    #[default]
    Auto,
    Focus,
    Stack,
    Columns,
    Grid,
    Custom,
    Saved,
}
impl RoomLayout {
    pub const ALL: [Self; 7] = [Self::Auto, Self::Focus, Self::Stack, Self::Columns, Self::Grid, Self::Custom, Self::Saved];
    pub fn title(self) -> String {
        match self {
            Self::Auto => tr!("Auto"),
            Self::Focus => tr!("Focus"),
            Self::Stack => tr!("Stack"),
            Self::Columns => tr!("Columns"),
            Self::Grid => tr!("Grid"),
            Self::Custom => tr!("Custom"),
            Self::Saved => tr!("As Arranged"),
        }
    }
    fn is_tidy(self) -> bool {
        matches!(self, Self::Focus | Self::Columns | Self::Grid)
    }
}

/// In points.
const COMFORTABLE: Size = (480.0, 360.0);
/// The least a tidy layout gives a window, so one of unknown minimum is never squeezed to nothing.
pub const USABLE: Size = (320.0, 240.0);
pub const PEEK: f64 = 32.0;

/// The box windows are tiled in, and the one gap every layout keeps. In pixels.
#[derive(Debug, Clone, Copy)]
pub struct Area {
    pub visible: Rect,
    pub canvas: Rect,
    pub gap: f64,
    scale: f64,
}
impl Area {
    pub fn new(screen: &Screen, gap: f64) -> Self {
        let gap = gap_on(gap, screen);
        Self { visible: screen.visible, canvas: canvas(&screen.visible, gap), gap, scale: screen.scale }
    }
    fn is_at_least(&self, f: &Rect, least: Size) -> bool {
        f.width >= least.0 * self.scale - 1.0 && f.height >= least.1 * self.scale - 1.0
    }
    /// On the display with every window usable: judged before anything is moved to fit.
    fn works(&self, frames: &[Rect]) -> bool {
        overflow(frames, &self.canvas) < 1.0 && frames.iter().all(|f| self.is_at_least(f, USABLE))
    }
}

/// `minimums` holds a size for every window, or nothing. No app is asked to go below its own.
pub fn frames(count: usize, kind: RoomLayout, area: &Area, minimums: &[Size]) -> Vec<Rect> {
    if count == 0 {
        return vec![];
    }
    let minimums = &*padded(minimums, count);
    let found = match kind {
        // Only the room's own record knows these two; here they mean Auto.
        RoomLayout::Auto | RoomLayout::Custom | RoomLayout::Saved => {
            return frames(count, auto(count, area, minimums), area, minimums);
        }
        RoomLayout::Stack => stack(count, area, minimums),
        _ => {
            let mut all = arrangements(count, kind, area, minimums);
            // Overlapping is better than off the display: the one that spills least is pulled back.
            let best = all.iter().position(|a| area.works(a)).unwrap_or_else(|| {
                let spill = |i: &usize| overflow(&all[*i], &area.canvas);
                (0..all.len()).min_by(|a, b| spill(a).total_cmp(&spill(b))).unwrap()
            });
            all.swap_remove(best)
        }
    };
    found.iter().map(|f| f.clamped(&area.canvas)).collect()
}
/// Whether every window gets a place of its own. Stack overlaps on purpose, so it always fits.
pub fn fits(count: usize, kind: RoomLayout, area: &Area, minimums: &[Size]) -> bool {
    count > 0 && (!kind.is_tidy() || arrangements(count, kind, area, &padded(minimums, count)).iter().any(|a| area.works(a)))
}
/// What Auto means here: the first tidy layout in which every window beside the main one is comfortable.
pub fn auto(count: usize, area: &Area, minimums: &[Size]) -> RoomLayout {
    use RoomLayout::*;
    if count < 2 {
        return Focus;
    }
    let minimums = padded(minimums, count);
    let order = if count <= 4 { [Focus, Columns, Grid] } else { [Grid, Columns, Focus] };
    let is_roomy = |kind: &RoomLayout| {
        // Columns means one row; going on in a second is what Grid is for.
        let one_row = |a: &&Vec<Rect>| *kind != Columns || a.iter().all(|f| f.y == a[0].y);
        let all = arrangements(count, *kind, area, &minimums);
        let fit = all.iter().filter(one_row).find(|a| area.works(a));
        fit.is_some_and(|a| a[1..].iter().all(|f| area.is_at_least(f, COMFORTABLE)))
    };
    order.into_iter().find(is_roomy).unwrap_or(Stack)
}
/// Inside the box with nothing overlapping.
fn is_clean(frames: &[Rect], within: &Rect) -> bool {
    let apart = |a: &Rect, b: &Rect| {
        let shared = a.overlap(b);
        shared.width <= 1.0 || shared.height <= 1.0
    };
    overflow(frames, within) < 1.0 && frames.iter().enumerate().all(|(i, a)| frames[i + 1..].iter().all(|b| apart(a, b)))
}
fn overflow(frames: &[Rect], within: &Rect) -> f64 {
    let beyond = |f: &Rect| {
        [within.x - f.x, f.right() - within.right(), within.y - f.y, f.bottom() - within.bottom()].map(|d| d.max(0.0)).iter().sum::<f64>()
    };
    frames.iter().map(beyond).sum()
}
fn padded(minimums: &[Size], count: usize) -> Vec<Size> {
    if minimums.len() == count { minimums.to_vec() } else { vec![(0.0, 0.0); count] }
}
fn most(all: impl Iterator<Item = f64>) -> f64 {
    all.fold(0.0, f64::max)
}

/// Splits a length by weight into whole pixels, never below the minimums, which may overflow it.
pub fn distribute(total: f64, gap: f64, minimums: &[f64], weights: &[f64]) -> Vec<f64> {
    let n = minimums.len();
    let available = total - gap * (n as f64 - 1.0);
    let mut fixed = vec![false; n];
    let mut sizes = vec![0.0; n];
    loop {
        let weight: f64 = (0..n).filter(|i| !fixed[*i]).map(|i| weights[i]).sum();
        if weight <= 0.0 {
            break;
        }
        let left = (available - (0..n).filter(|i| fixed[*i]).map(|i| sizes[i]).sum::<f64>()).max(0.0);
        let mut changed = false;
        for i in (0..n).filter(|i| !fixed[*i]).collect::<Vec<_>>() {
            sizes[i] = left * weights[i] / weight;
            if sizes[i] < minimums[i] {
                (sizes[i], fixed[i], changed) = (minimums[i], true, true);
            }
        }
        if !changed {
            break;
        }
    }
    // Rounding each alone could make a row a pixel too wide, with its last window overlapped.
    let mut whole: Vec<f64> = sizes.iter().map(|s| s.floor()).collect();
    let spare = (available - whole.iter().sum::<f64>()).floor().max(0.0) as usize;
    let mut by_rest: Vec<usize> = (0..n).collect();
    by_rest.sort_by(|a, b| (sizes[*b] - whole[*b]).total_cmp(&(sizes[*a] - whole[*a])));
    by_rest.into_iter().take(spare).for_each(|i| whole[i] += 1.0);
    whole
}
/// Rows of so many columns. A last row that is short stretches to the full width.
fn rows(columns: usize, within: &Rect, gap: f64, minimums: &[Size]) -> Vec<Rect> {
    let rows: Vec<&[Size]> = minimums.chunks(columns).collect();
    let tallest: Vec<f64> = rows.iter().map(|r| most(r.iter().map(|m| m.1))).collect();
    let heights = distribute(within.height, gap, &tallest, &vec![1.0; rows.len()]);
    let mut out = vec![];
    let mut y = within.y;
    for (row, height) in rows.iter().zip(heights) {
        let widest: Vec<f64> = row.iter().map(|m| m.0).collect();
        let mut x = within.x;
        for width in distribute(within.width, gap, &widest, &vec![1.0; row.len()]) {
            out.push(Rect::new(x.round(), y.round(), width, height));
            x += width + gap;
        }
        y += height + gap;
    }
    out
}

/// The candidates in order of preference.
fn arrangements(count: usize, kind: RoomLayout, area: &Area, minimums: &[Size]) -> Vec<Vec<Rect>> {
    let least = |m: &Size| (m.0.max(USABLE.0 * area.scale), m.1.max(USABLE.1 * area.scale));
    let minimums: Vec<Size> = minimums.iter().map(least).collect();
    let columns: Vec<usize> = match kind {
        RoomLayout::Focus => return focus(count, area, &minimums),
        RoomLayout::Columns => (1..=count.min(4)).rev().collect(),
        _ => {
            let square = (count as f64).sqrt().ceil() as usize;
            [square, square + 1, 1.max(square - 1)].into_iter().filter(|c| *c <= count).collect()
        }
    };
    columns.into_iter().map(|c| rows(c, &area.canvas, area.gap, &minimums)).collect()
}
/// The main window on the left and the rest in a column on the right, where the widest may go last.
fn focus(count: usize, area: &Area, minimums: &[Size]) -> Vec<Vec<Rect>> {
    let (room, gap) = (area.canvas, area.gap);
    if count < 2 {
        return vec![vec![room]];
    }
    let side: Vec<usize> = (1..count).collect();
    let mut orders = vec![side.clone()];
    let widest = side.iter().copied().fold(1, |a, b| if minimums[b].0 > minimums[a].0 { b } else { a });
    if widest != count - 1 {
        orders.push(side.iter().copied().filter(|i| *i != widest).chain([widest]).collect());
    }
    let usual = if side.len() > 3 { 2 } else { 1 };
    // How it ranks: the usual one, then the wider main window, then the order they came in.
    let mut options: Vec<((bool, f64, bool), Vec<Rect>)> = vec![];
    for share in [0.6, 0.5] {
        for columns in 1..=side.len().min(3) {
            for (nth, order) in orders.iter().enumerate() {
                let own: Vec<Size> = order.iter().map(|i| minimums[*i]).collect();
                let row = |r: &[Size]| r.iter().map(|m| m.0).sum::<f64>() + gap * (r.len() as f64 - 1.0);
                let widths = distribute(room.width, gap, &[minimums[0].0, most(own.chunks(columns).map(row))], &[share, 1.0 - share]);
                let main = Rect { width: widths[0], ..room };
                let column = Rect { x: main.right() + gap, width: widths[1], ..room };
                let mut all = vec![main; count];
                for (cell, window) in rows(columns, &column, gap, &own).into_iter().zip(order) {
                    all[*window] = cell;
                }
                options.push(((!(columns == usual && share == 0.6 && nth == 0), widths[0], nth > 0), all));
            }
        }
    }
    options.sort_by(|(a, _), (b, _)| {
        let wider = if (a.1 - b.1).abs() > 1.0 { b.1.total_cmp(&a.1) } else { std::cmp::Ordering::Equal };
        a.0.cmp(&b.0).then(wider).then(a.2.cmp(&b.2))
    });
    options.into_iter().map(|o| o.1).collect()
}
/// Focus with the others overlapping: the second window in front, and every title bar in sight.
fn stack(count: usize, area: &Area, minimums: &[Size]) -> Vec<Rect> {
    let room = area.canvas;
    if count < 2 {
        return vec![room];
    }
    let (widest, tallest) = (most(minimums[1..].iter().map(|m| m.0)), most(minimums[1..].iter().map(|m| m.1)));
    let widths = distribute(room.width, area.gap, &[minimums[0].0, widest], &[0.6, 0.4]);
    let main = Rect { width: widths[0], ..room };
    let behind = count as f64 - 2.0;
    let peek = (PEEK * area.scale).min(((room.height - tallest) / behind.max(1.0)).floor().max(0.0));
    let card = |i: usize| {
        let down = peek * (behind - i as f64);
        Rect::new(main.right() + area.gap, room.y + down, widths[1], room.height - peek * behind)
    };
    std::iter::once(main).chain((0..count - 1).map(card)).collect()
}

// ---- A room's own arrangement

const UNITS: i64 = 12;
/// A window's part of a grid of 12 by 12.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Cell {
    pub column: i64,
    pub columns: i64,
    pub row: i64,
    pub rows: i64,
}
impl Cell {
    pub const fn new(column: i64, columns: i64, row: i64, rows: i64) -> Self {
        Self { column, columns, row, rows }
    }
    /// In the grid and not empty, whatever was stored.
    pub fn is_valid(&self) -> bool {
        let line = |at: i64, length: i64| (0..UNITS).contains(&at) && length > 0 && length <= UNITS - at;
        line(self.column, self.columns) && line(self.row, self.rows)
    }
    fn overlaps(&self, o: &Cell) -> bool {
        self.column < o.column + o.columns
            && o.column < self.column + self.columns
            && self.row < o.row + o.rows
            && o.row < self.row + self.rows
    }
}
/// None when windows overlap or one is too small: a cascade is no grid.
pub fn cells(frames: &[Rect], area: &Area) -> Option<Vec<Cell>> {
    let room = area.canvas;
    let is_finite = |r: &Rect| [r.x, r.y, r.right(), r.bottom()].iter().all(|v| v.is_finite());
    if !is_finite(&room) || room.is_empty() || !frames.iter().all(is_finite) {
        return None;
    }
    let snap = |at: f64, start: f64, length: f64| ((at - start) / length * UNITS as f64).round().clamp(0.0, UNITS as f64) as i64;
    let mut out: Vec<Cell> = vec![];
    for f in frames {
        let (column, row) = (snap(f.x, room.x, room.width), snap(f.y, room.y, room.height));
        let cell = Cell {
            column,
            columns: snap(f.right(), room.x, room.width) - column,
            row,
            rows: snap(f.bottom(), room.y, room.height) - row,
        };
        if cell.columns < 1 || cell.rows < 1 || out.iter().any(|o| o.overlaps(&cell)) {
            return None;
        }
        out.push(cell);
    }
    Some(filling_holes(&out))
}
/// Grows each window into the empty space beside it, so that loose dragging leaves no hole.
pub fn filling_holes(cells: &[Cell]) -> Vec<Cell> {
    let mut all = cells.to_vec();
    if !all.iter().all(Cell::is_valid) {
        return all;
    }
    let mut grew = true;
    while grew {
        grew = false;
        for i in 0..all.len() {
            // One side at a time, each from what the last one made of it, or a corner could be taken twice.
            for side in 0..4 {
                let c = all[i];
                let larger = match side {
                    0 => Cell { column: c.column - 1, columns: c.columns + 1, ..c },
                    1 => Cell { columns: c.columns + 1, ..c },
                    2 => Cell { row: c.row - 1, rows: c.rows + 1, ..c },
                    _ => Cell { rows: c.rows + 1, ..c },
                };
                if larger.is_valid() && !all.iter().enumerate().any(|(j, o)| j != i && o.overlaps(&larger)) {
                    all[i] = larger;
                    grew = true;
                }
            }
        }
    }
    all
}
/// None for cells that make no grid. A window that won't shrink widens its columns.
pub fn grid_frames(cells: &[Cell], area: &Area, minimums: &[Size]) -> Option<Vec<Rect>> {
    if !cells.iter().all(Cell::is_valid) {
        return None;
    }
    let (room, gap) = (area.canvas, area.gap);
    let cells = filling_holes(cells);
    let (mut across, mut down) = ([0.0; UNITS as usize], [0.0; UNITS as usize]);
    let claim = |line: &mut [f64; UNITS as usize], at: i64, length: i64, least: f64| {
        let each = (least - gap * (length as f64 - 1.0)) / length as f64;
        line[at as usize..(at + length) as usize].iter_mut().for_each(|v| *v = each.max(*v));
    };
    for (c, m) in cells.iter().zip(padded(minimums, cells.len())) {
        claim(&mut across, c.column, c.columns, m.0);
        claim(&mut down, c.row, c.rows, m.1);
    }
    let even = [1.0; UNITS as usize];
    let widths = distribute(room.width, gap, &across, &even);
    let heights = distribute(room.height, gap, &down, &even);
    let edge = |sizes: &[f64], start: f64, at: i64| start + sizes[..at as usize].iter().sum::<f64>() + gap * at as f64;
    let frame = |c: &Cell| {
        let (left, top) = (edge(&widths, room.x, c.column), edge(&heights, room.y, c.row));
        let right = edge(&widths, room.x, c.column + c.columns) - gap;
        let bottom = edge(&heights, room.y, c.row + c.rows) - gap;
        Rect::new(left, top, right - left, bottom - top).rounded()
    };
    Some(cells.iter().map(frame).collect())
}
/// The same, only as long as it can be used as it is.
pub(super) fn clean_grid(cells: &[Cell], area: &Area, minimums: &[Size]) -> Option<Vec<Rect>> {
    grid_frames(cells, area, minimums).filter(|f| is_clean(f, &area.canvas.inset(-1.0)))
}
