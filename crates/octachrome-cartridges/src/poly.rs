//! poly: a warm analogue polyphonic synthesiser, six notes at once: brass, soft chords, round arpeggios.
//!
//! Each note is one oscillator that goes from a sawtooth to a pulse whose width breathes (WAVE), a square an octave under it (SUB), a
//! four-pole low-pass filter and two envelopes. The second envelope opens the filter (ENV): with a little attack that is a brass section,
//! which is dull when it starts, bright when it is loud and settles after. At the end a chorus of two delay lines that move in opposite
//! directions (CHORUS) spreads the six notes between the speakers.
//!
//! What it is based on: the one-oscillator polyphonic synthesisers of the early eighties (a saw and a pulse, a sub, a four-pole filter and
//! a bucket-brigade chorus). The code is written here from that arrangement, with polyBLEP oscillators and the topology-preserving
//! state-variable filter of Zavalishin's *The Art of VA Filter Design*, twice in a row.

use crate::{
    dsp::{blep_saw, midi_to_hz, Adsr, Svf, SvfCoef},
    ui,
};
use octachrome_cartridge::{state, FrameBuffer480x272, InstrumentCartridge, InstrumentInfo, NoteEvent, NoteKind, ParamDescriptor, ParamUnit, Rgb565, SAMPLE_RATE};
use std::f32::consts::TAU;

pub const VOICES: usize = 6;
/// Knobs and filters are worked out once every this many samples.
const CONTROL: u32 = 16;
/// How far each voice is from the pitch, in cents: no two oscillators of an old synthesiser were quite the same.
const DRIFT: [f32; VOICES] = [0.0, 2.2, -2.0, 1.2, -2.8, 2.8];
/// The delay lines of the chorus, in samples.
const LINE: usize = 1024;

const PARAMS: [ParamDescriptor; 4] = [
    ParamDescriptor::new("WAVE", 0.2, ParamUnit::Percent),
    ParamDescriptor::new("SUB", 0.3, ParamUnit::Percent),
    ParamDescriptor::new("CUTOFF", 0.45, ParamUnit::Hertz { min: 80.0, max: 12_000.0 }),
    ParamDescriptor::new("ENV", 0.4, ParamUnit::Percent),
];
const SECONDARY: [ParamDescriptor; 4] = [
    ParamDescriptor::new("ATTACK", 0.25, ParamUnit::Millis { min: 2.0, max: 3000.0 }),
    ParamDescriptor::new("RELEASE", 0.4, ParamUnit::Millis { min: 20.0, max: 4000.0 }),
    ParamDescriptor::new("CHORUS", 0.5, ParamUnit::Percent),
    ParamDescriptor::new("LEVEL", 0.7, ParamUnit::Percent),
];
const STATE_VERSION: u8 = 1;

/// The oscillator at phase `p`: a saw at `wave` 0, a pulse of width `w` at 1, and a square an octave under (phase `q`) by `sub`.
#[inline]
fn osc(p: f32, q: f32, dt: f32, w: f32, wave: f32, sub: f32) -> f32 {
    let saw = blep_saw(p, dt);
    let pulse = saw - blep_saw((p + w).fract(), dt);
    let low = blep_saw(q, dt * 0.5) - blep_saw((q + 0.5).fract(), dt * 0.5);
    saw * (1.0 - wave) + pulse * wave * 0.8 + low * sub * 0.55
}

#[derive(Clone, Copy)]
struct Voice {
    note: u8,
    velocity: f32,
    held: bool,
    age: u32,
    amp: Adsr,
    open: Adsr,
    phase: f32,
    sub: f32,
    pwm: f32,
    filters: [Svf; 2],
    coefs: [SvfCoef; 2],
}

impl Voice {
    fn idle() -> Self {
        Self { note: 0, velocity: 1.0, held: false, age: 0, amp: Adsr::new(10.0, 100.0, 1.0, 300.0), open: Adsr::new(10.0, 1400.0, 0.4, 300.0), phase: 0.0, sub: 0.0, pwm: 0.0, filters: [Svf::default(); 2], coefs: [SvfCoef::default(); 2] }
    }
}

pub struct Poly {
    values: [f32; 8],
    /// The knobs as the sound has them: they reach a new value in a couple of milliseconds, so that a lock never clicks.
    now: [f32; 8],
    voices: [Voice; VOICES],
    bend: f32,
    clock: u32,
    tick: u32,
    line: Box<[f32; LINE]>,
    at: usize,
    sweep: f32,
    /// How many samples of silence have gone into the chorus.
    quiet: usize,
}

impl Default for Poly {
    fn default() -> Self {
        Self::new()
    }
}

impl Poly {
    pub fn new() -> Self {
        let mut values = [0.0; 8];
        for (i, p) in PARAMS.iter().chain(SECONDARY.iter()).enumerate() {
            values[i] = p.default;
        }
        Self { values, now: values, voices: [Voice::idle(); VOICES], bend: 1.0, clock: 0, tick: 0, line: Box::new([0.0; LINE]), at: 0, sweep: 0.0, quiet: LINE }
    }

    fn note_on(&mut self, note: u8, velocity: f32) {
        if self.voices.iter().all(|v| !v.amp.is_active()) {
            self.now = self.values; // nothing sounds: the knobs are where they are
            self.tick = 0;
        }
        self.clock = self.clock.wrapping_add(1);
        let i = self
            .voices
            .iter()
            .position(|v| v.amp.is_active() && v.note == note)
            .or_else(|| self.voices.iter().position(|v| !v.amp.is_active()))
            .or_else(|| (0..VOICES).filter(|&k| !self.voices[k].held).max_by_key(|&k| self.clock.wrapping_sub(self.voices[k].age)))
            .unwrap_or_else(|| (0..VOICES).max_by_key(|&k| self.clock.wrapping_sub(self.voices[k].age)).unwrap_or(0));
        let v = &mut self.voices[i];
        if !v.amp.is_active() {
            // a fresh note: each voice has its place in the slow swing of the pulse width
            *v = Voice { pwm: (self.clock as f32 * 0.381_966).fract(), ..Voice::idle() };
        }
        // (a voice that is taken goes on from where it is: the envelope rises from its level, with no click)
        (v.note, v.velocity, v.held, v.age) = (note, velocity, true, self.clock);
        v.amp.gate_on();
        v.open.gate_on();
        v.coefs = [SvfCoef::default(); 2];
        self.tick = 0; // its filter is worked out before its first sample
    }

    fn note_off(&mut self, note: u8) {
        for v in self.voices.iter_mut().filter(|v| v.held && v.note == note) {
            v.held = false;
            v.amp.gate_off();
            v.open.gate_off();
        }
    }

    /// Once every [`CONTROL`] samples: the knobs, the envelopes' times and each voice's filter.
    fn control(&mut self) {
        for (n, v) in self.now.iter_mut().zip(self.values) {
            *n += (v - *n) * 0.2;
        }
        let (cutoff, env) = (PARAMS[2].denormalize(self.now[2]), self.now[3]);
        let (attack, release) = (SECONDARY[0].denormalize(self.values[4]), SECONDARY[1].denormalize(self.values[5]));
        for v in self.voices.iter_mut().filter(|v| v.amp.is_active()) {
            (v.amp.attack_ms, v.amp.release_ms) = (attack, release);
            (v.open.attack_ms, v.open.release_ms) = (attack * 1.2, release);
            // half of the keyboard's pitch, and the envelope up to five octaves, more for a hard note
            let keys = 2f32.powf((v.note as f32 - 60.0) / 24.0);
            let hz = (cutoff * keys * 2f32.powf(env * 5.0 * v.open.level() * (0.35 + 0.65 * v.velocity))).min(16_000.0);
            v.coefs = [SvfCoef::new(hz, 1.75), SvfCoef::new(hz, 0.95)];
        }
    }
}

impl InstrumentCartridge for Poly {
    fn info(&self) -> InstrumentInfo {
        InstrumentInfo::new("poly", "Synth")
    }

    fn process(&mut self, output_l: &mut [f32], output_r: &mut [f32], events: &[NoteEvent]) {
        let mut ev = events.iter().peekable();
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
            let (wave, sub, chorus, level) = (self.now[0], self.now[1], self.now[6], self.now[7]);
            let mut sum = 0.0f32;
            let mut any = false;
            for (n, v) in self.voices.iter_mut().enumerate().filter(|(_, v)| v.amp.is_active()) {
                any = true;
                let dt = (midi_to_hz(v.note as f32 + DRIFT[n] / 100.0) * self.bend / SAMPLE_RATE).clamp(1e-5, 0.45);
                let width = 0.5 - 0.22 * (0.5 - 0.5 * (v.pwm * TAU).cos());
                let x = osc(v.phase, v.sub, dt, width, wave, sub);
                v.phase = (v.phase + dt).fract();
                v.sub = (v.sub + dt * 0.5).fract();
                v.pwm = (v.pwm + 0.55 / SAMPLE_RATE).fract();
                v.open.next();
                let amp = v.amp.next() * (0.35 + 0.65 * v.velocity);
                let y = v.filters[0].low(x, &v.coefs[0]);
                sum += v.filters[1].low(y, &v.coefs[1]) * amp;
                if !v.amp.is_active() {
                    v.filters = [Svf::default(); 2];
                }
            }
            if !any && self.quiet >= LINE {
                (*l, *r) = (0.0, 0.0);
                continue;
            }
            self.quiet = if any { 0 } else { self.quiet + 1 };
            // the chorus: one line read at two places that move in opposite directions
            self.line[self.at] = sum;
            self.sweep = (self.sweep + 0.6 / SAMPLE_RATE).fract();
            let tri = 1.0 - 4.0 * (self.sweep - 0.5).abs();
            let read = |ms: f32| {
                let d = ms * 0.001 * SAMPLE_RATE;
                let (whole, frac) = (d as usize, d.fract());
                let a = self.line[(self.at + LINE - whole) % LINE];
                let b = self.line[(self.at + LINE - whole - 1) % LINE];
                a + (b - a) * frac
            };
            let (wl, wr) = (read(4.2 + 1.5 * tri), read(4.2 - 1.5 * tri));
            self.at = (self.at + 1) % LINE;
            let g = level * 0.42;
            let (dry, wet) = (1.0 - 0.35 * chorus, 0.75 * chorus);
            *l = ((sum * dry + wl * wet) * g).tanh();
            *r = ((sum * dry + wr * wet) * g).tanh();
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
        self.line.fill(0.0);
        self.quiet = LINE;
    }

    /// On the left the wave, two turns of it, going by: the ramp of a saw that becomes the steps of a pulse (WAVE, knob 5), with the sub
    /// under it as its own square (SUB, 6), doubled by a shadow on each side (CHORUS). On the right the filter: its curve at rest (CUTOFF,
    /// 7) and, fainter, how far the envelope opens it (ENV, 8); and the envelope of a note under it.
    fn draw_ui(&self, frame: &mut FrameBuffer480x272, _accent_color: Rgb565) {
        use octachrome_gfx::{knob, paint::*, theme};
        let t = theme();
        let v = &self.values;
        let (wx, wy, ww) = (24.0f32, 112.0f32, 208.0f32);
        let width = 0.5 - 0.22 * (0.5 - 0.5 * (ui::clock() * 0.55 * TAU).cos());
        let roll = ui::clock() * 0.12;
        let shape = |dx: f32, dy: f32| -> Vec<(f32, f32)> {
            (0..=104).map(|i| { let u = i as f32 / 104.0; (wx + u * ww + dx, wy + dy - osc((u * 2.0 + roll).fract(), 0.0, 0.02, width, v[0], 0.0) * 34.0) }).collect()
        };
        line_aa(frame, wx, wy, wx + ww, wy, 1.0, t.faint);
        let far = v[6] * 9.0;
        if far > 0.5 {
            path(frame, &shape(far, -far * 0.6), 1.5, false, t.knobs[6].scale(0.45));
            path(frame, &shape(-far, far * 0.6), 1.5, false, t.knobs[6].scale(0.45));
        }
        path(frame, &shape(0.0, 0.0), 3.0, false, knob(4));
        let sub: Vec<(f32, f32)> = (0..=104).map(|i| { let u = i as f32 / 104.0; (wx + u * ww, 188.0 - if (u + roll * 0.5).fract() < 0.5 { 1.0 } else { -1.0 } * 18.0 * v[1]) }).collect();
        path(frame, &sub, 2.0, false, knob(5));
        // the filter
        let (fx, fy, fw, fh) = (262.0f32, 62.0f32, 186.0f32, 66.0f32);
        let curve = |cut: f32| -> Vec<(f32, f32)> {
            (0..=93).map(|i| { let u = i as f32 / 93.0; let r = 2f32.powf((u - cut) * 7.2); let m = 1.0 / ((1.0 - r * r).powi(2) + (0.95 * r).powi(2)).sqrt() / (1.0 + r * r).sqrt(); (fx + u * fw, fy + fh - (m * 0.62).clamp(0.0, 1.0) * fh) }).collect()
        };
        let top = (v[2] + v[3] * 0.69).min(1.0);
        path(frame, &curve(top), 1.5, false, knob(7).scale(0.6));
        path(frame, &curve(v[2]), 2.5, false, knob(6));
        fill_circle(frame, fx + v[2] * fw, fy + fh + 8.0, 3.5, knob(6));
        fill_circle(frame, fx + top * fw, fy + fh + 8.0, 3.5, knob(7));
        ui::draw_adsr(frame, SECONDARY[0].denormalize(v[4]), 1.0, 1.0, SECONDARY[1].denormalize(v[5]), 262, 150, 186, 60, knob(4));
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

    fn plain() -> Poly {
        let mut c = Poly::new();
        for (k, v) in [(0, 0.0), (1, 0.0), (2, 0.8), (3, 0.0), (4, 0.0), (6, 0.0)] {
            c.set_parameter(k, v);
        }
        c
    }
    fn hold(notes: &'static [u8]) -> impl FnMut(usize, &mut dyn InstrumentCartridge) -> Vec<NoteEvent> {
        move |b, _| if b == 0 { notes.iter().map(|&n| NoteEvent::on(0, n, 0.9)).collect() } else { vec![] }
    }

    // F-A45: the poly is in tune over the keyboard, six notes sound at once, SUB adds the octave below, WAVE takes the even harmonics away
    // as it goes to the pulse, and ENV opens the filter as the note begins.
    #[test]
    fn it_is_in_tune_and_its_knobs_do_what_they_say() {
        for note in [36u8, 48, 60, 72, 84] {
            let mut c = plain();
            let x = play(&mut c, 200, |b, _| if b == 0 { vec![NoteEvent::on(0, note, 0.9)] } else { vec![] });
            let off = cents_off(&x[4000..], note);
            assert!(off.abs() <= 5.0, "note {note} is {off} cents away");
        }
        let six = play(&mut plain(), 200, hold(&[48, 52, 55, 59, 62, 66]));
        for n in [48u8, 52, 55, 59, 62, 66] {
            let hz = midi_to_hz(n as f32);
            assert!(power_at(&six[4000..24_000], hz) > 4.0 * power_at(&six[4000..24_000], hz * 1.028), "note {n} of the chord sounds");
        }
        let mut sub = plain();
        sub.set_parameter(1, 1.0);
        let (a, b) = (play(&mut plain(), 120, hold(&[60])), play(&mut sub, 120, hold(&[60])));
        assert!(power_at(&b[4000..], midi_to_hz(48.0)) > 20.0 * power_at(&a[4000..], midi_to_hz(48.0)), "the sub is an octave under");
        let mut env = plain();
        env.set_parameter(2, 0.2);
        let dull = play(&mut env, 60, hold(&[48]));
        let mut env = plain();
        env.set_parameter(2, 0.2);
        env.set_parameter(3, 0.8);
        let open = play(&mut env, 60, hold(&[48]));
        let high = |x: &[f32]| power_at(&x[1000..6000], midi_to_hz(48.0) * 8.0);
        assert!(high(&open) > high(&dull) * 10.0, "the envelope opens the filter");
    }

    // F-A46: the poly does not click (a note taken from a full chord, a release, a lock on the filter) and ends in exact silence.
    #[test]
    fn it_does_not_click_and_ends_in_silence() {
        let mut c = plain();
        c.set_parameter(2, 0.45);
        c.set_parameter(4, 0.15);
        c.set_parameter(5, 0.1);
        c.set_parameter(6, 1.0);
        let x = play(&mut c, 900, |b, c| {
            c.set_parameter(2, if b % 40 < 20 { 0.45 } else { 0.3 });
            match b {
                0..=240 if b % 24 == 0 => vec![NoteEvent::on(7, 48 + (b / 24 * 5 % 24) as u8, 0.9)],
                260 => (0..128).map(|n| NoteEvent::off(3, n)).collect(),
                _ => vec![],
            }
        });
        assert!(rms(&x[6000..30_000]) > 0.02);
        assert!(clicks(&x).is_empty(), "clicks at {:?}", clicks(&x));
        assert!(x[x.len() - 512..].iter().all(|&s| s == 0.0), "exact silence");
    }
}
