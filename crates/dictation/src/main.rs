//! Turns recorded speech into text. Ajar starts this program for the first dictation and ends it once it has been
//! idle, so a model's memory is really given back. It only talks through its pipes: no network, no files but the model.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use ajar_core::dictation::wire::{self, Request, Response, Status};
use ajar_core::dictation::{chunks, Model};
use sherpa_onnx::{OfflineRecognizer, OfflineRecognizerConfig};
use std::io::{Read, Write};
use std::path::Path;

/// What one pass of a model may take at once: longer speech is cut where it is quiet.
const MOST: usize = 30 * wire::SAMPLE_RATE;

fn main() {
    let (mut input, mut output) = (std::io::stdin().lock(), std::io::stdout().lock());
    let mut loaded: Option<(Model, OfflineRecognizer)> = None;
    while let Ok(Some(request)) = wire::read::<Request>(&mut input) {
        let mut tell = |status, text: String| wire::write(&mut output, &Response { id: request.id, status, text }).is_ok();
        if request.sample_count == 0 || request.sample_count > wire::MAXIMUM_SAMPLES {
            return;
        }
        if loaded.as_ref().is_none_or(|l| l.0 != request.model) {
            // The old one goes first, so there are never two in memory.
            drop(loaded.take());
            loaded = load(request.model, &request.directory).map(|r| (request.model, r));
        }
        let Some((_, recognizer)) = &loaded else {
            tell(Status::Failed, String::new());
            return;
        };
        if !tell(Status::Ready, String::new()) {
            return;
        }
        let mut bytes = vec![0; request.sample_count * 4];
        if input.read_exact(&mut bytes).is_err() {
            return;
        }
        let samples: Vec<f32> = bytes.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
        drop(bytes);
        let done = transcribe(recognizer, &samples, request.language.as_deref());
        let told = match done {
            Some(text) => tell(Status::Result, text),
            None => tell(Status::Failed, String::new()),
        };
        if !told {
            return;
        }
    }
    let _ = output.flush();
}

fn load(model: Model, folder: &Path) -> Option<OfflineRecognizer> {
    // The library ends the whole program over a missing file.
    if !model.files().iter().all(|f| folder.join(f).is_file()) {
        return None;
    }
    let at = |name: &str| Some(folder.join(name).to_string_lossy().into_owned());
    let mut config = OfflineRecognizerConfig::default();
    let m = &mut config.model_config;
    if model.is_qwen() {
        m.qwen3_asr.conv_frontend = at("conv_frontend.onnx");
        m.qwen3_asr.encoder = at("encoder.int8.onnx");
        m.qwen3_asr.decoder = at("decoder.int8.onnx");
        m.qwen3_asr.tokenizer = at("tokenizer");
        m.tokens = Some(String::new());
    } else {
        m.transducer.encoder = at("encoder.int8.onnx");
        m.transducer.decoder = at("decoder.int8.onnx");
        m.transducer.joiner = at("joiner.int8.onnx");
        m.tokens = at("tokens.txt");
        m.model_type = Some("nemo_transducer".into());
    }
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
    m.num_threads = (cores / 2).clamp(1, 4) as i32;
    m.debug = false;
    OfflineRecognizer::create(&config)
}

fn transcribe(recognizer: &OfflineRecognizer, samples: &[f32], language: Option<&str>) -> Option<String> {
    let mut all = String::new();
    for range in chunks::ranges(samples, MOST) {
        let stream = recognizer.create_stream();
        if let Some(language) = language {
            stream.set_option("language", language);
        }
        stream.accept_waveform(wire::SAMPLE_RATE as i32, &samples[range]);
        recognizer.decode(&stream);
        let text = stream.get_result()?.text;
        let text = text.trim();
        if !all.is_empty() && !text.is_empty() && !all.ends_with(is_written_without_spaces) {
            all.push(' ');
        }
        all.push_str(text);
    }
    Some(all)
}
/// Chinese and Japanese have no space between sentences.
fn is_written_without_spaces(c: char) -> bool {
    matches!(c, '\u{3000}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{ff00}'..='\u{ff60}')
}
