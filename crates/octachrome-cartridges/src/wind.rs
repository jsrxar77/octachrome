//! wind: a blown tube, one note at a time: from a flute to a clarinet.
//!
//! What a tube does to a breath is simple to say. Open at both ends (a flute) it sounds every harmonic, each much weaker than the one
//! before; closed at one end by a reed (a clarinet) it sounds the odd ones, strongly: that hollow sound. TUBE goes from one to the other.
//! Round that tone there is the air itself: a hiss that the same tube colours (BREATH), a tongue that starts the note with a puff
//! (TONGUE), and a player: the vibrato comes in late, the tone gets brighter when it is blown harder, and no two moments are the same.
//! Notes that overlap are slurred: the pitch moves without a new puff, as on the instrument.
//!
//! What it is based on: the acoustics of open and closed pipes (Benade, *Fundamentals of Musical Acoustics*; Fletcher and Rossing, *The
//! Physics of Musical Instruments*). The code is written here from those facts: twelve harmonics added up, and noise through three
//! resonances of the tube. It is the sound of the tube that is modelled, not the airflow at the mouthpiece.

use crate::{
    dsp::{midi_to_hz, white, Adsr, Svf, SvfCoef},
    ui,
};
use octachrome_cartridge::{state, FrameBuffer480x272, InstrumentCartridge, InstrumentInfo, NoteEvent, NoteKind, ParamDescriptor, ParamUnit, Rgb565, SAMPLE_RATE};
use std::f32::consts::{PI, TAU};

const CONTROL: u32 = 16;
pub const HARMONICS: usize = 12;
/// How strong each harmonic is in an open tube and in a closed one, blown evenly.
const OPEN: [f32; HARMONICS] = [1.0, 0.5, 0.26, 0.12, 0.07, 0.035, 0.02, 0.012, 0.007, 0.004, 0.002, 0.001];
const CLOSED: [f32; HARMONICS] = [1.0, 0.03, 0.62, 0.06, 0.4, 0.1, 0.24, 0.1, 0.15, 0.07, 0.1, 0.04];
/// The notes that can be held down at once (the last one sounds; when it goes, the one before comes back).
const HELD: usize = 8;

const PARAMS: [ParamDescriptor; 4] = [
    ParamDescriptor::new("TUBE", 0.1, ParamUnit::Percent),
    ParamDescriptor::new("BREATH", 0.3, ParamUnit::Percent),
    ParamDescriptor::new("BRIGHT", 0.5, ParamUnit::Percent),
    ParamDescriptor::new("VIBRATO", 0.4, ParamUnit::Percent),
];
const SECONDARY: [ParamDescriptor; 4] = [
    ParamDescriptor::new("ATTACK", 0.4, ParamUnit::Millis { min: 8.0, max: 1000.0 }),
    ParamDescriptor::new("RELEASE", 0.35, ParamUnit::Millis { min: 30.0, max: 2000.0 }),
    ParamDescriptor::new("TONGUE", 0.4, ParamUnit::Percent),
    ParamDescriptor::new("LEVEL", 0.7, ParamUnit::Percent),
];
const STATE_VERSION: u8 = 1;

/// The twelve harmonics of the tube for TUBE, BRIGHT and how hard it is blown (0..1), scaled so that the loudness does not move with them.
pub fn harmonics(tube: f32, bright: f32, blow: f32) -> [f32; HARMONICS] {
    let tilt = (0.45 + 0.75 * bright * (0.45 + 0.55 * blow)).min(1.1);
    let mut h: [f32; HARMONICS] = std::array::from_fn(|k| (OPEN[k] + (CLOSED[k] - OPEN[k]) * tube) * tilt.powi(k as i32));
    let power = h.iter().map(|a| a * a).sum::<f32>().sqrt();
    h.iter_mut().for_each(|a| *a /= power);
    h
}

pub struct Wind {
    values: [f32; 8],
    now: [f32; 8],
    held: [(u8, f32); HELD],
    count: usize,
    env: Adsr,
    velocity: f32,
    /// The pitch that sounds and the one it goes to, as note numbers: a slur takes a few hundredths of a second.
    pitch: f32,
    target: f32,
    phase: f32,
    step: f32,
    step_to: f32,
    vib: f32,
    /// How much of the vibrato has come in, 0..1.
    vib_in: f32,
    puff: f32,
    /// The player's unsteadiness: a slow random walk.
    drift: f32,
    amps: [f32; HARMONICS],
    wanted: [f32; HARMONICS],
    coefs: [SvfCoef; 3],
    air: [Svf; 3],
    bend: f32,
    tick: u32,
    seed: u32,
}

impl Default for Wind {
    fn default() -> Self {
        Self::new()
    }
}

impl Wind {
    pub fn new() -> Self {
        let mut values = [0.0; 8];
        for (i, p) in PARAMS.iter().chain(SECONDARY.iter()).enumerate() {
            values[i] = p.default;
        }
        Self {
            values,
            now: values,
            held: [(0, 0.0); HELD],
            count: 0,
            env: Adsr::new(40.0, 100.0, 1.0, 200.0),
            velocity: 0.0,
            pitch: 60.0,
            target: 60.0,
            phase: 0.0,
            step: 0.0,
            step_to: 0.0,
            vib: 0.0,
            vib_in: 0.0,
            puff: 0.0,
            drift: 0.0,
            amps: [0.0; HARMONICS],
            wanted: [0.0; HARMONICS],
            coefs: [SvfCoef::default(); 3],
            air: [Svf::default(); 3],
            bend: 1.0,
            tick: 0,
            seed: 0x5EED_0F1E,
        }
    }

    fn drop_note(&mut self, note: u8) {
        if let Some(i) = self.held[..self.count].iter().position(|h| h.0 == note) {
            self.held.copy_within(i + 1..self.count, i);
            self.count -= 1;
        }
    }

    fn note_on(&mut self, note: u8, velocity: f32) {
        self.drop_note(note);
        if self.count == HELD {
            self.drop_note(self.held[0].0);
        }
        let slur = self.count > 0;
        self.held[self.count] = (note, velocity);
        self.count += 1;
        self.target = note as f32;
        if slur {
            return;
        }
        if !self.env.is_active() {
            self.now = self.values;
            self.phase = 0.0;
            self.velocity = velocity;
            self.amps = harmonics(self.now[0], self.now[2], velocity * 0.5);
            self.air = [Svf::default(); 3];
        }
        self.pitch = self.target;
        self.vib_in = 0.0;
        self.puff = 1.0;
        self.step = (self.hz() / SAMPLE_RATE).min(0.45);
        self.step_to = self.step;
        self.tick = 0;
        self.env.gate_on();
    }

    fn note_off(&mut self, note: u8) {
        if self.count == 0 {
            return;
        }
        self.drop_note(note);
        if self.count == 0 {
            self.env.gate_off();
        } else {
            self.target = self.held[self.count - 1].0 as f32;
        }
    }

    /// Once every [`CONTROL`] samples: the knobs, the player and the tube.
    fn control(&mut self) {
        for (n, v) in self.now.iter_mut().zip(self.values) {
            *n += (v - *n) * 0.2;
        }
        self.env.attack_ms = SECONDARY[0].denormalize(self.values[4]);
        self.env.release_ms = SECONDARY[1].denormalize(self.values[5]);
        if self.count > 0 {
            self.velocity += (self.held[self.count - 1].1 - self.velocity) * 0.05;
        }
        self.pitch += (self.target - self.pitch) * 0.045; // a slur: about 20 ms
        self.drift += white(&mut self.seed) * 0.02 - self.drift * 0.004;
        // the vibrato waits for the note to settle, then takes half a second to be whole
        let dt = CONTROL as f32 / SAMPLE_RATE;
        self.vib_in = (self.vib_in + dt * if self.env.level() > 0.7 { 1.8 } else { 0.0 }).min(1.0);
        self.vib = (self.vib + dt * (5.1 + 0.6 * self.drift)).fract();
        let blow = (self.env.level() * self.velocity * (1.0 + 0.25 * self.now[3] * self.vib_in * (self.vib * TAU).sin())).clamp(0.0, 1.0);
        self.wanted = harmonics(self.now[0], self.now[2], blow);
        let hz = self.hz();
        self.step_to = (hz / SAMPLE_RATE).min(0.45);
        for (k, w) in self.wanted.iter_mut().enumerate() {
            // a harmonic near the top of what can be heard goes out, so that nothing folds back
            *w *= ((18_000.0 - hz * (k + 1) as f32) / 4000.0).clamp(0.0, 1.0);
        }
        // the resonances that colour the air: the first three of an open tube (1, 2, 3) or of a closed one (1, 3, 5)
        let tube = self.now[0];
        let at = [1.0, 2.0 + tube, 3.0 + 2.0 * tube];
        self.coefs = std::array::from_fn(|k| SvfCoef::new(hz * at[k], [0.10, 0.12, 0.16][k]));
    }

    /// The phase step of a sample: the pitch is worked out with the rest, every [`CONTROL`] samples, and reached smoothly.
    fn hz_step(&mut self) -> f32 {
        self.step += (self.step_to - self.step) * 0.08;
        self.step
    }

    fn hz(&self) -> f32 {
        let vib = 0.18 * self.now[3] * self.vib_in * (self.vib * TAU).sin();
        // the pitch starts a little under, where the puff pushes it, and is true in a few hundredths of a second
        midi_to_hz(self.pitch + vib + self.drift * 0.05 - 0.35 * self.puff * self.now[6]) * self.bend
    }
}

impl InstrumentCartridge for Wind {
    fn info(&self) -> InstrumentInfo {
        InstrumentInfo::new("wind", "Synth")
    }

    fn process(&mut self, output_l: &mut [f32], output_r: &mut [f32], events: &[NoteEvent]) {
        let mut ev = events.iter().peekable();
        let fade = (-1.0 / (0.028 * SAMPLE_RATE)).exp();
        for (i, (l, r)) in output_l.iter_mut().zip(output_r.iter_mut()).enumerate() {
            while let Some(e) = ev.next_if(|e| e.sample_offset as usize <= i) {
                match e.kind {
                    NoteKind::On => self.note_on(e.note, e.velocity),
                    NoteKind::Off => self.note_off(e.note),
                }
            }
            if !self.env.is_active() {
                (*l, *r) = (0.0, 0.0);
                continue;
            }
            if self.tick == 0 {
                self.control();
            }
            self.tick = (self.tick + 1) % CONTROL;
            self.puff *= fade;
            let env = self.env.next();
            let (breath, tongue, level) = (self.now[1], self.now[6], self.now[7]);
            // the tone: the harmonics, each from the two before it (sin((k+1)x) = 2 cos(x) sin(kx) - sin((k-1)x))
            self.phase = (self.phase + self.hz_step()).fract();
            let (s, c) = (self.phase * TAU).sin_cos();
            let (mut a, mut b, mut tone) = (0.0f32, s, 0.0f32);
            for (amp, want) in self.amps.iter_mut().zip(self.wanted) {
                *amp += (want - *amp) * 0.004;
                tone += b * *amp;
                (a, b) = (b, 2.0 * c * b - a);
            }
            // the air: the tube's resonances and a little of the hiss itself, most of it where the jet moves
            let hiss = white(&mut self.seed);
            let mut air = hiss * 0.05;
            for (f, (c, g)) in self.air.iter_mut().zip(self.coefs.iter().zip([1.0, 0.8, 0.6])) {
                air += f.band(hiss, c) * g;
            }
            let blow = 0.3 + 0.7 * self.velocity;
            let air = air * (breath * (0.75 + 0.25 * s) * env + tongue * self.puff * env.sqrt() * 0.6);
            let y = (tone * env * (1.0 - 0.7 * breath * breath) + air * 3.2) * blow * level * 0.5;
            let y = y.tanh();
            (*l, *r) = (y, y);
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
        self.count = 0;
        self.env.kill();
        self.puff = 0.0;
    }

    /// The tube, seen from the side, with the air that goes in on the left (BREATH, knob 6: its dots; the puff of TONGUE is a ring at the
    /// mouth). Its right end is open for a flute and closes as TUBE (5) goes to the clarinet, and inside it is the wave that the tube
    /// holds, which trembles with VIBRATO (8). Under it, the twelve harmonics: a few for a flute, the odd ones for a clarinet, more of them
    /// with BRIGHT (7).
    fn draw_ui(&self, frame: &mut FrameBuffer480x272, _accent_color: Rgb565) {
        use octachrome_gfx::{knob, paint::*, theme};
        let t = theme();
        let v = &self.values;
        let clock = ui::clock();
        let (x0, x1, y0, half) = (92.0f32, 440.0f32, 96.0f32, 24.0f32);
        line_aa(frame, x0, y0 - half, x1, y0 - half, 2.5, t.fg);
        line_aa(frame, x0, y0 + half, x1, y0 + half, 2.5, t.fg);
        // the far end: open, or closed as much as the tube is a clarinet's
        let shut = half * v[0];
        line_aa(frame, x1, y0 - half, x1, y0 - half + shut, 3.0, knob(4));
        line_aa(frame, x1, y0 + half, x1, y0 + half - shut, 3.0, knob(4));
        for k in 0..6 {
            arc(frame, x0 + 120.0 + k as f32 * 38.0, y0 - half, 4.0, 1.5, 0.0, TAU, t.faint);
        }
        // the wave inside: a whole one for the open tube, three quarters for the closed, with its harmonics
        let h = harmonics(v[0], v[2], 0.8);
        let swing = (clock * 3.0).sin() * (1.0 + 0.3 * v[3] * (clock * 5.1 * TAU).sin());
        for side in [1.0f32, -1.0] {
            let pts: Vec<(f32, f32)> = (0..=100)
                .map(|i| {
                    let u = i as f32 / 100.0;
                    let y: f32 = (0..5).map(|k| h[k] * ((k + 1) as f32 * u * PI * (2.0 - 0.5 * v[0])).sin()).sum();
                    (x0 + u * (x1 - x0), y0 - (y * 15.0 * swing * side).clamp(-half + 3.0, half - 3.0))
                })
                .collect();
            path(frame, &pts, 2.0, false, if side > 0.0 { knob(4) } else { knob(4).scale(0.45) });
        }
        // the air going in
        for k in 0..(2 + (v[1] * 16.0) as usize) {
            let u = (clock * (0.5 + 0.05 * (k % 4) as f32) + k as f32 * 0.618).fract();
            let spread = ((k * 7 % 11) as f32 / 10.0 - 0.5) * 34.0 * (1.0 - u * 0.75);
            fill_circle(frame, 28.0 + u * 62.0, y0 + spread, 2.0, knob(5));
        }
        arc(frame, x0, y0, 6.0 + 12.0 * v[6], 2.0, 0.0, TAU, knob(6));
        // the harmonics
        let (hx, base) = (92.0f32, 204.0f32);
        for (k, a) in h.iter().enumerate() {
            let x = hx + k as f32 * 29.5;
            line_aa(frame, x, base - 4.0 - a * 50.0, x, base - 4.0, 8.0, knob(6));
        }
        line_aa(frame, hx - 6.0, base + 1.0, x1, base + 1.0, 1.0, t.faint);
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
    use octachrome_cartridge::MAX_BLOCK;

    fn plain(tube: f32) -> Wind {
        let mut c = Wind::new();
        for (k, v) in [(0, tube), (1, 0.0), (3, 0.0), (4, 0.1), (6, 0.0)] {
            c.set_parameter(k, v);
        }
        c
    }
    fn one(c: &mut Wind, note: u8, blocks: usize) -> Vec<f32> {
        play(c, blocks, |b, _| if b == 0 { vec![NoteEvent::on(0, note, 0.9)] } else { vec![] })
    }

    // F-A47: the wind is in tune over its range, an open tube has its second harmonic and a closed one has the third instead, BREATH puts
    // air round the tone, and blowing harder makes it brighter.
    #[test]
    fn it_is_in_tune_and_the_tube_chooses_the_harmonics() {
        for note in [48u8, 60, 72, 84, 96] {
            for tube in [0.0, 1.0] {
                let x = one(&mut plain(tube), note, 250);
                let off = cents_off(&x[8000..], note);
                assert!(off.abs() <= 6.0, "note {note} tube {tube} is {off} cents away");
            }
        }
        let hz = midi_to_hz(60.0);
        let (flute, clarinet) = (one(&mut plain(0.0), 60, 200), one(&mut plain(1.0), 60, 200));
        let at = |x: &[f32], k: f32| power_at(&x[8000..], hz * k);
        assert!(at(&flute, 2.0) > at(&flute, 3.0), "an open tube has every harmonic, each weaker");
        assert!(at(&clarinet, 3.0) > at(&clarinet, 2.0) * 5.0, "a closed one has the odd ones");
        let mut airy = plain(0.0);
        airy.set_parameter(1, 1.0);
        let airy = one(&mut airy, 60, 200);
        let between = |x: &[f32]| (1..20).map(|k| power_at(&x[8000..], hz * (1.3 + 0.02 * k as f32))).sum::<f32>();
        assert!(between(&airy) > between(&flute) * 5.0, "the air is between the harmonics");
        let (soft, hard) = (harmonics(0.0, 0.6, 0.2), harmonics(0.0, 0.6, 1.0));
        assert!(hard[3] / hard[0] > 1.5 * soft[3] / soft[0], "harder is brighter");
    }

    // F-A48: notes that overlap are slurred (no new puff, and letting the last go brings back the one before), nothing clicks, and it ends in
    // exact silence.
    #[test]
    fn it_slurs_does_not_click_and_ends_in_silence() {
        let mut c = plain(0.0);
        let x = play(&mut c, 600, |b, _| match b {
            0 => vec![NoteEvent::on(0, 60, 0.9)],
            150 => vec![NoteEvent::on(5, 67, 0.9)],
            300 => vec![NoteEvent::off(9, 67)],
            _ => vec![],
        });
        assert!(cents_off(&x[160 * MAX_BLOCK + 8000..300 * MAX_BLOCK], 67).abs() <= 6.0, "it goes to the second note");
        assert!(cents_off(&x[320 * MAX_BLOCK + 8000..], 60).abs() <= 6.0, "and back to the first");
        let around = &x[149 * MAX_BLOCK..165 * MAX_BLOCK];
        assert!(around.chunks(512).all(|w| rms(w) > 0.5 * rms(&x[100 * MAX_BLOCK..140 * MAX_BLOCK])), "the sound does not stop between them");
        let mut c = Wind::new();
        c.set_parameter(5, 0.1);
        c.set_parameter(1, 0.1);
        let y = play(&mut c, 700, |b, c| {
            c.set_parameter(0, if b % 30 < 15 { 0.0 } else { 1.0 });
            match b {
                _ if b < 300 && b % 30 == 0 => vec![NoteEvent::on(11, 60 + (b / 30 * 5 % 12) as u8, 0.9)],
                _ if b < 300 && b % 30 == 24 => vec![NoteEvent::off(50, 60 + (b / 30 * 5 % 12) as u8)],
                _ => vec![],
            }
        });
        assert!(rms(&y[..30_000]) > 0.02);
        assert!(clicks(&y).is_empty(), "clicks at {:?}", clicks(&y));
        assert!(y[y.len() - 512..].iter().all(|&s| s == 0.0), "exact silence");
    }
}
