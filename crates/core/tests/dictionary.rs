use ajar_core::dictionary::{look_up, Block, Entry, Run, Scope, Style};

fn run(text: &str, style: Style) -> Run {
    Run::new(text, style)
}
fn text(term: &str, scope: Scope) -> String {
    look_up(term, scope).map(|e| e.text()).unwrap_or_default()
}
fn headwords(term: &str) -> Vec<String> {
    let blocks = look_up(term, Scope::Dictionary).map(|e| e.blocks).unwrap_or_default();
    blocks.into_iter().filter_map(|b| if let Block::Headword { word, .. } = b { Some(word) } else { None }).collect()
}

#[test]
fn the_copy_keeps_one_line_per_block() {
    let blocks = vec![
        Block::Headword { word: "man·go".into(), homograph: None, pronunciation: Some("ˈmaNGɡō".into()) },
        Block::PartOfSpeech {
            runs: vec![run("noun ", Style::Label), run("(", Style::Plain), run("plural ", Style::Label), run("mangoes", Style::Strong), run(")", Style::Plain)],
        },
        Block::Sense { number: Some("1".into()), runs: vec![run("a tropical fruit: ", Style::Plain), run("a ripe mango.", Style::Example)] },
        Block::Subsense { runs: vec![run("informal ", Style::Label), run("a mango tree", Style::Plain)] },
        Block::Sense { number: Some("2".into()), runs: vec![run("a hummingbird.", Style::Plain)] },
        Block::Note { runs: vec![run("Genus ", Style::Plain), run("Anthracothorax", Style::Italic)] },
        Block::Section { title: "ORIGIN".into() },
        Block::Paragraph { runs: vec![run("late 16th century: from Portuguese ", Style::Plain), run("manga", Style::Italic), run(".", Style::Plain)] },
    ];
    let wanted = "man·go | ˈmaNGɡō |\nnoun (plural mangoes)\n1 a tropical fruit: a ripe mango.\n• informal a mango tree\n2 a hummingbird.\n\
                  Genus Anthracothorax\n\nORIGIN\nlate 16th century: from Portuguese manga.";
    assert_eq!(Entry { term: "mango".into(), blocks }.text(), wanted);
}

#[test]
fn a_word_has_its_sound_its_kinds_and_numbered_senses() {
    let mango = text("mango", Scope::Dictionary);
    let lines: Vec<&str> = mango.lines().collect();
    assert_eq!(lines[0], "mango | ˈmæŋɡoʊ |");
    assert_eq!(lines[1], "noun");
    assert!(lines[2].starts_with("1 ") && lines[3].starts_with("2 "), "{mango}");
    assert!(mango.contains("tropical"), "{mango}");
    // The kind used most comes first.
    let run = look_up("run", Scope::Dictionary).unwrap();
    assert_eq!(run.blocks[1].text(), "verb");
}

#[test]
fn a_single_sense_has_no_number_and_an_example_follows_its_definition() {
    let entry = look_up("glabrous", Scope::Dictionary).unwrap();
    let wanted = vec![run("having no hair or similar growth; smooth: ", Style::Plain), run("glabrous stems | glabrous leaves | a glabrous scalp.", Style::Example)];
    assert_eq!(entry.blocks[2], Block::Sense { number: None, runs: wanted });
}

#[test]
fn forms_of_a_word_lead_to_it() {
    for (form, word) in [
        ("mangoes", "mango"), ("libraries", "library"), ("Running", "running"), ("sailed", "sail"), ("hoping", "hope"), ("children", "child"),
        ("went", "go"), ("happiest", "happy"), ("tastiest", "tasty"), ("wolves", "wolf"), ("  Tide  ", "tide"), ("tide's", "tide"), ("buses", "bus"),
        ("paris", "Paris"), ("ice-cream", "ice cream"), ("carried", "carry"), ("café", "cafe"),
    ] {
        assert_eq!(headwords(form).first().map(String::as_str), Some(word), "{form}");
    }
    assert_eq!(headwords("left"), ["left", "leave"]);
    assert_eq!(headwords("stopped"), ["stopped", "stop"]);
    assert_eq!(headwords("number"), ["number"]);
    assert_eq!(headwords("xqzzt"), [""; 0]);
    assert_eq!(headwords(""), [""; 0]);
    assert_eq!(headwords("zzzzzzzz"), [""; 0]);
}

#[test]
fn the_thesaurus_tells_synonyms_and_antonyms() {
    let good = text("good", Scope::Thesaurus);
    assert!(good.lines().any(|l| l.contains("satisfactory")), "{good}");
    assert!(good.contains("• antonyms bad"), "{good}");
    let alone = look_up("snowman", Scope::Thesaurus);
    assert_eq!(alone.map(|e| e.text()), None, "a word with no others like it has no page");
}

/// Every word can be found again, and every meaning it names is there.
#[test]
fn a_walk_through_the_alphabet_finds_pages() {
    for w in ["'hood", "a", "aardvark", "abacus", "harbour", "harbor", "mooring", "n", "new york", "quay", "zygote", "zulu", "0", "24/7"] {
        let entry = look_up(w, Scope::Dictionary).unwrap_or_else(|| panic!("{w}"));
        assert!(entry.blocks.len() > 2, "{w}: {}", entry.text());
    }
}
