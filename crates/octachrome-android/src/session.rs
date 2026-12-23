//! One MK3, from the moment it is opened until it is unplugged or the app lets go of it.

use crate::log;
use octachrome::{controller, demo, midi, projectfile, settings, App};
use octachrome_engine::{Engine, EngineCommand};
use octachrome_hw::mk3::Mk3Surface;
use std::{
    io,
    os::fd::OwnedFd,
    sync::{
        atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering::Relaxed},
        Arc, Mutex,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

#[derive(Clone, Copy)]
pub enum State {
    Opening = 1,
    Playing = 2,
    Failed = 3,
}

struct Shared {
    stop: Arc<AtomicBool>,
    state: AtomicU8,
    detail: Mutex<String>,
    /// Share of real time the engine takes, in thousandths.
    load: AtomicU32,
}

impl Shared {
    fn set(&self, state: State, detail: String) {
        log::line(&detail);
        *self.detail.lock().unwrap_or_else(|e| e.into_inner()) = detail;
        self.state.store(state as u8, Relaxed);
    }
}

pub struct Session {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Session {
    pub fn start(fd: io::Result<OwnedFd>, dir: String) -> Self {
        let shared = Arc::new(Shared {
            stop: Arc::new(AtomicBool::new(false)),
            state: AtomicU8::new(State::Opening as u8),
            detail: Mutex::new(String::new()),
            load: AtomicU32::new(0),
        });
        // The settings, projects and presets live under this folder: Android gives the app no HOME.
        // Set here, before any thread of ours reads it.
        std::env::set_var("XDG_CONFIG_HOME", dir);
        let of_thread = shared.clone();
        let thread = std::thread::Builder::new().name("octachrome".into()).spawn(move || {
            let end = fd.map_err(|e| format!("USB connection: {e}")).and_then(|fd| play(fd, &of_thread));
            // The other threads of the session end with it, also after an error.
            of_thread.stop.store(true, Relaxed);
            if let Err(e) = end {
                of_thread.set(State::Failed, e);
            }
        });
        if let Err(e) = &thread {
            shared.set(State::Failed, format!("starting: {e}"));
        }
        Self { shared, thread: thread.ok() }
    }

    pub fn state(&self) -> u8 {
        self.shared.state.load(Relaxed)
    }

    pub fn detail(&self) -> String {
        self.shared.detail.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.shared.stop.store(true, Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

const FRAME: Duration = Duration::from_nanos(1_000_000_000 / 60);
/// How often the measurements are said.
const REPORT: Duration = Duration::from_secs(5);

fn play(fd: OwnedFd, shared: &Arc<Shared>) -> Result<(), String> {
    let (surface, screens) = Mk3Surface::open_fd(fd).map_err(|e| e.to_string())?;
    if let Some(e) = screens {
        return Err(e.to_string());
    }
    log::line(surface.power_note());

    let (engine, mut handle, midi_rx) = demo::start_rig();
    let sync = handle.take_midi_sync();
    let (_midi, _link) = midi::spawn_linked(midi_rx, sync, Box::new(midi::NullPort), shared.stop.clone());
    let clock = {
        let shared = shared.clone();
        std::thread::Builder::new()
            .name("silent-clock".into())
            .spawn(move || silent_clock(engine, &shared))
            .map_err(|e| format!("starting the clock: {e}"))?
    };

    let mut app = App::new(surface, handle);
    if let Some(path) = settings::default_path() {
        app.ctl.settings = settings::Settings::load(&path);
        octachrome_gfx::set_theme(app.ctl.settings.theme);
        app.settings_path = Some(path);
    }
    app.handle.send(EngineCommand::MidiClock(app.ctl.settings.midi_clock));
    app.ctl.ui.settings.supply = app.surface.power_note().to_string();
    app.ctl.projects_dir = projectfile::default_dir();
    app.ctl.samples_dir = octachrome_cartridges::sampler::default_dir();
    app.ctl.watch_samples();
    app.ctl.presets_dir = controller::default_presets_dir();
    app.ctl.instruments_dir = controller::default_instruments_dir();
    app.ctl.look_at_instruments();

    shared.set(State::Playing, "playing".into());
    let result = frames(&mut app, shared);
    shared.stop.store(true, Relaxed);
    if result.is_ok() {
        let _ = app.shutdown();
        // The screens have a thread of their own: give it time to paint them black.
        std::thread::sleep(Duration::from_millis(150));
    }
    let _ = clock.join();
    result
}

/// Sixty frames a second until the app stops it or the MK3 goes away.
fn frames(app: &mut App<Mk3Surface>, shared: &Shared) -> Result<(), String> {
    let start = Instant::now();
    let mut next = start;
    let mut lit = None;
    let (mut count, mut busy, mut worst, mut events, mut since) = (0u32, Duration::ZERO, Duration::ZERO, 0usize, start);
    while !shared.stop.load(Relaxed) {
        // The light of the theme, again whenever the player changes it.
        let want = (octachrome_gfx::theme_id(), app.ctl.settings.screen, app.ctl.settings.pads);
        if lit != Some(want) {
            let look = settings::effective_light(octachrome_gfx::theme().light, want.1, want.2);
            app.surface.set_look(look).map_err(|e| e.to_string())?;
            lit = Some(want);
        }
        // Nothing to choose yet in SETTINGS: no audio or MIDI devices (steps 4 and 6).
        app.ctl.requests.clear();

        let began = Instant::now();
        let stats = app.frame(start.elapsed().as_millis() as u64).map_err(|e| e.to_string())?;
        let took = began.elapsed();
        count += 1;
        busy += took;
        worst = worst.max(took);
        events += stats.events;
        if since.elapsed() >= REPORT {
            let line = format!(
                "{:.0} fps, frame {:.1} ms (worst {:.1}), engine {:.0} %, {events} events",
                count as f32 / since.elapsed().as_secs_f32(),
                busy.as_secs_f32() * 1000.0 / count as f32,
                worst.as_secs_f32() * 1000.0,
                shared.load.load(Relaxed) as f32 / 10.0,
            );
            shared.set(State::Playing, line);
            (count, busy, worst, events, since) = (0, Duration::ZERO, Duration::ZERO, 0, Instant::now());
        }

        next += FRAME;
        match next.checked_duration_since(Instant::now()) {
            Some(d) => std::thread::sleep(d),
            None => next = Instant::now(), // late: go on from now, do not race through the missed ones
        }
    }
    Ok(())
}

/// Runs the engine at its real pace and throws the audio away.
fn silent_clock(mut engine: Engine, shared: &Shared) {
    const BLOCK: usize = 128;
    let rate = octachrome_cartridge::SAMPLE_RATE as f64;
    let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
    let mut start = Instant::now();
    let (mut done, mut busy) = (0u64, Duration::ZERO);
    while !shared.stop.load(Relaxed) {
        let due = (start.elapsed().as_secs_f64() * rate) as u64;
        // After a long stop (the device slept) go on from now.
        if due > done + rate as u64 {
            (start, done, busy) = (Instant::now(), 0, Duration::ZERO);
            continue;
        }
        while done + BLOCK as u64 <= due {
            let began = Instant::now();
            engine.render(&mut l, &mut r);
            busy += began.elapsed();
            done += BLOCK as u64;
        }
        if done >= rate as u64 {
            shared.load.store((busy.as_secs_f64() / (done as f64 / rate) * 1000.0) as u32, Relaxed);
            start += Duration::from_secs_f64(done as f64 / rate);
            (done, busy) = (0, Duration::ZERO);
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}
