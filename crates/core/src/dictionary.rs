//! Definitions and synonyms of English words, from WordNet, and how they are said, from CMUdict.
//! The data is `data/dictionary.bin`, which `scripts/dictionary.mjs` writes and describes. It is part of the program,
//! so a lookup reads and unpacks only the few blocks its word needs, and nothing stays in memory.

use serde::Serialize;
use std::io::Read;

static DATA: &[u8] = include_bytes!("../data/dictionary.bin");
const MEANINGS: usize = 128;
/// A sense is illustrated, not proven.
const EXAMPLES: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Scope {
    #[default]
    Dictionary,
    Thesaurus,
}

impl Scope {
    pub const ALL: [Self; 2] = [Self::Dictionary, Self::Thesaurus];
    pub fn title(self) -> String {
        match self {
            Self::Dictionary => tr!("Dictionary"),
            Self::Thesaurus => tr!("Thesaurus"),
        }
    }
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Dictionary => "book.closed",
            Self::Thesaurus => "text.book.closed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Style {
    Plain,
    Example,
    /// Grammar and other labels: `noun`, `antonyms`.
    Label,
    /// A form the entry names.
    Strong,
    /// A foreign word.
    Italic,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Run {
    pub text: String,
    pub style: Style,
}

impl Run {
    pub fn new(text: impl Into<String>, style: Style) -> Self {
        Self { text: text.into(), style }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Block {
    Headword { word: String, homograph: Option<String>, pronunciation: Option<String> },
    PartOfSpeech { runs: Vec<Run> },
    Sense { number: Option<String>, runs: Vec<Run> },
    /// A `•` refinement of the sense above it.
    Subsense { runs: Vec<Run> },
    /// An aside, drawn apart from the definition it follows.
    Note { runs: Vec<Run> },
    /// A titled part after the senses.
    Section { title: String },
    Paragraph { runs: Vec<Run> },
}

fn joined(runs: &[Run]) -> String {
    runs.iter().map(|r| r.text.as_str()).collect()
}

impl Block {
    pub fn text(&self) -> String {
        match self {
            Self::Headword { word, homograph, pronunciation } => {
                let said = pronunciation.as_ref().map(|p| format!("| {p} |"));
                [Some(word.clone()), homograph.clone(), said].into_iter().flatten().collect::<Vec<_>>().join(" ")
            }
            Self::Sense { number: Some(n), runs } => format!("{n} {}", joined(runs)),
            Self::Subsense { runs } => format!("• {}", joined(runs)),
            Self::Section { title } => format!("\n{title}"),
            Self::Sense { runs, .. } | Self::PartOfSpeech { runs } | Self::Note { runs } | Self::Paragraph { runs } => joined(runs),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Entry {
    pub term: String,
    pub blocks: Vec<Block>,
}

impl Entry {
    /// What a copy carries: one line per block, so the pasted text keeps the page's shape.
    pub fn text(&self) -> String {
        self.blocks.iter().map(Block::text).collect::<Vec<_>>().join("\n")
    }
}

// ---- The file

fn number(at: usize) -> usize {
    u32::from_le_bytes(DATA[at * 4..at * 4 + 4].try_into().expect("four bytes")) as usize
}

/// One block of lines. Words come first, then meanings.
fn block(i: usize) -> String {
    let count = number(0) + number(1);
    let base = (3 + count) * 4 + number(2);
    let start = if i == 0 { 0 } else { number(2 + i) };
    let mut out = String::new();
    // The file is part of the program, so it can't be broken in a way a test would not have seen.
    let _ = flate2::read::DeflateDecoder::new(&DATA[base + start..base + number(3 + i)]).read_to_string(&mut out);
    out
}

#[derive(Debug, Clone)]
struct Word {
    title: String,
    said: Option<String>,
    /// By how much each is used: what kind of word, and its meanings.
    parts: Vec<(char, Vec<usize>)>,
}

fn word(name: &str) -> Option<Word> {
    let start = (3 + number(0) + number(1)) * 4;
    let firsts = std::str::from_utf8(&DATA[start..start + number(2)]).ok()?;
    let at = firsts.split('\n').take_while(|first| *first <= name).count().checked_sub(1)?;
    let text = block(at);
    let line = text.lines().find(|l| l.split('\t').next() == Some(name))?;
    let f: Vec<&str> = line.split('\t').collect();
    let part = |p: &str| Some((p.chars().next()?, p[1..].split(',').filter_map(|n| n.parse().ok()).collect()));
    Some(Word {
        title: if f[1].is_empty() { name } else { f[1] }.into(),
        said: Some(f[2].to_owned()).filter(|s| !s.is_empty()),
        parts: f[3].split(' ').filter_map(part).collect(),
    })
}

struct Meaning {
    words: Vec<String>,
    definition: String,
    examples: Vec<String>,
    similar: Vec<String>,
    /// Which of the words has which opposite.
    opposites: Vec<(String, String)>,
}

/// Reads meanings, keeping the block it read last: a word's meanings often lie together.
#[derive(Default)]
struct Meanings(Vec<(usize, String)>);

impl Meanings {
    fn get(&mut self, id: usize) -> Option<Meaning> {
        let at = id / MEANINGS;
        if !self.0.iter().any(|(i, _)| *i == at) {
            self.0.push((at, block(number(0) + at)));
        }
        let text = &self.0.iter().find(|(i, _)| *i == at)?.1;
        let f: Vec<&str> = text.split('\n').nth(id % MEANINGS)?.split('\t').collect();
        let list = |s: &str| s.split('|').filter(|w| !w.is_empty()).map(str::to_owned).collect::<Vec<_>>();
        Some(Meaning {
            words: list(f[0]),
            definition: f[1].into(),
            examples: list(f[2]),
            similar: list(f[3]),
            opposites: list(f[4]).iter().filter_map(|o| o.split_once('>').map(|(a, b)| (a.into(), b.into()))).collect(),
        })
    }
}

// ---- Which word is meant

/// A word, then the forms of it no rule leads back from.
const IRREGULAR: &str = "\
arise arose arisen|awake awoke awoken|be am is are was were been being|bear bore borne born|beat beaten|become became|begin began begun|\
bend bent|bet|bid bade bidden|bind bound|bite bit bitten|bleed bled|blow blew blown|break broke broken|breed bred|bring brought|build built|\
burn burnt|buy bought|catch caught|choose chose chosen|cling clung|come came|creep crept|deal dealt|dig dug|do does did done|draw drew drawn|\
dream dreamt|drink drank drunk|drive drove driven|dwell dwelt|eat ate eaten|fall fell fallen|feed fed|feel felt|fight fought|find found|\
flee fled|fling flung|fly flew flown|forbid forbade forbidden|forget forgot forgotten|forgive forgave forgiven|freeze froze frozen|get got gotten|\
give gave given|go goes went gone|grind ground|grow grew grown|hang hung|have has had|hear heard|hide hid hidden|hold held|keep kept|\
kneel knelt|know knew known|lay laid|lead led|lean leant|leap leapt|learn learnt|leave left|lend lent|lie lay lain lying|light lit|lose lost|\
make made|mean meant|meet met|mistake mistook mistaken|mow mown|pay paid|prove proven|ride rode ridden|ring rang rung|rise rose risen|\
run ran|saw sawn|say said|see saw seen|seek sought|sell sold|send sent|sew sewn|shake shook shaken|shear shorn|shine shone|shoot shot|\
show shown|shrink shrank shrunk|sing sang sung|sink sank sunk|sit sat|slay slew slain|sleep slept|slide slid|sling slung|smell smelt|sow sown|\
speak spoke spoken|speed sped|spell spelt|spend spent|spill spilt|spin spun|spit spat|spoil spoilt|spring sprang sprung|stand stood|\
steal stole stolen|stick stuck|sting stung|stink stank stunk|stride strode stridden|strike struck stricken|string strung|strive strove striven|\
swear swore sworn|sweep swept|swell swollen|swim swam swum|swing swung|take took taken|teach taught|tear tore torn|tell told|think thought|\
throw threw thrown|tread trod trodden|understand understood|undo undid undone|wake woke woken|wear wore worn|weave wove woven|weep wept|\
win won|wind wound|withdraw withdrew withdrawn|wring wrung|write wrote written|die dying|tie tying|\
good better best|bad worse worst|far farther farthest further furthest|little less least|many more most|well better best|\
child children|foot feet|tooth teeth|goose geese|mouse mice|louse lice|ox oxen|person people|die dice|penny pence|\
analysis analyses|axis axes|basis bases|crisis crises|diagnosis diagnoses|hypothesis hypotheses|oasis oases|parenthesis parentheses|\
synthesis syntheses|thesis theses|phenomenon phenomena|criterion criteria|datum data|medium media|bacterium bacteria|curriculum curricula|\
memorandum memoranda|stratum strata|index indices|appendix appendices|matrix matrices|vertex vertices|vortex vortices|cactus cacti|\
fungus fungi|nucleus nuclei|radius radii|stimulus stimuli|alumnus alumni|focus foci|syllabus syllabi|formula formulae|larva larvae|\
vertebra vertebrae|antenna antennae|genus genera|corpus corpora|schema schemata|stigma stigmata|quiz quizzes|this these|that those";

/// What an ending stands for, tried in this order for each kind of word.
const ENDINGS: [(char, &[(&str, &str)]); 3] = [
    ('n', &[("ses", "s"), ("xes", "x"), ("zes", "z"), ("ches", "ch"), ("shes", "sh"), ("oes", "o"), ("ies", "y"), ("ves", "f"), ("ves", "fe"), ("men", "man"), ("s", "")]),
    ('v', &[("ies", "y"), ("ied", "y"), ("es", "e"), ("es", ""), ("s", ""), ("ed", "e"), ("ed", ""), ("ing", "e"), ("ing", "")]),
    ('a', &[("ier", "y"), ("iest", "y"), ("er", "e"), ("est", "e"), ("er", ""), ("est", "")]),
];

/// `stopp` was written for `stop`.
fn single(stem: &str) -> Option<&str> {
    let mut last = stem.chars().rev();
    let (a, b) = (last.next()?, last.next()?);
    (a == b && !"aeiou".contains(a)).then(|| &stem[..stem.len() - a.len_utf8()])
}

fn plain(text: &str) -> String {
    let text = text.trim().trim_matches(|c: char| c.is_ascii_punctuation() && c != '.' && c != '\'').replace(['’', '‘'], "'");
    text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// The words a term may mean, the one it is spelled like first.
fn words(term: &str) -> Vec<Word> {
    let name = plain(term);
    if name.is_empty() {
        return vec![];
    }
    // `São Paulo`, `cafe`, `e mail`: as the lists write it.
    let folded = crate::text::fold(&name);
    let spellings = [name.clone(), folded, name.replace('-', " "), name.replace(' ', "-"), name.trim_end_matches("'s").to_owned()];
    let exact = spellings.iter().find_map(|s| word(s));
    let mut all: Vec<Word> = exact.into_iter().collect();
    for family in IRREGULAR.split('|') {
        let (base, forms) = family.split_once(' ').unwrap_or((family, ""));
        if forms.split(' ').any(|f| f == name) {
            all.extend(word(base));
        }
    }
    // `stopped` has a page of its own, and still belongs to `stop`. `number` has nothing to do with `numb`.
    let is_known = !all.is_empty();
    for (kind, endings) in ENDINGS {
        if is_known && (kind != 'v' || all.len() > 1 || all[0].parts.iter().any(|(k, _)| *k == 'v')) {
            continue;
        }
        let found = endings.iter().find_map(|(ending, instead)| {
            let stem = name.strip_suffix(ending).filter(|s| s.len() > 1)?;
            let is_it = |w: &Word| w.parts.iter().any(|(k, _)| *k == kind);
            let undoubled = || single(stem).filter(|_| instead.is_empty() && *ending != "s").and_then(word).filter(is_it);
            word(&format!("{stem}{instead}")).filter(is_it).or_else(undoubled)
        });
        all.extend(found.filter(|w| all.iter().all(|a| a.title != w.title)));
    }
    all
}

/// Blocking, but quick: the longest entry reads some fifty blocks.
pub fn look_up(term: &str, scope: Scope) -> Option<Entry> {
    let mut meanings = Meanings::default();
    let blocks: Vec<Block> = words(term).iter().flat_map(|w| page(w, scope, &mut meanings)).collect();
    (!blocks.is_empty()).then(|| Entry { term: term.trim().into(), blocks })
}

fn page(word: &Word, scope: Scope, meanings: &mut Meanings) -> Vec<Block> {
    let mut out = vec![];
    for (kind, ids) in &word.parts {
        let all: Vec<Meaning> = ids.iter().filter_map(|id| meanings.get(*id)).collect();
        let senses: Vec<Vec<Block>> = all.iter().map(|m| if scope == Scope::Dictionary { vec![defined(m)] } else { likened(word, m) }).filter(|s| !s.is_empty()).collect();
        if senses.is_empty() {
            continue;
        }
        let name = match kind {
            'n' => "noun",
            'v' => "verb",
            'a' => "adjective",
            _ => "adverb",
        };
        out.push(Block::PartOfSpeech { runs: vec![Run::new(name, Style::Label)] });
        let is_numbered = senses.len() > 1;
        for (i, mut sense) in senses.into_iter().enumerate() {
            if let Block::Sense { number, .. } = &mut sense[0] {
                *number = is_numbered.then(|| (i + 1).to_string());
            }
            out.extend(sense);
        }
    }
    if !out.is_empty() {
        out.insert(0, Block::Headword { word: word.title.clone(), homograph: None, pronunciation: word.said.clone() });
    }
    out
}

fn defined(m: &Meaning) -> Block {
    let examples = m.examples.iter().take(EXAMPLES).cloned().collect::<Vec<_>>().join(" | ");
    let ends = |s: &str| s.ends_with(['.', '!', '?']);
    let runs = if examples.is_empty() {
        vec![Run::new(if ends(&m.definition) { m.definition.clone() } else { format!("{}.", m.definition) }, Style::Plain)]
    } else {
        let examples = if ends(&examples) { examples } else { format!("{examples}.") };
        vec![Run::new(format!("{}: ", m.definition), Style::Plain), Run::new(examples, Style::Example)]
    };
    Block::Sense { number: None, runs }
}

/// The words of the same meaning, close ones after them, and its opposites.
fn likened(word: &Word, m: &Meaning) -> Vec<Block> {
    let mut like: Vec<&str> = vec![];
    for w in m.words.iter().chain(&m.similar) {
        if !w.eq_ignore_ascii_case(&word.title) && !like.contains(&w.as_str()) {
            like.push(w);
        }
    }
    let opposites: Vec<&str> = m.opposites.iter().filter(|(of, _)| of.eq_ignore_ascii_case(&word.title)).map(|(_, o)| o.as_str()).collect();
    if like.is_empty() && opposites.is_empty() {
        return vec![];
    }
    let meant = m.examples.first().unwrap_or(&m.definition);
    let mut runs = vec![Run::new(format!("{meant}: "), Style::Example)];
    let opposed = [Run::new("antonyms ", Style::Label), Run::new(opposites.join(", "), Style::Plain)];
    if like.is_empty() {
        runs.extend(opposed);
        return vec![Block::Sense { number: None, runs }];
    }
    runs.push(Run::new(like.join(", "), Style::Plain));
    let mut out = vec![Block::Sense { number: None, runs }];
    if !opposites.is_empty() {
        out.push(Block::Subsense { runs: opposed.into() });
    }
    out
}
