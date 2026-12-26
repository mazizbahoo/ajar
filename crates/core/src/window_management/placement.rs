//! Every frame the window commands produce.

use super::{Rect, WindowCycle};
use crate::launcher::WindowCommand as C;

/// Growing, shrinking and the four nudges go by this part of the screen.
const STEP: f64 = 0.05;
const ALMOST: f64 = 0.9;
const REASONABLE: f64 = 0.6;
/// 60% of a very large display is no reasonable size for a window.
const REASONABLE_MAX: (f64, f64) = (1025.0, 900.0);
const SIZE_CYCLE: [f64; 3] = [0.5, THIRD, 2.0 / 3.0];
const THIRD: f64 = 1.0 / 3.0;
/// The gaps Settings offers.
pub const GAP_RANGE: std::ops::RangeInclusive<i64> = 0..=64;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Screen {
    pub id: i64,
    pub frame: Rect,
    /// Without the taskbar.
    pub visible: Rect,
    /// Pixels to a point. Sizes given in points grow by it; what is a part of the screen does not need it.
    pub scale: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align { Min, Center, Max }
/// Where a window that refused to shrink sits in its slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Anchor {
    pub horizontal: Align,
    pub vertical: Align,
}
impl Anchor {
    pub const TOP_LEADING: Self = Self::new(Align::Min, Align::Min);
    pub const CENTERED: Self = Self::new(Align::Center, Align::Center);
    pub const fn new(horizontal: Align, vertical: Align) -> Self {
        Self { horizontal, vertical }
    }
    pub fn place(self, width: f64, height: f64, slot: &Rect) -> Rect {
        let origin = |align, start: f64, room: f64, length: f64| match align {
            Align::Min => start,
            Align::Center => start + (room - length) / 2.0,
            Align::Max => start + room - length,
        };
        let x = origin(self.horizontal, slot.x, slot.width, width);
        Rect::new(x, origin(self.vertical, slot.y, slot.height, height), width, height)
    }
}

#[derive(Debug, Clone)]
pub struct Input<'a> {
    pub command: C,
    pub window: Rect,
    pub screens: &'a [Screen],
    /// In points.
    pub gap: f64,
    /// How far the cycle is, which only the memory knows.
    pub step: i64,
    pub cycle: WindowCycle,
    /// Where the chain began. None, or a display since unplugged, means the window's own.
    pub origin_screen: Option<i64>,
    pub restore: Option<Rect>,
    /// The tile that placed the window last, so a move to another display makes it that tile again.
    pub last_tile: Option<C>,
    pub wraps_displays: bool,
    /// Off, a move to another display keeps the window's size in points.
    pub keeps_proportions: bool,
}
impl<'a> Input<'a> {
    pub fn new(command: C, window: Rect, screens: &'a [Screen]) -> Self {
        Self {
            command,
            window,
            screens,
            gap: 0.0,
            step: 0,
            cycle: WindowCycle::Off,
            origin_screen: None,
            restore: None,
            last_tile: None,
            wraps_displays: true,
            keeps_proportions: true,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub frame: Rect,
    pub screen: i64,
    pub anchor: Anchor,
    pub resizes: bool,
    /// The tile the window is from now on.
    pub tile: Option<C>,
}

/// Where the window goes, or None when nothing may be touched.
pub fn placement(input: &Input) -> Option<Placement> {
    let tile = match input.command {
        C::NextDisplay | C::PreviousDisplay => input.last_tile.filter(|_| input.keeps_proportions),
        command => Some(command),
    };
    geometry(input).map(|p| Placement { tile: tile.filter(|t| is_tile(*t)), ..p })
}

fn geometry(input: &Input) -> Option<Placement> {
    match input.command {
        C::ToggleFullscreen | C::PreviousSpace | C::NextSpace => return None,
        C::Restore => return restore(input),
        _ => {}
    }
    let host = screen_of(&input.window, input.screens).filter(|s| !s.visible.is_empty())?;
    if matches!(input.command, C::NextDisplay | C::PreviousDisplay) {
        return to_display(input, host);
    }
    let length = cycle_length(input.command, input.screens, input.cycle) as i64;
    // A command that doesn't cycle has a length of one, so an old step can't reach it.
    let step = input.step.rem_euclid(length);
    if let Some(half) = Half::of(input.command) {
        return Some(half_placement(input, half, host, step));
    }
    let base = match input.command {
        C::CenterHalf => Some(centered(SIZE_CYCLE[step as usize])),
        command => fractions(command),
    };
    if let Some(base) = base {
        return Some(on_grid(base.oriented(input.command, host), host, input.gap));
    }

    let canvas = canvas(&host.visible, gap_on(input.gap, host));
    if canvas.is_empty() {
        return None;
    }
    let now = input.window;
    let placed = |frame: Rect, anchor| Some(Placement { frame, screen: host.id, anchor, resizes: true, tile: None });
    let middle = |w, h| placed(Anchor::CENTERED.place(w, h, &canvas).rounded(), Anchor::CENTERED);
    let part = |p: f64| (canvas.width * p, canvas.height * p);
    match input.command {
        C::Maximize => placed(canvas, Anchor::TOP_LEADING),
        C::AlmostMaximize => middle(part(ALMOST).0, part(ALMOST).1),
        C::ReasonableSize => {
            let (w, h) = part(REASONABLE);
            middle(w.min(REASONABLE_MAX.0 * host.scale), h.min(REASONABLE_MAX.1 * host.scale))
        }
        // The other axis is kept but brought back onto the display.
        C::MaximizeHeight => {
            placed(Rect { y: canvas.y, height: canvas.height, ..now }.clamped(&canvas).rounded(), Anchor::TOP_LEADING)
        }
        C::MaximizeWidth => {
            placed(Rect { x: canvas.x, width: canvas.width, ..now }.clamped(&canvas).rounded(), Anchor::TOP_LEADING)
        }
        C::Center => middle(now.width.min(canvas.width), now.height.min(canvas.height)),
        C::MakeLarger => placed(resized(&now, &canvas, 1.0, host.scale), Anchor::CENTERED),
        C::MakeSmaller => placed(resized(&now, &canvas, -1.0, host.scale), Anchor::CENTERED),
        _ if now.is_empty() => None,
        command => {
            let frame = shifted(now, &canvas, command);
            placed(frame, Anchor::TOP_LEADING).map(|p| Placement { resizes: false, ..p })
        }
    }
}

/// The display a window is on: the one that shows most of it, else the one with its middle.
pub fn screen_of<'a>(frame: &Rect, screens: &'a [Screen]) -> Option<&'a Screen> {
    let mut best: (Option<&Screen>, f64) = (None, 0.0);
    for s in screens {
        let area = s.frame.overlap(frame).area();
        if area > best.1 {
            best = (Some(s), area);
        }
    }
    let middle = || screens.iter().find(|s| s.frame.contains_point(frame.mid_x(), frame.mid_y()));
    best.0.or_else(middle).or(screens.first())
}
/// From left to right, then from top to bottom, however Windows lists them.
pub fn ordered(screens: &[Screen]) -> Vec<&Screen> {
    let mut all: Vec<&Screen> = screens.iter().collect();
    all.sort_by(|a, b| a.frame.x.total_cmp(&b.frame.x).then(a.frame.y.total_cmp(&b.frame.y)));
    all
}

fn to_display(input: &Input, host: &Screen) -> Option<Placement> {
    let strip = ordered(input.screens);
    let index = strip.iter().position(|s| s.id == host.id)? as i64;
    let next = index + if input.command == C::NextDisplay { 1 } else { -1 };
    let count = strip.len() as i64;
    if count < 2 || !input.wraps_displays && !(0..count).contains(&next) {
        return None;
    }
    let to = strip[next.rem_euclid(count) as usize];
    let frame = moved(input, host, to);
    Some(Placement { frame, screen: to.id, anchor: Anchor::CENTERED, resizes: true, tile: None })
}
fn moved(input: &Input, from: &Screen, to: &Screen) -> Rect {
    let w = input.window;
    let source = canvas(&from.visible, gap_on(input.gap, from));
    let target = canvas(&to.visible, gap_on(input.gap, to));
    let fitted = |x, y, width: f64, height: f64| {
        Rect::new(x, y, width.min(to.visible.width), height.min(to.visible.height)).clamped(&to.visible).rounded()
    };
    if !input.keeps_proportions {
        let by = to.scale / from.scale;
        return fitted(target.x + (w.x - source.x) * by, target.y + (w.y - source.y) * by, w.width * by, w.height * by);
    }
    // The same tile again is exact, where scaling it would only come close.
    if let Some((tile, base)) = input.last_tile.and_then(|t| Some((t, fractions(t)?))) {
        return on_grid(base.oriented(tile, to), to, input.gap).frame;
    }
    if source.is_empty() {
        return w;
    }
    let (across, down) = (target.width / source.width, target.height / source.height);
    fitted(target.x + (w.x - source.x) * across, target.y + (w.y - source.y) * down, w.width * across, w.height * down)
}

fn restore(input: &Input) -> Option<Placement> {
    let back = input.restore?;
    let host = screen_of(&back, input.screens)?;
    let seen = host.visible.overlap(&back);
    // One that would come back out of sight comes to the middle instead.
    let frame = if seen.width < 40.0 * host.scale || seen.height < 40.0 * host.scale {
        Anchor::CENTERED.place(back.width, back.height, &host.visible).clamped(&host.visible).rounded()
    } else {
        back
    };
    Some(Placement { frame, screen: host.id, anchor: Anchor::CENTERED, resizes: true, tile: None })
}

#[derive(Clone, Copy)]
struct Fractions {
    x: (f64, f64),
    y: (f64, f64),
    anchor: Anchor,
}
impl Fractions {
    /// What is named by its order, not its side, stacks from top to bottom on an upright screen.
    fn oriented(self, command: C, on: &Screen) -> Self {
        let turns = matches!(
            command,
            C::FirstThreeFourths
                | C::LastThreeFourths
                | C::FirstThird
                | C::CenterThird
                | C::LastThird
                | C::FirstTwoThirds
                | C::LastTwoThirds
                | C::CenterHalf
                | C::CenterTwoThirds
        );
        // The whole display decides, so a taskbar at the side never turns it.
        if !turns || on.frame.height <= on.frame.width {
            return self;
        }
        Self { x: self.y, y: self.x, anchor: Anchor::new(self.anchor.vertical, self.anchor.horizontal) }
    }
}

#[derive(Clone, Copy)]
struct Half {
    is_horizontal: bool,
    leads: bool,
}
impl Half {
    fn of(command: C) -> Option<Self> {
        let (is_horizontal, leads) = match command {
            C::LeftHalf => (true, true),
            C::RightHalf => (true, false),
            C::TopHalf => (false, true),
            C::BottomHalf => (false, false),
            _ => return None,
        };
        Some(Self { is_horizontal, leads })
    }
    fn fractions(self, part: f64) -> Fractions {
        let (span, along) = if self.leads { ((0.0, part), Align::Min) } else { ((1.0 - part, 1.0), Align::Max) };
        if self.is_horizontal {
            Fractions { x: span, y: (0.0, 1.0), anchor: Anchor::new(along, Align::Min) }
        } else {
            Fractions { x: (0.0, 1.0), y: span, anchor: Anchor::new(Align::Min, along) }
        }
    }
}

/// Presses until the chain starts over; one when the command doesn't cycle.
pub fn cycle_length(command: C, screens: &[Screen], cycle: WindowCycle) -> usize {
    let half = Half::of(command).is_some();
    match cycle {
        WindowCycle::Sizes if half || command == C::CenterHalf => SIZE_CYCLE.len(),
        // One display does nothing, rather than flip the window in place.
        WindowCycle::Displays if half && screens.len() > 1 => screens.len() * 2,
        _ => 1,
    }
}
fn half_placement(input: &Input, half: Half, host: &Screen, step: i64) -> Placement {
    if input.cycle != WindowCycle::Displays {
        return on_grid(half.fractions(SIZE_CYCLE[step as usize]), host, input.gap);
    }
    let strip = ordered(input.screens);
    let at = |id: i64| strip.iter().position(|s| s.id == id);
    // In the middle of a chain the window is on another display already, so its own would count twice.
    let origin = input.origin_screen.and_then(at).or_else(|| at(host.id)).filter(|_| strip.len() > 1);
    let Some(origin) = origin else { return on_grid(half.fractions(0.5), host, input.gap) };
    // Left and Top walk backwards, so one shortcut sweeps the whole desktop.
    let walked = if half.leads { -step } else { 1 + step };
    let slot = (origin as i64 * 2 + walked).rem_euclid(strip.len() as i64 * 2) as usize;
    on_grid(Half { leads: slot % 2 == 0, ..half }.fractions(0.5), strip[slot / 2], input.gap)
}
fn on_grid(f: Fractions, screen: &Screen, gap: f64) -> Placement {
    let frame = tile(&screen.visible, f.x, f.y, gap_on(gap, screen));
    Placement { frame, screen: screen.id, anchor: f.anchor, resizes: true, tile: None }
}
fn centered(part: f64) -> Fractions {
    Fractions { x: ((1.0 - part) / 2.0, (1.0 + part) / 2.0), y: (0.0, 1.0), anchor: Anchor::new(Align::Center, Align::Min) }
}
fn fractions(command: C) -> Option<Fractions> {
    use Align::{Center, Max, Min};
    if let Some(half) = Half::of(command) {
        return Some(half.fractions(0.5));
    }
    const ALL: (f64, f64) = (0.0, 1.0);
    const FIRST: (f64, f64) = (0.0, 0.5);
    const LAST: (f64, f64) = (0.5, 1.0);
    let (x, y, horizontal, vertical) = match command {
        C::TopLeftQuarter => (FIRST, FIRST, Min, Min),
        C::TopRightQuarter => (LAST, FIRST, Max, Min),
        C::BottomLeftQuarter => (FIRST, LAST, Min, Max),
        C::BottomRightQuarter => (LAST, LAST, Max, Max),
        C::FirstThreeFourths => ((0.0, 0.75), ALL, Min, Min),
        C::LastThreeFourths => ((0.25, 1.0), ALL, Max, Min),
        C::FirstThird => ((0.0, THIRD), ALL, Min, Min),
        C::CenterThird => ((THIRD, 2.0 / 3.0), ALL, Center, Min),
        C::LastThird => ((2.0 / 3.0, 1.0), ALL, Max, Min),
        C::FirstTwoThirds => ((0.0, 2.0 / 3.0), ALL, Min, Min),
        C::LastTwoThirds => ((THIRD, 1.0), ALL, Max, Min),
        C::CenterHalf => return Some(centered(0.5)),
        C::CenterTwoThirds => ((THIRD / 2.0, 1.0 - THIRD / 2.0), ALL, Center, Min),
        _ => return None,
    };
    Some(Fractions { x, y, anchor: Anchor::new(horizontal, vertical) })
}
pub fn is_tile(command: C) -> bool {
    fractions(command).is_some()
}

/// An edge on the screen's border takes the whole gap and one between tiles half of it, so any two leave one gap.
pub fn tile(visible: &Rect, x: (f64, f64), y: (f64, f64), gap: f64) -> Rect {
    let first = |f: f64| if f == 0.0 { gap } else { gap / 2.0 };
    let last = |f: f64| if f == 1.0 { gap } else { gap / 2.0 };
    let left = visible.x + x.0 * visible.width + first(x.0);
    let right = visible.x + x.1 * visible.width - last(x.1);
    let top = visible.y + y.0 * visible.height + first(y.0);
    let bottom = visible.y + y.1 * visible.height - last(y.1);
    Rect::new(left, top, (right - left).max(1.0), (bottom - top).max(1.0)).rounded()
}
/// The room for what is not on the grid: the whole gap on every side.
pub fn canvas(visible: &Rect, gap: f64) -> Rect {
    visible.inset(gap).rounded()
}
/// One wider than the screen would leave no window at all.
pub fn sanitized_gap(gap: f64, visible: &Rect) -> f64 {
    if !gap.is_finite() || gap <= 0.0 || visible.is_empty() {
        return 0.0;
    }
    gap.min(visible.width.min(visible.height) / 10.0)
}
pub fn gap_on(gap: f64, screen: &Screen) -> f64 {
    sanitized_gap(gap * screen.scale, &screen.visible)
}

/// About its middle, by a part of the screen and not of the window, so growing undoes shrinking exactly.
fn resized(frame: &Rect, canvas: &Rect, direction: f64, scale: f64) -> Rect {
    // Even, so each edge moves by a whole pixel.
    let step = |room: f64| ((room * STEP / 2.0).round() * 2.0).max(2.0);
    let sized = |now: f64, room: f64, least: f64| {
        let least = room.min((least * scale).max(room * 0.15));
        room.min(least.max(now + direction * step(room)))
    };
    let (width, height) = (sized(frame.width, canvas.width, 200.0), sized(frame.height, canvas.height, 150.0));
    let (x, y) = (frame.x - (width - frame.width) / 2.0, frame.y - (height - frame.height) / 2.0);
    Rect::new(x, y, width, height).clamped(canvas).rounded()
}
fn shifted(mut frame: Rect, canvas: &Rect, command: C) -> Rect {
    let (dx, dy) = ((canvas.width * STEP).round(), (canvas.height * STEP).round());
    match command {
        C::MoveLeft => frame.x -= dx,
        C::MoveRight => frame.x += dx,
        C::MoveUp => frame.y -= dy,
        C::MoveDown => frame.y += dy,
        C::MoveToLeftEdge => frame.x = canvas.x,
        C::MoveToRightEdge => frame.x = canvas.right() - frame.width,
        C::MoveToTopEdge => frame.y = canvas.y,
        C::MoveToBottomEdge => frame.y = canvas.bottom() - frame.height,
        _ => {}
    }
    frame.clamped(canvas).rounded()
}
