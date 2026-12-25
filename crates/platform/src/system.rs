//! What a system action answers, and the parts of it that are the same whatever the computer.

use ajar_core::tr;
use std::time::Duration;

/// What an action tells once it is done. Only those whose effect can't be seen tell anything.
#[derive(Debug, Clone, PartialEq)]
pub enum Feedback {
    Done(String),
    /// There was nothing to do, which is no failure.
    Nothing(String),
    Microphone { muted: bool },
}
#[derive(Debug, Clone, PartialEq)]
pub struct Failure {
    pub message: String,
    /// The page of Windows' settings that may put it right.
    pub settings: Option<&'static str>,
}
impl Failure {
    pub fn new(message: impl Into<String>) -> Self {
        Self { message: message.into(), settings: None }
    }
    pub fn at(message: impl Into<String>, page: &'static str) -> Self {
        Self { message: message.into(), settings: Some(page) }
    }
}
impl From<crate::Error> for Failure {
    fn from(e: crate::Error) -> Self {
        Self::new(e.0)
    }
}
pub type Answer = Result<Option<Feedback>, Failure>;

/// One microphone's own mute switch. Failures are the system's codes.
pub trait Microphone {
    fn is_muted(&self) -> Result<bool, i32>;
    fn mute(&self, muted: bool) -> Result<(), i32>;
}
/// Turns the microphone in use off or on, and believes it only once the device says so.
pub fn toggle_microphone(microphone: Option<impl Microphone>) -> Answer {
    let microphone = microphone.ok_or_else(|| Failure::new(tr!("No audio input device is available.")))?;
    let code = |e: i32| format!("0x{e:08X}");
    let read = || {
        microphone.is_muted().map_err(|e| Failure::new(tr!("Windows could not read microphone mute (error %@).", code(e))))
    };
    let muted = !read()?;
    microphone
        .mute(muted)
        .map_err(|e| Failure::new(tr!("Windows could not change microphone mute (error %@).", code(e))))?;
    for _ in 0..10 {
        if read()? == muted {
            return Ok(Some(Feedback::Microphone { muted }));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    if read()? != muted {
        return Err(Failure::new(tr!("The microphone did not confirm the mute change. Try again.")));
    }
    Ok(Some(Feedback::Microphone { muted }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    #[derive(Default)]
    struct Fake {
        muted: Cell<bool>,
        pending: Cell<Option<bool>>,
        delayed: Cell<u32>,
        read_fails: bool,
        write_fails: bool,
        ignores: bool,
        writes: RefCell<Vec<bool>>,
    }
    impl Microphone for &Fake {
        fn is_muted(&self) -> Result<bool, i32> {
            if self.read_fails {
                return Err(-2);
            }
            if let (Some(p), false) = (self.pending.get(), self.ignores) {
                if self.delayed.get() == 0 { self.muted.set(p) } else { self.delayed.set(self.delayed.get() - 1) }
            }
            Ok(self.muted.get())
        }
        fn mute(&self, muted: bool) -> Result<(), i32> {
            self.writes.borrow_mut().push(muted);
            if self.write_fails {
                return Err(-3);
            }
            self.pending.set(Some(muted));
            Ok(())
        }
    }

    #[test]
    fn a_toggle_is_confirmed_by_the_device() {
        let on = |muted, delayed| Fake { muted: Cell::new(muted), delayed: Cell::new(delayed), ..Default::default() };
        for (microphone, muted) in [(on(false, 0), true), (on(true, 0), false), (on(false, 2), true)] {
            assert_eq!(toggle_microphone(Some(&microphone)), Ok(Some(Feedback::Microphone { muted })));
            assert_eq!((microphone.muted.get(), microphone.writes.take()), (muted, vec![muted]));
        }
    }
    #[test]
    fn an_unconfirmed_change_fails_with_its_reason() {
        let fails = |m: Option<&Fake>| toggle_microphone(m).unwrap_err().message;
        assert!(fails(None).contains("No audio input device"));
        for (microphone, said, writes) in [
            (Fake { read_fails: true, ..Default::default() }, "could not read microphone mute", 0),
            (Fake { write_fails: true, ..Default::default() }, "could not change microphone mute", 1),
            (Fake { ignores: true, ..Default::default() }, "did not confirm", 1),
        ] {
            assert!(fails(Some(&microphone)).contains(said));
            assert_eq!(microphone.writes.borrow().len(), writes);
        }
    }
}
