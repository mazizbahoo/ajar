//! Glass in any shape, behind the webview: one rounded piece per floating shape, drawn by the compositor.
//!
//! The blur is our own. Each kind that Windows offers comes out plain black where its compositor holds effects to be
//! too much for the graphics card, and it tells no program that it does so. A picture of what is behind works everywhere.

use ajar_core::blur::blur;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use windows::core::{IUnknown, Interface, Result};
use windows::Foundation::{Size, TimeSpan};
use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::System::DispatcherQueueController;
use windows::Win32::Foundation::{E_FAIL, HMODULE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::WinRT::Composition::{ICompositionDrawingSurfaceInterop, ICompositorDesktopInterop, ICompositorInterop};
use windows::Win32::System::WinRT::{
    CreateDispatcherQueueController, DispatcherQueueOptions, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;
use windows_numerics::{Matrix3x2, Vector2, Vector3};

/// The picture is this much smaller than the desktop. The blur leaves nothing finer in it.
const SMALLER: i32 = 4;
/// How far each of the three blurs reaches in that picture, at 100 %. As soft as the original: shapes stay shapes.
const REACH: f64 = 3.0;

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
    brush: CompositionSurfaceBrush,
}

/// Where the picture lies under each pane, so that it stands still while the window moves over it.
#[derive(Default)]
struct Places {
    /// The desktop's upper left corner, on the screen.
    origin: Cell<(i32, i32)>,
    panes: RefCell<Vec<(CompositionSurfaceBrush, f32, f32)>>,
}
impl Places {
    fn follow(&self, window: HWND) {
        let mut at = POINT::default();
        if !unsafe { ClientToScreen(window, &mut at) }.as_bool() {
            return;
        }
        let (x, y) = self.origin.get();
        let scale = SMALLER as f32;
        for (brush, left, top) in self.panes.borrow().iter() {
            let to = Matrix3x2 { M11: scale, M12: 0.0, M21: 0.0, M22: scale, M31: (x - at.x) as f32 - left, M32: (y - at.y) as f32 - top };
            let _ = brush.SetTransformMatrix(to);
        }
    }
}
/// Hears of each move, whoever caused it.
unsafe extern "system" fn moved(window: HWND, message: u32, w: WPARAM, l: LPARAM, id: usize, places: usize) -> LRESULT {
    let places = places as *const Places;
    let answer = unsafe { DefSubclassProc(window, message, w, l) };
    match message {
        WM_WINDOWPOSCHANGED => unsafe { &*places }.follow(window),
        WM_NCDESTROY => unsafe {
            let _ = RemoveWindowSubclass(window, Some(moved), id);
            drop(Rc::from_raw(places));
        },
        _ => {}
    }
    answer
}

/// What is on all displays, small and blurred.
struct Picture {
    pixels: Vec<u8>,
    width: i32,
    height: i32,
    origin: (i32, i32),
}
impl Picture {
    fn take(reach: usize) -> Result<Self> {
        let of = |m| unsafe { GetSystemMetrics(m) };
        let origin = (of(SM_XVIRTUALSCREEN), of(SM_YVIRTUALSCREEN));
        let (w, h) = (of(SM_CXVIRTUALSCREEN), of(SM_CYVIRTUALSCREEN));
        let (width, height) = ((w / SMALLER).max(1), (h / SMALLER).max(1));
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        let header = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            // The top row first.
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        };
        let is_taken = unsafe {
            let screen = GetDC(None);
            let memory = CreateCompatibleDC(Some(screen));
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(Some(screen), &BITMAPINFO { bmiHeader: header, ..Default::default() }, DIB_RGB_COLORS, &mut bits, None, 0);
            let is_taken = bitmap.is_ok_and(|bitmap| {
                let before = SelectObject(memory, bitmap.into());
                SetStretchBltMode(memory, HALFTONE);
                let _ = SetBrushOrgEx(memory, 0, 0, None);
                let (all_w, all_h) = (width * SMALLER, height * SMALLER);
                let is_taken = StretchBlt(memory, 0, 0, width, height, Some(screen), origin.0, origin.1, all_w, all_h, SRCCOPY).as_bool();
                let _ = GdiFlush();
                std::ptr::copy_nonoverlapping(bits as *const u8, pixels.as_mut_ptr(), pixels.len());
                SelectObject(memory, before);
                let _ = DeleteObject(bitmap.into());
                is_taken
            });
            let _ = DeleteDC(memory);
            ReleaseDC(None, screen);
            is_taken
        };
        if !is_taken {
            return Err(E_FAIL.into());
        }
        blur(&mut pixels, width as usize, height as usize, reach);
        Ok(Self { pixels, width, height, origin })
    }
}

/// Carries the picture over to the compositor.
struct Canvas {
    context: ID3D11DeviceContext,
    graphics: CompositionGraphicsDevice,
    surface: Option<(CompositionDrawingSurface, i32, i32)>,
}
impl Canvas {
    fn new(compositor: &Compositor) -> Result<Self> {
        let make = |kind| {
            let (mut device, mut context) = (None, None);
            unsafe {
                D3D11CreateDevice(None, kind, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context))
            }?;
            device.zip(context).ok_or_else(|| windows::core::Error::from(E_FAIL))
        };
        let (device, context) = make(D3D_DRIVER_TYPE_HARDWARE).or_else(|_| make(D3D_DRIVER_TYPE_WARP))?;
        let interop: ICompositorInterop = compositor.cast()?;
        let graphics = unsafe { interop.CreateGraphicsDevice(&device.cast::<IUnknown>()?) }?;
        Ok(Self { context, graphics, surface: None })
    }
    fn draw(&mut self, p: &Picture) -> Result<CompositionDrawingSurface> {
        if self.surface.as_ref().is_none_or(|(_, w, h)| (*w, *h) != (p.width, p.height)) {
            let size = Size { Width: p.width as f32, Height: p.height as f32 };
            let made = self.graphics.CreateDrawingSurface(size, DirectXPixelFormat::B8G8R8A8UIntNormalized, DirectXAlphaMode::Premultiplied)?;
            self.surface = Some((made, p.width, p.height));
        }
        let Some((surface, ..)) = &self.surface else { return Err(E_FAIL.into()) };
        let interop: ICompositionDrawingSurfaceInterop = surface.cast()?;
        unsafe {
            // It may be part of a larger texture.
            let mut at = POINT::default();
            let texture: ID3D11Texture2D = interop.BeginDraw(None, &mut at)?;
            let (left, top) = (at.x as u32, at.y as u32);
            let part = D3D11_BOX { left, top, front: 0, right: left + p.width as u32, bottom: top + p.height as u32, back: 1 };
            self.context.UpdateSubresource(&texture, 0, Some(&part), p.pixels.as_ptr() as _, p.width as u32 * 4, 0);
            interop.EndDraw()?;
        }
        Ok(surface.clone())
    }
}

pub struct Backdrop {
    window: HWND,
    compositor: Compositor,
    _target: DesktopWindowTarget,
    root: ContainerVisual,
    canvas: Option<Canvas>,
    surface: Option<CompositionDrawingSurface>,
    panes: Vec<Pane>,
    places: Rc<Places>,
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

/// While it lives, pictures of the screen show what is behind these windows. On the screen itself nothing changes.
struct Unseen(Vec<HWND>);
impl Unseen {
    fn new(windows: impl IntoIterator<Item = HWND>) -> Self {
        let left_out = |w: &HWND| unsafe { IsWindowVisible(*w).as_bool() && SetWindowDisplayAffinity(*w, WDA_EXCLUDEFROMCAPTURE).is_ok() };
        let windows: Vec<HWND> = windows.into_iter().filter(left_out).collect();
        if !windows.is_empty() {
            // One frame may be on its way already.
            for _ in 0..2 {
                let _ = unsafe { DwmFlush() };
            }
        }
        Self(windows)
    }
}
impl Drop for Unseen {
    fn drop(&mut self) {
        for w in &self.0 {
            let _ = unsafe { SetWindowDisplayAffinity(*w, WDA_NONE) };
        }
    }
}

impl Backdrop {
    /// On the thread that owns `window`. An error means there is no way to draw, and nothing lies behind the page.
    pub fn new(window: HWND) -> Result<Self> {
        ensure_queue()?;
        let compositor = Compositor::new()?;
        let interop: ICompositorDesktopInterop = compositor.cast()?;
        // Not topmost: beneath the webview, which is a child window.
        let target = unsafe { interop.CreateDesktopWindowTarget(window, false) }?;
        let root = compositor.CreateContainerVisual()?;
        root.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
        root.SetOpacity(0.0)?;
        target.SetRoot(&root)?;
        let canvas = Some(Canvas::new(&compositor)?);
        let places = Rc::new(Places::default());
        let shared = Rc::into_raw(places.clone());
        if !unsafe { SetWindowSubclass(window, Some(moved), 1, shared as usize) }.as_bool() {
            drop(unsafe { Rc::from_raw(shared) });
            return Err(E_FAIL.into());
        }
        Ok(Self { window, compositor, _target: target, root, canvas, surface: None, panes: vec![], places })
    }

    /// Takes a new picture of what is behind the window, and behind `above` too, if there is one that covers it.
    /// Best before the window shows: later it costs two frames.
    pub fn look_behind(&mut self, above: Option<HWND>) {
        let reach = REACH * f64::from(unsafe { GetDpiForWindow(self.window) }.max(96)) / 96.0;
        let taken = {
            let _unseen = Unseen::new([self.window].into_iter().chain(above));
            Picture::take(reach.round() as usize)
        };
        let Ok(picture) = taken else { return };
        // The graphics card may have been reset since; then once more with a new one.
        let drawn = self.draw(&picture).or_else(|_| {
            self.canvas = None;
            self.draw(&picture)
        });
        let Ok(surface) = drawn else { return };
        for pane in &self.panes {
            let _ = pane.brush.SetSurface(&surface);
        }
        self.surface = Some(surface);
        self.places.origin.set(picture.origin);
        self.places.follow(self.window);
    }
    fn draw(&mut self, picture: &Picture) -> Result<CompositionDrawingSurface> {
        if self.canvas.is_none() {
            self.canvas = Some(Canvas::new(&self.compositor)?);
        }
        self.canvas.as_mut().map_or_else(|| Err(E_FAIL.into()), |c| c.draw(picture))
    }

    fn pane(&self) -> Result<Pane> {
        let visual = self.compositor.CreateSpriteVisual()?;
        let brush = self.compositor.CreateSurfaceBrush()?;
        brush.SetStretch(CompositionStretch::None)?;
        brush.SetHorizontalAlignmentRatio(0.0)?;
        brush.SetVerticalAlignmentRatio(0.0)?;
        brush.SetBitmapInterpolationMode(CompositionBitmapInterpolationMode::Linear)?;
        if let Some(surface) = &self.surface {
            brush.SetSurface(surface)?;
        }
        visual.SetBrush(&brush)?;
        let outline = self.compositor.CreateRoundedRectangleGeometry()?;
        visual.SetClip(&self.compositor.CreateGeometricClipWithGeometry(&outline)?)?;
        self.root.Children()?.InsertAtTop(&visual)?;
        Ok(Pane { visual, outline, brush })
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
        *self.places.panes.borrow_mut() = self.panes.iter().zip(shapes).map(|(p, s)| (p.brush.clone(), s.x, s.y)).collect();
        self.places.follow(self.window);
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
