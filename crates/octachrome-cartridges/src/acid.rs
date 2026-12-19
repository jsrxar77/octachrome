//! acid: a monophonic bass and lead with a resonant filter, accent and slide, the squelch of the acid lines of house and techno.
//!
//! One oscillator (a band-limited sawtooth or square) goes through a four-pole low-pass whose cutoff is swept by its own decaying
//! envelope on every note; the resonance makes it squeal. Two things come from the steps: a note that **overlaps the next one** (a long
//! gate) **slides** into it without a new attack (the filter envelope is not struck again), and a **hard note** (velocity over 85 %) is an
//! **accent**: louder, with a deeper and shorter sweep and more resonance.
//!
//! What it is based on: the sound of the Roland TB-303 bass line (1981): a saw or square, a diode-ladder low-pass with a decaying envelope,
//! accent and slide. It is written for Octachrome from that idea, with a different filter (two cascaded state-variable low-passes in the
//! topology-preserving form of Zavalishin's *The Art of VA Filter Design*), so it does not sound identical to the original circuit.

use crate::{
    dsp::{decay_coef, midi_to_hz, Adsr, Scope},
    ui,
};
use octachrome_cartridge::{
    choice_index, state, FrameBuffer480x272, InstrumentCartridge, InstrumentInfo, NoteEvent, NoteKind, ParamDescriptor, ParamUnit, Rgb565,
    SAMPLE_RATE,
};
use std::f32::consts::PI;

const PARAMS: [ParamDescriptor; 4] = [
    ParamDescriptor::new("WAVE", 0.0, ParamUnit::Choice(&["saw", "square"])),
    ParamDescriptor::new("CUTOFF", 0.35, ParamUnit::Hertz { min: 60.0, max: 8000.0 }),
    ParamDescriptor::new("RESONANCE", 0.6, ParamUnit::Percent),
    ParamDescriptor::new("ENV MOD", 0.6, ParamUnit::Percent),
];
const SECONDARY: [ParamDescriptor; 4] = [
    ParamDescriptor::new("DECAY", 0.4, ParamUnit::Millis { min: 30.0, max: 1500.0 }),
    ParamDescriptor::new("ACCENT", 0.6, ParamUnit::Percent),
    ParamDescriptor::new("SLIDE", 0.3, ParamUnit::Millis { min: 5.0, max: 300.0 }),
    ParamDescriptor::new("LEVEL", 0.7, ParamUnit::Percent),
];
const STATE_VERSION: u8 = 1;
const STACK: usize = 8;
/// The filter's coefficients are worked out once every this many samples (the sweep is slow next to it).
const CONTROL: usize = 8;
/// A note this hard is an accent.
pub const ACCENT_VELOCITY: f32 = 0.85;

#[inline]
fn poly_blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let t = t / dt;
        t + t - t * t - 1.0
    } else if t > 1.0 - dt {
        let t = (t - 1.0) / dt;
        t * t + t + t + 1.0
    } else {
        0.0
    }
}

#[derive(Clone, Copy, Default)]
struct Svf {
    ic1: f32,
    ic2: f32,
}

impl Svf {
    #[inline]
    fn low_pass(&mut self, x: f32, a1: f32, a2: f32, a3: f32) -> f32 {
        let v3 = x - self.ic2;
        let v1 = a1 * self.ic1 + a2 * v3;
        let v2 = self.ic2 + a2 * self.ic1 + a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        v2
    }
}

/// The cutoff, in Hz, that the knob, the envelope and the accent ask for: the envelope opens it by up to four octaves.
pub fn swept_cutoff(base_hz: f32, env_mod: f32, env: f32, accent: bool, accent_amount: f32) -> f32 {
    let depth = env_mod * if accent { 1.0 + accent_amount } else { 1.0 };
    (base_hz * 2f32.powf(depth * env * 4.0)).clamp(30.0, 16_000.0)
}

pub struct Acid {
    values: [f32; 8],
    amp: Adsr,
    fenv: f32,
    phase: f32,
    hz: f32,
    target_hz: f32,
    bend: f32,
    velocity: f32,
    accent: bool,
    stack: [u8; STACK],
    stack_len: usize,
    f1: Svf,
    f2: Svf,
    scope: Scope,
}

impl Default for Acid {
    fn default() -> Self {
        Self::new()
    }
}

impl Acid {
    pub fn new() -> Self {
        let mut values = [0.0; 8];
        for (i, p) in PARAMS.iter().chain(SECONDARY.iter()).enumerate() {
            values[i] = p.default;
        }
        Self {
            values,
            amp: Adsr::new(2.0, 100.0, 1.0, 25.0),
            fenv: 0.0,
            phase: 0.0,
            hz: 55.0,
            target_hz: 55.0,
            bend: 1.0,
            velocity: 1.0,
            accent: false,
            stack: [0; STACK],
            stack_len: 0,
            f1: Svf::default(),
            f2: Svf::default(),
            scope: Scope::new(2),
        }
    }

    fn val(&self, i: usize) -> f32 {
        if i < 4 {
            PARAMS[i].denormalize(self.values[i])
        } else {
            SECONDARY[i - 4].denormalize(self.values[i])
        }
    }

    fn note_on(&mut self, note: u8, velocity: f32) {
        self.stack_remove(note);
        if self.stack_len == STACK {
            self.stack.copy_within(1.., 0);
            self.stack_len -= 1;
        }
        self.stack[self.stack_len] = note;
        self.stack_len += 1;
        // a note that starts while the one before still holds slides into it: no new attack, no new sweep
        let slide = self.amp.is_active() && self.stack_len > 1;
        self.target_hz = midi_to_hz(note as f32);
        if !slide {
            self.hz = self.target_hz;
            self.amp.gate_on();
            self.fenv = 1.0;
        }
        self.velocity = velocity;
        self.accent = velocity >= ACCENT_VELOCITY;
    }

    fn note_off(&mut self, note: u8) {
        self.stack_remove(note);
        if self.stack_len == 0 {
            self.amp.gate_off();
        } else {
            self.target_hz = midi_to_hz(self.stack[self.stack_len - 1] as f32);
        }
    }

    fn stack_remove(&mut self, note: u8) {
        if let Some(i) = self.stack[..self.stack_len].iter().position(|&n| n == note) {
            self.stack.copy_within(i + 1..self.stack_len, i);
            self.stack_len -= 1;
        }
    }
}

impl InstrumentCartridge for Acid {
    fn info(&self) -> InstrumentInfo {
        InstrumentInfo::new("acid", "Synth")
    }

    fn process(&mut self, output_l: &mut [f32], output_r: &mut [f32], events: &[NoteEvent]) {
        let square = choice_index(self.values[0], 2) == 1;
        let (base, reso, env_mod) = (self.val(1), self.values[2], self.values[3]);
        let accent_amount = self.values[5];
        let decay_c = decay_coef(self.val(4));
        let glide_c = decay_coef(self.val(6));
        let level = self.values[7];
        let (mut a1, mut a2, mut a3, mut b1, mut b2, mut b3) = (0.0f32, 0.0, 0.0, 0.0f32, 0.0, 0.0);
        let mut ev = events.iter().peekable();
        for (i, (l, r)) in output_l.iter_mut().zip(output_r.iter_mut()).enumerate() {
            while let Some(e) = ev.next_if(|e| e.sample_offset as usize <= i) {
                match e.kind {
                    NoteKind::On => self.note_on(e.note, e.velocity),
                    NoteKind::Off => self.note_off(e.note),
                }
            }
            let s = if self.amp.is_active() {
                self.hz = self.target_hz + (self.hz - self.target_hz) * glide_c;
                self.fenv *= if self.accent { decay_c * decay_c.sqrt().sqrt() } else { decay_c }; // an accent sweeps shorter
                if i % CONTROL == 0 {
                    let fc = swept_cutoff(base, env_mod, self.fenv, self.accent, accent_amount).min(SAMPLE_RATE * 0.45);
                    let g = (PI * fc / SAMPLE_RATE).tan();
                    // the first stage carries the resonance (more of it on an accent), the second is plain
                    let q = (reso + if self.accent { 0.25 * accent_amount } else { 0.0 }).clamp(0.0, 1.0);
                    let k1 = 2.0 * (1.0 - q * 0.93);
                    a1 = 1.0 / (1.0 + g * (g + k1));
                    a2 = g * a1;
                    a3 = g * a2;
                    let k2 = 1.2;
                    b1 = 1.0 / (1.0 + g * (g + k2));
                    b2 = g * b1;
                    b3 = g * b2;
                }
                let gate = self.amp.next();
                let dt = (self.hz * self.bend / SAMPLE_RATE).clamp(1e-5, 0.45);
                let p = self.phase;
                let raw = if square {
                    (if p < 0.5 { 1.0 } else { -1.0 }) + poly_blep(p, dt) - poly_blep((p + 0.5).fract(), dt)
                } else {
                    2.0 * p - 1.0 - poly_blep(p, dt)
                };
                self.phase = (p + dt).fract();
                let y = self.f2.low_pass(self.f1.low_pass(raw, a1, a2, a3), b1, b2, b3);
                let loud = (0.6 + 0.4 * self.velocity) * if self.accent { 1.0 + 0.4 * accent_amount } else { 1.0 };
                (y * 0.8 * gate * loud * level).tanh()
            } else {
                // the filter keeps its state while nothing sounds, and it is let go to exact silence
                self.f1 = Svf::default();
                self.f2 = Svf::default();
                0.0
            };
            self.scope.push(s);
            *l = s;
            *r = s;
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
        self.stack_len = 0;
        self.amp.kill();
        self.f1 = Svf::default();
        self.f2 = Svf::default();
    }

    /// The wave (WAVE, knob 5) as it goes round, and the filter (CUTOFF 6, RESONANCE 7, ENV MOD 8): its curve with a marker at the cutoff
    /// as the envelope moves it (the marker climbs on every note and falls back), the peak at the cutoff growing with the resonance.
    /// Under it the sweep itself, the decay (knob 1 of the second page) as a falling curve.
    fn draw_ui(&self, frame: &mut FrameBuffer480x272, _accent_color: Rgb565) {
        use octachrome_gfx::{knob, paint::*, theme};
        let t = theme();
        let square = choice_index(self.values[0], 2) == 1;
        // the wave, two cycles, standing still
        let (wx, wy, ww, wh) = (24.0f32, 70.0f32, 200.0f32, 110.0f32);
        let mut pts = Vec::new();
        for i in 0..=120 {
            let u = i as f32 / 120.0 * 2.0;
            let p = u.fract();
            let y = if square { if p < 0.5 { 1.0 } else { -1.0 } } else { 2.0 * p - 1.0 };
            pts.push((wx + i as f32 / 120.0 * ww, wy + wh / 2.0 - y * wh * 0.38));
        }
        // a square and a saw jump: draw the jumps as vertical lines
        path(frame, &pts, 2.5, false, knob(0));
        line_aa(frame, wx, wy + wh / 2.0, wx + ww, wy + wh / 2.0, 1.0, t.faint);
        // the filter's curve, with the cutoff marker moved by the envelope
        let (fx, fy, fw, fh) = (256.0f32, 62.0f32, 196.0f32, 70.0f32);
        let cutoff_knob = self.values[1];
        let swept = {
            let hz = swept_cutoff(self.val(1), self.values[3], self.fenv, self.accent, self.values[5]);
            ((hz / 60.0).ln() / (8000.0f32 / 60.0).ln()).clamp(0.0, 1.0)
        };
        let q = 0.5 + self.values[2] * 6.0;
        let pts: Vec<(f32, f32)> = (0..=(fw as i32 / 2))
            .map(|i| {
                let u = i as f32 * 2.0 / fw;
                let r = (u / swept.max(0.02)).max(0.001);
                let mag = 1.0 / ((1.0 - r * r).powi(2) + (r / q).powi(2)).sqrt();
                let y = (0.1 + 0.4 * mag.min(2.4)).clamp(0.0, 1.0);
                (fx + i as f32 * 2.0, fy + fh - y * fh)
            })
            .collect();
        path(frame, &pts, 2.0, false, knob(1));
        fill_circle(frame, fx + swept * fw, fy + 4.0, 4.0, knob(2));
        let _ = cutoff_knob;
        // the sweep: how the cutoff falls after a note
        let (sx, sy, sw, sh) = (256.0f32, 150.0f32, 196.0f32, 60.0f32);
        ui::draw_curve(frame, |u| (-u * (6.0 - self.values[4] * 4.0)).exp() * (0.15 + 0.85 * self.values[3]), sx as i32, sy as i32, sw as i32, sh as i32, 2, knob(3));
        line_aa(frame, sx, sy + sh, sx + sw, sy + sh, 1.0, t.faint);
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
    use octachrome_cartridge::MAX_BLOCK;

    fn render(c: &mut Acid, blocks: usize, first: &[NoteEvent]) -> Vec<f32> {
        let (mut l, mut r) = (vec![0.0f32; MAX_BLOCK], vec![0.0f32; MAX_BLOCK]);
        let mut out = Vec::new();
        for b in 0..blocks {
            c.process(&mut l, &mut r, if b == 0 { first } else { &[] });
            out.extend_from_slice(&l);
        }
        out
    }
    fn rate(x: &[f32]) -> f32 {
        x.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count() as f32 * SAMPLE_RATE / x.len() as f32
    }
    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    // F-A37: acid plays the note asked for (saw and square), the filter sweeps with every note (it is duller late than early), a hard
    // note is an accent (louder), and with everything up the output stays bounded and then is exact silence.
    #[test]
    fn acid_plays_the_pitch_sweeps_and_accents() {
        for wave in [0.0, 1.0] {
            let mut c = Acid::new();
            c.set_parameter(0, wave);
            c.set_parameter(1, 1.0); // open
            c.set_parameter(2, 0.0);
            c.set_parameter(3, 0.0);
            let out = render(&mut c, 120, &[NoteEvent::on(0, 45, 0.7)]); // A2 = 110 Hz
            assert!((rate(&out[4800..]) - 110.0).abs() < 3.0, "wave {wave}: {} Hz", rate(&out[4800..]));
        }
        // the sweep: closed cutoff, the envelope opens it, and it falls back: the first part is brighter than the last
        let highs = |x: &[f32]| x.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum::<f32>() / x.len() as f32;
        let mut c = Acid::new();
        c.set_parameter(1, 0.2);
        c.set_parameter(3, 1.0);
        c.set_parameter(4, 0.5);
        let out = render(&mut c, 160, &[NoteEvent::on(0, 36, 0.7)]);
        assert!(highs(&out[200..2200]) > highs(&out[16_000..18_000]) * 2.0, "the sweep closes after the note starts");
        // the accent
        let (mut soft, mut hard) = (Acid::new(), Acid::new());
        let s = render(&mut soft, 60, &[NoteEvent::on(0, 40, 0.6)]);
        let h = render(&mut hard, 60, &[NoteEvent::on(0, 40, 0.95)]);
        assert!(rms(&h[1000..4000]) > rms(&s[1000..4000]) * 1.15, "a hard note is louder: {} against {}", rms(&h[1000..4000]), rms(&s[1000..4000]));
        // everything up: bounded; then silence
        let mut m = Acid::new();
        for i in 0..8 {
            m.set_parameter(i, 1.0);
        }
        m.set_parameter(0, 0.0);
        let out = render(&mut m, 100, &[NoteEvent::on(0, 28, 1.0)]);
        assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        let mut q = Acid::new();
        render(&mut q, 10, &[NoteEvent::on(0, 40, 0.8)]);
        let tail = render(&mut q, 60, &[NoteEvent::off(0, 40)]);
        assert!(tail[tail.len() - 128..].iter().all(|&s| s == 0.0), "exact silence after the release");
    }

    // F-A38: a note that starts while the one before still holds slides into it (the pitch travels, the sweep is not struck again), and a
    // note that starts after it is let go does not slide.
    #[test]
    fn acid_slides_between_overlapping_notes() {
        let pitch_at = |x: &[f32]| rate(x);
        let mut c = Acid::new();
        c.set_parameter(1, 1.0);
        c.set_parameter(2, 0.0);
        c.set_parameter(3, 0.0);
        c.set_parameter(6, 0.8); // a slow slide
        render(&mut c, 40, &[NoteEvent::on(0, 36, 0.7)]); // 65 Hz
        // the second note while the first is held: 36 -> 48 (an octave up)
        let out = render(&mut c, 80, &[NoteEvent::on(0, 48, 0.7)]);
        let early = pitch_at(&out[0..1500]);
        let late = pitch_at(&out[out.len() - 3000..]);
        assert!(early < 110.0 && late > 120.0, "it travels up: {early} Hz then {late} Hz");
        // no slide when the first was let go
        let mut d = Acid::new();
        d.set_parameter(1, 1.0);
        d.set_parameter(2, 0.0);
        d.set_parameter(3, 0.0);
        d.set_parameter(6, 0.8);
        render(&mut d, 20, &[NoteEvent::on(0, 36, 0.7)]);
        render(&mut d, 400, &[NoteEvent::off(0, 36)]);
        let out = render(&mut d, 60, &[NoteEvent::on(0, 48, 0.7)]);
        assert!((pitch_at(&out[1500..9000]) - 130.8).abs() < 8.0, "it starts on its own pitch: {}", pitch_at(&out[1500..9000]));
    }
}
