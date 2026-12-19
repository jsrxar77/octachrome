//! PLUG-IN: choosing the instrument of a track (docs/features.md §I).
use octachrome::bench::Bench;
use octachrome_hw::Button;
use octachrome_ui::Main;

fn pad_of(slot: usize) -> u8 {
    (0..16u8).find(|&p| octachrome::Controller::pad_to_step(p) as usize == slot).unwrap()
}

/// The name of the instrument on a track.
fn name_of(b: &Bench, track: usize) -> Option<String> {
    b.instrument(track)
}

// F-I01: PLUG-IN shows the sixteen places on both screens (the factory instruments from the most guttural to the most refined,
// then the eight that came after), the selected track's instrument is marked, and a pad puts that instrument on the track.
#[test]
fn f_i01_a_pad_puts_the_instrument_on_the_track() {
    let mut b = Bench::demo();
    b.press(Button::Group(3)); // the resonator's track
    b.press(Button::PlugIn);
    assert_eq!(b.ui().main, Main::Plugin);
    assert_eq!(b.ui().plugs.len(), 16);
    assert_eq!(b.ui().plug_current, Some(3), "the resonator is the fourth factory instrument");
    let n = octachrome::controller::FACTORY_INSTRUMENTS.len();
    assert_eq!(b.ui().plugs[8], ("pad".to_string(), true), "the first place of the player's row comes with the pad in it");
    assert!(b.ui().plugs[8..n].iter().all(|p| p.1 && !p.0.is_empty()), "the instruments that come after the eight are built");
    assert_eq!(n, 16, "every pad has an instrument");
    b.tap(pad_of(0)); // drums
    assert_eq!(b.ui().main, Main::Instrument, "choosing goes back to composing");
    assert_eq!(name_of(&b, 3).as_deref(), Some("drums"));
    assert_eq!(b.ui().right_page, 0);
    // and back to a melodic one
    b.press(Button::PlugIn);
    b.tap(pad_of(6)); // macro
    assert_eq!(name_of(&b, 3).as_deref(), Some("macro"));
    b.press(Button::PlugIn);
    b.press(Button::PlugIn);
    assert_eq!(b.ui().main, Main::Instrument, "PLUG-IN again leaves");
}

// F-I02: the sixteen places have sixteen different instruments, up to the last pad.
#[test]
fn f_i02_the_sixteen_places_are_full() {
    let mut b = Bench::demo();
    b.press(Button::Group(3));
    b.press(Button::PlugIn);
    assert!(b.ui().plugs.iter().all(|p| p.1 && !p.0.is_empty()), "all of them are built");
    let names: std::collections::HashSet<_> = b.ui().plugs.iter().map(|p| p.0.clone()).collect();
    assert_eq!(names.len(), 16);
    b.tap(pad_of(15));
    assert_eq!(b.ui().main, Main::Instrument);
    assert_eq!(name_of(&b, 3).as_deref(), Some("bow"));
}

// F-I03: the MIDI out is one bridge that owns the MIDI queue: choosing it moves it from the track that has it.
#[test]
fn f_i03_the_midi_out_moves() {
    let mut b = Bench::demo();
    assert_eq!(name_of(&b, 7).as_deref(), Some("MidiOutBridge"), "the MIDI out is the last track");
    b.press(Button::Group(5)); // an empty track
    b.press(Button::PlugIn);
    b.tap(pad_of(7)); // midi out, the last of the eight
    assert_eq!(name_of(&b, 5).as_deref(), Some("MidiOutBridge"), "it is here now");
    assert_eq!(name_of(&b, 7), None, "and no longer where it was");
}

// F-I18: the MIDI out is never lost: another instrument on its track, or a piece that does not use it, leaves it waiting, and the pad of
// PLUG-IN (or a project that has it) brings it back.
#[test]
fn f_i18_the_midi_out_comes_back() {
    let mut b = Bench::demo();
    b.press(Button::Group(7));
    b.press(Button::PlugIn);
    b.tap(pad_of(8)); // the pad, over the MIDI out
    assert_eq!(name_of(&b, 7).as_deref(), Some("pad"));
    b.press(Button::File);
    b.tap(pad_of(9)); // horizon, which does not have it
    assert!((0..8).all(|t| name_of(&b, t).as_deref() != Some("MidiOutBridge")));
    b.press(Button::Group(3));
    b.press(Button::PlugIn);
    b.tap(pad_of(7));
    assert_eq!(name_of(&b, 3).as_deref(), Some("MidiOutBridge"), "{}", b.ui().plug_note);
    b.press(Button::File);
    b.tap(pad_of(12)); // a new empty project
    assert_eq!(name_of(&b, 7).as_deref(), Some("MidiOutBridge"), "in its place");
    assert_eq!(name_of(&b, 3).as_deref(), Some("resonator"));
}

// F-I04: leaving the drums turns a kit track's lanes back into notes, so nothing is lost.
#[test]
fn f_i04_leaving_the_drums_keeps_the_pattern() {
    let mut b = Bench::demo();
    assert!(b.project().tracks[0].kit);
    b.press(Button::Group(0));
    b.press(Button::PlugIn);
    b.tap(pad_of(2)); // FmBass on the drum track
    let t = b.project().tracks[0];
    assert!(!t.kit);
    assert!(t.steps[4].active && t.steps[4].lanes == 0 && t.steps[4].note == 61, "the snare step is now a note: {:?}", t.steps[4]);
}

// F-I05: the sampler can be chosen like any instrument, plays one of its eight sounds from a step, and its two pages are
// `sample, start, length, tune` and `attack, release, loop, level`; the right screen draws its wave.
#[test]
fn f_i05_the_sampler_plays_from_a_step() {
    let mut b = Bench::empty();
    b.press(Button::Group(5));
    b.press(Button::PlugIn);
    b.tap(pad_of(4)); // the sampler
    assert_eq!(name_of(&b, 5).as_deref(), Some("sampler"));
    assert_eq!(b.ui().main, Main::Instrument);
    b.run_ms(100);
    b.capture("f-i05-sampler");
    // turn knob 5 to another sound: it is auditioned, and the step plays it
    b.knob(4, 100);
    b.tap(0);
    let before = b.status().note_count[5].load(std::sync::atomic::Ordering::Relaxed);
    b.press(Button::Play);
    b.run_ms(1500);
    assert!(b.status().note_count[5].load(std::sync::atomic::Ordering::Relaxed) > before);
    assert!(b.rms_db(0, 1500) > -50.0, "the sound is heard: {} dB", b.rms_db(0, 1500));
    assert!(b.ui().has_second, "it has a second page");
}

// F-I06: the granular can be chosen like any instrument, plays a cloud from a step, has the two pages `sample, position, size, density`
// and `tune, texture, spread, level`, draws its sound and the grains, has eight presets in BROWSER, and what SAMPLING records can be its
// sound: it is heard in the cloud as soon as it is saved.
#[test]
fn f_i06_the_granular_plays_a_cloud_from_a_step() {
    let mut b = Bench::empty();
    b.press(Button::Group(5));
    b.press(Button::PlugIn);
    b.tap(pad_of(5)); // the granular
    assert_eq!(name_of(&b, 5).as_deref(), Some("granular"));
    assert_eq!(b.ui().main, Main::Instrument);
    assert!(b.ui().has_second, "it has a second page");
    b.run_ms(100);
    b.capture("f-i06-granular");
    b.tap(12); // the first step
    let before = b.status().note_count[5].load(std::sync::atomic::Ordering::Relaxed);
    b.press(Button::Play);
    b.run_ms(1500);
    assert!(b.status().note_count[5].load(std::sync::atomic::Ordering::Relaxed) > before);
    assert!(b.rms_db(0, 1500) > -50.0, "the cloud is heard: {} dB", b.rms_db(0, 1500));
    // BROWSER: eight presets that come with it
    b.press(Button::Stop);
    b.press(Button::Browser);
    assert_eq!(b.ui().browse_inst, "granular");
    assert!(b.ui().browse[..8].iter().all(|c| c.1), "eight presets");
    b.tap(pad_of(3));
    assert!(b.ui().browse_note.starts_with("loaded"), "{}", b.ui().browse_note);
}

// F-I07: the standard tracks hold the eight instruments in the order of PLUG-IN, from the most guttural to the most refined, with the MIDI out
// last: A drums, B KickSyn, C FmBass, D resonator, E sampler, F granular, G macro, H MIDI out. The unit starts so, and so does a new empty
// project; the pieces that come with it keep the first four and have what they need on the others (`factory::layout`).
#[test]
fn f_i07_the_standard_tracks_hold_the_eight_instruments_in_order() {
    let order = ["drums", "KickSyn", "FmBass", "resonator", "sampler", "granular", "macro", "MidiOutBridge"];
    let check = |b: &Bench, what: &str| {
        for (t, name) in order.iter().enumerate() {
            assert_eq!(b.instrument(t).as_deref(), Some(*name), "{what}: track {t}");
        }
    };
    check(&Bench::demo(), "the demo rig");
    check(&Bench::empty(), "the empty rig");
    let start = Bench::new(octachrome::demo::start_rig());
    check(&start, "the unit as it starts");
    assert!(start.project().tracks.iter().all(|t| t.is_empty()), "and it starts with nothing in the steps");
    let mut b = Bench::demo();
    for slot in 0..8 {
        b.press(Button::File);
        b.tap(pad_of(slot));
        b.run_ms(50);
        let layout = octachrome::factory::layout(slot);
        assert_eq!(layout[..4], order[..4], "factory project {slot}");
        for (t, name) in layout.iter().enumerate() {
            assert_eq!(b.instrument(t).as_deref(), Some(*name), "factory project {slot}: track {t}");
        }
    }
    b.press(Button::File);
    b.tap(pad_of(10)); // an empty place of the player's: a new empty project
    b.run_ms(50);
    check(&b, "a new empty project");
}

// F-I08: the pad comes in the ninth place of PLUG-IN: a pad puts it on the track, it plays from a step, and it has eight presets in BROWSER.
#[test]
fn f_i08_the_pad_is_the_ninth_place_and_plays_from_a_step() {
    let mut b = Bench::empty();
    b.press(Button::Group(5));
    b.press(Button::PlugIn);
    b.tap(pad_of(8));
    assert_eq!(b.ui().main, Main::Instrument);
    assert_eq!(name_of(&b, 5).as_deref(), Some("pad"));
    b.press(Button::PlugIn);
    assert_eq!(b.ui().plug_current, Some(8), "it is the marked one when PLUG-IN opens again");
    b.press(Button::PlugIn);
    b.run_ms(600);
    b.capture("f-i08-pad");
    assert!(b.ui().has_second, "it has a second page");
    assert_eq!(octachrome_cartridges::presets::factory("pad").len(), 8, "eight presets in BROWSER");
    b.tap(0);
    let before = b.status().note_count[5].load(std::sync::atomic::Ordering::Relaxed);
    b.press(Button::Play);
    b.run_ms(2500);
    assert!(b.status().note_count[5].load(std::sync::atomic::Ordering::Relaxed) > before);
    let to = b.now_ms();
    assert!(b.rms_db(to - 2500, to) > -50.0, "the sound is heard: {} dB", b.rms_db(to - 2500, to));
}

// F-I09: the instruments that come after the eight (pad, acid, ...) are chosen from PLUG-IN, play from a step, have two pages and
// eight presets in BROWSER. Each is tried on an empty track.
#[test]
fn f_i09_the_extra_instruments_are_chosen_and_play() {
    let n = octachrome::controller::FACTORY_INSTRUMENTS.len();
    for slot in 9..n {
        let want = octachrome::controller::FACTORY_INSTRUMENTS[slot].1;
        let mut b = Bench::empty();
        b.press(Button::Group(5));
        b.press(Button::PlugIn);
        b.tap(pad_of(slot));
        assert_eq!(name_of(&b, 5).as_deref(), Some(want), "place {} puts {want} on the track", slot + 1);
        assert!(b.ui().has_second, "{want} has a second page");
        assert_eq!(octachrome_cartridges::presets::factory(want).len(), 8, "{want} has eight presets");
        b.tap(0);
        b.press(Button::Play);
        b.run_ms(2500);
        let to = b.now_ms();
        assert!(b.rms_db(to - 2500, to) > -60.0, "{want} is heard: {} dB", b.rms_db(to - 2500, to));
    }
}

// F-I10: played live from KEYBOARD, every instrument of the extra places sits at about the level of the older ones (-17 dB RMS), not 10 dB under or over.
#[test]
fn f_i10_the_extra_instruments_play_live_at_a_common_level() {
    for slot in 8..octachrome::controller::FACTORY_INSTRUMENTS.len() {
        let want = octachrome::controller::FACTORY_INSTRUMENTS[slot].1;
        let mut b = Bench::empty();
        b.press(Button::Group(5));
        b.press(Button::PlugIn);
        b.tap(pad_of(slot));
        b.press(Button::Keyboard);
        let t0 = b.now_ms();
        b.strike(0);
        b.run_ms(1200);
        let rms = b.rms_db(t0 + 600, b.now_ms());
        b.release(0);
        assert!((-24.0..-9.0).contains(&rms), "{want} played live: {rms} dB");
    }
}
