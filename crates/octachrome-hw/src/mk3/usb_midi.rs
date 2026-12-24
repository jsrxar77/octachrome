//! The MIDI sockets of the MK3 where the system gives no MIDI port for them (Android). It is USB MIDI 1.0: interface 3,
//! and every message goes in a packet of four bytes, the first of which says what the other three are.

/// Interface 3 and its two endpoints.
#[cfg(target_os = "android")]
const INTERFACE: u8 = 3;
#[cfg(target_os = "android")]
const OUT_ENDPOINT: u8 = 0x02;
#[cfg(target_os = "android")]
const IN_ENDPOINT: u8 = 0x82;

/// The packet of a whole message of one to three bytes, without system exclusive. `None` for anything else.
pub fn packet(message: &[u8]) -> Option<[u8; 4]> {
    let status = *message.first()?;
    // The code: for a channel message, its own kind; for the rest, how long it is.
    let (code, len) = match status {
        0x80..=0xBF | 0xE0..=0xEF => (status >> 4, 3),
        0xC0..=0xDF => (status >> 4, 2),
        0xF1 | 0xF3 => (0x2, 2),
        0xF2 => (0x3, 3),
        0xF6 => (0x5, 1),
        0xF8..=0xFF => (0xF, 1),
        _ => return None,
    };
    if message.len() != len {
        return None;
    }
    let mut p = [code, 0, 0, 0];
    p[1..=len].copy_from_slice(message);
    Some(p)
}

/// The MIDI bytes in what the endpoint sent, in order. Empty packets, which fill a transfer, give nothing.
pub fn bytes(transfer: &[u8]) -> impl Iterator<Item = u8> + '_ {
    transfer.chunks_exact(4).flat_map(|p| {
        let len = match p[0] & 0x0F {
            0x0 | 0x1 => 0, // reserved
            0x5 | 0xF => 1,
            0x2 | 0x6 | 0xC | 0xD => 2,
            _ => 3,
        };
        p[1..=len].iter().copied()
    })
}

#[cfg(target_os = "android")]
pub use usb::{MidiReader, MidiWriter};

#[cfg(target_os = "android")]
mod usb {
    use super::{packet, INTERFACE, IN_ENDPOINT, OUT_ENDPOINT};
    use crate::{HwError, HwResult};
    use futures_lite::future::{block_on, poll_once};
    use nusb::transfer::{Queue, RequestBuffer};

    /// Transfers under way at most, each way.
    const WAITING: usize = 64;
    const READS: usize = 4;
    const PACKET: usize = 512;

    pub struct MidiWriter(Queue<Vec<u8>>);
    pub struct MidiReader(Queue<RequestBuffer>);

    /// Take the MIDI interface from Android's audio driver.
    pub(crate) fn claim(dev: &nusb::Device) -> HwResult<nusb::Interface> {
        dev.detach_and_claim_interface(INTERFACE)
            .map_err(|e| HwError(format!("claiming MIDI interface 3: {e}")))
    }

    impl MidiWriter {
        pub(crate) fn new(iface: &nusb::Interface) -> Self {
            Self(iface.bulk_out_queue(OUT_ENDPOINT))
        }

        /// Hands the message to the USB and does not wait for it.
        pub fn send(&mut self, message: &[u8]) -> HwResult<()> {
            let mut end = Ok(());
            while self.0.pending() > 0 {
                let Some(done) = block_on(poll_once(self.0.next_complete())) else {
                    break;
                };
                end = done.status;
            }
            end.map_err(|e| HwError(format!("writing MIDI: {e}")))?;
            if self.0.pending() >= WAITING {
                return Err(HwError("the MK3 takes no MIDI".into()));
            }
            if let Some(p) = packet(message) {
                self.0.submit(p.to_vec());
            }
            Ok(())
        }
    }

    impl MidiReader {
        pub(crate) fn new(iface: &nusb::Interface) -> Self {
            let mut reads = iface.bulk_in_queue(IN_ENDPOINT);
            for _ in 0..READS {
                reads.submit(RequestBuffer::new(PACKET));
            }
            Self(reads)
        }

        /// Adds the MIDI bytes that came in, if any, without waiting.
        pub fn read(&mut self, out: &mut Vec<u8>) -> HwResult<()> {
            while let Some(done) = block_on(poll_once(self.0.next_complete())) {
                done.status.map_err(|e| HwError(format!("reading MIDI: {e}")))?;
                out.extend(super::bytes(&done.data));
                self.0.submit(RequestBuffer::reuse(done.data, PACKET));
            }
            Ok(())
        }
    }
}
#[cfg(target_os = "android")]
pub(super) use usb::claim;

#[cfg(test)]
mod tests {
    use super::{bytes, packet};

    /// F-M12
    #[test]
    fn a_message_becomes_a_packet_and_comes_back() {
        let messages: [&[u8]; 9] = [
            &[0x90, 60, 100],
            &[0x8F, 60, 0],
            &[0xB0, 123, 0],
            &[0xC2, 5],
            &[0xD0, 64],
            &[0xE0, 0, 64],
            &[0xF2, 16, 0],
            &[0xF8],
            &[0xFC],
        ];
        let mut transfer = Vec::new();
        for m in messages {
            transfer.extend(packet(m).unwrap());
        }
        assert_eq!(&transfer[..4], [0x09, 0x90, 60, 100]);
        assert_eq!(bytes(&transfer).collect::<Vec<_>>(), messages.concat());
    }

    #[test]
    fn what_is_not_a_whole_message_is_left_out() {
        assert_eq!(packet(&[]), None);
        assert_eq!(packet(&[60, 100]), None, "no status byte");
        assert_eq!(packet(&[0x90, 60]), None, "cut short");
        assert_eq!(packet(&[0xF0, 1, 0xF7]), None, "system exclusive");
        // zeros that fill the transfer, another cable, and a tail that is not a whole packet
        assert_eq!(bytes(&[0, 0, 0, 0, 0x19, 0x91, 1, 2, 0x0F, 0xF8]).collect::<Vec<_>>(), [0x91, 1, 2]);
    }
}
