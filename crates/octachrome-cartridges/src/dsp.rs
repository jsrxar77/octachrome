//! Minimal DSP building blocks shared by the cartridges.

use octachrome_cartridge::SAMPLE_RATE;
use std::f32::consts::TAU;

/// Coefficient for a one-pole exponential segment of `ms` milliseconds
/// (time to fall to ~1/e... scaled so it reads as the audible length).
pub fn decay_coef(ms: f32) -> f32 {
    let samples = (ms.max(0.1) / 1000.0) * SAMPLE_RATE / 6.9; // -60 dB at `ms`
    (-1.0 / samples).exp()
}

#[inline]
pub fn sine(phase: f32) -> f32 {
    (phase * TAU).sin()
}

#[inline]
pub fn midi_to_hz(note: f32) -> f32 {
    440.0 * 2f32.powf((note - 69.0) / 12.0)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stage {
    Idle,
    Attack,
    Decay,
    Sustain,
    Release,
}

/// Linear-attack, exponential decay/release ADSR.
#[derive(Clone, Copy, Debug)]
pub struct Adsr {
    pub attack_ms: f32,
    pub decay_ms: f32,
    pub sustain: f32,
    pub release_ms: f32,
    stage: Stage,
    level: f32,
}

impl Adsr {
    pub fn new(attack_ms: f32, decay_ms: f32, sustain: f32, release_ms: f32) -> Self {
        Self {
            attack_ms,
            decay_ms,
            sustain,
            release_ms,
            stage: Stage::Idle,
            level: 0.0,
        }
    }
    pub fn gate_on(&mut self) {
        self.stage = Stage::Attack;
    }
    pub fn gate_off(&mut self) {
        if self.stage != Stage::Idle {
            self.stage = Stage::Release;
        }
    }
    pub fn kill(&mut self) {
        self.stage = Stage::Idle;
        self.level = 0.0;
    }
    /// Current envelope output, 0..=1.
    pub fn level(&self) -> f32 {
        self.level
    }
    pub fn is_active(&self) -> bool {
        self.stage != Stage::Idle
    }
    pub fn stage(&self) -> Stage {
        self.stage
    }
    #[inline]
    pub fn next(&mut self) -> f32 {
        match self.stage {
            Stage::Idle => {}
            Stage::Attack => {
                self.level += 1.0 / (self.attack_ms.max(0.1) / 1000.0 * SAMPLE_RATE);
                if self.level >= 1.0 {
                    self.level = 1.0;
                    self.stage = Stage::Decay;
                }
            }
            Stage::Decay => {
                let c = decay_coef(self.decay_ms);
                self.level = self.sustain + (self.level - self.sustain) * c;
                if (self.level - self.sustain).abs() < 1e-4 {
                    self.stage = Stage::Sustain;
                }
            }
            Stage::Sustain => self.level = self.sustain,
            Stage::Release => {
                self.level *= decay_coef(self.release_ms);
                if self.level < 1e-5 {
                    self.kill();
                }
            }
        }
        self.level
    }
}

/// Fixed ring of recent output samples for the oscilloscope.
#[derive(Clone)]
pub struct Scope {
    buf: [f32; Self::LEN],
    pos: usize,
    decim: usize,
    count: usize,
}

impl Default for Scope {
    fn default() -> Self {
        Self::new(2)
    }
}

impl Scope {
    pub const LEN: usize = 480;

    /// Keep one sample in `decim`.
    pub fn new(decim: usize) -> Self {
        Self {
            buf: [0.0; Self::LEN],
            pos: 0,
            decim: decim.max(1),
            count: 0,
        }
    }
    #[inline]
    pub fn push(&mut self, s: f32) {
        self.count += 1;
        if self.count >= self.decim {
            self.count = 0;
            self.buf[self.pos] = s;
            self.pos = (self.pos + 1) % Self::LEN;
        }
    }
    /// Oldest to newest, starting at a rising zero crossing when there is
    /// one, so periodic signals stand still on screen.
    pub fn samples(&self) -> impl Iterator<Item = f32> + '_ {
        let mut start = self.pos;
        for i in 0..Self::LEN / 2 {
            let a = self.buf[(self.pos + i) % Self::LEN];
            let b = self.buf[(self.pos + i + 1) % Self::LEN];
            if a <= 0.0 && b > 0.0 {
                start = self.pos + i + 1;
                break;
            }
        }
        (0..Self::LEN / 2 + Self::LEN / 4).map(move |i| self.buf[(start + i) % Self::LEN])
    }
}

/// What a band-limited step adds to a sawtooth round its jump (polyBLEP): `t` is the phase, `dt` the phase step.
#[inline]
pub fn poly_blep(t: f32, dt: f32) -> f32 {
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

/// A band-limited sawtooth, -1..=1, at phase `p` (0..1) with the phase step `dt`.
#[inline]
pub fn blep_saw(p: f32, dt: f32) -> f32 {
    2.0 * p - 1.0 - poly_blep(p, dt)
}

/// The coefficients of a [`Svf`]: a centre (or cutoff) in Hz and a damping (1/Q).
#[derive(Clone, Copy, Default)]
pub struct SvfCoef {
    a1: f32,
    a2: f32,
    a3: f32,
    k: f32,
}

impl SvfCoef {
    pub fn new(hz: f32, k: f32) -> Self {
        let g = (std::f32::consts::PI * hz.clamp(10.0, SAMPLE_RATE * 0.45) / SAMPLE_RATE).tan();
        let a1 = 1.0 / (1.0 + g * (g + k));
        Self { a1, a2: g * a1, a3: g * g * a1, k }
    }
}

/// A state-variable filter in the topology-preserving form (Zavalishin, *The Art of VA Filter Design*): it stays quiet and stable when its
/// frequency moves.
#[derive(Clone, Copy, Default)]
pub struct Svf {
    ic1: f32,
    ic2: f32,
}

impl Svf {
    #[inline]
    fn step(&mut self, x: f32, c: &SvfCoef) -> (f32, f32) {
        let v3 = x - self.ic2;
        let v1 = c.a1 * self.ic1 + c.a2 * v3;
        let v2 = self.ic2 + c.a2 * self.ic1 + c.a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        (v1, v2)
    }
    #[inline]
    pub fn low(&mut self, x: f32, c: &SvfCoef) -> f32 {
        self.step(x, c).1
    }
    #[inline]
    pub fn high(&mut self, x: f32, c: &SvfCoef) -> f32 {
        let (v1, v2) = self.step(x, c);
        x - c.k * v1 - v2
    }
    /// A band-pass of gain 1 at its centre.
    #[inline]
    pub fn band(&mut self, x: f32, c: &SvfCoef) -> f32 {
        self.step(x, c).0 * c.k
    }
}

/// White noise, -1..1, from a seed.
#[inline]
pub fn white(seed: &mut u32) -> f32 {
    *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    (*seed >> 8) as f32 / (1u32 << 23) as f32 - 1.0
}

/// What the tests of the instruments that play a pitch share: rendering, the pitch that is heard and the clicks.
#[cfg(test)]
pub mod testkit {
    use super::*;
    use octachrome_cartridge::{InstrumentCartridge, NoteEvent, MAX_BLOCK};

    /// The left side of `blocks` blocks; `at` gives the events of each block and may turn knobs.
    pub fn play(c: &mut dyn InstrumentCartridge, blocks: usize, mut at: impl FnMut(usize, &mut dyn InstrumentCartridge) -> Vec<NoteEvent>) -> Vec<f32> {
        let (mut l, mut r) = (vec![0.0f32; MAX_BLOCK], vec![0.0f32; MAX_BLOCK]);
        let mut out = Vec::new();
        for b in 0..blocks {
            let ev = at(b, c);
            c.process(&mut l, &mut r, &ev);
            assert!(l.iter().chain(&r).all(|s| s.is_finite() && s.abs() <= 1.0));
            out.extend_from_slice(&l);
        }
        out
    }
    pub fn power_at(x: &[f32], hz: f32) -> f32 {
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (i, s) in x.iter().enumerate() {
            let a = std::f64::consts::TAU * hz as f64 * i as f64 / SAMPLE_RATE as f64;
            let w = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / x.len() as f64).cos();
            re += *s as f64 * a.cos() * w;
            im += *s as f64 * a.sin() * w;
        }
        ((re * re + im * im).sqrt() / x.len() as f64) as f32
    }
    /// How far, in cents, the loudest place round the pitch of `note` (half a semitone each way) is from it.
    pub fn cents_off(x: &[f32], note: u8) -> f32 {
        let hz = midi_to_hz(note as f32);
        (-50..=50).map(|c| c as f32).max_by(|a, b| power_at(x, hz * 2f32.powf(a / 1200.0)).total_cmp(&power_at(x, hz * 2f32.powf(b / 1200.0)))).unwrap()
    }
    /// The places (in samples) where the sound jumps much more between two samples than it does round there: clicks.
    pub fn clicks(x: &[f32]) -> Vec<(usize, f32)> {
        let jumps: Vec<f32> = x.chunks(256).map(|w| w.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max)).collect();
        (0..jumps.len())
            .filter(|&i| {
                let round = &jumps[i.saturating_sub(8)..(i + 9).min(jumps.len())];
                let mut sorted = round.to_vec();
                sorted.sort_by(f32::total_cmp);
                jumps[i] > 0.04 && jumps[i] > 3.0 * sorted[sorted.len() * 3 / 4]
            })
            .map(|i| (i * 256, jumps[i]))
            .collect()
    }
    pub fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|s| s * s).sum::<f32>() / x.len() as f32).sqrt()
    }
}
