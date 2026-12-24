//! What the app's own screen shows of what is being played: lines of `key=value`, which `Panel.kt` reads. A new fact is
//! one more line here and one more row there; a key that the app does not know is ignored.

use crate::{midi::Midi, session::Seat, sound::Sound};
use octachrome::App;
use octachrome_gfx::{theme, Rgb565};
use octachrome_ui::icons;
use std::{fmt::Write, sync::atomic::Ordering::Relaxed};

fn hex(c: Rgb565) -> String {
    let (r, g, b) = c.to_rgb888();
    format!("{r:02x}{g:02x}{b:02x}")
}

pub fn describe(app: &App<Seat>, sound: &mut Sound, midi: &Midi) -> String {
    let (h, t) = (&app.handle, theme());
    let s = &h.status;
    let mut out = String::with_capacity(512);
    let mut line = |key: &str, value: &dyn std::fmt::Display| {
        let _ = writeln!(out, "{key}={value}");
    };
    line("playing", &u8::from(s.playing.load(Relaxed)));
    line("tick", &s.tick.load(Relaxed));
    line("bpm", &h.project.bpm);
    for (key, colour) in [
        ("fg", t.fg),
        ("dim", t.dim),
        ("faint", t.faint),
        ("panel", t.panel),
        ("rec", t.rec),
    ] {
        line(key, &hex(colour));
    }
    for (i, slot) in h.slots.iter().enumerate() {
        // The engine holds the instrument while it renders: if it is busy the name waits for the next time.
        let name = match slot {
            None => String::new(),
            Some(c) => c
                .try_lock()
                .map_or("…".into(), |c| icons::label(&c.info().name)),
        };
        let muted = u8::from(s.muted(i, h.project.tracks[i].muted));
        let level = s.peak(i).clamp(0.0, 1.0);
        line(
            &format!("track{i}"),
            &format!("{}|{muted}|{level:.3}|{name}", hex(t.tracks[i])),
        );
    }
    let (load, gaps) = sound.health();
    line("load", &load);
    line("gaps", &gaps);
    if let Some(e) = sound.error() {
        line("no_sound", &e.replace('\n', " "));
    }
    let (output, input) = midi.ports();
    line("midi_out", &u8::from(output));
    line("midi_in", &u8::from(input));
    out
}
