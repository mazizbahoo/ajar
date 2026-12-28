//! Windows 11, through documented APIs only.

mod appearance;
mod access;
mod apps;
mod caret;
mod clipboard;
mod commands;
mod console;
mod counters;
mod dialogs;
mod eject;
mod explorer;
mod folders;
mod hotkeys;
mod icons;
mod input;
pub(crate) mod job;
mod insert;
mod keys;
mod layouts;
pub mod links;
mod login;
mod media;
mod menus;
mod net;
mod ocr;
mod pdf;
mod placing;
mod recycle;
mod region;
pub mod secrets;
mod settings;
mod shell;
mod sound;
mod system;
mod uninstall;
mod windows_of;

use ajar_core::tr;
use crate::*;
use ::windows::Win32::System::Com::{
    CoInitializeEx, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
};
use ::windows::Win32::System::Threading::{BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW};

/// The shell's objects need COM on every thread that touches them. Threads here live briefly.
pub(crate) fn com() {
    thread_local!(static READY: () = unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
    });
    READY.with(|_| ());
}

pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

#[derive(Default)]
pub struct Windows {
    watch: std::sync::Mutex<Option<appearance::Watch>>,
    /// The program that lists the disk when started with `--index`.
    helper: Option<PathBuf>,
}

impl Windows {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn with_helper(program: Option<PathBuf>) -> Self {
        Self { helper: program, ..Self::default() }
    }
    /// Calls back on any change of theme, transparency or accent, for as long as this lives.
    pub fn watch_appearance(&self, changed: impl Fn() + Send + Sync + 'static) {
        *self.watch.lock().unwrap() = appearance::Watch::start(changed).ok();
    }
}

impl Platform for Windows {
    fn apps(&self, scopes: &[String]) -> Vec<AppInfo> {
        com();
        crate::scopes::gather(scopes, &self.home_folder(), apps::installed, &apps::version, apps::describe_file)
    }
    fn is_administrator(&self) -> bool {
        access::is_administrator()
    }
    fn installed_update(&self, folder: &std::path::Path, version: &str) {
        uninstall::renew_version(folder, version);
    }
    fn allows_device(&self, name: &str) -> bool {
        access::device(name)
    }
    fn programs(&self) -> Vec<String> {
        access::programs()
    }
    fn end_program(&self, start: &str) -> Result<()> {
        access::end(start)
    }
    fn hyper_conflicts(&self, vk: u16) -> crate::HyperConflicts {
        access::hyper_conflicts(vk)
    }
    fn starts_at_login(&self) -> bool {
        login::is_on()
    }
    fn register_links(&self, scheme: &str, name: &str) -> Result<()> {
        links::register(scheme, name)
    }
    fn set_starts_at_login(&self, on: bool) -> Result<()> {
        login::set(on)
    }
    fn input_layouts(&self) -> Vec<(String, String)> {
        layouts::all()
    }
    fn switch_input_layout(&self, to: &str, only_from: Option<&str>) -> Option<String> {
        layouts::switch(to, only_from)
    }
    fn region(&self) -> Region {
        region::read()
    }
    fn download(
        &self,
        url: &str,
        timeout: std::time::Duration,
    ) -> std::result::Result<Vec<u8>, NetError> {
        net::download(url, timeout)
    }
    fn fetch(&self, request: &Fetch) -> std::result::Result<Reply, NetError> {
        net::fetch(request)
    }
    fn fetch_file(&self, url: &str, most: u64, stop: &std::sync::atomic::AtomicBool) -> std::result::Result<Vec<u8>, NetError> {
        net::fetch_file(url, most, stop)
    }
    fn save_file(
        &self,
        url: &str,
        to: &std::path::Path,
        most: u64,
        stop: &std::sync::atomic::AtomicBool,
        came: &mut dyn FnMut(u64),
    ) -> std::result::Result<(), NetError> {
        net::save_file(url, to, most, stop, came)
    }
    fn wait_for_release(&self, shortcut: KeyShortcut, given_up: &dyn Fn() -> bool) {
        hotkeys::wait_for_release(shortcut, given_up);
    }
    fn microphones(&self) -> Vec<(String, String)> {
        sound::microphones()
    }
    fn listen(&self, microphone: Option<&str>, heard: speech::Listener) -> Result<Box<dyn speech::Microphone>> {
        sound::listen(microphone, heard)
    }
    fn sound_output(&self, id: Option<&str>) -> Option<Box<dyn speech::SoundOutput>> {
        sound::output(id)
    }
    fn play(&self, wave: &'static [u8]) {
        sound::play(wave);
    }
    fn transcriber(&self) -> Result<std::sync::Arc<dyn speech::Transcriber>> {
        Ok(std::sync::Arc::new(speech::Worker::beside_us()?))
    }
    fn text_around_caret(&self, app: &FrontApp) -> Option<(String, String)> {
        insert::text_around(app)
    }
    fn ask(&self, ask: &crate::web::Ask, stop: &Stop, heard: &mut dyn FnMut(&crate::web::Head, &[u8]) -> bool) -> std::result::Result<crate::web::Head, NetError> {
        net::ask(ask, stop, heard)
    }
    fn secret(&self, name: &str) -> Option<String> {
        secrets::read(name)
    }
    fn set_secret(&self, name: &str, secret: Option<&str>) -> Result<()> {
        secrets::write(name, secret)
    }
    fn selected_files(&self, app: &FrontApp) -> Option<Vec<String>> {
        explorer::selection(app.window)
    }
    fn opener(&self, path: &str) -> Option<(String, String)> {
        explorer::opener(path)
    }
    fn handles_links(&self, scheme: &str) -> bool {
        links::has_owner(scheme)
    }
    fn browsers(&self) -> Vec<(String, String)> {
        links::browsers()
    }
    fn borrow_links(&self, scheme: &str, name: &str, on: bool) -> Result<()> {
        links::borrow(scheme, name, on)
    }
    fn counters(&self, of: &BTreeSet<Widget>) -> Counters {
        counters::read(of)
    }
    fn media_session(&self) -> Option<Session> {
        media::session()
    }
    fn media_artwork(&self) -> Option<Vec<u8>> {
        media::artwork()
    }
    fn control_media(&self, track: &Track, command: Command) -> Result<()> {
        media::control(track, command)
    }
    fn settings_pages(&self) -> Vec<AppInfo> {
        settings::pages()
    }
    fn running(&self) -> HashSet<String> {
        windows_of::running()
    }
    fn is_alive(&self, identity: &str) -> bool {
        windows_of::is_alive(identity)
    }
    fn window_exists(&self, window: isize) -> bool {
        placing::exists(window)
    }
    fn icon(&self, key: &str, pixels: u32) -> Option<Vec<u8>> {
        com();
        icons::png(key, pixels)
    }
    fn open(&self, target: &str) -> Result<()> {
        com();
        shell::open(target)
    }
    fn open_with(&self, target: &str, app: Option<&str>, new_window: bool) -> Result<()> {
        com();
        shell::open_with(target, app, new_window)
    }
    fn is_installed(&self, app: &str) -> bool {
        com();
        shell::is_installed(app)
    }
    fn choose_file(&self, how: &Choose) -> Option<String> {
        com();
        dialogs::choose(how)
    }
    fn choose_files(&self, how: &ChooseFiles) -> Vec<String> {
        com();
        dialogs::choose_files(how).unwrap_or_default()
    }
    fn reveal(&self, path: &str) -> Result<()> {
        com();
        shell::reveal(path)
    }
    fn show_app(&self, identity: &str, target: &str) -> Result<()> {
        if windows_of::show(identity) { Ok(()) } else { shell::open(target) }
    }
    fn hide_app(&self, identity: &str) -> Result<()> {
        windows_of::hide(identity)
    }
    fn quit(&self, identity: &str, mode: QuitMode) -> Result<()> {
        windows_of::quit(identity, mode)
    }
    fn run_command(&self, run: &Run) -> Outcome {
        commands::run(run, &self.home_folder())
    }
    fn stream_command(&self, run: &Run, stop: &Stop, printed: &mut dyn FnMut(String)) -> Outcome {
        commands::stream(run, &self.home_folder(), stop, printed)
    }
    fn system_action(&self, action: SystemAction, front: Option<&FrontApp>) -> crate::system::Answer {
        com();
        system::run(action, front)
    }
    fn volume(&self) -> std::result::Result<(f64, bool), Failure> {
        system::volume()
    }
    fn set_volume(&self, level: f64) -> std::result::Result<(), Failure> {
        system::set_volume(level)
    }
    fn set_muted(&self, muted: bool) -> std::result::Result<(), Failure> {
        system::set_muted(muted)
    }
    fn quit_all_targets(&self) -> Vec<String> {
        windows_of::others()
    }
    fn front_app(&self) -> Option<FrontApp> {
        input::front()
    }
    fn displays(&self) -> Vec<LiveDisplay> {
        placing::displays()
    }
    fn screens(&self) -> Vec<Screen> {
        placing::screens()
    }
    fn open_windows(&self) -> Vec<OpenWindow> {
        placing::open_windows()
    }
    fn focus_window(&self, window: isize) -> Result<()> {
        placing::focus(window)
    }
    fn menus(&self, window: isize) -> Result<Vec<Node>> {
        menus::read(window)
    }
    fn press_menu_item(&self, window: isize, item: &Item) -> Result<bool> {
        menus::press(window, item)
    }
    fn held_modifiers(&self) -> Modifiers {
        input::held_modifiers()
    }
    fn minimize_window(&self, window: isize) -> Result<()> {
        placing::minimize(window)
    }
    fn restore_window(&self, window: isize) -> Result<()> {
        placing::restore(window)
    }
    fn stack_windows(&self, windows: &[isize]) -> Result<()> {
        placing::stack(windows)
    }
    fn display_in_use(&self, under_pointer: bool) -> Option<i64> {
        placing::display_in_use(under_pointer)
    }
    fn front_window(&self) -> Option<isize> {
        placing::front()
    }
    fn look_at_window(&self, window: isize) -> Result<Option<WindowSeen>> {
        placing::look_at(window)
    }
    fn place_window(&self, window: isize, to: &Place) -> Result<Rect> {
        placing::place(window, to)
    }
    fn set_fullscreen(&self, window: isize, on: bool) -> Result<bool> {
        placing::set_fullscreen(window, on)
    }
    fn leave_fullscreens(&self) {
        placing::leave_all()
    }
    fn switch_desktop(&self, next: bool) -> Result<()> {
        placing::switch_desktop(next)
    }
    fn watch_clipboard(&self, changed: Box<dyn Fn() + Send>) -> Box<dyn Send> {
        Box::new(clipboard::Watch::start(changed))
    }
    fn clipboard_change(&self) -> u32 {
        clipboard::change()
    }
    fn read_clipboard(&self) -> Option<Copy> {
        clipboard::read()
    }
    fn write_clipboard(&self, clip: &Clip, marked: bool) -> Result<u32> {
        clipboard::write(clip, marked)
    }
    fn paste(&self, into: &FrontApp, change: u32) -> Result<()> {
        input::paste(into, change)
    }
    fn clipboard_text(&self) -> Option<String> {
        clipboard::plain_text().filter(|t| !t.is_empty())
    }
    fn watch_keys(&self, heard: std::sync::Arc<dyn Fn(Heard) + Send + Sync>) -> Box<dyn Send> {
        Box::new(keys::Watch::start(heard))
    }
    fn hotkeys(&self, heard: HotKeyWatcher) -> Box<dyn HotKeyCenter> {
        Box::new(hotkeys::Center::start(heard))
    }
    fn key_characters(&self) -> std::collections::BTreeMap<u16, String> {
        hotkeys::characters()
    }
    fn is_secret_field(&self) -> bool {
        caret::is_secret()
    }
    fn selected_text(&self, app: &FrontApp, may_copy: bool) -> Option<String> {
        insert::selected(app, may_copy)
    }
    fn read_selection(&self, app: &FrontApp) -> Selected {
        insert::read(app)
    }
    fn copy_selection(&self, app: &FrontApp) -> Option<String> {
        insert::copied(app)
    }
    fn insert_text(&self, into: &FrontApp, what: &Insertion, allowed: &dyn Fn() -> bool) -> Result<bool> {
        insert::insert(into, what, allowed)
    }
    fn date_style(&self, locale: &str) -> Option<DateStyle> {
        region::dates(locale)
    }
    fn file_facts(&self, path: &str) -> FileFacts {
        com();
        shell::facts(path)
    }
    fn home_folder(&self) -> String {
        std::env::var("USERPROFILE").unwrap_or_default()
    }
    fn computer_name(&self) -> String {
        folders::computer_name()
    }
    fn folder_id(&self, path: &std::path::Path) -> Option<String> {
        folders::id(path)
    }
    fn build_index(
        &self,
        request: &ajar_core::files::Request,
        out: &std::path::Path,
        progress: &(dyn Fn(usize) + Sync),
        cancelled: &std::sync::atomic::AtomicBool,
    ) -> file_index::Outcome {
        let Some(program) = &self.helper else {
            return file_index::build_here(request, out, progress, cancelled);
        };
        let mut command = std::process::Command::new(program);
        // No console window, and out of the way of whatever the user is doing.
        std::os::windows::process::CommandExt::creation_flags(&mut command, CREATE_NO_WINDOW.0 | BELOW_NORMAL_PRIORITY_CLASS.0);
        file_index::build_apart(command, request, out, progress, cancelled)
    }
    fn watch_folders(
        &self,
        roots: &[String],
        changed: std::sync::Arc<dyn Fn(Vec<DiskChange>) + Send + Sync>,
    ) -> Box<dyn Send> {
        Box::new(folders::Watch::start(roots, changed))
    }
    fn recycle(&self, path: &str) -> Result<()> {
        com();
        recycle::recycle(path)
    }
    fn app_folders(&self) -> ajar_core::uninstall::Folders {
        uninstall::folders(self.home_folder())
    }
    fn registrations(&self) -> Vec<Registration> {
        uninstall::registrations()
    }
    fn package(&self, identity: &str) -> Option<Registration> {
        let identity = identity.to_owned();
        std::thread::spawn(move || uninstall::package(&identity)).join().ok()?
    }
    fn removal_facts(&self, path: &str) -> ajar_core::uninstall::Facts {
        uninstall::facts(path)
    }
    fn link_target(&self, path: &str) -> Option<String> {
        com();
        apps::program(path)
    }
    fn remove_app(&self, how: &Removal) -> Result<bool> {
        let how = how.clone();
        std::thread::spawn(move || match &how {
            Removal::Uninstaller(app) => uninstall::run(app),
            Removal::Package(app) => uninstall::remove_package(app),
            Removal::Recycle => Ok(true),
        })
        .join()
        .unwrap_or_else(|_| Err(Error(tr!("Windows could not remove the app."))))
    }
    fn show_properties(&self, path: &str) -> Result<()> {
        com();
        shell::properties(path)
    }
    fn pdf_pages(&self, path: &str) -> Option<Vec<(f64, f64)>> {
        let path = path.to_owned();
        std::thread::spawn(move || pdf::pages(&path).ok()).join().ok()?
    }
    fn pdf_page(&self, path: &str, page: u32, pixels: u32) -> Option<Vec<u8>> {
        let path = path.to_owned();
        std::thread::spawn(move || pdf::page(&path, page, pixels).ok()).join().ok()?
    }
    fn thumbnail(&self, path: &str, pixels: u32) -> Option<Vec<u8>> {
        com();
        icons::thumbnail(path, pixels)
    }
    fn volatile_folders(&self) -> (Vec<String>, Option<String>) {
        shell::volatile_folders()
    }
    fn recognize_text(&self, path: &str, is_pdf: bool) -> Result<String> {
        // Its results arrive on other threads, which a single-threaded home would have to pump for.
        let path = path.to_owned();
        std::thread::spawn(move || ocr::read(&path, is_pdf))
            .join()
            .unwrap_or_else(|_| unavailable("Text recognition"))
    }
    fn idle_seconds(&self) -> f64 {
        input::idle_seconds()
    }
    fn appearance(&self) -> Appearance {
        appearance::current()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_apps_with_names_and_icons() {
        let apps = Windows::new().apps(&ajar_core::launcher::scopes::defaults());
        assert!(apps.len() > 5, "only {} apps", apps.len());
        let notepad = apps
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case("notepad"))
            .or(apps.first())
            .unwrap();
        assert!(!notepad.target.is_empty());
        let icon = Windows::new().icon(&notepad.id, 48).expect("an icon");
        assert_eq!(&icon[1..4], b"PNG");
    }
    #[test]
    fn a_file_is_described_and_drawn() {
        let w = Windows::new();
        let dir = std::env::var("WINDIR").unwrap();
        let facts = w.file_facts(&format!("{dir}\\win.ini"));
        assert!(
            facts.exists
                && !facts.is_directory
                && facts.size.is_some()
                && facts.type_name.is_some(),
            "{facts:?}"
        );
        assert!(w.file_facts(&dir).is_directory);
        assert_eq!(w.file_facts("C:\\nothing\\here"), FileFacts::default());
        assert!(w.thumbnail("C:\\nothing\\here.png", 64).is_none());
        let (temporary, packages) = w.volatile_folders();
        assert!(
            temporary
                .iter()
                .chain(&packages)
                .all(|f| f.ends_with('\\') && !f.contains('~')),
            "{temporary:?}"
        );
    }
    #[test]
    fn changes_under_a_folder_are_told() {
        let dir = tempfile::tempdir().unwrap();
        // As the index spells it, which is also how Windows spells the folder itself.
        let root = crate::disk::slashed(&dir.path().canonicalize().unwrap()).unwrap();
        std::fs::create_dir(dir.path().join("sub")).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let watch = Windows::new().watch_folders(&[root.clone()], std::sync::Arc::new(move |c| drop(tx.send(c))));
        std::thread::sleep(std::time::Duration::from_millis(300));
        std::fs::write(dir.path().join("sub").join("new.txt"), "x").unwrap();
        let wanted = DiskChange::Folder { path: format!("{root}/sub"), recursive: false };
        let wait = std::time::Duration::from_secs(5);
        while !rx.recv_timeout(wait).expect("a change").contains(&wanted) {}
        drop(watch);
        while rx.recv_timeout(std::time::Duration::from_millis(700)).is_ok() {}
        std::fs::write(dir.path().join("late.txt"), "x").unwrap();
        assert!(rx.recv_timeout(std::time::Duration::from_secs(1)).is_err(), "it still listens");
    }
    #[test]
    fn a_file_goes_to_the_recycle_bin() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("old.txt");
        std::fs::write(&file, "x").unwrap();
        let w = Windows::new();
        w.recycle(file.to_str().unwrap()).unwrap();
        assert!(!file.exists());
        assert!(w.recycle(file.to_str().unwrap()).unwrap_err().0.ends_with('.'));
    }
    #[test]
    fn a_missing_target_is_told_in_one_sentence() {
        let e = Windows::new().open("C:\\nothing\\here.exe").unwrap_err();
        assert!(e.0.ends_with('.') && !e.0.contains('\n'), "{e}");
    }
    #[test]
    fn opens_sees_and_quits_an_app() {
        let w = Windows::new();
        let exe = format!(
            "{}\\System32\\charmap.exe",
            std::env::var("WINDIR").unwrap()
        );
        w.open(&exe).unwrap();
        let id = exe.to_lowercase();
        let wait = |on: bool| {
            // The first start on a fresh machine has taken more than ten seconds.
            (0..300).any(|_| {
                std::thread::sleep(std::time::Duration::from_millis(100));
                w.running().contains(&id) == on
            })
        };
        assert!(wait(true), "never showed a window: {:?}", w.running());
        w.quit(&id, QuitMode::Polite).unwrap();
        assert!(wait(false), "never closed");
    }
}
