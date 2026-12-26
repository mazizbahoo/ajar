//! What plays, from the controls Windows keeps for every player.

use crate::{Error, Result};
use ajar_core::widgets::{Command, Session, Track};
use windows::core::{HSTRING, PWSTR};
use windows::Media::Control::*;
use windows::Storage::Streams::DataReader;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{IShellItem, SHCreateItemFromParsingName, SIGDN_NORMALDISPLAY};

/// No cover is this large, and it would only be kept in memory.
const LARGEST: u32 = 8 << 20;

type Current = GlobalSystemMediaTransportControlsSession;
fn current() -> windows::core::Result<Current> {
    GlobalSystemMediaTransportControlsSessionManager::RequestAsync()?.join()?.GetCurrentSession()
}

pub fn session() -> Option<Session> {
    read(&current().ok()?).ok()
}
fn read(s: &Current) -> windows::core::Result<Session> {
    let text = |t: windows::core::Result<HSTRING>| t.map(|t| t.to_string_lossy()).unwrap_or_default();
    let app = text(s.SourceAppUserModelId());
    let about = s.TryGetMediaPropertiesAsync()?.join()?;
    let (title, artist) = (text(about.Title()), text(about.Artist()));
    // A cover has no name of its own, so it goes by what it belongs to.
    let artwork_id = about.Thumbnail().ok().map(|_| format!("{title}\n{artist}\n{}", text(about.AlbumTitle())));
    let info = s.GetPlaybackInfo()?;
    let controls = info.Controls()?;
    let playing = info.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
    let rate = info.PlaybackRate().and_then(|r| r.Value()).ok();
    let time = s.GetTimelineProperties()?;
    let seconds = |t: windows::core::Result<windows::Foundation::TimeSpan>| t.map_or(0.0, |t| t.Duration as f64 / 1e7);
    let start = seconds(time.StartTime());
    let mut position = seconds(time.Position()) - start;
    // The place was true when the player last told it.
    let told = time.LastUpdatedTime().map_or(0.0, |t| t.UniversalTime as f64 / 1e7 - 11_644_473_600.0);
    if playing && told > 0.0 {
        position += (now() - told).max(0.0) * rate.unwrap_or(1.0);
    }
    Ok(Session {
        app_name: name(&app),
        app,
        title,
        artist,
        identifier: None,
        artwork_id,
        playing,
        rate,
        duration: Some(seconds(time.EndTime()) - start).filter(|d| *d > 0.0),
        position: Some(position),
        can_play: controls.IsPlayEnabled()?,
        can_pause: controls.IsPauseEnabled()?,
        can_toggle: controls.IsPlayPauseToggleEnabled()?,
        can_next: controls.IsNextEnabled()?,
        can_previous: controls.IsPreviousEnabled()?,
    })
}
fn now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}
/// The app's name in the Start menu, or its program's.
fn name(app: &str) -> String {
    let found = || unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(format!("shell:AppsFolder\\{app}")), None).ok()?;
        let name: PWSTR = item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?;
        let text = name.to_string().ok();
        CoTaskMemFree(Some(name.0 as *const _));
        text.filter(|t| !t.is_empty())
    };
    found().unwrap_or_else(|| {
        let short = app.rsplit(['\\', '!']).next().unwrap_or(app);
        short.strip_suffix(".exe").unwrap_or(short).to_owned()
    })
}

pub fn artwork() -> Option<Vec<u8>> {
    let read = || -> windows::core::Result<Vec<u8>> {
        let stream = current()?.TryGetMediaPropertiesAsync()?.join()?.Thumbnail()?.OpenReadAsync()?.join()?;
        let size = stream.Size()?.min(LARGEST.into()) as u32;
        let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
        let size = reader.LoadAsync(size)?.join()?;
        let mut bytes = vec![0; size as usize];
        reader.ReadBytes(&mut bytes)?;
        Ok(bytes)
    };
    read().ok().filter(|b| !b.is_empty())
}

pub fn control(track: &Track, command: Command) -> Result<()> {
    let refused = || Error(format!("{} didn’t answer.", track.player.name));
    let s = current().map_err(|_| refused())?;
    // Something else may play by now, and that was not meant.
    let same = read(&s).ok().and_then(|r| r.track(0.0)).is_some_and(|t| t.matches(track));
    if !same {
        return Ok(());
    }
    let sent = match command {
        Command::Previous => s.TrySkipPreviousAsync(),
        Command::Next => s.TrySkipNextAsync(),
        Command::Toggle => s.TryTogglePlayPauseAsync(),
    };
    match sent.and_then(|s| s.join()) {
        Ok(true) => Ok(()),
        _ => Err(refused()),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_app_nobody_knows_goes_by_its_program() {
        assert_eq!(super::name("Player.exe"), "Player");
        assert_eq!(super::name("Family_hash!App"), "App");
    }
    #[test]
    fn asking_what_plays_never_fails_loudly() {
        let s = super::session();
        println!("{s:?}");
        if s.is_none() {
            assert_eq!(super::artwork(), None);
        }
    }
}
