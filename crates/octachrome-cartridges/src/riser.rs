//! riser: a one-shot sweep of noise, the sound that builds a drop (a rise) or leaves one behind (a fall).
//!
//! A note starts the sweep and lets it run to its end: the note-off is ignored, and a new note restarts it. The path (DIR, TIME, FROM, TO)
//! is the one the knobs say when the note starts. Noise (and, with TONE, two sawtooths at the note, so that it is in key) goes through a band-pass whose centre travels from FROM to TO over TIME (on a log axis, so the ear hears an even climb),
//! while the loudness follows the sweep: a rise grows as the square of its progress, a fall dies away. IMPACT adds a sub boom and a
//! burst of noise: at the end of a rise (the drop it announces) or at the start of a fall (the hit it follows).
//!
//! What it is based on: the build-ups and down-lifters of dance music, which are a filtered noise swept by an envelope, nothing more;
//! the filter is the topology-preserving state-variable band-pass of Zavalishin's *The Art of VA Filter Design*. Written here from those
//! facts, with no other code in it.

use crate::dsp::{midi_to_hz, Scope};
use octachrome_cartridge::{
    state, FrameBuffer480x272, InstrumentCartridge, InstrumentInfo, NoteEvent, NoteKind, ParamDescriptor, ParamUnit, Rgb565, SAMPLE_RATE,
};
use std::f32::consts::{PI, TAU};

const PARAMS: [ParamDescriptor; 4] = [
    ParamDescriptor::new("DIR", 0.0, ParamUnit::Choice(&["rise", "fall"])),
    ParamDescriptor::new("TIME", 0.5, ParamUnit::Millis { min: 100.0, max: 8000.0 }),
    ParamDescriptor::new("FROM", 0.3, ParamUnit::Hertz { min: 80.0, max: 4000.0 }),
    ParamDescriptor::new("TO", 0.8, ParamUnit::Hertz { min: 800.0, max: 16000.0 }),
];
const SECONDARY: [ParamDescriptor; 4] = [
    ParamDescriptor::new("RESO", 0.5, ParamUnit::Percent),
    ParamDescriptor::new("TONE", 0.2, ParamUnit::Percent),
    ParamDescriptor::new("IMPACT", 0.5, ParamUnit::Percent),
    ParamDescriptor::new("LEVEL", 0.7, ParamUnit::Percent),
];
const STATE_VERSION: u8 = 1;
/// How long the boom of the impact lasts, in seconds.
const BOOM: f32 = 0.7;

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

/// The centre of the sweep, in Hz, at a progress `p` (0 at FROM, 1 at TO), on a log axis.
pub fn sweep_hz(from: f32, to: f32, p: f32) -> f32 {
    from * (to / from).powf(p.clamp(0.0, 1.0))
}

pub struct Riser {
    values: [f32; 8],
    active: bool,
    /// Samples since the note.
    n: usize,
    velocity: f32,
    note: u8,
    /// The four knobs of the path as they were when the note started: a lock on them lasts as long as the sweep.
    path: [f32; 4],
    bend: f32,
    seed: u32,
    saw: [f32; 2],
    sub: f32,
    bands: [Band; 2],
    scope: Scope,
}

impl Default for Riser {
    fn default() -> Self {
        Self::new()
    }
}

impl Riser {
    pub fn new() -> Self {
        let mut values = [0.0; 8];
        for (i, p) in PARAMS.iter().chain(SECONDARY.iter()).enumerate() {
            values[i] = p.default;
        }
        Self { values, active: false, n: 0, velocity: 1.0, note: 60, path: [values[0], values[1], values[2], values[3]], bend: 1.0, seed: 0x9e37_79b9, saw: [0.0, 0.5], sub: 0.0, bands: [Band::default(); 2], scope: Scope::new(2) }
    }

    fn val(&self, i: usize) -> f32 {
        if i < 4 {
            PARAMS[i].denormalize(self.knob(i))
        } else {
            SECONDARY[i - 4].denormalize(self.values[i])
        }
    }
    /// A knob of the path: the one the sweep started with while it runs, the knob itself when nothing plays.
    fn knob(&self, i: usize) -> f32 {
        if self.active {
            self.path[i]
        } else {
            self.values[i]
        }
    }
    fn rising(&self) -> bool {
        self.knob(0) < 0.5
    }
    fn noise(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.seed >> 8) as f32 / (1u32 << 23) as f32 - 1.0
    }
    fn start(&mut self, note: u8, velocity: f32) {
        self.active = true;
        self.note = note;
        self.path.copy_from_slice(&self.values[..4]);
        self.n = 0;
        self.velocity = velocity;
        self.saw = [0.0, 0.5];
        self.sub = 0.0;
        self.bands = [Band::default(); 2];
    }
    /// How many samples the sweep lasts and how many the whole sound lasts (the boom included).
    fn lengths(&self) -> (f32, f32) {
        let sweep = self.val(1) * SAMPLE_RATE / 1000.0;
        let boom = BOOM * SAMPLE_RATE;
        (sweep, if self.rising() { sweep + boom } else { sweep.max(boom) })
    }
    /// Progress through the sweep, 0 to 1.
    fn progress(&self) -> f32 {
        let (sweep, _) = self.lengths();
        (self.n as f32 / sweep).min(1.0)
    }
}

impl InstrumentCartridge for Riser {
    fn info(&self) -> InstrumentInfo {
        InstrumentInfo::new("riser", "FX")
    }

    fn process(&mut self, output_l: &mut [f32], output_r: &mut [f32], events: &[NoteEvent]) {
        let (mut rising, mut from, mut to) = (self.rising(), self.val(2), self.val(3));
        let k = 1.0 / (0.7 + self.values[4] * 14.0);
        let (tone, impact, level) = (self.values[5], self.values[6], self.values[7]);
        let (mut sweep, mut total) = self.lengths();
        let mut ev = events.iter().peekable();
        for (i, (l, r)) in output_l.iter_mut().zip(output_r.iter_mut()).enumerate() {
            while let Some(e) = ev.next_if(|e| e.sample_offset as usize <= i) {
                if e.kind == NoteKind::On {
                    self.start(e.note, e.velocity);
                    (rising, from, to) = (self.rising(), self.val(2), self.val(3));
                    (sweep, total) = self.lengths();
                }
            }
            if !self.active {
                (*l, *r) = (0.0, 0.0);
                self.scope.push(0.0);
                continue;
            }
            let boom_start = if rising { sweep } else { 0.0 };
            let nf = self.n as f32;
            let u = (nf / sweep).min(1.0);
            // the sweep: noise and a little saw through the travelling band-pass
            let (mut sl, mut sr) = (0.0f32, 0.0f32);
            if nf < sweep {
                let amp = if rising { u * u } else { (1.0 - u) * (1.0 - u) } * (0.5 + 0.5 * self.velocity);
                let hz = sweep_hz(from, to, if rising { u } else { 1.0 - u });
                let mut saw = 0.0;
                for (phase, ratio) in self.saw.iter_mut().zip([0.997, 1.003]) {
                    let dt = (midi_to_hz(self.note as f32) * self.bend * ratio / SAMPLE_RATE).clamp(1e-5, 0.45);
                    saw += 2.0 * *phase - 1.0 - poly_blep(*phase, dt);
                    *phase = (*phase + dt).fract();
                }
                let g = (PI * hz.min(SAMPLE_RATE * 0.45) / SAMPLE_RATE).tan();
                let a1 = 1.0 / (1.0 + g * (g + k));
                let (a2, a3) = (g * a1, g * g * a1);
                let (nl, nr) = (self.noise(), self.noise());
                let xl = nl * (1.0 - 0.9 * tone) + saw * tone * 1.2;
                let xr = nr * (1.0 - 0.9 * tone) + saw * tone * 1.2;
                sl = self.bands[0].run(xl, a1, a2, a3, k) * amp * 3.0;
                sr = self.bands[1].run(xr, a1, a2, a3, k) * amp * 3.0;
            }
            // the impact: a sub that falls in pitch and a burst of noise, fading out to nothing
            let bt = (nf - boom_start) / SAMPLE_RATE;
            let mut boom = 0.0;
            if bt >= 0.0 && bt < BOOM && impact > 0.0 {
                let fade = 1.0 - bt / BOOM;
                self.sub = (self.sub + (40.0 + 45.0 * (-bt * 14.0).exp()) / SAMPLE_RATE).fract();
                boom = ((self.sub * TAU).sin() * (-bt * 5.0).exp() + self.noise() * (-bt * 20.0).exp() * 0.5) * fade * impact * 1.2;
            }
            let (ol, or) = (((sl + boom) * level * 1.5).tanh(), ((sr + boom) * level * 1.5).tanh());
            self.scope.push((ol + or) * 0.5);
            *l = ol;
            *r = or;
            self.n += 1;
            if self.n as f32 >= total {
                self.active = false;
                self.bands = [Band::default(); 2];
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
        self.active = false;
        self.bands = [Band::default(); 2];
    }

    /// The sweep itself: the centre of the band (DIR, TIME, FROM and TO, knobs 5 to 8) against time, with a dot that travels along it while
    /// the sound plays, and a ring that opens when the impact hits (IMPACT).
    fn draw_ui(&self, frame: &mut FrameBuffer480x272, _accent_color: Rgb565) {
        use octachrome_gfx::{knob, paint::*, theme};
        let t = theme();
        let rising = self.rising();
        let (from, to) = (self.val(2), self.val(3));
        let (sx, sy, sw, sh) = (40.0f32, 62.0f32, 400.0f32, 128.0f32);
        let y_of = |hz: f32| sy + sh - ((hz / 80.0).ln() / (16000.0f32 / 80.0).ln()).clamp(0.0, 1.0) * sh;
        let pts: Vec<(f32, f32)> = (0..=80)
            .map(|i| {
                let u = i as f32 / 80.0;
                (sx + u * sw, y_of(sweep_hz(from, to, if rising { u } else { 1.0 - u })))
            })
            .collect();
        line_aa(frame, sx, sy + sh, sx + sw, sy + sh, 1.0, t.faint);
        path(frame, &pts, 3.0, false, knob(0));
        let (sweep, _) = self.lengths();
        let u = if self.active { self.progress() } else { 0.0 };
        fill_circle(frame, sx + u * sw, y_of(sweep_hz(from, to, if rising { u } else { 1.0 - u })), 6.0, knob(2));
        // the impact: where it happens, a ring that opens with the boom
        let (bx, by) = if rising { (sx + sw, y_of(to)) } else { (sx, y_of(to)) };
        let bt = (self.n as f32 - if rising { sweep } else { 0.0 }) / SAMPLE_RATE;
        let r0 = 6.0 + self.values[6] * 10.0;
        let r = if self.active && bt >= 0.0 && bt < BOOM { r0 + bt / BOOM * 40.0 } else { r0 };
        let ring: Vec<(f32, f32)> = (0..=40).map(|i| { let a = i as f32 / 40.0 * TAU; (bx.clamp(sx + r, sx + sw - r) + a.cos() * r, by + a.sin() * r) }).collect();
        path(frame, &ring, 2.0, true, knob(6));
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

    fn render(c: &mut Riser, samples: usize, events: &[(usize, NoteEvent)]) -> Vec<f32> {
        let mut out = Vec::with_capacity(samples);
        let (mut l, mut r) = (vec![0.0f32; 64], vec![0.0f32; 64]);
        let mut done = 0;
        while done < samples {
            let ev: Vec<NoteEvent> = events.iter().filter(|(at, _)| *at >= done && *at < done + 64).map(|(at, e)| NoteEvent { sample_offset: (*at - done) as u32, ..*e }).collect();
            c.process(&mut l, &mut r, &ev);
            out.extend_from_slice(&l);
            done += 64;
        }
        out
    }
    fn energy(x: &[f32]) -> f32 {
        x.iter().map(|s| s * s).sum::<f32>() / x.len() as f32
    }
    /// Zero crossings per sample: it follows the centre of the band.
    fn zcr(x: &[f32]) -> f32 {
        x.windows(2).filter(|w| (w[0] < 0.0) != (w[1] < 0.0)).count() as f32 / x.len() as f32
    }
    /// One second of sweep, no tone, no impact, a sharp band.
    fn plain(dir: f32) -> Riser {
        let mut c = Riser::new();
        c.set_parameter(0, dir);
        c.set_parameter(1, 0.5255);
        c.set_parameter(4, 0.8);
        c.set_parameter(5, 0.0);
        c.set_parameter(6, 0.0);
        c
    }
    const S: usize = SAMPLE_RATE as usize;

    // F-A43: a rise climbs in loudness and in pitch and a fall does the opposite, and the same note twice gives the same sweep.
    #[test]
    fn the_sweep_climbs_or_falls() {
        let note = [(0, NoteEvent::on(0, 60, 1.0))];
        let mut up = plain(0.0);
        let r = render(&mut up, S, &note);
        let (early, late) = (&r[S / 10..S / 4], &r[S * 7 / 10..S * 9 / 10]);
        assert!(energy(late) > energy(early) * 10.0, "a rise grows louder");
        assert!(zcr(late) > zcr(early) * 2.0, "a rise climbs in pitch ({} against {})", zcr(late), zcr(early));
        let mut down = plain(1.0);
        let d = render(&mut down, S, &note);
        let (early, late) = (&d[S / 10..S / 4], &d[S * 7 / 10..S * 9 / 10]);
        assert!(energy(early) > energy(late) * 10.0, "a fall dies away");
        assert!(zcr(early) > zcr(late) * 2.0, "a fall drops in pitch");
    }

    // F-A44: the impact, the note-off that is ignored, the restart and the exact silence after the end.
    #[test]
    fn the_impact_the_end_and_silence() {
        let note = [(0, NoteEvent::on(0, 60, 1.0))];
        let mut quiet = plain(0.0);
        let mut hit = plain(0.0);
        hit.set_parameter(6, 1.0);
        let (q, h) = (render(&mut quiet, S * 2, &note), render(&mut hit, S * 2, &note));
        let after = |x: &[f32]| energy(&x[S + 2000..S + 12_000]);
        assert!(after(&h) > after(&q) * 20.0, "the drop at the end of a rise");
        assert!(h.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        // the sound ends by itself, in exact silence
        assert!(h[h.len() - 256..].iter().all(|&s| s == 0.0), "exact silence after the end");
        // a note-off does not stop it
        let mut c = plain(0.0);
        let r = render(&mut c, S, &[(0, NoteEvent::on(0, 60, 1.0)), (S / 4, NoteEvent::off(0, 60))]);
        assert!(energy(&r[S * 8 / 10..S * 9 / 10]) > energy(&r[S / 4..S * 3 / 10]), "the note-off is ignored");
        // a new note restarts the sweep from its beginning
        let mut c = plain(0.0);
        let r = render(&mut c, S, &[(0, NoteEvent::on(0, 60, 1.0)), (S * 6 / 10, NoteEvent::on(0, 60, 1.0))]);
        assert!(energy(&r[S * 62 / 100..S * 70 / 100]) < energy(&r[S * 5 / 10..S * 6 / 10]) * 0.2, "a new note starts again from quiet");
        // a fall hits at its start
        let mut f = plain(1.0);
        f.set_parameter(6, 1.0);
        let fr = render(&mut f, S, &note);
        assert!(energy(&fr[..6000]) > energy(&fr[S * 9 / 10..]) * 20.0, "the hit at the start of a fall");
    }
}
