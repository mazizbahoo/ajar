//! Real speech through the real program. Needs the models, so it only runs where `AJAR_MODELS` names a folder that has
//! them under the names Ajar gives them.

use ajar_core::dictation::wire::{read, write, Request, Response, Status};
use ajar_core::dictation::Model;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

fn wave(path: &Path) -> Vec<f32> {
    let all = std::fs::read(path).unwrap();
    let at = all.windows(4).position(|w| w == b"data").unwrap() + 8;
    all[at..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect()
}

#[test]
fn every_model_understands_speech() {
    let Some(models) = std::env::var_os("AJAR_MODELS").map(PathBuf::from) else { return println!("no models here") };
    let mut child = Command::new(env!("CARGO_BIN_EXE_ajar-dictation")).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let (mut to, mut from) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
    for (model, file, language, expected) in [
        (Model::Redux, "en-english.wav", None, "i love you"),
        (Model::Redux, "de-german.wav", None, "wenn man glück hat"),
        (Model::Ultra, "en.wav", None, "ask not what your country"),
        (Model::Ultra, "de.wav", None, "alles hat ein ende"),
        (Model::QwenSmall, "de.wav", Some("German"), "wirtschaftlichen ausfälle"),
        (Model::QwenSmall, "fr1.wav", None, "alice et moi"),
    ] {
        let directory = models.join(model.folder_name());
        if !directory.is_dir() {
            println!("{model:?} is not here");
            continue;
        }
        let samples = wave(&directory.join("test_wavs").join(file));
        let began = Instant::now();
        let id = uuid::Uuid::new_v4();
        let ask = Request { id, model, directory, sample_count: samples.len(), language: language.map(str::to_owned) };
        write(&mut to, &ask).unwrap();
        let ready: Response = read(&mut from).unwrap().unwrap();
        assert_eq!((ready.id, ready.status), (id, Status::Ready));
        let loaded = began.elapsed();
        to.write_all(&samples.iter().flat_map(|s| s.to_le_bytes()).collect::<Vec<_>>()).unwrap();
        to.flush().unwrap();
        let said: Response = read(&mut from).unwrap().unwrap();
        let memory = std::fs::read_to_string(format!("/proc/{}/status", child.id())).unwrap_or_default();
        let memory = memory.lines().find(|l| l.starts_with("VmRSS")).unwrap_or_default().to_owned();
        println!("{model:?} {file} {:.1}s: ready {loaded:.1?}, done {:.1?}, {memory}: {}", samples.len() as f32 / 16e3, began.elapsed(), said.text);
        assert_eq!(said.status, Status::Result);
        assert!(said.text.to_lowercase().contains(expected), "{}", said.text);
    }
    drop(to);
    assert!(child.wait().unwrap().success());
}
