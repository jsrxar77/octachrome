//! The engine and where its sound goes: to the MK3, or nowhere if its audio cannot be opened or stops.
//!
//! The engine has a thread of its own, a little ahead of the one that feeds the USB, so a heavy moment of the
//! music does not hold up a packet. The sequencer's clock lives in `Engine::render`, so it runs also without sound; only
//! while the MK3 is unplugged does it wait, and the music goes on from there when it comes back.

use crate::{cpu, log};
use octachrome_cartridge::SAMPLE_RATE;
use octachrome_engine::Engine;
use octachrome_hw::mk3::usb_audio::{AudioStats, UsbAudio};
use std::{
    io,
    os::fd::OwnedFd,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
        mpsc, Arc,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

const BLOCK: usize = 128;
/// Frames the engine keeps ready, on top of the queue of the USB: 5 ms.
const AHEAD: usize = 256;

pub struct Sound {
    usb: Option<UsbAudio>,
    engine: Option<JoinHandle<()>>,
    /// Hands the engine the way to a new USB stream.
    way: mpsc::Sender<rtrb::Producer<[f32; 2]>>,
    stop: Arc<AtomicBool>,
    /// The MK3 is not there: the engine waits.
    paused: Arc<AtomicBool>,
    /// Set while someone takes the sound: until then the engine keeps the time by itself.
    listened: Arc<AtomicBool>,
    meter: Arc<Meter>,
    failed: Option<String>,
}

#[derive(Default)]
struct Meter {
    /// Share of real time the engine took in the last second, and its slowest block against the time it had, in thousandths.
    load: AtomicU32,
    worst: AtomicU32,
    /// Frames the USB asked for and the engine did not have.
    late: AtomicU32,
}

impl Sound {
    /// Start the engine, waiting for [`Sound::attach`].
    pub fn start(engine: Engine, stop: Arc<AtomicBool>) -> Result<Self, String> {
        let meter = Arc::new(Meter::default());
        let (way, ways) = mpsc::channel();
        let (paused, listened) = (
            Arc::new(AtomicBool::new(true)),
            Arc::new(AtomicBool::new(false)),
        );
        let thread = {
            let (stop, meter, paused, listened) = (
                stop.clone(),
                meter.clone(),
                paused.clone(),
                listened.clone(),
            );
            std::thread::Builder::new()
                .name("engine".into())
                .spawn(move || {
                    log::line(&format!("engine: {}", cpu::hurry(cpu::AUDIO)));
                    run_engine(engine, &ways, &stop, &paused, &meter, &listened)
                })
                .map_err(|e| format!("starting the engine: {e}"))?
        };
        Ok(Self {
            usb: None,
            engine: Some(thread),
            way,
            stop,
            paused,
            listened,
            meter,
            failed: None,
        })
    }

    /// Go on, on the MK3 behind this connection. If its audio cannot be opened the engine goes on in silence.
    pub fn attach(&mut self, fd: io::Result<OwnedFd>) {
        self.detach();
        let Some(engine) = self.engine.as_ref().map(|t| t.thread().clone()) else {
            return;
        };
        let (tx, rx) = rtrb::RingBuffer::new(4096);
        let _ = self.way.send(tx);
        self.meter.late.store(0, Relaxed);
        self.paused.store(false, Relaxed);
        engine.unpark();
        let usb = fd
            .map_err(|e| format!("USB connection for audio: {e}"))
            .and_then(|fd| {
                let prepare = || log::line(&format!("audio: {}", cpu::hurry(cpu::URGENT_AUDIO)));
                UsbAudio::start(
                    fd,
                    prepare,
                    feed(rx, engine, self.meter.clone(), self.listened.clone()),
                )
                .map_err(|e| e.to_string())
            });
        match usb {
            Ok(u) => (self.usb, self.failed) = (Some(u), None),
            Err(e) => self.failed = Some(e),
        }
    }

    /// Let go of the MK3's audio (which goes back to Android) and hold the music where it is.
    pub fn detach(&mut self) {
        self.paused.store(true, Relaxed);
        self.usb = None;
    }

    /// Why there is no sound, if there is none.
    pub fn error(&mut self) -> Option<&str> {
        if let Some(e) = self.usb.as_ref().and_then(UsbAudio::take_error) {
            self.failed = Some(e.to_string());
        }
        self.failed.as_deref()
    }

    /// How busy the engine is, in percent, and how many times the sound was cut since the MK3 was plugged in.
    pub fn health(&self) -> (u32, u32) {
        let gaps = self.usb.as_ref().map_or(0, |u| u.stats.gaps.load(Relaxed));
        (self.meter.load.load(Relaxed) / 10, gaps)
    }

    /// The measurements, for the log.
    pub fn report(&self) -> String {
        let percent = |v: &AtomicU32| v.load(Relaxed) as f32 / 10.0;
        let mut text = format!(
            "engine {:.0} % (worst block {:.0})",
            percent(&self.meter.load),
            self.meter.worst.swap(0, Relaxed) as f32 / 10.0
        );
        if let Some(u) = &self.usb {
            let s: &AudioStats = &u.stats;
            text += &format!(
                ", audio {} Hz, queue {} ms, gaps {}, lost {}, late {}",
                s.rate.load(Relaxed),
                s.queue_ms.load(Relaxed),
                s.gaps.load(Relaxed),
                s.lost.load(Relaxed),
                self.meter.late.load(Relaxed)
            );
        }
        text
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        self.usb = None;
        if let Some(t) = self.engine.take() {
            t.thread().unpark();
            let _ = t.join();
        }
    }
}

/// What the USB thread calls: take what is ready, wake the engine, never wait.
fn feed(
    mut rx: rtrb::Consumer<[f32; 2]>,
    engine: std::thread::Thread,
    meter: Arc<Meter>,
    listened: Arc<AtomicBool>,
) -> impl FnMut(&mut [f32], &mut [f32]) + Send + 'static {
    /// Tells the engine when the stream is over: the closure goes with it.
    struct Listening(Arc<AtomicBool>, std::thread::Thread);
    impl Drop for Listening {
        fn drop(&mut self) {
            self.0.store(false, Relaxed);
            self.1.unpark();
        }
    }
    let listening = Listening(listened, engine);
    let mut flowing = false;
    let mut calls = 0u32;
    move |l, r| {
        listening.0.store(true, Relaxed);
        calls = calls.wrapping_add(1);
        if calls.is_multiple_of(1000) {
            cpu::stay_fast();
        }
        let mut missing = 0;
        for (l, r) in l.iter_mut().zip(r.iter_mut()) {
            [*l, *r] = rx.pop().unwrap_or_else(|_| {
                missing += 1;
                [0.0; 2]
            });
        }
        // The first milliseconds go out before the engine has anything: that is not being late.
        flowing |= missing == 0;
        if flowing {
            meter.late.fetch_add(missing, Relaxed);
        }
        listening.1.unpark();
    }
}

fn run_engine(
    mut engine: Engine,
    ways: &mpsc::Receiver<rtrb::Producer<[f32; 2]>>,
    stop: &AtomicBool,
    paused: &AtomicBool,
    meter: &Meter,
    listened: &AtomicBool,
) {
    let rate = SAMPLE_RATE as f64;
    let block_time = Duration::from_secs_f64(BLOCK as f64 / rate);
    // Nobody hears this first one; `attach` sends the ones that count.
    let (mut tx, _) = rtrb::RingBuffer::new(1);
    let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
    let (mut busy, mut blocks) = (Duration::ZERO, 0u32);
    // When the next block is due, while nobody listens.
    let mut due = Instant::now();
    while !stop.load(Relaxed) {
        if paused.load(Relaxed) {
            std::thread::park_timeout(Duration::from_millis(100));
            due = Instant::now();
            continue;
        }
        while let Ok(new) = ways.try_recv() {
            tx = new;
        }
        let heard = listened.load(Relaxed);
        let room = tx.buffer().capacity();
        let ready = if heard {
            room - tx.slots() < AHEAD
        } else {
            Instant::now() >= due
        };
        if !ready {
            // The USB thread wakes it; the time is only a net.
            std::thread::park_timeout(Duration::from_millis(1));
            continue;
        }
        let began = Instant::now();
        engine.render(&mut l, &mut r);
        let took = began.elapsed();
        if heard {
            for (l, r) in l.iter().zip(&r) {
                let _ = tx.push([*l, *r]);
            }
            due = began;
        } else {
            due += block_time;
            // After a long stop, go on from now.
            if began.saturating_duration_since(due) > Duration::from_secs(1) {
                due = began;
            }
        }
        busy += took;
        blocks += 1;
        meter.worst.fetch_max(
            (took.as_secs_f64() / block_time.as_secs_f64() * 1000.0) as u32,
            Relaxed,
        );
        if blocks == 375 {
            // one second
            meter
                .load
                .store((busy.as_secs_f64() * 1000.0) as u32, Relaxed);
            (busy, blocks) = (Duration::ZERO, 0);
            cpu::stay_fast();
        }
    }
}
