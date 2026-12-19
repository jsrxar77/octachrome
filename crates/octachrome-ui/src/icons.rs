//! The icons of the instruments (design.md §2.7): one small line drawing for each, taken from the picture that the instrument has on the
//! right screen, and the name that goes with it. They are read from `icons.txt`, the one text that the unit, the twin and the site share.

use octachrome_gfx::{
    paint::{arc, fill_circle, fill_round_rect, path},
    FrameBuffer480x272, Rgb565,
};
use std::sync::{OnceLock, RwLock};

const TEXT: &str = include_str!("../icons.txt");

/// The grid the icons are drawn on.
const GRID: f32 = 24.0;

#[derive(Clone, Debug, PartialEq)]
enum Part {
    Line(Vec<(f32, f32)>),
    /// Centre, radius and the two angles in radians.
    Arc(f32, f32, f32, f32, f32),
    Dot(f32, f32, f32),
    Bar(f32, f32, f32, f32),
}

/// The text itself, for the twin's copy to be compared with.
pub fn text() -> &'static str {
    TEXT
}

fn parse(part: &str) -> Option<Part> {
    let (kind, rest) = part.trim().split_once(' ')?;
    let n: Vec<f32> = rest.split([' ', ',']).filter(|s| !s.is_empty()).map(|s| s.parse().ok()).collect::<Option<_>>()?;
    Some(match (kind, n.as_slice()) {
        ("P", p) if p.len() >= 4 && p.len() % 2 == 0 => Part::Line(p.chunks(2).map(|c| (c[0], c[1])).collect()),
        ("Q", &[x0, y0, cx, cy, x1, y1]) => Part::Line(
            (0..=12)
                .map(|i| {
                    let u = i as f32 / 12.0;
                    let (a, b, c) = ((1.0 - u) * (1.0 - u), 2.0 * u * (1.0 - u), u * u);
                    (a * x0 + b * cx + c * x1, a * y0 + b * cy + c * y1)
                })
                .collect(),
        ),
        ("A", &[x, y, r, a, b]) => Part::Arc(x, y, r, a.to_radians(), b.to_radians()),
        ("O", &[x, y, r]) => Part::Arc(x, y, r, 0.0, std::f32::consts::TAU),
        ("D", &[x, y, r]) => Part::Dot(x, y, r),
        ("B", &[x, y, w, h]) => Part::Bar(x, y, w, h),
        _ => return None,
    })
}

type Icon = (String, Vec<Part>);

fn parts(text: &str) -> Vec<Part> {
    text.split(';').filter_map(parse).collect()
}

/// The icons of the installed instruments (the name and the words of each one's text).
static INSTALLED: RwLock<Vec<Icon>> = RwLock::new(Vec::new());

/// From now on these are the icons of the installed instruments. Parts that are not understood are left out.
pub fn install(list: Vec<(String, String)>) {
    *INSTALLED.write().unwrap_or_else(|e| e.into_inner()) = list.into_iter().map(|(n, t)| (n, parts(&t))).filter(|i| !i.1.is_empty()).collect();
}

fn find<R>(name: &str, f: impl FnOnce(&[Part]) -> R) -> Option<R> {
    let name = label(name);
    if let Some(i) = all().iter().find(|i| i.0 == name) {
        return Some(f(&i.1));
    }
    INSTALLED.read().unwrap_or_else(|e| e.into_inner()).iter().find(|i| i.0 == name).map(|i| f(&i.1))
}

fn all() -> &'static [Icon] {
    static ICONS: OnceLock<Vec<Icon>> = OnceLock::new();
    ICONS.get_or_init(|| {
        TEXT.lines()
            .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
            .filter_map(|l| l.split_once('|'))
            .map(|(name, text)| (name.trim().to_string(), parts(text)))
            .collect()
    })
}

/// The name an instrument is shown with, from the one the registry knows: in lower case, and the MIDI out by what it is.
pub fn label(name: &str) -> String {
    match name {
        "MidiOutBridge" => "midi out".into(),
        _ => name.to_lowercase(),
    }
}

/// Whether there is an icon for an instrument (by either of its names).
pub fn has(name: &str) -> bool {
    find(name, |_| ()).is_some()
}

/// Draw the icon of an instrument (by either of its names) in a square of `size` pixels centred at (`cx`, `cy`). An instrument with no
/// icon of its own (one that was installed) has a dot.
pub fn draw(fb: &mut FrameBuffer480x272, name: &str, cx: f32, cy: f32, size: f32, colour: Rgb565) {
    if find(name, |parts| strokes(fb, parts, cx, cy, size, colour)).is_none() {
        fill_circle(fb, cx, cy, size * 0.27, colour);
    }
}

fn strokes(fb: &mut FrameBuffer480x272, parts: &[Part], cx: f32, cy: f32, size: f32, colour: Rgb565) {
    let k = size / GRID;
    let stroke = (2.0 * k).max(1.5);
    let (x0, y0) = (cx - size / 2.0, cy - size / 2.0);
    for p in parts {
        match p {
            Part::Line(pts) => {
                let pts: Vec<(f32, f32)> = pts.iter().map(|p| (x0 + p.0 * k, y0 + p.1 * k)).collect();
                path(fb, &pts, stroke, false, colour);
            }
            Part::Arc(x, y, r, a, b) => arc(fb, x0 + x * k, y0 + y * k, r * k, stroke, *a, *b, colour),
            Part::Dot(x, y, r) => fill_circle(fb, x0 + x * k, y0 + y * k, (r * k).max(1.1), colour),
            Part::Bar(x, y, w, h) => fill_round_rect(fb, x0 + x * k, y0 + y * k, w * k, h * k, k, colour),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // F-D21: every instrument has an icon of its own, whose parts are all understood, that stays inside its square and that is not the
    // icon of another; and the twin has the same text.
    #[test]
    fn every_instrument_has_its_own_icon() {
        let mut pictures = Vec::new();
        for name in octachrome_cartridges::builtin_names().iter().copied().chain(["MidiOutBridge"]) {
            assert!(has(name), "{name} has an icon");
            let line = TEXT.lines().find(|l| !l.starts_with('#') && l.split('|').next().is_some_and(|n| n.trim() == label(name))).unwrap();
            let parts = line.split_once('|').unwrap().1;
            assert!(parts.split(';').all(|p| parse(p).is_some()), "{name}: {parts}");
            let mut fb = FrameBuffer480x272::new();
            draw(&mut fb, name, 100.0, 100.0, 48.0, Rgb565::from_hex(0xffffff));
            let lit: Vec<bool> = fb.pixels().iter().map(|&p| p != 0).collect();
            assert!(lit.iter().enumerate().filter(|p| *p.1).all(|(i, _)| { let (x, y) = (i % 480, i / 480); (75..=125).contains(&x) && (75..=125).contains(&y) }), "{name} stays in its square");
            pictures.push((name, lit));
        }
        assert_eq!(pictures.len(), 16);
        for (i, a) in pictures.iter().enumerate() {
            for b in &pictures[..i] {
                let (both, either) = a.1.iter().zip(&b.1).fold((0, 0), |n, (x, y)| (n.0 + (*x && *y) as u32, n.1 + (*x || *y) as u32));
                assert!(both * 10 < either * 6, "{} and {} look the same", a.0, b.0);
            }
        }
        let twin = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../twin/octachrome-twin.html")).unwrap();
        assert!(twin.contains(text()), "twin/octachrome-twin.html has a copy of icons.txt (paste it into ICONS_TEXT)");
    }
}
