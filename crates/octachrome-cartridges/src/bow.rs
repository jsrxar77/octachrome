//! bow: bowed strings, from a cello to a violin, one player or a section; four notes at once.
//!
//! A bowed string does not swing like a plucked one: the hair of the bow holds it, lets it slip and catches it again, once every turn, and
//! a corner travels round the string (Helmholtz saw it in 1863). What the bridge feels is a sawtooth. Where the bow stands takes some of the
//! harmonics away (POSITION: soft over the fingerboard, glassy at the bridge) and how hard it presses decides how sharp the corner is and
//! how much the hair is heard (PRESSURE). The wooden body is a handful of resonances that stay where they are while the notes move: that is
//! what makes it a violin, or, all of them lower, a cello (BODY). SECTION adds players, each with a vibrato and a pitch of their own.
//!
//! What it is based on: the Helmholtz motion of the bowed string and the main modes of the violin's body (the air at about 280 Hz, the wood
//! at about 460 and 550, the bridge between 2 and 3 kHz; Fletcher and Rossing, *The Physics of Musical Instruments*; Cremer, *The Physics of
//! the Violin*). The code is written here from those facts. It draws the motion the string settles into, not the friction that gets it
//! there, so it is always in tune and never squeals.

use crate::{
    dsp::{blep_saw, midi_to_hz, white, Adsr, Svf, SvfCoef},
    ui,
};
use octachrome_cartridge::{state, FrameBuffer480x272, InstrumentCartridge, InstrumentInfo, NoteEvent, NoteKind, ParamDescriptor, ParamUnit, Rgb565, SAMPLE_RATE};
use std::f32::consts::TAU;

pub const VOICES: usize = 4;
const PLAYERS: usize = 3;
const CONTROL: u32 = 16;
/// The modes of a violin's body: where they are (Hz), how narrow (1/Q) and how strong.
const MODES: [(f32, f32, f32); 5] = [(280.0, 0.16, 0.9), (460.0, 0.14, 0.8), (560.0, 0.14, 0.7), (1150.0, 0.35, 0.5), (2600.0, 0.5, 0.8)];
/// A cello's body is about this much lower.
const CELLO: f32 = 0.38;

const PARAMS: [ParamDescriptor; 4] = [
    ParamDescriptor::new("POSITION", 0.4, ParamUnit::Percent),
    ParamDescriptor::new("PRESSURE", 0.45, ParamUnit::Percent),
    ParamDescriptor::new("BODY", 0.5, ParamUnit::Percent),
    ParamDescriptor::new("VIBRATO", 0.45, ParamUnit::Percent),
];
const SECONDARY: [ParamDescriptor; 4] = [
    ParamDescriptor::new("ATTACK", 0.45, ParamUnit::Millis { min: 10.0, max: 2500.0 }),
    ParamDescriptor::new("RELEASE", 0.4, ParamUnit::Millis { min: 40.0, max: 3000.0 }),
    ParamDescriptor::new("SECTION", 0.4, ParamUnit::Percent),
    ParamDescriptor::new("LEVEL", 0.7, ParamUnit::Percent),
];
const STATE_VERSION: u8 = 1;

/// Where the bow stands on the string (a share of its length from the bridge) for a POSITION knob.
pub fn bow_at(position: f32) -> f32 {
    0.24 * (0.045f32 / 0.24).powf(position.clamp(0.0, 1.0))
}

/// How much the body is scaled for a BODY knob: a cello at 0, a violin at 1.
pub fn body_scale(body: f32) -> f32 {
    CELLO.powf(1.0 - body.clamp(0.0, 1.0))
}

#[derive(Clone, Copy)]
struct Voice {
    note: u8,
    velocity: f32,
    held: bool,
    age: u32,
    env: Adsr,
    phase: [f32; PLAYERS],
    step: [f32; PLAYERS],
    vib: [f32; PLAYERS],
    vib_in: f32,
    /// The start of the stroke, where the hair bites: 1 at the note, gone in a tenth of a second.
    bite: f32,
    damp: SvfCoef,
    string: [Svf; 2],
}

impl Voice {
    fn idle() -> Self {
        Self { note: 0, velocity: 1.0, held: false, age: 0, env: Adsr::new(60.0, 100.0, 1.0, 300.0), phase: [0.0; PLAYERS], step: [0.0; PLAYERS], vib: [0.0; PLAYERS], vib_in: 0.0, bite: 0.0, damp: SvfCoef::default(), string: [Svf::default(); 2] }
    }
}

pub struct Bow {
    values: [f32; 8],
    now: [f32; 8],
    voices: [Voice; VOICES],
    body: [[Svf; 5]; 2],
    modes: [SvfCoef; 5],
    bend: f32,
    clock: u32,
    tick: u32,
    seed: u32,
    /// Samples since the last voice ended: the body rings a little longer than the string.
    quiet: u32,
}

/// How long the body may ring with no string moving, in samples.
const RING: u32 = 9600;

impl Default for Bow {
    fn default() -> Self {
        Self::new()
    }
}

impl Bow {
    pub fn new() -> Self {
        let mut values = [0.0; 8];
        for (i, p) in PARAMS.iter().chain(SECONDARY.iter()).enumerate() {
            values[i] = p.default;
        }
        Self { values, now: values, voices: [Voice::idle(); VOICES], body: Default::default(), modes: [SvfCoef::default(); 5], bend: 1.0, clock: 0, tick: 0, seed: 0xB0D1_E500, quiet: RING }
    }

    fn note_on(&mut self, note: u8, velocity: f32) {
        if self.voices.iter().all(|v| !v.env.is_active()) {
            self.now = self.values;
        }
        self.clock = self.clock.wrapping_add(1);
        let i = self
            .voices
            .iter()
            .position(|v| v.env.is_active() && v.note == note)
            .or_else(|| self.voices.iter().position(|v| !v.env.is_active()))
            .or_else(|| (0..VOICES).filter(|&k| !self.voices[k].held).max_by_key(|&k| self.clock.wrapping_sub(self.voices[k].age)))
            .unwrap_or_else(|| (0..VOICES).max_by_key(|&k| self.clock.wrapping_sub(self.voices[k].age)).unwrap_or(0));
        let rnd: [f32; 2 * PLAYERS] = std::array::from_fn(|_| white(&mut self.seed) * 0.5 + 0.5);
        let v = &mut self.voices[i];
        if !v.env.is_active() {
            *v = Voice { phase: [rnd[0], rnd[1], rnd[2]], vib: [rnd[3], rnd[4], rnd[5]], ..Voice::idle() };
        }
        (v.note, v.velocity, v.held, v.age) = (note, velocity, true, self.clock);
        (v.bite, v.vib_in) = (1.0, 0.0);
        v.env.gate_on();
        self.tick = 0;
    }

    fn note_off(&mut self, note: u8) {
        for v in self.voices.iter_mut().filter(|v| v.held && v.note == note) {
            v.held = false;
            v.env.gate_off();
        }
    }

    fn control(&mut self) {
        for (n, v) in self.now.iter_mut().zip(self.values) {
            *n += (v - *n) * 0.2;
        }
        let (pressure, vibrato, section) = (self.now[1], self.now[3], self.now[6]);
        let (attack, release) = (SECONDARY[0].denormalize(self.values[4]), SECONDARY[1].denormalize(self.values[5]));
        let scale = body_scale(self.now[2]);
        self.modes = std::array::from_fn(|k| SvfCoef::new(MODES[k].0 * scale, MODES[k].1));
        let dt = CONTROL as f32 / SAMPLE_RATE;
        for v in self.voices.iter_mut().filter(|v| v.env.is_active()) {
            (v.env.attack_ms, v.env.release_ms) = (attack, release);
            v.vib_in = (v.vib_in + dt * if v.env.level() > 0.6 { 1.6 } else { 0.0 }).min(1.0);
            for p in 0..PLAYERS {
                v.vib[p] = (v.vib[p] + dt * [5.2, 5.7, 4.8][p]).fract();
                // a third of a semitone either way at the most; the players of a section are up to nine cents apart
                let cents = 32.0 * vibrato * v.vib_in * (v.vib[p] * TAU).sin() + [0.0, 9.0, -9.0][p] * section;
                v.step[p] = (midi_to_hz(v.note as f32 + cents / 100.0) * self.bend / SAMPLE_RATE).clamp(1e-5, 0.45);
            }
            // the corner of the string: sharper when the bow presses, when it moves fast (the velocity) and as the note grows
            let speed = 0.4 + 0.6 * v.velocity * (0.4 + 0.6 * v.env.level());
            let hz = 700.0 * 2f32.powf(3.6 * pressure + 0.5 * (v.note as f32 - 60.0) / 12.0) * speed;
            v.damp = SvfCoef::new(hz.min(14_000.0), 1.3);
        }
    }
}

impl InstrumentCartridge for Bow {
    fn info(&self) -> InstrumentInfo {
        InstrumentInfo::new("bow", "Strings")
    }

    fn process(&mut self, output_l: &mut [f32], output_r: &mut [f32], events: &[NoteEvent]) {
        let mut ev = events.iter().peekable();
        let fade = (-1.0 / (0.035 * SAMPLE_RATE)).exp();
        for (i, (l, r)) in output_l.iter_mut().zip(output_r.iter_mut()).enumerate() {
            while let Some(e) = ev.next_if(|e| e.sample_offset as usize <= i) {
                match e.kind {
                    NoteKind::On => self.note_on(e.note, e.velocity),
                    NoteKind::Off => self.note_off(e.note),
                }
            }
            if self.tick == 0 {
                self.control();
            }
            self.tick = (self.tick + 1) % CONTROL;
            let beta = bow_at(self.now[0]);
            let (pressure, section, level) = (self.now[1], self.now[6], self.now[7]);
            // the wave the bow leaves: the saw less itself a little later, which takes away the harmonics that have a node under the bow
            // (scaled so that its loudness does not move with the bow)
            const TAKE: f32 = 0.8;
            let power = (1.0 + TAKE * TAKE) / 3.0 - 2.0 * TAKE * (1.0 / 3.0 - 2.0 * beta * (1.0 - beta));
            let even = 0.577 / power.sqrt();
            let hiss = white(&mut self.seed);
            let mut sum = [0.0f32; 2];
            let mut any = false;
            let others = section.min(1.0) * 0.9;
            let gain = 1.0 / (1.0 + 2.0 * others * others).sqrt();
            for v in self.voices.iter_mut().filter(|v| v.env.is_active()) {
                any = true;
                v.bite *= fade;
                let mut side = [0.0f32; 2];
                for p in 0..PLAYERS {
                    let dt = v.step[p];
                    let ph = v.phase[p];
                    v.phase[p] = (ph + dt).fract();
                    if p > 0 && others < 0.001 {
                        continue;
                    }
                    let x = (blep_saw(ph, dt) - TAKE * blep_saw((ph + beta).fract(), dt)) * even;
                    // the hair is heard most while the string slips under it
                    let slip = if ph < beta { 1.0 } else { 0.25 };
                    let x = (x + hiss * slip * pressure * (0.10 + 0.5 * v.bite)) * if p == 0 { 1.0 } else { others };
                    let pan = [0.0f32, 0.7, -0.7][p] * section;
                    side[0] += x * (1.0 - pan.max(0.0));
                    side[1] += x * (1.0 + pan.min(0.0));
                }
                let amp = v.env.next() * (0.3 + 0.7 * v.velocity) * gain;
                for c in 0..2 {
                    sum[c] += v.string[c].low(side[c], &v.damp) * amp;
                }
            }
            if any {
                self.quiet = 0;
            } else if self.quiet >= RING {
                (*l, *r) = (0.0, 0.0);
                continue;
            } else {
                self.quiet += 1;
                if self.quiet == RING {
                    self.body = Default::default();
                }
            }
            // the body: the string itself, and the wood that answers it
            let fade_out = 1.0 - self.quiet as f32 / RING as f32;
            for (c, out) in [l, r].into_iter().enumerate() {
                let wood: f32 = (0..5).map(|k| self.body[c][k].band(sum[c], &self.modes[k]) * MODES[k].2).sum();
                *out = ((sum[c] * 0.35 + wood) * level * 0.62 * fade_out).tanh();
            }
        }
    }

    fn parameters(&self) -> &[ParamDescriptor; 4] {
        &PARAMS
    }
    fn secondary_parameters(&self) -> Option<&[ParamDescriptor; 4]> {
        Some(&SECONDARY)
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
        self.voices = [Voice::idle(); VOICES];
        self.body = Default::default();
        self.quiet = RING;
    }

    /// The string, from the bridge on the left to the nut on the right, with the corner that travels round it (VIBRATO, knob 8, makes it
    /// tremble; SECTION adds the strings of the other players) and the bow across it, which goes up and down where POSITION (5) puts it,
    /// wider with PRESSURE (6). Under it, what the body does to the sound: its five resonances, low for a cello and high for a violin
    /// (BODY, 7).
    fn draw_ui(&self, frame: &mut FrameBuffer480x272, _accent_color: Rgb565) {
        use octachrome_gfx::{knob, paint::*, theme};
        let t = theme();
        let v = &self.values;
        let clock = ui::clock();
        let (x0, x1, y0) = (36.0f32, 444.0f32, 98.0f32);
        line_aa(frame, x0, y0 - 24.0, x0, y0 + 24.0, 4.0, t.fg);
        line_aa(frame, x1, y0 - 14.0, x1, y0 + 14.0, 3.0, t.faint);
        let shake = 1.0 + 0.35 * v[3] * (clock * 5.2 * TAU).sin();
        for p in (0..PLAYERS).rev() {
            if p > 0 && v[6] < 0.05 {
                continue;
            }
            // the corner goes out along one side and comes back along the other, under an arc
            let u = (clock * (0.55 + 0.03 * p as f32) + p as f32 * 0.21).fract();
            let (x, up) = if u < 0.5 { (u * 2.0, -1.0) } else { (2.0 - u * 2.0, 1.0) };
            let y = y0 + up * 4.0 * x * (1.0 - x) * 26.0 * shake;
            let colour = if p == 0 { knob(4) } else { knob(6).scale(0.35 + 0.45 * v[6]) };
            path(frame, &[(x0, y0), (x0 + x * (x1 - x0), y), (x1, y0)], if p == 0 { 2.5 } else { 1.5 }, false, colour);
        }
        let bx = x0 + bow_at(v[0]) * (x1 - x0) * 1.6;
        let stroke = (clock * 1.1).sin() * 12.0;
        line_aa(frame, bx - 5.0, y0 - 46.0 + stroke, bx + 5.0, y0 + 46.0 + stroke, 2.5 + 5.0 * v[1], knob(5));
        // the body: its answer from 60 Hz to 6 kHz
        let (sx, sw, base, sh) = (36.0f32, 408.0f32, 208.0f32, 54.0f32);
        let scale = body_scale(v[2]);
        let pts: Vec<(f32, f32)> = (0..=136)
            .map(|i| {
                let u = i as f32 / 136.0;
                let hz = 60.0 * 100f32.powf(u);
                let m: f32 = MODES.iter().map(|&(f, k, g)| { let r = hz / (f * scale); g * k / ((1.0 / r - r).powi(2) + k * k).sqrt() }).sum();
                (sx + u * sw, base - (0.06 + m * 0.6).min(1.0) * sh)
            })
            .collect();
        path(frame, &pts, 2.5, false, knob(6));
        for (f, _, _) in MODES {
            let u = ((f * scale / 60.0).ln() / 100f32.ln()).clamp(0.0, 1.0);
            fill_circle(frame, sx + u * sw, base + 6.0, 3.0, knob(6));
        }
    }

    fn save_state(&self) -> Vec<u8> {
        state::encode_f32s(STATE_VERSION, &self.values)
    }
    fn load_state(&mut self, data: &[u8]) {
        state::decode_f32s(STATE_VERSION, data, &mut self.values);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::testkit::*;

    fn plain() -> Bow {
        let mut c = Bow::new();
        for (k, v) in [(3, 0.0), (4, 0.1), (6, 0.0)] {
            c.set_parameter(k, v);
        }
        c
    }
    fn one(c: &mut Bow, note: u8, blocks: usize) -> Vec<f32> {
        play(c, blocks, |b, _| if b == 0 { vec![NoteEvent::on(0, note, 0.9)] } else { vec![] })
    }

    // F-A49: the bow is in tune over its range (alone and in a section), it plays four notes, the bridge is brighter than the fingerboard,
    // PRESSURE brightens it, and the body is a cello's or a violin's.
    #[test]
    fn it_is_in_tune_and_the_bow_and_the_body_are_heard() {
        for note in [36u8, 48, 60, 72, 84] {
            for section in [0.0, 1.0] {
                let mut c = plain();
                c.set_parameter(6, section);
                let x = one(&mut c, note, 400);
                let off = cents_off(&x[8000..], note);
                assert!(off.abs() <= 10.0, "note {note} section {section} is {off} cents away");
            }
        }
        let four = play(&mut plain(), 250, |b, _| if b == 0 { [48u8, 55, 60, 64].iter().map(|&n| NoteEvent::on(0, n, 0.9)).collect() } else { vec![] });
        for n in [48u8, 55, 60, 64] {
            let hz = midi_to_hz(n as f32);
            assert!(power_at(&four[8000..], hz) > 4.0 * power_at(&four[8000..], hz * 1.03), "note {n} sounds");
        }
        let hz = midi_to_hz(55.0);
        let share = |k: usize, v: f32| {
            let mut c = plain();
            c.set_parameter(k, v);
            let x = one(&mut c, 55, 250);
            let sum = |a: usize, b: usize| (a..b).map(|h| power_at(&x[8000..], hz * h as f32).powi(2)).sum::<f32>();
            sum(8, 24) / sum(1, 5)
        };
        assert!(share(0, 1.0) > 1.5 * share(0, 0.0), "the bridge is brighter: {} against {}", share(0, 1.0), share(0, 0.0));
        assert!(share(1, 0.9) > 2.0 * share(1, 0.2), "pressing is brighter");
        assert!(body_scale(1.0) == 1.0 && body_scale(0.0) < 0.5);
    }

    // F-A50: the bow swells and lets go without a click, also when a fifth note takes a string and when a knob is locked, and ends in exact
    // silence.
    #[test]
    fn it_does_not_click_and_ends_in_silence() {
        let mut c = Bow::new();
        c.set_parameter(5, 0.1);
        c.set_parameter(1, 0.25);
        let x = play(&mut c, 900, |b, c| {
            c.set_parameter(2, if b % 40 < 20 { 0.2 } else { 0.8 });
            match b {
                _ if b <= 240 && b % 24 == 0 => vec![NoteEvent::on(13, 48 + (b / 24 * 5 % 24) as u8, 0.9)],
                260 => (0..128).map(|n| NoteEvent::off(3, n)).collect(),
                _ => vec![],
            }
        });
        assert!(rms(&x[6000..30_000]) > 0.02);
        assert!(clicks(&x).is_empty(), "clicks at {:?}", clicks(&x));
        assert!(x[x.len() - 512..].iter().all(|&s| s == 0.0), "exact silence");
    }
}
