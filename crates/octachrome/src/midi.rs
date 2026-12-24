//! MIDI output for the MidiOutBridge cartridge.
//!
//! The bridge queues messages on the audio thread; [`spawn`] drains that
//! queue on its own thread and writes them to a port:
//!
//! * Linux: the ALSA raw-MIDI node of the MK3's DIN jacks
//!   (`/dev/snd/midiC<card>D0`), or `OCTACHROME_MIDI_PORT=/dev/snd/midiC1D0`.
//! * macOS: a CoreMIDI port via `midir` whose name contains "Maschine", or
//!   `OCTACHROME_MIDI_PORT=<name substring>`.
//!
//! Messages go out at their `sample_time`, not when they are drained: see [`Dejitter`]. They leave a fixed [`LATENCY`] after the audio
//! block that made them was rendered, so the gaps between them are the ones the sequencer made (the jitter that is left is the 1 ms
//! of the thread's sleep, not a whole audio block).

use octachrome_cartridges::MidiMessage;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::Duration,
};

pub trait MidiPort: Send {
    fn send(&mut self, bytes: &[u8]) -> anyhow::Result<()>;
    fn name(&self) -> String;
}

/// Swallows everything (no port found, or the simulator).
pub struct NullPort;
impl MidiPort for NullPort {
    fn send(&mut self, _: &[u8]) -> anyhow::Result<()> {
        Ok(())
    }
    fn name(&self) -> String {
        "none".into()
    }
}

/// The MIDI output ports the system has, by the names the player sees in SETTINGS.
#[cfg(target_os = "linux")]
pub fn list_ports() -> Vec<String> {
    linux_ports().into_iter().map(|(label, _)| label).collect()
}

/// (name the player sees, device node) of every raw-MIDI node of the sound cards: `Maschine MK3 · midiC1D0`.
#[cfg(target_os = "linux")]
fn linux_ports() -> Vec<(String, String)> {
    let cards = std::fs::read_to_string("/proc/asound/cards").unwrap_or_default();
    // " 1 [MK3            ]: USB-Audio - Maschine MK3": the number, and the long name after the dash
    let name_of = |card: &str| {
        cards
            .lines()
            .find(|l| l.split_whitespace().next() == Some(card))
            .and_then(|l| l.split(" - ").nth(1))
            .map(|n| n.trim().to_string())
    };
    let mut nodes: Vec<String> = std::fs::read_dir("/dev/snd")
        .map(|d| d.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.starts_with("midiC")).collect())
        .unwrap_or_default();
    nodes.sort();
    nodes
        .into_iter()
        .map(|node| {
            let card = node.trim_start_matches("midiC").split('D').next().unwrap_or("").to_string();
            let label = match name_of(&card) {
                Some(n) => format!("{n} · {node}"),
                None => node.clone(),
            };
            (label, format!("/dev/snd/{node}"))
        })
        .collect()
}

#[cfg(target_os = "linux")]
pub fn open_port(want: Option<&str>) -> anyhow::Result<Box<dyn MidiPort>> {
    use anyhow::Context;
    use std::io::Write;
    struct Raw(std::fs::File, String);
    impl MidiPort for Raw {
        fn send(&mut self, bytes: &[u8]) -> anyhow::Result<()> {
            self.0.write_all(bytes)?;
            Ok(())
        }
        fn name(&self) -> String {
            self.1.clone()
        }
    }
    let want = std::env::var("OCTACHROME_MIDI_PORT").ok().or_else(|| want.map(str::to_string));
    let ports = linux_ports();
    let (label, path) = match want {
        // a device node, or part of the name the player saw
        Some(w) if w.starts_with("/dev/") => (w.clone(), w),
        Some(w) => ports.into_iter().find(|(l, _)| l.contains(&w)).with_context(|| format!("no MIDI port matching {w:?}"))?,
        None => ports.into_iter().find(|(l, _)| l.contains("Maschine")).context("no Maschine sound card (choose a port in SETTINGS or set OCTACHROME_MIDI_PORT)")?,
    };
    let f = std::fs::OpenOptions::new().write(true).open(&path).with_context(|| format!("opening {path}"))?;
    Ok(Box::new(Raw(f, label)))
}

#[cfg(all(target_os = "macos", feature = "midi"))]
pub fn list_ports() -> Vec<String> {
    midir::MidiOutput::new("Octachrome").map(|o| o.ports().iter().filter_map(|p| o.port_name(p).ok()).collect()).unwrap_or_default()
}

#[cfg(all(target_os = "macos", feature = "midi"))]
pub fn open_port(want: Option<&str>) -> anyhow::Result<Box<dyn MidiPort>> {
    use anyhow::{anyhow, Context};
    struct Core(midir::MidiOutputConnection, String);
    impl MidiPort for Core {
        fn send(&mut self, bytes: &[u8]) -> anyhow::Result<()> {
            self.0.send(bytes).map_err(|e| anyhow!("{e}"))
        }
        fn name(&self) -> String {
            self.1.clone()
        }
    }
    let want = std::env::var("OCTACHROME_MIDI_PORT").ok().or_else(|| want.map(str::to_string)).unwrap_or_else(|| "Maschine".into());
    let out = midir::MidiOutput::new("Octachrome").context("CoreMIDI")?;
    let port = out
        .ports()
        .into_iter()
        .find(|p| out.port_name(p).is_ok_and(|n| n.contains(&want)))
        .with_context(|| format!("no MIDI output matching {want:?}"))?;
    let name = out.port_name(&port).unwrap_or_default();
    let conn = out.connect(&port, "octachrome-out").map_err(|e| anyhow!("{e}"))?;
    Ok(Box::new(Core(conn, name)))
}

#[cfg(not(any(target_os = "linux", all(target_os = "macos", feature = "midi"))))]
pub fn list_ports() -> Vec<String> {
    Vec::new()
}

#[cfg(not(any(target_os = "linux", all(target_os = "macos", feature = "midi"))))]
pub fn open_port(_: Option<&str>) -> anyhow::Result<Box<dyn MidiPort>> {
    anyhow::bail!("no MIDI backend on this platform/feature set")
}

// ---- MIDI in ------------------------------------------------------------------------------------------------------------------------

/// A MIDI input that is open: messages come out of `rx` as whole messages (a status byte and its data) with the time they came in, in
/// microseconds from any fixed moment (only the differences mean something), until it is dropped. Of the real-time messages the clock,
/// start, continue and stop come as one byte each; the rest, and system exclusive, are left out.
pub struct MidiIn {
    pub rx: std::sync::mpsc::Receiver<(Vec<u8>, u64)>,
    pub name: String,
    /// What keeps the port open: the connection, or the thread that reads the node (stopped when this is dropped).
    _keep: Box<dyn std::any::Any + Send>,
}

impl MidiIn {
    /// An input read by someone else (Android): `keep` is dropped with it, to close the port.
    pub fn new(rx: std::sync::mpsc::Receiver<(Vec<u8>, u64)>, name: String, keep: Box<dyn std::any::Any + Send>) -> Self {
        Self { rx, name, _keep: keep }
    }
}

/// Puts a stream of bytes together into messages, with running status (a status byte is not repeated while it stays the same).
#[derive(Default)]
pub struct Parser {
    status: u8,
    data: Vec<u8>,
    skipping: bool,
}

impl Parser {
    /// Feed one byte; a whole message comes back when it is complete.
    pub fn push(&mut self, b: u8) -> Option<Vec<u8>> {
        if b >= 0xF8 {
            // real time: it may fall in the middle of anything and does not disturb it; only the clock and the transport are wanted
            return matches!(b, 0xF8 | 0xFA | 0xFB | 0xFC).then(|| vec![b]);
        }
        if b >= 0x80 {
            self.data.clear();
            self.skipping = b == 0xF0; // system exclusive runs until the byte that ends it
            // the song position pointer (two data bytes) is wanted; the rest of the system messages are not
            self.status = if b == 0xF2 || b < 0xF0 { b } else { 0 };
            return None;
        }
        if self.skipping || self.status == 0 {
            return None;
        }
        self.data.push(b);
        let need = match self.status & 0xF0 {
            0xC0 | 0xD0 => 1,
            _ => 2,
        };
        if self.data.len() == need {
            let mut m = vec![self.status];
            m.append(&mut self.data);
            if self.status == 0xF2 {
                self.status = 0; // a system message has no running status
            }
            return Some(m);
        }
        None
    }
}

#[cfg(target_os = "linux")]
pub fn list_inputs() -> Vec<String> {
    linux_ports().into_iter().map(|(label, _)| label).collect()
}

#[cfg(target_os = "linux")]
pub fn open_input(want: &str) -> anyhow::Result<MidiIn> {
    use anyhow::Context;
    use std::os::unix::fs::OpenOptionsExt;
    let (label, path) = match want {
        w if w.starts_with("/dev/") => (w.to_string(), w.to_string()),
        w => linux_ports().into_iter().find(|(l, _)| l.contains(w)).with_context(|| format!("no MIDI port matching {w:?}"))?,
    };
    // read without waiting, so that the thread can see that it has been told to stop
    let mut f = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(&path).with_context(|| format!("opening {path}"))?;
    let (tx, rx) = std::sync::mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let handle = thread::Builder::new()
        .name("octachrome-midi-in".into())
        .spawn(move || {
            use std::io::Read;
            let (mut parser, mut buf) = (Parser::default(), [0u8; 64]);
            let t0 = std::time::Instant::now();
            while !flag.load(Ordering::Relaxed) {
                match f.read(&mut buf) {
                    Ok(0) => thread::sleep(Duration::from_millis(2)),
                    Ok(n) => {
                        for &b in &buf[..n] {
                            if let Some(m) = parser.push(b) {
                                if tx.send((m, t0.elapsed().as_micros() as u64)).is_err() {
                                    return;
                                }
                            }
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => thread::sleep(Duration::from_millis(2)),
                    Err(_) => return,
                }
            }
        })
        .context("starting the MIDI input thread")?;
    struct Keep(Arc<AtomicBool>, Option<thread::JoinHandle<()>>);
    impl Drop for Keep {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Relaxed);
            if let Some(h) = self.1.take() {
                let _ = h.join();
            }
        }
    }
    Ok(MidiIn { rx, name: label, _keep: Box::new(Keep(stop, Some(handle))) })
}

#[cfg(all(target_os = "macos", feature = "midi"))]
pub fn list_inputs() -> Vec<String> {
    midir::MidiInput::new("Octachrome").map(|i| i.ports().iter().filter_map(|p| i.port_name(p).ok()).collect()).unwrap_or_default()
}

#[cfg(all(target_os = "macos", feature = "midi"))]
pub fn open_input(want: &str) -> anyhow::Result<MidiIn> {
    use anyhow::{anyhow, Context};
    let input = midir::MidiInput::new("Octachrome").context("CoreMIDI")?;
    let port = input
        .ports()
        .into_iter()
        .find(|p| input.port_name(p).is_ok_and(|n| n.contains(want)))
        .with_context(|| format!("no MIDI input matching {want:?}"))?;
    let name = input.port_name(&port).unwrap_or_default();
    let (tx, rx) = std::sync::mpsc::channel();
    let mut parser = Parser::default();
    // CoreMIDI hands over whole messages; the parser only drops what is not wanted and keeps the same shape for every port
    let conn = input
        .connect(
            &port,
            "octachrome-in",
            move |stamp, bytes, _| {
                for &b in bytes {
                    if let Some(m) = parser.push(b) {
                        let _ = tx.send((m, stamp));
                    }
                }
            },
            (),
        )
        .map_err(|e| anyhow!("{e}"))?;
    Ok(MidiIn { rx, name, _keep: Box::new(conn) })
}

#[cfg(not(any(target_os = "linux", all(target_os = "macos", feature = "midi"))))]
pub fn list_inputs() -> Vec<String> {
    Vec::new()
}

#[cfg(not(any(target_os = "linux", all(target_os = "macos", feature = "midi"))))]
pub fn open_input(_: &str) -> anyhow::Result<MidiIn> {
    anyhow::bail!("no MIDI backend on this platform/feature set")
}

/// The port that is opened when the player has chosen none: the MK3's own.
pub fn open_default() -> anyhow::Result<Box<dyn MidiPort>> {
    open_port(None)
}

/// How long a message waits, after the audio block that made it was rendered, so that the ones of a block can be spread over the
/// block's own time: a little more than the 2.7 ms of a block of 128 frames.
pub const LATENCY: Duration = Duration::from_millis(4);

/// Turns the sample time of a message into the moment it is written. The audio thread renders blocks ahead of the sound and the MIDI
/// thread sees them in bursts; the one thing that is certain is that a message cannot arrive before its block was rendered. So the
/// difference between when messages arrive and their sample time is followed at its smallest (and let to creep up by 50 ppm, for a
/// sound card whose clock runs slow), and a message leaves at its sample time plus that, plus [`LATENCY`]. The messages of a block arrive
/// together, so only the first of each batch is used for that difference (the others would pull it down to the arrival of the last one
/// and the whole burst would leave at once); it undershoots by the offset of that first message inside its block, which is less than
/// the block, so nothing leaves before its block was rendered.
pub struct Dejitter {
    origin: std::time::Instant,
    /// Seconds: the smallest `arrival - sample_time` seen, in the time since `origin`.
    base: Option<f64>,
    last: f64,
}

impl Dejitter {
    pub fn new(origin: std::time::Instant) -> Self {
        Self { origin, base: None, last: 0.0 }
    }

    /// When a message of this sample time that arrives at `now` is to be written.
    pub fn due(&mut self, sample_time: u64, now: std::time::Instant, first_of_batch: bool) -> std::time::Instant {
        let t = sample_time as f64 / octachrome_cartridge::SAMPLE_RATE as f64;
        let arrival = now.saturating_duration_since(self.origin).as_secs_f64();
        let d = arrival - t;
        let base = match self.base {
            Some(b) if first_of_batch => (b + 5e-5 * (arrival - self.last).max(0.0)).min(d),
            Some(b) => b,
            None => d,
        };
        self.base = Some(base);
        if first_of_batch {
            self.last = arrival;
        }
        let at = (t + base).max(0.0);
        self.origin + Duration::from_secs_f64(at) + LATENCY
    }
}

/// A message waiting for its moment.
struct Waiting {
    at: std::time::Instant,
    bytes: [u8; 3],
    len: u8,
}

/// What the thread that writes to the port can be told to do while it runs.
enum Command {
    /// Use this port from now on (the old one is silenced first).
    Switch(Box<dyn MidiPort>),
    /// Play a short note on channel 1, to hear whether what is plugged in answers.
    Test,
    /// Silence everything: all notes and all sound off on the sixteen channels.
    Panic,
}

/// The way to the thread that writes to the port, for SETTINGS.
#[derive(Clone)]
pub struct Link {
    tx: std::sync::mpsc::Sender<Command>,
    name: Arc<std::sync::Mutex<String>>,
}

impl Link {
    pub fn switch(&self, port: Box<dyn MidiPort>) {
        let _ = self.tx.send(Command::Switch(port));
    }
    pub fn test(&self) {
        let _ = self.tx.send(Command::Test);
    }
    pub fn panic(&self) {
        let _ = self.tx.send(Command::Panic);
    }
    /// The port that is open.
    pub fn name(&self) -> String {
        self.name.lock().map(|n| n.clone()).unwrap_or_default()
    }
}

/// The messages that silence a port: all sound off and all notes off, on every channel.
pub fn panic_messages() -> Vec<[u8; 3]> {
    (0..16u8).flat_map(|ch| [[0xB0 | ch, 120, 0], [0xB0 | ch, 123, 0]]).collect()
}

/// Drain `rx` into `port` until `stop` is set.
pub fn spawn(rx: rtrb::Consumer<MidiMessage>, port: Box<dyn MidiPort>, stop: Arc<AtomicBool>) -> thread::JoinHandle<()> {
    spawn_linked(rx, None, port, stop).0
}

/// Like [`spawn`], and the [`Link`] through which SETTINGS can switch the port, play a test note and silence it. `sync` is the engine's
/// MIDI clock (start, clock, stop). Both it and the notes are written at their sample time (see [`Dejitter`]).
pub fn spawn_linked(
    mut rx: rtrb::Consumer<MidiMessage>,
    mut sync: Option<rtrb::Consumer<octachrome_engine::SyncMessage>>,
    port: Box<dyn MidiPort>,
    stop: Arc<AtomicBool>,
) -> (thread::JoinHandle<()>, Link) {
    let (tx, cmds) = std::sync::mpsc::channel();
    let name = Arc::new(std::sync::Mutex::new(port.name()));
    let link = Link { tx, name: name.clone() };
    let mut port = port;
    let handle = thread::Builder::new()
        .name("octachrome-midi".into())
        .spawn(move || {
            let mut note_off_at: Option<std::time::Instant> = None;
            let origin = std::time::Instant::now();
            let (mut notes_clock, mut sync_clock) = (Dejitter::new(origin), Dejitter::new(origin));
            let mut notes: std::collections::VecDeque<Waiting> = std::collections::VecDeque::with_capacity(2048);
            let mut clocks: std::collections::VecDeque<Waiting> = std::collections::VecDeque::with_capacity(2048);
            while !stop.load(Ordering::Relaxed) {
                while let Ok(c) = cmds.try_recv() {
                    match c {
                        Command::Switch(next) => {
                            for m in panic_messages() {
                                let _ = port.send(&m);
                            }
                            if let Ok(mut n) = name.lock() {
                                *n = next.name();
                            }
                            port = next;
                        }
                        Command::Test => {
                            let _ = port.send(&[0x90, 60, 100]);
                            note_off_at = Some(std::time::Instant::now() + Duration::from_millis(300));
                        }
                        Command::Panic => {
                            for m in panic_messages() {
                                let _ = port.send(&m);
                            }
                        }
                    }
                }
                if note_off_at.is_some_and(|t| std::time::Instant::now() >= t) {
                    let _ = port.send(&[0x80, 60, 0]);
                    note_off_at = None;
                }
                let now = std::time::Instant::now();
                let (mut first_clock, mut first_note) = (true, true);
                while let Some(m) = sync.as_mut().and_then(|s| s.pop().ok()) {
                    let (bytes, len) = if m.byte == 0xF2 { ([0xF2, m.data[0], m.data[1]], 3) } else { ([m.byte, 0, 0], 1) };
                    if clocks.len() < 2048 {
                        clocks.push_back(Waiting { at: sync_clock.due(m.sample_time, now, first_clock), bytes, len });
                        first_clock = false;
                    }
                }
                while let Ok(m) = rx.pop() {
                    if notes.len() < 2048 {
                        notes.push_back(Waiting { at: notes_clock.due(m.sample_time, now, first_note), bytes: m.bytes, len: m.len });
                        first_note = false;
                    }
                }
                // what is due goes out, the clock first: it is the message that is late if it waits
                let now = std::time::Instant::now();
                for q in [&mut clocks, &mut notes] {
                    while q.front().is_some_and(|w| w.at <= now) {
                        let w = q.pop_front().unwrap();
                        if let Err(e) = port.send(&w.bytes[..w.len as usize]) {
                            eprintln!("midi: {e}");
                        }
                    }
                }
                thread::sleep(Duration::from_millis(1));
            }
        })
        .expect("spawn midi thread");
    (handle, link)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    // F-M04
    #[test]
    fn the_parser_makes_whole_messages_of_a_stream() {
        let mut p = Parser::default();
        let mut got = Vec::new();
        // a note on, the clock in the middle of the next one, running status (no status byte), a program change, a sysex, then a note off;
        // the active sensing (0xFE) is left out, and a song position pointer comes whole and does not leave a running status behind
        for b in [0x90, 60, 100, 0xF8, 0x3E, 0xFE, 0xF8, 0x64, 0xC1, 5, 0xF0, 1, 2, 3, 0xF7, 0xF2, 8, 1, 9, 9, 0x80, 60, 0] {
            if let Some(m) = p.push(b) {
                got.push(m);
            }
        }
        assert_eq!(got, vec![vec![0x90, 60, 100], vec![0xF8], vec![0xF8], vec![0x90, 0x3E, 0x64], vec![0xC1, 5], vec![0xF2, 8, 1], vec![0x80, 60, 0]]);
        assert_eq!(p.push(0x20), None, "data with no status is dropped");
    }

    #[derive(Clone, Default)]
    struct Log(Arc<Mutex<Vec<Vec<u8>>>>, &'static str);
    impl MidiPort for Log {
        fn send(&mut self, bytes: &[u8]) -> anyhow::Result<()> {
            self.0.lock().unwrap().push(bytes.to_vec());
            Ok(())
        }
        fn name(&self) -> String {
            self.1.to_string()
        }
    }

    fn wait(log: &Log, want: impl Fn(&[Vec<u8>]) -> bool) -> bool {
        for _ in 0..400 {
            if want(&log.0.lock().unwrap()) {
                return true;
            }
            thread::sleep(Duration::from_millis(5));
        }
        false
    }

    #[derive(Clone, Default)]
    struct Stamped(Arc<Mutex<Vec<(std::time::Instant, Vec<u8>)>>>);
    impl MidiPort for Stamped {
        fn send(&mut self, bytes: &[u8]) -> anyhow::Result<()> {
            self.0.lock().unwrap().push((std::time::Instant::now(), bytes.to_vec()));
            Ok(())
        }
        fn name(&self) -> String {
            "stamped".into()
        }
    }

    // F-M11: messages that reach the thread together, because the audio thread rendered them in one block, leave at the gaps of their sample
    // times (here 10 ms), not all at once.
    #[test]
    fn messages_leave_at_their_sample_time() {
        let (mut tx, rx) = rtrb::RingBuffer::<MidiMessage>::new(16);
        let port = Stamped::default();
        let stop = Arc::new(AtomicBool::new(false));
        let (handle, _link) = spawn_linked(rx, None, Box::new(port.clone()), stop.clone());
        for k in 0..5u64 {
            tx.push(MidiMessage { bytes: [0x90, 60 + k as u8, 100], len: 3, sample_time: 1_000_000 + k * 480 }).unwrap();
        }
        for _ in 0..200 {
            if port.0.lock().unwrap().len() == 5 {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        stop.store(true, Ordering::Relaxed);
        handle.join().unwrap();
        let got = port.0.lock().unwrap().clone();
        assert_eq!(got.len(), 5, "all of them leave");
        assert_eq!(got.iter().map(|g| g.1[1]).collect::<Vec<_>>(), vec![60, 61, 62, 63, 64], "in order");
        let span = got[4].0.duration_since(got[0].0).as_secs_f64() * 1000.0;
        assert!((38.0..=46.0).contains(&span), "four gaps of 10 ms: {span:.1} ms");
    }

    // F-C15: the thread that writes to the port can be told to play a test note (and let go of it), to silence the port, and to switch to
    // another one, which it silences first; and it says which port is open.
    #[test]
    fn the_port_can_be_tested_silenced_and_switched_while_it_runs() {
        let (_tx, rx) = rtrb::RingBuffer::<MidiMessage>::new(8);
        let (first, second) = (Log(Default::default(), "first"), Log(Default::default(), "second"));
        let stop = Arc::new(AtomicBool::new(false));
        let (handle, link) = spawn_linked(rx, None, Box::new(first.clone()), stop.clone());
        assert_eq!(link.name(), "first");
        link.test();
        assert!(wait(&first, |m| m.contains(&vec![0x90, 60, 100])), "the test note starts");
        assert!(wait(&first, |m| m.contains(&vec![0x80, 60, 0])), "and ends by itself");
        link.panic();
        assert!(wait(&first, |m| m.iter().filter(|b| b[1] == 123).count() == 16), "all notes off on the sixteen channels");
        link.switch(Box::new(second.clone()));
        assert!(wait(&first, |m| m.iter().filter(|b| b[1] == 120).count() >= 32), "the old port is silenced before it is left");
        assert!(wait(&second, |_| link.name() == "second"));
        link.test();
        assert!(wait(&second, |m| m.contains(&vec![0x90, 60, 100])), "the new port is the one that plays");
        stop.store(true, Ordering::Relaxed);
        handle.join().unwrap();
    }
}
