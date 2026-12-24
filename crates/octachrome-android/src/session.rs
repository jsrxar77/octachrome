//! What is being played, from the first time the MK3 is plugged in until the app ends. The MK3 can come and go: while it
//! is not there everything stays in memory and waits.

use crate::{cpu, log, midi::Midi, panel, sound::Sound};
use octachrome::{
    controller, demo,
    midi::{spawn_linked, NullPort},
    projectfile, settings, App,
};
use octachrome_engine::EngineCommand;
use octachrome_hw::{
    mk3::{
        usb_midi::{MidiReader, MidiWriter},
        Mk3Surface,
    },
    ControlEvent, ControlSurface, FrameBuffer480x272, HwError, HwResult, LedFrame, Rect, Screen,
};
use std::{
    io,
    os::fd::OwnedFd,
    sync::{
        atomic::{AtomicBool, AtomicU8, Ordering::Relaxed},
        Arc, Condvar, Mutex,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

#[derive(Clone, Copy)]
pub enum State {
    Opening = 1,
    Playing = 2,
    Failed = 3,
    /// The MK3 was let go of; what was being played waits for it.
    Waiting = 4,
}

/// Two connections to the MK3: one for the screens and the controls, one for the sound (see `usb_audio.rs`).
pub struct Connections {
    pub controls: io::Result<OwnedFd>,
    pub audio: io::Result<OwnedFd>,
}

struct Shared {
    stop: Arc<AtomicBool>,
    /// Asks the session to let go of the MK3.
    let_go: AtomicBool,
    state: AtomicU8,
    detail: Mutex<String>,
    /// What the app's screen shows, and whether it asked for it since the last time.
    status: Mutex<String>,
    wanted: AtomicBool,
    /// The MK3 to take next. The condition says that it, or the state, changed.
    next: Mutex<Option<Connections>>,
    changed: Condvar,
}

impl Shared {
    fn set(&self, state: State, detail: String) {
        log::line(&detail);
        *self.detail.lock().unwrap_or_else(|e| e.into_inner()) = detail;
        // With the lock held, so whoever waits for the state does not miss it.
        let _next = self.next.lock().unwrap_or_else(|e| e.into_inner());
        self.state.store(state as u8, Relaxed);
        self.changed.notify_all();
    }

    /// The next MK3, or `None` when the session ends.
    fn wait_for_mk3(&self) -> Option<Connections> {
        let mut next = self.next.lock().unwrap_or_else(|e| e.into_inner());
        while !self.stop.load(Relaxed) {
            if let Some(c) = next.take() {
                self.let_go.store(false, Relaxed);
                return Some(c);
            }
            next = self.changed.wait(next).unwrap_or_else(|e| e.into_inner());
        }
        None
    }
}

pub struct Session {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Session {
    pub fn start(first: Connections, dir: String) -> Self {
        let shared = Arc::new(Shared {
            stop: Arc::new(AtomicBool::new(false)),
            let_go: AtomicBool::new(false),
            state: AtomicU8::new(State::Opening as u8),
            detail: Mutex::new(String::new()),
            status: Mutex::new(String::new()),
            wanted: AtomicBool::new(true),
            next: Mutex::new(Some(first)),
            changed: Condvar::new(),
        });
        // The settings, projects and presets live under this folder: Android gives the app no HOME.
        // Set here, before any thread of ours reads it.
        std::env::set_var("XDG_CONFIG_HOME", dir);
        let of_thread = shared.clone();
        let thread = std::thread::Builder::new()
            .name("octachrome".into())
            .spawn(move || {
                let end = play(&of_thread);
                // The other threads of the session end with it, also after an error.
                of_thread.stop.store(true, Relaxed);
                if let Err(e) = end {
                    of_thread.set(State::Failed, e);
                }
            });
        if let Err(e) = &thread {
            shared.set(State::Failed, format!("starting: {e}"));
        }
        Self {
            shared,
            thread: thread.ok(),
        }
    }

    /// The MK3 is back: go on with it. False if this session is over and a new one is needed.
    pub fn attach(&self, mk3: Connections) -> bool {
        if self.shared.stop.load(Relaxed) {
            return false;
        }
        self.release();
        self.shared.set(State::Opening, String::new());
        *self.shared.next.lock().unwrap_or_else(|e| e.into_inner()) = Some(mk3);
        self.shared.changed.notify_all();
        true
    }

    /// Let go of the MK3 and keep what is being played. Returns when it is done.
    pub fn release(&self) {
        let mut next = self.shared.next.lock().unwrap_or_else(|e| e.into_inner());
        if next.take().is_some() {
            // It had not been opened yet.
            self.shared.state.store(State::Waiting as u8, Relaxed);
        }
        self.shared.let_go.store(true, Relaxed);
        let holds = |s: u8| s == State::Playing as u8 || s == State::Opening as u8;
        // It takes a frame and the time to paint the screens black.
        let until = Instant::now() + Duration::from_secs(2);
        while holds(self.state()) && Instant::now() < until {
            let left = until.saturating_duration_since(Instant::now());
            next = self
                .shared
                .changed
                .wait_timeout(next, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }

    pub fn state(&self) -> u8 {
        self.shared.state.load(Relaxed)
    }

    /// What is being played as of the last time this was asked: each call asks for the next one.
    pub fn status(&self) -> String {
        self.shared.wanted.store(true, Relaxed);
        self.shared
            .status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn detail(&self) -> String {
        self.shared
            .detail
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        {
            let _next = self.shared.next.lock().unwrap_or_else(|e| e.into_inner());
            self.shared.stop.store(true, Relaxed);
            self.shared.changed.notify_all();
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// The place of the MK3 in the app: empty while it is unplugged. The old one has to be gone before the new one is
/// opened, because it holds the interfaces.
pub struct Seat(Option<Mk3Surface>);

impl Seat {
    fn mk3(&mut self) -> HwResult<&mut Mk3Surface> {
        self.0
            .as_mut()
            .ok_or_else(|| HwError("the MK3 is not there".into()))
    }
    fn here(&self) -> HwResult<&Mk3Surface> {
        self.0
            .as_ref()
            .ok_or_else(|| HwError("the MK3 is not there".into()))
    }
    pub fn midi_out(&self) -> HwResult<MidiWriter> {
        self.here()?.midi_out()
    }
    pub fn midi_in(&self) -> HwResult<MidiReader> {
        self.here()?.midi_in()
    }
}

impl ControlSurface for Seat {
    fn name(&self) -> &str {
        self.0.as_ref().map_or("no MK3", |s| s.name())
    }
    fn poll(&mut self, out: &mut Vec<ControlEvent>) -> HwResult<()> {
        self.mk3()?.poll(out)
    }
    fn write_leds(&mut self, leds: &LedFrame) -> HwResult<()> {
        self.mk3()?.write_leds(leds)
    }
    fn write_screen(
        &mut self,
        screen: Screen,
        fb: &FrameBuffer480x272,
        rects: &[Rect],
    ) -> HwResult<()> {
        self.mk3()?.write_screen(screen, fb, rects)
    }
}

const FRAME: Duration = Duration::from_nanos(1_000_000_000 / 60);
/// How often the measurements are said.
const REPORT: Duration = Duration::from_secs(5);

fn play(shared: &Arc<Shared>) -> Result<(), String> {
    // Before anything else: the threads started from here (the screens') are born with it.
    log::line(&format!("frames: {}", cpu::hurry(cpu::DISPLAY)));

    let (engine, mut handle, midi_rx) = demo::start_rig();
    let sync = handle.take_midi_sync();
    let (_thread, link) = spawn_linked(midi_rx, sync, Box::new(NullPort), shared.stop.clone());
    let mut midi = Midi::new(link);
    let mut sound = Sound::start(engine, shared.stop.clone())?;

    let mut app = App::new(Seat(None), handle);
    if let Some(path) = settings::default_path() {
        app.ctl.settings = settings::Settings::load(&path);
        octachrome_gfx::set_theme(app.ctl.settings.theme);
        app.settings_path = Some(path);
    }
    app.handle
        .send(EngineCommand::MidiClock(app.ctl.settings.midi_clock));
    app.ctl.projects_dir = projectfile::default_dir();
    app.ctl.samples_dir = octachrome_cartridges::sampler::default_dir();
    app.ctl.watch_samples();
    app.ctl.presets_dir = controller::default_presets_dir();
    app.ctl.instruments_dir = controller::default_instruments_dir();
    app.ctl.look_at_instruments();

    let start = Instant::now();
    while let Some(mk3) = shared.wait_for_mk3() {
        let end = open(mk3.controls).and_then(|surface| {
            app.ctl.ui.settings.supply = surface.power_note().to_string();
            log::line(surface.power_note());
            app.surface = Seat(Some(surface));
            app.invalidate();
            sound.attach(mk3.audio);
            midi.attach(&app);
            shared.set(State::Playing, "playing".into());
            frames(&mut app, &mut sound, &mut midi, shared, start)
        });
        midi.detach();
        sound.detach();
        if end.is_ok() {
            let _ = app.shutdown();
            // The screens have a thread of their own: give it time to paint them black.
            std::thread::sleep(Duration::from_millis(150));
        }
        app.surface = Seat(None);
        match end {
            Ok(()) => shared.set(State::Waiting, "waiting for the MK3".into()),
            Err(e) => shared.set(State::Failed, e),
        }
    }
    Ok(())
}

fn open(fd: io::Result<OwnedFd>) -> Result<Mk3Surface, String> {
    let fd = fd.map_err(|e| format!("USB connection: {e}"))?;
    let (surface, screens) = Mk3Surface::open_fd(fd).map_err(|e| e.to_string())?;
    screens.map_or(Ok(surface), |e| Err(e.to_string()))
}

/// Sixty frames a second until the app lets go of the MK3 (`Ok`) or it goes away. `start` is the session's: the clock of
/// the frames does not go back when the MK3 changes.
fn frames(
    app: &mut App<Seat>,
    sound: &mut Sound,
    midi: &mut Midi,
    shared: &Shared,
    start: Instant,
) -> Result<(), String> {
    let mut next = Instant::now();
    let mut lit = None;
    let (mut count, mut busy, mut worst, mut events, mut since) =
        (0u32, Duration::ZERO, Duration::ZERO, 0usize, next);
    while !shared.stop.load(Relaxed) && !shared.let_go.load(Relaxed) {
        // The light of the theme, again whenever the player changes it.
        let want = (
            octachrome_gfx::theme_id(),
            app.ctl.settings.screen,
            app.ctl.settings.pads,
        );
        if lit != Some(want) {
            let look = settings::effective_light(octachrome_gfx::theme().light, want.1, want.2);
            app.surface
                .mk3()
                .and_then(|s| s.set_look(look))
                .map_err(|e| e.to_string())?;
            lit = Some(want);
        }
        midi.frame(app);

        let began = Instant::now();
        let stats = app
            .frame(start.elapsed().as_millis() as u64)
            .map_err(|e| e.to_string())?;
        if shared.wanted.swap(false, Relaxed) {
            let text = panel::describe(app, sound, midi);
            *shared.status.lock().unwrap_or_else(|e| e.into_inner()) = text;
        }
        let took = began.elapsed();
        count += 1;
        busy += took;
        worst = worst.max(took);
        events += stats.events;
        if count % 60 == 0 {
            cpu::stay_fast();
        }
        if since.elapsed() >= REPORT {
            let mut line = format!(
                "{:.0} fps, frame {:.1} ms (worst {:.1}), {events} events, {}",
                count as f32 / since.elapsed().as_secs_f32(),
                busy.as_secs_f32() * 1000.0 / count as f32,
                worst.as_secs_f32() * 1000.0,
                sound.report(),
            );
            if let Some(e) = sound.error() {
                line = format!("no sound: {e}\n{line}");
            }
            shared.set(State::Playing, line);
            (count, busy, worst, events, since) =
                (0, Duration::ZERO, Duration::ZERO, 0, Instant::now());
        }

        next += FRAME;
        match next.checked_duration_since(Instant::now()) {
            Some(d) => std::thread::sleep(d),
            None => next = Instant::now(), // late: go on from now, do not race through the missed ones
        }
    }
    Ok(())
}
