//! The projects that always ship (the first pads of FILE): whole songs in eight styles, and two for the instruments of 2026-12-19,
//! so that the first thing anyone hears is what the machine can do. Each is made only with the factory instruments and their
//! presets, so it always loads; what is on each track is in `layout`.

use crate::projectfile::ProjectFile;
use octachrome_seq::{
    Brain, BrainMode, ChordKind, ChordSlot, ChordType, Command, Division, FxKind, Lfo, LfoShape, PlayMode, Players, Project, Scale, Step,
    StepComponent as C, TrackFx,
};

pub const NAMES: [&str; 10] = ["house", "techno", "garage", "dnb", "trance", "amapiano", "ambient", "lo-fi", "daybreak", "horizon"];
/// How many projects come with it: the eight styles and, since 2026-12-19, two pieces made only with the new instruments.
pub const COUNT: usize = 10;

/// The drum lanes (a kit step is a set of them).
const KICK: u8 = 1;
const SNARE: u8 = 1 << 1;
const CHAT: u8 = 1 << 2;
const OHAT: u8 = 1 << 3;
const TOM: u8 = 1 << 4;
const CLAP: u8 = 1 << 5;
const RIM: u8 = 1 << 6;
const CRASH: u8 = 1 << 7;

/// An instrument in its place, with one of its own presets applied (`""`: as it comes). `extra` sets knobs after the preset (a level
/// given there is kept as it is, not scaled by `gain`); `kit` voices the sounds of a drum kit: (sound, tune, decay, tone, snap, body, level, pan).
fn inst_with(name: &str, preset: &str, gain: f32, extra: &[(usize, f32)], kit: &[(usize, [f32; 7])]) -> Option<(String, Vec<u8>)> {
    let mut c = octachrome_cartridges::create(name);
    let found = octachrome_cartridges::presets::factory(name).into_iter().find(|p| p.0 == preset);
    let state = match (c.as_mut(), found) {
        (Some(c), found) => {
            for (i, v) in found.iter().flat_map(|f| f.1.iter().enumerate()) {
                if let Some(v) = v {
                    c.set_parameter(i, *v);
                }
            }
            for &(i, v) in extra {
                c.set_parameter(i, v);
            }
            for &(sound, values) in kit {
                c.set_parameter(7, (sound as f32 + 0.5) / 8.0); // the knobs edit the sound that is chosen
                for (i, v) in values.iter().enumerate() {
                    c.set_parameter(i, *v);
                }
            }
            if !kit.is_empty() {
                c.set_parameter(7, 0.5 / 8.0);
            }
            // the `level` knob is the last of every instrument but the kit (whose level is per sound)
            if name != "drums" && !extra.iter().any(|e| e.0 == 7) {
                if let Some(level) = c.parameter_value(7) {
                    c.set_parameter(7, (level * gain).clamp(0.0, 1.0));
                }
            }
            c.save_state()
        }
        _ => Vec::new(),
    };
    Some((name.to_string(), state))
}

fn inst(name: &str, preset: &str, gain: f32) -> Option<(String, Vec<u8>)> {
    inst_with(name, preset, gain, &[], &[])
}

/// The instruments of a piece, by track: the standard layout, with a preset on each that plays and the level of each brought by `gain`
/// (the pieces are about as loud as each other).
fn instruments(presets: [&str; 8], gain: f32) -> Vec<Option<(String, Vec<u8>)>> {
    instruments_in(&STANDARD, presets, gain)
}

/// The instruments of a new project.
const STANDARD: [&str; 8] = ["drums", "KickSyn", "FmBass", "resonator", "sampler", "granular", "macro", "MidiOutBridge"];

/// The instrument of each track of piece `i` (`""`: none). The eight styles use the standard tracks for what they are best at and the
/// instruments of 2026-12-19 for the rest (since that day); the last two pieces are made only with the new instruments.
pub fn layout(i: usize) -> [&'static str; 8] {
    match i {
        0 | 2 => ["drums", "KickSyn", "FmBass", "resonator", "sampler", "granular", "keys", "voice"],
        1 => ["drums", "KickSyn", "FmBass", "resonator", "sampler", "riser", "macro", "acid"],
        3 => ["drums", "KickSyn", "FmBass", "resonator", "sampler", "granular", "pad", "bow"],
        4 => ["drums", "KickSyn", "FmBass", "resonator", "pad", "granular", "pad", "riser"],
        5 | 7 => ["drums", "KickSyn", "FmBass", "resonator", "sampler", "granular", "keys", "wind"],
        6 => ["drums", "KickSyn", "FmBass", "resonator", "bow", "granular", "wind", "voice"],
        8 => ["drums", "keys", "acid", "pad", "pad", "voice", "riser", "acid"],
        9 => ["drums", "bow", "poly", "poly", "poly", "wind", "riser", "bow"],
        _ => STANDARD,
    }
}

fn instruments_in(names: &[&str; 8], presets: [&str; 8], gain: f32) -> Vec<Option<(String, Vec<u8>)>> {
    names.iter().zip(presets).map(|(n, p)| if n.is_empty() { None } else { inst(n, p, gain) }).collect()
}

fn put(steps: &mut [Step], list: &[(usize, u8)]) {
    for &(s, n) in list {
        steps[s] = Step::on(n);
    }
}

fn brain(key: u8, scale: Scale, kind: ChordKind, degrees: &[u8]) -> Brain {
    let mut b = Brain { key, scale, mode: BrainMode::Chord, ..Brain::default() };
    for (slot, &degree) in b.progression.iter_mut().zip(degrees) {
        *slot = ChordSlot { degree, kind, length: 16 };
    }
    b.len = degrees.len().clamp(1, 8) as u8;
    b
}

/// The track number of each standard instrument.
const A: usize = 0;
const B: usize = 1;
const CC: usize = 2;
const D: usize = 3;
const SAMP: usize = 4;
const MACRO: usize = 6;

/// Show pattern `index` of `track` (a new one is empty), to fill it.
fn pattern(p: &mut Project, track: usize, index: u8) {
    p.apply(&Command::SetPattern { track: track as u8, index, now: false });
}

/// Store a scene: the pattern each track shows, the tracks that are muted and the harmony.
fn scene(p: &mut Project, index: u8, patterns: [u8; 8], muted: &[usize], harmony: Brain) {
    for (t, &i) in patterns.iter().enumerate() {
        pattern(p, t, i);
        p.tracks[t].muted = muted.contains(&t);
    }
    p.brain = harmony;
    p.apply(&Command::StoreScene { index });
}

/// Notes on a track's current pattern: (step, note, velocity, gate %). The accents and the short ghost notes are what make it groove.
fn notes(steps: &mut [Step], list: &[(usize, u8, u8, u8)]) {
    for &(s, n, velocity, gate) in list {
        steps[s] = Step::on(n);
        steps[s].velocity = velocity;
        steps[s].gate = gate;
    }
}

/// Drum steps on a kit pattern: (step, lanes, velocity).
fn hits(steps: &mut [Step], list: &[(usize, u8, u8)]) {
    for &(s, lanes, velocity) in list {
        steps[s].lanes |= lanes;
        steps[s].active = true;
        steps[s].velocity = velocity;
    }
}

/// A rising lock on a step (the build): parameter `index` of the instrument goes to `value`/255 on that step.
fn lock(step: &mut Step, index: u8, value: u8) {
    step.components.push(C::ParamLock { index, value });
}

/// House at 122: A whole song (72 bars, about 2:22) of deep Chicago house in A minor that plays by itself from PLAY: intro, groove, main,
/// break, a build in two parts, the choir, the drop, the drop again, the drop over other chords, the outro. The kick on every beat with
/// nothing else on it; a bass that lives between the kicks (short ghost notes, the fifth and the octave as accents); an electric piano
/// (keys, the tines) that plays the sounding chord as stabs on the off-beats, with another rhythm in every second bar, and long in the
/// break; a soft pad (the sampler's bell); a plucked hook (the resonator); a dark cloud (the granular). Am7, Dm7, Fmaj7, Em7. Its moment:
/// everything stops and a choir (voice playing the chord) climbs from far away, Dm7, Em7, Fmaj7, G7, while the mouths open from u to a;
/// the last beat is empty, the drop lands on Am7 and the choir goes on singing in the holes of the stabs.
fn house_song(p: &mut Project) {
    const F: usize = 5;
    const G: usize = MACRO;
    let own = p.brain;
    let every = |n: u8| C::Every { n, of: 2 };
    // ---- A, the drums (a kit): the lanes, with the velocity of each step ----
    // 0 groove: offbeat open hats, a clap on 2 and 4, closed hats with accents and ghost notes
    pattern(p, A, 0);
    p.tracks[A].kit = true;
    hits(&mut p.tracks[A].steps, &[(0, CHAT, 80), (1, CHAT, 40), (2, OHAT, 95), (3, CHAT, 65), (4, CLAP, 105), (5, CHAT, 40), (6, OHAT, 90), (7, CHAT, 70)]);
    hits(&mut p.tracks[A].steps, &[(8, CHAT, 80), (9, CHAT, 40), (10, OHAT, 95), (11, CHAT, 60), (12, CLAP, 105), (13, CHAT, 40), (14, OHAT, 90), (15, CHAT, 75)]);
    // 1 intro: only hats, half as many, and the last one open
    pattern(p, A, 1);
    p.tracks[A].kit = true;
    hits(&mut p.tracks[A].steps, &[(0, CHAT, 70), (2, CHAT, 40), (4, CHAT, 65), (6, CHAT, 40), (8, CHAT, 70), (10, CHAT, 40), (12, CHAT, 65), (14, OHAT, 60)]);
    // 2 main: the groove with a rim in place of a ghost hat, and a rim and a hat every second bar
    pattern(p, A, 2);
    p.tracks[A].kit = true;
    hits(&mut p.tracks[A].steps, &[(0, CHAT, 85), (1, CHAT, 40), (2, OHAT, 95), (3, CHAT, 65), (4, CLAP, 108), (5, CHAT, 40), (6, OHAT, 90), (7, CHAT, 70)]);
    hits(&mut p.tracks[A].steps, &[(8, CHAT, 85), (9, RIM, 55), (10, OHAT, 95), (11, CHAT, 60), (12, CLAP, 108), (13, CHAT, 40), (14, OHAT, 90), (15, CHAT | RIM, 70)]);
    p.tracks[A].steps[15].components.push(every(2));
    // 3 fill (one bar): the groove for half a bar, then a snare run that grows into the next section
    pattern(p, A, 3);
    p.tracks[A].kit = true;
    hits(&mut p.tracks[A].steps, &[(0, CHAT, 80), (2, OHAT, 90), (4, CLAP, 100), (6, CHAT, 60), (8, SNARE, 85), (9, SNARE, 60), (10, SNARE, 75)]);
    hits(&mut p.tracks[A].steps, &[(11, SNARE, 85), (12, SNARE, 95), (13, TOM, 95), (14, SNARE, 105), (15, CLAP | SNARE, 122)]);
    // 4 break: no clap, a few hats and rims
    pattern(p, A, 4);
    p.tracks[A].kit = true;
    hits(&mut p.tracks[A].steps, &[(0, CHAT, 60), (4, CHAT, 50), (7, RIM, 60), (8, CHAT, 60), (10, OHAT, 45), (12, CHAT, 50), (15, RIM, 55)]);
    // 5 build, part one: claps that get louder on the beats, open hats that get louder between them
    pattern(p, A, 5);
    p.tracks[A].kit = true;
    hits(&mut p.tracks[A].steps, &[(0, CLAP, 40), (4, CLAP, 55), (8, CLAP, 70), (12, CLAP, 90), (2, OHAT, 50), (6, OHAT, 60), (10, OHAT, 70), (14, OHAT, 85)]);
    // 6 build, part two: a clap on every sixteenth, from soft to loud
    pattern(p, A, 6);
    p.tracks[A].kit = true;
    for s in 0..16 {
        hits(&mut p.tracks[A].steps, &[(s, CLAP, 35 + 6 * s as u8)]);
    }
    // 7 drop: a crash on the first step, every sixteenth, open hats and a clap with their full velocity
    pattern(p, A, 7);
    p.tracks[A].kit = true;
    hits(&mut p.tracks[A].steps, &[(0, CRASH | CHAT, 110), (1, CHAT, 50), (2, OHAT, 100), (3, CHAT, 70), (4, CLAP, 112), (5, CHAT, 50), (6, OHAT, 95), (7, CHAT, 80)]);
    hits(&mut p.tracks[A].steps, &[(8, CHAT, 88), (9, CHAT, 50), (10, OHAT, 100), (11, CHAT, 70), (12, CLAP, 112), (13, CHAT, 50), (14, OHAT, 95), (15, CHAT, 80)]);
    // 8 drop again: no crash, a tom and a ghost clap that come every second bar
    pattern(p, A, 8);
    p.tracks[A].kit = true;
    hits(&mut p.tracks[A].steps, &[(0, CHAT, 92), (1, CHAT, 50), (2, OHAT, 100), (3, CHAT, 70), (4, CLAP, 112), (5, CHAT, 50), (6, OHAT, 95), (7, CHAT | RIM, 80)]);
    hits(&mut p.tracks[A].steps, &[(8, CHAT, 88), (9, CHAT, 50), (10, OHAT, 100), (11, CLAP, 45), (12, CLAP, 112), (13, CHAT, 50), (14, OHAT, 95), (15, TOM, 78)]);
    p.tracks[A].steps[11].components.push(every(1));
    p.tracks[A].steps[15].components.push(every(2));
    // ---- B, the kick: always on the beat ----
    pattern(p, B, 0);
    notes(&mut p.tracks[B].steps, &[(0, 36, 115, 50), (4, 36, 105, 50), (8, 36, 110, 50), (12, 36, 105, 50)]);
    pattern(p, B, 1); // half time, for the first part of the build
    notes(&mut p.tracks[B].steps, &[(0, 36, 115, 50), (8, 36, 110, 50)]);
    pattern(p, B, 2); // a roll, for the second
    notes(&mut p.tracks[B].steps, &[(0, 36, 100, 50), (4, 36, 105, 50), (8, 36, 110, 50), (10, 36, 100, 50), (12, 36, 110, 50), (13, 36, 105, 50), (14, 36, 115, 50), (15, 36, 120, 50)]);
    // ---- C, the bass: never on a kick (steps 0, 4, 8 and 12); the fifth and the octave are the accents, the short ones are ghosts ----
    pattern(p, CC, 0);
    notes(&mut p.tracks[CC].steps, &[(2, 36, 100, 40), (3, 36, 60, 25), (6, 43, 85, 40), (10, 36, 100, 40), (11, 36, 60, 25), (14, 48, 80, 35)]);
    notes(&mut p.tracks[CC].steps, &[(7, 36, 70, 25), (15, 43, 70, 25)]);
    p.tracks[CC].steps[7].components.push(every(1));
    p.tracks[CC].steps[15].components.push(every(2));
    pattern(p, CC, 1); // busier, for the first drop
    notes(&mut p.tracks[CC].steps, &[(2, 36, 105, 40), (3, 36, 65, 25), (5, 36, 70, 25), (6, 43, 90, 40), (7, 36, 70, 25), (10, 36, 105, 40)]);
    notes(&mut p.tracks[CC].steps, &[(11, 43, 80, 30), (13, 36, 70, 25), (14, 48, 90, 35), (15, 36, 70, 20)]);
    pattern(p, CC, 2); // another line, for the second
    notes(&mut p.tracks[CC].steps, &[(2, 36, 100, 45), (5, 48, 85, 30), (6, 36, 95, 40), (9, 43, 80, 35), (10, 36, 100, 40), (13, 48, 85, 30), (14, 36, 95, 40), (15, 43, 70, 20)]);
    p.tracks[CC].steps[15].components.push(every(2));
    // ---- G, the organ: the chord of the song (a minor seventh on the chord that sounds). Stabs on the off-beats, a different rhythm in
    // every second bar; long chords for the break; a roll that speeds up for the build ----
    pattern(p, G, 0); // main: stabs
    notes(&mut p.tracks[G].steps, &[(3, 60, 100, 45), (6, 60, 80, 40), (11, 60, 100, 45), (14, 60, 75, 40), (10, 60, 70, 35), (9, 60, 65, 35)]);
    p.tracks[G].steps[10].components.push(every(1));
    p.tracks[G].steps[9].components.push(every(2));
    pattern(p, G, 1); // break: two long chords
    notes(&mut p.tracks[G].steps, &[(0, 60, 85, 100), (8, 60, 80, 100)]);
    p.tracks[G].steps[0].components.push(C::Hold(6));
    p.tracks[G].steps[8].components.push(C::Hold(6));
    pattern(p, G, 2); // drop: dense stabs, one of them an octave up
    notes(&mut p.tracks[G].steps, &[(2, 60, 95, 45), (3, 60, 70, 35), (6, 60, 100, 45), (7, 60, 75, 35), (10, 60, 95, 45), (11, 60, 100, 45), (14, 60, 95, 45), (15, 60, 70, 35)]);
    p.tracks[G].steps[14].components.push(C::Octave(1));
    p.tracks[G].steps[7].components.push(C::Chance(60));
    p.tracks[G].steps[15].components.push(every(2));
    pattern(p, G, 3); // build: stabs that come faster and louder
    notes(&mut p.tracks[G].steps, &[(0, 60, 50, 40), (3, 60, 60, 40), (6, 60, 70, 40), (9, 60, 80, 40), (12, 60, 95, 40), (14, 60, 105, 40), (15, 60, 120, 40)]);
    // ---- E, the pad (the sampler's pad sound, played as a chord): one long chord in every bar; two that breathe in the break ----
    pattern(p, SAMP, 0);
    notes(&mut p.tracks[SAMP].steps, &[(0, 48, 80, 100)]);
    p.tracks[SAMP].steps[0].components.push(C::Hold(15));
    pattern(p, SAMP, 1);
    notes(&mut p.tracks[SAMP].steps, &[(0, 48, 85, 100), (8, 55, 75, 100)]);
    p.tracks[SAMP].steps[0].components.push(C::Hold(7));
    p.tracks[SAMP].steps[8].components.push(C::Hold(7));
    // ---- D, the hook (a plucked string): a short phrase on the notes of the chord, answered in the second bar ----
    pattern(p, D, 0);
    notes(&mut p.tracks[D].steps, &[(0, 72, 95, 60), (3, 67, 80, 50), (6, 64, 85, 50), (8, 69, 90, 60), (11, 72, 85, 50), (14, 67, 80, 50)]);
    notes(&mut p.tracks[D].steps, &[(1, 76, 70, 40), (13, 64, 70, 40)]);
    p.tracks[D].steps[3].components.push(every(1));
    p.tracks[D].steps[6].components.push(every(2));
    p.tracks[D].steps[1].components.push(every(2));
    p.tracks[D].steps[13].components.push(every(1));
    pattern(p, D, 1); // break: slow, high and sparse
    notes(&mut p.tracks[D].steps, &[(0, 76, 80, 80), (6, 72, 70, 60), (10, 76, 75, 60), (14, 79, 65, 60)]);
    p.tracks[D].steps[14].components.push(every(2));
    pattern(p, D, 2); // drop: the phrase twice as busy
    notes(&mut p.tracks[D].steps, &[(0, 72, 100, 50), (2, 76, 75, 40), (3, 67, 85, 45), (6, 64, 90, 45), (8, 69, 95, 50), (10, 72, 80, 40), (11, 76, 90, 45), (14, 67, 85, 45), (15, 72, 70, 35)]);
    p.tracks[D].steps[2].components.push(every(1));
    p.tracks[D].steps[10].components.push(every(2));
    p.tracks[D].steps[15].components.push(C::Ratchet(2));
    // ---- F, the cloud (the granular): low and dark, a long grain; two of them three quarters of a bar long, so that it drifts; the same, denser ----
    pattern(p, F, 0);
    p.tracks[F].brain_link = true;
    p.tracks[F].steps[0] = Step::on(48).with(C::Hold(14));
    p.tracks[F].fx = TrackFx { kind: FxKind::Reverb, a: 180, b: 170, c: 90 };
    pattern(p, F, 1);
    p.tracks[F].length = 12;
    put(&mut p.tracks[F].steps, &[(0, 43), (6, 48)]);
    p.tracks[F].steps[0].components.push(C::Hold(5));
    p.tracks[F].steps[6].components.push(C::Hold(5));
    pattern(p, F, 2);
    p.tracks[F].length = 12;
    put(&mut p.tracks[F].steps, &[(0, 43), (6, 48)]);
    p.tracks[F].steps[0].components.push(C::Hold(5));
    p.tracks[F].steps[6].components.push(C::Hold(5));
    lock(&mut p.tracks[F].steps[0], 3, 200); // DENSITY
    lock(&mut p.tracks[F].steps[6], 3, 250);
    // ---- H, the choir (the voice playing the chord that sounds): it opens the drop. The vowel goes from 255 (u) to 0 (a) ----
    let choir = &mut p.tracks[H];
    choir.players = Players { mode: PlayMode::Chord, chord: ChordType::Brain, speed: 0, octaves: 1 };
    choir.fx = TrackFx { kind: FxKind::Reverb, a: 200, b: 150, c: 95 };
    pattern(p, H, 0); // the break: one long "oo" a bar
    notes(&mut p.tracks[H].steps, &[(0, 60, 74, 100)]);
    p.tracks[H].steps[0].components.push(C::Hold(14));
    lock(&mut p.tracks[H].steps[0], 0, 225);
    opening(p, H, 1, (42, 98), 0, 255, 0, 15); // alone before the drop: a chord on every beat while the mouth opens, and the last beat empty
    for s in 0..15 {
        lock(&mut p.tracks[H].steps[s], 7, 24 + 3 * s as u8); // LEVEL: from far away
    }
    for (index, busy) in [(2u8, false), (3, true)] {
        pattern(p, H, index); // the drop: it sings in the holes of the stabs
        notes(&mut p.tracks[H].steps, &[(0, 60, 112, 90), (6, 60, 92, 80), (11, 60, 104, 80), (14, 64, 96, 70)]);
        for (s, vowel, c) in [(0, 0, C::Hold(2)), (6, 64, every(1)), (11, 0, C::Hold(1)), (14, 191, every(2))] {
            lock(&mut p.tracks[H].steps[s], 0, vowel);
            p.tracks[H].steps[s].components.push(c);
        }
        if busy {
            notes(&mut p.tracks[H].steps, &[(3, 60, 84, 50), (8, 67, 108, 90)]);
            lock(&mut p.tracks[H].steps[8], 0, 30);
            p.tracks[H].steps[8].components.push(C::Hold(1));
            p.tracks[H].steps[3].components.push(C::Every { n: 4, of: 4 });
            p.tracks[H].steps[3].components.push(C::Ratchet(2));
        }
    }
    // the last bar of every four in the drop has its own fill
    for index in [7, 8] {
        pattern(p, A, index);
        for (s, lanes, v) in [(13, SNARE, 78), (15, SNARE, 104)] {
            let step = &mut p.tracks[A].steps[s];
            if step.components.iter().all(|c| !matches!(c, C::Every { .. })) {
                *step = Step { lanes, active: true, velocity: v, ..Step::default() };
                step.components.push(C::Every { n: 4, of: 4 });
                step.components.push(C::Ratchet(2));
            }
        }
    }
    // ---- the scenes: the patterns of A to H, the tracks that are silent and the chords (sevenths of the key: Am7, Dm7, Fmaj7, G7, Em7) ----
    let h = |degrees: &[u8]| brain(9, Scale::Minor, ChordKind::Seventh, degrees);
    let vamp = h(&[0, 3]); // Am7 and Dm7, a bar each: the chord of Chicago
    let song = h(&[0, 3, 5, 4]); // and then Fmaj7 and the Em7 that pulls back to the Am7
    //                      A  B  C  D  E  F  G  H
    scene(p, 0, [1, 0, 0, 1, 0, 0, 0, 0], &[CC, G, H], vamp); // intro: hats, kick, pad, the cloud and the hook far away
    scene(p, 1, [0, 0, 0, 0, 0, 0, 0, 0], &[D, F, H], vamp); // groove: the bass and the electric piano
    scene(p, 2, [2, 0, 0, 0, 0, 0, 0, 0], &[F, H], song); // main: the hook
    scene(p, 4, [4, 0, 0, 1, 1, 1, 1, 0], &[B, CC], h(&[5, 6, 0, 4])); // break: no kick, no bass; long chords, and the choir hums
    scene(p, 5, [5, 1, 0, 1, 1, 1, 3, 0], &[CC, H], h(&[3, 4])); // build, one: half-time kick, claps
    scene(p, 6, [6, 2, 0, 1, 1, 2, 3, 0], &[CC, H], h(&[4])); // build, two: a kick roll, claps on every sixteenth, the piano speeds up
    scene(p, 7, [0, 0, 0, 0, 1, 1, 0, 1], &[A, B, CC, D, F, G], h(&[3, 4, 5, 6])); // everything stops and the choir climbs, chord by chord, until it is open
    scene(p, 8, [7, 0, 1, 2, 0, 1, 2, 2], &[F], song); // drop: everything, a busier bass, the choir in the holes
    scene(p, 9, [8, 0, 2, 2, 0, 1, 2, 3], &[], song); // the drop again: another bass line, more choir
    scene(p, 11, [7, 0, 1, 2, 0, 1, 2, 3], &[], h(&[5, 6, 4, 0])); // and over the chords that lift: Fmaj7, G7, Em7, Am7
    scene(p, 10, [1, 0, 0, 1, 0, 0, 0, 0], &[CC, G], vamp); // outro: the choir hums it away
    balance(p, HOUSE_MIX);
    finish(p, &[(0, 8), (1, 8), (2, 8), (4, 8), (5, 4), (6, 4), (7, 4), (8, 8), (9, 8), (11, 8), (10, 4)], own);
}

/// Techno at 124: A whole melodic techno song (76 bars, about 2:27) in D minor. A kick on every beat tuned to the fifth of the key; a
/// rolling bass on the three sixteenths between the kicks; a sixteenth arpeggio (the macro's va filter) accented every three, whose
/// filter opens in the build step by step; a hook on a plucked string (the resonator's harp) in the breakdown and the drop; a pad of the
/// sounding chord. Dm, Bb, F, C, and in the second drop Bb, C, Dm, F. No two bars of the groove in a row are the same. Its moment: one
/// acid line is there from the first bar, nearly shut, and opens a little more each time it comes back; before the drop everything stops
/// and it is alone, hammered four notes a beat for four bars while its filter and its resonance open and the riser climbs, until it
/// screams.
fn techno_song(p: &mut Project) {
    const F: usize = 5;
    const G: usize = MACRO;
    p.bpm = 124.0;
    p.swing = 0.5;
    p.brain = brain(2, Scale::Minor, ChordKind::Triad, &[0]);
    let every = |n: u8| C::Every { n, of: 2 };
    // ---- who plays what ----
    p.tracks[CC].brain_link = true;
    p.tracks[CC].lfo = Lfo { shape: LfoShape::Triangle, rate: 40, depth: 70, target: 3, sync: 0 }; // the bass's tone moves slowly (INDEX)
    p.tracks[D].brain_link = true;
    p.tracks[D].fx = TrackFx { kind: FxKind::Delay, a: 170, b: 120, c: 110 };
    let pad = &mut p.tracks[SAMP];
    pad.brain_link = true;
    pad.players = Players { mode: PlayMode::Chord, chord: ChordType::Sus2, speed: 0, octaves: 1 };
    pad.fx = TrackFx { kind: FxKind::Reverb, a: 200, b: 170, c: 90 };
    pad.players.chord = ChordType::Brain;
    p.tracks[F].fx = TrackFx { kind: FxKind::Reverb, a: 220, b: 150, c: 110 };
    p.tracks[H].brain_link = true;
    p.tracks[H].fx = TrackFx { kind: FxKind::Drive, a: 60, b: 255, c: 150 }; // the acid is dirty: its scream is a driven one
    p.tracks[H].send_a = 45;
    p.tracks[H].lfo = Lfo { shape: LfoShape::Triangle, rate: 0, depth: 60, target: 4, sync: 1 }; // RESONANCE over four bars
    p.tracks[H].pan = 76;
    p.tracks[G].brain_link = true;
    p.tracks[G].fx = TrackFx { kind: FxKind::Delay, a: 150, b: 100, c: 90 };
    // ---- A, the kit ----
    let main_hats = |p: &mut Project| {
        for s in 0..16 {
            let v = [70, 42, 85, 58][s % 4];
            hits(&mut p.tracks[A].steps, &[(s, if s % 4 == 2 { OHAT } else { CHAT }, v)]);
        }
    };
    pattern(p, A, 0); // groove: hats, a clap on 2 and 4, rims on a 3-3-2
    p.tracks[A].kit = true;
    main_hats(p);
    hits(&mut p.tracks[A].steps, &[(4, CLAP, 100), (12, CLAP, 100), (3, RIM, 60), (11, RIM, 55), (15, RIM, 50)]);
    p.tracks[A].steps[15].components.push(every(2));
    pattern(p, A, 1); // intro: only quiet hats
    p.tracks[A].kit = true;
    for s in 0..16 {
        hits(&mut p.tracks[A].steps, &[(s, if s % 4 == 2 { OHAT } else { CHAT }, [45, 30, 60, 38][s % 4])]);
    }
    pattern(p, A, 2); // breakdown: a shaker of ghost hats and two rims
    p.tracks[A].kit = true;
    for s in 0..16 {
        hits(&mut p.tracks[A].steps, &[(s, CHAT, [40, 25, 35, 28][s % 4])]);
        if s % 2 == 1 {
            p.tracks[A].steps[s].components.push(C::Chance(70));
        }
    }
    hits(&mut p.tracks[A].steps, &[(6, RIM, 45), (14, RIM, 40)]);
    pattern(p, A, 3); // build, one: a snare on every beat, louder each time, and the hats
    p.tracks[A].kit = true;
    main_hats(p);
    hits(&mut p.tracks[A].steps, &[(0, SNARE, 60), (4, SNARE, 75), (8, SNARE, 90), (12, SNARE, 105)]);
    pattern(p, A, 4); // build, two: a snare on every sixteenth, from soft to loud
    p.tracks[A].kit = true;
    for s in 0..16 {
        hits(&mut p.tracks[A].steps, &[(s, SNARE, 40 + 5 * s as u8)]);
    }
    hits(&mut p.tracks[A].steps, &[(2, OHAT, 80), (6, OHAT, 85), (10, OHAT, 90), (14, OHAT, 100)]);
    pattern(p, A, 5); // drop: a crash, the groove, a tom that answers every second bar
    p.tracks[A].kit = true;
    main_hats(p);
    hits(&mut p.tracks[A].steps, &[(0, CRASH, 94), (4, CLAP, 105), (12, CLAP, 105), (3, RIM, 65), (6, RIM, 55), (11, RIM, 60), (13, TOM, 60)]);
    p.tracks[A].steps[13].components.push(every(2));
    pattern(p, A, 6); // fill: half a bar of groove, then toms and snares
    p.tracks[A].kit = true;
    hits(&mut p.tracks[A].steps, &[(0, CHAT, 70), (2, OHAT, 85), (4, CLAP, 100), (6, OHAT, 85), (8, TOM, 80), (10, TOM, 85), (12, SNARE, 95), (13, SNARE, 100), (14, SNARE, 110), (15, SNARE, 120)]);
    pattern(p, A, 5);
    for (s, lanes, v) in [(10, TOM, 85), (14, SNARE, 108), (15, SNARE, 118)] {
        p.tracks[A].steps[s] = Step { lanes, active: true, velocity: v, ..Step::default() }; // and the fill in every fourth bar
        p.tracks[A].steps[s].components.push(C::Every { n: 4, of: 4 });
    }
    p.tracks[A].steps[15].components.push(C::Ratchet(2));
    // ---- B, the kick: on every beat ----
    pattern(p, B, 0);
    notes(&mut p.tracks[B].steps, &[(0, 36, 120, 50), (4, 36, 112, 50), (8, 36, 116, 50), (12, 36, 112, 50)]);
    // ---- C, the bass: the three sixteenths between the kicks, the middle one strongest ----
    pattern(p, CC, 0);
    for s in (0..16).filter(|s| s % 4 != 0) {
        notes(&mut p.tracks[CC].steps, &[(s, 36, [0, 72, 100, 82][s % 4], 30)]);
    }
    pattern(p, CC, 1); // drop: the same, with the octave and the fifth in places
    for s in (0..16).filter(|s| s % 4 != 0) {
        notes(&mut p.tracks[CC].steps, &[(s, 36, [0, 75, 105, 85][s % 4], 30)]);
    }
    notes(&mut p.tracks[CC].steps, &[(7, 48, 85, 25), (14, 43, 100, 30), (15, 48, 80, 25)]);
    p.tracks[CC].steps[7].components.push(every(2));
    p.tracks[CC].steps[15].components.push(every(1));
    // ---- G, the arpeggio: sixteen notes that the Brain puts on the chord, accents every three ----
    let arp = [60, 67, 72, 64, 67, 72, 76, 67, 60, 67, 72, 64, 79, 76, 72, 67];
    let arp_steps = |p: &mut Project| {
        for (s, &n) in arp.iter().enumerate() {
            notes(&mut p.tracks[G].steps, &[(s, n, if s % 3 == 0 { 110 } else { 72 }, 45)]);
        }
    };
    pattern(p, G, 0); // its filter as the knob leaves it: closed, dull
    arp_steps(p);
    pattern(p, G, 1); // the build: the filter opens step by step (TIMBRE locks)
    arp_steps(p);
    for s in 0..16 {
        lock(&mut p.tracks[G].steps[s], 2, 80 + 10 * s as u8);
    }
    pattern(p, G, 2); // the peak and the drop: open
    arp_steps(p);
    for s in 0..16 {
        lock(&mut p.tracks[G].steps[s], 2, if s % 3 == 0 { 235 } else { 200 });
    }
    // ---- D, the hook: a long phrase on a plucked string, for the breakdown and the drop ----
    pattern(p, D, 0); // drop
    notes(&mut p.tracks[D].steps, &[(0, 79, 100, 90), (3, 76, 85, 60), (6, 72, 90, 80), (8, 74, 80, 50), (10, 76, 95, 80), (13, 79, 85, 50), (15, 81, 70, 40)]);
    p.tracks[D].steps[0].components.push(C::Hold(2));
    p.tracks[D].steps[10].components.push(C::Hold(2));
    p.tracks[D].steps[15].components.push(every(2));
    pattern(p, D, 1); // breakdown: slower, the same shape
    notes(&mut p.tracks[D].steps, &[(0, 76, 90, 100), (6, 79, 80, 70), (8, 72, 85, 100), (14, 74, 70, 60)]);
    p.tracks[D].steps[0].components.push(C::Hold(5));
    p.tracks[D].steps[8].components.push(C::Hold(5));
    // ---- E, the pad: an open chord held for the bar; in the build, on every eighth (a gate) and louder ----
    pattern(p, SAMP, 0);
    notes(&mut p.tracks[SAMP].steps, &[(0, 48, 85, 100)]);
    p.tracks[SAMP].steps[0].components.push(C::Hold(15));
    pattern(p, SAMP, 1);
    for s in (0..16).step_by(2) {
        notes(&mut p.tracks[SAMP].steps, &[(s, 48, 60 + 4 * s as u8, 40)]);
    }
    // ---- F, the riser: up for four bars on the fifth of the key, and down when it lands ----
    climb_and_fall(p, F, 45, 253);
    // ---- H, the acid: one line that is closed at first and opens, pattern by pattern, until it screams. Each note locks its own cutoff ----
    let riff: [(usize, u8, u8, u8, C); 10] = [(0, 48, 104, 60, C::None), (3, 60, 112, 100, C::None), (4, 55, 84, 50, every(1)), (6, 48, 92, 50, C::None), (7, 63, 100, 100, every(2)), (8, 60, 116, 45, C::None), (10, 67, 96, 100, every(1)), (11, 60, 110, 50, C::None), (13, 72, 118, 100, every(2)), (14, 55, 98, 60, C::None)];
    for (index, closed, open) in [(0u8, 50, 85), (1, 85, 140), (2, 125, 190), (3, 170, 250)] {
        pattern(p, H, index);
        for (s, n, v, gate, c) in riff {
            notes(&mut p.tracks[H].steps, &[(s, n, (v as f32 * [0.5, 0.7, 0.85, 1.0][index as usize]) as u8, gate)]); // far away at first
            p.tracks[H].steps[s].components.push(c);
            lock(&mut p.tracks[H].steps[s], 1, if v > 105 { open } else { closed });
        }
    }
    for (s, n, v, roll) in [(12, 60, 108, 2), (15, 72, 112, 3)] {
        notes(&mut p.tracks[H].steps, &[(s, n, v, 50)]); // the one that screams also stutters
        p.tracks[H].steps[s].components.push(C::Ratchet(roll));
        p.tracks[H].steps[s].components.push(C::Every { n: if s == 15 { 4 } else { 2 }, of: 4 });
        lock(&mut p.tracks[H].steps[s], 1, 240);
    }
    pattern(p, H, 4); // alone, hammered: sixteen beats of four notes while the filter opens all the way and the resonance with it
    p.tracks[H].division = Division::Quarter;
    for s in 0..15usize {
        notes(&mut p.tracks[H].steps, &[(s, [48, 60, 55, 60][s % 4] + if s > 11 { 12 } else { 0 }, 84 + 2 * s as u8, 60)]);
        p.tracks[H].steps[s].components.push(C::Ratchet(4));
        lock(&mut p.tracks[H].steps[s], 1, 62 + 12 * s as u8);
        lock(&mut p.tracks[H].steps[s], 2, 160 + 5 * s as u8);
    }
    // no two bars of the groove in a row are the same, and the eighth has a tom of its own
    for index in [0, 5] {
        turns(p, index, &[(1, CHAT, 44, 1, 2), (5, CHAT | RIM, 58, 2, 4), (9, CHAT | TOM, 74, 8, 8), (13, CHAT | RIM, 62, 6, 8)]);
    }
    // ---- the scenes ----
    let h = |degrees: &[u8]| brain(2, Scale::Minor, ChordKind::Triad, degrees);
    let full = h(&[0, 5, 2, 6]); // Dm, Bb, F, C
    //                      A  B  C  D  E  F  G  H
    scene(p, 0, [1, 0, 0, 0, 0, 0, 0, 0], &[CC, D, SAMP, F, G], h(&[0])); // intro: hats, kick and the acid, nearly shut
    scene(p, 1, [0, 0, 0, 0, 0, 0, 0, 0], &[D, SAMP, F, G], h(&[0])); // groove: the bass rolls in, the clap and the rims
    scene(p, 2, [0, 0, 0, 0, 0, 0, 0, 0], &[D, SAMP, F, H], h(&[0, 5])); // the arpeggio comes in, closed
    scene(p, 3, [0, 0, 1, 0, 0, 2, 2, 1], &[D], full); // a first peak: the arpeggio open, the pad, the acid behind it
    scene(p, 4, [2, 0, 0, 1, 0, 0, 0, 0], &[B, CC, F, H], full); // breakdown: no kick, no bass; the pad, the hook and the arpeggio closed
    scene(p, 5, [3, 0, 0, 1, 1, 0, 1, 1], &[B, CC, F], h(&[5, 6])); // build, one: snares, the pad on eighths, the filter opens
    scene(p, 6, [4, 0, 0, 1, 1, 0, 1, 2], &[B, CC, F], h(&[6])); // build, two: a snare roll on the last chord
    scene(p, 7, [0, 0, 0, 1, 0, 1, 0, 4], &[A, B, CC, D, SAMP, G], h(&[0])); // everything stops: the acid alone, opening until it screams, and the riser
    scene(p, 8, [5, 0, 1, 0, 0, 2, 2, 3], &[], full); // drop: everything
    scene(p, 9, [5, 0, 1, 0, 0, 0, 2, 3], &[F], h(&[5, 6, 0, 2])); // and over other chords: Bb, C, Dm, F
    scene(p, 10, [0, 0, 0, 0, 0, 0, 0, 1], &[D, SAMP, F], h(&[0])); // outro: the arpeggio and the acid close
    balance(p, TECHNO_MIX);
    finish(p, &[(0, 8), (1, 8), (2, 8), (3, 8), (4, 8), (5, 4), (6, 4), (7, 4), (8, 8), (9, 8), (10, 8)], h(&[0]));
}

/// The song steps of a piece, and the song followed from the start, the tracks back on their first pattern with nothing muted and the
/// harmony of the first section as the piece loads.
fn finish(p: &mut Project, steps: &[(u8, u8)], first: Brain) {
    for (i, &(scene, bars)) in steps.iter().enumerate() {
        p.apply(&Command::SetSongStep { index: i as u8, scene, bars });
    }
    p.apply(&Command::SetSongOn(true));
    for t in 0..8 {
        pattern(p, t, 0);
        p.tracks[t].muted = false;
    }
    p.brain = first;
}

/// A Brain whose chords each last `bars` bars.
fn slow_brain(key: u8, scale: Scale, kind: ChordKind, degrees: &[u8], bars: u8) -> Brain {
    let mut b = brain(key, scale, kind, degrees);
    for slot in b.progression.iter_mut() {
        slot.length = 16 * bars;
    }
    b
}

/// Garage at 132: A UK garage (2-step) song (68 bars, about 2:05) in F minor. The kick leaves two and four, a snare with a clap takes
/// them, the hats drag; a bass that bounces between the root and its octave; an organ (keys) in short stabs of the sounding chord; plucks
/// on the off-beats and a breath from the granular. Fm7, Bbm7, Cm7, and at the end Dbmaj7, Eb7, Fm7, Cm7. Its moment: a voice cut in
/// pieces answers the bass in the places it leaves free, each piece with its own vowel, a stutter here and there; in the break you hear
/// the phrase those pieces are cut from, sung whole, while the organ beats low under it.
fn garage_song(p: &mut Project) {
    const F: usize = 5;
    const G: usize = MACRO;
    p.bpm = 132.0;
    p.swing = 0.62;
    let h = |d: &[u8]| brain(5, Scale::Minor, ChordKind::Seventh, d);
    let every = |n: u8| C::Every { n, of: 2 };
    p.tracks[CC].brain_link = true;
    p.tracks[D].brain_link = true;
    p.tracks[D].fx = TrackFx { kind: FxKind::Delay, a: 120, b: 90, c: 90 };
    p.tracks[SAMP].brain_link = true;
    p.tracks[SAMP].fx = TrackFx { kind: FxKind::Delay, a: 100, b: 80, c: 100 };
    p.tracks[F].brain_link = true;
    p.tracks[F].fx = TrackFx { kind: FxKind::Reverb, a: 190, b: 150, c: 100 };
    let organ = &mut p.tracks[G];
    organ.brain_link = true;
    organ.players = Players { mode: PlayMode::Chord, chord: ChordType::Brain, speed: 0, octaves: 1 };
    organ.fx = TrackFx { kind: FxKind::Reverb, a: 120, b: 110, c: 70 };
    p.tracks[H].brain_link = true;
    p.tracks[H].fx = TrackFx { kind: FxKind::Crush, a: 120, b: 100, c: 200 }; // the pieces of voice come from an old sampler
    p.tracks[H].send_a = 55;
    p.tracks[H].pan = 54;
    // ---- A, the kit ----
    let shuffle = |p: &mut Project, open: bool| {
        hits(&mut p.tracks[A].steps, &[(2, CHAT, 85), (6, CHAT, 75), (10, CHAT, 85), (14, if open { OHAT } else { CHAT }, 80)]);
        hits(&mut p.tracks[A].steps, &[(3, CHAT, 40), (7, CHAT, 45), (11, CHAT, 40), (15, CHAT, 50), (1, CHAT, 30)]);
        p.tracks[A].steps[1].components.push(C::Chance(60));
    };
    pattern(p, A, 0); // verse: two-step
    p.tracks[A].kit = true;
    shuffle(p, false);
    hits(&mut p.tracks[A].steps, &[(4, SNARE | CLAP, 110), (12, SNARE | CLAP, 110), (9, RIM, 50)]);
    p.tracks[A].steps[9].components.push(every(2));
    pattern(p, A, 1); // intro: only the hats
    p.tracks[A].kit = true;
    hits(&mut p.tracks[A].steps, &[(2, CHAT, 60), (6, CHAT, 55), (10, CHAT, 60), (14, CHAT, 55), (3, CHAT, 28), (7, CHAT, 30), (11, CHAT, 28), (15, CHAT, 32)]);
    pattern(p, A, 2); // hook: an open hat, rims that answer
    p.tracks[A].kit = true;
    shuffle(p, true);
    hits(&mut p.tracks[A].steps, &[(4, SNARE | CLAP, 112), (12, SNARE | CLAP, 112), (7, RIM, 55), (13, RIM, 45), (9, RIM, 50)]);
    p.tracks[A].steps[13].components.push(every(1));
    pattern(p, A, 3); // break: a few rims and hats
    p.tracks[A].kit = true;
    hits(&mut p.tracks[A].steps, &[(2, CHAT, 45), (10, CHAT, 45), (7, RIM, 45), (15, RIM, 40)]);
    pattern(p, A, 4); // build: snares on every sixteenth, louder
    p.tracks[A].kit = true;
    for s in 0..16 {
        hits(&mut p.tracks[A].steps, &[(s, SNARE, 45 + 5 * s as u8)]);
    }
    pattern(p, A, 5); // the last hook: a crash and the hook's groove
    p.tracks[A].kit = true;
    shuffle(p, true);
    hits(&mut p.tracks[A].steps, &[(0, CRASH, 100), (4, SNARE | CLAP, 115), (12, SNARE | CLAP, 115), (7, RIM, 55), (9, RIM, 50), (13, TOM, 55)]);
    p.tracks[A].steps[13].components.push(every(2));
    // ---- B, the kick: one and the "and" of three; in the hook one more, every second bar ----
    pattern(p, B, 0);
    notes(&mut p.tracks[B].steps, &[(0, 36, 120, 50), (10, 36, 105, 50)]);
    pattern(p, B, 1);
    notes(&mut p.tracks[B].steps, &[(0, 36, 120, 50), (7, 36, 85, 50), (10, 36, 108, 50)]);
    p.tracks[B].steps[7].components.push(every(2));
    // ---- C, the bass: the root held, the octave and the seventh bouncing ----
    pattern(p, CC, 0);
    notes(&mut p.tracks[CC].steps, &[(0, 36, 110, 90), (3, 36, 75, 40), (6, 48, 95, 35), (10, 36, 105, 80), (13, 43, 85, 40), (14, 46, 70, 30)]);
    p.tracks[CC].steps[0].components.push(C::Hold(1));
    pattern(p, CC, 1); // the hook: busier
    notes(&mut p.tracks[CC].steps, &[(0, 36, 115, 70), (2, 48, 80, 30), (3, 36, 85, 40), (6, 48, 100, 35), (8, 36, 70, 30), (10, 36, 110, 70), (11, 48, 75, 30), (13, 43, 90, 40), (15, 46, 75, 30)]);
    // ---- G, the organ: stabs on a skipping rhythm; long chords for the break ----
    pattern(p, G, 0);
    notes(&mut p.tracks[G].steps, &[(2, 60, 95, 35), (5, 60, 80, 30), (10, 60, 95, 35), (13, 60, 85, 30), (15, 60, 65, 25)]);
    p.tracks[G].steps[15].components.push(every(2));
    pattern(p, G, 1); // the break: the chord beats in eighths, low, so that the voice leads (LEVEL is locked: an organ does not get softer with the velocity)
    for at in (0..16usize).step_by(2) {
        notes(&mut p.tracks[G].steps, &[(at, 60, if at % 4 == 0 { 90 } else { 76 }, 70)]);
        lock(&mut p.tracks[G].steps[at], 7, [58, 40, 50, 44][at / 2 % 4]);
    }
    // ---- E, the vocal chops: short notes on the chord, a stutter, a little late ones ----
    pattern(p, SAMP, 0);
    notes(&mut p.tracks[SAMP].steps, &[(2, 72, 100, 30), (3, 72, 75, 25), (6, 67, 90, 35), (9, 75, 80, 30), (11, 72, 95, 30), (14, 79, 85, 30)]);
    p.tracks[SAMP].steps[3].components.push(C::Ratchet(2));
    p.tracks[SAMP].steps[9].components.push(C::Delay(6));
    p.tracks[SAMP].steps[14].components.push(every(2));
    pattern(p, SAMP, 1); // the break: long voices
    notes(&mut p.tracks[SAMP].steps, &[(0, 72, 85, 100), (8, 79, 75, 100)]);
    p.tracks[SAMP].steps[0].components.push(C::Hold(6));
    p.tracks[SAMP].steps[8].components.push(C::Hold(6));
    // ---- D, plucks on the off-beats (the last hook) ----
    pattern(p, D, 0);
    notes(&mut p.tracks[D].steps, &[(2, 72, 80, 40), (6, 76, 70, 40), (10, 72, 80, 40), (14, 79, 75, 40), (11, 84, 60, 30)]);
    p.tracks[D].steps[11].components.push(every(2));
    // ---- F, a breath: the granular's bells, held ----
    pattern(p, F, 0);
    notes(&mut p.tracks[F].steps, &[(0, 60, 90, 100)]);
    p.tracks[F].steps[0].components.push(C::Hold(15));
    // ---- H, the voice, cut in pieces: each answers the bass in the place it leaves free, with its own vowel (0 a, 64 e, 128 i, 191 o, 255 u) ----
    let chops = |p: &mut Project, index: u8, list: &[(usize, u8, u8, u8, u8, C)]| {
        pattern(p, H, index);
        for &(s, n, v, gate, vowel, c) in list {
            notes(&mut p.tracks[H].steps, &[(s, n, v, gate)]);
            p.tracks[H].steps[s].components.push(c);
            lock(&mut p.tracks[H].steps[s], 0, vowel);
        }
    };
    let of4 = |n: u8| C::Every { n, of: 4 };
    chops(p, 0, &[(4, 72, 104, 60, 0, every(1)), (5, 75, 88, 40, 64, every(1)), (8, 79, 110, 90, 0, every(2)), (9, 75, 86, 40, 191, every(2)), (11, 72, 96, 60, 64, C::None), (12, 72, 78, 40, 0, of4(4)), (15, 67, 90, 80, 230, every(1))]);
    chops(p, 1, &[(1, 79, 96, 40, 64, every(2)), (2, 79, 112, 60, 0, C::None), (4, 75, 92, 50, 64, every(1)), (5, 72, 104, 90, 0, C::None), (7, 84, 100, 45, 128, of4(4)), (8, 82, 112, 90, 0, every(2)), (9, 79, 90, 50, 64, every(2)), (12, 75, 108, 60, 191, C::None), (13, 72, 88, 45, 0, every(1)), (14, 72, 106, 40, 64, of4(2)), (15, 70, 94, 90, 230, every(1))]);
    for s in [8, 14] {
        p.tracks[H].steps[s].components.push(C::Ratchet(if s == 14 { 3 } else { 2 }));
    }
    // 2, the break: the whole phrase those pieces are cut from, sung once in four bars
    solo(p, H, 2, &[(1, 0, 6, 72, 74), (1, 6, 2, 75, 67), (1, 8, 7, 79, 86), (2, 2, 4, 77, 75), (2, 7, 5, 75, 77), (2, 12, 4, 72, 69), (3, 4, 2, 70, 70), (3, 5, 3, 72, 74), (3, 9, 6, 79, 88), (3, 15, 2, 82, 78), (4, 1, 5, 80, 86), (4, 10, 4, 77, 74), (4, 14, 2, 75, 72)]);
    for (s, vowel) in [(0, 0), (6, 64), (8, 0), (2, 191), (7, 0), (12, 230), (4, 64), (5, 0), (9, 0), (15, 64), (1, 0), (10, 191), (14, 230)] {
        lock(&mut p.tracks[H].steps[s], 0, vowel);
    }
    // ---- the scenes ----
    let verse = h(&[0, 4]);
    let hook = h(&[0, 3, 4, 3]);
    //                      A  B  C  D  E  F  G  H
    scene(p, 0, [1, 0, 0, 0, 0, 0, 0, 0], &[B, CC, D, SAMP], verse); // intro: hats, the organ, the breath and the first pieces of the voice
    scene(p, 1, [0, 0, 0, 0, 0, 0, 0, 0], &[D, SAMP, F, H], verse); // verse: two-step, the bass and the organ
    scene(p, 2, [2, 1, 1, 0, 0, 0, 0, 1], &[D, F, SAMP], hook); // hook: the voice answers a busier bass
    scene(p, 3, [0, 0, 0, 0, 0, 0, 0, 0], &[D, F], verse); // the verse again, with the chops
    scene(p, 4, [3, 0, 0, 0, 1, 0, 1, 2], &[B, CC, D, SAMP], h(&[3, 4, 5, 6])); // break: the voice sings the whole phrase over long chords that climb
    scene(p, 5, [4, 0, 0, 0, 1, 0, 1, 2], &[B, CC, D], h(&[5, 4])); // build: a snare roll under it
    scene(p, 6, [5, 1, 1, 0, 0, 0, 0, 1], &[SAMP], hook); // the last hook
    scene(p, 8, [5, 1, 1, 0, 0, 0, 0, 1], &[], h(&[5, 6, 0, 4])); // and everything, over Dbmaj7, Eb7, Fm7 and Cm7
    scene(p, 7, [1, 0, 0, 0, 0, 0, 0, 0], &[CC, D, SAMP], verse); // outro
    balance(p, GARAGE_MIX);
    finish(p, &[(0, 8), (1, 8), (2, 8), (3, 8), (4, 8), (5, 4), (6, 8), (8, 8), (7, 8)], verse);
}

/// Dnb at 174: A liquid drum & bass song (80 bars, about 1:50) in E minor: a two-step break (the kick on one and the "and" of three, the
/// snare on two and four with ghost notes) that changes in every bar of eight; a reese (the bass's growl with an LFO on its index); wide
/// chords (pad) with a chorus; a melody on the resonator's harp in an echo; voices from the sampler; shimmer from the granular. Em7,
/// Cmaj7, Gmaj7, D7. Its moment: a theme for strings (bow) comes in over the intro and answers itself when the break rolls in; then
/// everything stops, the strings are alone and build each chord one bow at a time, and the drop falls.
fn dnb_song(p: &mut Project) {
    const F: usize = 5;
    const G: usize = MACRO;
    p.bpm = 174.0;
    p.swing = 0.5;
    let h = |d: &[u8]| brain(4, Scale::Minor, ChordKind::Seventh, d);
    let every = |n: u8| C::Every { n, of: 2 };
    let bass = &mut p.tracks[CC];
    bass.brain_link = true;
    bass.lfo = Lfo { shape: LfoShape::Triangle, rate: 70, depth: 110, target: 3, sync: 0 };
    bass.fx = TrackFx { kind: FxKind::Drive, a: 235, b: 170, c: 225 }; // the reese growls
    p.tracks[D].brain_link = true;
    p.tracks[D].fx = TrackFx { kind: FxKind::Delay, a: 170, b: 130, c: 120 };
    p.tracks[SAMP].brain_link = true;
    p.tracks[SAMP].fx = TrackFx { kind: FxKind::Reverb, a: 200, b: 160, c: 100 };
    p.tracks[F].brain_link = true;
    p.tracks[F].fx = TrackFx { kind: FxKind::Reverb, a: 210, b: 170, c: 110 };
    let pad = &mut p.tracks[G];
    pad.brain_link = true;
    pad.players = Players { mode: PlayMode::Chord, chord: ChordType::Brain, speed: 0, octaves: 1 };
    pad.fx = TrackFx { kind: FxKind::Chorus, a: 80, b: 140, c: 128 };
    p.tracks[H].fx = TrackFx { kind: FxKind::Reverb, a: 220, b: 140, c: 100 };
    p.tracks[H].send_b = 30;
    // ---- A, the kit ----
    pattern(p, A, 0); // the break
    p.tracks[A].kit = true;
    for s in (0..16).step_by(2) {
        hits(&mut p.tracks[A].steps, &[(s, CHAT, if s % 4 == 0 { 80 } else { 60 })]);
    }
    hits(&mut p.tracks[A].steps, &[(4, SNARE, 120), (12, SNARE, 118), (7, SNARE, 40), (9, SNARE, 35), (15, SNARE, 45), (13, CHAT, 35), (3, CHAT, 30)]);
    p.tracks[A].steps[9].components.push(every(2));
    pattern(p, A, 1); // intro: a ride of hats
    p.tracks[A].kit = true;
    for s in 0..16 {
        hits(&mut p.tracks[A].steps, &[(s, CHAT, [55, 25, 45, 30][s % 4])]);
    }
    pattern(p, A, 2); // the drop: the break with an open hat and a crash
    p.tracks[A].kit = true;
    for s in (0..16).step_by(2) {
        hits(&mut p.tracks[A].steps, &[(s, CHAT, if s % 4 == 0 { 85 } else { 62 })]);
    }
    hits(&mut p.tracks[A].steps, &[(0, CRASH, 95), (4, SNARE, 122), (12, SNARE, 120), (7, SNARE, 42), (10, OHAT, 70), (15, SNARE, 48), (13, CHAT, 35), (3, CHAT, 30)]);
    p.tracks[A].steps[0].components.push(C::Every { n: 1, of: 4 });
    pattern(p, A, 3); // build: snares on every sixteenth
    p.tracks[A].kit = true;
    for s in 0..16 {
        hits(&mut p.tracks[A].steps, &[(s, SNARE, 40 + 5 * s as u8)]);
    }
    pattern(p, A, 4); // break: a soft ride
    p.tracks[A].kit = true;
    for s in (0..16).step_by(2) {
        hits(&mut p.tracks[A].steps, &[(s, CHAT, 35)]);
    }
    hits(&mut p.tracks[A].steps, &[(12, RIM, 40)]);
    // ---- B, the kick: one and the "and" of three ----
    pattern(p, B, 0);
    notes(&mut p.tracks[B].steps, &[(0, 36, 120, 50), (10, 36, 110, 50)]);
    pattern(p, B, 1); // the drop: one more, every second bar
    notes(&mut p.tracks[B].steps, &[(0, 36, 120, 50), (10, 36, 110, 50), (11, 36, 80, 50)]);
    p.tracks[B].steps[11].components.push(every(2));
    // ---- C, the reese: the root held, a move at the end of the bar ----
    pattern(p, CC, 0);
    notes(&mut p.tracks[CC].steps, &[(0, 36, 110, 100), (10, 36, 100, 100), (14, 43, 90, 60)]);
    p.tracks[CC].steps[0].components.push(C::Hold(8));
    p.tracks[CC].steps[10].components.push(C::Hold(3));
    // ---- G, the pad: an open chord for the bar ----
    pattern(p, G, 0);
    notes(&mut p.tracks[G].steps, &[(0, 60, 85, 100)]);
    p.tracks[G].steps[0].components.push(C::Hold(15));
    // ---- D, the melody: a phrase that answers itself every second bar ----
    pattern(p, D, 0);
    notes(&mut p.tracks[D].steps, &[(0, 79, 95, 60), (3, 76, 80, 50), (6, 72, 85, 60), (10, 74, 75, 50), (12, 76, 90, 60), (14, 79, 70, 40)]);
    p.tracks[D].steps[3].components.push(every(1));
    p.tracks[D].steps[10].components.push(every(2));
    pattern(p, D, 1); // the intro and the break: slow
    notes(&mut p.tracks[D].steps, &[(0, 76, 80, 100), (8, 79, 70, 100)]);
    p.tracks[D].steps[0].components.push(C::Hold(5));
    p.tracks[D].steps[8].components.push(C::Hold(5));
    // ---- E, voices: two long notes ----
    pattern(p, SAMP, 0);
    notes(&mut p.tracks[SAMP].steps, &[(0, 72, 80, 100), (8, 76, 70, 100)]);
    p.tracks[SAMP].steps[0].components.push(C::Hold(7));
    p.tracks[SAMP].steps[8].components.push(C::Hold(7));
    // ---- F, shimmer: the granular's bells, high, held ----
    pattern(p, F, 0);
    notes(&mut p.tracks[F].steps, &[(0, 72, 85, 100)]);
    p.tracks[F].steps[0].components.push(C::Hold(15));
    // ---- H, the strings: the theme of the piece, four bars over Em, C, G and D, and its answer; and, alone, chords that a bow at a time builds ----
    phrase(p, H, 0, &[(0, 12, 76, 88), (12, 4, 74, 78), (16, 12, 72, 90), (28, 4, 74, 82), (32, 12, 71, 92), (44, 4, 67, 80), (48, 16, 69, 94)]);
    phrase(p, H, 1, &[(0, 12, 76, 98), (12, 4, 79, 92), (16, 14, 79, 106), (32, 12, 83, 116), (44, 4, 81, 98), (48, 10, 81, 108), (58, 6, 78, 96)]);
    let stack: [[u8; 4]; 4] = [[52, 59, 67, 76], [48, 60, 67, 79], [55, 62, 71, 83], [50, 66, 72, 81]];
    let alone: Vec<(usize, usize, u8, u8)> = (0..16).filter(|&k| k < 15).map(|k| (k * 4, 16 - k % 4 * 4, stack[k / 4][k % 4], 80 + 2 * k as u8)).collect();
    phrase(p, H, 2, &alone);
    // the fourth bar of the drop turns round
    pattern(p, A, 2);
    for (s, lanes, v) in [(9, SNARE, 70), (11, SNARE, 92), (14, SNARE | OHAT, 110)] {
        p.tracks[A].steps[s] = Step { lanes, active: true, velocity: v, ..Step::default() };
        p.tracks[A].steps[s].components.push(C::Every { n: 4, of: 4 });
    }
    turns(p, 0, &[(1, RIM, 46, 4, 8), (3, CHAT, 34, 1, 2), (5, SNARE, 38, 6, 8), (11, RIM, 52, 3, 4)]);
    turns(p, 2, &[(1, RIM, 50, 4, 8), (3, CHAT, 36, 1, 2), (5, SNARE, 42, 6, 8), (13, SNARE, 40, 3, 4)]);
    // ---- the scenes ----
    let prog = h(&[0, 5, 2, 6]); // Em7, Cmaj7, Gmaj7, D7
    //                      A  B  C  D  E  F  G  H
    scene(p, 0, [1, 0, 0, 1, 0, 0, 0, 0], &[A, B, CC, SAMP, H], prog); // intro: the pad, the shimmer and the slow melody
    scene(p, 8, [1, 0, 0, 1, 0, 0, 0, 0], &[B, CC, SAMP], prog); // the ride and the strings, the theme
    scene(p, 1, [0, 0, 0, 1, 0, 0, 0, 1], &[CC, SAMP], prog); // the break rolls in, without the bass; the theme answers
    scene(p, 2, [0, 0, 0, 0, 0, 0, 0, 2], &[A, B, CC, D, SAMP, F, G], prog); // everything stops: the strings alone
    scene(p, 3, [2, 1, 0, 0, 0, 0, 0, 0], &[SAMP, H], prog); // and the drop falls: the reese, the melody
    scene(p, 9, [2, 1, 0, 0, 0, 0, 0, 1], &[SAMP, D], prog); // with the strings over it
    scene(p, 4, [4, 0, 0, 1, 0, 0, 0, 0], &[B, CC, H], prog); // break: the voices, the slow melody, a soft ride
    scene(p, 5, [3, 0, 0, 1, 0, 0, 0, 2], &[B, CC, SAMP], h(&[0, 5, 2, 6])); // build: a snare roll under the strings
    scene(p, 6, [2, 1, 0, 0, 0, 0, 0, 1], &[], prog); // the drop again, with everything
    scene(p, 10, [2, 1, 0, 0, 0, 0, 0, 0], &[], h(&[5, 6, 0, 2])); // and over Cmaj7, D7, Em7, Gmaj7
    scene(p, 7, [1, 0, 0, 1, 0, 0, 0, 0], &[B, CC, SAMP], prog); // outro
    balance(p, DNB_MIX);
    finish(p, &[(0, 8), (8, 8), (1, 8), (2, 4), (3, 8), (9, 8), (4, 8), (5, 4), (6, 8), (10, 8), (7, 8)], prog);
}

/// Trance at 138: An uplifting trance song (80 bars, about 2:20) in A minor on Am, F, C, G: the bass gallops in with a sixteenth arpeggio
/// (the resonator's nylon), the chords are held, a long breakdown where the lead is heard slowly and then whole, a build, the drop. Its
/// moment: the real supersaw: one pad plays the chords cut in sixteenths (the trance gate) with the filter open, ducking on every beat,
/// and a second pad sings the melody, which climbs in its answer; the build goes up through Dm, Em, F and G with the riser and leaves two
/// beats of nothing; and the last drop is a tone higher, in B minor.
fn trance_song(p: &mut Project) {
    const F: usize = 5;
    const G: usize = MACRO;
    p.bpm = 138.0;
    p.swing = 0.5;
    let every = |n: u8| C::Every { n, of: 2 };
    p.tracks[CC].brain_link = true;
    p.tracks[D].brain_link = true;
    p.tracks[D].fx = TrackFx { kind: FxKind::Phaser, a: 30, b: 220, c: 190 }; // the arpeggio turns slowly, about one sweep in twelve seconds
    p.tracks[D].send_a = 60;
    let pad = &mut p.tracks[SAMP];
    pad.brain_link = true;
    pad.players = Players { mode: PlayMode::Chord, chord: ChordType::Brain, speed: 0, octaves: 1 };
    pad.fx = TrackFx { kind: FxKind::Reverb, a: 190, b: 150, c: 70 };
    pad.lfo2 = Lfo { shape: LfoShape::Triangle, rate: 0, depth: 90, target: 1, sync: 5 }; // it ducks on every beat, as if the kick pushed it
    p.tracks[F].brain_link = true;
    p.tracks[F].fx = TrackFx { kind: FxKind::Reverb, a: 210, b: 170, c: 110 };
    let lead = &mut p.tracks[G];
    lead.fx = TrackFx { kind: FxKind::Delay, a: 170, b: 120, c: 110 };
    // ---- A, the kit ----
    let groove = |p: &mut Project| {
        for s in 0..16 {
            hits(&mut p.tracks[A].steps, &[(s, if s % 4 == 2 { OHAT } else { CHAT }, [60, 35, 90, 45][s % 4])]);
        }
        hits(&mut p.tracks[A].steps, &[(4, CLAP, 105), (12, CLAP, 105)]);
    };
    pattern(p, A, 0); // the groove
    p.tracks[A].kit = true;
    groove(p);
    pattern(p, A, 1); // intro: only the open hats
    p.tracks[A].kit = true;
    hits(&mut p.tracks[A].steps, &[(2, OHAT, 70), (6, OHAT, 70), (10, OHAT, 70), (14, OHAT, 75)]);
    pattern(p, A, 2); // breakdown: nothing but a soft ride on the beats
    p.tracks[A].kit = true;
    hits(&mut p.tracks[A].steps, &[(0, CHAT, 30), (4, CHAT, 30), (8, CHAT, 30), (12, CHAT, 30)]);
    pattern(p, A, 3); // build: a snare on every eighth, louder
    p.tracks[A].kit = true;
    for s in (0..16).step_by(2) {
        hits(&mut p.tracks[A].steps, &[(s, SNARE, 50 + 7 * s as u8)]);
    }
    pattern(p, A, 4); // build, end: on every sixteenth, with a stutter at the end
    p.tracks[A].kit = true;
    for s in 0..16 {
        hits(&mut p.tracks[A].steps, &[(s, SNARE, 60 + 4 * s as u8)]);
    }
    p.tracks[A].steps[14].components.push(C::Ratchet(2));
    p.tracks[A].steps[15].components.push(C::Ratchet(2));
    pattern(p, A, 5); // drop: a crash
    p.tracks[A].kit = true;
    groove(p);
    hits(&mut p.tracks[A].steps, &[(0, CRASH, 110)]);
    p.tracks[A].steps[0].components.push(C::Every { n: 1, of: 4 });
    // ---- B, the kick ----
    pattern(p, B, 0);
    notes(&mut p.tracks[B].steps, &[(0, 36, 120, 50), (4, 36, 115, 50), (8, 36, 118, 50), (12, 36, 115, 50)]);
    // ---- C, the bass: the gallop ----
    pattern(p, CC, 0);
    for s in [2, 3, 6, 7, 10, 11, 14, 15] {
        notes(&mut p.tracks[CC].steps, &[(s, 36, if s % 2 == 0 { 105 } else { 75 }, 35)]);
    }
    notes(&mut p.tracks[CC].steps, &[(15, 48, 80, 30)]);
    p.tracks[CC].steps[15].components.push(every(2));
    // ---- D, the arpeggio: sixteenths on the chord ----
    let arp = [60, 64, 67, 72, 76, 72, 67, 64, 60, 64, 67, 72, 79, 76, 72, 67];
    pattern(p, D, 0);
    for (s, &n) in arp.iter().enumerate() {
        notes(&mut p.tracks[D].steps, &[(s, n, if s % 4 == 0 { 100 } else { 70 }, 40)]);
    }
    // ---- G, the lead, a supersaw on its own: the melody (over Am, F, C, G) and its answer, which climbs; and, slow, in the breakdown ----
    let tune = [(0, 6, 76, 112), (6, 2, 74, 88), (8, 4, 72, 100), (12, 4, 76, 98), (16, 8, 81, 118), (24, 4, 79, 98), (28, 4, 77, 94), (32, 6, 79, 112), (38, 2, 77, 86), (40, 4, 76, 100), (44, 4, 72, 94), (48, 8, 74, 110), (56, 4, 71, 94), (60, 4, 74, 98)];
    let answer = [(0, 6, 76, 112), (6, 2, 79, 92), (8, 4, 81, 108), (12, 4, 84, 112), (16, 8, 84, 120), (24, 4, 81, 100), (28, 4, 79, 96), (32, 8, 79, 112), (40, 4, 84, 110), (44, 4, 83, 104), (48, 10, 86, 122), (58, 2, 84, 96), (60, 4, 83, 106)];
    phrase(p, G, 0, &tune);
    phrase(p, G, 1, &[(0, 14, 76, 80), (16, 12, 77, 84), (28, 4, 76, 74), (32, 14, 79, 90), (48, 14, 74, 84)]);
    phrase(p, G, 2, &answer);
    let up = |list: &[(usize, usize, u8, u8)]| -> Vec<(usize, usize, u8, u8)> { list.iter().map(|&(a, l, n, v)| (a, l, n + 2, v)).collect() };
    phrase(p, G, 3, &up(&tune)); // the last drop, a tone higher
    phrase(p, G, 4, &up(&answer));
    // ---- H, the riser: up on the fifth of the key for four bars, and down on the drop ----
    climb_and_fall(p, H, 52, 247);
    p.tracks[H].fx = TrackFx { kind: FxKind::Reverb, a: 220, b: 150, c: 110 };
    // ---- E, the pad: held for the bar; gated on every sixteenth ----
    pattern(p, SAMP, 0);
    notes(&mut p.tracks[SAMP].steps, &[(0, 60, 84, 95)]);
    p.tracks[SAMP].steps[0].components.push(C::Hold(15));
    pattern(p, SAMP, 1);
    for s in 0..16 {
        notes(&mut p.tracks[SAMP].steps, &[(s, 60, [112, 70, 96, 78][s % 4], 60)]);
        lock(&mut p.tracks[SAMP].steps[s], 2, [215, 180, 200, 190][s % 4]); // CUTOFF: open
    }
    opening(p, SAMP, 2, (70, 118), 2, 90, 225, 14); // the build: four chords a beat while the filter opens, and two beats of nothing
    for s in 0..14 {
        p.tracks[SAMP].steps[s].components.push(C::Ratchet(4));
    }
    pattern(p, A, 6); // the same end for the snares: one, two and four a beat, and two beats of nothing
    p.tracks[A].kit = true;
    p.tracks[A].division = Division::Quarter;
    for s in 0..14 {
        hits(&mut p.tracks[A].steps, &[(s, SNARE | CLAP, 64 + 4 * s as u8)]);
        p.tracks[A].steps[s].components.push(C::Ratchet([2, 2, 4, 4][s / 4]));
    }
    // ---- F, air: the bells, high, held ----
    pattern(p, F, 0);
    notes(&mut p.tracks[F].steps, &[(0, 72, 85, 100)]);
    p.tracks[F].steps[0].components.push(C::Hold(15));
    // no two bars of the groove in a row are the same, and the eighth has a stumble
    for index in [0, 5] {
        turns(p, index, &[(1, CHAT, 42, 1, 2), (5, CHAT | RIM, 50, 3, 4), (9, CHAT, 48, 2, 4), (13, CHAT | TOM, 78, 8, 8), (15, CLAP, 84, 4, 8)]);
    }
    // ---- the scenes ----
    let t = |key: u8, d: &[u8]| brain(key, Scale::Minor, ChordKind::Triad, d);
    let prog = t(9, &[0, 5, 2, 6]); // Am, F, C, G
    let last = t(11, &[0, 5, 2, 6]); // and a tone higher: Bm, G, D, A
    //                      A  B  C  D  E  F  G  H
    scene(p, 0, [1, 0, 0, 0, 0, 0, 0, 0], &[CC, D, SAMP, F, G, H], t(9, &[0])); // intro: kick and open hats
    scene(p, 1, [0, 0, 0, 0, 0, 0, 0, 2], &[SAMP, F, G], prog); // the bass gallops in with the arpeggio, the chords move
    scene(p, 2, [0, 0, 0, 0, 0, 0, 0, 0], &[F, G, H], prog); // main: the pad held; the lead is kept for the breakdown and the drop
    scene(p, 3, [2, 0, 0, 0, 0, 0, 1, 2], &[A, B, CC, D], prog); // breakdown: the pad, the air and the lead, slow
    scene(p, 4, [2, 0, 0, 0, 0, 0, 0, 0], &[B, CC, H], prog); // the melody, whole, with the arpeggio and no drums
    scene(p, 5, [3, 0, 0, 0, 1, 0, 1, 0], &[B, CC, H], t(9, &[5, 6])); // build: the snare on eighths, the chords cut in sixteenths
    scene(p, 6, [6, 0, 0, 0, 2, 0, 0, 1], &[B, CC, D, F, G], t(9, &[3, 4, 5, 6])); // and up: Dm, Em, F, G, the filter, the riser, and nothing for two beats
    scene(p, 7, [5, 0, 0, 0, 1, 0, 0, 2], &[], prog); // drop: everything, the supersaw and the melody
    scene(p, 8, [5, 0, 0, 0, 1, 0, 2, 0], &[H], prog); // its answer
    scene(p, 9, [5, 0, 0, 0, 1, 0, 3, 2], &[], last); // the last one, a tone higher
    scene(p, 10, [5, 0, 0, 0, 1, 0, 4, 0], &[H], last);
    scene(p, 11, [1, 0, 0, 0, 0, 0, 1, 2], &[SAMP, G], last); // outro
    balance(p, TRANCE_MIX);
    finish(p, &[(0, 8), (1, 8), (2, 8), (3, 8), (4, 8), (5, 4), (6, 4), (7, 4), (8, 4), (7, 4), (8, 4), (9, 4), (10, 4), (11, 8)], t(9, &[0]));
}

/// Notes on a quarter-note pattern (sixteen steps are four bars): (sixteenth, length in sixteenths, note, velocity), at most one note in a
/// beat. A note that is not on the beat is a step that is late, so a phrase of four bars is as free as if it were played.
fn phrase(p: &mut Project, track: usize, index: u8, list: &[(usize, usize, u8, u8)]) {
    pattern(p, track, index);
    p.tracks[track].division = Division::Quarter;
    for &(at, len, note, velocity) in list {
        let step = &mut p.tracks[track].steps[at / 4];
        let hold = (len - 1) / 4;
        *step = Step::on(note);
        step.velocity = velocity;
        step.gate = ((len - hold * 4) * 25) as u8;
        if hold > 0 {
            step.components.push(C::Hold(hold as u8));
        }
        if at % 4 > 0 {
            step.components.push(C::Delay((at % 4 * 24) as u8));
        }
    }
}

/// A phrase of four bars on a pattern of sixteenths, so that it swings as the rest does: (bar 1 to 4, sixteenth, length in sixteenths, note,
/// velocity). A step plays in its bar only (`Every`), so each place of the bar can be used once.
fn solo(p: &mut Project, track: usize, index: u8, list: &[(u8, usize, u8, u8, u8)]) {
    pattern(p, track, index);
    for &(bar, at, len, note, velocity) in list {
        let step = &mut p.tracks[track].steps[at];
        debug_assert!(!step.active, "sixteenth {at} is taken");
        *step = Step::on(note);
        step.velocity = velocity;
        step.gate = 92;
        step.components.push(C::Every { n: bar, of: 4 });
        if len > 1 {
            step.components.push(C::Hold(len - 1));
        }
    }
}

/// Chords that a track with a chord player holds or repeats on every beat of four bars while a knob goes from one value to another.
fn opening(p: &mut Project, track: usize, index: u8, velocity: (u8, u8), knob: u8, from: u8, to: u8, beats: usize) {
    pattern(p, track, index);
    p.tracks[track].division = Division::Quarter;
    let along = |a: u8, b: u8, s: usize| (a as f32 + (b as f32 - a as f32) * s as f32 / 15.0) as u8;
    for s in 0..beats {
        notes(&mut p.tracks[track].steps, &[(s, 60, along(velocity.0, velocity.1, s), 95)]);
        lock(&mut p.tracks[track].steps[s], knob, along(from, to, s));
    }
}

/// What a groove changes from bar to bar: (sixteenth, sounds, velocity, the bar it comes in, of how many). It takes the step for itself.
fn turns(p: &mut Project, index: u8, list: &[(usize, u8, u8, u8, u8)]) {
    pattern(p, A, index);
    for &(s, lanes, velocity, n, of) in list {
        p.tracks[A].steps[s] = Step { lanes, active: true, velocity, ..Step::default() };
        p.tracks[A].steps[s].components.push(C::Every { n, of });
    }
}

/// A climb of the riser over four bars (a note of the key, and how long it takes as a lock on its TIME), and its fall.
fn climb_and_fall(p: &mut Project, track: usize, note: u8, time: u8) {
    pattern(p, track, 1);
    p.tracks[track].division = Division::Quarter;
    notes(&mut p.tracks[track].steps, &[(0, note, 108, 100)]);
    lock(&mut p.tracks[track].steps[0], 1, time);
    pattern(p, track, 2);
    p.tracks[track].division = Division::Quarter;
    notes(&mut p.tracks[track].steps, &[(0, note, 108, 100)]);
    lock(&mut p.tracks[track].steps[0], 0, 255);
    lock(&mut p.tracks[track].steps[0], 1, 200);
}

/// The levels of the tracks, as a share of the one they have.
fn balance(p: &mut Project, shares: [f32; 8]) {
    for (track, share) in p.tracks.iter_mut().zip(shares) {
        track.level = (track.level as f32 * share).min(127.0) as u8;
    }
}

/// The track of the last instrument: in the eight styles, where the instrument that makes the moment of the piece is.
const H: usize = 7;

/// A progression of chords, each as long as it says: (degree, kind, bars).
fn chords(key: u8, list: &[(u8, ChordKind, u8)]) -> Brain {
    let mut b = Brain { key, scale: Scale::Minor, mode: BrainMode::Scale, ..Brain::default() };
    for (slot, &(degree, kind, bars)) in b.progression.iter_mut().zip(list) {
        *slot = ChordSlot { degree, kind, length: 16 * bars };
    }
    b.len = list.len() as u8;
    b
}

/// Daybreak, the piece made only with the new instruments (2026-12-19): a melodic song of 76 bars at 126 in A minor whose last chorus goes
/// up a tone, to B minor. The tracks: A the kit (the new instruments make no percussion), B keys (tines, and an organ in the last chorus),
/// C an acid as the sub bass, D a pad as an arpeggio that runs over two octaves of the chord while its filter opens, E a pad that holds
/// the chords and then breaks them up, F the voice, which sings the melody (each note has its vowel) and, in the breakdown, builds each
/// chord one voice at a time, G the riser (its tone is a note of the key) and H the acid line.
///
/// Two things keep it in tune and moving. Every chord is the Brain's own (`ChordType::Brain`), never a fixed chord type, which would put a
/// minor third on a major chord; a test checks that every note of the song is in its key. And no section is another one again: there are
/// sixteen scenes for sixteen steps of the song, the phrases are four bars long and the short patterns change from one time to the next.
fn daybreak_song(p: &mut Project) {
    use ChordKind::{Seventh, Sus2, Sus4, Triad};
    const KEYS: usize = B;
    const SUB: usize = CC;
    const ARP: usize = D;
    const PAD: usize = 4;
    const VOICE: usize = 5;
    const RISER: usize = 6;
    const ACID: usize = 7;
    p.bpm = 126.0;
    p.swing = 0.5;
    let every = |n: u8, of: u8| C::Every { n, of };
    for t in [SUB, ARP, PAD, ACID] {
        p.tracks[t].brain_link = true;
    }
    // the sounds round the notes
    p.tracks[KEYS].fx = TrackFx { kind: FxKind::Delay, a: 140, b: 130, c: 100 };
    p.tracks[KEYS].send_b = 45;
    p.tracks[KEYS].pan = 76;
    p.tracks[ARP].players = Players { mode: PlayMode::UpDown, chord: ChordType::Brain, speed: 2, octaves: 2 };
    p.tracks[ARP].fx = TrackFx { kind: FxKind::Delay, a: 110, b: 120, c: 80 };
    p.tracks[ARP].pan = 50;
    p.tracks[PAD].players = Players { mode: PlayMode::Chord, chord: ChordType::Brain, speed: 0, octaves: 1 };
    p.tracks[PAD].fx = TrackFx { kind: FxKind::Chorus, a: 70, b: 110, c: 90 };
    p.tracks[PAD].send_b = 50;
    p.tracks[PAD].lfo = Lfo { shape: LfoShape::Sine, rate: 0, depth: 70, target: 4, sync: 1 }; // its filter breathes over four bars
    p.tracks[PAD].lfo2 = Lfo { shape: LfoShape::Triangle, rate: 0, depth: 120, target: 1, sync: 5 }; // and it ducks on every beat
    p.tracks[VOICE].fx = TrackFx { kind: FxKind::Reverb, a: 200, b: 150, c: 95 };
    p.tracks[VOICE].send_a = 35;
    p.tracks[RISER].fx = TrackFx { kind: FxKind::Reverb, a: 220, b: 150, c: 110 };
    p.tracks[ACID].fx = TrackFx { kind: FxKind::Delay, a: 120, b: 100, c: 60 };
    p.tracks[ACID].lfo = Lfo { shape: LfoShape::Triangle, rate: 0, depth: 90, target: 4, sync: 2 }; // RESONANCE over two bars
    p.tracks[ACID].pan = 74;

    // ---- A, the kit ----
    let kit = |p: &mut Project, index: u8, list: &[(usize, u8, u8)]| {
        pattern(p, A, index);
        p.tracks[A].kit = true;
        hits(&mut p.tracks[A].steps, list);
    };
    // 0, the groove: ghost notes that come and go, and a fill of toms in every fourth bar
    kit(p, 0, &[(0, KICK, 118), (2, OHAT, 70), (3, RIM, 50), (4, KICK | CLAP, 114), (5, CHAT, 40), (6, OHAT, 76), (7, RIM, 62), (8, KICK, 116), (9, CHAT, 45), (10, OHAT, 72), (11, CHAT, 38), (12, KICK | CLAP, 116), (13, TOM, 70), (14, OHAT, 80), (15, TOM, 92)]);
    for (s, c) in [(3, every(2, 4)), (7, every(1, 2)), (9, C::Chance(70)), (11, every(2, 2)), (13, every(4, 4)), (15, every(4, 4)), (15, C::Ratchet(2))] {
        p.tracks[A].steps[s].components.push(c);
    }
    // 1, before the kick comes: hats and rims
    kit(p, 1, &[(0, CHAT, 60), (2, CHAT, 34), (3, RIM, 55), (4, CHAT, 66), (6, OHAT, 46), (7, CHAT, 30), (8, CHAT, 60), (10, RIM, 60), (11, CHAT, 36), (12, CHAT, 70), (14, OHAT, 50), (15, RIM, 48)]);
    for (s, c) in [(3, every(1, 2)), (7, C::Chance(60)), (11, every(2, 2)), (15, every(2, 2)), (12, C::Ratchet(2)), (12, every(4, 4))] {
        p.tracks[A].steps[s].components.push(c);
    }
    // 2, the breakdown: almost nothing
    kit(p, 2, &[(4, RIM, 34), (7, CHAT, 26), (11, RIM, 40), (14, CHAT, 30)]);
    for (s, c) in [(4, every(1, 2)), (7, C::Chance(55)), (11, every(2, 2)), (14, C::Chance(70))] {
        p.tracks[A].steps[s].components.push(c);
    }
    // 3, the build, four bars: claps on the beat that double, and double again, and the last beat empty
    kit(p, 3, &[]);
    p.tracks[A].division = Division::Quarter;
    for s in 0..15usize {
        hits(&mut p.tracks[A].steps, &[(s, if s < 8 { KICK | CLAP } else { SNARE | CLAP }, 58 + 4 * s as u8)]);
        let roll = [1, 1, 2, 4][s / 4];
        if roll > 1 {
            p.tracks[A].steps[s].components.push(C::Ratchet(roll));
        }
    }
    // 4, the chorus: the kick never leaves, the hats run, the claps answer
    kit(p, 4, &[(0, KICK, 122), (1, CHAT, 48), (2, OHAT, 88), (3, CHAT, 60), (4, KICK | CLAP, 120), (5, CHAT, 44), (6, OHAT, 92), (7, CHAT, 66), (8, KICK, 120), (9, CHAT, 48), (10, OHAT, 88), (11, RIM, 72), (12, KICK | CLAP, 120), (13, CHAT, 46), (14, OHAT, 96), (15, CLAP, 80)]);
    for (s, c) in [(11, every(2, 2)), (15, every(4, 4)), (15, C::Ratchet(3)), (7, C::Ratchet(2)), (7, every(3, 4))] {
        p.tracks[A].steps[s].components.push(c);
    }
    // 5, the last chorus: the same drive with a second kick and toms that roll into the next bar
    kit(p, 5, &[(0, KICK, 124), (1, CHAT, 56), (2, OHAT, 92), (3, CHAT, 70), (4, KICK | CLAP, 122), (5, RIM, 66), (6, OHAT, 96), (7, KICK, 84), (8, KICK, 122), (9, CHAT, 56), (10, OHAT, 92), (11, TOM, 84), (12, KICK | CLAP, 122), (13, TOM, 92), (14, OHAT, 100), (15, TOM, 104)]);
    for (s, c) in [(5, every(1, 2)), (7, every(2, 2)), (11, every(2, 4)), (13, every(4, 4)), (15, every(2, 2)), (15, C::Ratchet(2))] {
        p.tracks[A].steps[s].components.push(c);
    }

    // ---- F, the voice: the melody. Each note has its vowel (0 a, 64 e, 128 i, 191 o, 255 u) ----
    let sing = |p: &mut Project, index: u8, up: u8, list: &[(usize, usize, u8, u8)], vowels: &[u8]| {
        let notes: Vec<_> = list.iter().map(|&(a, l, n, v)| (a, l, n + up, v)).collect();
        phrase(p, VOICE, index, &notes);
        for (&(at, ..), &vowel) in list.iter().zip(vowels) {
            lock(&mut p.tracks[VOICE].steps[at / 4], 0, vowel);
        }
    };
    // the first half of the melody (over F, G, Em, Am) and its answer (over Dm, Em, F, G), which climbs to the top note
    let first = [(0, 6, 76, 112), (6, 2, 74, 88), (8, 6, 72, 104), (14, 2, 74, 86), (16, 6, 74, 110), (22, 2, 71, 84), (24, 6, 67, 100), (30, 2, 69, 88), (32, 6, 71, 106), (38, 2, 74, 92), (40, 6, 79, 118), (46, 2, 76, 92), (48, 8, 76, 112), (56, 4, 72, 94), (60, 4, 74, 98)];
    let answer = [(0, 6, 77, 112), (6, 2, 76, 88), (8, 6, 74, 104), (14, 2, 72, 86), (16, 6, 74, 108), (22, 2, 76, 92), (24, 8, 79, 116), (32, 6, 81, 122), (38, 2, 79, 94), (40, 6, 76, 106), (46, 2, 72, 90), (48, 8, 74, 112), (56, 4, 71, 96), (60, 4, 74, 102)];
    let open = [0, 64, 191, 64, 0, 191, 230, 191, 0, 64, 0, 64, 20, 191, 64];
    // 0, the first call: a few words, with room round them
    sing(p, 0, 0, &[(8, 6, 76, 90), (14, 2, 74, 76), (24, 8, 71, 86), (40, 6, 72, 92), (46, 2, 74, 78), (56, 7, 74, 90)], &[191, 64, 230, 0, 64, 191]);
    sing(p, 1, 0, &first, &open);
    sing(p, 2, 0, &answer, &open);
    sing(p, 3, 2, &first, &open);
    sing(p, 4, 2, &answer, &open);
    // 5 and 6, the choir of the breakdown: one voice more on every beat, until the chord is whole, as the mouth opens
    let mouth = [255, 215, 150, 30];
    let choir = |bars: [[u8; 4]; 4]| -> Vec<(usize, usize, u8, u8)> { (0..16).map(|k| (k * 4, 15 - k % 4 * 4, bars[k / 4][k % 4], 72 + 8 * (k % 4) as u8)).collect() };
    let vowels: Vec<u8> = (0..16).map(|k| mouth[k % 4]).collect();
    sing(p, 5, 0, &choir([[65, 69, 72, 76], [67, 71, 74, 79], [64, 67, 71, 74], [64, 69, 72, 76]]), &vowels);
    sing(p, 6, 0, &choir([[62, 69, 72, 77], [64, 67, 74, 79], [65, 72, 76, 81], [62, 67, 71, 74]]), &vowels);
    for index in [5, 6] {
        pattern(p, VOICE, index);
        for s in 0..16 {
            lock(&mut p.tracks[VOICE].steps[s], 7, 15); // four voices are one choir, not four soloists
        }
    }
    // 7, far away, in the first bars: two long notes, and others the second time
    sing(p, 7, 0, &[(0, 14, 76, 60), (20, 10, 74, 56), (32, 14, 72, 62), (52, 10, 67, 58)], &[255, 230, 255, 191]);
    // 8, the last word
    sing(p, 8, 2, &[(0, 8, 76, 92), (8, 8, 72, 84), (16, 14, 74, 88), (32, 8, 71, 74), (40, 20, 69, 80)], &[0, 64, 191, 230, 255]);

    // ---- B, the tines ----
    let eighths = |p: &mut Project, index: u8, up: u8, list: &[(usize, u8, u8, C)]| {
        pattern(p, KEYS, index);
        p.tracks[KEYS].division = Division::Eighth;
        for &(s, n, v, c) in list {
            notes(&mut p.tracks[KEYS].steps, &[(s, n + up, v, 90)]);
            p.tracks[KEYS].steps[s].components.push(c);
        }
    };
    // 0, the motif that opens it: two bars that are never the same two
    let motif = [(0, 76, 96, C::None), (2, 79, 78, every(1, 2)), (3, 74, 84, C::None), (4, 84, 70, every(3, 4)), (5, 72, 88, C::None), (6, 81, 80, every(2, 2)), (8, 76, 92, C::None), (10, 74, 76, every(1, 2)), (11, 67, 84, C::None), (12, 88, 66, every(4, 4)), (13, 72, 82, every(2, 2)), (14, 79, 74, every(1, 4)), (15, 81, 64, every(4, 4))];
    eighths(p, 0, 0, &motif);
    // 1, short answers to the bass
    eighths(p, 1, 0, &[(1, 72, 84, every(1, 2)), (3, 76, 72, every(2, 2)), (4, 67, 80, every(1, 2)), (7, 74, 92, C::None), (9, 79, 74, every(2, 4)), (10, 76, 84, every(1, 2)), (12, 84, 70, every(4, 4)), (14, 69, 76, every(3, 4)), (15, 72, 88, every(2, 2))]);
    // 2, high over the chorus
    eighths(p, 2, 0, &[(1, 84, 80, C::None), (3, 88, 70, every(1, 2)), (5, 79, 78, every(2, 2)), (6, 81, 72, every(1, 2)), (9, 84, 80, every(2, 2)), (11, 91, 66, every(1, 2)), (13, 88, 74, C::None), (15, 86, 70, every(2, 2))]);
    // 3 and 4, alone with the melody in the breakdown, an octave under and slower than it is sung
    phrase(p, KEYS, 3, &[(0, 8, 76, 92), (8, 8, 72, 80), (16, 6, 74, 88), (24, 8, 67, 78), (32, 6, 71, 86), (40, 8, 79, 98), (48, 8, 76, 90), (56, 4, 72, 78), (62, 2, 74, 80)]);
    phrase(p, KEYS, 4, &[(0, 8, 77, 94), (8, 8, 74, 82), (16, 6, 76, 90), (24, 8, 79, 98), (32, 8, 81, 106), (42, 4, 76, 86), (48, 6, 74, 92), (56, 4, 71, 84), (60, 4, 79, 96)]);
    // 5, over the chorus a tone up; 6 and 7, the melody with the voice, on the organ (a lock on MODEL)
    eighths(p, 5, 2, &[(1, 84, 84, C::None), (2, 91, 66, every(4, 4)), (3, 88, 74, every(1, 2)), (5, 79, 82, every(2, 2)), (6, 81, 76, every(1, 2)), (9, 84, 84, every(2, 2)), (11, 91, 70, every(1, 2)), (13, 88, 78, C::None), (15, 86, 74, every(2, 2))]);
    for (index, melody) in [(6u8, &first[..]), (7, &answer[..])] {
        let low: Vec<_> = melody.iter().map(|&(a, l, n, v)| (a, l, n + 2 - 12, v)).collect();
        phrase(p, KEYS, index, &low);
        for &(at, ..) in melody {
            lock(&mut p.tracks[KEYS].steps[at / 4], 0, 0);
            lock(&mut p.tracks[KEYS].steps[at / 4], 1, 210);
        }
    }
    // 8, the motif goes away
    eighths(p, 8, 2, &[(0, 76, 88, C::None), (3, 74, 76, every(1, 2)), (5, 72, 78, C::None), (8, 79, 72, every(1, 2)), (11, 67, 70, every(1, 2)), (13, 81, 58, every(2, 2))]);

    // ---- C, the sub: between the kicks, on the roots, with the fifth and the octave now and then ----
    pattern(p, SUB, 0);
    notes(&mut p.tracks[SUB].steps, &[(2, 36, 100, 80), (3, 36, 70, 50), (6, 36, 104, 90), (7, 48, 78, 40), (9, 36, 66, 40), (10, 36, 100, 80), (11, 43, 76, 45), (13, 43, 84, 100), (14, 36, 104, 80), (15, 46, 80, 60)]);
    for (s, c) in [(3, every(2, 2)), (7, every(1, 2)), (9, every(2, 2)), (11, every(3, 4)), (13, every(2, 4)), (15, every(4, 4))] {
        p.tracks[SUB].steps[s].components.push(c);
    }
    pattern(p, SUB, 1); // the chorus: it runs
    notes(&mut p.tracks[SUB].steps, &[(1, 36, 70, 40), (2, 36, 108, 90), (3, 36, 80, 50), (5, 48, 72, 40), (6, 36, 108, 90), (7, 36, 78, 50), (9, 36, 70, 40), (10, 36, 108, 90), (11, 48, 84, 50), (13, 43, 80, 60), (14, 36, 108, 90), (15, 41, 84, 60)]);
    for (s, c) in [(5, every(2, 2)), (11, every(1, 2)), (13, every(2, 2)), (15, every(4, 4))] {
        p.tracks[SUB].steps[s].components.push(c);
    }
    pattern(p, SUB, 2); // long roots
    notes(&mut p.tracks[SUB].steps, &[(0, 36, 84, 100)]);
    p.tracks[SUB].steps[0].components.push(C::Hold(13));

    // ---- D, the arpeggio: four notes a beat, up and down two octaves of the chord; where it starts from, how hard and how open, by the beat ----
    let arp = |p: &mut Project, index: u8, from: [u8; 16], gate: u8, shape: &dyn Fn(usize) -> (u8, u8)| {
        pattern(p, ARP, index);
        p.tracks[ARP].division = Division::Quarter;
        for (s, &n) in from.iter().enumerate() {
            let (velocity, cutoff) = shape(s);
            notes(&mut p.tracks[ARP].steps, &[(s, n, velocity, gate)]);
            lock(&mut p.tracks[ARP].steps[s], 2, cutoff);
        }
    };
    let wander = [60, 60, 67, 60, 60, 64, 60, 72, 60, 60, 67, 64, 60, 72, 67, 60];
    arp(p, 0, wander, 45, &|s| (70 + 14 * (s % 3) as u8, [105, 115, 130, 150, 140, 125, 115, 135, 150, 165, 150, 130, 120, 140, 165, 180][s]));
    arp(p, 1, wander, 55, &|s| (64 + 4 * s as u8, 95 + 9 * s as u8)); // the build: it opens, beat by beat, to the top
    arp(p, 2, [72, 60, 67, 60, 72, 64, 60, 67, 72, 60, 67, 72, 60, 64, 67, 72], 60, &|s| (if s % 4 == 0 { 112 } else { 90 }, [225, 190, 205, 180][s % 4]));
    arp(p, 3, wander, 70, &|s| (58 + 10 * (s % 2) as u8, 90 + 4 * (s % 8) as u8)); // the breakdown: far behind

    // ---- E, the chords: held; and broken up, three against four, with an answer in every other bar ----
    pattern(p, PAD, 0);
    notes(&mut p.tracks[PAD].steps, &[(0, 60, 92, 90)]);
    p.tracks[PAD].steps[0].components.push(C::Hold(15));
    pattern(p, PAD, 1);
    notes(&mut p.tracks[PAD].steps, &[(0, 60, 116, 100), (3, 60, 100, 100), (6, 60, 108, 100), (9, 60, 96, 60), (10, 60, 104, 100), (13, 60, 98, 80), (14, 60, 92, 60), (15, 60, 112, 60)]);
    for (s, c) in [(0, C::Hold(1)), (3, C::Hold(1)), (6, C::Hold(1)), (9, every(2, 2)), (10, C::Hold(1)), (13, every(1, 2)), (14, every(2, 2)), (15, every(4, 4))] {
        p.tracks[PAD].steps[s].components.push(c);
    }

    // ---- G, the riser: the fifth of the key through a band that climbs for four bars; and what is left of it when it lands ----
    pattern(p, RISER, 1);
    p.tracks[RISER].division = Division::Quarter;
    notes(&mut p.tracks[RISER].steps, &[(0, 52, 100, 100)]);
    pattern(p, RISER, 2);
    p.tracks[RISER].division = Division::Quarter;
    notes(&mut p.tracks[RISER].steps, &[(0, 45, 110, 100)]);
    lock(&mut p.tracks[RISER].steps[0], 0, 255); // it falls
    lock(&mut p.tracks[RISER].steps[0], 1, 205); // for two bars
    pattern(p, RISER, 3); // the climb into the last chorus, on its own fifth
    p.tracks[RISER].division = Division::Quarter;
    notes(&mut p.tracks[RISER].steps, &[(0, 54, 112, 100)]);

    // ---- H, the acid line: 16 steps that take four bars to come round, each note with its own brightness ----
    let line = |p: &mut Project, index: u8, list: &[(usize, u8, u8, u8, u8, C)]| {
        pattern(p, ACID, index);
        for &(s, n, v, gate, cutoff, c) in list {
            notes(&mut p.tracks[ACID].steps, &[(s, n, v, gate)]);
            p.tracks[ACID].steps[s].components.push(c);
            lock(&mut p.tracks[ACID].steps[s], 1, cutoff);
        }
    };
    line(p, 0, &[(0, 48, 96, 50, 70, C::None), (2, 60, 112, 40, 96, every(1, 2)), (3, 55, 82, 100, 74, C::None), (4, 58, 90, 50, 84, every(2, 4)), (5, 48, 78, 40, 64, every(1, 2)), (6, 60, 116, 100, 104, C::None), (7, 63, 92, 60, 90, every(2, 2)), (9, 48, 84, 45, 72, C::None), (10, 67, 114, 40, 112, every(3, 4)), (11, 55, 88, 100, 80, every(2, 2)), (12, 58, 98, 50, 92, C::None), (14, 60, 112, 45, 100, every(2, 2)), (15, 62, 84, 60, 84, every(4, 4))]);
    line(p, 1, &[(0, 48, 100, 100, 110, C::None), (1, 60, 112, 40, 130, C::None), (3, 55, 96, 100, 116, C::None), (4, 60, 116, 50, 140, C::Ratchet(2)), (6, 63, 100, 100, 130, every(1, 2)), (7, 67, 116, 40, 150, every(2, 2)), (8, 48, 96, 50, 110, C::None), (9, 60, 112, 100, 136, C::None), (10, 70, 118, 50, 160, every(2, 4)), (11, 67, 104, 60, 140, C::None), (12, 60, 112, 50, 130, C::Ratchet(2)), (14, 72, 120, 100, 165, every(2, 2)), (15, 67, 100, 50, 150, C::None)]);

    // ---- the scenes ----
    let a = 9; // the key, and the last chorus a tone higher
    let b = 11;
    let opening = [(0, Sus2, 2), (5, Seventh, 2), (2, Seventh, 2), (6, Sus4, 1), (6, Triad, 1)];
    let verse = [(0, Seventh, 1), (4, Seventh, 1), (5, Seventh, 1), (6, Triad, 1), (0, Seventh, 1), (2, Triad, 1), (3, Seventh, 1), (6, Sus4, 1)];
    let chorus = [(5, Seventh, 1), (6, Triad, 1), (4, Seventh, 1), (0, Seventh, 1)];
    let reply = [(3, Seventh, 1), (4, Seventh, 1), (5, Seventh, 1), (6, Triad, 1)];
    let lift = [(5, Seventh, 1), (6, Triad, 1), (0, Seventh, 1), (6, Sus4, 1)];
    //                      A  B  C  D  E  F  G  H
    scene(p, 0, [1, 0, 2, 0, 0, 7, 0, 0], &[A, SUB, ARP, RISER, ACID], chords(a, &opening)); // the chords, the motif, a voice far away
    scene(p, 1, [1, 0, 2, 3, 0, 7, 1, 0], &[VOICE, ACID], chords(a, &lift)); // the hats, the sub, the arpeggio behind, the first climb
    scene(p, 2, [0, 1, 0, 3, 0, 0, 2, 0], &[ARP, VOICE], chords(a, &verse)); // the groove: the sub and the acid line talk, the tines answer
    scene(p, 3, [0, 1, 0, 0, 0, 0, 0, 0], &[], chords(a, &verse)); // the voice calls, the arpeggio comes forward
    scene(p, 4, [3, 0, 2, 1, 0, 0, 1, 1], &[SUB, VOICE, ACID], chords(a, &lift)); // the build: the arpeggio opens
    scene(p, 5, [4, 2, 1, 2, 1, 1, 2, 0], &[ACID], chords(a, &chorus)); // the chorus: the melody
    scene(p, 6, [4, 2, 1, 2, 1, 2, 0, 0], &[], chords(a, &reply)); // its answer, with the acid line under it
    scene(p, 7, [2, 3, 2, 3, 0, 5, 2, 0], &[SUB, ARP, ACID, RISER], chords(a, &chorus)); // the breakdown: the tines and the choir
    scene(p, 8, [2, 4, 2, 3, 0, 6, 0, 0], &[ACID], chords(a, &reply)); // the sub and the arpeggio come back under them
    scene(p, 9, [1, 0, 2, 0, 0, 0, 0, 0], &[VOICE], chords(a, &lift)); // something is coming
    scene(p, 10, [3, 5, 2, 1, 1, 0, 3, 1], &[SUB, KEYS, VOICE], chords(b, &[(5, Seventh, 1), (3, Seventh, 1), (4, Seventh, 1), (6, Sus4, 1)])); // the build, a tone up already
    scene(p, 11, [5, 5, 1, 2, 1, 3, 2, 0], &[ACID], chords(b, &chorus)); // the last chorus, in B minor
    scene(p, 12, [4, 5, 1, 2, 1, 4, 0, 1], &[], chords(b, &reply));
    scene(p, 13, [5, 6, 1, 2, 1, 3, 0, 1], &[], chords(b, &chorus)); // the organ sings with the voice
    scene(p, 14, [5, 7, 1, 2, 1, 4, 0, 1], &[], chords(b, &reply)); // everything
    scene(p, 15, [2, 8, 2, 3, 0, 8, 2, 0], &[ACID], chords(b, &[(5, Seventh, 1), (6, Triad, 1), (0, Sus2, 2)])); // and it goes away
    for t in 0..8 {
        p.tracks[t].level = (p.tracks[t].level as f32 * 0.88) as u8; // room at the top for the last chorus, where everything plays
    }
    finish(p, &[(0, 8), (1, 4), (2, 8), (3, 8), (4, 4), (5, 4), (6, 4), (7, 4), (8, 4), (9, 4), (10, 4), (11, 4), (12, 4), (13, 4), (14, 4), (15, 4)], chords(a, &opening));
}

/// Horizon, the second piece made only with the new instruments (2026-12-19): film music, slow (95) and always growing, 56 bars in fourteen
/// sections. A cello is alone for four bars; strings come up under it; a flute sings the theme over a bass and a glass arpeggio; the two
/// answer each other while a short-bowed ostinato and far toms begin; the strings open into brass and the first peak lands. Then nearly
/// nothing: the flute and the glass. The second climb is already in another key (from D minor to F minor: the C major chord that closes one
/// is the one that opens the other), and the last twelve bars have the theme in both voices, the brass, the ostinato and the whole kit.
/// It ends in F major, with the cello that began it.
///
/// The tracks: A the kit (toms, mostly), B the bow that sings, C a poly as the bass, D a poly as the glass arpeggio, E a poly that is strings
/// or brass depending on the cutoff its steps lock, F the wind, G the riser and H a section of short bows that plays the ostinato. The chords
/// are the Brain's own, as in daybreak, and a test checks that every note is in the key of its section.
fn horizon_song(p: &mut Project) {
    use ChordKind::{Seventh, Sus2, Sus4, Triad};
    const SOLO: usize = B;
    const BASS: usize = CC;
    const GLASS: usize = D;
    const STRINGS: usize = 4;
    const WIND: usize = 5;
    const RISER: usize = 6;
    const SHORT: usize = 7;
    p.bpm = 95.0;
    p.swing = 0.5;
    let every = |n: u8, of: u8| C::Every { n, of };
    for t in [BASS, GLASS, STRINGS, SHORT] {
        p.tracks[t].brain_link = true;
    }
    p.tracks[SOLO].fx = TrackFx { kind: FxKind::Reverb, a: 210, b: 140, c: 90 };
    p.tracks[SOLO].send_b = 30;
    p.tracks[SOLO].pan = 56;
    p.tracks[GLASS].players = Players { mode: PlayMode::UpDown, chord: ChordType::Brain, speed: 2, octaves: 2 };
    p.tracks[GLASS].fx = TrackFx { kind: FxKind::Delay, a: 140, b: 130, c: 95 };
    p.tracks[GLASS].pan = 80;
    p.tracks[STRINGS].players = Players { mode: PlayMode::Chord, chord: ChordType::Brain, speed: 0, octaves: 1 };
    p.tracks[STRINGS].fx = TrackFx { kind: FxKind::Reverb, a: 220, b: 130, c: 80 };
    p.tracks[STRINGS].lfo = Lfo { shape: LfoShape::Sine, rate: 0, depth: 40, target: 4, sync: 2 };
    p.tracks[WIND].fx = TrackFx { kind: FxKind::Reverb, a: 220, b: 140, c: 100 };
    p.tracks[WIND].send_a = 30;
    p.tracks[WIND].pan = 72;
    p.tracks[RISER].fx = TrackFx { kind: FxKind::Reverb, a: 230, b: 150, c: 110 };
    p.tracks[SHORT].fx = TrackFx { kind: FxKind::Reverb, a: 150, b: 120, c: 60 };
    p.tracks[SHORT].pan = 48;

    // ---- A, the kit ----
    let kit = |p: &mut Project, index: u8, list: &[(usize, u8, u8)], comps: &[(usize, C)]| {
        pattern(p, A, index);
        p.tracks[A].kit = true;
        hits(&mut p.tracks[A].steps, list);
        for &(s, c) in comps {
            p.tracks[A].steps[s].components.push(c);
        }
    };
    // 0, far away: two toms and a rim, as if over the hill
    kit(p, 0, &[(0, TOM, 62), (3, TOM, 40), (6, TOM, 50), (10, RIM, 34), (12, TOM, 44), (14, TOM, 56)], &[(3, every(2, 2)), (10, every(1, 2)), (12, every(2, 2)), (14, every(4, 4))]);
    // 1, the first climb (a quarter-note pattern of four bars): one hit a beat, two, then three, louder; the last beat is empty
    for (index, top) in [(1u8, 50u8), (4, 60)] {
        kit(p, index, &[], &[]);
        p.tracks[A].division = Division::Quarter;
        for s in 0..15usize {
            hits(&mut p.tracks[A].steps, &[(s, if s < 8 { TOM } else { TOM | SNARE }, top + 4 * s as u8)]);
            let roll = [1, 2, 2, 4][s / 4];
            if roll > 1 {
                p.tracks[A].steps[s].components.push(C::Ratchet(roll));
            }
        }
    }
    // 2, the peak: half time, the kick and the toms in threes, a snare in the middle of the bar as wide as the room
    let peak = [(0, KICK | TOM, 122), (2, CHAT, 50), (3, TOM, 88), (4, CHAT, 60), (6, KICK | TOM, 100), (8, SNARE | CLAP, 120), (10, CHAT, 56), (11, KICK, 84), (12, CHAT, 62), (13, TOM, 80), (14, TOM | OHAT, 94), (15, TOM, 86)];
    kit(p, 2, &peak, &[(3, every(1, 2)), (11, every(2, 2)), (13, every(2, 2)), (15, every(4, 4)), (15, C::Ratchet(2))]);
    p.tracks[A].steps[0].lanes |= CRASH;
    // 3, the finale: the hats run and the toms never rest
    kit(p, 3, &[(0, KICK | TOM | CRASH, 124), (1, CHAT, 50), (2, CHAT, 66), (3, KICK | TOM, 96), (4, OHAT, 72), (5, TOM, 70), (6, KICK | TOM, 108), (7, CHAT, 60), (8, SNARE | CLAP, 124), (9, TOM, 66), (10, KICK | CHAT, 92), (11, TOM, 90), (12, OHAT, 76), (13, TOM, 88), (14, KICK | TOM, 110), (15, SNARE | TOM, 100)],
        &[(5, every(2, 2)), (9, every(1, 2)), (11, every(2, 2)), (13, every(2, 4)), (15, every(4, 4)), (15, C::Ratchet(3))]);
    // 5, one last hit, and the room
    kit(p, 5, &[(0, KICK | TOM | CRASH, 118)], &[(0, every(1, 8))]);

    // ---- the two that sing: the bow and the wind. Each note may lock a knob: the pressure of the bow (1) or how bright the breath is (2) ----
    let sing = |p: &mut Project, track: usize, index: u8, up: i8, list: &[(usize, usize, u8, u8)], knob: u8| {
        let notes: Vec<_> = list.iter().map(|&(a, l, n, v)| (a, l, (n as i8 + up) as u8, v)).collect();
        phrase(p, track, index, &notes);
        for &(at, _, _, v) in list {
            lock(&mut p.tracks[track].steps[at / 4], knob, 40 + v); // the louder, the harder the bow and the brighter the tube
        }
    };
    // the cello, alone
    sing(p, SOLO, 0, 0, &[(0, 10, 50, 84), (10, 2, 52, 70), (12, 4, 53, 86), (16, 12, 57, 104), (28, 4, 55, 84), (32, 8, 53, 94), (40, 8, 50, 78), (48, 12, 52, 90), (60, 3, 49, 66)], 1);
    // it goes up over the strings, and stops on the leading note
    sing(p, SOLO, 1, 0, &[(0, 8, 62, 88), (8, 4, 65, 92), (12, 4, 69, 98), (16, 10, 70, 110), (26, 2, 69, 88), (28, 4, 67, 90), (32, 8, 67, 98), (40, 4, 65, 86), (44, 4, 62, 82), (48, 8, 64, 100), (56, 7, 61, 90)], 1);
    // the theme (over Dm, Bb, F, C) and its answer (over Gm, Dm, Bb, C)
    let theme = [(0, 4, 69, 88), (4, 8, 74, 106), (12, 4, 76, 94), (16, 10, 77, 114), (26, 2, 76, 88), (28, 4, 74, 92), (32, 8, 72, 100), (40, 4, 77, 100), (44, 4, 81, 110), (48, 12, 79, 116), (60, 4, 76, 92)];
    let answer = [(0, 8, 82, 118), (8, 4, 81, 100), (12, 4, 79, 94), (16, 8, 81, 110), (24, 4, 77, 94), (28, 4, 74, 88), (32, 4, 74, 92), (36, 4, 77, 100), (40, 8, 82, 116), (48, 6, 79, 104), (54, 2, 77, 88), (56, 7, 76, 100)];
    sing(p, WIND, 0, 0, &theme, 2);
    sing(p, WIND, 1, 0, &answer, 2);
    // the two of them in turns: a question of two bars, an answer of two
    sing(p, WIND, 2, 0, &[(0, 6, 81, 104), (6, 2, 79, 84), (8, 4, 77, 94), (12, 4, 74, 86), (16, 14, 76, 100), (56, 4, 79, 90), (60, 4, 81, 96)], 2);
    sing(p, SOLO, 2, 0, &[(24, 4, 64, 80), (28, 4, 67, 88), (32, 6, 70, 106), (38, 2, 69, 86), (40, 4, 67, 94), (44, 4, 65, 88), (48, 14, 69, 108)], 1);
    // 3, the climb: long notes that go up by step, the bow and the wind a sixth apart
    sing(p, SOLO, 3, 0, &[(0, 14, 62, 88), (16, 14, 65, 96), (32, 14, 67, 106), (48, 11, 69, 118)], 1);
    sing(p, WIND, 3, 0, &[(0, 14, 70, 88), (16, 14, 72, 96), (32, 14, 74, 106), (48, 11, 76, 118)], 2);
    // 4 and 5, the theme and its answer on the bow at the peak, under the wind's
    sing(p, SOLO, 4, -12, &theme, 1);
    sing(p, SOLO, 5, -12, &answer, 1);
    // 6, the wind alone again, low and slower, the second time it starts the same and goes elsewhere
    sing(p, WIND, 4, 0, &[(0, 4, 69, 70), (4, 10, 74, 84), (16, 12, 72, 80), (32, 8, 70, 78), (40, 8, 74, 84), (48, 14, 72, 80)], 2);
    // the second climb, in F minor
    sing(p, SOLO, 6, 0, &[(0, 14, 65, 92), (16, 14, 68, 100), (32, 14, 70, 110), (48, 11, 72, 122)], 1);
    // the finale: the theme a third higher, on both
    sing(p, WIND, 5, 3, &theme, 2);
    sing(p, WIND, 6, 3, &answer, 2);
    sing(p, SOLO, 7, 3, &theme, 1);
    sing(p, SOLO, 8, 3, &answer, 1);
    // 9, the last time the bow has a line of its own that comes down while the theme goes up
    sing(p, SOLO, 9, 0, &[(0, 8, 84, 116), (8, 8, 80, 104), (16, 8, 77, 108), (24, 8, 80, 104), (32, 8, 84, 114), (40, 8, 80, 104), (48, 8, 79, 112), (56, 8, 82, 120)], 1);
    // 10, the last word, in F major
    sing(p, SOLO, 10, 0, &[(0, 10, 57, 92), (10, 2, 58, 72), (12, 4, 60, 84), (16, 12, 58, 88), (28, 4, 55, 74), (32, 28, 57, 82)], 1);
    sing(p, WIND, 7, 0, &[(8, 8, 77, 74), (20, 8, 74, 70), (36, 20, 81, 72)], 2);

    // ---- C, the bass: long roots; and, at the peaks, in threes with the toms ----
    pattern(p, BASS, 0);
    notes(&mut p.tracks[BASS].steps, &[(0, 36, 96, 100)]);
    p.tracks[BASS].steps[0].components.push(C::Hold(14));
    pattern(p, BASS, 1);
    notes(&mut p.tracks[BASS].steps, &[(0, 36, 116, 100), (3, 36, 92, 90), (6, 36, 104, 100), (10, 43, 88, 90), (12, 48, 92, 70), (14, 43, 96, 90)]);
    for (s, c) in [(0, C::Hold(1)), (3, C::Hold(1)), (6, C::Hold(2)), (12, every(2, 2)), (14, every(1, 2))] {
        p.tracks[BASS].steps[s].components.push(c);
    }

    // ---- D, the glass: an arpeggio of the sounding chord, four notes a beat; softer and louder in waves of three beats against the bar ----
    let glass = |p: &mut Project, index: u8, low: u8, rise: u8| {
        pattern(p, GLASS, index);
        p.tracks[GLASS].division = Division::Quarter;
        for s in 0..16usize {
            notes(&mut p.tracks[GLASS].steps, &[(s, [60, 60, 67, 72, 60, 64, 67, 60][s % 8], low + [0, 14, 7][s % 3] + rise * s as u8, 55)]);
            lock(&mut p.tracks[GLASS].steps[s], 2, 120 + [0, 25, 10][s % 3] + 4 * rise * s as u8);
        }
    };
    glass(p, 0, 58, 0);
    glass(p, 1, 60, 2);
    glass(p, 2, 84, 0);

    // ---- E, the strings and the brass: the same sound; what opens is the cutoff ----
    pattern(p, STRINGS, 0); // held, dark
    notes(&mut p.tracks[STRINGS].steps, &[(0, 60, 80, 95)]);
    p.tracks[STRINGS].steps[0].components.push(C::Hold(15));
    for (index, from) in [(1u8, 84usize), (3, 100)] {
        pattern(p, STRINGS, index); // a pulse on every beat that opens for four bars
        p.tracks[STRINGS].division = Division::Quarter;
        for s in 0..15usize {
            notes(&mut p.tracks[STRINGS].steps, &[(s, 60, 70 + 3 * s as u8, 85)]);
            lock(&mut p.tracks[STRINGS].steps[s], 2, (from + 8 * s) as u8);
        }
    }
    pattern(p, STRINGS, 2); // the brass: in threes, wide open, the second half of every other bar different
    notes(&mut p.tracks[STRINGS].steps, &[(0, 60, 118, 100), (6, 60, 104, 90), (8, 60, 98, 90), (12, 60, 108, 90), (14, 67, 100, 80)]);
    for (s, c) in [(0, C::Hold(4)), (6, every(1, 2)), (8, C::Hold(3)), (12, C::Hold(2)), (14, every(2, 2))] {
        p.tracks[STRINGS].steps[s].components.push(c);
    }
    for (s, open) in [(0, 205), (6, 170), (8, 180), (12, 195), (14, 215)] {
        lock(&mut p.tracks[STRINGS].steps[s], 2, open);
        lock(&mut p.tracks[STRINGS].steps[s], 4, 45); // and quicker to speak than the strings
    }

    // ---- G, the riser: eight seconds, so it starts a little after the third beat; and the fall of the landing ----
    for (index, note) in [(1u8, 45u8), (3, 48)] {
        pattern(p, RISER, index);
        p.tracks[RISER].division = Division::Quarter;
        notes(&mut p.tracks[RISER].steps, &[(3, note, 104, 100)]);
        p.tracks[RISER].steps[3].components.push(C::Delay(32));
    }
    pattern(p, RISER, 2);
    p.tracks[RISER].division = Division::Quarter;
    notes(&mut p.tracks[RISER].steps, &[(0, 48, 104, 100)]); // a C, which is in the three keys
    lock(&mut p.tracks[RISER].steps[0], 0, 255);
    lock(&mut p.tracks[RISER].steps[0], 1, 215);

    // ---- H, the short bows: sixteenths in 3 + 3 + 2, the accents on the octave ----
    let short = |p: &mut Project, index: u8, soft: u8, hard: u8, full: bool| {
        pattern(p, SHORT, index);
        for s in 0..16usize {
            let accent = [0, 3, 6, 8, 11, 14].contains(&s);
            if accent || full || s % 2 == 0 {
                notes(&mut p.tracks[SHORT].steps, &[(s, if accent { [60, 67, 60, 64, 67, 72][[0, 3, 6, 8, 11, 14].iter().position(|&x| x == s).unwrap_or(0)] } else { 48 }, if accent { hard } else { soft }, 55)]);
            }
        }
        for (s, c) in [(14, every(1, 2)), (2, C::Chance(75)), (12, every(2, 2))] {
            p.tracks[SHORT].steps[s].components.push(c);
        }
    };
    short(p, 0, 48, 80, false);
    short(p, 1, 66, 104, true);

    // ---- the scenes ----
    let harmonic = |mut b: Brain| {
        b.scale = Scale::HarmonicMinor; // where the fifth is a major chord: the pull home
        b
    };
    let d = 2;
    let f = 5;
    let theme_chords = [(0, Seventh, 1), (5, Seventh, 1), (2, Triad, 1), (6, Triad, 1)];
    let answer_chords = [(3, Seventh, 1), (0, Triad, 1), (5, Seventh, 1), (6, Triad, 1)];
    let mut home = chords(f, &[(0, Triad, 1), (3, Seventh, 1), (0, Triad, 2)]); // F, Bb, F: major
    home.scale = Scale::Major;
    //                      A  B  C  D  E  F  G  H
    scene(p, 0, [0, 0, 0, 0, 0, 0, 0, 0], &[A, BASS, GLASS, STRINGS, WIND, RISER, SHORT], harmonic(chords(d, &[(0, Triad, 2), (5, Triad, 1), (4, Triad, 1)]))); // the cello alone
    scene(p, 1, [0, 1, 0, 0, 0, 0, 0, 0], &[A, BASS, GLASS, WIND, RISER, SHORT], harmonic(chords(d, &[(0, Triad, 1), (5, Triad, 1), (3, Seventh, 1), (4, Triad, 1)]))); // the strings under it
    scene(p, 2, [0, 0, 0, 0, 0, 0, 0, 0], &[A, SOLO, BASS, RISER, SHORT], chords(d, &theme_chords)); // the flute, the theme, the glass
    scene(p, 3, [0, 0, 0, 0, 0, 1, 0, 0], &[SOLO, RISER, SHORT], chords(d, &answer_chords)); // its answer; the bass and, far away, the toms
    scene(p, 4, [0, 2, 0, 1, 0, 2, 0, 0], &[RISER], chords(d, &[(0, Sus2, 1), (6, Triad, 1), (3, Seventh, 1), (0, Seventh, 1)])); // the two in turns, the ostinato
    scene(p, 5, [1, 3, 0, 1, 1, 3, 1, 1], &[], chords(d, &[(5, Triad, 1), (2, Triad, 1), (3, Triad, 1), (4, Sus4, 1)])); // the climb
    scene(p, 6, [2, 4, 1, 2, 2, 0, 2, 1], &[], chords(d, &theme_chords)); // the first peak
    scene(p, 7, [2, 5, 1, 2, 2, 1, 0, 1], &[], chords(d, &answer_chords));
    scene(p, 8, [0, 0, 0, 0, 0, 4, 2, 0], &[A, SOLO, BASS, SHORT], chords(d, &[(0, Sus2, 1), (2, Seventh, 1), (5, Seventh, 1), (6, Triad, 1)])); // almost nothing; the last chord is C major
    scene(p, 9, [4, 6, 0, 1, 3, 0, 3, 1], &[WIND], harmonic(chords(f, &[(3, Triad, 1), (5, Triad, 1), (3, Seventh, 1), (4, Triad, 1)]))); // the second climb, in F minor
    scene(p, 10, [3, 7, 1, 2, 2, 5, 2, 1], &[], chords(f, &theme_chords)); // the finale: the theme, in both
    scene(p, 11, [3, 8, 1, 2, 2, 6, 0, 1], &[], chords(f, &answer_chords));
    scene(p, 12, [3, 9, 1, 2, 2, 5, 0, 1], &[], chords(f, &[(5, Triad, 1), (3, Seventh, 1), (2, Triad, 1), (6, Triad, 1)])); // the theme over other chords, and a line against it
    scene(p, 13, [5, 10, 0, 0, 0, 7, 2, 0], &[SHORT], home); // F major, and the cello that began it
    // the balance: measured track by track, with room at the top for the finale, where everything plays
    for (t, share) in [0.62, 0.53, 0.90, 0.90, 0.57, 0.55, 0.90, 0.87].into_iter().enumerate() {
        p.tracks[t].level = (p.tracks[t].level as f32 * share) as u8;
    }
    finish(p, &(0..14).map(|i| (i as u8, 4)).collect::<Vec<_>>(), harmonic(chords(d, &[(0, Triad, 2), (5, Triad, 1), (4, Triad, 1)])));
}

/// Ambient at 70: A slow piece (40 bars, about 2:15) in F Lydian (the major key with a raised fourth), each chord two bars (F, G, Dm, C):
/// a cloud from the granular whose position drifts (an LFO) and a few notes of a harp (the resonator) in an echo; strings (bow, a
/// section) that hold the chord while the bow wanders; a wind that begins with a few words and ends with a whole phrase; a sub; in the
/// middle a heartbeat (a soft kick) and a few ticks of the kit. Nothing hits hard: no snare, clap or crash. Its moment: it all goes away
/// but the cloud and, from nothing, a choir (voice playing the chord, two seconds to come up, the mouths opening and closing over four
/// bars) that ends under everything.
fn ambient_song(p: &mut Project) {
    const BOW: usize = SAMP;
    const F: usize = 5;
    const WIND: usize = 6;
    p.bpm = 70.0;
    p.swing = 0.5;
    let h = |d: &[u8]| slow_brain(5, Scale::Lydian, ChordKind::Triad, d, 2);
    let every = |n: u8, of: u8| C::Every { n, of };
    p.tracks[CC].brain_link = true;
    p.tracks[D].brain_link = true;
    p.tracks[D].fx = TrackFx { kind: FxKind::Delay, a: 200, b: 160, c: 130 };
    p.tracks[D].pan = 82;
    let cloud = &mut p.tracks[F];
    cloud.brain_link = true;
    cloud.lfo = Lfo { shape: LfoShape::Sine, rate: 30, depth: 120, target: 3, sync: 0 };
    cloud.fx = TrackFx { kind: FxKind::Phaser, a: 4, b: 230, c: 255 }; // one sweep in almost twenty seconds
    cloud.send_b = 90; // its room is the shared one
    let strings = &mut p.tracks[BOW];
    strings.players = Players { mode: PlayMode::Chord, chord: ChordType::Brain, speed: 0, octaves: 1 };
    strings.fx = TrackFx { kind: FxKind::Reverb, a: 230, b: 170, c: 100 };
    strings.lfo = Lfo { shape: LfoShape::Sine, rate: 20, depth: 60, target: 2, sync: 0 }; // the bow wanders along the string
    strings.pan = 50;
    p.tracks[WIND].fx = TrackFx { kind: FxKind::Reverb, a: 235, b: 160, c: 120 };
    p.tracks[WIND].send_a = 45;
    let choir = &mut p.tracks[H];
    choir.players = Players { mode: PlayMode::Chord, chord: ChordType::Brain, speed: 0, octaves: 1 };
    choir.fx = TrackFx { kind: FxKind::Reverb, a: 240, b: 170, c: 120 };
    choir.lfo = Lfo { shape: LfoShape::Sine, rate: 0, depth: 110, target: 2, sync: 1 }; // the mouths open and close over four bars
    // ---- E, the strings, and H, the choir: a chord for each two bars, that comes up slowly ----
    for (track, index, velocity) in [(BOW, 0u8, 78), (BOW, 1, 100), (H, 0, 46), (H, 1, 96), (H, 2, 120)] {
        pattern(p, track, index);
        p.tracks[track].division = Division::Quarter;
        notes(&mut p.tracks[track].steps, &[(0, 60, velocity, 90), (8, 60, velocity + 6, 90)]);
        for s in [0, 8] {
            p.tracks[track].steps[s].components.push(C::Hold(7));
        }
    }
    // ---- G, the wind: the melody; a few words at first, then the whole phrase (over F, G, Dm, C: two bars each, so the chords take eight) ----
    phrase(p, WIND, 0, &[(4, 10, 72, 74), (16, 12, 76, 84), (36, 10, 74, 80), (48, 14, 71, 76)]);
    phrase(p, WIND, 1, &[(0, 10, 72, 84), (10, 2, 74, 74), (12, 4, 76, 88), (16, 14, 79, 102), (32, 10, 74, 92), (42, 2, 76, 78), (44, 4, 79, 94), (48, 14, 83, 108)]);
    phrase(p, WIND, 2, &[(0, 10, 81, 104), (10, 2, 79, 84), (12, 4, 77, 90), (16, 14, 74, 92), (32, 8, 76, 96), (40, 8, 72, 88), (48, 14, 67, 80)]);
    // ---- F, the cloud: held ----
    pattern(p, F, 0);
    notes(&mut p.tracks[F].steps, &[(0, 72, 80, 100)]);
    p.tracks[F].steps[0].components.push(C::Hold(15));
    // ---- D, the harp: a few notes, not every bar ----
    pattern(p, D, 0);
    notes(&mut p.tracks[D].steps, &[(0, 79, 82, 100), (3, 72, 56, 100), (6, 76, 66, 100), (8, 67, 60, 100), (10, 84, 74, 100), (13, 79, 52, 100), (14, 72, 60, 100)]);
    for (s, c) in [(3, every(2, 4)), (6, C::Chance(70)), (8, every(1, 2)), (10, every(2, 2)), (13, every(4, 4)), (14, every(1, 3))] {
        p.tracks[D].steps[s].components.push(c);
    }
    // ---- C, the sub: the root held ----
    pattern(p, CC, 0);
    notes(&mut p.tracks[CC].steps, &[(0, 36, 80, 100)]);
    p.tracks[CC].steps[0].components.push(C::Hold(15));
    // ---- B, the heartbeat: a soft kick, two close together, every other bar ----
    pattern(p, B, 0);
    notes(&mut p.tracks[B].steps, &[(0, 36, 90, 50), (3, 36, 60, 50)]);
    p.tracks[B].steps[0].components.push(every(1, 2));
    p.tracks[B].steps[3].components.push(every(1, 2));
    // ---- A, ticks: a few soft hats and rims ----
    pattern(p, A, 0);
    p.tracks[A].kit = true;
    hits(&mut p.tracks[A].steps, &[(2, CHAT, 45), (7, RIM, 52), (10, CHAT, 40), (13, CHAT, 34), (15, RIM, 42)]);
    p.tracks[A].steps[13].components.push(C::Chance(50));
    p.tracks[A].steps[15].components.push(every(2, 2));
    // ---- the scenes: the chords last two bars each ----
    let first = h(&[0, 1]); // F, G
    let second = h(&[5, 4]); // Dm, C
    //                      A  B  C  D  E  F  G  H
    scene(p, 0, [0, 0, 0, 0, 0, 0, 0, 0], &[A, B, CC, BOW, WIND, H], first); // dawn: the cloud and the harp
    scene(p, 1, [0, 0, 0, 0, 0, 0, 0, 0], &[A, B, CC, H], first); // the strings under it, and the first words of the wind
    scene(p, 2, [0, 0, 0, 0, 0, 0, 1, 0], &[H], first); // the heartbeat, the sub, and the melody
    scene(p, 3, [0, 0, 0, 0, 0, 0, 2, 0], &[H], second); // it comes down
    scene(p, 4, [0, 0, 0, 0, 0, 0, 0, 0], &[A, B, CC, D, BOW, WIND], first); // nothing but the cloud; and, from nothing, a choir
    scene(p, 5, [0, 0, 0, 0, 1, 0, 1, 1], &[A, B, WIND], second); // it is there, with the strings and the sub
    scene(p, 6, [0, 0, 0, 0, 1, 0, 1, 2], &[], first); // everything: the melody over the choir
    scene(p, 7, [0, 0, 0, 0, 1, 0, 2, 2], &[], second);
    scene(p, 8, [0, 0, 0, 0, 0, 0, 0, 0], &[A, B, CC, BOW, WIND], first); // the choir goes back to where it came from
    balance(p, AMBIENT_MIX);
    finish(p, &[(0, 4), (1, 8), (2, 4), (3, 4), (4, 4), (5, 4), (6, 4), (7, 4), (8, 4)], first);
}

/// Lo-fi at 80: A lo-fi hip hop song (40 bars, about 2:00) in D minor: a dusty kit (a soft kick that lands late, a dull snare tuned to D
/// with ghost notes, dragging hats, a stumble at the end of every fourth bar); an electric piano (keys) that comes in a little after the
/// beat (a delay on its steps), as a hand plays; a warm sub; a guitar-like phrase on the resonator's nylon; a sung "ah"; crackle from the
/// granular's glitch. Dm7, Am7, Gm7, Am7, and in the break Bbmaj7, Am7, Gm7, C7. Its moment: a clarinet (wind, the closed tube) late at
/// night, behind the beat: it begins over the second verse, the beat stops and it goes on alone with the piano, and the beat comes back
/// under it.
fn lofi_song(p: &mut Project) {
    const F: usize = 5;
    const G: usize = MACRO;
    p.bpm = 80.0;
    p.swing = 0.62;
    let h = |d: &[u8]| brain(2, Scale::Minor, ChordKind::Seventh, d);
    let every = |n: u8| C::Every { n, of: 2 };
    p.tracks[CC].brain_link = true;
    p.tracks[D].brain_link = true;
    p.tracks[D].fx = TrackFx { kind: FxKind::Delay, a: 140, b: 90, c: 90 };
    p.tracks[SAMP].brain_link = true;
    p.tracks[SAMP].fx = TrackFx { kind: FxKind::Reverb, a: 180, b: 150, c: 110 };
    p.tracks[F].fx = TrackFx { kind: FxKind::Filter, a: 90, b: 60, c: 128 };
    let keys = &mut p.tracks[G];
    keys.brain_link = true;
    keys.players = Players { mode: PlayMode::Chord, chord: ChordType::Brain, speed: 1, octaves: 1 };
    keys.fx = TrackFx { kind: FxKind::Chorus, a: 60, b: 120, c: 110 };
    p.tracks[H].fx = TrackFx { kind: FxKind::Reverb, a: 200, b: 110, c: 80 };
    p.tracks[H].send_a = 35;
    p.tracks[H].pan = 70;
    p.tracks[A].fx = TrackFx { kind: FxKind::Crush, a: 140, b: 95, c: 170 }; // the kit comes off a cassette
    // ---- A, the kit ----
    pattern(p, A, 0); // the beat
    p.tracks[A].kit = true;
    hits(&mut p.tracks[A].steps, &[(0, CHAT, 60), (2, CHAT, 45), (4, SNARE, 105), (6, CHAT, 55), (8, CHAT, 60), (10, CHAT, 45), (12, SNARE, 100), (14, CHAT, 55)]);
    hits(&mut p.tracks[A].steps, &[(7, SNARE, 30), (15, SNARE, 35), (11, CHAT, 30), (3, RIM, 35)]);
    p.tracks[A].steps[15].components.push(every(2));
    p.tracks[A].steps[3].components.push(C::Chance(50));
    pattern(p, A, 1); // the second half: an open hat
    p.tracks[A].kit = true;
    hits(&mut p.tracks[A].steps, &[(0, CHAT, 60), (2, CHAT, 45), (4, SNARE, 108), (6, CHAT, 55), (8, CHAT, 60), (10, OHAT, 50), (12, SNARE, 102), (14, CHAT, 55), (9, SNARE, 30), (15, RIM, 40)]);
    // ---- B, the kick: one, a late one, and the "and" of three ----
    pattern(p, B, 0);
    notes(&mut p.tracks[B].steps, &[(0, 36, 115, 50), (7, 36, 80, 50), (10, 36, 100, 50)]);
    p.tracks[B].steps[7].components.push(every(2));
    // ---- C, the sub ----
    pattern(p, CC, 0);
    notes(&mut p.tracks[CC].steps, &[(0, 36, 100, 100), (10, 36, 85, 80)]);
    p.tracks[CC].steps[0].components.push(C::Hold(7));
    p.tracks[CC].steps[10].components.push(C::Hold(3));
    // ---- G, the keys: a chord on one, and again a little after the snare, both late ----
    pattern(p, G, 0);
    notes(&mut p.tracks[G].steps, &[(0, 60, 85, 100), (6, 60, 65, 60), (11, 60, 75, 80)]);
    p.tracks[G].steps[0].components.push(C::Hold(4));
    p.tracks[G].steps[0].components.push(C::Delay(4));
    p.tracks[G].steps[6].components.push(C::Delay(6));
    p.tracks[G].steps[11].components.push(C::Hold(3));
    p.tracks[G].steps[11].components.push(C::Delay(3));
    // ---- D, the guitar: a phrase in the second half of the bar ----
    pattern(p, D, 0);
    notes(&mut p.tracks[D].steps, &[(8, 74, 85, 60), (9, 72, 70, 50), (11, 69, 80, 60), (14, 67, 75, 80)]);
    p.tracks[D].steps[9].components.push(C::Delay(4));
    p.tracks[D].steps[14].components.push(every(2));
    // ---- E, the "ah": one long note ----
    pattern(p, SAMP, 0);
    notes(&mut p.tracks[SAMP].steps, &[(0, 72, 75, 100)]);
    p.tracks[SAMP].steps[0].components.push(C::Hold(11));
    p.tracks[SAMP].steps[0].components.push(every(1));
    // ---- F, crackle: the glitch, small and quiet, all through ----
    pattern(p, F, 0);
    notes(&mut p.tracks[F].steps, &[(0, 60, 70, 100)]);
    p.tracks[F].steps[0].components.push(C::Hold(15));
    // ---- H, the clarinet: late at night, behind the beat, in four-bar phrases ----
    solo(p, H, 0, &[(1, 3, 3, 69, 84), (1, 6, 6, 74, 98), (2, 1, 3, 72, 88), (2, 4, 2, 69, 84), (2, 7, 7, 67, 92), (3, 5, 3, 70, 90), (3, 9, 2, 74, 94), (3, 11, 5, 77, 104), (4, 2, 4, 76, 96), (4, 8, 2, 72, 86), (4, 10, 6, 69, 90)]);
    solo(p, H, 1, &[(1, 0, 5, 77, 104), (1, 5, 1, 76, 86), (1, 7, 6, 74, 96), (2, 2, 2, 72, 88), (2, 4, 1, 74, 90), (2, 6, 7, 76, 102), (3, 3, 4, 79, 108), (3, 8, 1, 77, 90), (3, 9, 1, 76, 86), (3, 10, 6, 74, 96), (4, 1, 4, 72, 90), (4, 11, 1, 67, 84), (4, 12, 1, 69, 88), (4, 13, 1, 72, 92), (4, 14, 3, 74, 98)]);
    for index in [0, 1] {
        pattern(p, H, index);
        for step in p.tracks[H].steps.iter_mut().filter(|s| s.active) {
            step.components.push(C::Delay(5));
        }
    }
    // a third drum pattern: the beat with a stumble at the end of every fourth bar
    pattern(p, A, 2);
    p.tracks[A].kit = true;
    hits(&mut p.tracks[A].steps, &[(0, CHAT, 62), (2, CHAT, 46), (3, RIM, 38), (4, SNARE, 108), (6, CHAT, 56), (7, SNARE, 32), (8, CHAT, 60), (10, OHAT, 52), (12, SNARE, 104), (13, KICK, 70), (14, CHAT, 56), (15, SNARE, 60)]);
    for (s, c) in [(3, C::Chance(60)), (7, every(1)), (13, C::Every { n: 4, of: 4 }), (15, C::Every { n: 4, of: 4 }), (15, C::Ratchet(2))] {
        p.tracks[A].steps[s].components.push(c);
    }
    // ---- the scenes ----
    let prog = h(&[0, 4, 3, 4]); // Dm7, Am7, Gm7, Am7
    let warm = h(&[5, 4, 3, 6]); // Bbmaj7, Am7, Gm7, C7
    //                      A  B  C  D  E  F  G  H
    scene(p, 0, [0, 0, 0, 0, 0, 0, 0, 0], &[A, B, CC, D, SAMP, H], prog); // intro: the keys and the crackle
    scene(p, 1, [0, 0, 0, 0, 0, 0, 0, 0], &[SAMP, H], prog); // A: the beat, the sub and the guitar
    scene(p, 2, [1, 0, 0, 0, 0, 0, 0, 0], &[D], prog); // B: the clarinet
    scene(p, 3, [0, 0, 0, 0, 0, 0, 0, 1], &[A, B, CC, D, SAMP], warm); // break: the beat stops and the clarinet goes on with the keys
    scene(p, 4, [2, 0, 0, 0, 0, 0, 0, 1], &[], warm); // the beat comes back under it, with everything
    scene(p, 6, [2, 0, 0, 0, 0, 0, 0, 0], &[SAMP], prog); // and home
    scene(p, 5, [0, 0, 0, 0, 0, 0, 0, 0], &[A, B, CC, SAMP, H], h(&[0])); // outro: on Dm7
    balance(p, LOFI_MIX);
    finish(p, &[(0, 4), (1, 8), (2, 8), (3, 4), (4, 8), (6, 4), (5, 4)], prog);
}

/// Amapiano at 113: An amapiano song (68 bars, about 2:25) in F minor. Its voice is the log drum: the KickSyn tuned to C2 (65.4 Hz, so
/// that a note plays that note) with a long decay and little punch, following the chord with a syncopated line, busier in the drop with a
/// roll. The kit's own soft kick on every beat, shakers that leave holes for rims and toms, a clap on two and four; a jazzy electric
/// piano (keys) comping across the bar; a marimba (the resonator's nylon, short); a deep sub, a sung "ah", a cloud. Fm7, Bbm7, Fm7, Cm7,
/// and in the break and the last drop Dbmaj7, Eb7, Fm7, Cm7. Its moment: a flute (wind) that calls in the holes of the log drum and, in
/// the drop, takes off: two solos of four bars, the second one higher.
fn amapiano_song(p: &mut Project) {
    const F: usize = 5;
    const G: usize = MACRO;
    p.bpm = 113.0;
    p.swing = 0.56;
    let h = |d: &[u8]| brain(5, Scale::Minor, ChordKind::Seventh, d);
    let every = |n: u8| C::Every { n, of: 2 };
    p.tracks[B].brain_link = true; // the log drum plays the chord
    p.tracks[B].fx = TrackFx { kind: FxKind::Drive, a: 120, b: 120, c: 170 }; // and has wood: harmonics that a small speaker can give
    p.tracks[CC].brain_link = true;
    p.tracks[D].brain_link = true;
    p.tracks[D].fx = TrackFx { kind: FxKind::Delay, a: 130, b: 90, c: 90 };
    p.tracks[SAMP].brain_link = true;
    p.tracks[SAMP].fx = TrackFx { kind: FxKind::Reverb, a: 190, b: 150, c: 100 };
    p.tracks[F].brain_link = true;
    p.tracks[F].fx = TrackFx { kind: FxKind::Reverb, a: 200, b: 160, c: 110 };
    let piano = &mut p.tracks[G];
    piano.brain_link = true;
    piano.players = Players { mode: PlayMode::Chord, chord: ChordType::Brain, speed: 1, octaves: 1 };
    piano.fx = TrackFx { kind: FxKind::Reverb, a: 140, b: 120, c: 80 };
    p.tracks[H].fx = TrackFx { kind: FxKind::Delay, a: 150, b: 120, c: 90 };
    p.tracks[H].send_b = 40;
    p.tracks[H].pan = 74;
    // ---- A, the kit: its own kick on every beat, shakers, rims, toms, a clap ----
    let shakers = |p: &mut Project| {
        for s in 0..16 {
            hits(&mut p.tracks[A].steps, &[(s, CHAT, [50, 30, 65, 38][s % 4])]);
        }
    };
    pattern(p, A, 0); // the groove
    p.tracks[A].kit = true;
    shakers(p);
    hits(&mut p.tracks[A].steps, &[(0, KICK, 90), (4, KICK | CLAP, 95), (8, KICK, 88), (12, KICK | CLAP, 95), (3, RIM, 60), (6, RIM, 50), (11, TOM, 55), (14, RIM, 55)]);
    p.tracks[A].steps[11].components.push(every(2));
    pattern(p, A, 1); // intro: shakers and the soft kick
    p.tracks[A].kit = true;
    shakers(p);
    hits(&mut p.tracks[A].steps, &[(0, KICK, 80), (4, KICK, 75), (8, KICK, 80), (12, KICK, 75)]);
    pattern(p, A, 2); // the drop: more rims and toms
    p.tracks[A].kit = true;
    shakers(p);
    hits(&mut p.tracks[A].steps, &[(0, KICK, 92), (4, KICK | CLAP, 98), (8, KICK, 90), (12, KICK | CLAP, 98), (3, RIM, 65), (6, RIM, 55), (7, TOM, 50), (10, RIM, 60), (11, TOM, 60), (14, RIM, 60), (15, TOM, 55)]);
    p.tracks[A].steps[7].components.push(every(1));
    p.tracks[A].steps[15].components.push(every(2));
    pattern(p, A, 3); // break: only shakers
    p.tracks[A].kit = true;
    shakers(p);
    pattern(p, A, 4); // build: rims on every sixteenth, louder
    p.tracks[A].kit = true;
    for s in 0..16 {
        hits(&mut p.tracks[A].steps, &[(s, RIM, 40 + 5 * s as u8)]);
    }
    // ---- B, the log drum: a syncopated line on the chord ----
    pattern(p, B, 0);
    notes(&mut p.tracks[B].steps, &[(0, 36, 110, 60), (3, 36, 85, 50), (6, 43, 100, 60), (8, 36, 70, 40), (10, 48, 105, 60), (13, 43, 90, 50), (14, 46, 80, 40)]);
    p.tracks[B].steps[8].components.push(every(2));
    p.tracks[B].steps[14].components.push(every(1));
    pattern(p, B, 1); // the drop: busier, with a roll
    notes(&mut p.tracks[B].steps, &[(0, 36, 115, 60), (2, 36, 70, 40), (3, 36, 90, 50), (6, 43, 105, 60), (9, 48, 85, 50), (10, 48, 110, 60), (12, 43, 80, 40), (13, 43, 95, 50), (15, 36, 85, 40)]);
    p.tracks[B].steps[15].components.push(C::Ratchet(2));
    // ---- C, the sub: under the chord ----
    pattern(p, CC, 0);
    notes(&mut p.tracks[CC].steps, &[(0, 36, 90, 100)]);
    p.tracks[CC].steps[0].components.push(C::Hold(11));
    // ---- G, the piano: chords across the bar ----
    pattern(p, G, 0);
    notes(&mut p.tracks[G].steps, &[(0, 60, 85, 70), (3, 60, 70, 50), (7, 60, 80, 60), (10, 60, 75, 50), (14, 60, 70, 50)]);
    p.tracks[G].steps[3].components.push(every(2));
    p.tracks[G].steps[14].components.push(every(1));
    pattern(p, G, 1); // break: long chords
    notes(&mut p.tracks[G].steps, &[(0, 60, 80, 100), (8, 60, 70, 100)]);
    p.tracks[G].steps[0].components.push(C::Hold(6));
    p.tracks[G].steps[8].components.push(C::Hold(6));
    // ---- D, the marimba: a phrase ----
    pattern(p, D, 0);
    notes(&mut p.tracks[D].steps, &[(1, 72, 80, 40), (4, 76, 70, 40), (6, 79, 85, 40), (9, 76, 70, 40), (11, 72, 80, 40), (12, 74, 60, 30), (14, 79, 75, 40)]);
    p.tracks[D].steps[12].components.push(every(2));
    // ---- E, the "ah" ----
    pattern(p, SAMP, 0);
    notes(&mut p.tracks[SAMP].steps, &[(0, 72, 80, 100), (8, 79, 70, 100)]);
    p.tracks[SAMP].steps[0].components.push(C::Hold(6));
    p.tracks[SAMP].steps[8].components.push(C::Hold(6));
    p.tracks[SAMP].steps[8].components.push(every(2));
    // ---- F, a cloud ----
    pattern(p, F, 0);
    notes(&mut p.tracks[F].steps, &[(0, 60, 85, 100)]);
    p.tracks[F].steps[0].components.push(C::Hold(15));
    // ---- H, the flute: it plays in the holes of the log drum; a call, and two solos of four bars that never play the same place twice ----
    solo(p, H, 0, &[(1, 5, 2, 72, 84), (1, 7, 6, 75, 98), (2, 2, 2, 77, 90), (2, 4, 1, 75, 80), (2, 11, 5, 72, 94), (4, 3, 2, 70, 84), (4, 8, 1, 72, 88), (4, 9, 6, 67, 92)]);
    solo(p, H, 1, &[(1, 1, 2, 72, 88), (1, 4, 2, 75, 96), (1, 7, 5, 79, 112), (2, 0, 2, 80, 104), (2, 3, 1, 77, 90), (2, 5, 1, 75, 88), (2, 9, 6, 73, 102), (3, 2, 2, 72, 92), (3, 6, 2, 75, 100), (3, 8, 1, 77, 92), (3, 10, 1, 79, 98), (3, 12, 4, 84, 118), (4, 11, 1, 82, 104), (4, 13, 1, 79, 96), (4, 14, 1, 75, 92), (4, 15, 2, 72, 98)]);
    solo(p, H, 2, &[(1, 2, 4, 84, 116), (1, 7, 1, 82, 98), (1, 8, 1, 80, 96), (1, 10, 5, 79, 108), (2, 1, 2, 77, 96), (2, 4, 2, 79, 104), (2, 6, 1, 82, 100), (2, 9, 6, 87, 122), (3, 0, 3, 84, 110), (3, 3, 2, 80, 98), (3, 5, 1, 79, 94), (3, 11, 4, 75, 104), (4, 12, 1, 72, 90), (4, 13, 1, 75, 96), (4, 14, 1, 77, 100), (4, 15, 1, 79, 108)]);
    // the shakers leave holes and the toms fill them, a different one in each bar of eight
    turns(p, 0, &[(1, CHAT, 34, 1, 2), (7, CHAT | TOM, 58, 4, 8), (9, CHAT | RIM, 50, 3, 4), (13, CHAT, 34, 2, 4), (15, CHAT | TOM, 72, 8, 8)]);
    turns(p, 2, &[(1, CHAT, 36, 1, 2), (5, CHAT | TOM, 60, 4, 8), (9, CHAT | RIM, 54, 3, 4), (13, CHAT | TOM, 74, 8, 8)]);
    // ---- the scenes ----
    let prog = h(&[0, 3, 0, 4]); // Fm7, Bbm7, Fm7, Cm7
    let lift = h(&[5, 6, 0, 4]); // Dbmaj7, Eb7, Fm7, Cm7
    //                      A  B  C  D  E  F  G  H
    scene(p, 0, [1, 0, 0, 0, 0, 0, 0, 0], &[B, CC, D, SAMP, H], prog); // intro: shakers, the soft kick, the piano and the cloud
    scene(p, 1, [0, 0, 0, 0, 0, 0, 0, 0], &[CC, D, SAMP, F, H], prog); // groove: the log drum comes in
    scene(p, 2, [0, 0, 0, 0, 0, 0, 0, 0], &[SAMP, F, H], prog); // main: the sub and the marimba
    scene(p, 7, [0, 0, 0, 0, 0, 0, 0, 0], &[SAMP, F, D], prog); // the flute calls, in the place of the marimba
    scene(p, 3, [3, 0, 0, 0, 0, 0, 1, 0], &[CC, D], lift); // break: the log drum alone with long chords, the "ah" and the flute
    scene(p, 4, [4, 0, 0, 0, 0, 0, 1, 0], &[B, CC, D, H], h(&[4])); // build: rims
    scene(p, 5, [2, 1, 0, 0, 0, 0, 0, 1], &[D], prog); // drop: the log drum busier, and the flute takes off
    scene(p, 8, [2, 1, 0, 0, 0, 0, 0, 2], &[], lift); // again, higher, over chords that lift
    scene(p, 6, [1, 0, 0, 0, 0, 0, 0, 0], &[CC, D, SAMP], prog); // outro
    balance(p, AMAPIANO_MIX);
    finish(p, &[(0, 8), (1, 8), (2, 8), (7, 8), (3, 8), (4, 4), (5, 8), (8, 8), (6, 8)], prog);
}

pub fn project(i: usize) -> Project {
    let mut p = Project::default();
    match i {
        // 0 · house: a whole song (see `house_song`); here the settings of the tracks, the patterns are made there
        0 => {
            p.bpm = 122.0;
            p.swing = 0.54;
            p.brain = brain(9, Scale::Minor, ChordKind::Seventh, &[0, 3]);
            p.tracks[CC].brain_link = true;
            p.tracks[D].brain_link = true; // the hook: notes on the chord that sounds
            p.tracks[D].fx = TrackFx { kind: FxKind::Delay, a: 150, b: 90, c: 100 };
            let organ = &mut p.tracks[MACRO];
            organ.brain_link = true;
            organ.players = Players { mode: PlayMode::Chord, chord: ChordType::Brain, speed: 0, octaves: 1 };
            organ.fx = TrackFx { kind: FxKind::Phaser, a: 66, b: 190, c: 255 }; // the electric piano through a slow phaser
            organ.send_a = 45; // its echo is the shared one
            let pad = &mut p.tracks[SAMP];
            pad.brain_link = true;
            pad.players = Players { mode: PlayMode::Chord, chord: ChordType::Brain, speed: 0, octaves: 1 };
            pad.fx = TrackFx { kind: FxKind::Reverb, a: 170, b: 150, c: 80 };
            house_song(&mut p);
        }
        // 1 · techno: a melodic techno song (see `techno_song`)
        1 => techno_song(&mut p),
        2 => garage_song(&mut p),
        3 => dnb_song(&mut p),
        4 => trance_song(&mut p),
        5 => amapiano_song(&mut p),
        6 => ambient_song(&mut p),
        7 => lofi_song(&mut p),
        8 => daybreak_song(&mut p),
        _ => horizon_song(&mut p),
    }
    p
}

/// The balance of the eight styles, measured track by track: the share of its level that each track keeps (A to H).
const HOUSE_MIX: [f32; 8] = [1.25, 1.05, 1.20, 1.25, 1.00, 1.25, 0.64, 0.44];
const TECHNO_MIX: [f32; 8] = [1.08, 0.77, 1.02, 1.25, 0.88, 1.05, 0.82, 0.32];
const GARAGE_MIX: [f32; 8] = [1.15, 0.82, 0.95, 1.25, 1.10, 1.25, 0.80, 0.58];
const DNB_MIX: [f32; 8] = [1.00, 0.82, 0.135, 1.25, 0.85, 1.20, 0.66, 0.80];
const TRANCE_MIX: [f32; 8] = [1.25, 0.85, 1.20, 1.25, 1.00, 1.20, 1.10, 1.00];
const AMAPIANO_MIX: [f32; 8] = [1.10, 0.27, 1.00, 1.25, 1.20, 1.20, 0.60, 0.72];
const AMBIENT_MIX: [f32; 8] = [1.20, 1.00, 0.90, 1.25, 0.70, 0.98, 0.75, 0.40];
const LOFI_MIX: [f32; 8] = [1.25, 0.95, 1.00, 1.25, 1.15, 1.00, 0.88, 0.95];

/// The presets of each piece, by track A to H (`""`: as it comes), and how much of the level of its instruments it keeps.
const PRESETS: [([&str; 8], f32); 10] = [
    (["", "punch", "round", "nylon", "bell", "bells", "rhodes", "choir"], 0.55),
    (["", "punch", "pluck", "harp", "bell", "tonal", "", "squelch"], 0.7),
    (["", "tight", "slide", "nylon", "voice", "bells", "jazz", "ah"], 0.7),
    (["", "punch", "growl", "harp", "voice", "bells", "pad", "section"], 0.7),
    (["", "hard", "round", "nylon", "trance", "bells", "supersaw", "tonal"], 0.7),
    (["", "deep", "sub", "nylon", "voice", "bells", "rhodes", "flute"], 0.7),
    (["", "soft", "sub", "harp", "cinema", "bells", "shaku", "choir"], 0.8),
    (["", "soft", "sub", "nylon", "voice", "glitch", "soft", "clarinet"], 0.7),
    (["tight", "bell", "sub", "stab", "pad", "oh", "tonal", "squelch"], 0.7),
    (["", "cello", "velvet", "glass", "strings", "flute", "tonal", "spicc"], 0.7),
];

/// A new, empty project: the standard instruments as they come and nothing in the steps (a tap on an empty place of FILE).
pub fn blank() -> ProjectFile {
    let mut project = Project::default();
    project.bpm = 120.0;
    ProjectFile { project, instruments: instruments([""; 8], 1.0) }
}

/// What each piece changes in its instruments after the preset, by track: knobs (index, value; a level given here is kept as it is, not
/// scaled by the piece's gain), and the sounds of its kit (sound, tune, decay, tone, snap, body, level, pan). They were set by rendering
/// every track of the piece alone and measuring it (docs/instruments.md §9).
pub type Knobs = &'static [(usize, &'static [(usize, f32)])];
pub type Kit = &'static [(usize, [f32; 7])];

/// House: the hook is a soft string, the chords an electric piano (the macro's `fm`), the pad the bell sound played slowly, the cloud the
/// bells, low and quiet; the kit has the clap and the snare forward and the hats back.
const HOUSE_KNOBS: Knobs = &[
    (3, &[(7, 1.0)]),
    (4, &[(4, 0.25), (5, 0.60), (7, 0.18)]),
    (5, &[(2, 0.60), (4, 0.25), (7, 0.18)]), // longer grains (a cleaner tone); TUNE an octave down (a fraction of one would leave the key)
    (6, &[(4, 0.45), (7, 0.50)]), // the tines, as an electric piano
    (2, &[(7, 0.45)]),
    (7, &[(4, 0.28), (5, 0.4), (6, 0.95), (7, 0.36)]),
];
const HOUSE_KIT: Kit = &[
    (1, [0.5, 0.40, 0.45, 0.55, 0.60, 0.95, 0.5]),
    (2, [0.5, 0.12, 0.42, 0.5, 0.5, 0.42, 0.38]),
    (3, [0.5, 0.30, 0.42, 0.5, 0.5, 0.44, 0.62]),
    (5, [0.5, 0.38, 0.55, 0.5, 0.55, 1.0, 0.5]),
    (6, [0.5, 0.12, 0.45, 0.5, 0.5, 0.65, 0.45]),
    (7, [0.5, 0.80, 0.50, 0.5, 0.5, 0.35, 0.6]),
];
/// Techno: the arpeggio is the macro's `va filter` (TIMBRE is its filter: the build opens it), short; the pad the bell sound played slowly;
/// the air the granular's bells an octave down; the kit has a dry clap, a snare for the rolls and quiet hats.
const TECHNO_KNOBS: Knobs = &[
    (2, &[(7, 0.85)]),
    (3, &[(2, 0.45), (7, 0.80)]),
    (4, &[(4, 0.45), (5, 0.70), (7, 0.16)]),
    (5, &[(4, 0.6), (5, 0.9), (6, 0.8), (7, 0.24)]),
    (6, &[(0, 0.0208), (2, 0.30), (4, 0.35), (7, 0.55)]),
    (7, &[(7, 0.34)]),
];
const TECHNO_KIT: Kit = &[
    (1, [0.5, 0.35, 0.50, 0.65, 0.50, 0.80, 0.5]),
    (2, [0.5, 0.10, 0.45, 0.5, 0.5, 0.30, 0.40]),
    (3, [0.5, 0.25, 0.45, 0.5, 0.5, 0.32, 0.60]),
    (4, [0.5, 0.35, 0.45, 0.5, 0.5, 0.55, 0.55]),
    (5, [0.5, 0.30, 0.50, 0.6, 0.45, 1.0, 0.5]),
    (6, [0.5, 0.10, 0.50, 0.5, 0.5, 0.55, 0.40]),
    (7, [0.5, 0.85, 0.45, 0.5, 0.5, 0.35, 0.5]),
];
/// Garage: the organ is the macro's analog voice, short (its phase distortion was shrill, 3.6 kHz); the voice chops quiet; the breath the
/// granular's bells an octave down; the kick up to sit over the bass; the kit crisp.
const GARAGE_KNOBS: Knobs = &[
    (1, &[(7, 0.75)]),
    (2, &[(7, 0.38)]),
    (3, &[(7, 1.0)]),
    (4, &[(7, 0.20)]),
    (5, &[(2, 0.6), (4, 0.25), (7, 0.25)]),
    (6, &[(2, 0.9), (5, 0.12), (7, 0.36)]), // the organ, short, with its click
    (7, &[(4, 0.06), (5, 0.22), (6, 0.25), (7, 0.34)]), // quick to speak, so that it can be cut
];
const GARAGE_KIT: Kit = &[
    (1, [0.55, 0.30, 0.55, 0.70, 0.45, 0.80, 0.5]),
    (2, [0.5, 0.08, 0.55, 0.5, 0.5, 0.38, 0.40]),
    (3, [0.5, 0.25, 0.55, 0.5, 0.5, 0.35, 0.60]),
    (4, [0.5, 0.30, 0.50, 0.5, 0.5, 0.50, 0.60]),
    (5, [0.5, 0.30, 0.55, 0.6, 0.5, 0.80, 0.5]),
    (6, [0.5, 0.10, 0.55, 0.5, 0.5, 0.55, 0.40]),
    (7, [0.5, 0.80, 0.50, 0.5, 0.5, 0.30, 0.5]),
];
/// Dnb: the pad is the macro's analog voice held long; the reese the bass's growl; the shimmer the granular's bells, long grains, quiet.
const DNB_KNOBS: Knobs = &[
    (2, &[(7, 0.30)]), // the reese is loud by nature (it was at -14 dB): down under the kick
    (3, &[(7, 0.6)]),
    (4, &[(4, 0.40), (5, 0.70), (7, 1.0)]),
    (5, &[(2, 0.6), (7, 0.20)]),
    (6, &[(4, 0.5), (5, 0.6), (7, 0.30)]),
    (7, &[(4, 0.45), (5, 0.5), (7, 0.45)]),
];
const DNB_KIT: Kit = &[
    (1, [0.55, 0.35, 0.55, 0.80, 0.55, 0.90, 0.5]),
    (2, [0.5, 0.08, 0.50, 0.5, 0.5, 0.35, 0.42]),
    (3, [0.5, 0.25, 0.50, 0.5, 0.5, 0.35, 0.58]),
    (6, [0.5, 0.10, 0.50, 0.5, 0.5, 0.50, 0.45]),
    (7, [0.5, 0.85, 0.45, 0.5, 0.5, 0.30, 0.5]),
];
/// Trance: the lead is the macro's swarm; the gated pad the bell with a short attack; the air the granular's bells, quiet.
const TRANCE_KNOBS: Knobs = &[
    (2, &[(7, 0.40)]),
    (3, &[(7, 1.0)]),
    (4, &[(4, 0.10), (5, 0.35), (7, 0.26)]),
    (5, &[(2, 0.6), (7, 0.18)]),
    (6, &[(2, 0.85), (4, 0.06), (5, 0.45), (7, 0.36)]), // the lead leads
    (7, &[(4, 0.6), (5, 0.9), (6, 0.8), (7, 0.24)]),
];
const TRANCE_KIT: Kit = &[
    (1, [0.5, 0.35, 0.55, 0.70, 0.5, 0.85, 0.5]),
    (2, [0.5, 0.10, 0.50, 0.5, 0.5, 0.32, 0.42]),
    (3, [0.5, 0.30, 0.50, 0.5, 0.5, 0.40, 0.58]),
    (5, [0.5, 0.35, 0.50, 0.6, 0.5, 0.95, 0.5]),
    (7, [0.5, 0.90, 0.45, 0.5, 0.5, 0.35, 0.5]),
];
/// Amapiano: the log drum is the KickSyn tuned low with a long decay and little punch; the piano the macro's `fm`; the marimba the
/// resonator's nylon string, short (its bells were shrill, its muted string too quiet); the cloud the granular's bells; the kit's own kick soft and round, the shakers quiet.
const AMAPIANO_KNOBS: Knobs = &[
    (1, &[(0, 0.5624), (1, 0.62), (2, 0.15), (3, 0.30), (4, 0.10), (5, 0.25), (7, 0.35)]), // TUNE 65.4 Hz: note 36 is a C2, so the log drum plays the chord's notes
    (2, &[(7, 0.20)]),
    (3, &[(4, 0.30), (7, 1.0)]),
    (4, &[(7, 0.40)]),
    (5, &[(2, 0.6), (7, 0.22)]),
    (6, &[(4, 0.45), (5, 0.35), (7, 0.50)]),
    (7, &[(4, 0.16), (7, 0.42)]),
];
const AMAPIANO_KIT: Kit = &[
    (0, [0.45, 0.40, 0.40, 0.3, 0.6, 0.60, 0.5]),
    (2, [0.5, 0.08, 0.50, 0.5, 0.5, 0.32, 0.42]),
    (4, [0.5, 0.35, 0.45, 0.5, 0.5, 0.55, 0.60]),
    (5, [0.5, 0.30, 0.55, 0.6, 0.5, 0.75, 0.5]),
    (6, [0.5, 0.12, 0.55, 0.5, 0.5, 0.55, 0.38]),
];
/// Ambient: the pad is the macro's analog voice held long; the bells the resonator's harp, long (its bells ring on partials outside the key); the glass slow; the cloud long grains an
/// octave down; the heartbeat the KickSyn soft and long.
const AMBIENT_KNOBS: Knobs = &[
    (1, &[(1, 0.60), (2, 0.20), (7, 0.55)]),
    (2, &[(7, 0.25)]),
    (3, &[(2, 0.40), (7, 1.0)]),
    (4, &[(4, 0.80), (5, 0.80), (7, 0.36)]),
    (5, &[(2, 0.7), (4, 0.25), (7, 0.60)]),
    (6, &[(1, 0.6), (4, 0.5), (5, 0.6), (7, 0.45)]),
    (7, &[(0, 0.5), (4, 0.95), (5, 0.9), (6, 1.0), (7, 0.36)]), // from nothing: two seconds to come up
];
const AMBIENT_KIT: Kit = &[(2, [0.5, 0.10, 0.40, 0.5, 0.5, 0.35, 0.40]), (6, [0.5, 0.15, 0.40, 0.5, 0.5, 0.45, 0.60])];
/// Lo-fi: the keys are the macro's `fm`, soft; the "ah" an octave down; the crackle the granular's glitch, small and quiet; the kit dull.
const LOFI_KNOBS: Knobs = &[
    (1, &[(7, 0.9)]),
    (2, &[(7, 0.25)]),
    (3, &[(7, 1.0)]),
    (4, &[(3, 0.25), (7, 0.40)]),
    (5, &[(2, 0.1), (7, 0.08)]),
    (6, &[(1, 0.3), (7, 0.55)]),
    (7, &[(4, 0.25), (7, 0.36)]),
];
const LOFI_KIT: Kit = &[
    (1, [0.4167, 0.30, 0.25, 0.40, 0.65, 0.95, 0.5]), // the snare on D, the key
    (2, [0.5, 0.08, 0.30, 0.5, 0.5, 0.40, 0.42]),
    (3, [0.5, 0.25, 0.30, 0.5, 0.5, 0.40, 0.58]),
    (6, [0.5, 0.10, 0.35, 0.5, 0.5, 0.55, 0.45]),
];
const KNOBS: [Knobs; 10] = [HOUSE_KNOBS, TECHNO_KNOBS, GARAGE_KNOBS, DNB_KNOBS, TRANCE_KNOBS, AMAPIANO_KNOBS, AMBIENT_KNOBS, LOFI_KNOBS, DAYBREAK_KNOBS, HORIZON_KNOBS];
const KITS: [Kit; 10] = [HOUSE_KIT, TECHNO_KIT, GARAGE_KIT, DNB_KIT, TRANCE_KIT, AMAPIANO_KIT, AMBIENT_KIT, LOFI_KIT, DAYBREAK_KIT, HORIZON_KIT];

const DAYBREAK_KNOBS: Knobs = &[
    (1, &[(1, 0.5), (2, 0.5), (4, 0.6), (5, 0.45), (7, 0.36)]),
    (2, &[(1, 0.22), (7, 0.3)]),
    (3, &[(0, 0.4), (4, 0.0), (5, 0.3), (7, 0.38)]),
    (4, &[(0, 0.45), (2, 0.62), (4, 0.4), (5, 0.45), (7, 0.22)]),
    (5, &[(2, 0.08), (4, 0.22), (5, 0.45), (6, 0.5), (7, 0.15)]),
    (6, &[(1, 0.988), (4, 0.6), (5, 0.9), (6, 0.8), (7, 0.24)]),
    (7, &[(7, 0.2)]),
];
const DAYBREAK_KIT: Kit = &[
    (0, [0.45, 0.42, 0.45, 0.65, 0.6, 1.0, 0.5]),
    (1, [0.5, 0.35, 0.55, 0.70, 0.5, 1.0, 0.5]),
    (2, [0.5, 0.10, 0.50, 0.5, 0.5, 0.45, 0.42]),
    (3, [0.5, 0.30, 0.50, 0.5, 0.5, 0.55, 0.58]),
    (5, [0.5, 0.35, 0.50, 0.6, 0.5, 1.0, 0.5]),
    (7, [0.5, 0.90, 0.45, 0.5, 0.5, 0.45, 0.5]),
];

/// Horizon: the solo is the cello with a long bow, the strings and the brass one poly whose cutoff is played, the kit a big room of toms.
const HORIZON_KNOBS: Knobs = &[
    (1, &[(4, 0.42), (5, 0.45), (7, 0.62)]),
    (2, &[(1, 0.85), (2, 0.26), (4, 0.15), (5, 0.35), (7, 0.62)]),
    (3, &[(5, 0.45), (7, 0.34)]),
    (4, &[(2, 0.45), (4, 0.4), (5, 0.5), (7, 0.36)]),
    (5, &[(3, 0.5), (7, 0.55)]),
    (6, &[(1, 1.0), (4, 0.55), (5, 0.85), (6, 0.9), (7, 0.22)]),
    (7, &[(7, 0.55)]),
];
const HORIZON_KIT: Kit = &[
    (0, [0.38, 0.62, 0.40, 0.55, 0.70, 1.0, 0.5]),
    (1, [0.42, 0.55, 0.45, 0.60, 0.70, 0.9, 0.5]),
    (2, [0.5, 0.10, 0.50, 0.5, 0.5, 0.40, 0.40]),
    (3, [0.5, 0.35, 0.50, 0.5, 0.5, 0.42, 0.60]),
    (4, [0.30, 0.70, 0.40, 0.55, 0.70, 0.85, 0.44]),
    (5, [0.45, 0.50, 0.45, 0.6, 0.5, 0.80, 0.56]),
    (6, [0.40, 0.20, 0.45, 0.5, 0.6, 0.60, 0.62]),
    (7, [0.45, 1.0, 0.45, 0.5, 0.5, 0.55, 0.5]),
];

/// What piece `i` puts on its instruments: the preset of each track and the share of the level it keeps, its knobs and its kit (the
/// twin carries a copy, checked by `tests/twin_pieces.rs`).
pub fn voicing(i: usize) -> ([&'static str; 8], f32, Knobs, Kit) {
    let i = i.min(COUNT - 1);
    (PRESETS[i].0, PRESETS[i].1, KNOBS[i], KITS[i])
}

pub fn file(i: usize) -> ProjectFile {
    let i = i.min(COUNT - 1);
    let (names, gain) = (PRESETS[i].0, PRESETS[i].1);
    let layout = layout(i);
    let mut instruments = instruments_in(&layout, names, gain);
    if !KITS[i].is_empty() {
        instruments[0] = inst_with("drums", names[0], gain, &[], KITS[i]);
    }
    for &(t, extra) in KNOBS[i] {
        instruments[t] = inst_with(layout[t], names[t], gain, extra, &[]);
    }
    ProjectFile { project: project(i), instruments }
}

#[cfg(test)]
mod tests {
    use super::*;

    // F-F03: the screen and the controller count the same factory projects
    #[test]
    fn the_screen_counts_the_same_factory_projects() {
        assert_eq!(COUNT, octachrome_ui::FACTORY_PROJECTS);
        assert_eq!(NAMES.len(), COUNT);
    }

    // F-F03
    #[test]
    fn the_ten_factory_projects_load_and_differ() {
        let mut seen = Vec::new();
        for i in 0..COUNT {
            let f = file(i);
            assert!(ProjectFile::decode(&f.encode()).is_some(), "{} round-trips", NAMES[i]);
            assert!(!seen.contains(&f.project), "{} differs from the others", NAMES[i]);
            seen.push(f.project);
        }
    }
}
