//! keys: a polyphonic keyboard with two models, a drawbar organ and an electric piano with tines.
//!
//! **organ**: nine sine partials at the pitches of the nine drawbars of a tonewheel organ (16', 5⅓', 8', 4', 2⅔', 2', 1⅗', 1⅓', 1'),
//! mixed by TONE from a soft flute registration to a full one, with a **percussion** click (a quickly decaying third harmonic) at the
//! start of every note, held for as long as the key is down.
//! **tines**: two-operator FM in the manner of the electric pianos of the 1970s and 80s: a carrier that a modulator of the same pitch
//! bends by an amount that fades as the note rings (the bark of a hard note turning into a mellow bell), and a high "tine" partial
//! that pings at the start. The note decays by itself, as a struck tine does.
//!
//! What it is based on: the Hammond tonewheel organ (drawbars and key percussion) and the Rhodes and DX7-style electric pianos. It is
//! written for Octachrome from those ideas, with no other code in it, so it points at those sounds without copying any circuit.

use crate::{
    dsp::{decay_coef, midi_to_hz, Scope},
    ui,
};
use octachrome_cartridge::{
    choice_index, state, FrameBuffer480x272, InstrumentCartridge, InstrumentInfo, NoteEvent, NoteKind, ParamDescriptor, ParamUnit, Rgb565,
    SAMPLE_RATE,
};
use std::f32::consts::TAU;

pub const VOICES: usize = 8;
const PARTIALS: usize = 9;
/// The pitch of each drawbar as a multiple of the key's: 16', 5⅓', 8', 4', 2⅔', 2', 1⅗', 1⅓', 1'.
pub const RATIOS: [f32; PARTIALS] = [0.5, 1.5, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0];
/// The registration of a soft, flute-like sound (8' and a little 4') and of a full one (all of them), that TONE goes between.
const SOFT: [f32; PARTIALS] = [0.0, 0.0, 1.0, 0.3, 0.0, 0.0, 0.0, 0.0, 0.0];
const FULL: [f32; PARTIALS] = [0.8, 0.3, 1.0, 0.9, 0.7, 0.8, 0.5, 0.4, 0.6];

const PARAMS: [ParamDescriptor; 4] = [
    ParamDescriptor::new("MODEL", 0.0, ParamUnit::Choice(&["organ", "tines"])),
    ParamDescriptor::new("TONE", 0.5, ParamUnit::Percent),
    ParamDescriptor::new("PERC", 0.3, ParamUnit::Percent),
    ParamDescriptor::new("DRIVE", 0.15, ParamUnit::Percent),
];
const SECONDARY: [ParamDescriptor; 4] = [
    ParamDescriptor::new("DECAY", 0.55, ParamUnit::Millis { min: 200.0, max: 6000.0 }),
    ParamDescriptor::new("RELEASE", 0.3, ParamUnit::Millis { min: 10.0, max: 1500.0 }),
    ParamDescriptor::new("ROTARY", 0.4, ParamUnit::Percent),
    ParamDescriptor::new("LEVEL", 0.7, ParamUnit::Percent),
];
const STATE_VERSION: u8 = 1;

/// The level of each drawbar for a TONE knob position.
pub fn registration(tone: f32) -> [f32; PARTIALS] {
    let t = tone.clamp(0.0, 1.0);
    std::array::from_fn(|k| SOFT[k] + (FULL[k] - SOFT[k]) * t)
}

#[derive(Clone, Copy)]
struct Voice {
    note: u8,
    velocity: f32,
    held: bool,
    active: bool,
    age: u32,
    /// Rises on a key down and falls on a key up.
    gate: f32,
    /// The tines' own decay, and the fast ones: the bark (the modulation) and the ping (the tine partial) and the organ's percussion.
    natural: f32,
    bark: f32,
    ping: f32,
    phase: [f32; PARTIALS + 1],
}

impl Voice {
    fn idle() -> Self {
        Self { note: 0, velocity: 1.0, held: false, active: false, age: 0, gate: 0.0, natural: 1.0, bark: 1.0, ping: 1.0, phase: [0.0; PARTIALS + 1] }
    }
}

pub struct Keys {
    values: [f32; 8],
    voices: [Voice; VOICES],
    bend: f32,
    clock: u32,
    lfo: f32,
    scope: Scope,
}

impl Default for Keys {
    fn default() -> Self {
        Self::new()
    }
}

impl Keys {
    pub fn new() -> Self {
        let mut values = [0.0; 8];
        for (i, p) in PARAMS.iter().chain(SECONDARY.iter()).enumerate() {
            values[i] = p.default;
        }
        Self { values, voices: [Voice::idle(); VOICES], bend: 1.0, clock: 0, lfo: 0.0, scope: Scope::new(2) }
    }

    fn val(&self, i: usize) -> f32 {
        if i < 4 {
            PARAMS[i].denormalize(self.values[i])
        } else {
            SECONDARY[i - 4].denormalize(self.values[i])
        }
    }

    fn note_on(&mut self, note: u8, velocity: f32) {
        self.clock = self.clock.wrapping_add(1);
        let i = self
            .voices
            .iter()
            .position(|v| v.active && v.note == note)
            .or_else(|| self.voices.iter().position(|v| !v.active))
            .unwrap_or_else(|| (0..VOICES).max_by_key(|&k| self.clock.wrapping_sub(self.voices[k].age)).unwrap_or(0));
        let v = &mut self.voices[i];
        *v = Voice { note, velocity, held: true, active: true, age: self.clock, ..Voice::idle() };
    }

    fn note_off(&mut self, note: u8) {
        for v in self.voices.iter_mut().filter(|v| v.held && v.note == note) {
            v.held = false;
        }
    }
}

impl InstrumentCartridge for Keys {
    fn info(&self) -> InstrumentInfo {
        InstrumentInfo::new("keys", "Synth")
    }

    fn process(&mut self, output_l: &mut [f32], output_r: &mut [f32], events: &[NoteEvent]) {
        let tines = choice_index(self.values[0], 2) == 1;
        let tone = self.values[1];
        let perc = self.values[2];
        let drive = 1.0 + 4.0 * self.values[3];
        let decay_ms = self.val(4);
        let natural_c = decay_coef(decay_ms);
        // the percussion and the ping are short, the bark lasts about a fifth of the note
        let perc_c = decay_coef((decay_ms * 0.1).clamp(30.0, 600.0));
        let ping_c = decay_coef(70.0);
        let bark_c = decay_coef(decay_ms * 0.22);
        let release_c = decay_coef(self.val(5));
        let attack = 1.0 / (0.003 * SAMPLE_RATE);
        let rotary = self.values[6];
        let lfo_step = 5.5 / SAMPLE_RATE;
        let level = self.values[7] * 0.35;
        let reg = registration(tone);
        let reg_sum: f32 = reg.iter().sum::<f32>().max(1e-3);
        let mut ev = events.iter().peekable();
        for (i, (l, r)) in output_l.iter_mut().zip(output_r.iter_mut()).enumerate() {
            while let Some(e) = ev.next_if(|e| e.sample_offset as usize <= i) {
                match e.kind {
                    NoteKind::On => self.note_on(e.note, e.velocity),
                    NoteKind::Off => self.note_off(e.note),
                }
            }
            let mut sum = 0.0f32;
            for v in self.voices.iter_mut().filter(|v| v.active) {
                if v.held {
                    v.gate = (v.gate + attack).min(1.0);
                } else {
                    v.gate *= release_c;
                    if v.gate < 1e-5 {
                        v.active = false;
                        continue;
                    }
                }
                let f = midi_to_hz(v.note as f32) * self.bend;
                let dt = f / SAMPLE_RATE;
                let s = if tines {
                    v.natural *= natural_c;
                    v.bark *= bark_c;
                    v.ping *= ping_c;
                    let index = (0.3 + 2.2 * tone) * (0.4 + 0.6 * v.velocity) * (0.15 + 0.85 * v.bark);
                    v.phase[0] = (v.phase[0] + dt).fract();
                    v.phase[1] = (v.phase[1] + dt).fract();
                    let car = (v.phase[0] * TAU + index * (v.phase[1] * TAU).sin()).sin();
                    let mut s = car * v.natural;
                    if dt * 14.0 < 0.45 {
                        v.phase[2] = (v.phase[2] + dt * 14.0).fract();
                        s += (v.phase[2] * TAU).sin() * perc * 0.35 * v.ping * v.velocity;
                    }
                    s * (0.5 + 0.5 * v.velocity)
                } else {
                    v.bark *= perc_c; // the percussion
                    let mut s = 0.0;
                    for k in 0..PARTIALS {
                        if reg[k] > 0.0 {
                            v.phase[k] = (v.phase[k] + dt * RATIOS[k]).fract();
                            s += reg[k] * (v.phase[k] * TAU).sin();
                        }
                    }
                    v.phase[PARTIALS] = (v.phase[PARTIALS] + dt * 3.0).fract();
                    s / reg_sum + (v.phase[PARTIALS] * TAU).sin() * perc * 0.7 * v.bark
                };
                sum += s * v.gate;
            }
            // the rotary: the two sides swell and fade against each other
            self.lfo = (self.lfo + lfo_step).fract();
            let sw = (self.lfo * TAU).sin() * 0.4 * rotary;
            let (gl, gr) = (1.0 + sw, 1.0 - sw);
            let y = (sum * level * drive).tanh();
            let (ol, or) = ((y * gl).clamp(-1.0, 1.0), (y * gr).clamp(-1.0, 1.0));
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
        self.voices = [Voice::idle(); VOICES];
    }

    /// The organ: its nine drawbars, as tall as the registration (TONE, knob 6, moves them from a few to all), and a dot over the third
    /// harmonic that is the percussion (PERC, 7). The tines: the note's own decay as a swinging curve that dies away (DECAY, knob 1 of the
    /// second page) with the bark as the first, wide swings (TONE) and the ping as a small high ripple (PERC).
    fn draw_ui(&self, frame: &mut FrameBuffer480x272, _accent_color: Rgb565) {
        use octachrome_gfx::{knob, paint::*, theme};
        let t = theme();
        let tines = choice_index(self.values[0], 2) == 1;
        let (tone, perc) = (self.values[1], self.values[2]);
        if !tines {
            let reg = registration(tone);
            let (x0, base, bw, gap) = (28.0f32, 200.0f32, 22.0f32, 9.0f32);
            for k in 0..PARTIALS {
                let x = x0 + k as f32 * (bw + gap);
                let h = 14.0 + reg[k] * 118.0;
                // the three first drawbars of a tonewheel organ are brown, the white ones in the middle and the black ones at the end
                let colour = if k < 2 { knob(0) } else if k < 6 { knob(1) } else { knob(2) };
                frame.fill_rect(x as i32, (base - h) as i32, bw as i32, h as i32, colour.scale(0.55));
                line_aa(frame, x, base - h, x + bw, base - h, 3.0, colour);
            }
            line_aa(frame, x0 - 6.0, base, x0 + PARTIALS as f32 * (bw + gap), base, 1.0, t.faint);
            // the percussion rides on the third harmonic (the sixth bar)
            fill_circle(frame, x0 + 5.0 * (bw + gap) + bw / 2.0, base - 150.0 - perc * 20.0, 4.0 + perc * 6.0, knob(3));
        } else {
            let (x0, y0, w, h) = (24.0f32, 70.0f32, 214.0f32, 130.0f32);
            let decay = self.values[4];
            let pts: Vec<(f32, f32)> = (0..=220)
                .map(|i| {
                    let u = i as f32 / 220.0;
                    let env = (-u * (5.0 - decay * 3.8)).exp();
                    let bark = (-u * 9.0).exp() * (0.3 + 2.2 * tone) / 2.5;
                    let ping = (-u * 40.0).exp() * perc * 0.35;
                    let y = env * ((u * 70.0).sin() * (0.55 + bark) + (u * 600.0).sin() * ping);
                    (x0 + u * w, y0 + h / 2.0 - y.clamp(-1.0, 1.0) * h * 0.46)
                })
                .collect();
            path(frame, &pts, 2.0, false, knob(0));
            line_aa(frame, x0, y0 + h / 2.0, x0 + w, y0 + h / 2.0, 1.0, t.faint);
        }
        // on the right in both: the drive, as the curve that a signal is bent by, and a swell for the rotary
        let (cx, cy, cw, ch) = (292.0f32, 70.0f32, 150.0f32, 70.0f32);
        let k = 1.0 + 4.0 * self.values[3];
        let pts: Vec<(f32, f32)> = (0..=60)
            .map(|i| {
                let u = i as f32 / 60.0 * 2.0 - 1.0;
                ((cx + (u + 1.0) / 2.0 * cw), cy + ch / 2.0 - (u * k * 0.5).tanh() / (k * 0.5).tanh() * ch * 0.45)
            })
            .collect();
        path(frame, &pts, 2.0, false, knob(3));
        let swell = self.values[6];
        for s in 0..2 {
            let a = ui::clock() * 3.0 + s as f32 * std::f32::consts::PI;
            fill_circle(frame, 330.0 + s as f32 * 74.0, 176.0, 8.0 + (a.sin() * 0.5 + 0.5) * 18.0 * swell + 2.0, knob(6));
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
    use octachrome_cartridge::MAX_BLOCK;
    use std::f32::consts::PI;

    fn render(c: &mut Keys, blocks: usize, first: &[NoteEvent]) -> Vec<f32> {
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
    fn energy(x: &[f32]) -> f32 {
        x.iter().map(|s| s * s).sum::<f32>() / x.len().max(1) as f32
    }

    // F-A39: the organ's registration: with TONE at nothing the sound is the 8' drawbar (the pitch asked for) and a bit of the 4';
    // with it up the lower and the higher drawbars are there too (the sub-octave and the upper partials); a chord has its three pitches.
    #[test]
    fn the_organ_has_drawbars_and_chords() {
        let note = [NoteEvent::on(0, 57, 1.0)]; // A3 = 220 Hz
        let mut soft = Keys::new();
        soft.set_parameter(0, 0.0);
        soft.set_parameter(1, 0.0);
        soft.set_parameter(2, 0.0);
        soft.set_parameter(3, 0.0);
        let s = render(&mut soft, 100, &note);
        let w = &s[4000..12000];
        let (f0, sub, h5) = (power_at(w, 220.0), power_at(w, 110.0), power_at(w, 1100.0));
        assert!(f0 > sub * 20.0 && f0 > h5 * 20.0, "the soft registration is the 8' alone: {f0} against {sub} and {h5}");
        let mut full = Keys::new();
        full.set_parameter(0, 0.0);
        full.set_parameter(1, 1.0);
        full.set_parameter(2, 0.0);
        full.set_parameter(3, 0.0);
        let f = render(&mut full, 100, &note);
        let w = &f[4000..12000];
        assert!(power_at(w, 110.0) > f0 * 0.1 && power_at(w, 1100.0) > f0 * 0.1, "the full registration has the 16' and the upper partials");
        let mut chord = Keys::new();
        chord.set_parameter(1, 0.0);
        chord.set_parameter(2, 0.0);
        let c = render(&mut chord, 100, &[NoteEvent::on(0, 57, 1.0), NoteEvent::on(0, 61, 1.0), NoteEvent::on(0, 64, 1.0)]);
        let w = &c[4000..12000];
        for hz in [220.0, 277.2, 329.6] {
            assert!(power_at(w, hz) > power_at(w, hz * 1.07) * 5.0, "the chord has {hz} Hz");
        }
    }

    // F-A40: the tines: the note is the pitch asked for, it rings and dies away by itself (longer with DECAY up), a harder key is brighter
    // (more modulation), and with every knob up it stays bounded and ends in exact silence.
    #[test]
    fn the_tines_ring_and_die_away() {
        let note = [NoteEvent::on(0, 57, 0.8)];
        let mut c = Keys::new();
        c.set_parameter(0, 1.0);
        c.set_parameter(1, 0.1);
        c.set_parameter(2, 0.0);
        c.set_parameter(3, 0.0);
        let out = render(&mut c, 400, &note);
        let w = &out[3000..9000];
        assert!(power_at(w, 220.0) > power_at(w, 330.0) * 5.0 && power_at(w, 220.0) > power_at(w, 110.0) * 5.0, "the pitch is the note");
        let (early, late) = (energy(&out[10_000..14_000]), energy(&out[40_000..44_000]));
        assert!(early > late * 4.0, "it dies away by itself: {early} then {late}");
        let mut longer = Keys::new();
        longer.set_parameter(0, 1.0);
        longer.set_parameter(4, 1.0);
        let o2 = render(&mut longer, 400, &note);
        let mut shorter = Keys::new();
        shorter.set_parameter(0, 1.0);
        shorter.set_parameter(4, 0.0);
        let o3 = render(&mut shorter, 400, &note);
        assert!(energy(&o2[40_000..44_000]) > energy(&o3[40_000..44_000]) * 10.0, "DECAY up rings longer");
        // a harder key is brighter
        let highs = |x: &[f32]| x.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum::<f32>() / energy(x).max(1e-9);
        let (mut soft, mut hard) = (Keys::new(), Keys::new());
        for k in [&mut soft, &mut hard] {
            k.set_parameter(0, 1.0);
            k.set_parameter(1, 0.7);
            k.set_parameter(2, 0.0);
        }
        let a = render(&mut soft, 40, &[NoteEvent::on(0, 57, 0.2)]);
        let b = render(&mut hard, 40, &[NoteEvent::on(0, 57, 1.0)]);
        assert!(highs(&b[200..3000]) > highs(&a[200..3000]) * 1.05, "a hard key is brighter");
        // every knob up, a handful of notes: bounded; then silence after the release
        for model in [0.0, 1.0] {
            let mut m = Keys::new();
            for i in 0..8 {
                m.set_parameter(i, 1.0);
            }
            m.set_parameter(0, model);
            m.set_parameter(5, 0.05);
            let notes: Vec<NoteEvent> = (0..8).map(|k| NoteEvent::on(0, 40 + 3 * k, 1.0)).collect();
            let out = render(&mut m, 100, &notes);
            assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
            let offs: Vec<NoteEvent> = (0..8).map(|k| NoteEvent::off(0, 40 + 3 * k)).collect();
            let tail = render(&mut m, 400, &offs);
            assert!(tail[tail.len() - 128..].iter().all(|&s| s == 0.0), "exact silence after the release (model {model})");
        }
    }
}
