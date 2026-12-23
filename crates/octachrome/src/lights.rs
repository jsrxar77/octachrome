//! The light of every button, in one table (docs/design.md §2.6).
//!
//! A button that does nothing in the current context is dark. One that does something is a very
//! faint white. One that is pressed, held, or that has the focus (the mode that is active, the page
//! that is open) is a strong white. The buttons whose LED has a colour (the groups, PLAY) keep it,
//! with the same three states.

use octachrome_hw::Button;
use octachrome_ui::{screen_buttons, Main, Mode, StripMode, UiState};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Light {
    /// Nothing to do here.
    Off,
    /// Something to do here: a very faint white.
    Dim,
    /// Pressed, held, or focused: a strong white.
    Full,
}

/// What the lights depend on besides the screen state.
pub struct Context<'a> {
    pub playing: bool,
    pub shift: bool,
    pub mute: bool,
    pub erase: bool,
    /// SOLO is held, or a track is soloed (it is a toggle: strong while on).
    pub solo: bool,
    /// Buttons physically down right now.
    pub down: &'a HashSet<Button>,
}

/// The pages PAGE ◀ ▶ goes through in the place the unit is in: the right-screen pages that exist (the shape page only where the
/// instrument has a second one), the four pages of settings, the five of the mixer, or the two banks of PLUG-IN. Empty where there are none.
pub fn pages(ui: &UiState) -> Vec<usize> {
    match ui.main {
        Main::Instrument => (0..4).filter(|&p| p != 1 || ui.has_second).collect(),
        Main::Settings => (0..4).collect(),
        Main::Mixer => (0..5).collect(),
        Main::Plugin => (0..2).collect(),
        _ => vec![],
    }
}

/// The page the unit shows now (a value of [`pages`]).
pub fn page_now(ui: &UiState) -> usize {
    match ui.main {
        Main::Instrument => octachrome_ui::right_page(ui),
        Main::Settings => ui.settings.page as usize,
        Main::Mixer => ui.mixer.page as usize,
        Main::Plugin => ui.plug_bank,
        _ => 0,
    }
}

/// Which of the places MACRO goes to the unit is in: 0 the Brain, 1 the sends of the mixer, 2 the inputs and outputs of the settings.
pub fn macro_at(ui: &UiState) -> Option<u8> {
    match ui.main {
        Main::Instrument if ui.mode == Mode::Brain => Some(0),
        Main::Mixer if ui.mixer.page >= 3 => Some(1),
        Main::Settings if ui.settings.page == 1 => Some(2),
        _ => None,
    }
}

/// Every button that can have a function. Buttons not listed here have none yet, and stay dark.
pub fn all() -> Vec<Button> {
    use Button::*;
    let mut v = vec![
        Shift, Rec, Tap, Tempo, Swing, Volume, FixedVel, Step, Chords, Perform, PadMode, Keyboard, NoteRepeat, ChannelMidi, Settings, File, PlugIn, Mixer, Browser, Sampling, Pattern, Scene, Arranger, Mute, Solo, Erase, Events, Duplicate, Variation, Follow, Auto, Lock, Macro, Pitch, Mod, Notes, ArrowLeft, ArrowRight, Play, Stop, Restart, Select, JogLeft,
        JogRight, JogUp, JogDown,
    ];
    v.extend((1..=8).map(Screen));
    v
}

/// The light of `b` now. (Groups A–H are lit by track, with their own rule, in `Controller::leds`.)
pub fn light(ui: &UiState, c: &Context, b: Button) -> Light {
    use Button::*;
    let composing = ui.main == Main::Instrument;
    let nav = !octachrome_ui::nav_items(ui).is_empty();
    let state = |on: bool| if on { Light::Full } else { Light::Dim };
    let l = match b {
        Shift => state(c.shift),
        Play => state(c.playing),
        // STOP has the focus while stopped, PLAY while playing
        Stop => state(!c.playing),
        Restart => state(ui.section_held),
        // REC arms the recording: strong while armed, and only while composing
        Tap => if composing { state(ui.metronome) } else if ui.main == Main::Sampling { state(ui.smp.count_in) } else { Light::Off },
        Tempo | Swing | Volume => if composing { Light::Dim } else { Light::Off },
        FixedVel => if composing { state(ui.fixed_vel) } else { Light::Off },
        Rec => if composing { state(ui.rec || ui.rec_count > 0) } else if ui.main == Main::Sampling { state(ui.smp.recording || ui.smp.armed || ui.smp.counting > 0) } else { Light::Off },
        // Going back to composing, or into settings
        ChannelMidi => state(composing),
        Settings => state(ui.main == Main::Settings),
        Mixer => state(ui.main == Main::Mixer),
        File => state(ui.main == Main::File),
        PlugIn => state(ui.main == Main::Plugin),
        Pattern => state(ui.main == Main::Pattern),
        Scene => state(ui.main == Main::Scene),
        Arranger => state(ui.main == Main::Arranger),
        Sampling => state(ui.main == Main::Sampling),
        Browser => state(ui.main == Main::Browser),
        // The pad-mode buttons all work from settings too (they go back to composing).
        Step => state(composing && ui.mode == Mode::Step),
        Chords => state(composing && ui.mode == Mode::Brain),
        Perform => state(composing && ui.mode == Mode::Punch),
        NoteRepeat => if composing { state(ui.repeat) } else { Light::Off },
        PadMode => state(composing && ui.mode == Mode::Pads),
        Keyboard => state(composing && ui.mode == Mode::Keys),
        // Only while composing: nothing happens in settings
        Mute => if composing { state(c.mute) } else { Light::Off },
        // (in PLUG-IN only the installed ones can be taken away)
        Erase if ui.main == Main::Plugin => if ui.plug_bank == 1 && ui.plugs.iter().any(|p| p.1) { state(c.erase) } else { Light::Off },
        Erase if matches!(ui.main, Main::File | Main::Browser | Main::Pattern | Main::Scene | Main::Arranger) => state(c.erase),
        Erase => if composing { state(c.erase || ui.replace) } else { Light::Off },
        Solo => if composing { state(c.solo) } else { Light::Off },
        // EVENTS opens the components of the last step touched: strong while they are open
        // DUPLICATE copies steps, tracks and patterns, where there are some
        // PAGE ◀ ▶ are lit where there is a page that way
        ArrowLeft => if pages(ui).iter().any(|&p| p < page_now(ui)) { Light::Dim } else { Light::Off },
        ArrowRight => if pages(ui).iter().any(|&p| p > page_now(ui)) { Light::Dim } else { Light::Off },
        // MACRO has a place to go from everywhere; it is strong while it is in one of its places
        Macro => state(macro_at(ui).is_some()),
        Pitch => state(ui.strip_mode == StripMode::Pitch),
        Mod => state(ui.strip_mode == StripMode::Mod),
        Notes => state(ui.strip_mode == StripMode::Notes),
        Lock => if ui.main == Main::Instrument { state(ui.locked) } else { Light::Off },
        Auto => if ui.main == Main::Instrument { state(ui.auto) } else { Light::Off },
        Follow => if matches!(ui.main, Main::Instrument | Main::Pattern) { state(ui.follow) } else { Light::Off },
        Variation => if ui.main == Main::Instrument { Light::Dim } else { Light::Off },
        Duplicate => if composing || ui.main == Main::Pattern { Light::Dim } else { Light::Off },
        Events => if ui.main == Main::Instrument { state(ui.inspect_step.is_some()) } else { Light::Off },
        // The 4D encoder's sides: the theme in settings, the octave on the keyboard
        // (the same contexts as `Controller::button`: the octave on the keyboard, the theme in settings,
        // the cursor of a name, and whatever the 4D can move through on the pads)
        JogLeft | JogRight => {
            if ui.main == Main::Settings || ui.main == Main::Name || (composing && ui.mode == Mode::Keys && ui.lane.is_none()) || nav {
                Light::Dim
            } else {
                Light::Off
            }
        }
        JogUp | JogDown => if nav { Light::Dim } else { Light::Off },
        // (the push of the 4D has no LED on the MK3)
        // SELECT held: while composing a pad or a group is chosen without sounding; where there are things to name, a pad names it
        Select => if composing || matches!(ui.main, Main::File | Main::Browser | Main::Sampling) { Light::Dim } else { Light::Off },
        Screen(n) => match screen_buttons(ui).get(n as usize - 1).copied().flatten() {
            None => Light::Off,
            Some((_, true)) => Light::Full,
            Some((_, false)) => Light::Dim,
        },
        _ => Light::Off,
    };
    // Whatever is physically held has the focus, if it has a function at all.
    if l != Light::Off && c.down.contains(&b) {
        Light::Full
    } else {
        l
    }
}
