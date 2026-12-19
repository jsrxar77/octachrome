//! voice: a formant voice that sings vowels, four notes at once (a small choir).
//!
//! The throat is a sawtooth (the buzz of the vocal cords, with a little noise for breath) and the mouth is three band-pass filters, the
//! **formants**: the three resonances of the vocal tract, whose frequencies are what makes an *a* sound like an *a* and not like an *i*.
//! The VOWEL knob walks from *a* through *e*, *i* and *o* to *u*, moving the three formants; SIZE scales them (a small head, a large one).
//!
//! What it is based on: the formant synthesis of the voice (Klatt and the early speech and singing synthesisers). The three frequencies of
//! each vowel are typical values of an adult male voice (Peterson and Barney, 1952, as tabulated in many synthesis texts). The code is
//! written here from those facts, with a band-limited sawtooth (polyBLEP) and band-pass filters in the topology-preserving
//! state-variable form of Zavalishin's *The Art of VA Filter Design*.

use crate::{
    dsp::{midi_to_hz, Adsr, Scope},
    ui,
};
use octachrome_cartridge::{
    state, FrameBuffer480x272, InstrumentCartridge, InstrumentInfo, NoteEvent, NoteKind, ParamDescriptor, ParamUnit, Rgb565, SAMPLE_RATE,
};
use std::f32::consts::{PI, TAU};

pub const VOICES: usize = 4;
/// The first three formants, in Hz, of *a*, *e*, *i*, *o* and *u* (an adult male voice).
pub const VOWELS: [[f32; 3]; 5] = [[800.0, 1150.0, 2900.0], [400.0, 1600.0, 2700.0], [350.0, 1700.0, 2700.0], [450.0, 800.0, 2830.0], [325.0, 700.0, 2530.0]];
/// How loud each formant is next to the first, and how narrow: the quality factor of each band-pass.
const GAINS: [f32; 3] = [1.0, 0.8, 0.5];
const QS: [f32; 3] = [8.0, 10.0, 12.0];
/// The first formant of each voice is worked out once every this many samples.
const CONTROL: usize = 16;

const PARAMS: [ParamDescriptor; 4] = [
    ParamDescriptor::new("VOWEL", 0.0, ParamUnit::Percent),
    ParamDescriptor::new("SIZE", 0.5, ParamUnit::Percent),
    ParamDescriptor::new("BREATH", 0.1, ParamUnit::Percent),
    ParamDescriptor::new("VIBRATO", 0.35, ParamUnit::Percent),
];
const SECONDARY: [ParamDescriptor; 4] = [
    ParamDescriptor::new("ATTACK", 0.4, ParamUnit::Millis { min: 5.0, max: 2000.0 }),
    ParamDescriptor::new("RELEASE", 0.4, ParamUnit::Millis { min: 20.0, max: 3000.0 }),
    ParamDescriptor::new("CHOIR", 0.4, ParamUnit::Percent),
    ParamDescriptor::new("LEVEL", 0.7, ParamUnit::Percent),
];
const STATE_VERSION: u8 = 1;

/// The three formants, in Hz, for a VOWEL knob position (0 is *a*, 1 is *u*) and a SIZE knob position (the middle is a normal head).
pub fn formants(vowel: f32, size: f32) -> [f32; 3] {
    let pos = vowel.clamp(0.0, 1.0) * 4.0;
    let (i, frac) = ((pos.floor() as usize).min(3), pos - pos.floor().min(3.0));
    let scale = 2f32.powf((size.clamp(0.0, 1.0) - 0.5) * 0.8);
    std::array::from_fn(|k| (VOWELS[i][k] + (VOWELS[i + 1][k] - VOWELS[i][k]) * frac.min(1.0)) * scale)
}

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
struct Band {
    ic1: f32,
    ic2: f32,
}

impl Band {
    /// A band-pass of gain 1 at its centre.
    #[inline]
    fn run(&mut self, x: f32, a1: f32, a2: f32, a3: f32, k: f32) -> f32 {
        let v3 = x - self.ic2;
        let v1 = a1 * self.ic1 + a2 * v3;
        let v2 = self.ic2 + a2 * self.ic1 + a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        v1 * k
    }
}

#[derive(Clone, Copy)]
struct Voice {
    note: u8,
    velocity: f32,
    held: bool,
    age: u32,
    env: Adsr,
    phase: [f32; 2],
    vib: f32,
    bands: [Band; 3],
    /// The first formant of this voice, as the coefficients of its band: never below the note (see `process`).
    first: (f32, f32, f32, f32),
}

impl Voice {
    fn idle() -> Self {
        Self { note: 0, velocity: 1.0, held: false, age: 0, env: Adsr::new(40.0, 100.0, 1.0, 300.0), phase: [0.0; 2], vib: 0.0, bands: [Band::default(); 3], first: (0.0, 0.0, 0.0, 0.0) }
    }
}

pub struct VoiceSynth {
    values: [f32; 8],
    voices: [Voice; VOICES],
    bend: f32,
    clock: u32,
    seed: u32,
    scope: Scope,
}

impl Default for VoiceSynth {
    fn default() -> Self {
        Self::new()
    }
}

impl VoiceSynth {
    pub fn new() -> Self {
        let mut values = [0.0; 8];
        for (i, p) in PARAMS.iter().chain(SECONDARY.iter()).enumerate() {
            values[i] = p.default;
        }
        Self { values, voices: [Voice::idle(); VOICES], bend: 1.0, clock: 0, seed: 0x1234_5678, scope: Scope::new(2) }
    }

    fn val(&self, i: usize) -> f32 {
        if i < 4 {
            PARAMS[i].denormalize(self.values[i])
        } else {
            SECONDARY[i - 4].denormalize(self.values[i])
        }
    }

    fn noise(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.seed >> 8) as f32 / (1u32 << 23) as f32 - 1.0
    }

    fn note_on(&mut self, note: u8, velocity: f32) {
        self.clock = self.clock.wrapping_add(1);
        let i = self
            .voices
            .iter()
            .position(|v| v.env.is_active() && v.note == note)
            .or_else(|| self.voices.iter().position(|v| !v.env.is_active()))
            .unwrap_or_else(|| (0..VOICES).max_by_key(|&k| self.clock.wrapping_sub(self.voices[k].age)).unwrap_or(0));
        let start = (self.noise() * 0.5 + 0.5, self.noise() * 0.5 + 0.5);
        let (attack, release) = (self.val(4), self.val(5));
        let v = &mut self.voices[i];
        *v = Voice { note, velocity, held: true, age: self.clock, phase: [start.0, start.1], ..Voice::idle() };
        v.env.attack_ms = attack;
        v.env.release_ms = release;
        v.env.gate_on();
    }

    fn note_off(&mut self, note: u8) {
        for v in self.voices.iter_mut().filter(|v| v.held && v.note == note) {
            v.held = false;
            v.env.gate_off();
        }
    }
}

impl InstrumentCartridge for VoiceSynth {
    fn info(&self) -> InstrumentInfo {
        InstrumentInfo::new("voice", "Synth")
    }

    fn process(&mut self, output_l: &mut [f32], output_r: &mut [f32], events: &[NoteEvent]) {
        let fm = formants(self.values[0], self.values[1]);
        let breath = self.values[2];
        let vib_depth = self.values[3] * 0.012; // up to about a fifth of a semitone either way
        let choir = self.values[6];
        let (attack, release) = (self.val(4), self.val(5));
        let level = self.values[7] * 2.5;
        for v in self.voices.iter_mut() {
            v.env.attack_ms = attack;
            v.env.release_ms = release;
        }
        // the three band-passes: their coefficients are the same for every voice
        let mut co = [(0.0f32, 0.0f32, 0.0f32, 0.0f32); 3];
        for k in 0..3 {
            let g = (PI * fm[k].min(SAMPLE_RATE * 0.45) / SAMPLE_RATE).tan();
            let kk = 1.0 / QS[k];
            let a1 = 1.0 / (1.0 + g * (g + kk));
            co[k] = (a1, g * a1, g * g * a1, kk);
        }
        let pans: [(f32, f32); VOICES] = std::array::from_fn(|i| {
            let p = [-0.6f32, 0.6, -0.25, 0.25][i] * choir;
            let a = (p + 1.0) * PI / 4.0;
            (a.cos(), a.sin())
        });
        let detune = 1.0 + choir * 0.012;
        let mut ev = events.iter().peekable();
        for (i, (l, r)) in output_l.iter_mut().zip(output_r.iter_mut()).enumerate() {
            while let Some(e) = ev.next_if(|e| e.sample_offset as usize <= i) {
                match e.kind {
                    NoteKind::On => self.note_on(e.note, e.velocity),
                    NoteKind::Off => self.note_off(e.note),
                }
            }
            let (mut sl, mut sr) = (0.0f32, 0.0f32);
            let hiss = self.noise();
            for (n, v) in self.voices.iter_mut().enumerate().filter(|(_, v)| v.env.is_active()) {
                if i % CONTROL == 0 || v.first.3 == 0.0 {
                    // a singer on a high note opens the mouth until the first formant is at the note: below it there is nothing to sound
                    let hz = (midi_to_hz(v.note as f32) * self.bend).max(fm[0]).min(SAMPLE_RATE * 0.45);
                    let (g, kk) = ((PI * hz / SAMPLE_RATE).tan(), 1.0 / QS[0]);
                    let a1 = 1.0 / (1.0 + g * (g + kk));
                    v.first = (a1, g * a1, g * g * a1, kk);
                }
                let amp = v.env.next() * (0.5 + 0.5 * v.velocity);
                v.vib = (v.vib + 5.5 / SAMPLE_RATE).fract();
                let hz = midi_to_hz(v.note as f32) * self.bend * (1.0 + vib_depth * (v.vib * TAU).sin());
                let mut src = 0.0;
                for (k, ratio) in [1.0, detune].iter().enumerate() {
                    let dt = (hz * ratio / SAMPLE_RATE).clamp(1e-5, 0.45);
                    let p = v.phase[k];
                    src += 2.0 * p - 1.0 - poly_blep(p, dt);
                    v.phase[k] = (p + dt).fract();
                }
                src *= 0.5;
                let x = src * (1.0 - 0.6 * breath) + hiss * breath * 0.9;
                let mut y = 0.0;
                for k in 0..3 {
                    let (a1, a2, a3, kk) = if k == 0 { v.first } else { co[k] };
                    y += v.bands[k].run(x, a1, a2, a3, kk) * GAINS[k];
                }
                let y = y * amp;
                sl += y * pans[n].0;
                sr += y * pans[n].1;
            }
            let (ol, or) = ((sl * level * 2.0).tanh(), (sr * level * 2.0).tanh());
            self.scope.push((ol + or) * 0.5);
            *l = ol;
            *r = or;
        }
        // a voice that has finished is let go with clean filters, so that the next note starts from silence
        for v in self.voices.iter_mut().filter(|v| !v.env.is_active()) {
            v.bands = [Band::default(); 3];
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
    }

    /// A mouth: its opening is the first formant (VOWEL, knob 5: tall for an *a*, a slit for an *i* or a *u*) and its width the second
    /// (wide for an *e* or an *i*, narrow for an *o* or a *u*); SIZE (6) makes the whole thing larger or smaller, VIBRATO (8) makes it
    /// tremble. On the right, the spectrum: the three formants as three peaks on a frequency axis, which move as the mouth changes.
    fn draw_ui(&self, frame: &mut FrameBuffer480x272, _accent_color: Rgb565) {
        use octachrome_gfx::{knob, paint::*, theme};
        let t = theme();
        let fm = formants(self.values[0], self.values[1]);
        let wob = 1.0 + (ui::clock() * 5.5).sin() * self.values[3] * 0.05;
        let open = ((fm[0] - 250.0) / 650.0).clamp(0.0, 1.0);
        let wide = ((fm[1] - 600.0) / 1200.0).clamp(0.0, 1.0);
        let (cx, cy) = (118.0f32, 130.0f32);
        let (rx, ry) = ((34.0 + 62.0 * wide) * wob, (8.0 + 58.0 * open) * wob);
        let pts: Vec<(f32, f32)> = (0..=72).map(|i| { let a = i as f32 / 72.0 * TAU; (cx + a.cos() * rx, cy + a.sin() * ry) }).collect();
        path(frame, &pts, 3.0, true, knob(4));
        // the tongue: it rises for the vowels with a high second formant
        let tongue: Vec<(f32, f32)> = (0..=20).map(|i| { let u = i as f32 / 20.0 * 2.0 - 1.0; (cx + u * rx * 0.7, cy + ry * 0.75 - (1.0 - u * u) * ry * (0.2 + 0.5 * wide)) }).collect();
        path(frame, &tongue, 2.0, false, knob(5));
        // the breath: dots round the mouth
        for k in 0..((self.values[2] * 14.0) as usize) {
            let a = k as f32 * 2.399 + ui::clock() * 0.6;
            let r = rx.max(ry) + 12.0 + (k % 5) as f32 * 5.0;
            fill_circle(frame, cx + a.cos() * r, cy + a.sin() * r * 0.8, 2.0, knob(6));
        }
        // the spectrum: three peaks at the formants, on a log axis from 200 Hz to 4 kHz
        let (sx, sy, sw, sh) = (252.0f32, 70.0f32, 200.0f32, 130.0f32);
        let x_of = |hz: f32| sx + ((hz / 200.0).ln() / (4000.0f32 / 200.0).ln()).clamp(0.0, 1.0) * sw;
        let pts: Vec<(f32, f32)> = (0..=100)
            .map(|i| {
                let u = i as f32 / 100.0;
                let hz = 200.0 * (4000.0f32 / 200.0).powf(u);
                let mut m = 0.04;
                for k in 0..3 {
                    let r = (hz / fm[k]).max(1e-3);
                    m += GAINS[k] / (1.0 + ((r - 1.0 / r) * QS[k] * 0.5).powi(2)).sqrt();
                }
                (sx + u * sw, sy + sh - (m / 2.0).min(1.0) * sh)
            })
            .collect();
        path(frame, &pts, 2.0, false, knob(4));
        for k in 0..3 {
            fill_circle(frame, x_of(fm[k]), sy + sh + 8.0, 3.5, knob(4 + k));
        }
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

    fn render(c: &mut VoiceSynth, blocks: usize, first: &[NoteEvent]) -> Vec<f32> {
        let (mut l, mut r) = (vec![0.0f32; MAX_BLOCK], vec![0.0f32; MAX_BLOCK]);
        let mut out = Vec::new();
        for b in 0..blocks {
            c.process(&mut l, &mut r, if b == 0 { first } else { &[] });
            out.extend_from_slice(&l);
        }
        out
    }
    fn power_at(x: &[f32], hz: f32) -> f32 {
        let (mut re, mut im) = (0.0f32, 0.0f32);
        for (i, s) in x.iter().enumerate() {
            let a = 2.0 * PI * hz * i as f32 / SAMPLE_RATE;
            re += s * a.cos();
            im += s * a.sin();
        }
        (re * re + im * im).sqrt() / x.len() as f32
    }
    /// The power in a band, summed at the harmonics of `f0` that fall in it.
    fn band(x: &[f32], f0: f32, lo: f32, hi: f32) -> f32 {
        (1..80).map(|h| f0 * h as f32).filter(|&f| f >= lo && f <= hi).map(|f| power_at(x, f).powi(2)).sum::<f32>()
    }

    fn plain(vowel: f32) -> VoiceSynth {
        let mut c = VoiceSynth::new();
        c.set_parameter(0, vowel);
        c.set_parameter(2, 0.0); // no breath
        c.set_parameter(3, 0.0); // no vibrato
        c.set_parameter(4, 0.0);
        c.set_parameter(6, 0.0); // no choir
        c
    }

    // F-A41: the vowels: an *a* has its energy round 800 Hz (the first formant) and an *i* round 350 Hz and 2.7 kHz; the notes are
    // harmonic at the pitch asked for; a larger SIZE moves the formants down; two notes are two harmonic series.
    #[test]
    fn the_vowel_moves_the_formants() {
        let note = [NoteEvent::on(0, 45, 1.0)]; // A2 = 110 Hz
        let a = render(&mut plain(0.0), 120, &note);
        let i = render(&mut plain(0.5), 120, &note);
        let (wa, wi) = (&a[6000..14_000], &i[6000..14_000]);
        let (a_low, a_mid) = (band(wa, 110.0, 250.0, 450.0), band(wa, 110.0, 650.0, 950.0));
        let (i_low, i_mid, i_high, a_high) = (band(wi, 110.0, 250.0, 450.0), band(wi, 110.0, 650.0, 950.0), band(wi, 110.0, 2500.0, 2900.0), band(wa, 110.0, 2500.0, 2900.0));
        assert!(a_mid > a_low * 2.0, "an a has more at 800 Hz than at 350 Hz: {a_mid} against {a_low}");
        assert!(i_low > i_mid * 2.0, "an i has more at 350 Hz than at 800 Hz: {i_low} against {i_mid}");
        assert!(i_high > 0.0 && a_high > 0.0);
        // harmonic: the energy is at the multiples of the pitch, not between them
        let on = power_at(wa, 880.0) + power_at(wa, 990.0);
        let off = power_at(wa, 935.0) + power_at(wa, 1045.0);
        assert!(on > off * 5.0, "the sound is harmonic at 110 Hz: {on} against {off}");
        // the formants of the knobs: a and u are the two ends, and SIZE scales them
        let (fa, fu) = (formants(0.0, 0.5), formants(1.0, 0.5));
        assert!(fa[0] > 700.0 && fu[0] < 400.0, "a is open, u is closed");
        assert!(formants(0.0, 1.0)[0] > fa[0] && formants(0.0, 0.0)[0] < fa[0], "SIZE moves the formants");
        // two notes: both series
        let two = render(&mut plain(0.0), 120, &[NoteEvent::on(0, 45, 1.0), NoteEvent::on(0, 52, 1.0)]); // 110 and 164.8
        let w = &two[6000..14_000];
        assert!(power_at(w, 825.0) > power_at(w, 850.0) * 3.0 || power_at(w, 824.0) > power_at(w, 850.0) * 3.0, "the second note's harmonics are there");
        assert!(power_at(w, 880.0) > power_at(w, 905.0) * 3.0, "and the first's");
    }

    // F-A42: BREATH adds noise (more energy between the harmonics), the attack makes it rise and the release lets it fall, and with every
    // knob up and four notes it stays bounded and ends in exact silence.
    #[test]
    fn the_breath_the_envelope_and_silence() {
        let note = [NoteEvent::on(0, 45, 1.0)];
        let mut clean = plain(0.0);
        let mut breathy = plain(0.0);
        breathy.set_parameter(2, 1.0);
        let (c, b) = (render(&mut clean, 120, &note), render(&mut breathy, 120, &note));
        let between = |x: &[f32]| power_at(&x[6000..14_000], 935.0) + power_at(&x[6000..14_000], 1045.0);
        assert!(between(&b) > between(&c) * 3.0, "breath fills the gaps between the harmonics");
        let mut slow = plain(0.0);
        slow.set_parameter(4, 0.9);
        let r = render(&mut slow, 80, &note);
        let energy = |x: &[f32]| x.iter().map(|s| s * s).sum::<f32>();
        assert!(energy(&r[..2000]) * 10.0 < energy(&r[r.len() - 2000..]), "the attack takes its time");
        let mut m = VoiceSynth::new();
        for k in 0..8 {
            m.set_parameter(k, 1.0);
        }
        m.set_parameter(5, 0.05);
        let notes: Vec<NoteEvent> = (0..4).map(|k| NoteEvent::on(0, 40 + 4 * k, 1.0)).collect();
        let out = render(&mut m, 100, &notes);
        assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        let offs: Vec<NoteEvent> = (0..4).map(|k| NoteEvent::off(0, 40 + 4 * k)).collect();
        let tail = render(&mut m, 400, &offs);
        assert!(tail[tail.len() - 128..].iter().all(|&s| s == 0.0), "exact silence after the release");
    }
}
