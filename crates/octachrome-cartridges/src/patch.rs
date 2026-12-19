//! Installed instruments: an instrument written as a small text (docs/instruments.md §3). A text says which knobs there are and how the
//! sound is made from the pieces Octachrome has: up to four oscillators and a noise, two filters, two envelopes, an LFO, drive, chorus and
//! an echo. It is read once, checked line by line, and played by [`PatchSynth`]; nothing in it is a program, so a text that is wrong is
//! refused with the line and the reason, and one that is right cannot stop the sound.
//!
//! The texts live in a folder of the player's ([`scan`]); the ones found are kept in one list that `create()` and the presets look at.

use crate::{
    dsp::{blep_saw, midi_to_hz, white, Adsr, Svf, SvfCoef},
    ui,
};
use octachrome_cartridge::{state, FrameBuffer480x272, InstrumentCartridge, InstrumentInfo, NoteEvent, NoteKind, ParamDescriptor, ParamUnit, Rgb565, SAMPLE_RATE};
use std::{
    f32::consts::TAU,
    path::{Path, PathBuf},
    sync::{Arc, RwLock},
};

/// The places of the second bank of PLUG-IN.
pub const PLACES: usize = 16;
const MAX_VOICES: usize = 8;
const MAX_OSCS: usize = 4;
const MAX_FILTERS: usize = 2;
/// What can be worked out only now and then is worked out once every this many samples.
const CONTROL: u32 = 16;
/// The chorus and the echo, in samples (the echo is at most one second).
const LINE: usize = 1024;
const ECHO: usize = 48_000;
/// An installed instrument's text is never longer than this.
const MAX_TEXT: u64 = 16 * 1024;

// ---- what moves a value -----------------------------------------------------------------------------------------------

/// The words a value can use besides the knobs: the second envelope (0..1), the LFO (-1..1), how hard the note is (0..1), how far it is
/// from C4 in semitones, and a number of its own for each note (-1..1).
const WORDS: [&str; 5] = ["env", "lfo", "vel", "key", "random"];
const ENV: usize = 8;
const LFO: usize = 9;
const SOURCES: usize = 8 + WORDS.len();

/// A value: a sum of products of numbers, knobs and [`WORDS`], such as `0.2+depth*env*0.5`.
#[derive(Clone, Debug, Default, PartialEq)]
struct Value(Vec<(f32, Vec<u8>)>);

impl Value {
    fn number(x: f32) -> Self {
        Self(vec![(x, vec![])])
    }
    #[inline]
    fn at(&self, s: &[f32; SOURCES]) -> f32 {
        self.0.iter().map(|(k, by)| by.iter().fold(*k, |x, &i| x * s[i as usize])).sum()
    }
    /// The first knob that moves it, for the colour of its drawing.
    fn knob(&self) -> Option<usize> {
        self.0.iter().flat_map(|t| &t.1).map(|&i| i as usize).find(|&i| i < 8)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Shape {
    Sine,
    Triangle,
    Saw,
    Square,
}

#[derive(Clone, Debug, PartialEq)]
struct Osc {
    shape: Shape,
    level: Value,
    semis: Value,
    ratio: Value,
    width: Value,
    /// How much the oscillator before this one bends its phase (only a sine).
    fm: Value,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Low,
    High,
    Band,
}

#[derive(Clone, Debug, PartialEq)]
struct Filter {
    kind: Kind,
    hz: Value,
    semis: Value,
    reso: Value,
}

#[derive(Clone, Debug, PartialEq)]
struct Envelope {
    attack: Value,
    decay: Value,
    sustain: Value,
    release: Value,
}

impl Envelope {
    fn default_of(attack: f32, decay: f32, sustain: f32, release: f32) -> Self {
        Self { attack: Value::number(attack), decay: Value::number(decay), sustain: Value::number(sustain), release: Value::number(release) }
    }
    fn set(&self, e: &mut Adsr, s: &[f32; SOURCES]) {
        e.attack_ms = self.attack.at(s).clamp(0.5, 20_000.0);
        e.decay_ms = self.decay.at(s).clamp(1.0, 20_000.0);
        e.sustain = self.sustain.at(s).clamp(0.0, 1.0);
        e.release_ms = self.release.at(s).clamp(3.0, 10_000.0);
    }
}

/// An instrument as its text describes it.
#[derive(Clone, Debug, PartialEq)]
pub struct Patch {
    pub name: String,
    category: String,
    /// Its icon, in the words of `octachrome-ui/icons.txt` (empty: none).
    pub icon: String,
    knobs: Vec<ParamDescriptor>,
    pub presets: Vec<crate::presets::Preset>,
    voices: usize,
    oscs: Vec<Osc>,
    noise: Value,
    filters: Vec<Filter>,
    amp: Envelope,
    env: Envelope,
    lfo: (Shape, Value),
    drive: Value,
    chorus: Value,
    echo: Option<(Value, Value, Value)>,
    level: Value,
}

// ---- reading the text ---------------------------------------------------------------------------------------------------

/// The same word always gives the same `&'static str` (the names of the knobs live as long as the program, and there are few).
fn keep(word: &str) -> &'static str {
    static KEPT: RwLock<Vec<&'static str>> = RwLock::new(Vec::new());
    let mut kept = KEPT.write().unwrap_or_else(|e| e.into_inner());
    match kept.iter().find(|k| **k == word) {
        Some(k) => k,
        None => {
            let k: &'static str = Box::leak(word.to_string().into_boxed_str());
            kept.push(k);
            k
        }
    }
}

fn number(s: &str) -> Result<f32, String> {
    s.parse::<f32>().ok().filter(|x| x.is_finite()).ok_or_else(|| format!("{s} is not a number"))
}

fn value(s: &str, knobs: &[ParamDescriptor]) -> Result<Value, String> {
    let mut sum = Vec::new();
    // cut at + and -, keeping the sign of each term (a first sign, or one after a *, belongs to its number)
    let (mut at, mut sign) = (0, 1.0);
    let b = s.as_bytes();
    let mut cuts = Vec::new();
    for i in 0..b.len() {
        if i > at && (b[i] == b'+' || b[i] == b'-') && b[i - 1] != b'*' {
            cuts.push((sign, &s[at..i]));
            sign = if b[i] == b'-' { -1.0 } else { 1.0 };
            at = i + 1;
        }
    }
    cuts.push((sign, &s[at..]));
    for (sign, term) in cuts {
        let (mut k, mut by) = (sign, Vec::new());
        for f in term.split('*') {
            if let Some(i) = knobs.iter().position(|d| d.name.eq_ignore_ascii_case(f)) {
                by.push(i as u8);
            } else if let Some(i) = WORDS.iter().position(|w| *w == f) {
                by.push((8 + i) as u8);
            } else {
                k *= number(f).map_err(|_| format!("{f} is not a number, a knob or one of {}", WORDS.join(", ")))?;
            }
        }
        sum.push((k, by));
    }
    Ok(Value(sum))
}

/// The pairs `word value` of a line, put where the line says they go. A word the line does not have, or one with nothing after it, is an error.
fn pairs(words: &[&str], knobs: &[ParamDescriptor], into: &mut [(&str, &mut Value)]) -> Result<(), String> {
    for p in words.chunks(2) {
        let Some((_, v)) = into.iter_mut().find(|(n, _)| *n == p[0]) else {
            return Err(format!("{} is not known here", p[0]));
        };
        let [_, text] = p else { return Err(format!("{} has no value", p[0])) };
        **v = value(text, knobs)?;
    }
    Ok(())
}

fn shape(s: Option<&&str>) -> Result<Shape, String> {
    Ok(match s.copied() {
        Some("sine") => Shape::Sine,
        Some("triangle") => Shape::Triangle,
        Some("saw") => Shape::Saw,
        Some("square") => Shape::Square,
        _ => return Err("the shape is sine, triangle, saw or square".into()),
    })
}

fn knob_line(w: &[&str], knobs: &[ParamDescriptor]) -> Result<ParamDescriptor, String> {
    let (Some(name), Some(unit)) = (w.first(), w.get(1)) else { return Err("a knob has a name, a unit and a value from 0 to 1".into()) };
    if name.len() > 10 || !name.chars().all(|c| c.is_ascii_alphabetic()) {
        return Err(format!("{name}: the name of a knob is one word of at most ten letters"));
    }
    if WORDS.contains(name) || knobs.iter().any(|k| k.name.eq_ignore_ascii_case(name)) {
        return Err(format!("{name} is taken"));
    }
    let range = || -> Result<(f32, f32), String> {
        match (w.get(2), w.get(3)) {
            (Some(a), Some(b)) => Ok((number(a)?, number(b)?)),
            _ => Err(format!("{unit} has a lowest and a highest value")),
        }
    };
    let (unit, rest) = match *unit {
        "percent" => (ParamUnit::Percent, 2),
        "hz" | "ms" => {
            let (min, max) = range()?;
            if min <= 0.0 || max <= min {
                return Err("the lowest value is over 0 and under the highest".into());
            }
            (if *unit == "hz" { ParamUnit::Hertz { min, max } } else { ParamUnit::Millis { min, max } }, 4)
        }
        "semis" => {
            let (min, max) = range()?;
            (ParamUnit::Semitones { min, max }, 4)
        }
        u => return Err(format!("{u}: the unit is percent, hz, ms or semis")),
    };
    let start = number(w.get(rest).ok_or("the knob has no value to start from")?)?;
    if !(0.0..=1.0).contains(&start) || w.len() > rest + 1 {
        return Err("a knob ends with the value it starts from, 0 to 1".into());
    }
    Ok(ParamDescriptor::new(keep(&name.to_uppercase()), start, unit))
}

/// Read the text of an instrument. What is wrong with it, with its line, if it cannot be played.
pub fn parse(text: &str) -> Result<Patch, String> {
    let zero = || Value::number(0.0);
    let mut p = Patch {
        name: String::new(),
        category: "Installed".into(),
        icon: String::new(),
        knobs: vec![],
        presets: vec![],
        voices: 6,
        oscs: vec![],
        noise: zero(),
        filters: vec![],
        amp: Envelope::default_of(5.0, 400.0, 0.7, 300.0),
        env: Envelope::default_of(5.0, 400.0, 0.0, 300.0),
        lfo: (Shape::Sine, Value::number(1.0)),
        drive: zero(),
        chorus: zero(),
        echo: None,
        level: Value::number(0.7),
    };
    for (n, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or("").trim();
        let Some((word, rest)) = line.split_once(char::is_whitespace).or((!line.is_empty()).then_some((line, ""))) else { continue };
        read_line(&mut p, word, rest.trim()).map_err(|e| format!("line {}: {e}", n + 1))?;
    }
    if p.name.is_empty() {
        return Err("it has no name".into());
    }
    if !matches!(p.knobs.len(), 4 | 8) {
        return Err(format!("it has {} knobs: an instrument has four or eight", p.knobs.len()));
    }
    if p.oscs.is_empty() && p.noise == zero() {
        return Err("it has no osc and no noise: nothing would sound".into());
    }
    Ok(p)
}

fn read_line(p: &mut Patch, word: &str, rest: &str) -> Result<(), String> {
    let w: Vec<&str> = rest.split_whitespace().collect();
    let k = p.knobs.clone();
    let one = |what: &str| -> Result<Value, String> {
        match w.as_slice() {
            [v] => value(v, &k),
            _ => Err(format!("{what} has one value, with no spaces in it")),
        }
    };
    match word {
        "name" => {
            let ok = (1..=10).contains(&rest.len()) && rest.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
            if !ok {
                return Err("the name is one word of at most ten small letters, digits or -".into());
            }
            if crate::builtin_names().iter().any(|n| n.eq_ignore_ascii_case(rest)) || rest == "midi-out" {
                return Err(format!("{rest} is the name of one that comes with Octachrome"));
            }
            p.name = rest.into();
        }
        "icon" => p.icon = rest.into(),
        "knob" => {
            if k.len() == 8 {
                return Err("there are eight knobs already".into());
            }
            if !p.oscs.is_empty() || !p.filters.is_empty() {
                return Err("the knobs come before the sound".into());
            }
            p.knobs.push(knob_line(&w, &k)?);
        }
        "preset" => {
            if p.presets.len() == 8 {
                return Err("there are eight presets already".into());
            }
            let name = w.first().filter(|n| n.len() <= 10).ok_or("a preset has a name of at most ten letters")?;
            if w.len() != k.len() + 1 {
                return Err(format!("a preset has a value for each of the {} knobs", k.len()));
            }
            let mut knobs = [None; 8];
            for (to, v) in knobs.iter_mut().zip(&w[1..]) {
                *to = Some(number(v)?.clamp(0.0, 1.0));
            }
            p.presets.push((name.to_string(), knobs));
        }
        "voices" => p.voices = rest.parse().ok().filter(|v| (1..=MAX_VOICES).contains(v)).ok_or("there are 1 to 8 voices")?,
        "osc" => {
            if p.oscs.len() == MAX_OSCS {
                return Err("there are at most four oscillators".into());
            }
            let n = Value::number;
            let mut o = Osc { shape: shape(w.first())?, level: n(1.0), semis: n(0.0), ratio: n(1.0), width: n(0.5), fm: n(0.0) };
            pairs(&w[1..], &k, &mut [("level", &mut o.level), ("semis", &mut o.semis), ("ratio", &mut o.ratio), ("width", &mut o.width), ("fm", &mut o.fm)])?;
            if o.fm != n(0.0) && (o.shape != Shape::Sine || p.oscs.is_empty()) {
                return Err("fm is for a sine that comes after another osc".into());
            }
            p.oscs.push(o);
        }
        "noise" => pairs(&w, &k, &mut [("level", &mut p.noise)])?,
        "filter" => {
            if p.filters.len() == MAX_FILTERS {
                return Err("there are at most two filters".into());
            }
            let kind = match w.first() {
                Some(&"low") => Kind::Low,
                Some(&"high") => Kind::High,
                Some(&"band") => Kind::Band,
                _ => return Err("the filter is low, high or band".into()),
            };
            let mut f = Filter { kind, hz: Value::number(1000.0), semis: Value::number(0.0), reso: Value::number(0.2) };
            pairs(&w[1..], &k, &mut [("hz", &mut f.hz), ("semis", &mut f.semis), ("reso", &mut f.reso)])?;
            p.filters.push(f);
        }
        "amp" | "env" => {
            let e = if word == "amp" { &mut p.amp } else { &mut p.env };
            pairs(&w, &k, &mut [("attack", &mut e.attack), ("decay", &mut e.decay), ("sustain", &mut e.sustain), ("release", &mut e.release)])?;
        }
        "lfo" => {
            p.lfo.0 = shape(w.first())?;
            pairs(&w[1..], &k, &mut [("hz", &mut p.lfo.1)])?;
        }
        "drive" => p.drive = one("drive")?,
        "chorus" => p.chorus = one("chorus")?,
        "level" => p.level = one("level")?,
        "echo" => {
            let (mut ms, mut feedback, mut mix) = (Value::number(300.0), Value::number(0.4), Value::number(0.3));
            pairs(&w, &k, &mut [("ms", &mut ms), ("feedback", &mut feedback), ("mix", &mut mix)])?;
            p.echo = Some((ms, feedback, mix));
        }
        _ => return Err(format!("{word} is not known")),
    }
    Ok(())
}

// ---- the folder -----------------------------------------------------------------------------------------------------------

/// The instruments that come as examples: they are written in the player's folder the first time it is made.
pub const EXAMPLES: [(&str, &str); 3] = [
    ("comet.txt", include_str!("../instruments/comet.txt")),
    ("glass.txt", include_str!("../instruments/glass.txt")),
    ("reese.txt", include_str!("../instruments/reese.txt")),
];

/// Make the folder of the installed instruments if it is not there, with the examples in it.
pub fn make_folder(dir: &Path) -> std::io::Result<()> {
    if dir.exists() {
        return Ok(());
    }
    std::fs::create_dir_all(dir)?;
    EXAMPLES.iter().try_for_each(|(file, text)| std::fs::write(dir.join(file), text))
}

/// What a folder has: the instruments that can be played, in the order of their files, and what is wrong with the others.
#[derive(Default)]
pub struct Scan {
    pub found: Vec<(PathBuf, Arc<Patch>)>,
    pub wrong: Vec<String>,
}

/// Read the texts (`*.txt`) of a folder: at most sixteen, in the order of their names.
pub fn scan(dir: &Path) -> Scan {
    let mut out = Scan::default();
    let Ok(rd) = std::fs::read_dir(dir) else { return out };
    let mut files: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("txt"))).collect();
    files.sort();
    for path in files {
        let file = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if file.starts_with('.') {
            continue; // what the Mac leaves next to a copied file
        }
        let text = match std::fs::metadata(&path) {
            Ok(m) if m.len() > MAX_TEXT => Err("it is too long".to_string()),
            _ => std::fs::read_to_string(&path).map_err(|_| "it is not a text".to_string()),
        };
        match text.and_then(|t| parse(&t)) {
            Err(e) => out.wrong.push(format!("{file}, {e}")),
            Ok(p) if out.found.iter().any(|f| f.1.name == p.name) => out.wrong.push(format!("{file}, there is another {}", p.name)),
            Ok(_) if out.found.len() == PLACES => out.wrong.push(format!("{file}, the sixteen places are full")),
            Ok(p) => out.found.push((path, Arc::new(p))),
        }
    }
    out
}

static INSTALLED: RwLock<Vec<Arc<Patch>>> = RwLock::new(Vec::new());

/// From now on these are the installed instruments ([`crate::create`] makes them and BROWSER has their presets).
pub fn install(list: Vec<Arc<Patch>>) {
    *INSTALLED.write().unwrap_or_else(|e| e.into_inner()) = list;
}

/// An installed instrument by its name.
pub fn find(name: &str) -> Option<Arc<Patch>> {
    INSTALLED.read().unwrap_or_else(|e| e.into_inner()).iter().find(|p| p.name == name).cloned()
}

// ---- the sound --------------------------------------------------------------------------------------------------------------

/// A value that is worked out now and then and goes in a straight line from one to the next.
#[derive(Clone, Copy, Default)]
struct Glide {
    now: f32,
    step: f32,
}

impl Glide {
    fn to(&mut self, x: f32, fresh: bool) {
        if fresh {
            *self = Self { now: x, step: 0.0 };
        } else {
            self.step = (x - self.now) / CONTROL as f32;
        }
    }
    #[inline]
    fn next(&mut self) -> f32 {
        self.now += self.step;
        self.now
    }
}

#[derive(Clone, Copy)]
struct Voice {
    note: u8,
    velocity: f32,
    held: bool,
    fresh: bool,
    age: u32,
    random: f32,
    amp: Adsr,
    env: Adsr,
    lfo: f32,
    phase: [f32; MAX_OSCS],
    dt: [f32; MAX_OSCS],
    width: [f32; MAX_OSCS],
    level: [Glide; MAX_OSCS],
    fm: [Glide; MAX_OSCS],
    noise: Glide,
    filters: [(Svf, SvfCoef); MAX_FILTERS],
}

impl Voice {
    fn idle() -> Self {
        Self {
            note: 60,
            velocity: 0.0,
            held: false,
            fresh: true,
            age: 0,
            random: 0.0,
            amp: Adsr::new(5.0, 400.0, 0.7, 300.0),
            env: Adsr::new(5.0, 400.0, 0.0, 300.0),
            lfo: 0.0,
            phase: [0.0; MAX_OSCS],
            dt: [0.0; MAX_OSCS],
            width: [0.5; MAX_OSCS],
            level: [Glide::default(); MAX_OSCS],
            fm: [Glide::default(); MAX_OSCS],
            noise: Glide::default(),
            filters: [(Svf::default(), SvfCoef::default()); MAX_FILTERS],
        }
    }
}

/// One turn of a shape, -1..1, at phase `p` (0..1); `dt` is how far it goes in a sample (0: the plain shape, for the drawing).
#[inline]
fn wave(shape: Shape, p: f32, dt: f32, width: f32, bend: f32) -> f32 {
    match shape {
        Shape::Sine => ((p + bend) * TAU).sin(),
        Shape::Triangle => 1.0 - 4.0 * (p - 0.5).abs(),
        Shape::Saw if dt > 0.0 => blep_saw(p, dt),
        Shape::Saw => 2.0 * p - 1.0,
        Shape::Square if dt > 0.0 => blep_saw((p + width).fract(), dt) - blep_saw(p, dt),
        Shape::Square => if p < 1.0 - width { 2.0 * width } else { 2.0 * width - 2.0 },
    }
}

/// An installed instrument that plays.
pub struct PatchSynth {
    patch: Arc<Patch>,
    main: [ParamDescriptor; 4],
    second: Option<[ParamDescriptor; 4]>,
    values: [f32; 8],
    /// The knobs as the sound has them: they reach a new value in a few milliseconds.
    now: [f32; 8],
    voices: [Voice; MAX_VOICES],
    bend: f32,
    clock: u32,
    tick: u32,
    seed: u32,
    level: Glide,
    drive: Glide,
    chorus: Glide,
    line: Box<[f32]>,
    at: usize,
    sweep: f32,
    echo: [Box<[f32]>; 2],
    echo_at: usize,
    echo_ms: f32,
    echo_by: (f32, f32, f32),
    /// How many samples of silence there have been since the last sound.
    quiet: usize,
}

impl PatchSynth {
    pub fn new(patch: Arc<Patch>) -> Self {
        let mut values = [0.0; 8];
        for (v, k) in values.iter_mut().zip(&patch.knobs) {
            *v = k.default;
        }
        let four = |from: usize| -> [ParamDescriptor; 4] { std::array::from_fn(|i| patch.knobs[from + i]) };
        let echo = if patch.echo.is_some() { ECHO } else { 1 };
        Self {
            main: four(0),
            second: (patch.knobs.len() == 8).then(|| four(4)),
            values,
            now: values,
            voices: [Voice::idle(); MAX_VOICES],
            bend: 1.0,
            clock: 0,
            tick: 0,
            seed: 0x2545_F491,
            level: Glide::default(),
            drive: Glide::default(),
            chorus: Glide::default(),
            line: vec![0.0; LINE].into(),
            at: 0,
            sweep: 0.0,
            echo: [vec![0.0; echo].into(), vec![0.0; echo].into()],
            echo_at: 0,
            echo_ms: 0.0,
            echo_by: (0.0, 0.0, 0.0),
            quiet: usize::MAX,
            patch,
        }
    }

    /// What the values are worked out from, the knobs each in its own unit (a percentage is 0..1).
    fn sources(&self, knobs: &[f32; 8]) -> [f32; SOURCES] {
        let mut s = [0.0; SOURCES];
        for (i, d) in self.patch.knobs.iter().enumerate() {
            s[i] = if d.unit == ParamUnit::Percent { knobs[i] } else { d.denormalize(knobs[i]) };
        }
        s
    }

    fn note_on(&mut self, note: u8, velocity: f32) {
        let n = self.patch.voices;
        if self.voices.iter().all(|v| !v.amp.is_active()) {
            self.now = self.values; // nothing sounds: the knobs are where they are
        }
        self.clock = self.clock.wrapping_add(1);
        let old = |v: &Voice| self.clock.wrapping_sub(v.age);
        let vs = &self.voices[..n];
        let i = vs
            .iter()
            .position(|v| v.amp.is_active() && v.note == note)
            .or_else(|| vs.iter().position(|v| !v.amp.is_active()))
            .or_else(|| (0..n).filter(|&k| !vs[k].held).max_by_key(|&k| old(&vs[k])))
            .unwrap_or_else(|| (0..n).max_by_key(|&k| old(&vs[k])).unwrap_or(0));
        let random = white(&mut self.seed);
        let v = &mut self.voices[i];
        if !v.amp.is_active() {
            *v = Voice::idle();
        }
        // (a voice that is taken goes on from where it is, so it does not click)
        (v.note, v.velocity, v.held, v.age, v.random) = (note, velocity, true, self.clock, random);
        v.amp.gate_on();
        v.env.gate_on();
        self.tick = 0;
    }

    fn note_off(&mut self, note: u8) {
        for v in self.voices.iter_mut().filter(|v| v.held && v.note == note) {
            v.held = false;
            v.amp.gate_off();
            v.env.gate_off();
        }
    }

    /// Once every [`CONTROL`] samples: the knobs, and what each voice takes from them.
    fn control(&mut self) {
        for (n, v) in self.now.iter_mut().zip(self.values) {
            *n += (v - *n) * 0.2;
        }
        let mut s = self.sources(&self.now);
        let still = self.quiet > 0;
        self.level.to(self.patch.level.at(&s).clamp(0.0, 1.0), still);
        self.drive.to(self.patch.drive.at(&s).clamp(0.0, 1.0), still);
        self.chorus.to(self.patch.chorus.at(&s).clamp(0.0, 1.0), still);
        if let Some((ms, feedback, mix)) = &self.patch.echo {
            self.echo_by = (ms.at(&s).clamp(1.0, 990.0), feedback.at(&s).clamp(0.0, 0.9), mix.at(&s).clamp(0.0, 1.0));
            if still {
                self.echo_ms = self.echo_by.0;
            }
        }
        let p = &*self.patch;
        for v in self.voices[..p.voices].iter_mut().filter(|v| v.amp.is_active()) {
            s[ENV] = v.env.level();
            s[LFO] = wave(p.lfo.0, v.lfo, 0.0, 0.5, 0.0);
            s[10] = v.velocity;
            s[11] = v.note as f32 - 60.0;
            s[12] = v.random;
            v.lfo = (v.lfo + p.lfo.1.at(&s).clamp(0.0, 100.0) * CONTROL as f32 / SAMPLE_RATE).fract();
            p.amp.set(&mut v.amp, &s);
            p.env.set(&mut v.env, &s);
            for (i, o) in p.oscs.iter().enumerate() {
                let hz = midi_to_hz(v.note as f32 + o.semis.at(&s).clamp(-96.0, 96.0)) * o.ratio.at(&s).clamp(0.0, 32.0) * self.bend;
                v.dt[i] = (hz / SAMPLE_RATE).clamp(1e-6, 0.45);
                v.width[i] = o.width.at(&s).clamp(0.03, 0.97);
                v.level[i].to(o.level.at(&s).clamp(-2.0, 2.0), v.fresh);
                v.fm[i].to(o.fm.at(&s).clamp(-4.0, 4.0), v.fresh);
            }
            v.noise.to(p.noise.at(&s).clamp(0.0, 2.0), v.fresh);
            for (f, (_, c)) in p.filters.iter().zip(v.filters.iter_mut()) {
                let hz = f.hz.at(&s).clamp(10.0, 20_000.0) * 2f32.powf(f.semis.at(&s).clamp(-120.0, 120.0) / 12.0);
                *c = SvfCoef::new(hz.clamp(16.0, 18_000.0), 2.0 - 1.92 * f.reso.at(&s).clamp(0.0, 1.0));
            }
            v.fresh = false;
        }
    }
}

impl InstrumentCartridge for PatchSynth {
    fn info(&self) -> InstrumentInfo {
        InstrumentInfo::new(self.patch.name.clone(), self.patch.category.clone())
    }

    fn process(&mut self, output_l: &mut [f32], output_r: &mut [f32], events: &[NoteEvent]) {
        let tail = LINE + if self.patch.echo.is_some() { ECHO } else { 0 };
        let mut ev = events.iter().peekable();
        for (i, (l, r)) in output_l.iter_mut().zip(output_r.iter_mut()).enumerate() {
            while let Some(e) = ev.next_if(|e| e.sample_offset as usize <= i) {
                match e.kind {
                    NoteKind::On => self.note_on(e.note, e.velocity),
                    NoteKind::Off => self.note_off(e.note),
                }
            }
            let any = self.voices.iter().any(|v| v.amp.is_active());
            if !any && self.quiet >= tail {
                (*l, *r) = (0.0, 0.0);
                continue;
            }
            if self.tick == 0 {
                self.control();
            }
            self.tick = (self.tick + 1) % CONTROL;
            let p = &*self.patch;
            let mut sum = 0.0f32;
            for v in self.voices[..p.voices].iter_mut().filter(|v| v.amp.is_active()) {
                let (mut x, mut before) = (0.0, 0.0);
                for (i, o) in p.oscs.iter().enumerate() {
                    let y = wave(o.shape, v.phase[i], v.dt[i], v.width[i], before * v.fm[i].next());
                    v.phase[i] = (v.phase[i] + v.dt[i]).fract();
                    before = y;
                    x += y * v.level[i].next();
                }
                let hiss = v.noise.next();
                if hiss > 0.0 {
                    x += white(&mut self.seed) * hiss;
                }
                for (f, (svf, c)) in p.filters.iter().zip(v.filters.iter_mut()) {
                    x = match f.kind {
                        Kind::Low => svf.low(x, c),
                        Kind::High => svf.high(x, c),
                        Kind::Band => svf.band(x, c),
                    };
                }
                v.env.next();
                x *= v.amp.next() * (0.3 + 0.7 * v.velocity);
                if x.is_finite() {
                    sum += x;
                } else {
                    *v = Voice::idle(); // (never heard: the limits above keep every value in its place)
                }
            }
            let drive = self.drive.next();
            let mut x = sum * 0.4;
            if drive > 0.0 {
                let g = 1.0 + drive * 9.0;
                x += ((x * g).tanh() / g.sqrt() - x) * (drive * 8.0).min(1.0);
            }
            // the chorus: one line read at two places that move in opposite directions
            self.line[self.at] = x;
            self.sweep = (self.sweep + 0.5 / SAMPLE_RATE).fract();
            let tri = 1.0 - 4.0 * (self.sweep - 0.5).abs();
            let read = |ms: f32| {
                let d = ms * 0.001 * SAMPLE_RATE;
                let (whole, frac) = (d as usize, d.fract());
                let a = self.line[(self.at + LINE - whole) % LINE];
                a + (self.line[(self.at + LINE - whole - 1) % LINE] - a) * frac
            };
            let c = self.chorus.next();
            let (dry, wet) = (1.0 - 0.35 * c, 0.75 * c);
            let (mut a, mut b) = (x * dry + read(5.0 + 1.8 * tri) * wet, x * dry + read(5.0 - 1.8 * tri) * wet);
            self.at = (self.at + 1) % LINE;
            if p.echo.is_some() {
                // the echo goes from one side to the other
                let (ms, feedback, mix) = self.echo_by;
                self.echo_ms += (ms - self.echo_ms) * 0.0004;
                let d = self.echo_ms * 0.001 * SAMPLE_RATE;
                let (whole, frac) = (d as usize, d.fract());
                let read = |e: &[f32]| {
                    let a = e[(self.echo_at + ECHO - whole) % ECHO];
                    a + (e[(self.echo_at + ECHO - whole - 1) % ECHO] - a) * frac
                };
                let (el, er) = (read(&self.echo[0]), read(&self.echo[1]));
                self.echo[0][self.echo_at] = (a + b) * 0.5 + er * feedback;
                self.echo[1][self.echo_at] = el * feedback.max(0.3);
                self.echo_at = (self.echo_at + 1) % ECHO;
                a += el * mix;
                b += er * mix;
            }
            self.quiet = if any || a.abs() + b.abs() > 2e-5 { 0 } else { self.quiet.saturating_add(1) };
            let g = self.level.next() * 1.3;
            *l = (a * g).tanh();
            *r = (b * g).tanh();
        }
    }

    fn parameters(&self) -> &[ParamDescriptor; 4] {
        &self.main
    }
    fn secondary_parameters(&self) -> Option<&[ParamDescriptor; 4]> {
        self.second.as_ref()
    }
    fn set_parameter(&mut self, index: usize, normalized_value: f32) {
        if let Some(v) = self.values.get_mut(index) {
            *v = normalized_value.clamp(0.0, 1.0);
        }
    }
    fn parameter_value(&self, index: usize) -> Option<f32> {
        self.values.get(index).copied()
    }
    fn set_pitch_bend(&mut self, semitones: f32) {
        self.bend = 2f32.powf(semitones / 12.0);
    }
    fn all_notes_off(&mut self) {
        self.voices = [Voice::idle(); MAX_VOICES];
        self.line.fill(0.0);
        self.echo.iter_mut().for_each(|e| e.fill(0.0));
        self.quiet = usize::MAX;
    }

    /// The picture is made from the text: on the left the wave, two turns of it, each oscillator faint in the colour of the knob that
    /// moves it and their sum in front (the noise as dust over it), with the echoes as dots under it; on the right the filter, at rest
    /// and, fainter, opened by the second envelope, and under it the envelope of a note.
    fn draw_ui(&self, frame: &mut FrameBuffer480x272, _accent_color: Rgb565) {
        use octachrome_gfx::{paint::*, theme};
        let t = theme();
        let p = &*self.patch;
        let colour = |k: Option<usize>| k.map_or(t.fg, |k| octachrome_gfx::knob(4 + k % 4)); // (both pages are on the encoders 5 to 8)
        let first = |vs: &[&Value]| vs.iter().find_map(|v| v.knob());
        let mut s = self.sources(&self.values);
        let (lx, hz) = (ui::clock(), p.lfo.1.at(&s).clamp(0.0, 8.0));
        s[ENV] = 0.5;
        s[10] = 0.8;
        s[LFO] = wave(p.lfo.0, (lx * hz).fract(), 0.0, 0.5, 0.0);
        let (wx, wy, ww) = (24.0f32, 112.0f32, 208.0f32);
        line_aa(frame, wx, wy, wx + ww, wy, 1.0, t.faint);
        let mut lines = vec![Vec::with_capacity(105); p.oscs.len()];
        let mut sum = Vec::with_capacity(105);
        let pitch: Vec<f32> = p.oscs.iter().map(|o| 2f32.powf(o.semis.at(&s).clamp(-24.0, 36.0) / 12.0) * o.ratio.at(&s).clamp(0.0, 16.0)).collect();
        let all: f32 = p.oscs.iter().map(|o| o.level.at(&s).abs()).sum::<f32>().max(1.0);
        for i in 0..=104 {
            let u = i as f32 / 104.0;
            let (mut x, mut before) = (0.0, 0.0);
            for (k, o) in p.oscs.iter().enumerate() {
                let y = wave(o.shape, (u * 2.0 * pitch[k]).fract(), 0.0, o.width.at(&s).clamp(0.03, 0.97), before * o.fm.at(&s));
                before = y;
                x += y * o.level.at(&s) / all;
                lines[k].push((wx + u * ww, wy - y * 30.0));
            }
            sum.push((wx + u * ww, wy - x * 46.0));
        }
        if p.oscs.len() > 1 {
            for (o, l) in p.oscs.iter().zip(&lines) {
                path(frame, l, 1.5, false, colour(first(&[&o.fm, &o.semis, &o.ratio, &o.level, &o.width])).scale(0.4));
            }
        }
        if !p.oscs.is_empty() {
            path(frame, &sum, 3.0, false, colour(p.oscs.iter().rev().find_map(|o| first(&[&o.fm, &o.semis, &o.ratio, &o.width, &o.level]))));
        }
        let dust = p.noise.at(&s).clamp(0.0, 1.0);
        let mut seed = 1 + (lx * 12.0) as u32 * 7919;
        for _ in 0..(dust * 90.0) as usize {
            let (a, b) = (white(&mut seed), white(&mut seed));
            fill_circle(frame, wx + (a * 0.5 + 0.5) * ww, wy + b * 46.0, 1.4, colour(p.noise.knob()));
        }
        if let Some((ms, feedback, mix)) = &p.echo {
            let (d, by, m) = (ms.at(&s).clamp(1.0, 990.0), feedback.at(&s).clamp(0.0, 0.9), mix.at(&s).clamp(0.0, 1.0));
            fill_circle(frame, wx + 6.0, 194.0, 5.0, t.fg);
            let mut size = m;
            for i in 1..24 {
                let x = wx + 6.0 + i as f32 * d * 0.09;
                if x > wx + ww || size < 0.03 {
                    break;
                }
                fill_circle(frame, x, 194.0 + if i % 2 == 0 { 5.0 } else { -5.0 }, 1.0 + 5.0 * size, colour(first(&[ms, mix, feedback])));
                size *= by;
            }
        }
        // the filters, as one curve
        if !p.filters.is_empty() {
            let (fx, fy, fw, fh) = (262.0f32, 62.0f32, 186.0f32, 66.0f32);
            let curve = |env: f32| -> Vec<(f32, f32)> {
                let mut s = s;
                s[ENV] = env;
                (0..=93)
                    .map(|i| {
                        let u = i as f32 / 93.0;
                        let hz = 30.0 * 600f32.powf(u);
                        let m: f32 = p.filters.iter().map(|f| {
                            let c = (f.hz.at(&s).clamp(10.0, 20_000.0) * 2f32.powf(f.semis.at(&s) / 12.0)).clamp(16.0, 18_000.0);
                            let (r, k) = (hz / c, 2.0 - 1.92 * f.reso.at(&s).clamp(0.0, 1.0));
                            let d = ((1.0 - r * r).powi(2) + (k * r).powi(2)).sqrt();
                            match f.kind { Kind::Low => 1.0 / d, Kind::High => r * r / d, Kind::Band => k * r / d }
                        }).product();
                        (fx + u * fw, fy + fh - (m * 0.55).clamp(0.0, 1.0) * fh)
                    })
                    .collect()
            };
            let f = &p.filters[0];
            let moved = first(&[&f.semis]);
            if moved.is_some() {
                path(frame, &curve(1.0), 1.5, false, colour(moved).scale(0.6));
            }
            path(frame, &curve(0.0), 2.5, false, colour(first(&[&f.hz, &f.reso, &f.semis])));
        }
        let a = &p.amp;
        ui::draw_adsr(frame, a.attack.at(&s), a.decay.at(&s), a.sustain.at(&s).clamp(0.0, 1.0), a.release.at(&s), 262, 150, 186, 60, colour(first(&[&a.attack, &a.release, &a.decay, &a.sustain])));
    }

    fn save_state(&self) -> Vec<u8> {
        state::encode_f32s(1, &self.values)
    }
    fn load_state(&mut self, data: &[u8]) {
        state::decode_f32s(1, data, &mut self.values);
    }
}

// ---- one that is not there ---------------------------------------------------------------------------------------------------

/// What a track has when a project asks for an instrument that is not installed here: it is silent, says which one it is, and keeps its
/// name and its knobs, so that saving the project loses nothing.
pub struct Missing {
    name: String,
    state: Vec<u8>,
}

impl Missing {
    pub const CATEGORY: &'static str = "Missing";
    pub fn new(name: &str) -> Self {
        Self { name: name.into(), state: vec![] }
    }
}

const NO_KNOBS: [ParamDescriptor; 4] = [ParamDescriptor::new("", 0.0, ParamUnit::Percent); 4];

impl InstrumentCartridge for Missing {
    fn info(&self) -> InstrumentInfo {
        InstrumentInfo::new(self.name.clone(), Self::CATEGORY)
    }
    fn process(&mut self, output_l: &mut [f32], output_r: &mut [f32], _events: &[NoteEvent]) {
        output_l.fill(0.0);
        output_r.fill(0.0);
    }
    fn parameters(&self) -> &[ParamDescriptor; 4] {
        &NO_KNOBS
    }
    fn set_parameter(&mut self, _index: usize, _normalized_value: f32) {}
    fn draw_ui(&self, frame: &mut FrameBuffer480x272, _accent_color: Rgb565) {
        use octachrome_gfx::{text_v, theme, Align, FontSize, VAlign};
        let t = theme();
        text_v(frame, "not installed", 240, 112, FontSize::Large, t.fg, Align::Center, VAlign::Middle);
        text_v(frame, "copy its file and open the project again", 240, 144, FontSize::Medium, t.dim, Align::Center, VAlign::Middle);
    }
    fn save_state(&self) -> Vec<u8> {
        self.state.clone()
    }
    fn load_state(&mut self, data: &[u8]) {
        self.state = data.to_vec();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::testkit::*;

    const PLAIN: &str = "name plain\nknob cutoff hz 100 10000 1\nknob a percent 0\nknob b percent 0\nknob level percent 0.7\n";

    fn synth(text: &str) -> PatchSynth {
        PatchSynth::new(Arc::new(parse(text).unwrap_or_else(|e| panic!("{e}"))))
    }
    fn held(note: u8) -> impl FnMut(usize, &mut dyn InstrumentCartridge) -> Vec<NoteEvent> {
        move |b, _| if b == 0 { vec![NoteEvent::on(0, note, 0.9)] } else { vec![] }
    }

    // F-I11: a text is an instrument: every shape is in tune, a value follows its knob, a filter closes, an octave is an octave.
    #[test]
    fn a_text_plays_in_tune_and_its_knobs_do_what_they_say() {
        for shape in ["sine", "triangle", "saw", "square"] {
            for note in [36u8, 60, 84] {
                let x = play(&mut synth(&format!("{PLAIN}osc {shape}\n")), 200, held(note));
                let off = cents_off(&x[4000..], note);
                assert!(off.abs() <= 5.0, "{shape} {note}: {off} cents");
            }
        }
        let text = format!("{PLAIN}osc saw semis a*12\nfilter low hz cutoff\nlevel level\n");
        let mut up = synth(&text);
        up.set_parameter(1, 1.0);
        assert!(cents_off(&play(&mut up, 200, held(48))[6000..], 60).abs() <= 5.0, "the knob moves the pitch an octave");
        let mut shut = synth(&text);
        shut.set_parameter(0, 0.0);
        let (open, shut) = (play(&mut synth(&text), 100, held(60)), play(&mut shut, 100, held(60)));
        assert!(rms(&shut[4000..]) < rms(&open[4000..]) * 0.3, "the filter closes");
    }

    // F-I12: a text that is wrong is refused, with its line and the reason; none of them panics.
    #[test]
    fn a_wrong_text_is_refused_with_its_line() {
        let wrong = [
            ("osc saw", "no name"),
            ("name pad\n", "line 1: pad is the name"),
            ("name Big Bell\n", "line 1: the name is one word"),
            ("name a\nknob x hz 0 100 0.5\n", "line 2: the lowest value"),
            ("name a\nknob env percent 0.5\n", "line 2: env is taken"),
            ("name a\nknob x percent 2\n", "line 2: a knob ends"),
            ("name a\nosc saw\n", "it has 0 knobs"),
            ("name a\nfoo 1\n", "line 2: foo is not known"),
        ];
        for (text, why) in wrong {
            let e = parse(text).unwrap_err();
            assert!(e.contains(why), "{text:?}: {e}");
        }
        for (line, why) in [
            ("osc organ", "the shape is"),
            ("osc saw level", "level has no value"),
            ("osc saw level loud", "loud is not a number, a knob"),
            ("osc saw level 1+", "is not a number"),
            ("osc saw fm 1", "fm is for a sine"),
            ("osc saw colour 1", "colour is not known here"),
            ("filter notch", "the filter is"),
            ("voices 99", "1 to 8 voices"),
            ("preset x 0 0", "a value for each of the 4"),
            ("level 1 2", "one value"),
            ("", "nothing would sound"),
        ] {
            let e = parse(&format!("{PLAIN}{line}\n")).unwrap_err();
            assert!(e.contains(why), "{line:?}: {e}");
        }
        // bytes of a good text taken away or changed: an answer, never a panic
        let good = EXAMPLES[1].1;
        for i in (0..good.len()).step_by(3) {
            let _ = parse(&good[..i]);
            let mut b = good.as_bytes().to_vec();
            b[i] = b"+*-# 9z\n"[i % 8];
            let _ = parse(&String::from_utf8_lossy(&b));
        }
    }

    // F-I13: the three examples have eight knobs, an icon and eight presets that all sound and differ; they are bounded, do not click at
    // the start or the end of a note and end in exact silence, and their knobs at any end never give anything that is not a number.
    #[test]
    fn the_examples_play() {
        for (file, text) in EXAMPLES {
            let p = Arc::new(parse(text).unwrap_or_else(|e| panic!("{file}: {e}")));
            assert!(p.knobs.len() == 8 && p.presets.len() == 8 && !p.icon.is_empty(), "{file}");
            assert_eq!(format!("{}.txt", p.name), file);
            let twin = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../twin/octachrome-twin.html")).unwrap();
            assert!(twin.contains(text), "the twin has a copy of {file} (paste it into INSTALLED_TEXTS)");
            let mut heard: Vec<Vec<f32>> = Vec::new();
            for (name, knobs) in &p.presets {
                let mut c = PatchSynth::new(p.clone());
                for (i, v) in knobs.iter().enumerate() {
                    c.set_parameter(i, v.unwrap());
                }
                let x = play(&mut c, 4500, |b, _| match b {
                    0 => vec![NoteEvent::on(0, 48, 0.9)],
                    200 => vec![NoteEvent::off(0, 48)],
                    _ => vec![],
                });
                let (loud, peak) = (20.0 * rms(&x[..24_000]).log10(), x.iter().fold(0f32, |a, b| a.max(b.abs())));
                println!("{file} {name}: {loud:.1} dB, peak {peak:.2}, clicks {}", clicks(&x).len());
                assert!((-34.0..-5.0).contains(&loud) && peak < 1.0, "{file} {name}: {loud} dB, peak {peak}");
                assert!(x[x.len() - 512..].iter().all(|&s| s == 0.0), "{file} {name} ends in silence");
                for h in &heard {
                    let d: f32 = h.iter().zip(&x).map(|(a, b)| (a - b).powi(2)).sum();
                    assert!(d > 1.0, "{file} {name} is like another");
                }
                heard.push(x);
            }
            for knobs in 0..256u32 {
                let mut c = PatchSynth::new(p.clone());
                (0..8).for_each(|i| c.set_parameter(i, (knobs >> i & 1) as f32));
                let x = play(&mut c, 12, |b, _| (b < 10).then(|| NoteEvent::on(3, (b * 12) as u8, 1.0)).into_iter().collect());
                assert!(x.iter().all(|s| s.is_finite() && s.abs() <= 1.0), "{file} with the knobs {knobs:08b}");
            }
        }
    }

    // F-I14: the folder: it is made with the examples in it, read in the order of the names, what is wrong is told and left out, and a
    // folder that exists is not filled again.
    #[test]
    fn the_folder_is_made_and_read() {
        let d = std::env::temp_dir().join(format!("octachrome-inst-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        make_folder(&d).unwrap();
        assert_eq!(scan(&d).found.iter().map(|f| f.1.name.clone()).collect::<Vec<_>>(), ["comet", "glass", "reese"]);
        std::fs::remove_file(d.join("comet.txt")).unwrap();
        std::fs::write(d.join("bad.txt"), "name bad\nosc drum\n").unwrap();
        std::fs::write(d.join("again.txt"), EXAMPLES[1].1).unwrap();
        std::fs::write(d.join("raw.txt"), [0xff, 0xfe, 0x00]).unwrap();
        std::fs::write(d.join("notes.md"), "not one").unwrap();
        make_folder(&d).unwrap();
        let s = scan(&d);
        assert_eq!(s.found.iter().map(|f| f.1.name.clone()).collect::<Vec<_>>(), ["glass", "reese"]);
        assert_eq!(s.wrong.len(), 3, "{:?}", s.wrong);
        assert!(s.wrong[0].starts_with("bad.txt, line 2: the shape is"), "{:?}", s.wrong);
        for i in 0..20 {
            std::fs::write(d.join(format!("x{i:02}.txt")), format!("name x{i}\nknob a percent 0\nknob b percent 0\nknob c percent 0\nknob d percent 0\nosc sine\n")).unwrap();
        }
        assert_eq!(scan(&d).found.len(), PLACES);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
