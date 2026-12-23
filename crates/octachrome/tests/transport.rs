//! Transport (docs/features.md §T).
use octachrome::bench::Bench;
use octachrome_hw::Button;
use std::sync::atomic::Ordering::Relaxed;

// F-T01: PLAY starts the sequencer and the sound; a second PLAY pauses it where it is, and a third carries on from there.
#[test]
fn f_t01_play_pauses_and_carries_on() {
    let mut b = Bench::demo();
    assert!(!b.status().playing.load(Relaxed));
    b.press(Button::Play);
    assert!(b.status().playing.load(Relaxed));
    b.run_ms(1300); // track A has moved on from step 1 by now
    assert!(b.rms_db(0, 1000) > -40.0, "no sound after PLAY: {} dB", b.rms_db(0, 1000));
    b.capture("f-t01-playing");

    b.press(Button::Play);
    assert!(!b.status().playing.load(Relaxed));
    b.run_ms(3000); // let the tails die out
    let t = b.now_ms();
    assert!(b.silent(t - 500, t), "still sounding after the pause: {} dB", b.peak_db(t - 500, t));
    let (tick, step) = (b.status().tick.load(Relaxed), b.status().playhead[0].load(Relaxed));
    assert!(tick > 0 && step > 0, "precondition: it had moved on ({tick} ticks, step {step})");
    assert_eq!(b.status().tick.load(Relaxed), tick, "a pause does not move");

    b.press(Button::Play);
    b.tick();
    assert!(b.status().playing.load(Relaxed));
    let now = b.status().tick.load(Relaxed);
    assert!(now >= tick && now < tick + 24, "PLAY after a pause carries on from tick {tick}, not from the top: {now}");
    assert_ne!(b.status().playhead[0].load(Relaxed), 0, "and the playhead stays where it was");
    b.run_ms(1000);
    let t = b.now_ms();
    assert!(b.rms_db(t - 1000, t) > -40.0, "no sound after carrying on: {} dB", b.rms_db(t - 1000, t));
}

// F-T02: STOP stops the sequencer, the audio falls to silence and it goes back to the top: the next PLAY starts at step 1,
// after a pause too.
#[test]
fn f_t02_stop_silences_and_goes_back_to_the_top() {
    let mut b = Bench::demo();
    b.press(Button::Play);
    b.run_ms(1300);
    b.press(Button::Stop);
    assert!(!b.status().playing.load(Relaxed));
    b.run_ms(3000);
    let t = b.now_ms();
    assert!(b.silent(t - 500, t), "not silent after STOP: {} dB", b.peak_db(t - 500, t));
    assert_eq!(b.status().playhead[0].load(Relaxed), 0, "STOP shows step 1");
    b.press(Button::Play);
    b.tick();
    assert!(b.status().tick.load(Relaxed) < 24, "PLAY after STOP starts from the top");

    // paused, then STOP: the next PLAY starts from the top as well
    b.run_ms(1300);
    b.press(Button::Play);
    b.run_ms(100);
    assert!(b.status().tick.load(Relaxed) > 24, "precondition: paused away from the top");
    b.press(Button::Stop);
    b.run_ms(100);
    assert_eq!(b.status().playhead[0].load(Relaxed), 0, "STOP while paused goes back to step 1");
    b.press(Button::Play);
    b.tick();
    assert!(b.status().tick.load(Relaxed) < 24, "PLAY after a pause and STOP starts from the top");
}

// F-T03: RESTART goes back to step 1 and keeps playing.
#[test]
fn f_t03_restart_returns_to_step_one() {
    let mut b = Bench::demo();
    b.press(Button::Play);
    b.run_ms(1300); // track A has moved on from step 1 by now
    assert!(b.status().playhead[0].load(Relaxed) > 0, "precondition: playhead should have moved");
    b.press(Button::Restart);
    b.tick();
    assert!(b.status().playing.load(Relaxed), "RESTART must keep playing");
    assert_eq!(b.status().playhead[0].load(Relaxed), 0, "RESTART must return to step 1");
}

// F-T04: tracks of different length drift apart (polymetry); the playhead
// never leaves its own length. Track B (index 1) has length 7.
#[test]
fn f_t04_polymeter_stays_in_length() {
    let mut b = Bench::demo();
    assert_eq!(b.project().tracks[2].length, 7, "precondition");
    b.press(Button::Play);
    let (mut max, mut seen_others) = (0u8, std::collections::BTreeSet::new());
    for _ in 0..(4 * 60) {
        b.tick();
        let p = b.status().playhead[2].load(Relaxed);
        max = max.max(p);
        seen_others.insert(p);
    }
    assert!(max <= 6, "playhead {max} is outside a length-7 track");
    assert_eq!(max, 6, "playhead never reached the last step");
    assert_eq!(seen_others.len(), 7, "expected all seven steps, got {seen_others:?}");
}

// F-T05: TAP works the tempo out from the taps (the average gap of the last ones), and a pause of more than two seconds starts over.
#[test]
fn f_t05_tap_sets_the_tempo() {
    let mut b = Bench::empty();
    let mut at = Vec::new();
    for _ in 0..4 {
        at.push(b.now_ms());
        b.press(Button::Tap);
        b.run_ms(500);
    }
    let want = 60_000.0 / ((at[3] - at[0]) as f32 / 3.0);
    assert!((b.project().bpm - want).abs() < 2.0, "four taps {:?} ms apart are {want} bpm: {}", at, b.project().bpm);
    // after a long pause the first tap only starts counting
    b.run_ms(3000);
    let bpm = b.project().bpm;
    let first = b.now_ms();
    b.press(Button::Tap);
    assert_eq!(b.project().bpm, bpm, "one tap does not change the tempo");
    b.run_ms(600);
    let second = b.now_ms();
    b.press(Button::Tap);
    let want = 60_000.0 / (second - first) as f32;
    assert!((b.project().bpm - want).abs() < 3.0, "two taps {} ms apart are {want} bpm: {}", second - first, b.project().bpm);
}

// F-T06: SHIFT + TAP turns the metronome on and off; while it is on it clicks on every beat of a running sequencer, and it is silent when off.
#[test]
fn f_t06_shift_tap_is_the_metronome() {
    let mut b = Bench::empty();
    b.press(Button::Play);
    b.run_ms(700);
    assert!(b.silent(0, 700), "an empty pattern is silent without the metronome");
    b.button_down(Button::Shift);
    b.press(Button::Tap);
    b.button_up(Button::Shift);
    assert!(b.ui().metronome);
    b.run_ms(1000);
    assert!(b.peak(800, 1700) > 0.02, "the metronome clicks");
    b.button_down(Button::Shift);
    b.press(Button::Tap);
    b.button_up(Button::Shift);
    assert!(!b.ui().metronome);
    b.run_ms(400);
    assert!(b.silent(1900, 2100), "and stops");
}

// F-T07: STOP pressed again, already stopped at step 1, silences everything at once: the tails of the delay and the reverb that one
// STOP lets ring, and the voices of a piece cut in the middle.
#[test]
fn f_t07_stop_twice_silences_everything() {
    // a kick on B sent to the reverb (bus 1) or the delay (bus 0); `stops` presses of STOP once it has played
    let after = |bus: u8, stops: usize| {
        let mut b = Bench::empty();
        b.app.handle.seq(octachrome_seq::Command::SetStep { track: 1, step: 0, value: octachrome_seq::Step::on(36) });
        b.app.handle.seq(octachrome_seq::Command::SetSend { track: 1, bus, value: 127 });
        b.app.handle.seq(octachrome_seq::Command::SetMasterSends { index: 2, value: 255 });
        b.press(Button::Play);
        b.run_ms(300);
        for _ in 0..stops {
            b.press(Button::Stop);
            b.run_ms(20);
        }
        let from = b.now_ms() + 30;
        b.run_ms(800);
        b.peak_db(from, from + 800)
    };
    for bus in [0, 1] {
        let once = after(bus, 1);
        let twice = after(bus, 2);
        assert!(once > -60.0, "one STOP lets the tail of send {bus} ring: {once} dB");
        assert!(twice < -90.0, "two STOPs leave nothing of send {bus}: {twice} dB");
    }

    // a whole piece, cut in the middle: silent right after the second STOP, and PLAY still starts from the top with sound
    let mut b = Bench::demo();
    b.press(Button::Play);
    b.run_ms(1300);
    b.press(Button::Stop);
    b.run_ms(20);
    b.press(Button::Stop);
    b.run_ms(20);
    let from = b.now_ms();
    b.run_ms(500);
    assert!(b.silent(from, from + 500), "something still sounds after STOP twice: {} dB", b.peak_db(from, from + 500));
    assert!(!b.status().playing.load(Relaxed));
    b.press(Button::Play);
    b.tick();
    assert!(b.status().tick.load(Relaxed) < 24, "PLAY after STOP twice starts from the top");
    b.run_ms(1000);
    let t = b.now_ms();
    assert!(b.rms_db(t - 1000, t) > -40.0, "and it sounds again: {} dB", b.rms_db(t - 1000, t));
}
