use crate::art::{TRAY_DARK, TRAY_LIGHT};
use crate::shell::Shell;
use ajar_core::brand;
use ajar_core::l10n::{self, tr};
use ajar_core::launcher::CommandId;
use std::sync::Arc;
use tauri::image::Image;
use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::AppHandle;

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
        .items(&[&item("settings", &ajar_core::tr!("Settings…"))?, &item("about", &command(CommandId::About))?])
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
            let command = match event.id().as_ref() {
                "notes.create" => CommandId::CreateNote,
                "notes.search" => CommandId::SearchNotes,
                "clipboard" => CommandId::ClipboardHistory,
                "settings" => CommandId::Settings,
                "about" => CommandId::About,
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
