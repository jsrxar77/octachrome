//! The audio side of the MK3 (USB Audio Class 2) as pure functions, no I/O: what its descriptors say,
//! how many frames each packet carries and how a frame is written.
//!
//! The MK3's output has no clock of its own to report: it follows the crystal that also drives its input,
//! so the frames in each packet that comes in are the frames the next packet out must carry (implicit feedback).

/// Frames in a packet of 125 µs at 48 kHz, when the input has not said otherwise.
pub const NOMINAL_FRAMES: usize = 6;

/// One direction of the audio.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stream {
    pub interface: u8,
    pub alt: u8,
    pub endpoint: u8,
    /// Bytes one packet can carry.
    pub max_packet: usize,
    pub channels: usize,
    /// Bytes of one sample; the MK3 puts 24 bits at the top of 4.
    pub sample_bytes: usize,
}

impl Stream {
    pub fn frame_bytes(&self) -> usize {
        self.channels * self.sample_bytes
    }
    pub fn max_frames(&self) -> usize {
        self.max_packet / self.frame_bytes()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    /// The audio control interface and the clock in it, to set the sample rate.
    pub control_interface: u8,
    pub clock: u8,
    pub output: Stream,
    pub input: Stream,
}

/// Find the audio in the descriptors of the device (device descriptor and configuration, as Linux gives them).
pub fn parse_layout(descriptors: &[u8]) -> Option<Layout> {
    const INTERFACE: u8 = 0x04;
    const ENDPOINT: u8 = 0x05;
    const CLASS_SPECIFIC: u8 = 0x24;
    let (mut control, mut clock, mut output, mut input) = (None, None, None, None);
    // The interface being read: number, alternate setting, subclass (0 = not audio), channels, sample bytes.
    let mut now = (0u8, 0u8, 0u8, 0usize, 0usize);
    let mut rest = descriptors;
    while rest.len() >= 2 {
        let len = rest[0] as usize;
        if len < 2 || len > rest.len() {
            break;
        }
        let d = &rest[..len];
        rest = &rest[len..];
        match (d[1], now.2) {
            (INTERFACE, _) if len >= 9 => {
                now = (d[2], d[3], if d[5] == 1 { d[6] } else { 0 }, 0, 0);
                if now.2 == 1 {
                    control = control.or(Some(d[2]));
                }
            }
            (CLASS_SPECIFIC, 1) if len >= 4 && d[2] == 0x0a => clock = clock.or(Some(d[3])),
            (CLASS_SPECIFIC, 2) if len >= 11 && d[2] == 0x01 => now.3 = d[10] as usize,
            (CLASS_SPECIFIC, 2) if len >= 6 && d[2] == 0x02 => now.4 = d[4] as usize,
            // Isochronous endpoints only.
            (ENDPOINT, 2) if len >= 7 && d[3] & 0x03 == 1 && now.3 > 0 && now.4 > 0 => {
                let size = u16::from_le_bytes([d[4], d[5]]) as usize;
                let stream = Stream {
                    interface: now.0,
                    alt: now.1,
                    endpoint: d[2],
                    max_packet: (size & 0x7ff) * (1 + (size >> 11 & 3)),
                    channels: now.3,
                    sample_bytes: now.4,
                };
                let side = if d[2] & 0x80 == 0 { &mut output } else { &mut input };
                *side = side.or(Some(stream));
            }
            _ => {}
        }
    }
    let (output, input): (Stream, Stream) = (output?, input?);
    let fits = |s: &Stream| s.sample_bytes == 4 && s.max_frames() > NOMINAL_FRAMES;
    (fits(&output) && fits(&input)).then_some(Layout {
        control_interface: control?,
        clock: clock?,
        output,
        input,
    })
}

/// Frames the next packet out must carry, from a packet that came in. A lost or empty packet says nothing.
pub fn frames_out(input: &Stream, output: &Stream, ok: bool, bytes: usize) -> usize {
    let frames = bytes / input.frame_bytes();
    if ok && (1..=output.max_frames()).contains(&frames) {
        frames
    } else {
        NOMINAL_FRAMES
    }
}

/// Write one frame: left and right on the main output, and again on the headphones (channels 3 and 4).
pub fn encode_frame(l: f32, r: f32, out: &mut [u8]) {
    for (c, sample) in out.chunks_exact_mut(4).enumerate() {
        let v = if c % 2 == 0 { l } else { r };
        // 24 bits at the top of 32. NaN becomes silence.
        let v = (v.clamp(-1.0, 1.0) * 8_388_607.0) as i32;
        sample.copy_from_slice(&(v << 8).to_le_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shape of the MK3's configuration: audio control with a clock, an output of 4 channels, an input of 2, and HID.
    fn descriptors() -> Vec<u8> {
        let mut d = vec![18, 1];
        d.resize(18, 0);
        d.extend([9, 2, 0, 0, 5, 1, 0, 0x80, 240]);
        d.extend([9, 4, 0, 0, 0, 1, 1, 0x20, 0]); // audio control
        d.extend([8, 0x24, 0x0a, 2, 1, 7, 0, 0]); // clock source 2
        for (number, endpoint, channels, size) in [(1u8, 0x01u8, 4u8, 208u8), (2, 0x81, 2, 104)] {
            d.extend([9, 4, number, 0, 0, 1, 2, 0x20, 0]); // alternate 0: no endpoint
            d.extend([9, 4, number, 1, 1, 1, 2, 0x20, 0]);
            d.extend([16, 0x24, 0x01, 1, 0, 1, 1, 0, 0, 0, channels, 0, 0, 0, 0, 0]);
            d.extend([6, 0x24, 0x02, 1, 4, 24]);
            d.extend([7, 5, endpoint, 0x05, size, 0, 1]);
        }
        d.extend([9, 4, 4, 0, 2, 3, 0, 0, 0]);
        d.extend([7, 5, 0x83, 3, 64, 0, 1]);
        d
    }

    // F-A51
    #[test]
    fn f_a51_the_audio_is_found_in_the_descriptors() {
        let l = parse_layout(&descriptors()).unwrap();
        assert_eq!((l.control_interface, l.clock), (0, 2));
        assert_eq!((l.output.interface, l.output.alt, l.output.endpoint), (1, 1, 0x01));
        assert_eq!((l.input.interface, l.input.alt, l.input.endpoint), (2, 1, 0x81));
        assert_eq!((l.output.max_frames(), l.input.max_frames()), (13, 13));
        // Cut anywhere, it is refused or whole, never a panic.
        for n in 0..descriptors().len() {
            let _ = parse_layout(&descriptors()[..n]);
        }
    }

    // F-A51
    #[test]
    fn f_a51_each_packet_out_carries_what_came_in() {
        let l = parse_layout(&descriptors()).unwrap();
        let f = |ok, bytes| frames_out(&l.input, &l.output, ok, bytes);
        assert_eq!([f(true, 40), f(true, 48), f(true, 56)], [5, 6, 7]);
        assert_eq!([f(true, 0), f(false, 56)], [6, 6], "a lost packet counts as a nominal one");
    }

    // F-A51
    #[test]
    fn f_a51_samples_are_24_bits_at_the_top_and_reach_both_outputs() {
        let mut b = [0u8; 16];
        encode_frame(1.0, -2.0, &mut b);
        let s: Vec<i32> = b.chunks(4).map(|c| i32::from_le_bytes(c.try_into().unwrap())).collect();
        assert_eq!(s, [0x7fff_ff00, -0x7fff_ff00, 0x7fff_ff00, -0x7fff_ff00]);
        encode_frame(f32::NAN, 0.0, &mut b);
        assert_eq!(b, [0; 16]);
    }
}
