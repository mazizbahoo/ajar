//! Acrylic in any shape. DWM's own backdrop only fits a rectangle with its own corners, so the blurred
//! desktop is drawn by the compositor, one rounded visual per floating shape, behind the webview.

use windows::core::{Interface, Result, BOOL};
use windows::Foundation::TimeSpan;
use windows::System::DispatcherQueueController;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_HOSTBACKDROPBRUSH};
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::{
    CreateDispatcherQueueController, DispatcherQueueOptions, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT,
};
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shape {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub radius: f32,
}

struct Pane {
    visual: SpriteVisual,
    outline: CompositionRoundedRectangleGeometry,
}

pub struct Backdrop {
    window: HWND,
    /// Windows' effects may have come or gone since the brush was made.
    is_stale: bool,
    compositor: Compositor,
    _target: DesktopWindowTarget,
    root: ContainerVisual,
    brush: CompositionBrush,
    panes: Vec<Pane>,
}

const fn seconds(s: f64) -> TimeSpan {
    TimeSpan { Duration: (s * 10_000_000.0) as i64 }
}

/// The compositor needs a queue on its thread. One lasts as long as the app does.
fn ensure_queue() -> Result<()> {
    thread_local!(static QUEUE: std::cell::OnceCell<DispatcherQueueController> = const { std::cell::OnceCell::new() });
    QUEUE.with(|q| {
        if q.get().is_none() {
            let options = DispatcherQueueOptions {
                dwSize: size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                apartmentType: DQTAT_COM_NONE,
            };
            let _ = q.set(unsafe { CreateDispatcherQueueController(options) }?);
        }
        Ok(())
    })
}

/// Lets the window see what is behind it.
fn allow(window: HWND) -> Result<()> {
    let on = BOOL(1);
    unsafe { DwmSetWindowAttribute(window, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as *const _, size_of::<BOOL>() as u32) }
}

impl Backdrop {
    /// On the thread that owns `window`. An error means Windows refused, and the caller draws solid.
    pub fn new(window: HWND) -> Result<Self> {
        ensure_queue()?;
        allow(window)?;
        let compositor = Compositor::new()?;
        let interop: ICompositorDesktopInterop = compositor.cast()?;
        // Not topmost: beneath the webview, which is a child window.
        let target = unsafe { interop.CreateDesktopWindowTarget(window, false) }?;
        let root = compositor.CreateContainerVisual()?;
        root.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
        root.SetOpacity(0.0)?;
        target.SetRoot(&root)?;
        let brush = compositor.CreateHostBackdropBrush()?.cast()?;
        Ok(Self { window, is_stale: false, compositor, _target: target, root, brush, panes: vec![] })
    }

    /// A brush made while Windows' transparency was off shows black for good, also once it is on again.
    /// So every change of it asks for a new one, now and once more at the next show, when Windows is sure to be done.
    pub fn renew(&mut self) {
        self.is_stale = true;
        self.make_anew();
    }
    pub fn make_anew_if_stale(&mut self) {
        if std::mem::take(&mut self.is_stale) {
            self.make_anew();
        }
    }
    fn make_anew(&mut self) {
        let made = allow(self.window).and_then(|()| self.compositor.CreateHostBackdropBrush()?.cast::<CompositionBrush>());
        let Ok(brush) = made else { return };
        for pane in &self.panes {
            let _ = pane.visual.SetBrush(&brush);
        }
        self.brush = brush;
    }

    fn pane(&self) -> Result<Pane> {
        let visual = self.compositor.CreateSpriteVisual()?;
        visual.SetBrush(&self.brush)?;
        let outline = self.compositor.CreateRoundedRectangleGeometry()?;
        visual.SetClip(&self.compositor.CreateGeometricClipWithGeometry(&outline)?)?;
        self.root.Children()?.InsertAtTop(&visual)?;
        Ok(Pane { visual, outline })
    }
    fn place(pane: &Pane, s: Shape) -> Result<()> {
        let size = Vector2 { X: s.w, Y: s.h };
        pane.visual.SetOpacity(1.0)?;
        pane.visual.SetSize(size)?;
        pane.visual.SetOffset(Vector3 { X: s.x, Y: s.y, Z: 0.0 })?;
        pane.outline.SetSize(size)?;
        pane.outline.SetCornerRadius(Vector2 { X: s.radius, Y: s.radius })
    }

    /// Puts the glass exactly where the interface draws its floating shapes.
    pub fn shapes(&mut self, shapes: &[Shape]) -> Result<()> {
        while self.panes.len() < shapes.len() {
            self.panes.push(self.pane()?);
        }
        for (i, pane) in self.panes.iter().enumerate() {
            match shapes.get(i) {
                Some(s) => Self::place(pane, *s)?,
                None => pane.visual.SetOpacity(0.0)?,
            }
        }
        Ok(())
    }

    /// Fades the glass in step with the interface; 0 seconds lands at once. The curves are `palette.css`'s own.
    pub fn fade(&self, opacity: f32, duration: f64) -> Result<()> {
        if duration <= 0.0 {
            self.root.StopAnimation(&"Opacity".into())?;
            return self.root.SetOpacity(opacity);
        }
        let fade = self.compositor.CreateScalarKeyFrameAnimation()?;
        let (from, to) = if opacity > 0.0 { ((0.2, 0.0), (0.0, 1.0)) } else { ((0.4, 0.0), (1.0, 1.0)) };
        let v = |(x, y): (f32, f32)| Vector2 { X: x, Y: y };
        let ease = self.compositor.CreateCubicBezierEasingFunction(v(from), v(to))?;
        fade.InsertKeyFrameWithEasingFunction(1.0, opacity, &ease)?;
        fade.SetDuration(seconds(duration))?;
        self.root.StartAnimation(&"Opacity".into(), &fade)
    }
}
