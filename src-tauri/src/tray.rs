use crate::art::{TRAY_DARK, TRAY_LIGHT};
use crate::shell::Shell;
use ajar_app::ai::gauge::Gauge;
use ajar_app::calendar::icon::TrayIcon as Meeting;
use ajar_app::extensions::{TrayItem, TrayMenu};
use ajar_app::flyout::Kind;
use ajar_core::brand;
use ajar_core::l10n::{self, tr};
use ajar_core::launcher::CommandId;
use std::collections::HashMap;
use std::sync::Arc;
use tauri::image::Image;
use tauri::menu::{IsMenuItem, Menu, MenuBuilder, MenuItemBuilder, PredefinedMenuItem, SubmenuBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::AppHandle;
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSMICON};

const NOTES_LIGHT: &[u8] = include_bytes!("../icons/notes-light.ico");
const NOTES_DARK: &[u8] = include_bytes!("../icons/notes-dark.ico");

/// The glyph's own shade is in the file's name: light ink for a dark taskbar.
fn icon(taskbar_dark: bool) -> Image<'static> {
    Image::from_bytes(if taskbar_dark { TRAY_LIGHT } else { TRAY_DARK }).expect("the tray icon is part of the program")
}

pub fn create(app: &AppHandle, shell: &Arc<Shell>, taskbar_dark: bool) -> tauri::Result<TrayIcon> {
    let item = |id: &str, title: &str| MenuItemBuilder::with_id(id, title).build(app);
    let command = |c: CommandId| l10n::name(c.name());
    let menu = MenuBuilder::new(app)
        .items(&[&item("open", &ajar_core::tr!("Open %@", brand::NAME))?, &item("clipboard", &command(CommandId::ClipboardHistory))?])
        .separator()
        .items(&[&item("updates", &ajar_core::tr!("Check for Updates…"))?, &item("settings", &ajar_core::tr!("Settings…"))?, &item("about", &command(CommandId::About))?])
        .separator()
        .item(&item("quit", &command(CommandId::Quit))?)
        .build()?;
    let (on_menu, on_click) = (shell.clone(), shell.clone());
    TrayIconBuilder::with_id("main")
        .icon(icon(taskbar_dark))
        .tooltip(brand::NAME)
        .menu(&menu)
        // Windows habit: a click opens, a right click offers the menu.
        .show_menu_on_left_click(false)
        .on_menu_event(move |_, event| {
            if let Some((id, path)) = event.id().as_ref().strip_prefix(CHOSEN).and_then(|c| c.split_once('#')) {
                let (id, path) = (id.to_owned(), path.split('.').filter_map(|n| n.parse().ok()).collect::<Vec<usize>>());
                return on_menu.later(move |app| app.with(|c| c.tray_chosen(&id, &path)));
            }
            let command = match event.id().as_ref() {
                "notes.create" => CommandId::CreateNote,
                "notes.search" => CommandId::SearchNotes,
                "clipboard" => CommandId::ClipboardHistory,
                "settings" => CommandId::Settings,
                "about" => CommandId::About,
                "updates" => CommandId::CheckForUpdates,
                "quit" => CommandId::Quit,
                _ => return on_menu.later(|app| app.show_launcher()),
            };
            on_menu.later(move |app| app.with(|c| c.run_command(command)));
        })
        .on_tray_icon_event(move |_, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                on_click.later(|app| app.show_launcher());
            }
        })
        .build(app)
}

/// The notes' own icon: a click shows them, a right click makes one or looks for one.
pub fn create_notes(app: &AppHandle, shell: &Arc<Shell>, taskbar_dark: bool) -> tauri::Result<TrayIcon> {
    let item = |id: &str, command: CommandId| MenuItemBuilder::with_id(id, tr(command.name())).build(app);
    // The menus of all icons report to the one handler, which the main icon has.
    let menu = MenuBuilder::new(app).items(&[&item("notes.create", CommandId::CreateNote)?, &item("notes.search", CommandId::SearchNotes)?]).build()?;
    let on_click = shell.clone();
    TrayIconBuilder::with_id("notes")
        .icon(notes_icon(taskbar_dark))
        .tooltip(tr("Notes"))
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(move |_, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                on_click.later(|app| app.with(|c| c.run_command(CommandId::ShowNotes)));
            }
        })
        .build(app)
}
pub fn notes_icon(taskbar_dark: bool) -> Image<'static> {
    Image::from_bytes(if taskbar_dark { NOTES_LIGHT } else { NOTES_DARK }).expect("the notes icon is part of the program")
}

pub fn follow_taskbar(tray: &TrayIcon, taskbar_dark: bool) {
    let _ = tray.set_icon(Some(icon(taskbar_dark)));
}

/// The ring that fills as an AI plan is used. A click of either button opens its panel.
pub fn create_usage(app: &AppHandle, shell: &Arc<Shell>, gauge: &Gauge, taskbar_dark: bool) -> tauri::Result<TrayIcon> {
    let on_click = shell.clone();
    TrayIconBuilder::with_id("usage")
        .icon(usage_icon(gauge, taskbar_dark))
        .tooltip(&gauge.tip)
        .on_tray_icon_event(move |_, event| {
            if let TrayIconEvent::Click { button_state: MouseButtonState::Up, rect, .. } = event {
                let (at, size) = (rect.position.to_physical::<f64>(1.0), rect.size.to_physical::<f64>(1.0));
                on_click.anchor_flyout([at.x, at.y, size.width, size.height]);
                on_click.later(|app| app.with(|c| c.toggle_flyout(Kind::Usage)));
            }
        })
        .build(app)
}
/// Drawn in the size Windows shows there, so no line of it is smeared.
pub fn usage_icon(gauge: &Gauge, taskbar_dark: bool) -> Image<'static> {
    let side = unsafe { GetSystemMetrics(SM_CXSMICON) }.clamp(16, 64) as u32;
    Image::new_owned(gauge.draw(taskbar_dark, side), side, side)
}

/// The next meeting. A click of either button opens the day.
pub fn create_calendar(app: &AppHandle, shell: &Arc<Shell>, now: &Meeting, taskbar_dark: bool) -> tauri::Result<TrayIcon> {
    let on_click = shell.clone();
    TrayIconBuilder::with_id("calendar")
        .icon(calendar_icon(now, taskbar_dark))
        .tooltip(tip(&now.tip))
        .on_tray_icon_event(move |_, event| {
            if let TrayIconEvent::Click { button_state: MouseButtonState::Up, rect, .. } = event {
                let (at, size) = (rect.position.to_physical::<f64>(1.0), rect.size.to_physical::<f64>(1.0));
                on_click.anchor_flyout([at.x, at.y, size.width, size.height]);
                on_click.later(|app| app.with(|c| c.toggle_flyout(Kind::Calendar)));
            }
        })
        .build(app)
}
pub fn calendar_icon(now: &Meeting, taskbar_dark: bool) -> Image<'static> {
    let side = unsafe { GetSystemMetrics(SM_CXSMICON) }.clamp(16, 64) as u32;
    Image::new_owned(now.draw(taskbar_dark, side), side, side)
}
/// Windows keeps 127 UTF-16 units of a tip.
pub fn tip(text: &str) -> String {
    let mut n = 0;
    text.chars().take_while(|c| { n += c.len_utf16(); n <= 127 }).collect()
}

// ---- Extension commands

/// Before the command's id, `#` and the places of the item in its menu.
const CHOSEN: &str = "command:";
/// By the item's id, with what each shows.
pub type Commands = HashMap<String, (TrayIcon, TrayItem)>;

/// Without a picture that Windows can draw, a plain dot stands there.
fn command_icon(item: &TrayItem) -> Image<'static> {
    let drawn = item.icon.as_ref().and_then(|file| ajar_app::pictures::points(file, 32));
    let (points, w, h) = drawn.unwrap_or_else(|| {
        let inside = |i: i32| (i % 32 - 16).pow(2) + (i / 32 - 16).pow(2) <= 100;
        ((0..32 * 32).flat_map(|i| [0x8e, 0x8e, 0x93, if inside(i) { 255 } else { 0 }]).collect(), 32, 32)
    });
    Image::new_owned(points, w, h)
}
fn command_menu(app: &AppHandle, item: &TrayItem) -> tauri::Result<Menu<tauri::Wry>> {
    let made = item.menu.iter().map(|m| command_item(app, &item.id, m)).collect::<tauri::Result<Vec<_>>>()?;
    let refs: Vec<&dyn IsMenuItem<tauri::Wry>> = made.iter().map(|m| &**m).collect();
    MenuBuilder::new(app).items(&refs).build()
}
fn command_item(app: &AppHandle, id: &str, m: &TrayMenu) -> tauri::Result<Box<dyn IsMenuItem<tauri::Wry>>> {
    // An ampersand would underline the letter after it.
    let plain = |t: &str| t.replace('&', "&&");
    Ok(match m {
        TrayMenu::Heading(title) => Box::new(MenuItemBuilder::new(plain(title)).enabled(false).build(app)?),
        TrayMenu::Separator => Box::new(PredefinedMenuItem::separator(app)?),
        TrayMenu::Item { title, caps, enabled, path } => {
            let places: Vec<String> = path.iter().map(usize::to_string).collect();
            let title = if caps.is_empty() { plain(title) } else { format!("{}\t{caps}", plain(title)) };
            Box::new(MenuItemBuilder::with_id(format!("{CHOSEN}{id}#{}", places.join(".")), title).enabled(*enabled).build(app)?)
        }
        TrayMenu::Submenu { title, items } => {
            let made = items.iter().map(|m| command_item(app, id, m)).collect::<tauri::Result<Vec<_>>>()?;
            let refs: Vec<&dyn IsMenuItem<tauri::Wry>> = made.iter().map(|m| &**m).collect();
            Box::new(SubmenuBuilder::new(app, plain(title)).items(&refs).build()?)
        }
    })
}
/// Any click opens the menu as it was last drawn, and the command draws it anew.
fn create_command(app: &AppHandle, shell: &Arc<Shell>, item: &TrayItem) -> tauri::Result<TrayIcon> {
    let (on_click, id) = (shell.clone(), item.id.clone());
    TrayIconBuilder::with_id(format!("{CHOSEN}{}", item.id))
        .icon(command_icon(item))
        .tooltip(&item.tip)
        .menu(&command_menu(app, item)?)
        .show_menu_on_left_click(true)
        .on_tray_icon_event(move |_, event| {
            if let TrayIconEvent::Click { button_state: MouseButtonState::Down, .. } = event {
                let id = id.clone();
                on_click.later(move |app| app.with(|c| c.tray_opened(&id)));
            }
        })
        .build(app)
}
pub fn sync_commands(app: &AppHandle, shell: &Arc<Shell>, now: &mut Commands, items: &[TrayItem]) {
    now.retain(|id, _| {
        let stays = items.iter().any(|i| i.id == *id);
        if !stays {
            app.remove_tray_by_id(&format!("{CHOSEN}{id}"));
        }
        stays
    });
    for item in items {
        let done = match now.get_mut(&item.id) {
            Some((_, shown)) if shown == item => Ok(()),
            Some((icon, shown)) => (|| {
                if shown.icon != item.icon {
                    icon.set_icon(Some(command_icon(item)))?;
                }
                icon.set_tooltip(Some(&item.tip))?;
                if shown.menu != item.menu {
                    icon.set_menu(Some(command_menu(app, item)?))?;
                }
                *shown = item.clone();
                Ok(())
            })(),
            None => create_command(app, shell, item).map(|icon| drop(now.insert(item.id.clone(), (icon, item.clone())))),
        };
        if let Err(e) = done {
            eprintln!("command tray: {e}");
        }
    }
}
