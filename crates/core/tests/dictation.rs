use ajar_core::dictation::format::{format, strip_echo, Context};
use ajar_core::dictation::spectrum::Spectrum;
use ajar_core::dictation::*;

#[test]
fn without_context_only_the_surrounding_whitespace_goes() {
    assert_eq!(format("  Hello. \n", None, true), "Hello.");
}
#[test]
fn capitalization_and_spacing_follow_the_text() {
    for (said, before, after, expected) in [
        ("hello", "", "", "Hello"),
        ("World", "Hello", "", " world"),
        ("world", "Hello.", "", " World"),
        ("hello", "Wait. ", "", "Hello"),
        ("hello", "Wait\n  ", "", "Hello"),
        ("World", "Hello ", "again", "world "),
        ("hello", "(", ")", "hello"),
        ("application", "l’", "", "application"),
    ] {
        assert_eq!(format(said, Some(&Context::new(before, after)), true), expected, "{said} after {before:?}");
    }
}
#[test]
fn without_adapting_capitalization_only_spacing_changes() {
    for (said, before, after, expected) in
        [("Ajar", "Use", "again", " Ajar "), ("world", "Hello.", "", " world"), ("hello", "", "", "hello"), ("World.", "Hello ", ")", "World.")]
    {
        assert_eq!(format(said, Some(&Context::new(before, after)), false), expected);
    }
}
#[test]
fn context_can_be_slices_of_a_larger_document() {
    let document = "prefix. Text to replace suffix";
    let context = Context::new(&document[..7], &document[document.len() - 6..]);
    assert_eq!(format("world", Some(&context), true), " World ");
}
#[test]
fn echo_of_the_previous_words_is_stripped() {
    for (text, previous, expected) in [
        (" world peace", "Hello world", " peace"),
        ("theatre tickets", "said the", "theatre tickets"),
        (" world", "Hello world", ""),
        ("good morning", "Hello world", "good morning"),
        (" hello", "", " hello"),
        ("Für, Jonathan", "kein kuchen für", " Jonathan"),
        ("ein Kuchen für Jonathan", "aber kein Kuchen für", " Jonathan"),
        ("äh also weiter gehts", "und dann", "äh also weiter gehts"),
    ] {
        assert_eq!(strip_echo(text, previous), expected, "{text:?} after {previous:?}");
    }
}

#[test]
fn every_model_has_its_folder_labels_and_a_complete_source() {
    let all = Model::ALL.map(|m| (m.folder_name(), m.family().name(), m.variant()));
    let expected = [("parakeet-redux", "Parakeet", "Redux"), ("parakeet-ultra", "Parakeet", "Ultra"), ("qwen-0.6b", "Qwen", "0.6B")];
    assert_eq!(all, expected.map(|(f, e, v)| (f.to_owned(), e, v)));
    for m in Model::ALL {
        let (url, bytes, sum) = m.archive();
        assert!(url.starts_with("https://") && bytes > 1 << 20 && sum.len() == 64 && !m.files().is_empty());
        assert_eq!(Model::from_raw(m.raw()), m);
        assert_eq!(serde_json::to_value(m).unwrap(), m.raw());
    }
    for f in Family::ALL {
        assert_eq!(f.first().family(), f);
    }
}
#[test]
fn idle_release_offers_its_minutes_in_order() {
    assert_eq!(IDLE_RELEASE.map(idle_title)[..3], ["Never", "1 minute", "2 minutes"]);
    assert_eq!(idle_title(60), "1 hour");
}
#[test]
fn a_language_is_kept_under_its_english_name() {
    assert_eq!(Language::English.raw(), "English");
    assert!(Language::ALL.iter().all(|l| Language::from_raw(l.raw()) == Some(*l)));
}

#[test]
fn silence_leaves_the_waveform_flat() {
    assert_eq!(Spectrum::default().levels(&[0.0; 512]), [0.0; 21]);
    assert_eq!(Spectrum::default().levels(&[]), [0.0; 21]);
}
#[test]
fn a_tone_lands_in_its_listening_band() {
    for (hertz, band) in [(440.0, 11_i32), (2500.0, 18)] {
        let tone: Vec<f32> = (0..800).map(|i| (0.2 * (2.0 * std::f64::consts::PI * hertz * i as f64 / 16_000.0).sin()) as f32).collect();
        let levels = Spectrum::default().levels(&tone);
        let peak = (0..21).max_by(|a, b| levels[*a].total_cmp(&levels[*b])).unwrap() as i32;
        assert!((peak - band).abs() <= 1, "{hertz} Hz peaks at {peak}");
        assert!(levels.iter().all(|l| (0.0..=1.0).contains(l)));
        assert_eq!(levels, Spectrum::default().levels(&tone[288..]));
    }
}

fn speech(count: usize, level: f32, pause: Option<std::ops::Range<usize>>) -> Vec<f32> {
    let mut all = vec![level; count];
    if let Some(p) = pause {
        all[p].fill(0.0);
    }
    all
}
#[test]
fn chunks_cover_the_audio_and_cut_only_in_a_pause() {
    let samples = speech(480_001, 0.5, Some(210_000..218_000));
    let all = chunks::ranges(&samples, 240_000);
    assert_eq!((all[0].start, all.last().unwrap().end), (0, samples.len()));
    assert!((210_000..218_000).contains(&all[0].end));
    assert!(all.iter().all(|r| !r.is_empty() && r.len() <= 240_000));
    assert!(all.windows(2).all(|w| w[0].end == w[1].start));
    assert!(chunks::ranges(&[], 240_000).is_empty());
}
#[test]
fn live_pieces_are_cut_and_overlap_where_it_is_quiet() {
    let live = speech(48_000, 0.5, Some(40_000..43_200));
    assert_eq!(chunks::live_cut(&live, 0, 48_000), 41_600);
    assert_eq!(chunks::live_cut(&speech(48_000, 0.5, None), 0, 48_000), 46_400);
    assert_eq!(chunks::live_cut(&live, 46_400, 48_000), 46_400);
    assert_eq!(chunks::live_cut(&[], 0, 0), 0);
    let steady = speech(100_000, 0.5, Some(80_000..83_200));
    assert_eq!(chunks::live_overlap_start(&steady, 90_000), 81_520);
    assert_eq!(chunks::live_overlap_start(&speech(100_000, 0.5, None), 90_000), 58_000);
    assert_eq!(chunks::live_overlap_start(&steady, 10_000), 0);
}
#[test]
fn speech_ends_in_a_pause() {
    let ends = |s: Vec<f32>| chunks::ends_in_pause(&s, 0, s.len());
    assert!(ends(speech(48_000, 0.5, Some(32_000..48_000))));
    assert!(!ends(speech(48_000, 0.5, None)));
    assert!(!ends(speech(48_000, 0.0, None)));
    assert!(!ends(speech(16_000, 0.5, None)));
}
#[test]
fn messages_travel_whole_and_a_closed_pipe_ends_them() {
    let said = wire::Response { id: uuid::Uuid::from_u128(7), status: wire::Status::Result, text: "é 新 🍋".into() };
    let mut pipe = vec![];
    wire::write(&mut pipe, &said).unwrap();
    let mut from = &pipe[..];
    assert_eq!(wire::read::<wire::Response>(&mut from).unwrap(), Some(said));
    assert_eq!(wire::read::<wire::Response>(&mut from).unwrap(), None);
    assert!(wire::read::<wire::Response>(&mut &[255u8, 255, 255, 255][..]).is_err());
}
