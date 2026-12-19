//! pad: a polyphonic supersaw, the thick, wide sound of trance and house chords and leads.
//!
//! Each note is seven sawtooth oscillators, one in the centre and three tuned a little above and three a little below it, all running
//! free (they start at unrelated phases, so they never line up), which makes the slow shimmer of a supersaw. The sum goes through a
//! low-pass filter with resonance, and an envelope (attack and release) shapes each note. Six notes can sound at once.
//!
//! What it is based on: the published analysis of the supersaw oscillator of the Roland JP-8000 (Adam Szabo, *How to Emulate the Super
//! Saw*, KTH, 2010): the seven detune offsets and the two level curves of the centre and side saws are numbers measured there; the
//! code is written here from those facts, with its own band-limited sawtooth (polyBLEP) and filter (a state-variable filter in the
//! topology-preserving form of Zavalishin's *The Art of VA Filter Design*).

use crate::{
    dsp::{midi_to_hz, Adsr, Scope},
    ui,
};
use octachrome_cartridge::{
    state, FrameBuffer480x272, InstrumentCartridge, InstrumentInfo, NoteEvent, NoteKind, ParamDescriptor, ParamUnit, Rgb565, SAMPLE_RATE,
};
use std::f32::consts::PI;

pub const SAWS: usize = 7;
pub const VOICES: usize = 6;

/// Where each of the seven saws sits, as a fraction of the note's frequency at full detune (measured on the JP-8000).
pub const OFFSETS: [f32; SAWS] = [-0.110_023_13, -0.062_884_39, -0.019_523_56, 0.0, 0.019_912_21, 0.062_165_38, 0.107_452_42];

const PARAMS: [ParamDescriptor; 4] = [
    ParamDescriptor::new("DETUNE", 0.45, ParamUnit::Percent),
    ParamDescriptor::new("MIX", 0.55, ParamUnit::Percent),
    ParamDescriptor::new("CUTOFF", 0.72, ParamUnit::Hertz { min: 100.0, max: 16_000.0 }),
    ParamDescriptor::new("RESONANCE", 0.15, ParamUnit::Percent),
];
const SECONDARY: [ParamDescriptor; 4] = [
    ParamDescriptor::new("ATTACK", 0.35, ParamUnit::Millis { min: 2.0, max: 4000.0 }),
    ParamDescriptor::new("RELEASE", 0.45, ParamUnit::Millis { min: 20.0, max: 4000.0 }),
    ParamDescriptor::new("SPREAD", 0.7, ParamUnit::Percent),
    ParamDescriptor::new("LEVEL", 0.7, ParamUnit::Percent),
];
const STATE_VERSION: u8 = 1;

/// How much of the measured spread the knob reaches: the whole of it is almost two semitones each way, which is out of tune, not wide.
pub const MAX_DETUNE: f32 = 0.35;
/// The filter's coefficients are worked out once every this many samples.
const CONTROL: usize = 16;

/// How far the side saws are from the centre for a DETUNE knob position, as a share of [`OFFSETS`]: about 19 cents at the middle of the
/// knob and 65 at its end, so that the pad shimmers and stays in tune.
pub fn detune_scale(knob: f32) -> f32 {
    knob.clamp(0.0, 1.0).powf(1.8) * MAX_DETUNE
}

/// The levels of the centre saw and of each side saw for a MIX knob position (the two curves measured on the JP-8000).
pub fn mix_gains(knob: f32) -> (f32, f32) {
    let x = knob.clamp(0.0, 1.0);
    (-0.55366 * x + 0.99785, -0.73764 * x * x + 1.2841 * x + 0.044372)
}

/// The correction that takes the aliasing out of a naive sawtooth's jump.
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

/// A two-pole low-pass in the topology-preserving form: it stays stable and keeps its tuning when the cutoff moves.
#[derive(Clone, Copy, Default)]
struct Filter {
    ic1: f32,
    ic2: f32,
}

impl Filter {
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

#[derive(Clone, Copy)]
struct Voice {
    note: u8,
    velocity: f32,
    held: bool,
    age: u32,
    env: Adsr,
    phase: [f32; SAWS],
}

impl Voice {
    fn idle() -> Self {
        Self { note: 0, velocity: 1.0, held: false, age: 0, env: Adsr::new(10.0, 100.0, 1.0, 400.0), phase: [0.0; SAWS] }
    }
}

pub struct SuperPad {
    values: [f32; 8],
    voices: [Voice; VOICES],
    left: Filter,
    right: Filter,
    /// How open the filter is, 0..=1: it follows the loudest note, so that a note opens as it swells and closes as it goes.
    open: f32,
    /// The pitch wheel as a ratio of frequency (1 is centre).
    bend: f32,
    /// For the phases that every new note starts from: a note never starts with its saws lined up.
    seed: u32,
    clock: u32,
    scope: Scope,
}

impl Default for SuperPad {
    fn default() -> Self {
        Self::new()
    }
}

impl SuperPad {
    pub fn new() -> Self {
        let mut values = [0.0; 8];
        for (i, p) in PARAMS.iter().chain(SECONDARY.iter()).enumerate() {
            values[i] = p.default;
        }
        Self { values, voices: [Voice::idle(); VOICES], left: Filter::default(), right: Filter::default(), open: 0.0, bend: 1.0, seed: 0x9E37_79B9, clock: 0, scope: Scope::new(2) }
    }

    fn val(&self, i: usize) -> f32 {
        if i < 4 {
            PARAMS[i].denormalize(self.values[i])
        } else {
            SECONDARY[i - 4].denormalize(self.values[i])
        }
    }

    fn random(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.seed >> 8) as f32 / (1u32 << 24) as f32
    }

    fn note_on(&mut self, note: u8, velocity: f32) {
        self.clock = self.clock.wrapping_add(1);
        // the same note again takes its own voice; else a free one; else the one that has sounded the longest
        let i = self
            .voices
            .iter()
            .position(|v| v.env.is_active() && v.note == note)
            .or_else(|| self.voices.iter().position(|v| !v.env.is_active()))
            .unwrap_or_else(|| (0..VOICES).min_by_key(|&k| self.clock.wrapping_sub(self.voices[k].age).wrapping_neg()).unwrap_or(0));
        let mut phase = [0.0; SAWS];
        for p in phase.iter_mut() {
            *p = self.random();
        }
        let v = &mut self.voices[i];
        v.note = note;
        v.velocity = velocity;
        v.held = true;
        v.age = self.clock;
        v.phase = phase;
        v.env.kill();
        v.env.gate_on();
    }

    fn note_off(&mut self, note: u8) {
        for v in self.voices.iter_mut().filter(|v| v.held && v.note == note) {
            v.held = false;
            v.env.gate_off();
        }
    }
}

impl InstrumentCartridge for SuperPad {
    fn info(&self) -> InstrumentInfo {
        InstrumentInfo::new("pad", "Synth")
    }

    fn process(&mut self, output_l: &mut [f32], output_r: &mut [f32], events: &[NoteEvent]) {
        let scale = detune_scale(self.values[0]);
        let (centre, side) = mix_gains(self.values[1]);
        let gains: [f32; SAWS] = std::array::from_fn(|k| if k == 3 { centre } else { side });
        // the saws from the lowest to the highest are spread from the left to the right, with the power kept even
        let spread = self.values[6];
        let pans: [(f32, f32); SAWS] = std::array::from_fn(|k| {
            let p = (k as f32 / (SAWS - 1) as f32 * 2.0 - 1.0) * spread; // -spread..spread
            let a = (p + 1.0) * PI / 4.0;
            (a.cos(), a.sin())
        });
        let level = self.values[7] * 0.5;
        let (attack, release) = (self.val(4), self.val(5));
        for v in self.voices.iter_mut() {
            v.env.attack_ms = attack;
            v.env.release_ms = release;
        }
        // the filter: the cutoff, and what the resonance asks of its damping (never so low that it rings out of control)
        let fc = self.val(2).clamp(20.0, SAMPLE_RATE * 0.45);
        let k = 2.0 * (1.0 - self.values[3] * 0.88);
        let (mut a1, mut a2, mut a3) = (0.0f32, 0.0f32, 0.0f32);
        let mut ev = events.iter().peekable();
        for (i, (l, r)) in output_l.iter_mut().zip(output_r.iter_mut()).enumerate() {
            while let Some(e) = ev.next_if(|e| e.sample_offset as usize <= i) {
                match e.kind {
                    NoteKind::On => self.note_on(e.note, e.velocity),
                    NoteKind::Off => self.note_off(e.note),
                }
            }
            if i % CONTROL == 0 {
                // two octaves below CUTOFF when a note begins, at CUTOFF when it is all the way up
                let g = (PI * (fc * 2f32.powf(-2.0 * (1.0 - self.open))).max(20.0) / SAMPLE_RATE).tan();
                a1 = 1.0 / (1.0 + g * (g + k));
                (a2, a3) = (g * a1, g * g * a1);
            }
            let (mut sl, mut sr) = (0.0f32, 0.0f32);
            let mut any = false;
            let mut loudest = 0.0f32;
            for v in self.voices.iter_mut().filter(|v| v.env.is_active()) {
                any = true;
                let env = v.env.next();
                loudest = loudest.max(env);
                let amp = env * v.velocity;
                let hz = midi_to_hz(v.note as f32) * self.bend;
                for k in 0..SAWS {
                    let dt = (hz * (1.0 + OFFSETS[k] * scale) / SAMPLE_RATE).clamp(1e-5, 0.45);
                    let p = v.phase[k];
                    let saw = 2.0 * p - 1.0 - poly_blep(p, dt);
                    v.phase[k] = (p + dt).fract();
                    let s = saw * gains[k] * amp;
                    sl += s * pans[k].0;
                    sr += s * pans[k].1;
                }
            }
            self.open += (loudest - self.open) * 0.002; // (about 10 ms: no zipper when a voice is taken)
            let (fl, fr) = if any || self.left.ic1 != 0.0 || self.left.ic2 != 0.0 || self.right.ic1 != 0.0 || self.right.ic2 != 0.0 {
                let fl = self.left.low_pass(sl, a1, a2, a3);
                let fr = self.right.low_pass(sr, a1, a2, a3);
                // the filter keeps ringing for a moment after the last note: let it go to exact silence
                if !any && fl.abs() < 1e-7 && fr.abs() < 1e-7 {
                    self.left = Filter::default();
                    self.right = Filter::default();
                    (0.0, 0.0)
                } else {
                    (fl, fr)
                }
            } else {
                (0.0, 0.0)
            };
            // a soft ceiling: a full chord with the resonance up cannot go over it
            let (ol, or) = ((fl * level).tanh(), (fr * level).tanh());
            self.scope.push((ol + or) * 0.5);
            *l = ol;
            *r = or;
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
        for v in self.voices.iter_mut() {
            v.held = false;
            v.env.kill();
        }
        self.left = Filter::default();
        self.right = Filter::default();
    }

    /// The seven saws as seven ramps standing side by side: how far apart they are is DETUNE (knob 5, its colour), how tall each is its
    /// level, MIX (knob 6): the one in the middle against the six around it. A dot climbs each ramp at that saw's own speed, so you
    /// see them drift apart and come together, which is the shimmer. On the right, the filter's curve (CUTOFF and RESONANCE) and the
    /// envelope of a note (ATTACK and RELEASE).
    fn draw_ui(&self, frame: &mut FrameBuffer480x272, _accent_color: Rgb565) {
        use octachrome_gfx::{knob, paint::*, theme};
        let t = theme();
        let scale = detune_scale(self.values[0]);
        let (centre, side) = mix_gains(self.values[1]);
        let (cx, base) = (140.0f32, 196.0f32);
        let clock = ui::clock();
        for k in 0..SAWS {
            let off = OFFSETS[k] * scale;
            // the spacing on the screen is the detune: a few pixels apart when it is nothing, wide when it is all the way up
            let x = cx + OFFSETS[k] / 0.11 * (14.0 + 84.0 * scale / MAX_DETUNE);
            let gain = if k == 3 { centre } else { side };
            let h = 28.0 + gain.min(1.2) * 80.0;
            let colour = if k == 3 { knob(1) } else { knob(0) };
            // the ramp of one saw: it climbs and falls back
            line_aa(frame, x - 5.0, base, x + 5.0, base - h, 2.5, colour);
            line_aa(frame, x + 5.0, base - h, x + 5.0, base, 1.5, colour.scale(0.45));
            // the dot: this saw's own phase, which drifts against the others
            let ph = (clock * 0.45 * (1.0 + off * 17.0) + k as f32 * 0.37).fract();
            fill_circle(frame, x - 5.0 + 10.0 * ph, base - h * ph, 3.0, t.fg);
        }
        line_aa(frame, 24.0, base, 232.0, base, 1.0, t.faint);
        // the filter's curve: a low-pass with a peak at the cutoff that grows with the resonance
        let (fx, fy, fw, fh) = (262i32, 62i32, 186i32, 64i32);
        let cutoff = self.values[2];
        let q = 0.5 + self.values[3] * 5.0;
        ui::draw_curve(
            frame,
            |u| {
                // u is the frequency on a log axis; the knee is at `cutoff`
                let r = (u / cutoff.max(0.02)).max(0.001);
                let mag = 1.0 / ((1.0 - r * r).powi(2) + (r / q).powi(2)).sqrt();
                0.1 + 0.42 * mag.min(2.2)
            },
            fx,
            fy,
            fw,
            fh,
            2,
            knob(2),
        );
        fill_circle(frame, fx as f32 + cutoff * fw as f32, fy as f32 + 4.0, 3.5, knob(3));
        // the envelope of a note
        ui::draw_adsr(frame, self.val(4), 1.0, 1.0, self.val(5), 262, 146, 186, 64, knob(4));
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

    fn render(c: &mut SuperPad, blocks: usize, first: &[NoteEvent]) -> Vec<f32> {
        let (mut l, mut r) = (vec![0.0f32; MAX_BLOCK], vec![0.0f32; MAX_BLOCK]);
        let mut out = Vec::new();
        for b in 0..blocks {
            c.process(&mut l, &mut r, if b == 0 { first } else { &[] });
            out.extend_from_slice(&l);
        }
        out
    }

    /// The strongest frequency, by correlating with sines on a fine grid (enough for a test).
    fn spectrum(x: &[f32], lo: f32, hi: f32, step: f32) -> Vec<(f32, f32)> {
        let mut v = Vec::new();
        let mut f = lo;
        while f <= hi {
            let (mut re, mut im) = (0.0f32, 0.0f32);
            for (i, s) in x.iter().enumerate() {
                let a = 2.0 * PI * f * i as f32 / SAMPLE_RATE;
                re += s * a.cos();
                im += s * a.sin();
            }
            v.push((f, (re * re + im * im).sqrt()));
            f += step;
        }
        v
    }

    // F-A35: the pad is a supersaw: with DETUNE at nothing it is one pitch, with it up the energy spreads over the seven saws around
    // that pitch; the note is the one asked for; and it is polyphonic (a chord has its three pitches).
    #[test]
    fn the_pad_is_seven_saws_that_spread_with_detune() {
        let note = [NoteEvent::on(0, 57, 1.0)]; // A3 = 220 Hz
        let mut c = SuperPad::new();
        c.set_parameter(0, 0.0);
        c.set_parameter(2, 0.9);
        c.set_parameter(4, 0.0);
        let out = render(&mut c, 160, &note);
        let sp = spectrum(&out[8000..16000], 200.0, 240.0, 2.0);
        let peak = sp.iter().cloned().fold((0.0, 0.0), |m, x| if x.1 > m.1 { x } else { m });
        assert!((peak.0 - 220.0).abs() <= 3.0, "with no detune the pitch is the note: {} Hz", peak.0);
        // wide: the same note spreads
        let mut w = SuperPad::new();
        w.set_parameter(0, 1.0);
        w.set_parameter(2, 0.9);
        w.set_parameter(4, 0.0);
        let wide = render(&mut w, 160, &note);
        let at = |sp: &[(f32, f32)], lo: f32, hi: f32| sp.iter().filter(|p| p.0 >= lo && p.0 <= hi).map(|p| p.1).sum::<f32>();
        let sp_w = spectrum(&wide[8000..16000], 190.0, 250.0, 2.0);
        let (near_n, near_w) = (at(&sp, 217.0, 223.0) / at(&sp, 200.0, 240.0), at(&sp_w, 217.0, 223.0) / at(&sp_w, 190.0, 250.0));
        assert!(near_n > 0.5 && near_w < near_n * 0.75, "narrow keeps its energy at the pitch ({near_n:.2}), wide spreads it ({near_w:.2})");
        // a chord: three pitches
        let mut ch = SuperPad::new();
        ch.set_parameter(0, 0.0);
        ch.set_parameter(2, 0.9);
        ch.set_parameter(4, 0.0);
        let chord = render(&mut ch, 160, &[NoteEvent::on(0, 57, 1.0), NoteEvent::on(0, 61, 1.0), NoteEvent::on(0, 64, 1.0)]);
        let sp_c = spectrum(&chord[8000..16000], 200.0, 340.0, 2.0);
        for hz in [220.0, 277.2, 329.6] {
            let near = sp_c.iter().filter(|p| (p.0 - hz).abs() <= 4.0).map(|p| p.1).fold(0.0, f32::max);
            let far = sp_c.iter().filter(|p| (p.0 - hz).abs() > 10.0 && (p.0 - 220.0).abs() > 10.0 && (p.0 - 277.2).abs() > 10.0 && (p.0 - 329.6).abs() > 10.0).map(|p| p.1).fold(0.0, f32::max);
            assert!(near > far * 2.0, "the chord has {hz} Hz: {near} against {far}");
        }
    }

    // F-A36: CUTOFF closes the sound (the highs go), RESONANCE is bounded, the attack makes it rise and the release lets it fall, and it
    // is exactly silent when nothing plays.
    #[test]
    fn the_filter_the_envelope_and_silence() {
        let note = [NoteEvent::on(0, 60, 1.0)];
        let energy = |x: &[f32]| x.iter().map(|s| s * s).sum::<f32>();
        let highs = |x: &[f32]| x.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum::<f32>();
        let (mut open, mut shut) = (SuperPad::new(), SuperPad::new());
        for c in [&mut open, &mut shut] {
            c.set_parameter(4, 0.0);
        }
        open.set_parameter(2, 1.0);
        shut.set_parameter(2, 0.2);
        let (o, s) = (render(&mut open, 100, &note), render(&mut shut, 100, &note));
        assert!(highs(&o[6000..12000]) > highs(&s[6000..12000]) * 20.0, "closing the cutoff takes the highs away");
        assert!(energy(&s[6000..12000]) > 0.0);
        // resonance all the way up and a full chord stays under the ceiling
        let mut r = SuperPad::new();
        for i in 0..8 {
            r.set_parameter(i, 1.0);
        }
        let out = render(&mut r, 100, &[NoteEvent::on(0, 36, 1.0), NoteEvent::on(0, 40, 1.0), NoteEvent::on(0, 43, 1.0), NoteEvent::on(0, 48, 1.0)]);
        assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        // a slow attack rises, and the release lets it go
        let mut a = SuperPad::new();
        a.set_parameter(4, 0.8);
        let rise = render(&mut a, 60, &note);
        assert!(energy(&rise[..2000]) * 10.0 < energy(&rise[rise.len() - 2000..]), "the attack takes its time");
        let mut f = SuperPad::new();
        f.set_parameter(4, 0.0);
        f.set_parameter(5, 0.1);
        render(&mut f, 40, &note);
        let fall = render(&mut f, 120, &[NoteEvent::off(0, 60)]);
        assert!(fall[fall.len() - 128..].iter().all(|&s| s == 0.0), "after the release there is exact silence");
    }
}
