//! The MIDI sockets of the MK3 as ports of Octachrome: what SETTINGS lists, chooses and tries.

use crate::{log, session::Seat};
use octachrome::{
    controller::{DeviceList, Request},
    midi::{Link, MidiIn, MidiPort, NullPort, Parser},
    App,
};
use octachrome_hw::mk3::usb_midi::{MidiReader, MidiWriter};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc, Arc,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

/// The name of both, and of the audio, in SETTINGS.
const NAME: &str = "Maschine MK3";

struct Out(MidiWriter);
impl MidiPort for Out {
    fn send(&mut self, bytes: &[u8]) -> anyhow::Result<()> {
        self.0.send(bytes).map_err(|e| anyhow::anyhow!("{e}"))
    }
    fn name(&self) -> String {
        NAME.into()
    }
}

pub struct Midi {
    link: Link,
    input: Option<MidiIn>,
}

impl Midi {
    pub fn new(link: Link) -> Self {
        Self { link, input: None }
    }

    /// The MK3 is there: its output is the one that is used, and its input if the player chose it.
    pub fn attach(&mut self, app: &App<Seat>) {
        let mut notes = vec![self.open_out(app)];
        if app.ctl.settings.midi_in.is_some() {
            notes.push(self.open_in(app));
        }
        log::line(&notes.join(", "));
    }

    /// Let go of the MK3's MIDI. The thread that writes does it within a few milliseconds.
    pub fn detach(&mut self) {
        self.input = None;
        self.link.switch(Box::new(NullPort));
    }

    /// Whether the output and the input are open.
    pub fn ports(&self) -> (bool, bool) {
        (self.link.name() == NAME, self.input.is_some())
    }

    fn open_out(&self, app: &App<Seat>) -> String {
        match app.surface.midi_out() {
            Ok(out) => {
                self.link.switch(Box::new(Out(out)));
                format!("midi: {NAME}")
            }
            Err(e) => format!("midi: {e}"),
        }
    }

    fn open_in(&mut self, app: &App<Seat>) -> String {
        self.input = None; // the old one is closed first
        match app
            .surface
            .midi_in()
            .map_err(|e| e.to_string())
            .and_then(listen)
        {
            Ok(i) => {
                self.input = Some(i);
                format!("midi in: {NAME}")
            }
            Err(e) => format!("midi in: {e}"),
        }
    }

    /// What SETTINGS asked for, and what came in, before the frame is drawn.
    pub fn frame(&mut self, app: &mut App<Seat>) {
        if !app.ctl.requests.is_empty() {
            let mut note = None;
            for r in std::mem::take(&mut app.ctl.requests) {
                match r {
                    Request::MidiPort(_) => note = Some(self.open_out(app)),
                    Request::MidiIn(None) => {
                        self.input = None;
                        note = Some("midi in: off".into());
                    }
                    Request::MidiIn(Some(_)) => note = Some(self.open_in(app)),
                    Request::MidiTest => self.link.test(),
                    Request::MidiPanic => {
                        self.link.panic();
                        note = Some("everything silenced".into());
                    }
                    Request::AudioOut(_) | Request::Buffer(_) => {
                        note = Some("on Android the sound always goes to the MK3".into());
                    }
                    Request::AudioIn(_) => note = Some("no audio input on Android yet".into()),
                    _ => {}
                }
            }
            app.ctl.devices_listed(DeviceList {
                ports: vec![NAME.into()],
                midi_ins: vec![NAME.into()],
                port_now: self.link.name(),
                midi_in_now: self
                    .input
                    .as_ref()
                    .map(|i| i.name.clone())
                    .unwrap_or_default(),
                outs: vec![NAME.into()],
                out_now: NAME.into(),
                note,
                ..Default::default()
            });
        }
        if let Some(i) = &self.input {
            while let Ok((message, at_us)) = i.rx.try_recv() {
                app.ctl.midi_in_at(&message, at_us, &mut app.handle);
            }
        }
    }
}

/// Reads the input in a thread of its own, so each message has the time it came in and not that of the frame.
fn listen(mut reader: MidiReader) -> Result<MidiIn, String> {
    let (tx, rx) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let told = stop.clone();
    let thread = std::thread::Builder::new()
        .name("midi-in".into())
        .spawn(move || {
            let (mut parser, mut bytes, start) = (Parser::default(), Vec::new(), Instant::now());
            while !told.load(Relaxed) {
                if let Err(e) = reader.read(&mut bytes) {
                    return log::line(&e.to_string());
                }
                let at = start.elapsed().as_micros() as u64;
                for message in bytes.drain(..).filter_map(|b| parser.push(b)) {
                    if tx.send((message, at)).is_err() {
                        return;
                    }
                }
                std::thread::sleep(Duration::from_millis(2));
            }
        })
        .map_err(|e| format!("starting its thread: {e}"))?;
    Ok(MidiIn::new(
        rx,
        NAME.into(),
        Box::new(Listener(stop, Some(thread))),
    ))
}

/// Closes the input when it is dropped.
struct Listener(Arc<AtomicBool>, Option<JoinHandle<()>>);

impl Drop for Listener {
    fn drop(&mut self) {
        self.0.store(true, Relaxed);
        if let Some(t) = self.1.take() {
            let _ = t.join();
        }
    }
}
