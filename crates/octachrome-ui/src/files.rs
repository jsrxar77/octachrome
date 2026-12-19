//! FILE: the main mode that takes both screens (design.md §4). The left shows the sixteen project
//! slots as the pads are (the factory projects in the top two rows, the player's in the bottom
//! two); the right says what the pads do and what just happened.

use crate::theme::HEADER_CY;
use octachrome_engine::EngineStatus;
use octachrome_gfx::{
    paint::{fill_circle, fill_convex, fill_round_rect, stroke_round_rect},
    text_v, theme, Align, FontSize, FrameBuffer480x272, VAlign,
};
use std::sync::atomic::Ordering::Relaxed;

use crate::nav::{CELL_H, CELL_W, GAP};

pub(crate) fn bar(fb: &mut FrameBuffer480x272, title: &str) {
    let t = theme();
    fill_circle(fb, 16.0, 15.0, 6.0, t.fg);
    bar_text(fb, title, 30)
}

/// The same, with the icon of an instrument in the colour of its track in place of the dot.
fn bar_of(fb: &mut FrameBuffer480x272, title: &str, inst: &str, track: usize) {
    crate::icons::draw(fb, inst, 18.0, 15.0, 20.0, crate::theme::track_color(track));
    bar_text(fb, title, 36)
}

fn bar_text(fb: &mut FrameBuffer480x272, title: &str, x: i32) {
    let t = theme();
    text_v(fb, title, x, 15, FontSize::Large, t.fg, Align::Left, VAlign::Middle);
}

/// The projects that come with it (the first places of FILE; `octachrome::factory::COUNT` says the same, and a test checks it).
pub const FACTORY_PROJECTS: usize = 10;

pub fn draw_left(fb: &mut FrameBuffer480x272, ui: &crate::UiState, st: &EngineStatus) {
    pick_left_rows(fb, ui, st, if ui.shift { "save" } else { "open" }, &ui.files, ui.file_last, FACTORY_PROJECTS);
}

/// A grid of sixteen choices as the pads are (reading order), the top two rows the factory ones: used by
/// FILE (projects) and PLUG-IN (instruments). A cell is `(name, available)`; the one in `last` is outlined.
pub fn pick_left(fb: &mut FrameBuffer480x272, ui: &crate::UiState, st: &EngineStatus, title: &str, cells: &[(String, bool)], last: Option<usize>) {
    pick_left_rows(fb, ui, st, title, cells, last, 8)
}

/// PLUG-IN: the sixteen instruments, each with its icon and its name. All of them come with the machine.
pub fn instruments_left(fb: &mut FrameBuffer480x272, ui: &crate::UiState, st: &EngineStatus) {
    grid(fb, ui, st, if ui.plug_bank == 0 { "instruments" } else { "installed" }, &ui.plugs, ui.plug_current, 16, true);
}

/// The right screen of PLUG-IN: what a pad does in the bank that is open, and the two banks as two dots.
pub fn instruments_right(fb: &mut FrameBuffer480x272, ui: &crate::UiState) {
    let t = theme();
    let tap = ("tap a pad", "puts that instrument on the selected track");
    match ui.plug_bank {
        0 => pick_right(fb, "plug-in", &[tap, ("page >", "the ones you installed")], &ui.plug_note),
        _ => pick_right(fb, "plug-in", &[tap, ("erase + tap twice", "takes one of them away"), ("page <", "the ones that come with it")], &ui.plug_note),
    }
    for i in 0..2 {
        fill_circle(fb, 444.0 + i as f32 * 12.0, 15.0, 3.0, if i == ui.plug_bank { t.fg } else { t.faint });
    }
}

/// BROWSER: the presets of the selected track's instrument, under its icon.
pub fn presets_left(fb: &mut FrameBuffer480x272, ui: &crate::UiState, st: &EngineStatus) {
    grid(fb, ui, st, if ui.shift { "save preset" } else { "presets" }, &ui.browse, ui.browse_last, 8, false);
    if crate::icons::has(&ui.browse_inst) {
        fb.fill_rect(0, 0, 300, 30, theme().bg);
        bar_of(fb, if ui.shift { "save preset" } else { "presets" }, &ui.browse_inst, ui.track);
    }
}

/// The same, with the first two rows told apart from the rest (what comes with the machine) or not.
pub fn pick_left_rows(fb: &mut FrameBuffer480x272, ui: &crate::UiState, st: &EngineStatus, title: &str, cells: &[(String, bool)], last: Option<usize>, factory_rows: usize) {
    grid(fb, ui, st, title, cells, last, factory_rows, false)
}

#[allow(clippy::too_many_arguments)]
fn grid(fb: &mut FrameBuffer480x272, ui: &crate::UiState, st: &EngineStatus, title: &str, cells: &[(String, bool)], last: Option<usize>, factory_rows: usize, icons: bool) {
    let t = theme();
    fb.clear(t.bg);
    bar(fb, title);
    // transport stays visible: PLAY keeps working
    if st.playing.load(Relaxed) {
        fill_convex(fb, &[(460.0, 8.0), (470.0, 14.0), (460.0, 20.0)], t.fg);
    } else {
        fill_round_rect(fb, 460.0, 9.0, 10.0, 10.0, 1.5, t.dim);
    }
    let _ = HEADER_CY;
    for i in 0..16usize {
        let (col, row) = ((i % 4) as f32, (i / 4) as f32);
        let (x, y) = (12.0 + col * (CELL_W + GAP), 44.0 + row * (CELL_H + GAP));
        let (name, has) = cells.get(i).cloned().unwrap_or_default();
        let factory = i < factory_rows;
        let last = last == Some(i);
        if has {
            fill_round_rect(fb, x, y, CELL_W, CELL_H, 8.0, if factory { t.panel } else { t.faint });
        }
        let col = if last { t.fg } else if has { t.dim } else { t.faint };
        stroke_round_rect(fb, x, y, CELL_W, CELL_H, 8.0, if last { 2.0 } else { 1.0 }, col);
        let marked = ui.confirm == Some(i);
        // the place ERASE has marked is red, with the ink that reads on red
        let (label, ink) = if marked {
            let (fill, ink) = octachrome_gfx::readable(t.rec);
            fill_round_rect(fb, x, y, CELL_W, CELL_H, 8.0, fill);
            ("erase?".to_string(), ink)
        } else {
            (if name.is_empty() { "empty".to_string() } else { name }, if has { t.fg } else { t.dim })
        };
        // a label of two lines (the first one in the ink, the second small and dim)
        match label.split_once('\n') {
            Some((a, b)) => {
                text_v(fb, a, (x + CELL_W / 2.0) as i32, (y + 14.0) as i32, FontSize::Medium, ink, Align::Center, VAlign::Middle);
                text_v(fb, b, (x + CELL_W / 2.0) as i32, (y + 30.0) as i32, FontSize::Small, if marked { ink } else { t.dim }, Align::Center, VAlign::Middle);
            }
            None if icons && has && !marked => {
                crate::icons::draw(fb, &label, x + 20.0, y + CELL_H / 2.0, 22.0, ink);
                text_v(fb, &crate::icons::label(&label), (x + 37.0) as i32, (y + CELL_H / 2.0) as i32, FontSize::Medium, ink, Align::Left, VAlign::Middle);
            }
            None => {
                text_v(fb, &label, (x + CELL_W / 2.0) as i32, (y + CELL_H / 2.0) as i32, FontSize::Medium, ink, Align::Center, VAlign::Middle);
            }
        }
    }
    if let Some(it) = crate::nav::focused(ui).filter(|it| it.screen == 0) {
        crate::nav::draw_ring(fb, &it, ui);
    }
}

pub fn draw_right(fb: &mut FrameBuffer480x272, ui: &crate::UiState) {
    pick_right(fb, "projects", &[("tap a pad", "opens it"), ("shift + tap", "saves into your slots"), ("erase + tap twice", "erases one of yours")], &ui.file_note);
}

/// The right screen of BROWSER: the instrument whose presets they are, with its icon.
pub fn presets_right(fb: &mut FrameBuffer480x272, ui: &crate::UiState) {
    let inst = &ui.browse_inst;
    pick_right(fb, &format!("browser · {}", crate::icons::label(inst)), &[("tap a pad", "loads that preset"), ("shift + tap", "saves the knobs into your presets"), ("erase + tap twice", "erases one of yours")], &ui.browse_note);
    if crate::icons::has(inst) {
        fb.fill_rect(0, 0, 480, 30, theme().bg);
        bar_of(fb, &format!("browser · {}", crate::icons::label(inst)), inst, ui.track);
    }
}

/// The right screen of a picker: its title, what the pads do, and what just happened.
pub fn pick_right(fb: &mut FrameBuffer480x272, title: &str, lines: &[(&str, &str)], note: &str) {
    let t = theme();
    fb.clear(t.bg);
    bar(fb, title);
    for (i, (a, b)) in lines.iter().enumerate() {
        let y = 76 + i as i32 * 50;
        text_v(fb, a, 30, y, FontSize::Large, t.fg, Align::Left, VAlign::Middle);
        text_v(fb, b, 30, y + 24, FontSize::Medium, t.dim, Align::Left, VAlign::Middle);
    }
    if !note.is_empty() {
        text_v(fb, note, 30, 236, FontSize::Large, t.fg, Align::Left, VAlign::Middle);
    }
}
