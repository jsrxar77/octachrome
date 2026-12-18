//! Step sequencer (docs/features.md §S).
use octachrome::bench::Bench;
use octachrome_hw::{leds::button_slot, Button};

// F-S01: in STEP, tapping a pad toggles its step; the LED follows (level 3 on, 1 off).
#[test]
fn f_s01_tap_toggles_step_and_led() {
    let mut b = Bench::demo();
    b.press(Button::Group(1));
    b.press(Button::Step);
    let pad = 15; // step 3: off in the demo's kick track
    assert!(!b.project().tracks[1].steps[3].active, "precondition");
    assert_eq!(b.leds().pad(pad) & 3, 1, "inactive step should be dim");

    b.tap(pad);
    assert!(b.project().tracks[1].steps[3].active);
    assert_eq!(b.leds().pad(pad) & 3, 3, "active step should be bright");

    b.tap(pad);
    assert!(!b.project().tracks[1].steps[3].active);
}

// F-S02: holding a pad past 300 ms opens the inspector and does not toggle the step.
#[test]
fn f_s02_hold_opens_inspector_without_toggling() {
    let mut b = Bench::demo();
    b.press(Button::Group(1));
    let pad = 15;
    b.strike(pad);
    b.run_ms(350);
    assert_eq!(b.ui().inspect_step, Some(3), "inspector should be open on step 3");
    b.release(pad);
    assert!(!b.project().tracks[1].steps[3].active, "release after a hold must not toggle");
    b.capture("f-s02-inspector");
}

// F-S03: ERASE held + pad clears the step.
#[test]
fn f_s03_erase_clears_step() {
    let mut b = Bench::demo();
    b.press(Button::Group(1));
    assert!(b.project().tracks[1].steps[0].active, "precondition: step 1 is on");
    b.button_down(Button::Erase);
    b.tap(12); // pad 12 is step 1
    b.button_up(Button::Erase);
    assert!(!b.project().tracks[1].steps[0].active);
}

// F-S04: pads past the track length are dark.
#[test]
fn f_s04_pads_past_length_are_off() {
    let mut b = Bench::demo();
    b.press(Button::Group(2)); // track C (FmBass), length 7
    assert_eq!(b.project().tracks[2].length, 7, "precondition");
    assert_eq!(b.leds().pad(4), 0, "pad 4 is step 9, past length 7: must be off");
    assert_ne!(b.leds().pad(8) & 3, 0, "pad 8 is step 1, inside the track: must be lit");
}

// F-S05: a group selects its track; its LED is brighter than the others'.
#[test]
fn f_s05_group_selects_track() {
    let mut b = Bench::demo();
    b.press(Button::Group(4));
    assert_eq!(b.ui().track, 4);
    let lvl = |b: &Bench, g: u8| b.leds().slots[button_slot(Button::Group(g)).unwrap()] & 3;
    assert!(lvl(&b, 4) > lvl(&b, 0), "selected group should be brighter");
}

// F-S06: encoder 1 changes the track length in steps of one, clamped to 1..=16.
#[test]
fn f_s06_knob1_sets_length() {
    let mut b = Bench::demo();
    b.press(Button::Group(1));
    assert_eq!(b.project().tracks[1].length, 16, "precondition");
    b.knob(0, -200); // five detents
    assert_eq!(b.project().tracks[1].length, 11);
    b.knob(0, -20_000);
    assert_eq!(b.project().tracks[1].length, 1, "clamped at 1");
    b.knob(0, 20_000);
    assert_eq!(b.project().tracks[1].length, 16, "clamped at 16");
}

// F-S07: MUTE held + group toggles the track's mute.
#[test]
fn f_s07_mute_group_toggles_mute() {
    let mut b = Bench::demo();
    b.button_down(Button::Mute);
    b.press(Button::Group(7));
    b.button_up(Button::Mute);
    assert!(b.project().tracks[7].muted);
    b.button_down(Button::Mute);
    b.press(Button::Group(7));
    b.button_up(Button::Mute);
    assert!(!b.project().tracks[7].muted);
}

// F-S19: ERASE held + group empties that track (every step), leaves the others, its length and its instrument, and the selected
// track does not change; the track makes no more notes.
#[test]
fn f_s19_erase_group_empties_the_track() {
    let mut b = Bench::demo();
    let (t, other) = (0usize, 1usize);
    assert!(b.project().tracks[t].steps.iter().any(|s| s.active), "the demo has steps on track A");
    let (len, others, inst, sel) = (b.project().tracks[t].length, b.project().tracks[other].steps, b.instrument(t), b.ui().track);
    b.button_down(Button::Erase);
    b.press(Button::Group(t as u8));
    b.button_up(Button::Erase);
    assert!(b.project().tracks[t].steps.iter().all(|s| !s.active), "track A is empty");
    assert_eq!(b.project().tracks[other].steps, others, "track B is left alone");
    assert_eq!(b.project().tracks[t].length, len);
    assert_eq!(b.instrument(t), inst);
    assert_eq!(b.ui().track, sel, "ERASE + group does not select the track");
    b.press(Button::Play);
    b.run_ms(2_000);
    assert_eq!(b.status().note_count[t].load(std::sync::atomic::Ordering::Relaxed), 0, "an empty track plays nothing");
}

// F-S20: SOLO held + group: only that track sounds (the others make no notes and show as muted), SOLO is strong while it is on,
// the project's own mutes are not touched, the same again lets them all sound, and opening a project ends it.
#[test]
fn f_s20_solo_group_isolates_the_track() {
    use std::sync::atomic::Ordering::Relaxed;
    let solo = |b: &mut Bench, g: u8| {
        b.button_down(Button::Solo);
        b.press(Button::Group(g));
        b.button_up(Button::Solo);
    };
    let counts = |b: &Bench| (0..8).map(|t| b.status().note_count[t].load(Relaxed)).collect::<Vec<_>>();
    let mut b = Bench::demo();
    let sel = b.ui().track;
    b.press(Button::Play);
    b.run_ms(1_000);
    let playing: Vec<usize> = (0..8).filter(|&t| counts(&b)[t] > 0).collect();
    assert!(playing.len() >= 2, "the demo plays on several tracks: {playing:?}");
    let (keep, other) = (playing[0], playing[1]);
    solo(&mut b, keep as u8);
    b.run_ms(50);
    let before = counts(&b);
    b.run_ms(2_000);
    let after = counts(&b);
    assert!(after[keep] > before[keep], "the soloed track plays");
    for t in 0..8 {
        if t != keep {
            assert_eq!(after[t], before[t], "track {t} is silent while {keep} is soloed");
            assert!(b.status().muted(t, b.project().tracks[t].muted), "track {t} shows as muted");
        }
    }
    assert!(!b.status().muted(keep, false));
    assert!((0..8).all(|t| !b.project().tracks[t].muted), "the project's mutes are not touched");
    assert_eq!(b.ui().track, sel, "SOLO + group does not select the track");
    b.tick();
    let solo_led = b.leds().slots[octachrome_hw::leds::button_slot(Button::Solo).unwrap()];
    assert!(solo_led > 30, "SOLO is strong while on: {solo_led}");
    solo(&mut b, keep as u8);
    b.run_ms(50);
    let before = counts(&b);
    b.run_ms(2_000);
    assert!(counts(&b)[other] > before[other], "the same again lets them all sound");
    assert!(!b.status().muted(other, false));
    solo(&mut b, keep as u8);
    b.press(Button::File);
    b.tap((0..16u8).find(|&p| octachrome::Controller::pad_to_step(p) == 0).unwrap());
    b.run_ms(50);
    assert!((0..8).all(|t| !b.status().muted(t, b.project().tracks[t].muted)) || b.project().song.on, "a project opened ends the solo");
}

// F-S21: EVENTS and screen button 2 open the components of the last step touched on the selected track (step 1 when none was),
// each track keeps its own, EVENTS again closes them; EVENTS is faint while composing, strong while they are open, dark in settings.
#[test]
fn f_s21_events_opens_the_last_step_touched() {
    let pad_of = |slot: u8| (0..16u8).find(|&p| octachrome::Controller::pad_to_step(p) == slot).unwrap();
    let led = |b: &Bench, btn: Button| b.leds().slots[octachrome_hw::leds::button_slot(btn).unwrap()];
    let mut b = Bench::demo();
    b.press(Button::Group(2));
    b.tick();
    assert!((1..=30).contains(&led(&b, Button::Events)), "EVENTS is faint while composing");
    b.press(Button::Events);
    assert_eq!(b.ui().inspect_step, Some(0), "nothing touched yet: step 1");
    b.tick();
    assert!(led(&b, Button::Events) > 30, "EVENTS is strong while the components are open");
    b.press(Button::Events);
    assert_eq!(b.ui().inspect_step, None, "EVENTS again closes them");
    b.tap(pad_of(5)); // step 6 of track C
    b.tap(pad_of(5)); // (back as it was)
    b.press(Button::Events);
    assert_eq!(b.ui().inspect_step, Some(5), "EVENTS opens the last step touched");
    b.press(Button::Screen(1));
    b.press(Button::Screen(2));
    assert_eq!(b.ui().inspect_step, Some(5), "button 2 too");
    b.press(Button::Screen(1));
    b.press(Button::Group(3));
    b.tap(pad_of(9));
    b.tap(pad_of(9));
    b.press(Button::Screen(2));
    assert_eq!(b.ui().inspect_step, Some(9), "track D has its own");
    b.press(Button::Screen(1));
    b.press(Button::Group(2));
    b.press(Button::Events);
    assert_eq!(b.ui().inspect_step, Some(5), "track C kept step 6");
    b.press(Button::Settings);
    b.tick();
    assert_eq!(led(&b, Button::Events), 0, "dark in settings");
}

// F-S08: a muted track sends no new notes. Track H is the MIDI track.
#[test]
fn f_s08_muted_track_is_silent() {
    let mut b = Bench::demo();
    b.press(Button::Play);
    b.run_ms(1500);
    let before = b.midi_between(0, 1500).iter().filter(|m| m[0] & 0xf0 == 0x90).count();
    assert!(before > 0, "precondition: MIDI track should play notes before mute");

    b.button_down(Button::Mute);
    b.press(Button::Group(7));
    b.button_up(Button::Mute);
    let t = b.now_ms() + 50;
    b.run_ms(2500);
    let after = b.midi_between(t, b.now_ms()).iter().filter(|m| m[0] & 0xf0 == 0x90).count();
    assert_eq!(after, 0, "{after} note-ons after mute");
}

// F-S22: SELECT + a pad or a group chooses it without sounding it: a step is not toggled and is the one EVENTS opens, a kit sound
// of PAD MODE is chosen and nothing plays, a group selects its track.
#[test]
fn f_s22_select_chooses_without_sounding() {
    let pad_of = |slot: u8| (0..16u8).find(|&p| octachrome::Controller::pad_to_step(p) == slot).unwrap();
    let mut b = Bench::demo();
    b.press(Button::Group(2));
    let steps = b.project().tracks[2].steps;
    let notes = b.status().note_count[2].load(std::sync::atomic::Ordering::Relaxed);
    b.button_down(Button::Select);
    b.tap(pad_of(5));
    b.button_up(Button::Select);
    assert_eq!(b.project().tracks[2].steps, steps, "the step is not toggled");
    b.press(Button::Events);
    assert_eq!(b.ui().inspect_step, Some(5), "it is the one EVENTS opens");
    assert_eq!(b.status().note_count[2].load(std::sync::atomic::Ordering::Relaxed), notes, "nothing sounded");
    b.press(Button::Events);
    b.button_down(Button::Select);
    b.press(Button::Group(0)); // the drums
    b.tick();
    assert_eq!(b.ui().track, 0, "a group selects its track");
    b.press(Button::PadMode);
    b.tick();
    let kick = b.status().note_count[0].load(std::sync::atomic::Ordering::Relaxed);
    b.tap(3);
    b.tick();
    assert_eq!(b.ui().lane, Some(3), "the kit's sound of that pad is chosen");
    assert_eq!(b.status().note_count[0].load(std::sync::atomic::Ordering::Relaxed), kick, "and it does not sound");
}

// F-S23: SHIFT + REC, stopped, counts three beats of the tempo and then arms REC and plays; REC, STOP or PLAY during the count
// cancel it; while playing it only arms. REC is strong while it counts.
#[test]
fn f_s23_shift_rec_counts_in() {
    let mut b = Bench::demo();
    let led = |b: &Bench| b.leds().slots[octachrome_hw::leds::button_slot(Button::Rec).unwrap()];
    let shift_rec = |b: &mut Bench| {
        b.button_down(Button::Shift);
        b.press(Button::Rec);
        b.button_up(Button::Shift);
    };
    b.press(Button::Stop);
    b.tick();
    let beat = (60_000.0 / b.project().bpm) as u64;
    let faint = led(&b);
    shift_rec(&mut b);
    b.tick();
    assert_eq!(b.ui().rec_count, 3);
    assert!(!b.ui().rec, "not armed yet");
    assert_ne!(led(&b), faint, "REC is strong while it counts");
    b.run_ms(beat);
    assert_eq!(b.ui().rec_count, 2);
    b.run_ms(2 * beat);
    assert_eq!(b.ui().rec_count, 0);
    assert!(b.ui().rec, "armed after the third beat");
    assert!(b.status().playing.load(std::sync::atomic::Ordering::Relaxed), "and it plays");
    b.press(Button::Rec);
    shift_rec(&mut b);
    assert!(b.ui().rec, "while playing it only arms");
    assert_eq!(b.ui().rec_count, 0);
    b.press(Button::Rec);
    for cancel in [Button::Rec, Button::Stop] {
        b.press(Button::Stop);
        b.tick();
        shift_rec(&mut b);
        b.press(cancel);
        b.run_ms(4 * beat);
        assert!(!b.ui().rec, "{cancel:?} cancels");
        assert!(!b.status().playing.load(std::sync::atomic::Ordering::Relaxed));
    }
}

// F-S25: DUPLICATE held, a step, a group or a pattern touched and then another one copies the first over the second; the source is
// forgotten when DUPLICATE is let go; DUPLICATE is faint while composing.
#[test]
fn f_s25_duplicate_copies_a_step_a_track_and_a_pattern() {
    let pad_of = |slot: u8| (0..16u8).find(|&p| octachrome::Controller::pad_to_step(p) == slot).unwrap();
    let led = |b: &Bench| b.leds().slots[octachrome_hw::leds::button_slot(Button::Duplicate).unwrap()];
    let mut b = Bench::demo();
    b.press(Button::Group(2));
    b.tick();
    assert!((1..=30).contains(&led(&b)), "faint while composing");
    b.app.handle.seq(octachrome_seq::Command::SetStep { track: 2, step: 3, value: octachrome_seq::Step::on(40) });
    b.app.handle.seq(octachrome_seq::Command::SetStep { track: 2, step: 4, value: octachrome_seq::Step::default() });
    b.button_down(Button::Duplicate);
    b.tap(pad_of(3));
    b.tap(pad_of(4));
    b.button_up(Button::Duplicate);
    let t = &b.project().tracks[2];
    assert!(t.steps[4].active && t.steps[4].note == 40, "the step was copied");
    assert_eq!(b.ui().track, 2, "the selected track stays");
    b.button_down(Button::Duplicate);
    b.press(Button::Group(2));
    b.press(Button::Group(5));
    b.button_up(Button::Duplicate);
    assert_eq!(b.project().tracks[5].steps, b.project().tracks[2].steps, "the track was copied");
    assert_eq!(b.ui().track, 2);
    b.press(Button::Pattern);
    b.button_down(Button::Duplicate);
    b.tap(pad_of(0));
    b.tap(pad_of(3));
    b.button_up(Button::Duplicate);
    assert_eq!(b.project().pattern(2, 3).unwrap().steps, b.project().tracks[2].steps, "the pattern was copied");
    b.press(Button::Pattern);
    // letting go forgets the source: a new touch is a source again, not a destination
    b.button_down(Button::Duplicate);
    b.tap(pad_of(3));
    b.button_up(Button::Duplicate);
    b.button_down(Button::Duplicate);
    b.tap(pad_of(4));
    b.button_up(Button::Duplicate);
    assert!(b.project().tracks[2].steps[4].note == 40, "nothing was pasted");
}

// F-S26: SHIFT + ERASE turns replace on or off (it does not erase anything); with REC armed, a note played over a step
// takes the step's place instead of adding to it (the components it had go); ERASE is strong while replace is on.
#[test]
fn f_s26_shift_erase_replaces_what_rec_writes() {
    use octachrome_seq::{step::StepComponent, Command};
    let mut b = Bench::empty();
    let ratchets = |b: &Bench| b.project().tracks[6].steps.iter().filter(|s| !s.components.is_empty()).count();
    let fill = |b: &mut Bench| {
        for i in 0..16u8 {
            let mut s = octachrome_seq::step::Step { active: true, ..Default::default() };
            s.components.push(StepComponent::Ratchet(2));
            b.app.handle.seq(Command::SetStep { track: 6, step: i, value: s });
        }
    };
    b.press(Button::Group(6));
    b.press(Button::Keyboard);
    b.press(Button::Rec);
    let faint = b.leds().slots[button_slot(Button::Erase).unwrap()];
    // without replace the note adds to the step, whose ratchet stays
    fill(&mut b);
    b.press(Button::Play);
    b.run_ms(300);
    b.strike(0);
    b.release(0);
    b.run_ms(100);
    assert_eq!(ratchets(&b), 16, "layered: no step lost its component");
    b.press(Button::Stop);
    // SHIFT + ERASE: replace on, nothing erased
    b.button_down(Button::Shift);
    b.press(Button::Erase);
    b.button_up(Button::Shift);
    assert!(b.ui().replace);
    assert!(b.project().tracks[6].steps.iter().all(|s| s.active), "nothing was erased");
    assert_ne!(b.leds().slots[button_slot(Button::Erase).unwrap()], faint, "ERASE is strong while replace is on");
    b.press(Button::Play);
    b.run_ms(300);
    b.strike(0);
    b.release(0);
    b.run_ms(100);
    assert_eq!(ratchets(&b), 15, "replaced: the step that was played lost its component");
    b.press(Button::Stop);
    b.button_down(Button::Shift);
    b.press(Button::Erase);
    b.button_up(Button::Shift);
    assert!(!b.ui().replace, "the same again turns it off");
}

// F-S27: VARIATION varies the selected track a little: the velocities of its active steps move (never out of 1..127), some
// get a chance, the steps that were off stay off, and the other tracks do not change; VARIATION is faint while composing.
#[test]
fn f_s27_variation_varies_the_track() {
    use octachrome_seq::{step::StepComponent, Command};
    let mut b = Bench::empty();
    for i in 0..16u8 {
        let s = octachrome_seq::step::Step { active: i % 2 == 0, velocity: 100, ..Default::default() };
        b.app.handle.seq(Command::SetStep { track: 0, step: i, value: s });
    }
    let other = b.project().tracks[1].steps;
    b.tick();
    assert_ne!(b.leds().slots[button_slot(Button::Variation).unwrap()], 0, "VARIATION is lit while composing");
    b.run_ms(7);
    b.press(Button::Variation);
    let t = &b.project().tracks[0];
    assert!(t.steps.iter().take(16).any(|s| s.active && s.velocity != 100), "some velocity moved");
    assert!(t.steps.iter().take(16).all(|s| (s.velocity as i32 - 100).abs() <= 12), "by at most 12");
    assert!(t.steps.iter().take(16).enumerate().all(|(i, s)| s.active == (i % 2 == 0)), "no step switched on or off");
    assert!(t.steps.iter().any(|s| s.components.iter().any(|c| matches!(c, StepComponent::Chance(75)))), "some step got a chance");
    assert!(b.project().tracks[1].steps == other, "the other tracks stay");
}

// F-S28: FOLLOW makes what is shown follow what plays (a pattern asked for in PATTERN is shown when it starts, not before); SHIFT +
// FOLLOW changes how REC rounds a note (nearest, down, up) and leaves FOLLOW as it was; FOLLOW is faint while composing.
#[test]
fn f_s28_follow_shows_what_plays_and_shift_rounds() {
    use std::sync::atomic::Ordering::Relaxed;
    let mut b = Bench::empty();
    b.tick();
    let faint = b.leds().slots[button_slot(Button::Follow).unwrap()];
    assert_ne!(faint, 0, "FOLLOW is lit while composing");
    b.press(Button::Follow);
    b.tick();
    assert!(b.ui().follow);
    assert_ne!(b.leds().slots[button_slot(Button::Follow).unwrap()], faint, "strong while on");
    let pad = (0..16u8).find(|&p| octachrome::Controller::pad_to_step(p) == 1).unwrap();
    b.press(Button::Pattern);
    b.press(Button::Play);
    b.run_ms(200);
    b.strike(pad);
    b.release(pad);
    b.run_ms(100);
    assert_eq!(b.project().current[0], 0, "still shows what plays");
    b.run_ms(4000);
    assert_eq!(b.status().pattern[0].load(Relaxed), 1, "it started");
    assert_eq!(b.project().current[0], 1, "and now it is shown");
    b.press(Button::Stop);
    b.press(Button::Stop);
    b.press(Button::Follow);
    assert!(!b.ui().follow, "again turns it off");
    b.button_down(Button::Shift);
    b.press(Button::Follow);
    b.button_up(Button::Shift);
    assert!(!b.ui().follow, "SHIFT + FOLLOW leaves it as it was");
    assert_eq!(b.ui().quantize, 1, "and REC rounds down");
    for _ in 0..2 {
        b.button_down(Button::Shift);
        b.press(Button::Follow);
        b.button_up(Button::Shift);
    }
    assert_eq!(b.ui().quantize, 0, "up, then nearest again");
}

// F-S29: NOTE REPEAT: a pad held in KEYBOARD sounds again at the rate (1/16 at first; REC writes every one), SHIFT + NOTE REPEAT
// changes the rate and leaves it on, several pads held go one after the other, and it is strong while on.
#[test]
fn f_s29_note_repeat_sounds_the_held_pad_again() {
    let mut b = Bench::empty();
    b.press(Button::Group(6));
    b.press(Button::Keyboard);
    b.tick();
    let faint = b.leds().slots[button_slot(Button::NoteRepeat).unwrap()];
    b.press(Button::NoteRepeat);
    b.tick();
    assert!(b.ui().repeat);
    assert_ne!(b.leds().slots[button_slot(Button::NoteRepeat).unwrap()], faint, "strong while on");
    assert_eq!(b.ui().mode, octachrome_ui::Mode::Keys, "it does not open PERFORM any more");
    b.press(Button::Rec);
    b.press(Button::Play);
    b.run_ms(100);
    b.strike(0);
    b.run_ms(1000);
    b.release(0);
    let active = |b: &Bench| b.project().tracks[6].steps.iter().filter(|s| s.active).count();
    assert!(active(&b) >= 5, "held for a second, it was written again and again ({})", active(&b));
    // one after the other: two pads held write two notes
    b.press(Button::Stop);
    b.press(Button::Stop);
    b.app.handle.seq(octachrome_seq::Command::ClearTrack { track: 6 });
    b.button_down(Button::Shift);
    b.press(Button::NoteRepeat);
    b.button_up(Button::Shift);
    assert_eq!(b.ui().repeat_rate_index(), 3, "the rate went on to 1/32");
    assert!(b.ui().repeat, "and it stays on");
    b.press(Button::Play);
    b.run_ms(100);
    b.strike(0);
    b.strike(4);
    b.run_ms(1000);
    b.release(0);
    b.release(4);
    let notes: std::collections::BTreeSet<u8> = b.project().tracks[6].steps.iter().filter(|s| s.active).map(|s| s.note).collect();
    assert!(notes.contains(&48) && notes.contains(&52), "both notes were written: {notes:?}");
    b.press(Button::NoteRepeat);
    assert!(!b.ui().repeat, "again turns it off");
}

// F-S30: AUTO + an instrument knob, while the sequencer runs, writes the knob's value as the lock of that parameter on the steps it
// passes (a lock it had is replaced, not added to); without AUTO nothing is written; SHIFT + AUTO leaves it on and AUTO again turns it
// off; AUTO is faint while composing and strong while on.
#[test]
fn f_s30_auto_records_a_knob_into_the_steps() {
    use octachrome_seq::{step::StepComponent, Command};
    let mut b = Bench::empty();
    for i in 0..16u8 {
        b.app.handle.seq(Command::SetStep { track: 0, step: i, value: octachrome_seq::step::Step { active: true, ..Default::default() } });
    }
    let locks = |b: &Bench| -> Vec<(usize, u8)> {
        let mut v = vec![];
        for (i, s) in b.project().tracks[0].steps.iter().enumerate().take(16) {
            for c in s.components.iter() {
                if let StepComponent::ParamLock { index: 0, value } = *c {
                    v.push((i, value));
                }
            }
        }
        v
    };
    b.tick();
    let faint = b.leds().slots[button_slot(Button::Auto).unwrap()];
    assert_ne!(faint, 0, "AUTO is lit while composing");
    b.press(Button::Play);
    b.run_ms(100);
    b.knob(4, 5);
    b.run_ms(300);
    assert!(locks(&b).is_empty(), "no AUTO, nothing written");
    b.button_down(Button::Auto);
    for _ in 0..6 {
        b.knob(4, 4);
        b.run_ms(130);
    }
    b.button_up(Button::Auto);
    let l = locks(&b);
    assert!(l.len() >= 3, "a sweep leaves a lock on each step it passed: {l:?}");
    assert!(l.windows(2).all(|w| w[1].1 >= w[0].1 || w[1].0 < w[0].0), "rising as the knob went up: {l:?}");
    let n = l.len();
    b.run_ms(150);
    assert_eq!(locks(&b).len(), n, "letting go of AUTO stops writing");
    // SHIFT + AUTO: on until it is pressed again
    b.button_down(Button::Shift);
    b.press(Button::Auto);
    b.button_up(Button::Shift);
    b.tick();
    assert!(b.ui().auto);
    assert_ne!(b.leds().slots[button_slot(Button::Auto).unwrap()], faint, "strong while on");
    b.knob(4, 8);
    b.run_ms(200);
    assert!(locks(&b).len() >= n, "it writes without holding it");
    b.press(Button::Auto);
    assert!(!b.ui().auto, "AUTO again turns it off");
    // REC armed also records the knobs
    b.app.handle.seq(Command::ClearTrack { track: 0 });
    for i in 0..16u8 {
        b.app.handle.seq(Command::SetStep { track: 0, step: i, value: octachrome_seq::step::Step { active: true, ..Default::default() } });
    }
    b.press(Button::Rec);
    for _ in 0..4 {
        b.knob(4, 4);
        b.run_ms(130);
    }
    assert!(!locks(&b).is_empty(), "with REC armed a knob is written too");
}

// F-S31: SHIFT + LOCK saves the eight knobs of the selected track as they are; LOCK puts them back; the other tracks have their own;
// LOCK does nothing where nothing was saved; it is faint while composing and strong while the track has a snapshot.
#[test]
fn f_s31_lock_saves_and_recalls_the_knobs() {
    let mut b = Bench::empty();
    let knobs = |b: &Bench| -> Vec<f32> { (0..8).map(|i| b.app.handle.param(0, i)).collect() };
    b.tick();
    let faint = b.leds().slots[button_slot(Button::Lock).unwrap()];
    assert_ne!(faint, 0, "LOCK is lit while composing");
    let start = knobs(&b);
    b.press(Button::Lock);
    assert_eq!(knobs(&b), start, "nothing saved: nothing happens");
    b.button_down(Button::Shift);
    b.press(Button::Lock);
    b.button_up(Button::Shift);
    b.tick();
    assert_ne!(b.leds().slots[button_slot(Button::Lock).unwrap()], faint, "strong while the track has a snapshot");
    b.knob(4, 20);
    b.knob(5, -20);
    b.run_ms(50);
    assert_ne!(knobs(&b), start, "the knobs moved");
    b.press(Button::Lock);
    b.run_ms(50);
    assert_eq!(knobs(&b), start, "LOCK put them back");
    b.press(Button::Group(1));
    b.tick();
    assert_eq!(b.leds().slots[button_slot(Button::Lock).unwrap()], faint, "another track has none");
}

// F-S32: MACRO goes through the auxiliary places, one for each press: the Brain, the sends of the mixer, the inputs and outputs of
// the settings, and back to composing on the steps; it is strong in those three places and faint elsewhere.
#[test]
fn f_s32_macro_goes_through_the_auxiliary_places() {
    use octachrome_ui::{Main, Mode};
    let mut b = Bench::empty();
    let led = |b: &Bench| b.leds().slots[button_slot(Button::Macro).unwrap()];
    b.tick();
    let faint = led(&b);
    assert_ne!(faint, 0, "MACRO is lit while composing");
    b.press(Button::Macro);
    b.tick();
    assert_eq!((b.ui().main, b.ui().mode), (Main::Instrument, Mode::Brain), "the Brain");
    assert_ne!(led(&b), faint, "strong there");
    b.press(Button::Macro);
    b.tick();
    assert_eq!(b.ui().main, Main::Mixer, "the mixer");
    assert!(b.ui().mixer.page >= 3, "on its sends");
    assert_ne!(led(&b), faint);
    b.press(Button::Macro);
    b.tick();
    assert_eq!((b.ui().main, b.ui().settings.page), (Main::Settings, 1), "the audio settings, inputs and outputs");
    b.press(Button::Macro);
    b.tick();
    assert_eq!((b.ui().main, b.ui().mode), (Main::Instrument, Mode::Step), "and back to the steps");
    assert_eq!(led(&b), faint, "faint again");
    b.press(Button::File);
    b.press(Button::Macro);
    assert_eq!(b.ui().main, Main::Instrument, "from another place it starts with the Brain");
    assert_eq!(b.ui().mode, Mode::Brain);
}

// F-S33: REC armed and playing, a pad of CHORDS writes its chord into the slot of the progression that is sounding (the slot keeps its
// length); with REC off, or stopped, the progression stays.
#[test]
fn f_s33_rec_writes_the_chord_of_a_pad_into_the_progression() {
    use std::sync::atomic::Ordering::Relaxed;
    let mut b = Bench::empty();
    b.press(Button::Chords);
    let before = b.project().brain.progression;
    b.press(Button::Play);
    b.run_ms(100);
    b.strike(2);
    b.release(2);
    assert_eq!(b.project().brain.progression, before, "REC off: nothing written");
    b.press(Button::Rec);
    b.run_ms(600);
    let slot = b.status().chord_slot.load(Relaxed) as usize;
    b.strike(9); // the seventh on the second degree
    b.release(9);
    b.run_ms(50);
    let s = b.project().brain.progression[slot];
    assert_eq!((s.degree, s.kind), (1, octachrome_seq::ChordKind::Seventh), "the chord is in the slot that sounded");
    assert_eq!(s.length, before[slot].length, "its length stays");
    b.press(Button::Stop);
    b.press(Button::Stop);
    let now = b.project().brain.progression;
    b.strike(4);
    b.release(4);
    assert_eq!(b.project().brain.progression, now, "stopped: nothing written");
}

// F-S34: PAGE ◀ ▶ go to the previous and the next page of what the unit shows (the right screen, settings, the mixer), and stop at the
// ends; each is lit only where there is a page that way, and dark where there are no pages.
#[test]
fn f_s34_page_buttons_turn_the_pages() {
    let mut b = Bench::empty();
    let led = |b: &Bench, x: Button| b.leds().slots[button_slot(x).unwrap()];
    b.tick();
    assert_eq!(b.ui().right_page, 0);
    assert_eq!(led(&b, Button::ArrowLeft), 0, "no page before the first");
    assert_ne!(led(&b, Button::ArrowRight), 0, "one after");
    b.press(Button::ArrowRight);
    assert!(b.ui().right_page >= 1, "the next page");
    for _ in 0..6 {
        b.press(Button::ArrowRight);
    }
    assert_eq!(b.ui().right_page, 3, "it stops at the last");
    b.tick();
    assert_eq!(led(&b, Button::ArrowRight), 0, "dark at the end");
    assert_ne!(led(&b, Button::ArrowLeft), 0);
    for _ in 0..6 {
        b.press(Button::ArrowLeft);
    }
    assert_eq!(b.ui().right_page, 0);
    b.press(Button::Settings);
    b.press(Button::ArrowRight);
    assert_eq!(b.ui().settings.page, 1);
    b.press(Button::ArrowLeft);
    b.press(Button::ArrowLeft);
    assert_eq!(b.ui().settings.page, 0);
    b.press(Button::Mixer);
    for _ in 0..9 {
        b.press(Button::ArrowRight);
    }
    assert_eq!(b.ui().mixer.page, 4, "the mixer has five");
    b.press(Button::File);
    b.tick();
    assert_eq!((led(&b, Button::ArrowLeft), led(&b, Button::ArrowRight)), (0, 0), "no pages in FILE");
}

// F-S35: PITCH, MOD and NOTES choose what the Smart Strip does (MOD, the filter, is where it starts; pressing PITCH or NOTES again goes
// back to it); each is lit, the chosen one strongly; in NOTES, with REC armed and playing, a touch writes the note under the finger.
#[test]
fn f_s35_the_smart_strip_changes_what_it_does() {
    use octachrome_ui::StripMode;
    let mut b = Bench::empty();
    let led = |b: &Bench, x: Button| b.leds().slots[button_slot(x).unwrap()];
    b.tick();
    assert_eq!(b.ui().strip_mode, StripMode::Mod);
    assert!(led(&b, Button::Mod) > led(&b, Button::Pitch) && led(&b, Button::Pitch) > 0, "MOD strong, the others faint");
    b.press(Button::Pitch);
    b.tick();
    assert_eq!(b.ui().strip_mode, StripMode::Pitch);
    assert!(led(&b, Button::Pitch) > led(&b, Button::Mod));
    b.press(Button::Pitch);
    assert_eq!(b.ui().strip_mode, StripMode::Mod, "again: back to the filter");
    b.press(Button::Notes);
    assert_eq!(b.ui().strip_mode, StripMode::Notes);
    let before = b.project().tracks[0].steps.iter().filter(|s| s.active).count();
    b.press(Button::Play);
    b.press(Button::Rec);
    b.run_ms(300);
    b.strip(Some(0.5));
    b.run_ms(50);
    b.strip(None);
    b.run_ms(50);
    let after = b.project().tracks[0].steps.iter().filter(|s| s.active).count();
    assert!(after > before, "the touch wrote a note");
    b.press(Button::Mod);
    assert_eq!(b.ui().strip_mode, StripMode::Mod);
}

// F-S36: SHIFT + PERFORM opens PERFORM in "choose": a pad press gives that pad the next effect (SHIFT: the one before), swapping with the pad
// that had it so the sixteen stay, and sounds nothing; PERFORM alone goes back to STEP and the choice is kept for playing.
#[test]
fn f_s36_shift_perform_chooses_the_effects_of_the_pads() {
    let mut b = Bench::empty();
    b.button_down(Button::Shift);
    b.press(Button::Perform);
    b.button_up(Button::Shift);
    assert!(b.ui().punch_choose && b.ui().mode == octachrome_ui::Mode::Punch);
    assert_eq!(b.ui().punch_effect(0), 0);
    b.strike(0);
    b.release(0);
    assert_eq!(b.ui().punch_effect(0), 1, "pad 0 has the next effect");
    assert_eq!(b.ui().punch_effect(1), 0, "and pad 1 has the one it had");
    assert!(b.ui().punch.is_none(), "nothing sounded");
    b.button_down(Button::Shift);
    b.strike(0);
    b.release(0);
    b.button_up(Button::Shift);
    assert_eq!(b.ui().punch_effect(0), 0, "SHIFT: the one before");
    b.strike(5);
    b.release(5);
    let mut all: Vec<usize> = (0..16).map(|p| b.ui().punch_effect(p)).collect();
    all.sort();
    assert_eq!(all, (0..16).collect::<Vec<_>>(), "all sixteen are still there");
    b.button_down(Button::Shift);
    b.press(Button::Perform);
    b.button_up(Button::Shift);
    assert!(!b.ui().punch_choose, "SHIFT + PERFORM again: back to playing");
    b.strike(5);
    assert!(b.ui().punch.is_some(), "now a pad sounds its effect");
    b.release(5);
    b.press(Button::Perform);
    assert_eq!(b.ui().mode, octachrome_ui::Mode::Step);
}

// F-S39: `mod` (button 8) pressed again while the page is open shows the second LFO of the track, and the first again after that; the knobs
// then set that one; SHIFT + the rate knob (and the rate knob once it is on) sets a length that follows the tempo instead of hertz.
#[test]
fn f_s39_the_second_lfo_and_the_tempo_sync() {
    let mut b = Bench::empty();
    b.press(Button::Screen(8));
    assert_eq!((b.ui().right_page, b.ui().lfo_two), (3, false));
    b.press(Button::Screen(8));
    assert!(b.ui().lfo_two, "again: the second");
    b.knob(7, 200); // what it moves
    b.tick();
    assert!(b.project().tracks[0].lfo2.target > 0 && b.project().tracks[0].lfo.target == 0, "the second was set, not the first");
    b.button_down(Button::Shift);
    b.knob(5, 200); // the rate, with SHIFT: a length that follows the tempo
    b.button_up(Button::Shift);
    b.tick();
    assert!(b.project().tracks[0].lfo2.sync > 0, "synced to the tempo");
    b.press(Button::Screen(8));
    assert!(!b.ui().lfo_two, "and the first again");
    assert_eq!(b.project().tracks[0].lfo.sync, 0);
}
