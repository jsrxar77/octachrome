//! Maps control-surface input onto engine commands and UI state, and derives
//! the LED state. Independent of the actual hardware: it only sees
//! [`ControlEvent`]s, so the same code drives the MK3 and the simulator.
//!
//! | control            | Step mode                    | Brain mode           | Punch FX mode       |
//! |--------------------|------------------------------|----------------------|---------------------|
//! | pad tap            | toggle step                  | live chord (hold)    | momentary FX (hold) |
//! | pad hold > 300 ms  | Step Components inspector    | –                    | –                   |
//! | pad pressure       | –                            | –                    | FX amount           |
//! | Group A–H          | select track                 | select track         | select track        |
//! | Shift + Group      | toggle Brain link            |                      |                     |
//! | Mute + Group       | mute track                   |                      |                     |
//! | Erase + pad        | clear step                   |                      |                     |
//! | encoders 1–4       | length · division · swing · BPM (inspector: note · vel · gate · component) | key · scale · mode · chords | – · – · – · BPM |
//! | encoders 5–8       | instrument parameters (Screen 5/6 buttons flip page)                    |||
//! | 4-D encoder        | BPM (inspector: component cursor)                                        |||
//! | Smart Strip        | master filter: left half low-pass, right half high-pass                  |||
//!
//! Main modes (docs/buttons.md §1): CHANNEL composes (all of the above);
//! SETTINGS takes both screens. In settings the pads, knobs and groups do
//! nothing, the 4D encoder and ◀ ▶ change the theme, and PLAY, STOP and RESTART
//! still work. SETTINGS again, CHANNEL, STEP, CHORDS or PERFORM go back.
//!
//! Step pads follow Maschine's step order: step 1 is the top-left pad.

use octachrome_engine::{EngineCommand, EngineHandle, PUNCH_SLOTS};
use octachrome_gfx::{set_theme, theme_id, ThemeId};
use octachrome_hw::{
    leds::{pad_to_hid, LedFrame},
    Button, ControlEvent, NiColor, PadEvent,
};
use octachrome_seq::{
    BrainMode, Chord, ChordKind, ChordType, Command, Division, FxKind, LfoShape, PlayMode, Scale, Step,
    StepComponent, TrackFx, LFO_TARGETS, MAX_COMPONENTS, TRACKS,
};
use octachrome_ui::{LeftPage, Main, Mode, NavKind, StripMode, UiState, COMPONENT_PRESETS};
use std::sync::atomic::Ordering::Relaxed;

/// Where the player's presets are: next to the settings file, in `presets/`.
pub fn default_presets_dir() -> Option<std::path::PathBuf> {
    if let Some(p) = std::env::var_os("OCTACHROME_PRESETS").filter(|p| !p.is_empty()) {
        return Some(std::path::PathBuf::from(p));
    }
    crate::settings::default_path().and_then(|p| p.parent().map(|d| d.join("presets")))
}

/// Where the instruments the player installs are: next to the settings file, in `instruments/`.
pub fn default_instruments_dir() -> Option<std::path::PathBuf> {
    if let Some(p) = std::env::var_os("OCTACHROME_INSTRUMENTS").filter(|p| !p.is_empty()) {
        return Some(std::path::PathBuf::from(p));
    }
    crate::settings::default_path().and_then(|p| p.parent().map(|d| d.join("instruments")))
}

/// How often the folder of the installed instruments is looked at while their bank is open.
const INSTALL_LOOK_MS: u64 = 1500;

pub const HOLD_MS: u64 = 300;
/// The velocity a pad plays and REC writes while FIXED VEL is on.
const FIXED_VELOCITY: u8 = 100;
/// What DUPLICATE copies: a step (track, step), a whole track, or a pattern (track, slot).
#[derive(Clone, Copy, PartialEq)]
enum Dup {
    Step(u8, u8),
    Track(u8),
    Pattern(u8, u8),
    /// A place of FILE (0..16): a copy of a project is made from it.
    File(u8),
}

/// SAMPLING: the beats the count-in counts before a recording.
const COUNT_IN_BEATS: u8 = 3;

/// A count-in that is going: when it began, what it will record and how many clicks have sounded.
struct CountIn {
    from_ms: u64,
    source: octachrome_engine::RecSource,
    beats_done: u8,
}
/// A button that has something to do is this bright (of 1.0): a very faint white.
const FAINT_WHITE: f32 = 0.10;
/// How long a knob of the instrument has to be still before its result is auditioned.
const AUDITION_PAUSE_MS: u64 = 250;
/// Knob units (1000 per turn) per discrete step: 25 detents per turn.
const DETENT: i32 = 40;
/// Knob units for a full 0→1 sweep of a continuous parameter.
const SWEEP: f32 = 800.0;

/// The pad and group LED colour of each track A–H in a theme, as entries of the
/// MK3's palette (16 hues; the order of the palette is still to be checked on
/// the unit, see `NiColor`). Glossy is the rainbow, matte its softer hues,
/// chrome one range from magenta to blue, then white.
pub fn track_led_colors(id: octachrome_gfx::ThemeId) -> [NiColor; TRACKS] {
    use octachrome_gfx::ThemeId::*;
    match id {
        Glossy => [
            NiColor::Red,
            NiColor::Orange,
            NiColor::Yellow,
            NiColor::Green,
            NiColor::Turquoise,
            NiColor::Blue,
            NiColor::Violet,
            NiColor::Magenta,
        ],
        Matte => [
            NiColor::Red,
            NiColor::LightOrange,
            NiColor::WarmYellow,
            NiColor::Mint,
            NiColor::Turquoise,
            NiColor::Blue,
            NiColor::Plum,
            NiColor::Fuchsia,
        ],
        Chrome => [
            NiColor::Fuchsia,
            NiColor::Magenta,
            NiColor::Purple,
            NiColor::Violet,
            NiColor::Plum,
            NiColor::Blue,
            NiColor::Cyan,
            NiColor::White,
        ],
    }
}

/// A file of the player's samples folder as it was: where, how big, when it changed.
type SampleStamp = (std::path::PathBuf, u64, std::time::SystemTime);

fn stamp_of(path: &std::path::Path) -> Option<SampleStamp> {
    let m = std::fs::metadata(path).ok()?;
    Some((path.to_path_buf(), m.len(), m.modified().unwrap_or(std::time::UNIX_EPOCH)))
}

/// The instruments in the order of the PLUG-IN pads: the first eight (the top two rows), from the most guttural to the most refined, and
/// the eight that came after (2026-12-18 and 19), which fill the sixteen places. The name shown, the name the
/// registry knows, and whether it exists yet.
pub const FACTORY_INSTRUMENTS: [(&str, &str, bool); 16] = [
    ("drums", "drums", true),
    ("KickSyn", "KickSyn", true),
    ("FmBass", "FmBass", true),
    ("resonator", "resonator", true),
    ("sampler", "sampler", true),
    ("granular", "granular", true),
    ("macro", "macro", true),
    ("midi out", "MidiOutBridge", true),
    ("pad", "pad", true),
    ("acid", "acid", true),
    ("keys", "keys", true),
    ("voice", "voice", true),
    ("riser", "riser", true),
    ("poly", "poly", true),
    ("wind", "wind", true),
    ("bow", "bow", true),
];

/// The notes of a chord, ascending from its root in the octave below middle C (C3 = 48).
fn chord_notes(c: Chord) -> Vec<u8> {
    (0..12u8)
        .filter(|i| c.contains((c.root + i) % 12))
        .map(|i| 48 + c.root + i)
        .filter(|&n| n <= 127)
        .collect()
}

#[derive(Default)]
pub struct Controller {
    pub ui: UiState,
    /// Where the player's projects are saved and read, if anywhere (FILE does nothing for the user slots without it).
    pub projects_dir: Option<std::path::PathBuf>,
    /// Where SAMPLING saves what it records (`rec-1.wav` … `rec-8.wav`), if anywhere.
    pub samples_dir: Option<std::path::PathBuf>,
    /// What the player's folder looked like when its sounds were last put in the instruments: for each of the eight places the file, its
    /// size and when it changed. A place whose file is another one now is loaded again (see `rescan_samples`).
    sample_stamps: Vec<Option<SampleStamp>>,
    /// Where the player's presets are saved, one folder per instrument (`<name>/user-1.preset` …), if anywhere.
    pub presets_dir: Option<std::path::PathBuf>,
    /// Where the instruments the player installs are (`*.txt`, see `octachrome_cartridges::patch`), if anywhere.
    pub instruments_dir: Option<std::path::PathBuf>,
    /// The second bank of PLUG-IN: the file and the name of each installed instrument, in the order of the places.
    installed: Vec<(std::path::PathBuf, String)>,
    /// When the folder of the instruments was last looked at, and what was wrong in it.
    installed_at: u64,
    installed_wrong: Vec<String>,
    /// How many samples of the take the drawing of its wave was made from.
    smp_drawn: usize,
    /// NAME: the file that is being named and the view it came from (it goes back there).
    name_target: Option<(std::path::PathBuf, Main)>,
    /// The notes that came in by MIDI and are down: (channel, note) and the track each one sounds on.
    midi_held: std::collections::HashMap<(u8, u8), u8>,
    /// PATTERN: the pad that is held (to copy it over another) and whether it has copied.
    pattern_held: Option<(u8, bool)>,
    /// ARRANGER: the pad that is held (to move its step to another place) and whether it has moved.
    arranger_held: Option<(u8, bool)>,
    /// MIDI clock in: the tempo and the position that the pulses say.
    clock: crate::clockin::ClockFollower,
    /// The parameter (0..=7) that `learn` is waiting for a control for, once a knob has been turned.
    learn_param: Option<u8>,
    /// The fractions of a step the compressor's knobs have turned and not yet applied.
    comp_accum: [f32; octachrome_seq::COMP_PARAMS],
    eq_accum: [f32; octachrome_seq::EQ_PARAMS],
    sends_accum: [f32; octachrome_seq::SENDS_PARAMS],
    /// SAMPLING: the count-in that is going before a recording starts.
    countin: Option<CountIn>,
    /// SHIFT + REC while composing: when the count-in began and how many clicks have sounded.
    rec_countin: Option<(u64, u8)>,
    /// Replace: the track, step and time of the last step REC wiped.
    rec_last: Option<(usize, usize, u64)>,
    /// NOTE REPEAT: when the held pads sound next (0: not counting) and which of them.
    rep_next: u64,
    /// LOCK: the eight knobs of each track as SHIFT + LOCK left them (kept until the app closes).
    lock_snap: [Option<[f32; 8]>; TRACKS],
    /// The note the Smart Strip is sounding in NOTES mode, and the track it sounds on.
    strip_note: Option<(u8, u8)>,
    /// The last aftertouch (0..=127) sent for each pad, so that only a change goes out.
    pressure_sent: [u8; 16],
    rep_idx: usize,
    /// DUPLICATE: what was touched first and is copied by the next touch.
    dup_src: Option<Dup>,
    /// When the last taps of TAP were, to work out a tempo.
    taps: Vec<u64>,
    /// The time of the event being handled (ms).
    now: u64,
    /// The buttons that are down right now, for their lights.
    down: std::collections::HashSet<Button>,
    /// The notes of the chord that a CHORDS pad is sounding, to release them.
    chord_notes: Vec<u8>,
    /// The note each pad is holding in PAD MODE / KEYBOARD, to release it.
    held_notes: [Option<u8>; 16],
    /// A note to audition once the knob that asked for it has been still for a moment.
    audition_due: Option<u64>,
    /// When a knob of the instrument last moved.
    last_knob_ms: Option<u64>,
    /// The note the instrument's `sound` knob had at the last frame, to notice when it changes.
    last_paint: Option<u8>,
    pad_down_at: [Option<u64>; 16],
    /// The pad whose hold opened the inspector (its release must not toggle).
    inspector_pad: Option<u8>,
    /// The last step touched on each track (a tap, a hold, the 4D): what EVENTS and screen button 2 open.
    last_step: [u8; 8],
    knob_accum: [i32; 8],
    /// What is left over of a turn of a knob that moves a 0..=255 value in whole steps.
    knob_frac: [f32; 8],
    last_note_count: [u32; TRACKS],
    held: Held,
    punch_base: f32,
    /// Set when the encoder changes the theme; the app saves it and clears this.
    pub theme_changed: bool,
    /// What the player chose in SETTINGS (the devices, the buffer, the light; the theme is `octachrome_gfx::theme_id()`). Whoever starts the
    /// machine puts the saved settings here before the first frame.
    pub settings: crate::settings::Settings,
    /// Set when something of `settings` changed; the app saves it and clears this.
    pub settings_changed: bool,
    /// What SETTINGS asks of the hardware, for whoever can reach it (the main loop of the unit) to do and answer with
    /// [`Controller::devices_listed`].
    pub requests: Vec<Request>,
}

/// Something SETTINGS asks of the audio, the MIDI port or the surface: the controller does not hold them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// Look at the audio outputs and inputs and the MIDI ports, and what is open now.
    ListDevices,
    /// Use this audio output (`None`: automatic), and reopen the stream.
    AudioOut(Option<String>),
    AudioIn(Option<String>),
    /// Use this many frames in each audio block.
    Buffer(u32),
    /// Use this MIDI output port (`None`: automatic).
    MidiPort(Option<String>),
    /// Open this MIDI input (`None`: close it).
    MidiIn(Option<String>),
    /// Play a short note on the MIDI port, to hear whether what is plugged in answers.
    MidiTest,
    /// Silence everything on the MIDI port.
    MidiPanic,
}

/// What the hardware has, as it answers [`Request::ListDevices`] and the requests that change it.
#[derive(Clone, Debug, Default)]
pub struct DeviceList {
    pub outs: Vec<String>,
    pub ins: Vec<String>,
    pub ports: Vec<String>,
    pub midi_ins: Vec<String>,
    pub out_now: String,
    pub in_now: String,
    pub port_now: String,
    pub midi_in_now: String,
    /// What the audio stream says it has (`48 kHz · 2 ch · buffer 128`).
    pub stream_now: String,
    /// What the supply allows (`the host gives the MK3 480 mA: limited…`).
    pub supply: String,
    /// What to tell the player, if anything.
    pub note: Option<String>,
}

#[derive(Default, Clone, Copy)]
struct Held {
    shift: bool,
    mute: bool,
    erase: bool,
    /// SOLO is down: a group solos that track (again lets it go).
    solo: bool,
    /// DUPLICATE is down: the first step, group or pattern touched is the source, the next one the destination.
    duplicate: bool,
    /// SELECT is down: a pad of FILE, BROWSER or SAMPLING names its place; while composing a pad or a group is chosen without
    /// sounding.
    select: bool,
    /// AUTO is down: an instrument knob turned while the sequencer runs is written into the track.
    auto: bool,
}

impl Controller {
    pub fn new() -> Self {
        Self::default()
    }

    /// Steps are laid out in reading order (step 1 top-left), pads count from
    /// the bottom-left.
    pub fn pad_to_step(pad: u8) -> u8 {
        pad_to_hid(pad).unwrap_or(0)
    }

    pub fn handle(&mut self, ev: ControlEvent, h: &mut EngineHandle, now_ms: u64) {
        self.now = now_ms;
        match ev {
            ControlEvent::Button { button, pressed } => self.button(button, pressed, h),
            // In settings the pads and knobs do nothing; the 4D encoder picks the theme.
            ControlEvent::Pad { pad, event } if self.ui.main == Main::File => self.file_pad(pad, event, h),
            ControlEvent::Pad { pad, event } if self.ui.main == Main::Plugin => self.plugin_pad(pad, event, h),
            ControlEvent::Pad { pad, event } if self.ui.main == Main::Pattern => self.pattern_pad(pad, event, h),
            ControlEvent::Pad { pad, event } if self.ui.main == Main::Scene => self.scene_pad(pad, event, h),
            ControlEvent::Pad { pad, event } if self.ui.main == Main::Arranger => self.arranger_pad(pad, event, h),
            ControlEvent::Knob { index, delta } if self.ui.main == Main::Arranger => self.arranger_knob(index as usize, delta, h),
            ControlEvent::Pad { pad, event } if self.ui.main == Main::Sampling => self.sampling_pad(pad, event, h),
            ControlEvent::Pad { pad, event } if self.ui.main == Main::Browser => self.browser_pad(pad, event, h),
            ControlEvent::Pad { pad, event } if self.ui.main == Main::Name => self.name_pad(pad, event, h),
            ControlEvent::Encoder { delta } if self.ui.main == Main::Name => self.name_turn(delta),
            // `learn` waits for a knob of the right screen of an instrument: it is the parameter that the control will turn
            ControlEvent::Knob { index, .. } if self.ui.settings.learn == 1 && self.ui.main == Main::Settings => self.learn_knob(index as usize),
            ControlEvent::Knob { index, delta } if self.ui.main == Main::Sampling => self.sampling_knob(index as usize, delta, h),
            ControlEvent::Knob { index, delta } if self.ui.main == Main::Mixer => self.mixer_page_knob(index as usize, delta, h),
            ControlEvent::Pad { .. } | ControlEvent::Knob { .. } if self.ui.main != Main::Instrument => {}
            ControlEvent::Encoder { delta } if self.ui.main == Main::Settings && self.ui.settings.page == 0 => {
                self.step_theme(delta)
            }
            // the 4D encoder moves the focus (or turns the value that is grabbed) wherever there are items to reach
            ControlEvent::Encoder { delta } if self.ui.held.is_none() && self.nav_active() => self.nav_turn(delta, h),
            ControlEvent::Pad { pad, event } => match self.ui.mode {
                Mode::Step => self.step_pad(pad, event, h, now_ms),
                Mode::Brain => self.brain_pad(pad, event, h),
                Mode::Punch => self.punch_pad(pad, event, h),
                Mode::Pads | Mode::Keys => self.play_pad(pad, event, h),
            },
            // VOLUME held: the eight knobs are the mix, one for each track (SHIFT: the pan)
            ControlEvent::Knob { index, delta } if self.ui.held == Some(octachrome_ui::Held::Volume) => self.mixer_knob(index as usize, delta, h),
            ControlEvent::Knob { index, delta } => self.knob(index as usize, delta, h, now_ms),
            ControlEvent::KnobTouch { index, touched } => {
                if let Some(t) = self.ui.knob_touch.get_mut(index as usize) {
                    *t = touched;
                }
            }
            ControlEvent::Encoder { delta } if self.ui.held.is_some() => match self.ui.held {
                Some(octachrome_ui::Held::Swing) => {
                    h.seq(Command::SetSwing(h.project.swing + delta as f32 * 0.005));
                }
                Some(octachrome_ui::Held::Volume) => {
                    h.send(EngineCommand::MasterVolume(h.master + delta as f32 * 0.01));
                }
                _ => {
                    let step = if self.held.shift { 0.1 } else { 1.0 };
                    h.seq(Command::SetBpm(h.project.bpm + delta as f32 * step));
                }
            },
            ControlEvent::Encoder { delta } => {
                if self.ui.inspect_step.is_some() {
                    let max = self
                        .inspected(h)
                        .map_or(0, |s| s.components.len().min(MAX_COMPONENTS - 1));
                    self.ui.comp_cursor =
                        (self.ui.comp_cursor as i32 + delta).clamp(0, max as i32) as usize;
                }
                // anything else: the tempo is only turned while TEMPO is held (above)
            }
            ControlEvent::Strip { position } => {
                self.ui.strip = position;
                self.strip_touch(position, h);
            }
        }
    }

    /// The Smart Strip under a finger (`None` = lifted): PITCH bends the track's pitch two semitones either way and springs back, MOD sweeps the
    /// master filter (low-pass left, high-pass right), NOTES plays the notes of the scale along it, and REC writes them.
    fn strip_touch(&mut self, position: Option<f32>, h: &mut EngineHandle) {
        let track = self.ui.track as u8;
        match self.ui.strip_mode {
            StripMode::Mod => {
                h.send(EngineCommand::MasterFilter(position.map_or(0.0, |x| x * 2.0 - 1.0)));
            }
            StripMode::Pitch => {
                let semitones = position.map_or(0.0, |x| (x * 2.0 - 1.0) * 2.0);
                h.send(EngineCommand::PitchBend { track, semitones });
            }
            StripMode::Notes => {
                let want = position.map(|x| {
                    let idx = (x.clamp(0.0, 1.0) * 14.0).round() as i32;
                    let iv = h.project.brain.scale.intervals();
                    (48 + h.project.brain.key as i32 + iv[(idx % 7) as usize] as i32 + 12 * (idx / 7)).clamp(0, 127) as u8
                });
                if want == self.strip_note.map(|(n, _)| n) {
                    return;
                }
                if let Some((note, t)) = self.strip_note.take() {
                    h.send(EngineCommand::LiveNote { track: t, note, velocity: 0.0, on: false });
                }
                if let Some(note) = want {
                    let velocity = self.pad_velocity(0.8);
                    h.send(EngineCommand::LiveNote { track, note, velocity, on: true });
                    self.strip_note = Some((note, track));
                    self.record(h, note, velocity);
                }
            }
        }
    }

    /// PITCH, MOD or NOTES: the strip changes what it does, so what the old mode was holding is let go first.
    fn set_strip_mode(&mut self, m: StripMode, h: &mut EngineHandle) {
        if m == self.ui.strip_mode {
            return;
        }
        self.strip_touch(None, h);
        h.send(EngineCommand::MasterFilter(0.0));
        h.send(EngineCommand::PitchBend { track: self.ui.track as u8, semitones: 0.0 });
        self.ui.strip_mode = m;
    }

    fn inspected<'a>(&self, h: &'a EngineHandle) -> Option<&'a Step> {
        self.ui
            .inspect_step
            .map(|s| &h.project.tracks[self.ui.track].steps[s as usize])
    }

    fn button(&mut self, b: Button, pressed: bool, h: &mut EngineHandle) {
        if pressed {
            self.down.insert(b);
        } else {
            self.down.remove(&b);
        }
        // TEMPO, SWING and VOLUME: while one is held the 4D encoder turns it
        let held = match b {
            Button::Tempo => Some(octachrome_ui::Held::Tempo),
            Button::Swing => Some(octachrome_ui::Held::Swing),
            Button::Volume => Some(octachrome_ui::Held::Volume),
            _ => None,
        };
        if let Some(hd) = held {
            self.ui.held = if pressed && self.ui.main == Main::Instrument { Some(hd) } else { None };
        }
        match b {
            Button::Shift => {
                self.held.shift = pressed;
                self.ui.shift = pressed;
            }
            Button::Mute => self.held.mute = pressed,
            Button::Erase if self.held.shift => {
                // SHIFT + ERASE: replace on or off (REC then writes over the step instead of adding to it)
                if pressed {
                    self.ui.replace = !self.ui.replace;
                }
            }
            Button::Erase => self.held.erase = pressed,
            Button::Solo => self.held.solo = pressed,
            // AUTO + a knob records it; SHIFT + AUTO leaves it on (again, or AUTO alone, turns it off)
            Button::Auto => {
                if pressed && self.held.shift {
                    self.ui.auto = !self.ui.auto;
                } else if pressed && self.ui.auto {
                    self.ui.auto = false;
                } else {
                    self.held.auto = pressed;
                }
            }
            Button::Select => self.held.select = pressed,
            Button::Duplicate => {
                self.held.duplicate = pressed;
                if !pressed {
                    self.dup_src = None;
                }
            }
            _ if !pressed => {}
            Button::Group(_) if self.ui.main != Main::Instrument => {}
            Button::Group(g) => {
                let t = g as usize;
                if self.held.shift {
                    h.seq(Command::SetBrainLink {
                        track: g,
                        linked: !h.project.tracks[t].brain_link,
                    });
                } else if self.held.mute {
                    h.seq(Command::SetMute {
                        track: g,
                        muted: !h.project.tracks[t].muted,
                    });
                } else if self.held.solo {
                    // SOLO + a group: only that track sounds; the same again (or another track's) changes it, and the soloed
                    // one again lets them all sound
                    let s = (h.solo != Some(g)).then_some(g);
                    h.send(EngineCommand::Solo(s));
                } else if self.held.duplicate {
                    // DUPLICATE + a group, then another: the music of the first over the second (the selected track stays)
                    match self.dup_src {
                        Some(Dup::Track(s)) if s != g => {
                            h.seq(Command::CopyTrack { from: s, to: g });
                        }
                        _ => self.dup_src = Some(Dup::Track(g)),
                    };
                } else if self.held.erase {
                    // ERASE + a group empties that track: every step of the pattern it shows (its instrument, length and
                    // sound stay)
                    h.seq(Command::ClearTrack { track: g });
                } else {
                    if matches!(self.ui.mode, Mode::Pads | Mode::Keys | Mode::Brain) {
                        // held notes belong to the track they were played on
                        self.release_pads(h);
                    }
                    self.ui.track = t;
                    // a track shows its first page on the right (button 5) and, in STEP, its steps on the left (button 1)
                    self.ui.right_page = 0;
                    if self.ui.mode == Mode::Step {
                        self.ui.left_page = LeftPage::Steps;
                    }
                    self.ui.inspect_step = None;
                    self.inspector_pad = None;
                }
            }
            Button::Play => {
                self.cancel_rec_count();
                h.toggle_play();
            }
            Button::Stop => {
                // once: stop and back to step 1 (the tails ring on); again, stopped there: silence everything (the MIDI out
                // lets go of the notes it holds, as every instrument does)
                self.cancel_rec_count();
                h.stop();
            }
            Button::Restart => {
                self.cancel_rec_count();
                if self.held.shift {
                    // SHIFT + RESTART repeats the step of the song that plays, and again lets the song go on (with no song
                    // there is nothing to do: every track already goes round)
                    if h.status.song_step.load(std::sync::atomic::Ordering::Relaxed) != 255 {
                        let held = h.status.song_hold.load(std::sync::atomic::Ordering::Relaxed);
                        h.send(EngineCommand::HoldSection(!held));
                    }
                } else {
                    h.send(EngineCommand::Play);
                }
            }
            Button::Step => self.set_mode(Mode::Step, h),
            // Pressing the button of the mode you are in leaves it for STEP, so
            // there is always a way back to the sequencer.
            Button::PadMode => self.toggle_mode(Mode::Pads, h),
            Button::Keyboard => self.toggle_mode(Mode::Keys, h),
            Button::Chords => self.toggle_mode(Mode::Brain, h),
            Button::Perform if self.held.shift => {
                // SHIFT + PERFORM: choose the effects of the pads (opens PERFORM if it is not open); again, back to playing them
                if pressed {
                    if self.ui.main == Main::Instrument && self.ui.mode == Mode::Punch && self.ui.punch_choose {
                        self.ui.punch_choose = false;
                    } else {
                        if !(self.ui.main == Main::Instrument && self.ui.mode == Mode::Punch) {
                            self.set_mode(Mode::Punch, h);
                        }
                        self.ui.punch_choose = true;
                    }
                }
            }
            Button::Perform => self.toggle_mode(Mode::Punch, h),
            // NOTE REPEAT: a held pad sounds again and again, several held one after the other; SHIFT + it: the rate
            Button::NoteRepeat if self.held.shift => self.ui.repeat_rate = (self.ui.repeat_rate + 1) % octachrome_ui::REPEAT_RATES.len(),
            Button::NoteRepeat => {
                self.ui.repeat = !self.ui.repeat;
                self.rep_next = 0;
            }
            // Main modes: SETTINGS toggles the settings view (both screens);
            // CHANNEL goes back to composing.
            Button::Settings => {
                let to = if self.ui.main == Main::Settings {
                    Main::Instrument
                } else {
                    Main::Settings
                };
                self.set_main(to, h);
            }
            // MIXER toggles the mixer view (both screens), the way SETTINGS toggles its own
            Button::Mixer => {
                let to = if self.ui.main == Main::Mixer { Main::Instrument } else { Main::Mixer };
                self.set_main(to, h);
            }
            // REC arms; SHIFT + REC, stopped, counts three beats first and then records and plays; REC again during the
            // count cancels it
            Button::Rec if self.ui.main == Main::Instrument => {
                if !self.cancel_rec_count() {
                    if self.held.shift && !self.ui.rec && !h.status.playing.load(std::sync::atomic::Ordering::Relaxed) {
                        self.rec_countin = Some((self.now, 0));
                        self.ui.rec_count = COUNT_IN_BEATS;
                    } else {
                        self.ui.rec = !self.ui.rec;
                    }
                }
            }
            Button::Rec if self.ui.main == Main::Sampling => self.toggle_record(h),
            Button::Tap if self.ui.main == Main::Sampling => {
                let on = !self.ui.smp.count_in;
                self.ui.smp.count_in = on;
                self.ui.smp.note = if on { "count-in on: REC counts three beats" } else { "count-in off: REC starts at once" }.into();
            }
            Button::Browser => {
                let to = if self.ui.main == Main::Browser { Main::Instrument } else { Main::Browser };
                self.set_main(to, h);
            }
            Button::Sampling => {
                let to = if self.ui.main == Main::Sampling { Main::Instrument } else { Main::Sampling };
                self.set_main(to, h);
            }
            Button::Tap if self.ui.main == Main::Instrument && self.held.shift => {
                self.ui.metronome = !self.ui.metronome;
                h.send(EngineCommand::Metronome(self.ui.metronome));
            }
            Button::Tap if self.ui.main == Main::Instrument => self.tap_tempo(h),
            Button::FixedVel if self.ui.main == Main::Instrument => self.ui.fixed_vel = !self.ui.fixed_vel,
            Button::PlugIn => {
                let to = if self.ui.main == Main::Plugin { Main::Instrument } else { Main::Plugin };
                self.set_main(to, h);
            }
            Button::Pattern => {
                let to = if self.ui.main == Main::Pattern { Main::Instrument } else { Main::Pattern };
                self.set_main(to, h);
            }
            Button::Arranger => {
                let to = if self.ui.main == Main::Arranger { Main::Instrument } else { Main::Arranger };
                self.set_main(to, h);
            }
            Button::Scene => {
                let to = if self.ui.main == Main::Scene { Main::Instrument } else { Main::Scene };
                self.set_main(to, h);
            }
            Button::File => {
                let to = if self.ui.main == Main::File { Main::Instrument } else { Main::File };
                self.set_main(to, h);
            }
            Button::ChannelMidi => self.set_main(Main::Instrument, h),
            Button::JogLeft if self.ui.main == Main::Instrument && self.ui.mode == Mode::Keys && self.ui.lane.is_none() => self.shift_octave(-1, h),
            Button::JogRight if self.ui.main == Main::Instrument && self.ui.mode == Mode::Keys && self.ui.lane.is_none() => self.shift_octave(1, h),
            Button::JogLeft if self.nav_active() => self.nav_dir(-1, 0, h),
            Button::JogRight if self.nav_active() => self.nav_dir(1, 0, h),
            Button::JogUp if self.nav_active() => self.nav_dir(0, -1, h),
            Button::JogDown if self.nav_active() => self.nav_dir(0, 1, h),
            Button::JogPush if self.nav_active() || (self.ui.main == Main::Instrument && self.ui.inspect_step.is_some()) => self.nav_push(h),
            Button::JogLeft if self.ui.main == Main::Name => self.ui.naming.move_cursor(-1),
            Button::JogRight if self.ui.main == Main::Name => self.ui.naming.move_cursor(1),
            Button::JogPush if self.ui.main == Main::Name => self.finish_naming(h),
            Button::JogLeft if self.ui.main == Main::Settings => self.step_theme(-1),
            Button::JogRight if self.ui.main == Main::Settings => self.step_theme(1),
            // Screen buttons: 1 = step view, 2 = components of the first step, 5 = sound, 6 = shape.
            // the four pages of settings are the buttons over the left screen
            Button::Screen(n @ 1..=4) if self.ui.main == Main::Settings => self.set_settings_page(n - 1),
            // in the mixer: 1 and 2 choose the four channels on the left, 5 and 6 the page of the compressor on the right
            Button::Screen(n @ (1 | 2)) if self.ui.main == Main::Mixer => self.ui.mixer.group = n - 1,
            // 3 and 4 are the sends: lit, the knobs under the left screen are how much each channel sends (again: back to the levels)
            Button::Screen(n @ (3 | 4)) if self.ui.main == Main::Mixer => {
                self.ui.mixer.send = if self.ui.mixer.send == n - 2 { 0 } else { n - 2 };
            }
            Button::Screen(n @ (5..=8)) if self.ui.main == Main::Mixer => {
                // `sends` again is its second page, where each send is taken from, and again the first
                self.ui.mixer.page = match (n, self.ui.mixer.page) {
                    (8, 3) => 4,
                    (8, _) => 3,
                    _ => n - 5,
                };
                self.ui.grabbed = false;
                // the focus is not left on a value the new page does not have
                if let NavKind::Value(k) = self.ui.focus {
                    if k >= 4 && (k as usize - 4) >= octachrome_ui::mixer_page_values(self.ui.mixer.page) {
                        self.ui.focus = NavKind::Value(4);
                    }
                }
            }
            Button::Screen(1) if self.ui.main == Main::Instrument => self.set_mode(Mode::Step, h),
            Button::Screen(3) if self.ui.main == Main::Instrument => self.open_left(LeftPage::Players, h),
            Button::Screen(4) if self.ui.main == Main::Instrument => self.open_left(LeftPage::Bar, h),
            Button::Screen(7) if self.ui.main == Main::Instrument => self.ui.right_page = 2,
            // `mod`: the LFO of the track; pressed again while it is open, the second LFO (and then the first again)
            Button::Screen(8) if self.ui.main == Main::Instrument => {
                if octachrome_ui::right_page(&self.ui) == 3 {
                    self.ui.lfo_two = !self.ui.lfo_two;
                }
                self.ui.right_page = 3;
            }
            Button::Screen(2) if self.ui.main == Main::Instrument => self.open_components(h),
            // EVENTS: the components of the last step touched, like button 2; pressed again, it closes them
            // VARIATION: a little random variation of the selected track (velocity and chance)
            Button::Variation if self.ui.main == Main::Instrument => {
                h.seq(Command::Vary { track: self.ui.track as u8, seed: self.now });
            }
            // FOLLOW: what is shown follows what plays; SHIFT + FOLLOW: how REC rounds a note (nearest, down, up)
            Button::Follow if matches!(self.ui.main, Main::Instrument | Main::Pattern) => {
                if self.held.shift {
                    self.ui.quantize = (self.ui.quantize + 1) % 3;
                } else {
                    self.ui.follow = !self.ui.follow;
                }
            }
            // LOCK: the knobs of the selected track go back to what SHIFT + LOCK saved; SHIFT + LOCK saves them as they are now
            Button::Lock if self.ui.main == Main::Instrument => {
                let t = self.ui.track;
                if self.held.shift {
                    self.lock_snap[t] = Some(std::array::from_fn(|i| h.param(t, i)));
                } else if let Some(snap) = self.lock_snap[t] {
                    for (i, &value) in snap.iter().enumerate() {
                        h.send(EngineCommand::SetParam { track: t as u8, index: i as u8, value });
                    }
                }
            }
            // MACRO: the auxiliary places one after the other: the Brain, the sends of the mixer, the inputs and outputs of the audio
            // settings, and back to composing
            Button::Pitch => self.set_strip_mode(if self.ui.strip_mode == StripMode::Pitch { StripMode::Mod } else { StripMode::Pitch }, h),
            Button::Mod => self.set_strip_mode(StripMode::Mod, h),
            Button::Notes => self.set_strip_mode(if self.ui.strip_mode == StripMode::Notes { StripMode::Mod } else { StripMode::Notes }, h),
            Button::Macro => match crate::lights::macro_at(&self.ui) {
                None => {
                    self.set_main(Main::Instrument, h);
                    self.set_mode(Mode::Brain, h);
                }
                Some(0) => {
                    self.set_main(Main::Mixer, h);
                    self.ui.mixer.page = 3;
                }
                Some(1) => {
                    self.set_main(Main::Settings, h);
                    self.set_settings_page(1);
                }
                Some(_) => {
                    self.set_main(Main::Instrument, h);
                    self.set_mode(Mode::Step, h);
                }
            },
            // PAGE ◀ ▶: the previous and the next page of what the unit is showing (the right screen's, settings' or the mixer's)
            Button::ArrowLeft | Button::ArrowRight => {
                let pages = crate::lights::pages(&self.ui);
                let now = crate::lights::page_now(&self.ui);
                let to = if b == Button::ArrowLeft { pages.iter().rev().find(|&&p| p < now) } else { pages.iter().find(|&&p| p > now) };
                if let Some(&p) = to {
                    match self.ui.main {
                        Main::Instrument => self.ui.right_page = p,
                        Main::Settings => self.set_settings_page(p as u8),
                        Main::Plugin => self.open_bank(p, h),
                        _ => self.ui.mixer.page = p as u8,
                    }
                }
            }
            Button::Events if self.ui.main == Main::Instrument => {
                if self.ui.inspect_step.is_some() {
                    self.ui.inspect_step = None;
                    self.inspector_pad = None;
                } else {
                    self.open_components(h);
                }
            }
            Button::Screen(5) if self.ui.main == Main::Instrument => self.ui.right_page = 0,
            Button::Screen(6) if self.ui.main == Main::Instrument => self.ui.right_page = 1,
            _ => {}
        }
    }

    /// The components of the last step touched on the selected track (step 1 if none was), in STEP (button 2 and EVENTS).
    fn open_components(&mut self, h: &mut EngineHandle) {
        self.set_mode(Mode::Step, h);
        let t = self.ui.track;
        let len = h.project.tracks[t].length.max(1);
        self.ui.inspect_step = Some(self.last_step[t].min(len - 1));
        self.ui.comp_cursor = 0;
        self.ui.focus = NavKind::Comp(0);
    }

    /// Whether this step shows as on: on a kit, whether the chosen lane is on in it.
    fn lane_on(&self, kit: bool, step: &Step) -> bool {
        match (kit, self.ui.lane) {
            (true, Some(l)) => step.lanes & (1 << l) != 0,
            _ => step.active,
        }
    }

    /// Look at the player's folder: which of the eight user slots hold a project.
    fn refresh_files(&mut self) {
        self.ui.confirm = None;
        self.ui.files = (0..16)
            .map(|i| {
                if i < crate::factory::COUNT {
                    (crate::factory::NAMES[i].to_string(), true)
                } else {
                    let path = self.projects_dir.as_ref().map(|d| crate::projectfile::user_path(d, i - crate::factory::COUNT));
                    let has = path.as_ref().is_some_and(|p| p.is_file());
                    let name = path.as_deref().and_then(crate::projectfile::read_name).unwrap_or_else(|| format!("user {}", i - crate::factory::COUNT + 1));
                    (if has { name } else { String::new() }, has)
                }
            })
            .collect();
    }

    /// The sixteen places of PLUG-IN and which one the selected track has now.
    /// SAMPLING is open on the audio input: the program opens the input stream only then.
    pub fn wants_input(&self) -> bool {
        self.ui.main == Main::Sampling && self.ui.smp.source == 0
    }

    // ---- navigation with the 4D encoder (docs/design.md §4) ----------------------------------------------------------

    /// A view with items to reach is open: the 4D encoder and its arrows move the focus in it.
    fn nav_active(&self) -> bool {
        !octachrome_ui::nav_items(&self.ui).is_empty()
    }

    /// The pad that is cell `slot` of the sixteen-place views and of the grid.
    fn slot_pad(slot: usize) -> u8 {
        (0..16u8).find(|&p| Self::pad_to_step(p) as usize == slot).unwrap_or(0)
    }

    /// Turn the 4D encoder: along the list, or the value that is grabbed.
    fn nav_turn(&mut self, delta: i32, h: &mut EngineHandle) {
        // an effect of PERFORM is sounding: the wheel is its intensity (what the pressure of the pad is); the arrows still move
        if self.ui.main == Main::Instrument && self.ui.mode == Mode::Punch && matches!(self.ui.focus, NavKind::Cell(_)) {
            if let Some((slot, v)) = self.ui.punch {
                let v = (v + delta as f32 * 0.04).clamp(0.0, 1.0);
                self.ui.punch = Some((slot, v));
                h.send(EngineCommand::PunchIntensity(v));
                return;
            }
        }
        if self.ui.grabbed {
            if let NavKind::Comp(_) = self.ui.focus {
                self.knob(3, delta * DETENT, h, self.now);
            }
            if let NavKind::Value(k) = self.ui.focus {
                if self.ui.main == Main::Sampling {
                    self.sampling_knob(k as usize, delta * DETENT, h);
                } else if self.ui.main == Main::Mixer {
                    self.mixer_page_knob(k as usize, delta * DETENT, h);
                } else {
                    self.knob(k as usize, delta * DETENT, h, self.now);
                }
            }
            return;
        }
        let items = octachrome_ui::nav_items(&self.ui);
        let at = octachrome_ui::nav_step(items.len(), octachrome_ui::nav_index(&self.ui), delta);
        if let Some(it) = items.get(at) {
            self.ui.focus = it.kind;
        }
        self.sync_comp_cursor();
    }

    /// In the step inspector the focus on a component is the component cursor (what knob 4 edits).
    fn sync_comp_cursor(&mut self) {
        if let (NavKind::Comp(i), Some(_)) = (self.ui.focus, self.ui.inspect_step) {
            self.ui.comp_cursor = i as usize;
        }
    }

    /// The arrows of the 4D encoder: across the screens (a grabbed value is let go first).
    fn nav_dir(&mut self, dx: i32, dy: i32, _h: &mut EngineHandle) {
        self.ui.grabbed = false;
        let items = octachrome_ui::nav_items(&self.ui);
        let at = octachrome_ui::nav_move_dir(&items, octachrome_ui::nav_index(&self.ui), dx, dy);
        if let Some(it) = items.get(at) {
            self.ui.focus = it.kind;
        }
        self.sync_comp_cursor();
    }

    /// Push the 4D encoder: do what tapping the item would (a place or a pad is the pad itself, a screen button is that button, a track
    /// is its group button; SHIFT does what SHIFT does to them), or grab or let go of a value.
    fn nav_push(&mut self, h: &mut EngineHandle) {
        let Some(item) = octachrome_ui::nav_focused(&self.ui) else { return };
        match item.kind {
            NavKind::Value(_) => self.ui.grabbed = !self.ui.grabbed,
            NavKind::Pick(n) => self.settings_pick(n as usize, h),
            // a component of the inspector: grab it (turning changes its kind, as knob 4 does) or let go
            NavKind::Comp(i) => {
                self.ui.comp_cursor = i as usize;
                self.ui.grabbed = !self.ui.grabbed;
            }
            NavKind::Sound(i) => {
                // the kit's sound is parameter 7 (what the knob `sound` sets): choose it and hear it
                h.send(EngineCommand::SetParam { track: self.ui.track as u8, index: 7, value: (i as f32 + 0.5) / 8.0 });
                h.send(EngineCommand::Audition { track: self.ui.track as u8, note: octachrome_seq::step::KIT_BASE_NOTE + i, velocity: 0.9 });
            }
            NavKind::Strip(n) => {
                self.button(Button::Screen(n + 1), true, h);
                self.button(Button::Screen(n + 1), false, h);
            }
            NavKind::Track(t) => {
                self.button(Button::Group(t), true, h);
                self.button(Button::Group(t), false, h);
            }
            NavKind::Cell(c) => {
                let pad = Self::slot_pad(c as usize);
                if self.ui.main == Main::Instrument {
                    // SHIFT + push on a step opens its inspector (what holding the pad does)
                    if self.held.shift && self.ui.mode == Mode::Step {
                        self.last_step[self.ui.track] = c;
                        self.ui.inspect_step = Some(c);
                        self.ui.comp_cursor = 0;
                        self.ui.focus = NavKind::Comp(0);
                        self.ui.left_page = LeftPage::Steps;
                        return;
                    }
                    // an effect of PERFORM is engaged and kept (the wheel is then its intensity); a second push lets it go
                    if self.ui.mode == Mode::Punch && self.ui.punch_choose {
                        self.punch_pad(octachrome_ui::nav_punch_slot(c as usize) as u8, PadEvent::Press, h);
                        return;
                    }
                    if self.ui.mode == Mode::Punch {
                        let slot = octachrome_ui::nav_punch_slot(c as usize);
                        if self.ui.punch.map(|(s, _)| s) == Some(slot) {
                            self.ui.punch = None;
                            h.send(EngineCommand::Punch(None, 0.0));
                        } else {
                            self.ui.punch = Some((slot, 0.5));
                            h.send(EngineCommand::Punch(Some(PUNCH_SLOTS[self.ui.punch_effect(slot)].0), 0.5));
                        }
                        return;
                    }
                    let now = self.now;
                    for ev in [PadEvent::Press, PadEvent::Release] {
                        match self.ui.mode {
                            Mode::Step => self.step_pad(pad, ev, h, now),
                            Mode::Brain => self.brain_pad(pad, ev, h),
                            Mode::Punch => self.punch_pad(pad, ev, h),
                            Mode::Pads | Mode::Keys => self.play_pad(pad, ev, h),
                        }
                    }
                    return;
                }
                for ev in [PadEvent::Press, PadEvent::Release] {
                    match self.ui.main {
                        Main::File => self.file_pad(pad, ev, h),
                        Main::Plugin => self.plugin_pad(pad, ev, h),
                        Main::Pattern => self.pattern_pad(pad, ev, h),
                        Main::Scene => self.scene_pad(pad, ev, h),
                        Main::Arranger => self.arranger_pad(pad, ev, h),
                        Main::Browser => self.browser_pad(pad, ev, h),
                        Main::Sampling => self.sampling_pad(pad, ev, h),
                        _ => {}
                    }
                }
            }
        }
    }

    /// The name of the instrument on the selected track.
    fn instrument_name(&self, h: &EngineHandle) -> Option<String> {
        h.slots[self.ui.track].as_ref().and_then(|c| c.lock().ok().map(|c| c.info().name))
    }

    /// The file of a preset of an instrument: `slot` is the pad (8..16 are the player's).
    fn preset_file(&self, name: &str, slot: usize) -> Option<std::path::PathBuf> {
        let safe: String = name.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
        Some(self.presets_dir.as_ref()?.join(safe).join(format!("user-{}.preset", slot - 7)))
    }

    /// The sixteen presets of the selected track's instrument: the top eight come with it (`presets.txt`), the bottom eight are the player's files.
    fn refresh_browser(&mut self, h: &EngineHandle) {
        self.ui.confirm = None;
        let name = self.instrument_name(h);
        self.ui.browse_inst = name.clone().unwrap_or_else(|| "empty track".into());
        let factory = name.as_deref().map(octachrome_cartridges::presets::factory).unwrap_or_default();
        self.ui.browse = (0..16usize)
            .map(|i| {
                if i < 8 {
                    return factory.get(i).map_or((String::new(), false), |p| (p.0.clone(), true));
                }
                let file = name.as_ref().and_then(|n| self.preset_file(n, i));
                let has = file.as_ref().is_some_and(|p| p.is_file());
                (file.as_deref().and_then(crate::projectfile::read_name).unwrap_or_else(|| format!("user {}", i - 7)), has)
            })
            .collect();
    }

    /// The pads of BROWSER: a tap loads the preset into the track's instrument and plays a note; SHIFT + tap on the
    /// player's eight saves the instrument's knobs into it.
    fn browser_pad(&mut self, pad: u8, ev: PadEvent, h: &mut EngineHandle) {
        if !matches!(ev, PadEvent::Press | PadEvent::Strike(_)) || self.pad_down_at[pad as usize].is_some() {
            if ev == PadEvent::Release {
                self.pad_down_at[pad as usize] = None;
            }
            return;
        }
        self.pad_down_at[pad as usize] = Some(0);
        let slot = Self::pad_to_step(pad) as usize;
        self.ui.browse_last = Some(slot);
        if self.held.select {
            let file = self.instrument_name(h).and_then(|n| if slot >= 8 { self.preset_file(&n, slot) } else { None });
            self.begin_naming(slot, file, "preset", Main::Browser, h);
            return;
        }
        if self.held.erase {
            let file = self.instrument_name(h).and_then(|n| if slot >= 8 { self.preset_file(&n, slot) } else { None });
            let (note, done) = self.erase_place(slot, file, "preset");
            self.ui.browse_note = note;
            if done {
                self.refresh_browser(h);
            }
            return;
        }
        self.ui.confirm = None;
        let track = self.ui.track;
        let (Some(name), Some(cart)) = (self.instrument_name(h), h.slots[track].clone()) else {
            self.ui.browse_note = "this track has no instrument (PLUG-IN)".into();
            return;
        };
        if slot < 8 {
            if self.held.shift {
                self.ui.browse_note = "the presets that come with it stay as they are".into();
                return;
            }
            let Some((preset, knobs)) = octachrome_cartridges::presets::factory(&name).into_iter().nth(slot) else {
                self.ui.browse_note = "empty: this instrument has fewer presets".into();
                return;
            };
            for (i, v) in knobs.into_iter().enumerate() {
                if let Some(value) = v {
                    h.send(EngineCommand::SetParam { track: track as u8, index: i as u8, value });
                }
            }
            self.ui.browse_note = format!("loaded {preset}");
            let note = self.audition_note(h);
            self.audition(h, note, 0.9);
            return;
        }
        let Some(file) = self.preset_file(&name, slot) else {
            self.ui.browse_note = "nowhere to save".into();
            return;
        };
        if self.held.shift {
            let Some(state) = cart.lock().ok().map(|c| c.save_state()) else { return };
            let mut bytes = b"OCTS\x01".to_vec();
            bytes.extend_from_slice(&state);
            let tmp = file.with_extension("tmp");
            let wrote = file
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|_| std::fs::write(&tmp, &bytes))
                .and_then(|_| std::fs::rename(&tmp, &file));
            self.ui.browse_note = match wrote {
                Ok(()) => {
                    if crate::projectfile::read_name(&file).is_none() {
                        crate::projectfile::write_name(&file, &crate::projectfile::today());
                    }
                    format!("saved in user {}", slot - 7)
                }
                Err(e) => format!("could not save: {e}"),
            };
            self.refresh_browser(h);
            return;
        }
        let Some(bytes) = std::fs::read(&file).ok().filter(|b| b.starts_with(b"OCTS\x01") || b.starts_with(b"OP8S\x01")) else {
            self.ui.browse_note = "empty: SHIFT + tap saves here".into();
            return;
        };
        // the knobs of the instrument take the preset's values; the engine is told so that it keeps them as its own
        let values: Vec<Option<f32>> = match cart.lock() {
            Ok(mut c) => {
                c.load_state(&bytes[5..]);
                (0..8).map(|i| c.parameter_value(i)).collect()
            }
            Err(_) => return,
        };
        for (i, v) in values.into_iter().enumerate() {
            if let Some(value) = v {
                h.send(EngineCommand::SetParam { track: track as u8, index: i as u8, value });
            }
        }
        self.ui.browse_note = format!("loaded user {}", slot - 7);
        let note = self.audition_note(h);
        self.audition(h, note, 0.9);
    }

    /// Remember what the samples folder looks like now, without loading anything: the instruments were just made from it (or the player's
    /// folder was just chosen). Whatever changes in it after this is what `rescan_samples` puts in.
    pub fn watch_samples(&mut self) {
        let found = self.samples_dir.as_deref().map(octachrome_cartridges::sampler::scan_folder).unwrap_or_default();
        self.sample_stamps = (0..8).map(|k| found.get(k).and_then(|f| f.as_ref()).and_then(|f| stamp_of(&f.path))).collect();
    }

    /// Look at the samples folder again and put in the instruments the sounds that are new or changed since the last look: the player can
    /// copy WAV files in while Octachrome runs. A place whose file is gone becomes empty. Returns how many places were filled or emptied.
    fn rescan_samples(&mut self, h: &mut EngineHandle) -> usize {
        let Some(dir) = self.samples_dir.clone() else { return 0 };
        let found = octachrome_cartridges::sampler::scan_folder(&dir);
        self.sample_stamps.resize(8, None);
        let mut changed = 0;
        for (k, f) in found.into_iter().enumerate().take(8) {
            let stamp = f.as_ref().and_then(|f| stamp_of(&f.path));
            if stamp == self.sample_stamps[k] {
                continue;
            }
            let data = f.map_or_else(Vec::new, |f| f.sample.data().to_vec());
            for c in h.slots.iter().flatten() {
                if let Ok(mut c) = c.lock() {
                    c.load_sample(k, data.clone());
                }
            }
            self.sample_stamps[k] = stamp;
            changed += 1;
        }
        if changed > 0 {
            self.refresh_samples();
        }
        changed
    }

    /// The WAV file in each of the eight places of the player's own, as the samples folder lays them out (`rec-N.wav` is place N; the other
    /// files fill the free places in the order of their names).
    fn sample_files(&self) -> Vec<Option<std::path::PathBuf>> {
        self.samples_dir.as_deref().map(octachrome_cartridges::sampler::scan_folder).unwrap_or_default().into_iter().map(|f| f.map(|f| f.path)).collect()
    }

    /// Which of the eight places of the player's own have a recording file.
    fn refresh_samples(&mut self) {
        // the file of each place is the one the folder gives it: `rec-N.wav`, or a WAV the player copied in (which takes a free place)
        let files = self.sample_files();
        for k in 0..8 {
            let file = files.get(k).cloned().flatten();
            self.ui.smp.saved[k] = file.as_ref().is_some_and(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("rec-")));
            self.ui.smp.names[k] = file.and_then(|f| crate::projectfile::read_name(&f)).unwrap_or_default();
        }
    }

    /// Drop the count-in of REC, if one is going.
    fn cancel_rec_count(&mut self) -> bool {
        self.ui.rec_count = 0;
        self.rec_countin.take().is_some()
    }

    /// Every frame while REC counts in: a click on each beat of the project's tempo, then REC is armed and it plays.
    fn rec_count_tick(&mut self, h: &mut EngineHandle, now_ms: u64) {
        let Some((from_ms, done)) = self.rec_countin else { return };
        if self.ui.main != Main::Instrument || h.status.playing.load(std::sync::atomic::Ordering::Relaxed) {
            self.cancel_rec_count(); // left composing, or something else started it (the outside clock)
            return;
        }
        let beat_ms = (60_000.0 / h.project.bpm.max(20.0)) as u64;
        let beat = (now_ms.saturating_sub(from_ms) / beat_ms.max(1)) as u8;
        if beat >= COUNT_IN_BEATS {
            self.cancel_rec_count();
            self.ui.rec = true;
            h.toggle_play();
        } else {
            if beat >= done {
                h.send(EngineCommand::Click(beat + 1 == COUNT_IN_BEATS));
                self.rec_countin = Some((from_ms, beat + 1));
            }
            self.ui.rec_count = COUNT_IN_BEATS - beat;
        }
    }

    /// REC in SAMPLING: start recording from the chosen source, or stop.
    fn toggle_record(&mut self, h: &mut EngineHandle) {
        if self.countin.take().is_some() {
            // REC during the count-in cancels it
            self.ui.smp.counting = 0;
            return;
        }
        if self.ui.smp.recording || self.ui.smp.armed {
            h.send(EngineCommand::Record(None));
            self.ui.smp.recording = false;
            self.ui.smp.armed = false;
            return;
        }
        let source = if self.ui.smp.source == 0 { octachrome_engine::RecSource::Input } else { octachrome_engine::RecSource::Resample };
        // SHIFT + REC waits for a sound; with the count-in on, REC counts three beats first; otherwise it starts at once
        let arm = self.held.shift;
        if !arm && self.ui.smp.count_in {
            self.countin = Some(CountIn { from_ms: self.now, source, beats_done: 0 });
            self.ui.smp.counting = COUNT_IN_BEATS;
            self.ui.smp.note = String::new();
            return;
        }
        if arm {
            h.send(EngineCommand::RecordWhenLoud(source, octachrome_ui::SAMPLING_ARM_THRESHOLD));
        } else {
            h.send(EngineCommand::Record(Some(source)));
        }
        // the take starts again: the part that is kept is all of it
        let s = &mut self.ui.smp;
        (s.recording, s.len, s.start, s.end, s.peaks, s.note) = (!arm, 0, 0.0, 1.0, Vec::new(), String::new());
        s.armed = arm;
        self.smp_drawn = 0;
    }

    /// Every frame in SAMPLING: what the engine has recorded, how loud it is, and the wave to draw.
    fn sampling_tick(&mut self, h: &mut EngineHandle, now_ms: u64) {
        if let Some(c) = &mut self.countin {
            // a beat of the project's tempo each: a click at the start of every one, and the recording after the last
            let beat_ms = (60_000.0 / h.project.bpm.max(20.0)) as u64;
            let beat = ((now_ms.saturating_sub(c.from_ms)) / beat_ms.max(1)) as u8;
            if beat >= COUNT_IN_BEATS {
                let source = c.source;
                self.countin = None;
                self.ui.smp.counting = 0;
                h.send(EngineCommand::Record(Some(source)));
                let s = &mut self.ui.smp;
                (s.recording, s.len, s.start, s.end, s.peaks, s.note) = (true, 0, 0.0, 1.0, Vec::new(), String::new());
                self.smp_drawn = 0;
            } else {
                if beat >= c.beats_done {
                    // the last click of the count is the high one
                    h.send(EngineCommand::Click(beat + 1 == COUNT_IN_BEATS));
                    c.beats_done = beat + 1;
                }
                self.ui.smp.counting = COUNT_IN_BEATS - beat;
            }
        }
        let st = &h.status;
        let s = &mut self.ui.smp;
        s.phase = (now_ms % 2000) as f32 / 2000.0;
        let was = s.recording;
        s.recording = st.recording.load(Relaxed);
        s.armed = st.armed.load(Relaxed);
        s.len = st.rec_len.load(Relaxed) as usize;
        let peak = st.rec_peak();
        s.level = if s.recording || s.armed { peak.max(s.level * 0.9) } else { s.level * 0.9 };
        if was && !s.recording && s.len > 0 {
            s.note = if s.len >= octachrome_engine::MAX_RECORD { "thirty seconds: that is all it keeps".into() } else { String::new() };
        }
        if s.len != self.smp_drawn {
            if let Ok(take) = st.take.try_lock() {
                s.peaks = octachrome_ui::peaks_of(&take[..s.len.min(take.len())]);
                self.smp_drawn = s.len;
            }
        }
    }

    /// The knobs under the right screen: source, start, end, fade.
    fn sampling_knob(&mut self, k: usize, delta: i32, h: &mut EngineHandle) {
        if !(4..8).contains(&k) {
            return;
        }
        let d = delta as f32 / SWEEP;
        let n = if k == 4 { self.detents(k, delta) } else { 0 };
        let s = &mut self.ui.smp;
        match k {
            4 if !s.recording && !s.armed && s.counting == 0 => s.source = (s.source as i32 + n).clamp(0, 1) as u8,
            5 => s.start = (s.start + d).clamp(0.0, (s.end - 0.01).max(0.0)),
            6 => s.end = (s.end + d).clamp((s.start + 0.01).min(1.0), 1.0),
            7 => s.fade = (s.fade + d).clamp(0.0, 1.0),
            _ => {}
        }
        if k == 5 || k == 6 {
            // a part that is playing follows the cut (the engine does nothing if none is)
            let (a, b) = self.ui.smp.window();
            h.send(EngineCommand::PreviewWindow(a as u32, b as u32));
        }
    }

    /// The part of the take that is kept, faded at both ends and brought to the same level as every sample.
    fn kept(&self, h: &EngineHandle) -> Option<Vec<f32>> {
        let s = &self.ui.smp;
        let (a, b) = s.window();
        if b <= a {
            return None;
        }
        let take = h.status.take.try_lock().ok()?;
        let mut data: Vec<f32> = take[a..b].to_vec();
        drop(take);
        let fade = s.fade_samples().max(48).min(data.len() / 2);
        for i in 0..fade {
            let g = i as f32 / fade as f32;
            data[i] *= g;
            let j = data.len() - 1 - i;
            data[j] *= g;
        }
        let peak = data.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        if peak > 1e-6 {
            let g = 0.9 / peak;
            data.iter_mut().for_each(|x| *x *= g);
        }
        Some(data)
    }

    /// The pads of SAMPLING: the top two rows save the kept part into a place, the bottom two listen to it.
    fn sampling_pad(&mut self, pad: u8, ev: PadEvent, h: &mut EngineHandle) {
        if !matches!(ev, PadEvent::Press | PadEvent::Strike(_)) {
            return;
        }
        if self.ui.smp.recording || self.ui.smp.armed || self.ui.smp.counting > 0 {
            self.ui.smp.note = "stop recording first (REC)".into();
            return;
        }
        let slot = Self::pad_to_step(pad) as usize;
        // SELECT held: name the recording that is in that place (it has none of its own to name before it is saved)
        if self.held.select && slot < 8 {
            let path = self.sample_files().get(slot).cloned().flatten();
            self.begin_naming(slot + 8, path, "recording", Main::Sampling, h);
            return;
        }
        let Some(data) = self.kept(h) else {
            self.ui.smp.note = "nothing recorded yet (REC)".into();
            return;
        };
        if slot >= 8 {
            let (a, b) = self.ui.smp.window();
            h.send(EngineCommand::Preview(Some((a as u32, b as u32))));
            return;
        }
        let Some(dir) = self.samples_dir.clone() else {
            self.ui.smp.note = "no folder for samples".into();
            return;
        };
        let file = dir.join(octachrome_cartridges::sampler::recording_file(slot));
        let tmp = file.with_extension("wav.tmp");
        let wrote = std::fs::create_dir_all(&dir)
            .and_then(|_| std::fs::write(&tmp, octachrome_cartridges::wav::encode_16(&data, octachrome_cartridge::SAMPLE_RATE as u32)))
            .and_then(|_| std::fs::rename(&tmp, &file));
        if let Err(e) = wrote {
            self.ui.smp.note = format!("could not save: {e}");
            return;
        }
        // every sampler that is playing gets it at once
        for c in h.slots.iter().flatten() {
            if let Ok(mut c) = c.lock() {
                c.load_sample(slot, data.clone());
            }
        }
        // what was just written is what the instruments have: a later look at the folder does not load it again
        self.sample_stamps.resize(8, None);
        self.sample_stamps[slot] = stamp_of(&file);
        self.refresh_samples();
        self.ui.smp.note = format!("saved in user {}", slot + 1);
    }

    fn refresh_plugs(&mut self, h: &EngineHandle) {
        self.ui.plugs = (0..16)
            .map(|i| match (self.ui.plug_bank, FACTORY_INSTRUMENTS.get(i), self.installed.get(i)) {
                (0, Some((name, _, built)), _) => (name.to_string(), *built),
                (1, _, Some((_, name))) => (name.clone(), true),
                _ => (String::new(), false),
            })
            .collect();
        self.ui.plug_current = self.instrument_name(h).and_then(|n| match self.ui.plug_bank {
            0 => FACTORY_INSTRUMENTS.iter().position(|f| f.1 == n),
            _ => self.installed.iter().position(|f| f.1 == n),
        });
    }

    /// PAGE ◀ ▶ in PLUG-IN: the sixteen that come with it (0) or the sixteen places for the installed ones (1).
    fn open_bank(&mut self, bank: usize, h: &EngineHandle) {
        self.ui.plug_bank = bank;
        self.ui.confirm = None;
        self.ui.plug_note.clear();
        if bank == 1 {
            self.look_at_instruments();
            self.tell_wrong();
        }
        self.refresh_plugs(h);
        self.ui.grabbed = false;
        self.ui.focus = NavKind::Cell(self.ui.plug_current.unwrap_or(0) as u8);
    }

    /// Read the folder of the installed instruments: what is in it is what the second bank of PLUG-IN has, and what `create()`, BROWSER and
    /// the icons know. Returns whether it is different from the last time.
    pub fn look_at_instruments(&mut self) -> bool {
        self.installed_at = self.now;
        let Some(dir) = &self.instruments_dir else { return false };
        let scan = octachrome_cartridges::patch::scan(dir);
        octachrome_ui::icons::install(scan.found.iter().map(|(_, p)| (p.name.clone(), p.icon.clone())).collect());
        let found: Vec<_> = scan.found.iter().map(|(path, p)| (path.clone(), p.name.clone())).collect();
        octachrome_cartridges::patch::install(scan.found.into_iter().map(|f| f.1).collect());
        let changed = found != self.installed || scan.wrong != self.installed_wrong;
        (self.installed, self.installed_wrong) = (found, scan.wrong);
        changed
    }

    /// Say what is wrong with the first text that could not be read, if there is one.
    fn tell_wrong(&mut self) {
        if let Some(w) = self.installed_wrong.first() {
            self.ui.plug_note = w.clone();
        }
    }

    /// While the bank of the installed ones is open, a file that is copied into the folder (or taken out of it) is seen by itself.
    fn watch_instruments(&mut self, h: &EngineHandle) {
        if self.ui.main != Main::Plugin || self.ui.plug_bank != 1 || self.now.saturating_sub(self.installed_at) < INSTALL_LOOK_MS {
            return;
        }
        let before = self.installed.len();
        if self.look_at_instruments() {
            self.ui.confirm = None;
            self.ui.plug_note = if self.installed.len() > before { "a new instrument is here".into() } else { String::new() };
            self.tell_wrong();
            self.refresh_plugs(h);
        }
    }

    /// ERASE held and a pad of the installed ones: the second touch takes its file away (the first marks it). A track that has the
    /// instrument keeps it until it gets another.
    fn erase_installed(&mut self, slot: usize, h: &EngineHandle) {
        let Some((path, name)) = self.installed.get(slot).cloned() else {
            self.ui.confirm = None;
            self.ui.plug_note = "nothing to erase there".into();
            return;
        };
        if self.ui.confirm != Some(slot) {
            self.ui.confirm = Some(slot);
            self.ui.plug_note = format!("erase {name}? touch it again");
            return;
        }
        self.ui.confirm = None;
        self.ui.plug_note = if std::fs::remove_file(&path).is_ok() { format!("erased {name}") } else { "could not erase it".into() };
        self.look_at_instruments();
        self.refresh_plugs(h);
    }

    /// PLUG-IN: a pad puts that instrument on the selected track. The MIDI out is one bridge that owns the MIDI
    /// queue, so choosing it moves the bridge from the track that has it.
    fn plugin_pad(&mut self, pad: u8, ev: PadEvent, h: &mut EngineHandle) {
        if !matches!(ev, PadEvent::Press | PadEvent::Strike(_)) || self.pad_down_at[pad as usize].is_some() {
            if ev == PadEvent::Release {
                self.pad_down_at[pad as usize] = None;
            }
            return;
        }
        self.pad_down_at[pad as usize] = Some(0);
        let slot = Self::pad_to_step(pad) as usize;
        if self.held.erase {
            if self.ui.plug_bank == 1 {
                self.erase_installed(slot, h);
            } else {
                self.ui.plug_note = "the instruments that come with it stay".into();
            }
            return;
        }
        self.ui.confirm = None;
        if let Err(note) = self.put_instrument(self.ui.track, self.ui.plug_bank * 16 + slot, h) {
            self.ui.plug_note = note;
            return;
        }
        self.ui.right_page = 0;
        self.ui.plug_note = String::new();
        self.set_main(Main::Instrument, h);
        // the pad is let go in composing: that release must not toggle a step
        self.pad_down_at[pad as usize] = None;
    }

    /// Put the instrument of place `slot` of PLUG-IN (0..16 the first bank, 16..32 the installed ones) on `track` (what a pad of PLUG-IN
    /// does, and a program change). The MIDI out is one
    /// bridge that owns the MIDI queue, so choosing it moves the bridge from the track that has it. The reason, if it cannot.
    fn put_instrument(&mut self, track: usize, slot: usize, h: &mut EngineHandle) -> Result<(), String> {
        let own = slot.checked_sub(16).and_then(|i| self.installed.get(i)).map(|i| i.1.clone());
        let (label, name, built) = match (FACTORY_INSTRUMENTS.get(slot), &own) {
            (Some(&f), _) => f,
            (None, Some(n)) => (n.as_str(), n.as_str(), true),
            (None, None) => return Err("empty: copy a file into the instruments folder".into()),
        };
        if !built {
            return Err(format!("{label} is not built yet"));
        }
        // (one that was missing when its project opened has the name but not the sound)
        let current = h.slots[track].as_ref().and_then(|c| c.lock().ok().map(|c| c.info())).filter(|i| i.category != octachrome_cartridges::patch::Missing::CATEGORY);
        if current.map(|i| i.name).as_deref() != Some(name) {
            if name == "MidiOutBridge" {
                // move the running bridge here
                let from = (0..TRACKS).find(|&t| h.slots[t].as_ref().is_some_and(|c| c.lock().is_ok_and(|c| c.info().name == name)));
                let Some(from) = from else {
                    return Err("no MIDI out is running".into());
                };
                let bridge = h.slots[from].take();
                h.send(EngineCommand::LoadCartridge { track: from as u8, cartridge: None });
                h.slots[track] = bridge.clone();
                h.send(EngineCommand::LoadCartridge { track: track as u8, cartridge: bridge });
            } else if let Some(c) = octachrome_cartridges::create(name) {
                h.load_cartridge(track, c);
            }
            // a drum kit is programmed in lanes: the track follows the instrument
            if name != "drums" && h.project.tracks[track].kit {
                h.seq(Command::SetKit { track: track as u8, kit: false });
            }
        }
        Ok(())
    }

    /// PATTERN: a tap on a pad shows that pattern of the selected track and has it play from the start of the track's next loop (SHIFT:
    /// at once); a pad held and another tapped copies the first over the second; ERASE and a tap empties it.
    fn pattern_pad(&mut self, pad: u8, ev: PadEvent, h: &mut EngineHandle) {
        let (track, slot) = (self.ui.track as u8, Self::pad_to_step(pad));
        match ev {
            PadEvent::Press | PadEvent::Strike(_) => {
                if self.pad_down_at[pad as usize].is_some() {
                    return;
                }
                self.pad_down_at[pad as usize] = Some(0);
                if self.held.duplicate {
                    match self.dup_src {
                        Some(Dup::Pattern(t, from)) if t == track && from != slot => {
                            h.seq(Command::CopyPattern { track, from, to: slot });
                            self.ui.pattern_note = format!("pattern {} copied over {}", from + 1, slot + 1);
                        }
                        _ => {
                            self.dup_src = Some(Dup::Pattern(track, slot));
                            self.ui.pattern_note = format!("pattern {}: tap where to copy it", slot + 1);
                        }
                    }
                } else if self.held.erase {
                    h.seq(Command::ClearPattern { track, index: slot });
                    self.ui.pattern_note = format!("pattern {} is empty", slot + 1);
                } else if let Some((first, _)) = self.pattern_held.filter(|(first, _)| *first != pad) {
                    let from = Self::pad_to_step(first);
                    h.seq(Command::CopyPattern { track, from, to: slot });
                    self.ui.pattern_note = format!("pattern {} copied over {}", from + 1, slot + 1);
                    self.pattern_held = Some((first, true));
                } else if self.pattern_held.is_none() {
                    self.pattern_held = Some((pad, false));
                }
            }
            PadEvent::Release => {
                let was_down = self.pad_down_at[pad as usize].take().is_some();
                if let Some((first, copied)) = self.pattern_held {
                    if first == pad {
                        self.pattern_held = None;
                        if was_down && !copied && Self::song_plays(h) {
                            self.ui.pattern_note = "the song decides what plays: stop it, or turn song off (ARRANGER, knob 7)".into();
                        } else if was_down && !copied {
                            let now = self.held.shift;
                            h.seq(Command::SetPattern { track, index: slot, now });
                            self.ui.pattern_note = format!("pattern {}{}", slot + 1, if now { " plays now" } else { ": from the next loop" });
                            self.ui.focus = NavKind::Cell(slot);
                        }
                    }
                }
            }
            PadEvent::Pressure(_) => {}
        }
    }

    /// SCENE: a tap launches the scene on the pad (every track's pattern from its next loop, the mutes at once); SHIFT + a tap stores
    /// the patterns and mutes that are now; ERASE + a tap empties it.
    fn scene_pad(&mut self, pad: u8, ev: PadEvent, h: &mut EngineHandle) {
        let slot = Self::pad_to_step(pad);
        match ev {
            PadEvent::Press | PadEvent::Strike(_) => {
                if self.pad_down_at[pad as usize].is_some() {
                    return;
                }
                self.pad_down_at[pad as usize] = Some(0);
                self.ui.focus = NavKind::Cell(slot);
                if self.held.erase {
                    h.seq(Command::ClearScene { index: slot });
                    self.ui.scene_note = format!("scene {} is empty", slot + 1);
                } else if self.held.shift {
                    h.seq(Command::StoreScene { index: slot });
                    self.ui.scene_last = Some(slot as usize);
                    self.ui.scene_note = format!("scene {} stored", slot + 1);
                } else if h.project.scenes[slot as usize].used {
                    h.seq(Command::LaunchScene { index: slot });
                    self.ui.scene_last = Some(slot as usize);
                    self.ui.scene_note = format!("scene {}: patterns from the next loop", slot + 1);
                } else {
                    self.ui.scene_note = format!("scene {} is empty: shift + tap stores", slot + 1);
                }
            }
            PadEvent::Release => self.pad_down_at[pad as usize] = None,
            PadEvent::Pressure(_) => {}
        }
    }

    /// ARRANGER: the step that is chosen (where the 4D is).
    fn arranger_sel(&self) -> usize {
        match self.ui.focus {
            NavKind::Cell(i) => i as usize,
            _ => 0,
        }
    }

    /// ARRANGER: a tap chooses a step of the song (the knobs then set it); ERASE + a tap takes it out and the ones after it move up.
    fn arranger_pad(&mut self, pad: u8, ev: PadEvent, h: &mut EngineHandle) {
        let slot = Self::pad_to_step(pad);
        match ev {
            PadEvent::Press | PadEvent::Strike(_) => {
                if self.pad_down_at[pad as usize].is_some() {
                    return;
                }
                self.pad_down_at[pad as usize] = Some(0);
                let len = h.project.song.len as usize;
                let playing = Self::song_plays(h);
                if self.held.erase && (slot as usize) < len {
                    self.ui.focus = NavKind::Cell(slot);
                    h.seq(Command::RemoveSongStep { index: slot });
                    self.ui.arr_note = format!("step {} taken out", slot + 1);
                } else if self.held.shift && !playing && (slot as usize) <= len && len > 0 {
                    // a step in front of the one tapped: a copy of it (of the last one, on the free place after the end)
                    self.ui.focus = NavKind::Cell(slot);
                    let from = (slot as usize).min(len - 1);
                    let s = h.project.song.steps[from];
                    h.seq(Command::InsertSongStep { index: slot, scene: s.scene, bars: s.bars });
                    self.ui.arr_note = format!("step {} put in", slot + 1);
                } else if let Some((first, _)) = self.arranger_held.filter(|(first, _)| *first != pad) {
                    // a pad held and another tapped: the step of the first goes to the place of the second
                    let from = Self::pad_to_step(first);
                    if (from as usize) < len && (slot as usize) < len {
                        h.seq(Command::MoveSongStep { from, to: slot });
                        self.ui.focus = NavKind::Cell(slot);
                        self.ui.arr_note = format!("step {} moved to {}", from + 1, slot + 1);
                    }
                    self.arranger_held = Some((first, true));
                } else if self.arranger_held.is_none() {
                    self.arranger_held = Some((pad, false));
                }
            }
            PadEvent::Release => {
                self.pad_down_at[pad as usize] = None;
                if let Some((first, moved)) = self.arranger_held {
                    if first == pad {
                        self.arranger_held = None;
                        // a plain tap: it chooses the step, and a song that plays goes there (from the next bar, SHIFT: at once)
                        if !moved {
                            self.ui.focus = NavKind::Cell(slot);
                            self.ui.arr_note.clear();
                            if Self::song_plays(h) && (slot as usize) < h.project.song.len as usize {
                                let now = self.held.shift;
                                h.seq(Command::SongJump { step: slot, now });
                                self.ui.arr_note = if now { format!("step {}: now", slot + 1) } else { format!("step {}: from the next bar", slot + 1) };
                            }
                        }
                    }
                }
            }
            PadEvent::Pressure(_) => {}
        }
    }

    /// ARRANGER, the knobs under the right screen: 5 the scene of the chosen step (a free one is added), 6 its bars, 7 whether the song is
    /// followed (turn right: on, left: off).
    fn arranger_knob(&mut self, k: usize, delta: i32, h: &mut EngineHandle) {
        if !(3..7).contains(&k) {
            return;
        }
        let n = self.detents(k, delta);
        if n == 0 {
            return;
        }
        let sel = self.arranger_sel();
        let song = h.project.song;
        match k {
            3 => {
                // move the chosen step one place earlier or later for each detent (the ones it passes move over)
                let len = song.len as usize;
                if sel < len {
                    let to = (sel as i32 + n).clamp(0, len as i32 - 1) as usize;
                    if to != sel {
                        h.seq(Command::MoveSongStep { from: sel as u8, to: to as u8 });
                        self.ui.focus = NavKind::Cell(to as u8);
                        self.ui.arr_note = format!("step {} moved to {}", sel + 1, to + 1);
                    }
                }
            }
            6 => {
                let on = n > 0;
                h.seq(Command::SetSongOn(on));
                self.ui.arr_note = if on { "the song is followed".into() } else { "the song is not followed".into() };
            }
            _ => {
                let exists = sel < song.len as usize;
                let cur = if exists { song.steps[sel] } else { octachrome_seq::SongStep { scene: 0, bars: 4 } };
                let (mut scene, mut bars) = (cur.scene as i32, cur.bars as i32);
                if exists {
                    if k == 4 {
                        scene = (scene + n).clamp(0, octachrome_seq::SCENES as i32 - 1);
                    } else {
                        bars = (bars + n).clamp(1, 16);
                    }
                }
                h.seq(Command::SetSongStep { index: sel as u8, scene: scene as u8, bars: bars as u8 });
                self.ui.arr_note = if exists { String::new() } else { format!("step {} put in", sel + 1) };
            }
        }
    }

    /// FILE: a pad opens the project in its slot; SHIFT + a pad of the player's slots saves into it.
    fn file_pad(&mut self, pad: u8, ev: PadEvent, h: &mut EngineHandle) {
        if !matches!(ev, PadEvent::Press | PadEvent::Strike(_)) || self.pad_down_at[pad as usize].is_some() {
            if ev == PadEvent::Release {
                self.pad_down_at[pad as usize] = None;
            }
            return;
        }
        self.pad_down_at[pad as usize] = Some(0);
        let slot = Self::pad_to_step(pad) as usize; // reading order: the top two rows are the factory projects
        self.ui.file_last = Some(slot);
        if self.held.duplicate {
            self.file_copy(slot);
            return;
        }
        if self.held.select {
            let path = (slot >= crate::factory::COUNT).then(|| self.projects_dir.as_ref().map(|d| crate::projectfile::user_path(d, slot - crate::factory::COUNT))).flatten();
            self.begin_naming(slot, path, "project", Main::File, h);
            return;
        }
        if self.held.erase {
            let path = (slot >= crate::factory::COUNT).then(|| self.projects_dir.as_ref().map(|d| crate::projectfile::user_path(d, slot - crate::factory::COUNT))).flatten();
            let (note, done) = self.erase_place(slot, path, "project");
            self.ui.file_note = note;
            if done {
                self.refresh_files();
            }
            return;
        }
        self.ui.confirm = None;
        if self.held.shift {
            if slot < crate::factory::COUNT {
                self.ui.file_note = "the factory projects stay as they are".into();
                return;
            }
            let Some(dir) = &self.projects_dir else {
                self.ui.file_note = "nowhere to save".into();
                return;
            };
            let f = crate::projectfile::ProjectFile::capture(h);
            let path = crate::projectfile::user_path(dir, slot - crate::factory::COUNT);
            self.ui.file_note = match crate::projectfile::save(&path, &f) {
                Ok(()) => {
                    // named by the day and the tempo, unless the player has named it already (the name is a text file next to it)
                    if crate::projectfile::read_name(&path).is_none() {
                        crate::projectfile::write_name(&path, &format!("{} {:.0}", crate::projectfile::today(), h.project.bpm));
                    }
                    format!("saved in user {}", slot - crate::factory::COUNT + 1)
                }
                Err(e) => format!("could not save: {e}"),
            };
            self.refresh_files();
            return;
        }
        let path = (slot >= crate::factory::COUNT).then(|| self.projects_dir.as_ref().map(|d| crate::projectfile::user_path(d, slot - crate::factory::COUNT))).flatten();
        let file = if slot < crate::factory::COUNT {
            Some(crate::factory::file(slot))
        } else {
            path.as_ref().and_then(|p| crate::projectfile::load(p))
        };
        match file {
            Some(f) => {
                f.apply(h);
                self.ui.file_note = String::new();
                self.set_main(Main::Instrument, h);
                self.ui.mode = Mode::Step;
                self.pad_down_at[pad as usize] = None; // see below: the release comes in composing
                self.show_the_music(h);
            }
            // a place with a file that cannot be read is left alone; a place with nothing in it opens a new, empty project
            None if path.as_ref().is_some_and(|p| p.exists()) => self.ui.file_note = "damaged: not loaded".into(),
            None => {
                crate::factory::blank().apply(h);
                self.ui.file_note = "a new empty project: SHIFT + tap saves it".into();
                self.set_main(Main::Instrument, h);
                self.ui.mode = Mode::Step;
                self.pad_down_at[pad as usize] = None;
            }
        }
    }

    /// DUPLICATE held in FILE: a touch on a project marks it, and a touch on one of the player's own places puts a copy of it there (with
    /// its name, so the two can be told apart by the day). A place with a project in it is not overwritten.
    fn file_copy(&mut self, slot: usize) {
        let Some(dir) = self.projects_dir.clone() else {
            self.ui.file_note = "nowhere to save".into();
            return;
        };
        let src = match self.dup_src {
            Some(Dup::File(s)) => s as usize,
            _ => {
                let has = slot < crate::factory::COUNT || crate::projectfile::user_path(&dir, slot - crate::factory::COUNT).is_file();
                if has {
                    self.dup_src = Some(Dup::File(slot as u8));
                    self.ui.file_note = "copy: now touch one of your empty places".into();
                } else {
                    self.ui.file_note = "nothing there to copy".into();
                }
                return;
            }
        };
        if slot < crate::factory::COUNT {
            self.ui.file_note = "the factory projects stay as they are".into();
            return;
        }
        let to = crate::projectfile::user_path(&dir, slot - crate::factory::COUNT);
        if slot == src || to.is_file() {
            self.ui.file_note = if slot == src { "a copy goes in another place".into() } else { "that place has a project: ERASE it first".into() };
            return;
        }
        let from = (src >= crate::factory::COUNT).then(|| crate::projectfile::user_path(&dir, src - crate::factory::COUNT));
        let file = match &from {
            None => Some(crate::factory::file(src)),
            Some(p) => crate::projectfile::load(p),
        };
        self.ui.file_note = match file.map(|f| crate::projectfile::save(&to, &f)) {
            Some(Ok(())) => {
                let name = from.as_ref().and_then(|p| crate::projectfile::read_name(p)).unwrap_or_else(|| format!("copy {}", crate::projectfile::today()));
                crate::projectfile::write_name(&to, &name);
                self.dup_src = None;
                format!("copied into user {}", slot + 1 - crate::factory::COUNT)
            }
            Some(Err(e)) => format!("could not save: {e}"),
            None => "damaged: not copied".into(),
        };
        self.refresh_files();
    }

    /// ERASE held and a pad of FILE or BROWSER: the player's own places are erased, but only on the second touch of the same one (the
    /// first marks it, in red, and says so; any other touch lets it be). Returns what to say and whether something was erased.
    fn erase_place(&mut self, slot: usize, path: Option<std::path::PathBuf>, what: &str) -> (String, bool) {
        let first = if what == "project" { crate::factory::COUNT } else { 8 };
        if slot < first {
            self.ui.confirm = None;
            return (format!("the {what}s that come with it stay as they are"), false);
        }
        let Some(path) = path.filter(|p| p.is_file()) else {
            self.ui.confirm = None;
            return ("nothing to erase there".into(), false);
        };
        if self.ui.confirm == Some(slot) {
            self.ui.confirm = None;
            let name = crate::projectfile::read_name(&path).unwrap_or_else(|| format!("user {}", slot + 1 - first));
            return if crate::projectfile::erase(&path) { (format!("erased {name}"), true) } else { ("could not erase it".into(), false) };
        }
        self.ui.confirm = Some(slot);
        let name = crate::projectfile::read_name(&path).unwrap_or_else(|| format!("user {}", slot + 1 - first));
        (format!("erase {name}? touch it again"), false)
    }

    /// After a project opens, put the screens on something: the first track that has steps, its first page, and on a kit the sound
    /// that has steps (so that what is drawn is not an empty lane).
    fn show_the_music(&mut self, h: &mut EngineHandle) {
        let tracks = h.project.tracks;
        let has = |t: usize| tracks[t].steps[..tracks[t].length as usize].iter().any(|s| s.active);
        if let Some(t) = (0..TRACKS).find(|&t| has(t)) {
            self.ui.track = t;
            if tracks[t].kit {
                let lane = (0..8u8).find(|&l| tracks[t].steps[..tracks[t].length as usize].iter().any(|s| s.lanes & (1 << l) != 0));
                if let Some(l) = lane {
                    h.send(EngineCommand::SetParam { track: t as u8, index: 7, value: (l as f32 + 0.5) / 8.0 });
                }
            }
        }
        self.ui.right_page = 0;
        self.ui.left_page = LeftPage::Steps;
        self.ui.inspect_step = None;
    }

    /// The note a tap on a step places on this track's instrument, if it chooses a sound by a knob.
    /// The chosen sound of the selected track's kit, or `None` when the audio thread holds the instrument right now
    /// (not the same as `Some(None)`: no sound chosen).
    fn try_paint_note(&self, h: &EngineHandle) -> Option<Option<u8>> {
        match h.slots[self.ui.track].as_ref() {
            None => Some(None),
            Some(c) => c.try_lock().ok().map(|c| c.paint_note()),
        }
    }

    fn paint_note(&self, h: &EngineHandle) -> Option<u8> {
        let c = h.slots[self.ui.track].as_ref()?;
        let c = c.try_lock().ok()?;
        c.paint_note()
    }

    /// The note to play when a knob is turned: the chosen sound, else the track's first step, else a C.
    fn audition_note(&self, h: &EngineHandle) -> u8 {
        self.paint_note(h).unwrap_or_else(|| {
            h.project.tracks[self.ui.track].steps.iter().find(|s| s.active).map_or(48, |s| s.note)
        })
    }

    /// Play a note on the selected track now.
    fn audition(&mut self, h: &mut EngineHandle, note: u8, velocity: f32) {
        h.send(EngineCommand::Audition { track: self.ui.track as u8, note, velocity });
    }

    /// Let go of whatever a pad is holding: an engaged effect, a live chord.
    fn release_pads(&mut self, h: &mut EngineHandle) {
        if self.ui.mode == Mode::Punch && self.ui.punch.is_some() {
            h.send(EngineCommand::Punch(None, 0.0));
            self.ui.punch = None;
        }
        if self.ui.mode == Mode::Brain && self.ui.live_chord_pad.take().is_some() {
            h.seq(Command::SetLiveChord(None));
        }
        self.release_chord(h);
        for pad in 0..16 {
            if let Some(note) = self.held_notes[pad].take() {
                h.send(EngineCommand::LiveNote { track: self.ui.track as u8, note, velocity: 0.0, on: false });
            }
        }
        self.ui.pads_down = [false; 16];
        self.pad_down_at = [None; 16];
    }

    /// PAD MODE and KEYBOARD: a pad plays its note on the track's instrument while it is held (and REC, when armed, writes it).
    fn play_pad(&mut self, pad: u8, ev: PadEvent, h: &mut EngineHandle) {
        let p = pad as usize;
        let track = self.ui.track as u8;
        match ev {
            // SELECT + a pad chooses it without sounding it: on a kit, the sound of that pad (nothing is written either)
            PadEvent::Press | PadEvent::Strike(_) if self.held.select => {
                if self.ui.lane.is_some() && pad < 8 {
                    h.send(EngineCommand::SetParam { track, index: 7, value: (pad as f32 + 0.5) / 8.0 });
                }
            }
            PadEvent::Press | PadEvent::Strike(_) if self.held_notes[p].is_none() => {
                let Some(note) = octachrome_ui::pad_note(&self.ui, &h.project, pad) else { return };
                let velocity = self.pad_velocity(if let PadEvent::Strike(v) = ev { v } else { 0.8 });
                h.send(EngineCommand::LiveNote { track, note, velocity, on: true });
                self.held_notes[p] = Some(note);
                self.pressure_sent[p] = u8::MAX;
                self.ui.pads_down[p] = true;
                self.record(h, note, velocity);
            }
            PadEvent::Release => {
                if let Some(note) = self.held_notes[p].take() {
                    h.send(EngineCommand::LiveNote { track, note, velocity: 0.0, on: false });
                }
                self.ui.pads_down[p] = false;
            }
            // the finger pressing harder on a held pad: channel aftertouch to the instrument (only the MIDI out sends it)
            PadEvent::Pressure(v) if self.held_notes[p].is_some() => {
                let value = (v.clamp(0.0, 1.0) * 127.0).round() as u8;
                if value != self.pressure_sent[p] {
                    self.pressure_sent[p] = value;
                    h.send(EngineCommand::Pressure { track, value: v });
                }
            }
            _ => {}
        }
    }

    /// NOTE REPEAT: while a pad is held in PAD MODE or KEYBOARD, its note sounds again every step of the rate (with several held,
    /// one pad after the other, from the lowest: an arpeggio), and REC writes each one.
    fn repeat_tick(&mut self, h: &mut EngineHandle) {
        let held: Vec<usize> = (0..16).filter(|&p| self.held_notes[p].is_some()).collect();
        if !self.ui.repeat || held.is_empty() || !matches!(self.ui.mode, Mode::Pads | Mode::Keys) || self.ui.main != Main::Instrument {
            self.rep_next = 0;
            self.rep_idx = 0;
            return;
        }
        let per_beat = octachrome_ui::REPEAT_RATES[self.ui.repeat_rate_index()].1 as f32;
        let interval = (60_000.0 / h.project.bpm.max(20.0) / per_beat) as u64;
        if self.rep_next == 0 {
            self.rep_next = self.now + interval;
        }
        if self.now < self.rep_next {
            return;
        }
        self.rep_next += interval;
        if self.rep_next <= self.now {
            self.rep_next = self.now + interval;
        }
        let track = self.ui.track as u8;
        for &p in &held {
            if let Some(n) = self.held_notes[p] {
                h.send(EngineCommand::LiveNote { track, note: n, velocity: 0.0, on: false });
            }
        }
        self.rep_idx = (self.rep_idx + 1) % held.len();
        if let Some(note) = self.held_notes[held[self.rep_idx]] {
            let velocity = self.pad_velocity(0.8);
            h.send(EngineCommand::LiveNote { track, note, velocity, on: true });
            self.record(h, note, velocity);
        }
    }

    /// The step REC and AUTO write to: the one nearest to now (late in a step it belongs to the next one), the one sounding, or the next,
    /// by how REC rounds.
    fn rec_step(&self, h: &EngineHandle) -> usize {
        use std::sync::atomic::Ordering::Relaxed;
        let t = self.ui.track;
        let len = h.project.tracks[t].len();
        let mut step = h.status.playhead[t].load(Relaxed) as usize % len;
        let late = h.status.phase[t].load(Relaxed) >= 128;
        if self.ui.quantize == 2 || (self.ui.quantize == 0 && late) {
            step = (step + 1) % len;
        }
        step
    }

    /// AUTO: the value an instrument knob has now is written as the lock of that parameter on the step the sequencer is at (the lock it
    /// had there is replaced); it sounds when that step plays.
    fn record_auto(&mut self, h: &mut EngineHandle, index: usize) {
        use octachrome_seq::step::StepComponent;
        let t = self.ui.track;
        let step = self.rec_step(h);
        let value = (h.param(t, index) * 255.0).round().clamp(0.0, 255.0) as u8;
        let lock = StepComponent::ParamLock { index: index as u8, value };
        let comps = h.project.tracks[t].steps[step].components;
        let (track, step) = (t as u8, step as u8);
        match comps.iter().position(|c| matches!(c, StepComponent::ParamLock { index: i, .. } if *i as usize == index)) {
            Some(i) => h.seq(Command::SetComponent { track, step, index: i as u8, component: lock }),
            None => h.seq(Command::AddComponent { track, step, component: lock }),
        };
    }

    /// REC: write a note played by hand into the selected track, at the step nearest to now. On a drum
    /// kit the sound's lane is switched on in that step (so several sounds can share it); anywhere
    /// else the step takes the note and the velocity, keeping its gate and components. Does nothing
    /// unless REC is armed and the sequencer is running.
    fn record(&mut self, h: &mut EngineHandle, note: u8, velocity: f32) {
        use std::sync::atomic::Ordering::Relaxed;
        if !self.ui.rec || !h.status.playing.load(Relaxed) {
            return;
        }
        let t = self.ui.track;
        let step = self.rec_step(h);
        let track = t as u8;
        let mut v = h.project.tracks[t].steps[step];
        // replace: the first note of a pass over the step wipes what it had (notes struck together, within 300 ms, still add up)
        if self.ui.replace {
            let same = self.rec_last.is_some_and(|(lt, ls, at)| lt == t && ls == step && self.now.saturating_sub(at) < 300);
            if !same {
                v = octachrome_seq::step::Step { gate: v.gate, ..Default::default() };
            }
            self.rec_last = Some((t, step, if same { self.rec_last.map_or(self.now, |r| r.2) } else { self.now }));
        }
        if self.ui.lane.is_some() {
            if !h.project.tracks[t].kit {
                h.seq(Command::SetKit { track, kit: true });
                v = h.project.tracks[t].steps[step];
            }
            v.lanes |= 1 << ((note - octachrome_seq::step::KIT_BASE_NOTE) % 8);
        } else {
            v.note = note;
        }
        v.active = true;
        v.velocity = self.rec_velocity(velocity);
        h.seq(Command::SetStep { track, step: step as u8, value: v });
    }

    /// The velocity written by REC: the strike's, or 100 with FIXED VEL.
    fn rec_velocity(&self, velocity: f32) -> u8 {
        if self.ui.fixed_vel {
            return FIXED_VELOCITY;
        }
        (velocity * 127.0).round().clamp(1.0, 127.0) as u8
    }

    /// The velocity a pad plays at: the strike's, or the fixed one.
    fn pad_velocity(&self, strike: f32) -> f32 {
        if self.ui.fixed_vel {
            FIXED_VELOCITY as f32 / 127.0
        } else {
            strike.clamp(0.1, 1.0)
        }
    }

    /// TAP: the tempo from the last taps (the first tap after a pause only starts counting).
    fn tap_tempo(&mut self, h: &mut EngineHandle) {
        if self.taps.last().is_some_and(|&t| self.now.saturating_sub(t) > 2000) {
            self.taps.clear();
        }
        self.taps.push(self.now);
        if self.taps.len() > 5 {
            self.taps.remove(0);
        }
        if self.taps.len() >= 2 {
            let span = (self.taps[self.taps.len() - 1] - self.taps[0]) as f32 / (self.taps.len() - 1) as f32;
            h.seq(Command::SetBpm(60_000.0 / span));
        }
    }

    /// KEYBOARD: move the pads an octave (the 4D encoder, left and right).
    fn shift_octave(&mut self, by: i32, h: &mut EngineHandle) {
        self.release_pads(h);
        self.ui.octave = (self.ui.octave + by).clamp(-2, 4);
    }

    /// Like `set_mode`, but the button of the mode already active goes back to STEP.
    fn toggle_mode(&mut self, m: Mode, h: &mut EngineHandle) {
        let to = if self.ui.main == Main::Instrument && self.ui.mode == m { Mode::Step } else { m };
        self.set_mode(to, h);
    }

    /// Screen buttons 3 and 4: the step view, on that page of the left screen; the same button again goes back to the steps.
    fn open_left(&mut self, page: LeftPage, h: &mut EngineHandle) {
        let open = self.ui.main == Main::Instrument
            && self.ui.mode == Mode::Step
            && self.ui.inspect_step.is_none()
            && self.ui.left_page == page;
        self.set_mode(Mode::Step, h);
        if !open {
            self.ui.left_page = page;
        }
    }

    /// A pad mode button: choose the pad mode, and go back to composing.
    fn set_mode(&mut self, m: Mode, h: &mut EngineHandle) {
        self.release_pads(h);
        if m != Mode::Punch {
            self.ui.punch_choose = false;
        }
        self.ui.main = Main::Instrument;
        self.ui.left_page = LeftPage::Steps;
        self.ui.mode = m;
        self.ui.inspect_step = None;
        self.inspector_pad = None;
        // PERFORM is played on its sixteen effects: the focus starts on one (unless it already is on a pad)
        if m == Mode::Punch && !matches!(self.ui.focus, NavKind::Cell(_)) {
            self.ui.focus = NavKind::Cell(0);
        }
    }

    /// Change the main mode (docs/buttons.md §1). Entering settings lets go of
    /// the pads, which do nothing there.
    fn set_main(&mut self, m: Main, h: &mut EngineHandle) {
        if m != Main::Instrument {
            self.release_pads(h);
        }
        if m == Main::File {
            self.refresh_files();
            self.ui.file_note.clear();
        }
        // the player may have copied WAV files into the folder: the sounds that are new are put in the instruments that play
        let news = if matches!(m, Main::Plugin | Main::Sampling) && self.ui.main != m { self.rescan_samples(h) } else { 0 };
        let heard = |n: usize| if n == 0 { String::new() } else { format!("loaded {n} {} from the folder", if n == 1 { "sound" } else { "sounds" }) };
        if m == Main::Settings {
            // the pages that show devices look at them when settings opens
            self.ui.settings.note.clear();
            self.sync_settings_view();
            if matches!(self.ui.settings.page, 1 | 2) {
                self.requests.push(Request::ListDevices);
            }
        }
        if m == Main::Plugin {
            // it opens on the bank where the instrument of the track is
            self.ui.confirm = None;
            self.look_at_instruments();
            self.ui.plug_bank = self.instrument_name(h).is_some_and(|n| self.installed.iter().any(|i| i.1 == n)) as usize;
            self.refresh_plugs(h);
            self.ui.plug_note = heard(news);
        }
        if self.ui.main == Main::Sampling && m != Main::Sampling {
            // leaving: whatever was recording or playing stops (the take stays for when it comes back)
            h.send(EngineCommand::Record(None));
            h.send(EngineCommand::Preview(None));
        }
        if m == Main::Pattern {
            self.ui.pattern_note.clear();
            self.pattern_held = None;
        }
        if m == Main::Arranger {
            self.arranger_held = None;
        }
        if m == Main::Scene {
            self.ui.scene_note.clear();
        }
        if m == Main::Arranger {
            self.ui.arr_note.clear();
        }
        if m == Main::Browser {
            self.refresh_browser(h);
            self.ui.browse_note.clear();
            self.ui.browse_last = None;
        }
        if m == Main::Sampling {
            self.refresh_samples();
            self.ui.smp.note = heard(news);
        }
        self.ui.main = m;
        // the focus starts on something sensible: where you were, or the first place
        self.ui.grabbed = false;
        self.ui.focus = match m {
            Main::File => NavKind::Cell(self.ui.file_last.unwrap_or(0) as u8),
            Main::Plugin => NavKind::Cell(self.ui.plug_current.unwrap_or(0) as u8),
            Main::Pattern => NavKind::Cell(h.project.current[self.ui.track]),
            Main::Scene => NavKind::Cell(self.ui.scene_last.unwrap_or(0) as u8),
            Main::Arranger => NavKind::Cell(0),
            // composing: on the track you are working on
            Main::Instrument => NavKind::Track(self.ui.track as u8),
            Main::Settings => NavKind::Pick(0),
            _ => NavKind::Cell(0),
        };
        self.ui.inspect_step = None;
        self.inspector_pad = None;
    }

    /// Move to the next (`d > 0`) or previous theme, wrapping. The theme
    /// applies at once; `theme_changed` tells the app to save it.
    fn step_theme(&mut self, d: i32) {
        let all = ThemeId::ALL;
        let now = all.iter().position(|t| *t == theme_id()).unwrap_or(0) as i32;
        let next = all[(now + d).rem_euclid(all.len() as i32) as usize];
        if next != theme_id() {
            set_theme(next);
            self.theme_changed = true;
            self.settings_changed = true;
        }
    }

    /// Open a page of settings (0 theme, 1 audio, 2 midi, 3 light). The pages that show devices ask for the lists.
    fn set_settings_page(&mut self, page: u8) {
        self.ui.settings.page = page.min(3);
        self.ui.settings.note.clear();
        self.ui.grabbed = false;
        self.ui.focus = NavKind::Pick(0);
        self.sync_settings_view();
        if matches!(page, 1 | 2) {
            self.requests.push(Request::ListDevices);
        }
    }

    /// The choices that are kept, as the pages show them: the entry of each list that is chosen (0 is automatic), the block, the steps of
    /// the light.
    fn sync_settings_view(&mut self) {
        let (s, v) = (&self.settings, &mut self.ui.settings);
        let at = |list: &[String], want: &Option<String>| want.as_ref().and_then(|w| list.iter().position(|n| n.contains(w.as_str()))).map_or(0, |i| i + 1);
        v.out_sel = at(&v.outs, &s.audio_out);
        v.in_sel = at(&v.ins, &s.audio_in);
        v.port_sel = at(&v.ports, &s.midi_out);
        v.midi_in_sel = at(&v.midi_ins, &s.midi_in);
        v.midi_by_channel = s.midi_by_channel;
        v.buffer = s.buffer.unwrap_or(128);
        v.screen = s.screen;
        v.pads = s.pads;
        v.midi_clock = s.midi_clock;
        v.midi_clock_in = s.midi_clock_in;
        v.learned = s.midi_map.len();
    }

    /// What the hardware answered: the lists and what is open.
    pub fn devices_listed(&mut self, d: DeviceList) {
        let v = &mut self.ui.settings;
        (v.outs, v.ins, v.ports, v.midi_ins) = (d.outs, d.ins, d.ports, d.midi_ins);
        (v.out_now, v.in_now, v.port_now, v.midi_in_now, v.stream_now) = (d.out_now, d.in_now, d.port_now, d.midi_in_now, d.stream_now);
        if !d.supply.is_empty() {
            v.supply = d.supply;
        }
        if let Some(note) = d.note {
            v.note = note;
        }
        self.sync_settings_view();
    }

    /// Push on a choice of the open page of settings: use that device, that block, that step of the light, or do what the button says.
    fn settings_pick(&mut self, n: usize, h: &mut EngineHandle) {
        use crate::settings::BUFFERS;
        let name = |list: &[String], row: usize| (row > 0).then(|| list.get(row - 1).cloned()).flatten();
        match (self.ui.settings.page, n) {
            (1, 0..=7) => {
                self.settings.audio_out = name(&self.ui.settings.outs, n);
                self.requests.push(Request::AudioOut(self.settings.audio_out.clone()));
                self.ui.settings.note = "opening it…".into();
            }
            (1, 8..=11) => {
                self.settings.audio_in = name(&self.ui.settings.ins, n - 8);
                self.requests.push(Request::AudioIn(self.settings.audio_in.clone()));
                self.ui.settings.note = "it opens when SAMPLING needs it".into();
            }
            (1, 16..=18) => {
                let b = BUFFERS[n - 16];
                self.settings.buffer = Some(b);
                self.requests.push(Request::Buffer(b));
                self.ui.settings.note = "reopening the audio…".into();
            }
            (2, 0..=7) => {
                self.settings.midi_out = name(&self.ui.settings.ports, n);
                self.requests.push(Request::MidiPort(self.settings.midi_out.clone()));
                self.ui.settings.note = "opening it…".into();
            }
            (2, 8..=11) => {
                self.settings.midi_in = name(&self.ui.settings.midi_ins, n - 8);
                self.requests.push(Request::MidiIn(self.settings.midi_in.clone()));
                self.ui.settings.note = "opening it…".into();
            }
            (2, 12) => self.requests.push(Request::MidiTest),
            (2, 13) => self.requests.push(Request::MidiPanic),
            (2, 16) => {
                self.settings.midi_clock_in = !self.settings.midi_clock_in;
                self.clock = Default::default();
                self.ui.settings.note = if self.settings.midi_clock_in { "the tempo, start and stop come from the input" } else { "the tempo is its own" }.into();
            }
            (2, 17) => {
                // learn: a knob of the right screen, then a control; again, to give up
                self.learn_param = None;
                self.ui.settings.learn = if self.ui.settings.learn == 0 { 1 } else { 0 };
                self.ui.settings.note = if self.ui.settings.learn == 1 { "turn a knob of the right screen of an instrument".into() } else { String::new() };
            }
            (2, 18) => {
                let n = self.settings.midi_map.len();
                self.settings.midi_map.clear();
                self.ui.settings.note = format!("forgot {n} control{}", if n == 1 { "" } else { "s" });
            }
            (2, 15) => {
                self.settings.midi_by_channel = !self.settings.midi_by_channel;
                self.ui.settings.note = if self.settings.midi_by_channel { "channels 1 to 8 play A to H" } else { "notes play the selected track" }.into();
            }
            (2, 14) => {
                self.settings.midi_clock = !self.settings.midi_clock;
                h.send(EngineCommand::MidiClock(self.settings.midi_clock));
                self.ui.settings.note = if self.settings.midi_clock { "the clock goes out on the port" } else { "no clock on the port" }.into();
            }
            (3, 0..=3) => self.settings.screen = n as u8 + 1,
            (3, 4..=6) => self.settings.pads = n as u8 - 3,
            _ => return,
        }
        if !matches!((self.ui.settings.page, n), (2, 12 | 13 | 17)) {
            self.settings_changed = true;
        }
        self.sync_settings_view();
    }

    fn step_pad(&mut self, pad: u8, ev: PadEvent, h: &mut EngineHandle, now: u64) {
        let p = pad as usize;
        let track = self.ui.track as u8;
        let step = Self::pad_to_step(pad);
        match ev {
            PadEvent::Press | PadEvent::Strike(_) => {
                if self.pad_down_at[p].is_none() {
                    self.pad_down_at[p] = Some(now);
                    self.last_step[track as usize] = step;
                    // SELECT + a step only chooses it (EVENTS opens it): the press is forgotten, so letting go changes nothing
                    if self.held.select {
                        self.pad_down_at[p] = None;
                        return;
                    }
                    // DUPLICATE + a step, then another: the first step over the second
                    if self.held.duplicate {
                        self.pad_down_at[p] = None;
                        match self.dup_src {
                            Some(Dup::Step(t, s)) if (t, s) != (track, step) => {
                                let value = h.project.tracks[t as usize].steps[s as usize];
                                h.seq(Command::SetStep { track, step, value });
                            }
                            _ => self.dup_src = Some(Dup::Step(track, step)),
                        }
                        return;
                    }
                    if self.held.erase {
                        h.seq(Command::SetStep {
                            track,
                            step,
                            value: Step::default(),
                        });
                    }
                }
            }
            PadEvent::Release => {
                let was_down = self.pad_down_at[p].take().is_some();
                if self.inspector_pad == Some(pad) {
                    self.inspector_pad = None;
                    self.ui.inspect_step = None;
                } else if was_down && !self.held.erase && self.inspector_pad.is_none() {
                    // (if the audio thread holds the instrument at this instant, the sound known from the last frame)
                    match self.try_paint_note(h).unwrap_or(self.last_paint) {
                        // A kit (drums): the pads are the steps of the lane chosen on the right.
                        // A tap puts that sound on the step, or takes it off, leaving the other lanes.
                        Some(n) => {
                            let lane = (n - octachrome_seq::step::KIT_BASE_NOTE) % 8;
                            if !h.project.tracks[self.ui.track].kit {
                                h.seq(Command::SetKit { track, kit: true });
                            }
                            h.seq(Command::ToggleLane { track, step, lane });
                            let s = h.project.tracks[self.ui.track].steps[step as usize];
                            if s.lanes & (1 << lane) != 0 {
                                self.audition(h, n, s.velocity as f32 / 127.0);
                            }
                        }
                        None => {
                            h.seq(Command::ToggleStep { track, step });
                        }
                    }
                }
            }
            PadEvent::Pressure(_) => {}
        }
    }

    fn brain_pad(&mut self, pad: u8, ev: PadEvent, h: &mut EngineHandle) {
        let b = h.project.brain;
        let (degree, kind) = match pad {
            0..=6 => (pad, ChordKind::Triad),
            7 => (0, ChordKind::Sus4),
            8..=14 => (pad - 8, ChordKind::Seventh),
            _ => (4, ChordKind::Sus2),
        };
        let chord = Chord::diatonic(b.key, b.scale, degree, kind);
        match ev {
            PadEvent::Press | PadEvent::Strike(_) => {
                if self.ui.live_chord_pad != Some(pad) {
                    // REC armed and playing: the chord is written into the slot of the progression that is sounding (its length stays)
                    if self.ui.rec && h.status.playing.load(std::sync::atomic::Ordering::Relaxed) {
                        let index = h.status.chord_slot.load(std::sync::atomic::Ordering::Relaxed);
                        if let Some(old) = h.project.brain.progression.get(index as usize) {
                            h.seq(Command::SetProgressionSlot { index, slot: octachrome_seq::ChordSlot { degree, kind, length: old.length } });
                        }
                    }
                    self.release_chord(h);
                    self.ui.live_chord_pad = Some(pad);
                    h.seq(Command::SetLiveChord(Some(chord)));
                    // The chord itself sounds on the selected track's instrument, as long as the pad is
                    // held (a drum kit has no chords: its sounds are not notes).
                    if self.ui.lane.is_none() {
                        let velocity = self.pad_velocity(if let PadEvent::Strike(v) = ev { v } else { 0.8 });
                        let track = self.ui.track as u8;
                        self.chord_notes = chord_notes(chord);
                        for &note in &self.chord_notes {
                            h.send(EngineCommand::LiveNote { track, note, velocity, on: true });
                        }
                    }
                }
            }
            PadEvent::Release if self.ui.live_chord_pad == Some(pad) => {
                self.ui.live_chord_pad = None;
                h.seq(Command::SetLiveChord(None));
                self.release_chord(h);
            }
            _ => {}
        }
    }

    /// Let go of the notes of the chord that is sounding.
    fn release_chord(&mut self, h: &mut EngineHandle) {
        let track = self.ui.track as u8;
        for note in self.chord_notes.drain(..) {
            h.send(EngineCommand::LiveNote { track, note, velocity: 0.0, on: false });
        }
    }

    fn punch_pad(&mut self, pad: u8, ev: PadEvent, h: &mut EngineHandle) {
        let slot = pad as usize;
        if self.ui.punch_choose {
            // choosing: a press gives the pad the next effect (SHIFT: the one before), swapping with the pad that had it, so the sixteen stay
            if matches!(ev, PadEvent::Press | PadEvent::Strike(_)) && self.ui.punch.is_none() {
                let mut perm = self.ui.punch_perm.unwrap_or(std::array::from_fn(|i| i as u8));
                let to = if self.held.shift { (perm[slot] + 15) % 16 } else { (perm[slot] + 1) % 16 };
                let other = perm.iter().position(|&e| e == to).unwrap_or(slot);
                perm.swap(slot, other);
                self.ui.punch_perm = Some(perm);
                // a short sound of the new effect would need the strip; the name on the pad is the answer
            }
            return;
        }
        let fx = PUNCH_SLOTS[self.ui.punch_effect(slot)].0;
        match ev {
            PadEvent::Press => {
                if self.ui.punch.map(|(s, _)| s) != Some(slot) {
                    self.punch_base = 0.5;
                    self.ui.punch = Some((slot, 0.5));
                    h.send(EngineCommand::Punch(Some(fx), 0.5));
                }
            }
            PadEvent::Strike(v) => {
                self.punch_base = v;
                self.ui.punch = Some((slot, v));
                h.send(EngineCommand::Punch(Some(fx), v));
            }
            PadEvent::Pressure(p) => {
                if self.ui.punch.map(|(s, _)| s) == Some(slot) {
                    let v = (self.punch_base * 0.5).max(p);
                    self.ui.punch = Some((slot, v));
                    h.send(EngineCommand::PunchIntensity(v));
                }
            }
            PadEvent::Release => {
                if self.ui.punch.map(|(s, _)| s) == Some(slot) {
                    self.ui.punch = None;
                    h.send(EngineCommand::Punch(None, 0.0));
                }
            }
        }
    }

    /// Turn a knob that moves a 0..=255 value: whole steps, with the remainder kept for the next turn.
    fn nudge_u8(&mut self, k: usize, cur: u8, delta: i32) -> u8 {
        self.knob_frac[k] += delta as f32 * 255.0 / SWEEP;
        let whole = self.knob_frac[k].trunc();
        self.knob_frac[k] -= whole;
        (cur as f32 + whole).clamp(0.0, 255.0) as u8
    }

    /// The knobs a new effect starts from (knob positions that sound right at once).
    fn fx_defaults(kind: FxKind) -> TrackFx {
        let (a, b, c) = match kind {
            FxKind::Off => (128, 110, 90),
            FxKind::Delay => (178, 110, 100),
            FxKind::Reverb => (150, 150, 90),
            FxKind::Chorus => (70, 140, 128),
            FxKind::Filter => (80, 60, 255),
            FxKind::Drive => (100, 170, 200),
            FxKind::Crush => (110, 90, 200),
            FxKind::Phaser => (60, 170, 150),
        };
        TrackFx { kind, a, b, c }
    }

    /// Button 7, knobs 5–8: the effect of the track.
    fn fx_knob(&mut self, k: usize, delta: i32, h: &mut EngineHandle) {
        let track = self.ui.track as u8;
        let mut fx = h.project.tracks[self.ui.track].fx;
        if k == 4 {
            let n = self.detents(k, delta);
            if n == 0 {
                return;
            }
            let i = FxKind::ALL.iter().position(|x| *x == fx.kind).unwrap_or(0) as i32;
            let kind = FxKind::ALL[(i + n).clamp(0, FxKind::ALL.len() as i32 - 1) as usize];
            if kind != fx.kind {
                fx = Self::fx_defaults(kind);
            }
        } else if fx.kind == FxKind::Off {
            return;
        } else {
            match k {
                5 => fx.a = self.nudge_u8(k, fx.a, delta),
                6 => fx.b = self.nudge_u8(k, fx.b, delta),
                _ => fx.c = self.nudge_u8(k, fx.c, delta),
            }
        }
        h.seq(Command::SetFx { track, fx });
    }

    /// Button 8, knobs 5–8: the LFO of the track.
    fn lfo_knob(&mut self, k: usize, delta: i32, h: &mut EngineHandle) {
        let track = self.ui.track as u8;
        let two = self.ui.lfo_two;
        let mut lfo = if two { h.project.tracks[self.ui.track].lfo2 } else { h.project.tracks[self.ui.track].lfo };
        match k {
            4 => {
                let n = self.detents(k, delta);
                let i = LfoShape::ALL.iter().position(|x| *x == lfo.shape).unwrap_or(0) as i32;
                lfo.shape = LfoShape::ALL[(i + n).clamp(0, LfoShape::ALL.len() as i32 - 1) as usize];
            }
            // the rate: free in hertz, or a length that follows the tempo; SHIFT turns it between the two (and through the lengths)
            5 if lfo.sync > 0 || self.held.shift => {
                let n = self.detents(k, delta);
                lfo.sync = (lfo.sync as i32 + n).clamp(0, octachrome_seq::LFO_SYNC.len() as i32) as u8;
            }
            5 => lfo.rate = self.nudge_u8(k, lfo.rate, delta),
            6 => lfo.depth = self.nudge_u8(k, lfo.depth, delta),
            _ => {
                let n = self.detents(k, delta);
                lfo.target = (lfo.target as i32 + n).clamp(0, LFO_TARGETS as i32 - 1) as u8;
            }
        }
        h.seq(if two { Command::SetLfo2 { track, lfo } } else { Command::SetLfo { track, lfo } });
    }

    /// Buttons 3 and 4, knobs 1–4: the players, or the bar.
    fn page_knob(&mut self, k: usize, delta: i32, h: &mut EngineHandle) {
        let track = self.ui.track as u8;
        let t = h.project.tracks[self.ui.track];
        let n = self.detents(k, delta);
        if n == 0 {
            return;
        }
        match self.ui.left_page {
            // a drum kit has no chords: its players are a roll (the arpeggio's four ways, as the swell of the hits) and how many hits
            LeftPage::Players if t.kit => {
                let mut pl = t.players;
                let rolls = [PlayMode::Off, PlayMode::Up, PlayMode::Down, PlayMode::UpDown, PlayMode::Random];
                match k {
                    0 => {
                        let i = rolls.iter().position(|x| *x == pl.mode).unwrap_or(0) as i32;
                        let was = pl.mode;
                        pl.mode = rolls[(i + n).clamp(0, rolls.len() as i32 - 1) as usize];
                        if pl.mode.is_arp() && !was.is_arp() {
                            pl.speed = 2;
                        }
                    }
                    2 => pl.speed = (pl.speed as i32 + n).clamp(0, 4) as u8,
                    _ => return,
                }
                h.seq(Command::SetPlayers { track, players: pl });
            }
            LeftPage::Players => {
                let mut pl = t.players;
                match k {
                    0 => {
                        let i = PlayMode::ALL.iter().position(|x| *x == pl.mode).unwrap_or(0) as i32;
                        let was = pl.mode;
                        pl.mode = PlayMode::ALL[(i + n).clamp(0, PlayMode::ALL.len() as i32 - 1) as usize];
                        // a chord starts all together; an arpeggio starts at four notes a step
                        if pl.mode == PlayMode::Chord && was != PlayMode::Chord {
                            pl.speed = 0;
                        } else if pl.mode.is_arp() && !was.is_arp() {
                            pl.speed = 2;
                        }
                    }
                    1 => {
                        let i = ChordType::ALL.iter().position(|x| *x == pl.chord).unwrap_or(0) as i32;
                        pl.chord = ChordType::ALL[(i + n).clamp(0, ChordType::ALL.len() as i32 - 1) as usize];
                    }
                    2 => pl.speed = (pl.speed as i32 + n).clamp(0, 4) as u8,
                    _ => pl.octaves = (pl.octaves as i32 + n).clamp(1, 3) as u8,
                }
                h.seq(Command::SetPlayers { track, players: pl });
            }
            LeftPage::Bar => match k {
                0 => {
                    h.seq(Command::SetLength { track, length: (t.length as i32 + n).clamp(1, 16) as u8 });
                }
                1 => {
                    let i = Division::ALL.iter().position(|d| *d == t.division).unwrap_or(2) as i32;
                    let division = Division::ALL[(i + n).clamp(0, Division::ALL.len() as i32 - 1) as usize];
                    h.seq(Command::SetDivision { track, division });
                }
                2 => {
                    h.seq(Command::ShiftTrack { track, by: n.clamp(-8, 8) as i8 });
                }
                _ => self.ui.quantize = (self.ui.quantize as i32 + n).clamp(0, 2) as usize,
            },
            _ => {}
        }
    }

    /// Turn raw knob delta into whole detents, keeping the remainder.
    /// The mix: while VOLUME is held, knob `k` is the level of track `k` (A to H), or with SHIFT its pan. A turn of one detent is
    /// four steps of 127 (a pan of one detent is the same, so the centre is reached in sixteen).
    fn mixer_knob(&mut self, k: usize, delta: i32, h: &mut EngineHandle) {
        let n = self.detents(k, delta);
        if n == 0 || k >= TRACKS {
            return;
        }
        let t = h.project.tracks[k];
        if self.held.shift {
            let pan = (t.pan as i32 + n * 4).clamp(0, 127) as u8;
            h.seq(Command::SetPan { track: k as u8, pan });
        } else {
            let level = (t.level as i32 + n * 4).clamp(0, 127) as u8;
            h.seq(Command::SetLevel { track: k as u8, level });
        }
    }

    /// The knobs in MIXER: the four under the left screen are the levels of the four channels that are shown (with SHIFT their pans),
    /// the four under the right screen are the values of the compressor's page.
    fn mixer_page_knob(&mut self, k: usize, delta: i32, h: &mut EngineHandle) {
        if k < 4 {
            let track = self.ui.mixer.group as usize * 4 + k;
            // SHIFT is always the pan; otherwise the level, or the send that is lit
            if self.ui.mixer.send > 0 && !self.held.shift {
                let n = self.detents(k, delta);
                if n != 0 {
                    let t = h.project.tracks[track];
                    let bus = self.ui.mixer.send - 1;
                    let now = if bus == 0 { t.send_a } else { t.send_b };
                    h.seq(Command::SetSend { track: track as u8, bus, value: (now as i32 + n * 4).clamp(0, 127) as u8 });
                }
            } else {
                self.mixer_knob(track, delta, h);
            }
        } else if let Some(i) = octachrome_ui::mixer_sends_index(self.ui.mixer.page, k) {
            self.sends_accum[i] += delta as f32 / SWEEP * 255.0;
            let whole = self.sends_accum[i].trunc();
            self.sends_accum[i] -= whole;
            if whole != 0.0 {
                let v = (h.project.sends.get(i) as f32 + whole).clamp(0.0, 255.0) as u8;
                h.seq(Command::SetMasterSends { index: i as u8, value: v });
            }
        } else if let Some(i) = octachrome_ui::mixer_eq_index(self.ui.mixer.page, k) {
            // the same for the EQ: a sweep of the knob is the whole range of 255
            self.eq_accum[i] += delta as f32 / SWEEP * 255.0;
            let whole = self.eq_accum[i].trunc();
            self.eq_accum[i] -= whole;
            if whole != 0.0 {
                let v = (h.project.eq.get(i) as f32 + whole).clamp(0.0, 255.0) as u8;
                h.seq(Command::SetMasterEq { index: i as u8, value: v });
            }
        } else if let Some(i) = octachrome_ui::mixer_comp_index(self.ui.mixer.page, k) {
            // a sweep of the knob (800) is the whole range of 255
            let d = delta as f32 / SWEEP * 255.0;
            self.comp_accum[i] += d;
            let whole = self.comp_accum[i].trunc();
            self.comp_accum[i] -= whole;
            if whole != 0.0 {
                let v = (h.project.comp.get(i) as f32 + whole).clamp(0.0, 255.0) as u8;
                h.seq(Command::SetMasterComp { index: i as u8, value: v });
            }
        }
    }

    /// SELECT held and a pad of FILE or BROWSER: name that place. Only the player's own places that have something in them can be named.
    fn begin_naming(&mut self, slot: usize, path: Option<std::path::PathBuf>, what: &str, from: Main, h: &mut EngineHandle) {
        let say = |s: &mut Self, text: String| {
            match from {
                Main::File => s.ui.file_note = text,
                Main::Sampling => s.ui.smp.note = text,
                _ => s.ui.browse_note = text,
            }
        };
        if slot < if what == "project" { crate::factory::COUNT } else { 8 } {
            return say(self, format!("the {what}s that come with it keep their names"));
        }
        let Some(path) = path.filter(|p| p.is_file()) else {
            return say(self, format!("nothing there to name: save a {what} first"));
        };
        let current = crate::projectfile::read_name(&path).unwrap_or_default();
        self.ui.naming = octachrome_ui::NameView::new(format!("{what} user {}", slot + 1 - if what == "project" { crate::factory::COUNT } else { 8 }), &current);
        self.name_target = Some((path, from));
        self.set_main(Main::Name, h);
    }

    /// A message from the MIDI input. Notes play the selected track, or the track of their channel (1 to 8 are A to H) when the player chose
    /// that; they are written by REC like the pads' (on the selected track). Three controllers mix the track they are sent to: 7 is its
    /// level, 10 its pan and 91 its send to the reverb. 120 and 123 let go of every note that is held.
    pub fn midi_in(&mut self, msg: &[u8], h: &mut EngineHandle) {
        self.midi_in_at(msg, self.now * 1000, h);
    }

    /// A message that came in at `at_us` (microseconds from any fixed moment: what the clock measures is the time between them).
    pub fn midi_in_at(&mut self, msg: &[u8], at_us: u64, h: &mut EngineHandle) {
        let Some(&status) = msg.first() else { return };
        if matches!(status, 0xF2 | 0xF8 | 0xFA | 0xFB | 0xFC) {
            return self.clock_in(msg, at_us, h);
        }
        let (kind, channel) = (status & 0xF0, status & 0x0F);
        let target = if self.settings.midi_by_channel {
            if channel as usize >= TRACKS {
                return;
            }
            channel as usize
        } else {
            self.ui.track
        };
        let data = |i: usize| msg.get(i).copied().unwrap_or(0) & 0x7F;
        match kind {
            0x90 if data(2) > 0 => {
                let (note, velocity) = (data(1), self.pad_velocity(data(2) as f32 / 127.0));
                // a note that is already down is let go before it sounds again
                if let Some(old) = self.midi_held.insert((channel, note), target as u8) {
                    h.send(EngineCommand::LiveNote { track: old, note, velocity: 0.0, on: false });
                }
                h.send(EngineCommand::LiveNote { track: target as u8, note, velocity, on: true });
                if target == self.ui.track {
                    self.record(h, note, velocity);
                }
            }
            0x80 | 0x90 => {
                let note = data(1);
                if let Some(track) = self.midi_held.remove(&(channel, note)) {
                    h.send(EngineCommand::LiveNote { track, note, velocity: 0.0, on: false });
                }
            }
            // a program change picks the instrument of that place of PLUG-IN for the track (0..=15 the ones that come with it, 16..=31 the installed ones); a place
            // with nothing in it, or the instrument that is already there, changes nothing
            0xC0 => {
                if self.put_instrument(target, data(1) as usize, h).is_ok() && target == self.ui.track {
                    self.refresh_plugs(h);
                }
            }
            // the pitch wheel: 14 bits, the middle (8192) is no bend, and the ends are two semitones
            0xE0 => {
                let raw = data(1) as i32 | (data(2) as i32) << 7;
                let semitones = (raw - 8192) as f32 / 8192.0 * 2.0;
                h.send(EngineCommand::PitchBend { track: target as u8, semitones });
            }
            0xB0 if self.learned_control(data(1), data(2), target, h) => {}
            0xB0 => match data(1) {
                7 => {
                    h.seq(Command::SetLevel { track: target as u8, level: data(2) });
                }
                10 => {
                    h.seq(Command::SetPan { track: target as u8, pan: data(2) });
                }
                91 => {
                    h.seq(Command::SetSend { track: target as u8, bus: 1, value: data(2) });
                }
                120 | 123 => {
                    for ((_, note), track) in self.midi_held.drain() {
                        h.send(EngineCommand::LiveNote { track, note, velocity: 0.0, on: false });
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }

    /// `learn`, waiting for a knob: the right screen of the instrument has two pages of four parameters; the knob that turned is the one
    /// the next control will turn.
    fn learn_knob(&mut self, k: usize) {
        if k < 4 {
            self.ui.settings.note = "turn a knob under the right screen".into();
            return;
        }
        let page = octachrome_ui::right_page(&self.ui);
        if page > 1 {
            self.ui.settings.note = "that page of the instrument has no parameters: use the first or the second".into();
            return;
        }
        self.learn_param = Some((page * 4 + (k - 4)) as u8);
        self.ui.settings.learn = 2;
        self.ui.settings.note = format!("page {} knob {}: now move a control", page + 1, k - 3);
    }

    /// A controller that comes in: the one `learn` is waiting for, or one that was learned and turns its parameter.
    fn learned_control(&mut self, cc: u8, value: u8, target: usize, h: &mut EngineHandle) -> bool {
        if self.ui.settings.learn == 2 && !matches!(cc, 120..=127) {
            let Some(param) = self.learn_param.take() else { return true };
            self.settings.midi_map.retain(|&(c, _)| c != cc);
            self.settings.midi_map.push((cc, param));
            self.settings_changed = true;
            self.ui.settings.learn = 0;
            self.ui.settings.note = format!("control {cc} turns page {} knob {}", param / 4 + 1, param % 4 + 1);
            self.sync_settings_view();
            return true;
        }
        if let Some(&(_, param)) = self.settings.midi_map.iter().find(|&&(c, _)| c == cc) {
            h.send(EngineCommand::SetParam { track: target as u8, index: param, value: value as f32 / 127.0 });
            return true;
        }
        false
    }

    /// MIDI clock in: pulses, start, continue, stop and the song position pointer, when the clock in is on.
    fn clock_in(&mut self, msg: &[u8], at_us: u64, h: &mut EngineHandle) {
        if !self.settings.midi_clock_in {
            return;
        }
        match msg[0] {
            0xF8 => {
                let measured = self.clock.pulse(at_us);
                let running = self.clock.running && h.is_playing();
                let expected = running.then(|| self.clock.expected_tick());
                // the tempo is looked at every sixteenth (6 pulses), so the commands that go to the sequencer are few
                let Some(measured) = measured else { return };
                let due = expected.is_none_or(|e| (e / crate::clockin::TICKS_PER_PULSE).is_multiple_of(6));
                if !due {
                    return;
                }
                let want = match expected {
                    Some(e) => {
                        let at = h.status.tick.load(std::sync::atomic::Ordering::Relaxed) as u64;
                        // far off (a start that came while it was somewhere else, a tempo that jumped): go to where the clock says
                        if (e as i64 - at as i64).abs() > crate::clockin::JUMP_TICKS {
                            h.send(EngineCommand::PlayFrom(e));
                        }
                        crate::clockin::ClockFollower::tempo(measured, e, at)
                    }
                    None => measured,
                };
                let want = (want * 10.0).round() / 10.0;
                if (want - h.project.bpm).abs() >= 0.1 {
                    h.seq(Command::SetBpm(want));
                }
            }
            0xFA => {
                self.clock.start(0);
                h.send(EngineCommand::Play);
            }
            0xFB => {
                let from = self.clock.position;
                self.clock.start(from);
                h.send(if from == 0 { EngineCommand::Play } else { EngineCommand::PlayFrom(from) });
            }
            0xFC => {
                self.clock.stop();
                h.send(EngineCommand::Stop);
            }
            0xF2 if msg.len() == 3 => self.clock.set_position((msg[1] & 0x7F) as u16 | ((msg[2] & 0x7F) as u16) << 7),
            _ => {}
        }
    }

    /// The 4D encoder in NAME: the letter under the cursor (SHIFT: ten at a time).
    fn name_turn(&mut self, delta: i32) {
        self.ui.naming.turn(delta * if self.held.shift { 10 } else { 1 });
    }

    /// The pads in NAME: the twelve of the top three rows are the places of the name; the last four are `clear`, `delete`, `insert` and
    /// `save`.
    fn name_pad(&mut self, pad: u8, ev: PadEvent, h: &mut EngineHandle) {
        if !matches!(ev, PadEvent::Press | PadEvent::Strike(_)) || self.pad_down_at[pad as usize].is_some() {
            if ev == PadEvent::Release {
                self.pad_down_at[pad as usize] = None;
            }
            return;
        }
        self.pad_down_at[pad as usize] = Some(0);
        match Self::pad_to_step(pad) as usize {
            c @ 0..=11 => self.ui.naming.cursor = c,
            12 => self.ui.naming.clear(),
            13 => self.ui.naming.delete(),
            14 => self.ui.naming.insert(),
            _ => self.finish_naming(h),
        }
    }

    /// Save the name next to its file (a name with nothing in it takes the name away, and the place is `user N` again) and go back.
    fn finish_naming(&mut self, h: &mut EngineHandle) {
        let Some((path, from)) = self.name_target.take() else {
            return self.set_main(Main::Instrument, h);
        };
        let text = self.ui.naming.text();
        let what = if text.is_empty() {
            let _ = std::fs::remove_file(crate::projectfile::name_path(&path));
            "the name is taken away".to_string()
        } else {
            crate::projectfile::write_name(&path, &text);
            format!("named {text}")
        };
        self.set_main(from, h);
        match from {
            Main::File => {
                self.refresh_files();
                self.ui.file_note = what;
            }
            Main::Sampling => {
                self.refresh_samples();
                self.ui.smp.note = what;
            }
            _ => {
                self.refresh_browser(h);
                self.ui.browse_note = what;
            }
        }
    }

    fn detents(&mut self, k: usize, delta: i32) -> i32 {
        self.knob_accum[k] += delta;
        let n = self.knob_accum[k] / DETENT;
        self.knob_accum[k] -= n * DETENT;
        n
    }

    fn knob(&mut self, k: usize, delta: i32, h: &mut EngineHandle, now_ms: u64) {
        if k >= 4 {
            match octachrome_ui::right_page(&self.ui) {
                2 => self.fx_knob(k, delta, h),
                3 => self.lfo_knob(k, delta, h),
                page => {
                    let index = page * 4 + (k - 4);
                    h.nudge_param(self.ui.track, index, delta as f32 / SWEEP);
                    if (self.held.auto || self.ui.auto || self.ui.rec) && h.status.playing.load(Relaxed) {
                        self.record_auto(h, index);
                    }
                }
            }
            // Hear what the knob did, once, when it has been still for a moment (see `tick`).
            self.last_knob_ms = Some(now_ms);
            self.audition_due = Some(now_ms + AUDITION_PAUSE_MS);
            return;
        }
        let track = self.ui.track as u8;
        let t = h.project.tracks[self.ui.track];
        if self.ui.mode == Mode::Step {
            if let Some(step) = self.ui.inspect_step {
                let s = t.steps[step as usize];
                let n = self.detents(k, delta);
                if n == 0 {
                    return;
                }
                match k {
                    // a drum kit has no note on its steps (the sound is a lane): this knob does nothing
                    0 if t.kit => false,
                    0 => {
                        let note = (s.note as i32 + n).clamp(0, 127) as u8;
                        h.seq(Command::SetStepNote { track, step, note });
                        // Hear the note (on a drum track, the sound) as it changes.
                        self.audition(h, note, s.velocity as f32 / 127.0);
                        true
                    }
                    1 => h.seq(Command::SetStepVelocity {
                        track,
                        step,
                        velocity: (s.velocity as i32 + n * 4).clamp(1, 127) as u8,
                    }),
                    2 => h.seq(Command::SetStepGate {
                        track,
                        step,
                        gate: (s.gate as i32 + n * 5).clamp(1, 100) as u8,
                    }),
                    _ => {
                        let cur = s
                            .components
                            .as_slice()
                            .get(self.ui.comp_cursor)
                            .copied()
                            .unwrap_or(StepComponent::None);
                        let i = COMPONENT_PRESETS
                            .iter()
                            .position(|c| *c == cur)
                            .unwrap_or(0) as i32;
                        let next = COMPONENT_PRESETS
                            [(i + n).rem_euclid(COMPONENT_PRESETS.len() as i32) as usize];
                        let index = self.ui.comp_cursor as u8;
                        if self.ui.comp_cursor < s.components.len() {
                            if next == StepComponent::None {
                                h.seq(Command::RemoveComponent { track, step, index })
                            } else {
                                h.seq(Command::SetComponent {
                                    track,
                                    step,
                                    index,
                                    component: next,
                                })
                            }
                        } else if next != StepComponent::None {
                            h.seq(Command::AddComponent {
                                track,
                                step,
                                component: next,
                            })
                        } else {
                            true
                        }
                    }
                };
                return;
            }
        }
        if self.ui.mode == Mode::Step && self.ui.left_page != LeftPage::Steps {
            return self.page_knob(k, delta, h);
        }
        match (self.ui.mode, k) {
            (Mode::Brain, 0) => {
                let n = self.detents(k, delta);
                if n != 0 {
                    h.seq(Command::SetKey(
                        (h.project.brain.key as i32 + n).rem_euclid(12) as u8,
                    ));
                }
            }
            (Mode::Brain, 1) => {
                let n = self.detents(k, delta);
                if n != 0 {
                    let i = Scale::ALL
                        .iter()
                        .position(|s| *s == h.project.brain.scale)
                        .unwrap_or(0) as i32;
                    h.seq(Command::SetScale(
                        Scale::ALL[(i + n).rem_euclid(Scale::ALL.len() as i32) as usize],
                    ));
                }
            }
            (Mode::Brain, 2) => {
                let n = self.detents(k, delta);
                if n != 0 {
                    let modes = [BrainMode::Transpose, BrainMode::Chord, BrainMode::Scale];
                    let i = modes
                        .iter()
                        .position(|m| *m == h.project.brain.mode)
                        .unwrap_or(1) as i32;
                    h.seq(Command::SetBrainMode(modes[(i + n).rem_euclid(3) as usize]));
                }
            }
            (Mode::Brain, 3) => {
                let n = self.detents(k, delta);
                if n != 0 {
                    h.seq(Command::SetProgressionLength(
                        (h.project.brain.len as i32 + n).clamp(1, 8) as u8,
                    ));
                }
            }
            (Mode::Keys, 0) => {
                let n = self.detents(k, delta);
                if n != 0 {
                    self.shift_octave(n.signum(), h);
                }
            }
            (Mode::Step, 0) => {
                let n = self.detents(k, delta);
                if n != 0 {
                    h.seq(Command::SetLength {
                        track,
                        length: (t.length as i32 + n).clamp(1, 16) as u8,
                    });
                }
            }
            (Mode::Step, 1) => {
                let n = self.detents(k, delta);
                if n != 0 {
                    let i = Division::ALL
                        .iter()
                        .position(|d| *d == t.division)
                        .unwrap_or(2) as i32;
                    let d =
                        Division::ALL[(i + n).clamp(0, Division::ALL.len() as i32 - 1) as usize];
                    h.seq(Command::SetDivision { track, division: d });
                }
            }
            (Mode::Step, 2) => {
                h.seq(Command::SetSwing(
                    h.project.swing + delta as f32 / (SWEEP * 4.0),
                ));
            }
            (_, 3) => {
                let n = self.detents(k, delta);
                if n != 0 {
                    let step = if self.held.shift { 0.1 } else { 1.0 };
                    h.seq(Command::SetBpm(h.project.bpm + n as f32 * step));
                }
            }
            _ => {}
        }
    }

    /// Once per UI frame: promote long holds to the inspector, age the
    /// activity LEDs.
    /// A song is being followed while it plays.
    fn song_plays(h: &EngineHandle) -> bool {
        h.status.playing.load(Relaxed) && h.status.song_step.load(Relaxed) != 255
    }

    pub fn tick(&mut self, h: &mut EngineHandle, now_ms: u64) {
        self.now = now_ms;
        self.ui.locked = self.lock_snap[self.ui.track].is_some();
        self.ui.master = h.master;
        self.watch_instruments(h);
        self.repeat_tick(h);
        // What is shown follows what plays while the song goes: each track shows the pattern it is playing (it changes at the start of the
        // track's own loop, so the steps, PATTERN and the lights move by themselves, section after section).
        if Self::song_plays(h) || (self.ui.follow && h.status.playing.load(Relaxed)) {
            for t in 0..TRACKS {
                let now = h.status.pattern[t].load(Relaxed);
                if now != h.project.current[t] {
                    h.seq(Command::ShowPattern { track: t as u8, index: now });
                }
            }
        }
        if self.ui.main == Main::Arranger {
            let s = &h.project.song;
            self.ui.arr.steps = s.steps[..s.len as usize].iter().map(|x| (x.scene, x.bars)).collect();
            self.ui.arr.on = s.on;
            self.ui.arr.sel = self.arranger_sel();
            let p = h.status.song_step.load(Relaxed) as usize;
            self.ui.arr.playing = (h.status.playing.load(Relaxed) && p < s.len as usize).then(|| {
                let bars = s.steps[p].bars as u32;
                (p, (h.status.song_tick.load(Relaxed) / 384 + 1).min(bars), bars)
            });
        }
        if self.ui.main == Main::Mixer {
            let m = &mut self.ui.mixer;
            m.comp = h.project.comp;
            m.eq = h.project.eq;
            m.sends = h.project.sends;
            m.reduction = h.status.comp_reduction();
            m.input = h.status.comp_input();
        }
        self.rec_count_tick(h, now_ms);
        if self.ui.main != Main::Sampling && self.countin.take().is_some() {
            self.ui.smp.counting = 0; // leaving SAMPLING cancels a count-in
        }
        if self.ui.main == Main::Sampling {
            self.sampling_tick(h, now_ms);
        }
        self.ui.metronome = h.metronome;
        self.ui.section_held = h.status.song_hold.load(std::sync::atomic::Ordering::Relaxed);
        {
            let t = &h.project.tracks[self.ui.track];
            let lfo = if self.ui.lfo_two { t.lfo2 } else { t.lfo };
            (self.ui.players, self.ui.track_fx, self.ui.lfo, self.ui.kit) = (t.players, t.fx, lfo, t.kit);
            self.ui.bpm = h.project.bpm;
            if lfo.target != 1 {
                // the name of the knob the LFO moves, from the instrument (the last name is kept if the audio thread holds it)
                let i = lfo.param();
                if let Some(c) = h.slots[self.ui.track].as_ref().and_then(|c| c.try_lock().ok()) {
                    self.ui.lfo_target = match i {
                        None => "nothing".into(),
                        Some(i) if i < 4 => c.parameters()[i].name.to_lowercase(),
                        Some(i) => c.secondary_parameters().map_or(format!("knob {}", i + 1), |s| s[i - 4].name.to_lowercase()),
                    };
                } else if i.is_none() {
                    self.ui.lfo_target = "nothing".into();
                }
            } else {
                self.ui.lfo_target = "volume".into();
            }
        }
        // Does this track's instrument have a second page? (If the audio thread holds the lock this frame, keep the last answer.)
        if let Some(c) = h.slots[self.ui.track].as_ref() {
            if let Ok(c) = c.try_lock() {
                self.ui.has_second = c.secondary_parameters().is_some();
            }
        } else {
            self.ui.has_second = false;
        }
        // If the audio thread holds the instrument this frame, keep what the last frame knew: a lane that is lost for
        // one frame makes the pads and the mirror on the left screen light every step of every sound (a flash on
        // steps that are empty for the chosen sound), and a `paint` that blinks to nothing and back would audition again.
        if let Some(paint) = self.try_paint_note(h) {
            self.ui.lane = paint.map(|n| (n - octachrome_seq::step::KIT_BASE_NOTE) as usize % 8);
            // The `sound` knob chose another sound: hear it once, at once. Anything else a knob
            // did is heard once, when it has been still for a moment.
            let recent = self.last_knob_ms.is_some_and(|t| now_ms.saturating_sub(t) < 500);
            if paint != self.last_paint {
                if let (Some(n), true) = (paint, recent) {
                    h.send(EngineCommand::Audition { track: self.ui.track as u8, note: n, velocity: 0.9 });
                    self.audition_due = None;
                }
                self.last_paint = paint;
            }
        }
        if self.audition_due.is_some_and(|d| now_ms >= d) {
            self.audition_due = None;
            let note = self.audition_note(h);
            h.send(EngineCommand::Audition { track: self.ui.track as u8, note, velocity: 0.9 });
        }
        if self.ui.main == Main::Instrument && self.ui.mode == Mode::Step && self.inspector_pad.is_none() {
            if let Some((pad, _)) = self
                .pad_down_at
                .iter()
                .enumerate()
                .filter_map(|(p, t)| t.map(|t| (p as u8, t)))
                .find(|(_, t)| now_ms.saturating_sub(*t) >= HOLD_MS)
            {
                self.inspector_pad = Some(pad);
                self.ui.left_page = LeftPage::Steps;
                self.last_step[self.ui.track] = Self::pad_to_step(pad);
                self.ui.inspect_step = Some(Self::pad_to_step(pad));
                self.ui.comp_cursor = 0;
                self.ui.focus = NavKind::Comp(0);
            }
        }
        // what the 4D's list depends on: how many components the inspected step has; and when the inspector is closed the focus
        // is not on one of them any more
        self.ui.comp_count = self.inspected(h).map_or(0, |s| s.components.len());
        if self.ui.main == Main::Mixer || self.ui.held == Some(octachrome_ui::Held::Volume) {
            for t in 0..TRACKS {
                // (one that the audio has at this moment is asked again at the next frame)
                match &h.slots[t] {
                    Some(c) => {
                        if let Ok(c) = c.try_lock() {
                            self.ui.inst[t] = c.info().name;
                        }
                    }
                    None => self.ui.inst[t].clear(),
                }
            }
        }
        self.ui.mix = std::array::from_fn(|i| (h.project.tracks[i].level, h.project.tracks[i].pan));
        if let (NavKind::Comp(i), Some(_)) = (self.ui.focus, self.ui.inspect_step) {
            // a component taken away leaves the focus on the `+` at the end of the stack
            let last = self.ui.comp_count.min(MAX_COMPONENTS - 1);
            if i as usize > last {
                self.ui.focus = NavKind::Comp(last as u8);
                self.ui.comp_cursor = last;
            }
        }
        if self.ui.inspect_step.is_none() && matches!(self.ui.focus, NavKind::Comp(_)) {
            self.ui.focus = NavKind::Cell(0);
            self.ui.grabbed = false;
        }
        for t in 0..TRACKS {
            let n = h.status.note_count[t].load(Relaxed);
            if n != self.last_note_count[t] {
                self.last_note_count[t] = n;
                self.ui.activity[t] = 6;
            } else {
                self.ui.activity[t] = self.ui.activity[t].saturating_sub(1);
            }
        }
    }

    pub fn leds(&self, h: &EngineHandle, out: &mut LedFrame) {
        out.clear();
        let tr = self.ui.track;
        let colors = track_led_colors(octachrome_gfx::theme_id());
        let color = colors[tr];
        let playing = h.status.playing.load(Relaxed);
        let track = &h.project.tracks[tr];
        let composing = self.ui.main == Main::Instrument;
        // In settings the pads do nothing, so they stay dark.
        if self.ui.main == Main::File {
            // the factory projects, the player's that exist, and the empty slots that can be saved into
            for pad in 0..16u8 {
                let slot = Self::pad_to_step(pad) as usize;
                let level = match self.ui.files.get(slot) {
                    Some((_, true)) if slot < crate::factory::COUNT => 2,
                    Some((_, true)) => 3,
                    _ => 1,
                };
                out.set_pad(pad, NiColor::White, level);
            }
        }
        if self.ui.main == Main::Name {
            // the twelve places of the name (the one with the cursor brighter) and the four actions
            for pad in 0..16u8 {
                let slot = Self::pad_to_step(pad) as usize;
                let level = if slot < 12 { if slot == self.ui.naming.cursor { 3 } else { 1 } } else { 2 };
                out.set_pad(pad, NiColor::White, level);
            }
        }
        if self.ui.main == Main::Browser {
            for pad in 0..16u8 {
                let slot = Self::pad_to_step(pad) as usize;
                match self.ui.browse.get(slot) {
                    Some((_, true)) if self.ui.browse_last == Some(slot) => out.set_pad(pad, NiColor::White, 3),
                    Some((_, true)) => out.set_pad(pad, NiColor::White, 2),
                    _ if slot >= 8 => out.set_pad(pad, NiColor::White, 1),
                    _ => {}
                }
            }
        }
        if self.ui.main == Main::Sampling {
            for pad in 0..16u8 {
                let slot = Self::pad_to_step(pad) as usize;
                let level = if slot < 8 { if self.ui.smp.saved[slot] { 3 } else { 1 } } else if self.ui.smp.len > 0 && !self.ui.smp.recording { 2 } else { 0 };
                if level > 0 {
                    out.set_pad(pad, NiColor::White, level);
                }
            }
        }
        if self.ui.main == Main::Pattern {
            let now_pat = h.status.pattern[tr].load(Relaxed) as usize;
            for pad in 0..16u8 {
                let slot = Self::pad_to_step(pad) as usize;
                let has = h.project.pattern(tr, slot).is_some_and(|p| !p.is_empty());
                if slot == h.project.current[tr] as usize {
                    out.set_pad(pad, NiColor::White, 3);
                } else if playing && slot == now_pat {
                    out.set_pad(pad, color, 2);
                } else {
                    out.set_pad(pad, NiColor::White, if has { 2 } else { 1 });
                }
            }
        }
        if self.ui.main == Main::Arranger {
            let step = h.status.song_step.load(Relaxed) as usize;
            for pad in 0..16u8 {
                let slot = Self::pad_to_step(pad) as usize;
                let level = if playing && step == slot { 3 } else if slot < h.project.song.len as usize { 2 } else { 1 };
                out.set_pad(pad, NiColor::White, level);
            }
        }
        if self.ui.main == Main::Scene {
            for pad in 0..16u8 {
                let slot = Self::pad_to_step(pad) as usize;
                let level = if self.ui.scene_last == Some(slot) { 3 } else if h.project.scenes[slot].used { 2 } else { 1 };
                out.set_pad(pad, NiColor::White, level);
            }
        }
        if self.ui.main == Main::Plugin {
            for pad in 0..16u8 {
                let slot = Self::pad_to_step(pad) as usize;
                match self.ui.plugs.get(slot) {
                    Some((_, true)) if self.ui.plug_current == Some(slot) => out.set_pad(pad, NiColor::White, 3),
                    Some((_, true)) => out.set_pad(pad, NiColor::White, 2),
                    _ => {}
                }
            }
        }
        for pad in (0..16u8).filter(|_| composing) {
            match self.ui.mode {
                Mode::Step => {
                    let s = Self::pad_to_step(pad) as usize;
                    let ph = h.status.playhead[tr].load(Relaxed) as usize;
                    if self.ui.inspect_step == Some(s as u8) {
                        out.set_pad(pad, NiColor::White, 3);
                    } else if playing && s == ph {
                        out.set_pad(pad, NiColor::White, 2);
                    } else if s >= track.len() {
                        out.set_pad(pad, NiColor::Off, 0);
                    } else if self.lane_on(track.kit, &track.steps[s]) {
                        out.set_pad(pad, color, 3);
                    } else {
                        // Off is a dim white, not a dim colour: it stays apart from
                        // an active pad even when the theme or the supply caps the levels.
                        out.set_pad(pad, NiColor::White, 1);
                    }
                }
                Mode::Brain => {
                    let lit = self.ui.live_chord_pad == Some(pad);
                    let hue = colors[pad as usize % 8];
                    out.set_pad(pad, hue, if lit { 3 } else { 1 });
                }
                Mode::Pads | Mode::Keys => {
                    match octachrome_ui::pad_note(&self.ui, &h.project, pad) {
                        Some(_) if self.ui.pads_down[pad as usize] => out.set_pad(pad, NiColor::White, 3),
                        // C is marked on the keyboard so the player can find their way
                        Some(n) if self.ui.mode == Mode::Keys && n % 12 == 0 => out.set_pad(pad, color, 3),
                        Some(_) => out.set_pad(pad, color, 1),
                        None => out.set_pad(pad, NiColor::Off, 0),
                    }
                }
                Mode::Punch => {
                    let lit = self.ui.punch.map(|(s, _)| s) == Some(pad as usize);
                    out.set_pad(
                        pad,
                        if lit { NiColor::White } else { color },
                        if lit { 3 } else { 1 },
                    );
                }
            }
        }
        for t in 0..TRACKS {
            // Every group key shows its instrument from the start (level 2, a clear colour on the unit even on a
            // limited supply); the selected one and the one that just sounded go to 3; a muted one goes dark.
            let level = if !composing {
                2
            } else if self.ui.activity[t] > 0 || t == tr {
                3
            } else if h.status.muted(t, h.project.tracks[t].muted) {
                0
            } else {
                2
            };
            out.set_button_color(Button::Group(t as u8), colors[t], level);
        }
        // Every other button, from one table (see `lights`): dark, faint white, or strong white.
        let ctx = crate::lights::Context { playing, shift: self.held.shift, mute: self.held.mute, erase: self.held.erase, solo: self.held.solo || h.solo.is_some(), down: &self.down };
        for b in crate::lights::all() {
            let l = crate::lights::light(&self.ui, &ctx, b);
            if octachrome_hw::leds::button_is_colour(b) {
                let colour = if b == Button::Play { NiColor::Green } else if b == Button::Rec { NiColor::Red } else { NiColor::White };
                out.set_button_color(b, colour, match l { crate::lights::Light::Off => 0, crate::lights::Light::Dim => 1, crate::lights::Light::Full => 3 });
            } else {
                out.set_button(b, match l { crate::lights::Light::Off => 0.0, crate::lights::Light::Dim => FAINT_WHITE, crate::lights::Light::Full => 1.0 });
            }
        }
        // Smart Strip shows the filter position.
        if let Some(x) = self.ui.strip {
            let i = (x * 24.0).round() as usize;
            out.set_strip(i, 0x7f);
        }
    }
}
