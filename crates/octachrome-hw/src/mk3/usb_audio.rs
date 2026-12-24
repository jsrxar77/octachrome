//! The MK3's sound on Android, straight over USB.
//!
//! Android's own driver does not follow the MK3's clock, so it slips now and then with a pop. This one takes the
//! audio interfaces from it and streams by itself through usbfs, with the clock of the input (see `uac.rs`).
//!
//! It needs a connection of its own (a second `UsbManager.openDevice`): finished transfers are collected per
//! connection, and `nusb` collects those of the controls and the screens.
//!
//! One thread does it all. Input transfers are always waiting; each one that finishes says the sizes of the next
//! output transfer, so the queue of output keeps its length for as long as the thread is on time.

use super::uac::{encode_frame, frames_out, parse_layout, Layout, Stream, NOMINAL_FRAMES};
use crate::{HwError, HwResult};
use std::{
    ffi::{c_int, c_uint, c_void},
    fs::File,
    io::{Error, Read, Seek, SeekFrom},
    os::fd::{AsRawFd, OwnedFd},
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
        Arc, Mutex,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

/// Packets in a transfer: 8 of 125 µs, one millisecond.
const PACKETS: usize = 8;
/// Input transfers kept waiting. They cost no delay, only memory.
const INPUTS: usize = 32;
/// Output kept queued, in transfers (milliseconds): where it starts, what a gap adds and where it ends.
const QUEUE: usize = 10;
const QUEUE_STEP: usize = 2;
const QUEUE_MAX: usize = 24;

// ---- usbfs (linux/usbdevice_fs.h), 64 bits ---------------------------------

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Packet {
    length: c_uint,
    actual_length: c_uint,
    status: c_uint,
}

#[repr(C)]
struct Urb {
    kind: u8,
    endpoint: u8,
    status: c_int,
    flags: c_uint,
    buffer: *mut c_void,
    buffer_length: c_int,
    actual_length: c_int,
    start_frame: c_int,
    number_of_packets: c_int,
    error_count: c_int,
    signr: c_uint,
    usercontext: *mut c_void,
    packets: [Packet; PACKETS],
}

#[repr(C)]
struct SetInterface {
    interface: c_uint,
    altsetting: c_uint,
}

#[repr(C)]
struct ControlTransfer {
    request_type: u8,
    request: u8,
    value: u16,
    index: u16,
    length: u16,
    timeout: u32,
    data: *mut c_void,
}

#[repr(C)]
struct InterfaceIoctl {
    interface: c_int,
    code: c_int,
    data: *mut c_void,
}

#[repr(C)]
struct DisconnectClaim {
    interface: c_uint,
    flags: c_uint,
    driver: [u8; 256],
}

const fn ioc(dir: u32, nr: u32, size: usize) -> u32 {
    dir << 30 | (size as u32) << 16 | (b'U' as u32) << 8 | nr
}
const CONTROL: u32 = ioc(3, 0, size_of::<ControlTransfer>());
const SETINTERFACE: u32 = ioc(2, 4, size_of::<SetInterface>());
/// The kernel counts the urb without its packets.
const SUBMITURB: u32 = ioc(2, 10, std::mem::offset_of!(Urb, packets));
const DISCARDURB: u32 = ioc(0, 11, 0);
const REAPURBNDELAY: u32 = ioc(1, 13, size_of::<*mut c_void>());
const RELEASEINTERFACE: u32 = ioc(2, 16, size_of::<c_uint>());
const INTERFACE_IOCTL: u32 = ioc(3, 18, size_of::<InterfaceIoctl>());
const CONNECT: u32 = ioc(0, 23, 0);
const DISCONNECT_CLAIM: u32 = ioc(2, 27, size_of::<DisconnectClaim>());
const _: () = assert!(SUBMITURB == 0x8038_550a && CONTROL == 0xc018_5500 && DISCONNECT_CLAIM == 0x8108_551b);

const URB_ISO: u8 = 0;
const URB_ISO_ASAP: c_uint = 2;

fn os(context: &str) -> HwError {
    HwError(format!("{context}: {}", Error::last_os_error()))
}

struct Usb(File);

impl Usb {
    /// SAFETY: `arg` must point to what `request` expects.
    unsafe fn ioctl<T>(&self, request: u32, arg: *mut T) -> c_int {
        unsafe { libc::ioctl(self.0.as_raw_fd(), request as _, arg) }
    }

    fn descriptors(&mut self) -> HwResult<Vec<u8>> {
        let mut all = Vec::new();
        self.0
            .seek(SeekFrom::Start(0))
            .and_then(|_| self.0.read_to_end(&mut all))
            .map_err(|e| HwError(format!("reading the USB descriptors: {e}")))?;
        Ok(all)
    }

    /// Take the interface from Android's audio driver.
    fn claim(&self, interface: u8) -> HwResult<()> {
        let mut arg = DisconnectClaim { interface: interface.into(), flags: 0, driver: [0; 256] };
        // SAFETY: the struct is what the request expects and outlives the call.
        if unsafe { self.ioctl(DISCONNECT_CLAIM, &mut arg) } < 0 {
            return Err(os(&format!("claiming audio interface {interface}")));
        }
        Ok(())
    }

    fn set_alt(&self, interface: u8, alt: u8) -> HwResult<()> {
        let mut arg = SetInterface { interface: interface.into(), altsetting: alt.into() };
        // SAFETY: as above.
        if unsafe { self.ioctl(SETINTERFACE, &mut arg) } < 0 {
            return Err(os(&format!("audio interface {interface}, setting {alt}")));
        }
        Ok(())
    }

    /// Ask the clock for 48 kHz.
    fn set_rate(&self, layout: &Layout) -> HwResult<()> {
        let mut rate = 48_000u32.to_le_bytes();
        let mut arg = ControlTransfer {
            request_type: 0x21, // class, to an interface
            request: 0x01,      // CUR
            value: 0x0100,      // sampling frequency
            index: u16::from(layout.clock) << 8 | u16::from(layout.control_interface),
            length: 4,
            timeout: 500,
            data: rate.as_mut_ptr().cast(),
        };
        // SAFETY: as above; `rate` holds the four bytes announced.
        if unsafe { self.ioctl(CONTROL, &mut arg) } < 0 {
            return Err(os("setting 48 kHz"));
        }
        Ok(())
    }

    /// Give the interfaces back, and the sound card to Android.
    fn give_back(&self, layout: &Layout) {
        let _ = self.set_alt(layout.output.interface, 0);
        let _ = self.set_alt(layout.input.interface, 0);
        for i in [layout.output.interface, layout.input.interface, layout.control_interface] {
            let mut i = c_uint::from(i);
            // SAFETY: as above.
            unsafe { self.ioctl(RELEASEINTERFACE, &mut i) };
        }
        let mut arg = InterfaceIoctl {
            interface: layout.control_interface.into(),
            code: CONNECT as c_int,
            data: std::ptr::null_mut(),
        };
        // SAFETY: as above.
        unsafe { self.ioctl(INTERFACE_IOCTL, &mut arg) };
    }
}

/// A transfer and its memory. Boxed: the kernel keeps its address while it is under way.
struct Transfer {
    urb: Urb,
    data: Vec<u8>,
    busy: bool,
}

impl Transfer {
    fn new(stream: &Stream, index: usize) -> Box<Self> {
        Box::new(Self {
            urb: Urb {
                kind: URB_ISO,
                endpoint: stream.endpoint,
                status: 0,
                flags: URB_ISO_ASAP,
                buffer: std::ptr::null_mut(),
                buffer_length: 0,
                actual_length: 0,
                start_frame: 0,
                number_of_packets: PACKETS as c_int,
                error_count: 0,
                signr: 0,
                usercontext: index as *mut c_void,
                packets: [Packet::default(); PACKETS],
            },
            data: vec![0; stream.max_packet * PACKETS],
            busy: false,
        })
    }

    fn submit(&mut self, usb: &Usb, lengths: [usize; PACKETS]) -> HwResult<()> {
        self.urb.packets = lengths.map(|n| Packet { length: n as c_uint, ..Packet::default() });
        self.urb.buffer_length = lengths.iter().sum::<usize>() as c_int;
        self.urb.buffer = self.data.as_mut_ptr().cast();
        self.urb.status = 0;
        // SAFETY: the urb and its data stay in this box until the transfer is collected or the connection is closed.
        if unsafe { usb.ioctl(SUBMITURB, &mut self.urb) } < 0 {
            return Err(os("sending audio"));
        }
        self.busy = true;
        Ok(())
    }
}

/// What the thread says about itself, for the log.
#[derive(Default)]
pub struct AudioStats {
    /// Output queued on purpose, in milliseconds.
    pub queue_ms: AtomicU32,
    /// Times the output ran dry: each one is heard.
    pub gaps: AtomicU32,
    /// Packets the bus did not deliver.
    pub lost: AtomicU32,
    /// Frames asked by the MK3's clock in the last second.
    pub rate: AtomicU32,
}

/// The stream, for as long as it lives.
pub struct UsbAudio {
    stop: Arc<AtomicBool>,
    ended: Arc<AtomicBool>,
    error: Arc<Mutex<Option<HwError>>>,
    pub stats: Arc<AudioStats>,
    thread: Option<JoinHandle<()>>,
}

impl UsbAudio {
    /// Start sending what `fill(left, right)` writes. It is called from the audio thread, a millisecond at a time, and
    /// must never wait. `prepare` runs first on that thread, to give it its priority.
    pub fn start(
        fd: OwnedFd,
        prepare: impl FnOnce() + Send + 'static,
        fill: impl FnMut(&mut [f32], &mut [f32]) + Send + 'static,
    ) -> HwResult<Self> {
        let mut usb = Usb(File::from(fd));
        let layout = parse_layout(&usb.descriptors()?).ok_or_else(|| HwError("the MK3's audio was not found in its descriptors".into()))?;
        let opened = [layout.control_interface, layout.output.interface, layout.input.interface]
            .into_iter()
            .try_for_each(|i| usb.claim(i))
            .and_then(|_| usb.set_alt(layout.output.interface, 0))
            .and_then(|_| usb.set_alt(layout.input.interface, 0))
            .and_then(|_| usb.set_rate(&layout))
            .and_then(|_| usb.set_alt(layout.output.interface, layout.output.alt))
            .and_then(|_| usb.set_alt(layout.input.interface, layout.input.alt));
        if let Err(e) = opened {
            usb.give_back(&layout);
            return Err(e);
        }
        let (stop, ended) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let (error, stats) = (Arc::new(Mutex::new(None)), Arc::new(AudioStats::default()));
        let thread = {
            let (stop, ended, error, stats) = (stop.clone(), ended.clone(), error.clone(), stats.clone());
            std::thread::Builder::new()
                .name("mk3-audio".into())
                .spawn(move || {
                    prepare();
                    let mut pump = Pump::new(&usb, layout, &stats, fill);
                    if let Err(e) = pump.run(&stop) {
                        *error.lock().unwrap_or_else(|p| p.into_inner()) = Some(e);
                    }
                    pump.cancel();
                    drop(pump);
                    usb.give_back(&layout);
                    ended.store(true, Relaxed);
                })
                .map_err(|e| HwError(format!("starting the audio thread: {e}")))?
        };
        Ok(Self { stop, ended, error, stats, thread: Some(thread) })
    }

    /// Set once the stream is over, whatever ended it.
    pub fn ended_flag(&self) -> Arc<AtomicBool> {
        self.ended.clone()
    }

    /// What ended it, once.
    pub fn take_error(&self) -> Option<HwError> {
        self.error.lock().unwrap_or_else(|p| p.into_inner()).take()
    }
}

impl Drop for UsbAudio {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

struct Pump<'a, F> {
    usb: &'a Usb,
    layout: Layout,
    stats: &'a AudioStats,
    fill: F,
    /// The inputs first, then the outputs. Boxed one by one: the kernel keeps their addresses, and `cancel` may have to
    /// leave some behind.
    #[allow(clippy::vec_box)]
    transfers: Vec<Box<Transfer>>,
    /// Outputs under way, and how many there should be.
    queued: usize,
    target: usize,
    frames: u32,
    second: Instant,
}

impl<'a, F: FnMut(&mut [f32], &mut [f32])> Pump<'a, F> {
    fn new(usb: &'a Usb, layout: Layout, stats: &'a AudioStats, fill: F) -> Self {
        let inputs = (0..INPUTS).map(|i| Transfer::new(&layout.input, i));
        let outputs = (INPUTS..INPUTS + QUEUE_MAX + 2).map(|i| Transfer::new(&layout.output, i));
        Self {
            usb,
            layout,
            stats,
            fill,
            transfers: inputs.chain(outputs).collect(),
            queued: 0,
            target: QUEUE,
            frames: 0,
            second: Instant::now(),
        }
    }

    fn run(&mut self, stop: &AtomicBool) -> HwResult<()> {
        for i in 0..INPUTS {
            self.listen(i)?;
        }
        self.prime()?;
        let mut last = Instant::now();
        // Sizes heard from the input, waiting to be sent back.
        let mut sizes: Vec<[usize; PACKETS]> = Vec::with_capacity(INPUTS);
        while !stop.load(Relaxed) {
            // usbfs says "writable" when there is a finished transfer.
            let mut p = libc::pollfd { fd: self.usb.0.as_raw_fd(), events: libc::POLLOUT, revents: 0 };
            // SAFETY: one pollfd, alive during the call.
            unsafe { libc::poll(&mut p, 1, 100) };
            while let Some(i) = self.reap()? {
                last = Instant::now();
                if i >= INPUTS {
                    self.queued -= 1;
                    self.count_lost(i);
                    continue;
                }
                let (input, output) = (self.layout.input, self.layout.output);
                sizes.push(self.transfers[i].urb.packets.map(|p| frames_out(&input, &output, p.status == 0, p.actual_length as usize)));
                self.count_lost(i);
                self.listen(i)?;
            }
            if self.queued == 0 {
                // It ran dry: a gap was heard. A longer queue from now on.
                self.stats.gaps.fetch_add(1, Relaxed);
                self.target = (self.target + QUEUE_STEP).min(QUEUE_MAX);
                sizes.clear();
                self.prime()?;
            }
            for s in sizes.drain(..) {
                self.frames += s.iter().sum::<usize>() as u32;
                // After a stall the input has more to say than the queue should hold: that delay is not kept.
                if self.queued <= self.target {
                    self.send(s)?;
                }
            }
            if self.second.elapsed() >= Duration::from_secs(1) {
                let rate = self.frames as f32 / self.second.elapsed().as_secs_f32();
                self.stats.rate.store(rate as u32, Relaxed);
                (self.frames, self.second) = (0, Instant::now());
            }
            if last.elapsed() > Duration::from_secs(2) {
                return Err(HwError("the MK3's audio stopped answering".into()));
            }
        }
        Ok(())
    }

    fn listen(&mut self, i: usize) -> HwResult<()> {
        self.transfers[i].submit(self.usb, [self.layout.input.max_packet; PACKETS])
    }

    /// Fill the queue of output at the nominal rate.
    fn prime(&mut self) -> HwResult<()> {
        self.stats.queue_ms.store(self.target as u32, Relaxed);
        while self.queued < self.target {
            self.send([NOMINAL_FRAMES; PACKETS])?;
        }
        Ok(())
    }

    fn send(&mut self, sizes: [usize; PACKETS]) -> HwResult<()> {
        let Some(i) = (INPUTS..self.transfers.len()).find(|&i| !self.transfers[i].busy) else { return Ok(()) };
        const ROOM: usize = 256;
        let (mut l, mut r) = ([0.0f32; ROOM], [0.0f32; ROOM]);
        let frames = sizes.iter().sum::<usize>().min(ROOM);
        (self.fill)(&mut l[..frames], &mut r[..frames]);
        let bytes = self.layout.output.frame_bytes();
        let t = &mut self.transfers[i];
        for ((out, l), r) in t.data.chunks_exact_mut(bytes).zip(&l[..frames]).zip(&r[..frames]) {
            encode_frame(*l, *r, out);
        }
        t.submit(self.usb, sizes.map(|n| n * bytes))?;
        self.queued += 1;
        Ok(())
    }

    /// A finished transfer, if there is one.
    fn reap(&mut self) -> HwResult<Option<usize>> {
        let mut done: *mut Urb = std::ptr::null_mut();
        // SAFETY: the kernel writes there the address of one of our urbs.
        if unsafe { self.usb.ioctl(REAPURBNDELAY, &mut done) } < 0 {
            return match Error::last_os_error().raw_os_error() {
                Some(libc::EAGAIN) | Some(libc::EINTR) => Ok(None),
                _ => Err(os("receiving audio")),
            };
        }
        // SAFETY: it is alive in `transfers`, which only grows old with this pump.
        let i = unsafe { (*done).usercontext } as usize;
        self.transfers[i].busy = false;
        Ok(Some(i))
    }

    fn count_lost(&self, i: usize) {
        let lost = self.transfers[i].urb.packets.iter().filter(|p| p.status != 0).count();
        self.stats.lost.fetch_add(lost as u32, Relaxed);
    }

    /// Take back everything under way, so its memory can go.
    fn cancel(&mut self) {
        for t in self.transfers.iter_mut().filter(|t| t.busy) {
            // SAFETY: the urb was sent from this address.
            unsafe { self.usb.ioctl(DISCARDURB, &mut t.urb) };
        }
        let until = Instant::now() + Duration::from_millis(300);
        while self.transfers.iter().any(|t| t.busy) && Instant::now() < until {
            match self.reap() {
                Ok(Some(_)) => {}
                Ok(None) => std::thread::sleep(Duration::from_millis(1)),
                Err(_) => break,
            }
        }
        // Whatever the kernel did not give back stays allocated: it may still write there.
        for t in self.transfers.drain(..).filter(|t| t.busy) {
            std::mem::forget(t);
        }
    }
}
