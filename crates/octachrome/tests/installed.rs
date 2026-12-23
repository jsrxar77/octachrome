//! The second bank of PLUG-IN: instruments written as texts that the player copies into a folder (docs/instruments.md §3).
use octachrome::bench::Bench;
use octachrome_cartridges::patch;
use octachrome_hw::{Button, leds::button_slot};
use octachrome_ui::Main;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

/// What is installed is one list for the whole process.
fn serial() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

fn pad_of(slot: usize) -> u8 {
    (0..16u8).find(|&p| octachrome::Controller::pad_to_step(p) as usize == slot).unwrap()
}

fn light(b: &Bench, k: Button) -> u8 {
    b.leds().slots[button_slot(k).unwrap()]
}

fn folder(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("octachrome-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    patch::make_folder(&d).unwrap();
    d
}

fn bench(dir: &std::path::Path) -> Bench {
    let mut b = Bench::empty();
    b.set_instruments_dir(dir.to_path_buf());
    b.press(Button::Group(2));
    b.press(Button::PlugIn);
    b
}

// F-I15: PAGE ▶ in PLUG-IN opens the bank of the installed instruments and PAGE ◀ goes back; a pad puts one on the track, where it plays,
// has two pages and its presets in BROWSER; PLUG-IN opens again on that bank; a program change of 16 or more chooses from it.
#[test]
fn f_i15_the_second_bank_has_the_installed_ones() {
    let _one = serial();
    let d = folder("bank");
    let mut b = bench(&d);
    assert_eq!((b.ui().plug_bank, b.ui().plugs[0].0.as_str()), (0, "drums"));
    assert!(light(&b, Button::ArrowRight) > 0 && light(&b, Button::ArrowLeft) == 0 && light(&b, Button::Erase) == 0);
    b.press(Button::ArrowRight);
    assert_eq!(b.ui().plug_bank, 1);
    assert!(light(&b, Button::ArrowRight) == 0 && light(&b, Button::ArrowLeft) > 0 && light(&b, Button::Erase) > 0);
    let names: Vec<&str> = b.ui().plugs.iter().filter(|p| p.1).map(|p| p.0.as_str()).collect();
    assert_eq!(names, ["comet", "glass", "reese"]);
    assert!(["comet", "glass", "reese"].iter().all(|n| octachrome_ui::icons::has(n)), "each has its icon");
    b.tap(pad_of(9));
    assert!(b.ui().main == Main::Plugin && b.ui().plug_note.starts_with("empty"), "{}", b.ui().plug_note);
    b.press(Button::ArrowLeft);
    assert_eq!((b.ui().plug_bank, b.ui().plugs[0].0.as_str()), (0, "drums"));
    b.press(Button::ArrowRight);
    b.tap(pad_of(1));
    assert_eq!((b.ui().main, b.instrument(2).as_deref()), (Main::Instrument, Some("glass")));
    assert!(b.ui().has_second);
    b.tap(0);
    b.press(Button::Play);
    b.run_ms(2500);
    let to = b.now_ms();
    assert!(b.rms_db(to - 2500, to) > -45.0, "it is heard: {} dB", b.rms_db(to - 2500, to));
    b.press(Button::Browser);
    assert_eq!((b.ui().browse_inst.as_str(), b.ui().browse[0].0.as_str(), b.ui().browse[7].0.as_str()), ("glass", "crystal", "dream"));
    b.press(Button::PlugIn);
    assert_eq!((b.ui().plug_bank, b.ui().plug_current), (1, Some(1)), "PLUG-IN opens where the instrument is");
    b.midi_in(&[0xC0, 18]);
    assert_eq!(b.instrument(2).as_deref(), Some("reese"));
    std::fs::remove_dir_all(&d).unwrap();
}

// F-I16: a file copied into the folder while the bank is open appears by itself, one that is wrong is told with its line, and ERASE and two
// touches of a pad take one away (the first marks it; the factory ones cannot be taken).
#[test]
fn f_i16_copying_a_file_installs_it_and_erase_takes_it_away() {
    let _one = serial();
    let d = folder("copy");
    let mut b = bench(&d);
    b.button_down(Button::Erase);
    b.tap(pad_of(0));
    b.button_up(Button::Erase);
    assert!(b.ui().main == Main::Plugin && b.ui().plug_note.contains("stay"), "{}", b.ui().plug_note);
    b.press(Button::ArrowRight);
    std::fs::write(d.join("zither.txt"), "name zither\nknob a percent 0\nknob b percent 0\nknob c percent 0\nknob d percent 0\nosc saw\n").unwrap();
    b.run_ms(2000);
    assert_eq!(b.ui().plugs[3], ("zither".into(), true), "{:?}", b.ui().plugs);
    assert_eq!(b.ui().plug_note, "a new instrument is here");
    b.tap(pad_of(3));
    assert!(b.instrument(2).as_deref() == Some("zither") && !b.ui().has_second, "four knobs are one page");
    b.press(Button::PlugIn);
    std::fs::write(d.join("broken.txt"), "name broken\nosc drum\n").unwrap();
    b.run_ms(2000);
    assert!(b.ui().plug_note.starts_with("broken.txt, line 2:"), "{}", b.ui().plug_note);
    b.button_down(Button::Erase);
    b.tap(pad_of(0));
    assert!(b.ui().confirm == Some(0) && d.join("comet.txt").exists(), "the first touch only marks it");
    b.tap(pad_of(0));
    b.button_up(Button::Erase);
    assert!(!d.join("comet.txt").exists());
    assert_eq!((b.ui().plug_note.as_str(), b.ui().plugs[0].0.as_str()), ("erased comet", "glass"));
    std::fs::remove_dir_all(&d).unwrap();
}

// F-I17: a project keeps its installed instrument and the knobs. Where it is not installed the project opens with that track silent and its
// name on it, saving loses nothing, and once the file is there the pad (or the project again) brings the sound.
#[test]
fn f_i17_a_project_with_an_instrument_that_is_not_here_opens() {
    let _one = serial();
    let (d, e, p) = (folder("has"), folder("lacks"), folder("projects"));
    std::fs::remove_file(e.join("reese.txt")).unwrap();
    let mut b = bench(&d);
    b.set_projects_dir(p.clone());
    b.press(Button::ArrowRight);
    b.tap(pad_of(2));
    b.knob(4, 300);
    b.tap(0);
    b.press(Button::File);
    b.button_down(Button::Shift);
    b.tap(pad_of(15));
    b.button_up(Button::Shift);
    let saved = std::fs::read(p.join("user-6.ocp")).unwrap();
    let mut b = bench(&e);
    b.set_projects_dir(p.clone());
    b.press(Button::File);
    b.tap(pad_of(15));
    assert_eq!(b.instrument(2).as_deref(), Some("reese"), "it says which one is missing");
    b.press(Button::Play);
    b.run_ms(2500);
    let to = b.now_ms();
    assert!(b.rms_db(to - 2500, to) < -90.0, "and is silent");
    b.press(Button::File);
    b.button_down(Button::Shift);
    b.tap(pad_of(15));
    b.button_up(Button::Shift);
    let again = std::fs::read(p.join("user-6.ocp")).unwrap();
    assert_eq!(saved.len(), again.len());
    assert!(again.ends_with(&saved[saved.len() - 60..]), "the name and the knobs are kept");
    b.press(Button::PlugIn);
    std::fs::copy(d.join("reese.txt"), e.join("reese.txt")).unwrap();
    b.press(Button::ArrowRight);
    b.press(Button::ArrowLeft);
    b.press(Button::ArrowRight);
    b.tap(pad_of(2));
    b.run_ms(3000);
    let to = b.now_ms();
    assert!(b.rms_db(to - 2500, to) > -50.0, "now it sounds: {}", b.rms_db(to - 2500, to));
    for x in [d, e, p] {
        std::fs::remove_dir_all(&x).unwrap();
    }
}
