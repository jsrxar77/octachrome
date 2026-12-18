//! MIDI out (docs/features.md §M).
use octachrome::bench::Bench;
use octachrome_hw::Button;

// F-M01: the MIDI track emits well-formed note-on/note-off messages on one channel.
#[test]
fn f_m01_midi_messages_are_well_formed() {
    let mut b = Bench::demo();
    b.press(Button::Play);
    b.run_ms(3000);
    let msgs = b.midi_between(0, 3000);
    assert!(!msgs.is_empty(), "no MIDI at all");
    let channel = msgs[0][0] & 0x0f;
    let mut notes_on = 0;
    for m in &msgs {
        assert!(m.len() == 3, "message of {} bytes", m.len());
        // Notes, plus the CC74 (filter) that the bridge sends on parameter change.
        assert!(
            matches!(m[0] & 0xf0, 0x80 | 0x90 | 0xb0),
            "status {:#x} is not note or CC",
            m[0]
        );
        assert_eq!(m[0] & 0x0f, channel, "messages on more than one channel");
        assert!(m[1] < 128 && m[2] < 128, "data byte out of range: {m:?}");
        if m[0] & 0xf0 == 0xb0 {
            assert_eq!(m[1], 74, "unexpected controller {}", m[1]);
            continue;
        }
        if m[0] & 0xf0 == 0x90 && m[2] > 0 {
            notes_on += 1;
        }
    }
    assert!(notes_on > 0, "no note-on with velocity above zero");
    b.capture("f-m01-midi");
}

// F-M02: a full run of the demo loses no events.
#[test]
fn f_m02_demo_loses_no_events() {
    let mut b = Bench::demo();
    b.press(Button::Play);
    b.run_ms(7000);
    assert_eq!(b.dropped(), 0, "{} events dropped", b.dropped());
}

// F-M10: the pressure of a finger on a held pad of the MIDI out's track goes out as channel aftertouch (0xD0), only when the value changes;
// on another instrument it is ignored.
#[test]
fn f_m10_pad_pressure_is_channel_aftertouch_on_the_midi_out() {
    let mut b = Bench::demo();
    b.press(Button::Keyboard);
    b.press(Button::Group(7)); // the MIDI out of the demo
    let t0 = b.now_ms();
    b.strike(3);
    b.run_ms(30);
    b.pressure(3, 0.5);
    b.run_ms(30);
    b.pressure(3, 0.5);
    b.run_ms(30);
    b.pressure(3, 1.0);
    b.run_ms(30);
    b.release(3);
    b.run_ms(100);
    let msgs: Vec<_> = b.midi_between(t0, t0 + 400).into_iter().filter(|m| m[0] & 0xf0 == 0xd0).collect();
    assert_eq!(msgs.iter().map(|m| m[1]).collect::<Vec<_>>(), vec![64, 127], "one for each value that changed");
    assert!(msgs.iter().all(|m| m.len() == 2));
    b.press(Button::Group(0)); // the drums: nothing to send it to
    let t1 = b.now_ms();
    b.strike(3);
    b.run_ms(30);
    b.pressure(3, 0.8);
    b.run_ms(30);
    b.release(3);
    b.run_ms(100);
    assert!(b.midi_between(t1, t1 + 200).iter().all(|m| m[0] & 0xf0 != 0xd0));
}
