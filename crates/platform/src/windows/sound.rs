//! The microphone and the volume of one output, through Windows' own sound system.

use super::com;
use crate::speech::{Listener, Microphone, SoundOutput};
use crate::{Error, Result};
use ajar_core::tr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;
use windows::core::{GUID, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

/// PKEY_Device_FriendlyName and PKEY_Device_EnumeratorName.
const DEVICE: GUID = GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0);
const FRIENDLY_NAME: PROPERTYKEY = PROPERTYKEY { fmtid: DEVICE, pid: 14 };
const ENUMERATOR: PROPERTYKEY = PROPERTYKEY { fmtid: DEVICE, pid: 24 };

type Asked<T> = windows::core::Result<T>;

fn devices() -> Asked<IMMDeviceEnumerator> {
    com();
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}
fn id_of(device: &IMMDevice) -> Asked<String> {
    unsafe {
        let id = device.GetId()?;
        let text = id.to_string();
        CoTaskMemFree(Some(id.0 as _));
        Ok(text.unwrap_or_default())
    }
}
fn property(device: &IMMDevice, key: PROPERTYKEY) -> Option<String> {
    unsafe {
        let value = device.OpenPropertyStore(STGM_READ).ok()?.GetValue(&key).ok()?;
        let text = PropVariantToStringAlloc(&value).ok()?;
        let read = text.to_string().ok();
        CoTaskMemFree(Some(text.0 as _));
        read
    }
}
/// The one with this id if it is there and works, or the default.
fn device(flow: EDataFlow, id: Option<&str>) -> Asked<IMMDevice> {
    let all = devices()?;
    unsafe {
        let Some(id) = id else { return all.GetDefaultAudioEndpoint(flow, eConsole) };
        let found = all.GetDevice(PCWSTR(super::wide(id).as_ptr()))?;
        if found.GetState()? == DEVICE_STATE_ACTIVE { Ok(found) } else { Err(ERROR_NOT_FOUND.into()) }
    }
}

pub fn microphones() -> Vec<(String, String)> {
    let list = || -> Asked<Vec<(String, String)>> {
        let all = unsafe { devices()?.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)? };
        let count = unsafe { all.GetCount()? };
        let one = |i| {
            let device = unsafe { all.Item(i) }.ok()?;
            Some((id_of(&device).ok()?, property(&device, FRIENDLY_NAME)?))
        };
        Ok((0..count).filter_map(one).collect())
    };
    list().unwrap_or_default()
}

struct Listening {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    is_bluetooth: bool,
}
impl Microphone for Listening {
    fn is_bluetooth(&self) -> bool {
        self.is_bluetooth
    }
}
impl Drop for Listening {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Windows brings the sound into the shape we ask for.
pub fn listen(microphone: Option<&str>, heard: Listener) -> Result<Box<dyn Microphone>> {
    let (id, stop) = (microphone.map(str::to_owned), Arc::new(AtomicBool::new(false)));
    let (told, started) = channel();
    let stops = stop.clone();
    let thread = std::thread::spawn(move || {
        if let Err(e) = record(id.as_deref(), heard, &stops, &told) {
            let _ = told.send(Err(e));
        }
    });
    match started.recv() {
        Ok(Ok(is_bluetooth)) => Ok(Box::new(Listening { stop, thread: Some(thread), is_bluetooth })),
        Ok(Err(e)) if e.code() == E_ACCESSDENIED => Err(Error(tr!("Allow %@ to use the microphone in Windows Settings.", ajar_core::brand::NAME))),
        Ok(Err(e)) if e.code() == ERROR_NOT_FOUND.to_hresult() => Err(Error(tr!("No microphone is available."))),
        _ => Err(Error(tr!("Couldn't start recording from this microphone."))),
    }
}
fn record(id: Option<&str>, mut heard: Listener, stop: &AtomicBool, told: &Sender<Asked<bool>>) -> Asked<()> {
    const RATE: u32 = ajar_core::dictation::wire::SAMPLE_RATE as u32;
    unsafe {
        let device = device(eCapture, id)?;
        let kind = property(&device, ENUMERATOR);
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        let shape = WAVEFORMATEX { wFormatTag: 3, nChannels: 1, nSamplesPerSec: RATE, nAvgBytesPerSec: RATE * 4, nBlockAlign: 4, wBitsPerSample: 32, cbSize: 0 };
        let flags = AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 2_000_000, 0, &shape, None)?;
        let came = Event(CreateEventW(None, false, false, None)?);
        client.SetEventHandle(came.0)?;
        let capture: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        let _ = told.send(Ok(kind.is_some_and(|k| k.to_uppercase().starts_with("BTH"))));
        while !stop.load(Ordering::SeqCst) {
            WaitForSingleObject(came.0, 100);
            // Unplugged: what was said until then is kept.
            if drain(&capture, &mut heard).is_err() {
                break;
            }
        }
        let _ = client.Stop();
        let _ = drain(&capture, &mut heard);
    }
    Ok(())
}
unsafe fn drain(capture: &IAudioCaptureClient, heard: &mut Listener) -> Asked<()> {
    while capture.GetNextPacketSize()? > 0 {
        let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
        capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
        if frames > 0 {
            if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                heard(&vec![0.0; frames as usize]);
            } else {
                heard(std::slice::from_raw_parts(data as *const f32, frames as usize));
            }
        }
        capture.ReleaseBuffer(frames)?;
    }
    Ok(())
}
struct Event(HANDLE);
impl Drop for Event {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

struct Output {
    id: String,
    volume: IAudioEndpointVolume,
}
fn failed(e: windows::core::Error) -> Error {
    Error(format!("0x{:08X}", e.code().0))
}
impl SoundOutput for Output {
    fn id(&self) -> String {
        self.id.clone()
    }
    fn level(&self) -> Result<f32> {
        unsafe { self.volume.GetMasterVolumeLevelScalar() }.map_err(failed)
    }
    fn set_level(&self, level: f32) -> Result<()> {
        unsafe { self.volume.SetMasterVolumeLevelScalar(level.clamp(0.0, 1.0), std::ptr::null()) }.map_err(failed)
    }
}
pub fn output(id: Option<&str>) -> Option<Box<dyn SoundOutput>> {
    let device = device(eRender, id).ok()?;
    let volume = unsafe { device.Activate(CLSCTX_ALL, None) }.ok()?;
    Some(Box::new(Output { id: id_of(&device).ok()?, volume }))
}

/// A whole WAV file. It plays on while we go on.
pub fn play(wave: &'static [u8]) {
    let _ = unsafe { PlaySoundW(PCWSTR(wave.as_ptr() as _), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT) };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A build machine may have no sound at all, but asking must never hang or crash.
    #[test]
    fn a_pc_without_a_microphone_says_so() {
        let all = microphones();
        println!("microphones: {}", all.len());
        match listen(None, Box::new(|_| {})) {
            Ok(m) => println!("listens, bluetooth: {}", m.is_bluetooth()),
            Err(e) => assert!(!e.0.is_empty()),
        }
        assert!(listen(Some("nothing"), Box::new(|_| {})).is_err());
        assert!(output(Some("nothing")).is_none());
        if let Some(o) = output(None) {
            let level = o.level().unwrap();
            o.set_level(level).unwrap();
            assert!((o.level().unwrap() - level).abs() < 0.01 && output(Some(&o.id())).is_some());
        }
    }
}
