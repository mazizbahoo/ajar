//! Turns other sound down while one speaks, and gives the volume back whatever happens, a crash included.

use crate::store;
use ajar_core::dictation::volume::Snapshot;
use ajar_platform::speech::SoundOutput;
use ajar_platform::{Error, Platform, Result};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

const FILE: &str = "dictation-volume.json";
const STEPS: u8 = 16;
/// How much of the volume stays.
const DUCKED: f32 = 0.1;

type Outputs = Arc<dyn Fn(Option<&str>) -> Option<Box<dyn SoundOutput>> + Send + Sync>;
#[derive(Clone)]
pub struct Ducker(Arc<Inner>);
struct Inner {
    file: PathBuf,
    /// Between two steps of a fade.
    pace: Duration,
    /// The output with this id, or the default one.
    outputs: Outputs,
    /// Counts what was asked, so that a later wish ends the fade before it.
    turn: AtomicU64,
    running: AtomicUsize,
    /// What the volume was, while it is down. Held by whoever changes it.
    held: Mutex<Option<Snapshot>>,
}

impl Ducker {
    pub(crate) fn new(folder: PathBuf, platform: Arc<dyn Platform>) -> Self {
        Self::with(folder.join(FILE), Duration::from_millis(30), Arc::new(move |id| platform.sound_output(id)))
    }
    pub fn with(file: PathBuf, pace: Duration, outputs: Outputs) -> Self {
        let inner = Inner { file, pace, outputs, turn: Default::default(), running: Default::default(), held: Default::default() };
        Self(Arc::new(inner))
    }
    pub fn recover(&self) {
        self.start(|d, _, _| d.recover_saved().map(drop));
    }
    pub fn begin(&self) {
        self.start(|d, held, turn| {
            if held.is_none() {
                let Some(output) = d.recover_saved()?.then(|| (d.outputs)(None)).flatten() else { return Ok(()) };
                let original = output.level()?;
                let now = Snapshot { device: output.id(), original, last_set: original, previous: None };
                if !now.is_valid() || original <= 0.0 {
                    return Ok(());
                }
                *held = Some(now);
            }
            let to = held.as_ref().map_or(0.0, |h| h.original * DUCKED);
            d.fade(held, to, turn, false)
        });
    }
    pub fn end(&self) {
        if self.0.running.load(SeqCst) == 0 && self.0.lock().is_none() {
            return;
        }
        self.start(|d, held, turn| match held.as_ref().map(|h| h.original) {
            Some(original) => d.fade(held, original, turn, true),
            None => Ok(()),
        });
    }
    /// Back at once, and then `after`: a sound of ours, which nothing should turn down.
    pub fn restore(&self, after: impl FnOnce() + Send + 'static) {
        // Even when something was asked since, for the sound would be missed.
        self.run(true, |d, held, _| {
            d.restore(held);
            after();
            Ok(())
        });
    }
    /// The same before this returns, for when we go.
    pub fn restore_now(&self) {
        self.0.turn.fetch_add(1, SeqCst);
        let mut held = self.0.lock();
        // Nothing that waited may start once more.
        self.0.turn.fetch_add(1, SeqCst);
        self.0.restore(&mut held);
    }
    /// Until nothing is under way.
    pub fn wait(&self) {
        while self.0.running.load(SeqCst) > 0 {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    fn start(&self, work: impl FnOnce(&Inner, &mut Option<Snapshot>, u64) -> Result<()> + Send + 'static) {
        self.run(false, work);
    }
    fn run(&self, always: bool, work: impl FnOnce(&Inner, &mut Option<Snapshot>, u64) -> Result<()> + Send + 'static) {
        let inner = self.0.clone();
        inner.running.fetch_add(1, SeqCst);
        let turn = inner.turn.fetch_add(1, SeqCst) + 1;
        std::thread::spawn(move || {
            let mut held = inner.lock();
            if (always || inner.turn.load(SeqCst) == turn) && work(&inner, &mut held, turn).is_err() && held.is_some() {
                inner.restore(&mut held);
            }
            drop(held);
            inner.running.fetch_sub(1, SeqCst);
        });
    }
}

impl Inner {
    fn lock(&self) -> MutexGuard<'_, Option<Snapshot>> {
        self.held.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn output(&self, id: &str) -> Result<Box<dyn SoundOutput>> {
        (self.outputs)(Some(id)).ok_or_else(|| Error("The output is gone.".into()))
    }
    fn restore(&self, held: &mut Option<Snapshot>) {
        if let Some(h) = held.take() {
            if let Ok(output) = self.output(&h.device) {
                if output.level().is_ok_and(|now| h.matches(now) && now != h.original) {
                    let _ = output.set_level(h.original);
                }
            }
        }
        let _ = self.recover_saved();
    }
    fn fade(&self, held: &mut Option<Snapshot>, to: f32, turn: u64, ends: bool) -> Result<()> {
        let Some(device) = held.as_ref().map(|h| h.device.clone()) else { return Ok(()) };
        let output = self.output(&device)?;
        let from = output.level()?;
        for step in 1..=STEPS {
            let Some(h) = held.as_mut().filter(|_| self.turn.load(SeqCst) == turn) else { return Ok(()) };
            let level = from + (to - from) * f32::from(step) / f32::from(STEPS);
            let next = Snapshot { previous: Some(h.last_set), last_set: level, ..h.clone() };
            // A crash between the file and the volume has to find either one.
            self.save(Some(&next))?;
            if !h.matches(output.level()?) {
                *held = None;
                return self.save(None);
            }
            output.set_level(level)?;
            h.last_set = output.level()?;
            if step < STEPS {
                std::thread::sleep(self.pace);
            }
        }
        if ends {
            *held = None;
            self.save(None)?;
        }
        Ok(())
    }
    /// False while the output that was turned down is not there.
    fn recover_saved(&self) -> Result<bool> {
        let Ok(kept) = std::fs::read(&self.file) else { return Ok(true) };
        let Some(kept) = serde_json::from_slice::<Snapshot>(&kept).ok().filter(Snapshot::is_valid) else {
            return self.save(None).map(|()| true);
        };
        let Some(output) = (self.outputs)(Some(&kept.device)) else { return Ok(false) };
        let now = output.level()?;
        if kept.matches(now) && now != kept.original {
            output.set_level(kept.original)?;
        }
        self.save(None).map(|()| true)
    }
    fn save(&self, kept: Option<&Snapshot>) -> Result<()> {
        let done = match kept {
            Some(kept) => store::replace(&self.file, &serde_json::to_vec(kept).unwrap_or_default()),
            None if self.file.exists() => std::fs::remove_file(&self.file),
            None => Ok(()),
        };
        done.map_err(|e| Error(e.to_string()))
    }
}
