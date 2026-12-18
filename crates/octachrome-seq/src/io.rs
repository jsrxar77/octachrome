//! Saving and loading a [`Project`] as bytes (the FILE button). A plain, versioned binary
//! format written by hand: no dependencies, and a file from a newer version is refused, not
//! misread. The instruments' own state is stored next to it by the `octachrome` crate.

use crate::{
    brain::{Brain, BrainMode, ChordKind, ChordSlot, Scale, MAX_PROGRESSION},
    project::{Division, Project, Track},
    rack::{ChordType, FxKind, Lfo, LfoShape, PlayMode, Players, TrackFx, LFO_TARGETS},
    step::{Step, StepComponent},
    MAX_STEPS, TRACKS,
};

/// Version 2 adds the players, the effect and the LFO of each track; a version 1 file still opens (those are then off).
/// Version 3 adds the level and the pan of each track; an older file still opens (the tracks are then at the default level, centred).
/// Version 4 adds the master compressor after the tracks; an older file still opens (it is then at its defaults, which do nothing).
/// Version 5 adds the master EQ after the compressor; an older file still opens (it is then flat).
/// Version 12 adds, at the very end, the tempo sync of the LFO and the second LFO of each track; an older file still opens (they are then off).
/// Version 6 adds the two sends of each track and the settings of the sends' effects after the EQ; an older file still opens (nothing is sent).
pub const VERSION: u8 = 12;

/// How many compressor and sends settings versions 4 to 6 wrote: later ones are appended at the end, so those files still open.
const COMP_V4: usize = 6;
const SENDS_V6: usize = 4;

struct W(Vec<u8>);
impl W {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn i8(&mut self, v: i8) {
        self.0.push(v as u8);
    }
    fn f32(&mut self, v: f32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u64(&mut self, v: u64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
}

struct R<'a>(&'a [u8]);
impl R<'_> {
    fn u8(&mut self) -> Option<u8> {
        let (&b, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(b)
    }
    fn i8(&mut self) -> Option<i8> {
        self.u8().map(|b| b as i8)
    }
    fn f32(&mut self) -> Option<f32> {
        let b = self.0.get(..4)?;
        let v = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        self.0 = &self.0[4..];
        Some(v)
    }
    fn u64(&mut self) -> Option<u64> {
        let b = self.0.get(..8)?;
        let v = u64::from_le_bytes(b.try_into().ok()?);
        self.0 = &self.0[8..];
        Some(v)
    }
}

fn component(w: &mut W, c: &StepComponent) {
    use StepComponent::*;
    match *c {
        None => w.u8(0),
        Ratchet(n) => {
            w.u8(1);
            w.u8(n)
        }
        Chance(p) => {
            w.u8(2);
            w.u8(p)
        }
        Every { n, of } => {
            w.u8(3);
            w.u8(n);
            w.u8(of)
        }
        Velocity(v) => {
            w.u8(4);
            w.i8(v)
        }
        Transpose(v) => {
            w.u8(5);
            w.i8(v)
        }
        Octave(v) => {
            w.u8(6);
            w.i8(v)
        }
        Hold(n) => {
            w.u8(7);
            w.u8(n)
        }
        Delay(n) => {
            w.u8(8);
            w.u8(n)
        }
        RandomNote(n) => {
            w.u8(9);
            w.u8(n)
        }
        ParamLock { index, value } => {
            w.u8(10);
            w.u8(index);
            w.u8(value)
        }
    }
}

fn read_component(r: &mut R) -> Option<StepComponent> {
    use StepComponent::*;
    Some(match r.u8()? {
        0 => None,
        1 => Ratchet(r.u8()?),
        2 => Chance(r.u8()?),
        3 => Every { n: r.u8()?, of: r.u8()? },
        4 => Velocity(r.i8()?),
        5 => Transpose(r.i8()?),
        6 => Octave(r.i8()?),
        7 => Hold(r.u8()?),
        8 => Delay(r.u8()?),
        9 => RandomNote(r.u8()?),
        10 => ParamLock { index: r.u8()?, value: r.u8()? },
        _ => return Option::None,
    })
}

fn write_step(w: &mut W, s: &Step) {
    w.u8(s.active as u8);
    w.u8(s.note);
    w.u8(s.velocity);
    w.u8(s.gate);
    w.u8(s.lanes);
    w.u8(s.components.as_slice().len() as u8);
    for c in s.components.iter() {
        component(w, c);
    }
}

fn read_step(r: &mut R) -> Option<Step> {
    let mut st = Step::default();
    st.active = r.u8()? != 0;
    st.note = r.u8()?.min(127);
    st.velocity = r.u8()?.clamp(1, 127);
    st.gate = r.u8()?.clamp(1, 100);
    st.lanes = r.u8()?;
    for _ in 0..r.u8()? {
        let c = read_component(r)?;
        st.components.push(c);
    }
    Some(st)
}

/// The project as bytes.
pub fn encode(p: &Project) -> Vec<u8> {
    let mut w = W(Vec::new());
    w.u8(VERSION);
    w.f32(p.bpm);
    w.f32(p.swing);
    w.u64(p.seed);
    write_brain(&mut w, &p.brain);
    for t in &p.tracks {
        w.u8(t.length);
        w.u8(Division::ALL.iter().position(|d| *d == t.division).unwrap_or(2) as u8);
        w.u8(t.brain_link as u8 | (t.muted as u8) << 1 | (t.kit as u8) << 2);
        w.u8(PlayMode::ALL.iter().position(|m| *m == t.players.mode).unwrap_or(0) as u8);
        w.u8(ChordType::ALL.iter().position(|c| *c == t.players.chord).unwrap_or(0) as u8);
        w.u8(t.players.speed);
        w.u8(t.players.octaves);
        w.u8(FxKind::ALL.iter().position(|k| *k == t.fx.kind).unwrap_or(0) as u8);
        w.u8(t.fx.a);
        w.u8(t.fx.b);
        w.u8(t.fx.c);
        w.u8(LfoShape::ALL.iter().position(|k| *k == t.lfo.shape).unwrap_or(0) as u8);
        w.u8(t.lfo.rate);
        w.u8(t.lfo.depth);
        w.u8(t.lfo.target);
        w.u8(t.level);
        w.u8(t.pan);
        for s in &t.steps {
            write_step(&mut w, s);
        }
    }
    for i in 0..COMP_V4 {
        w.u8(p.comp.get(i));
    }
    for i in 0..crate::EQ_PARAMS {
        w.u8(p.eq.get(i));
    }
    for t in &p.tracks {
        w.u8(t.send_a);
        w.u8(t.send_b);
    }
    for i in 0..SENDS_V6 {
        w.u8(p.sends.get(i));
    }
    // version 7: the side-chain of the compressor and where the two sends are taken from
    for i in COMP_V4..crate::COMP_PARAMS {
        w.u8(p.comp.get(i));
    }
    for i in SENDS_V6..crate::SENDS_PARAMS {
        w.u8(p.sends.get(i));
    }
    // version 8: the patterns. For each track the one that is shown, and for each of the sixteen a byte: 0 an empty one, 2 the one that
    // is shown (it is the track's own, written above), 1 one with something in it, followed by its length, division, kit and steps
    for t in 0..TRACKS {
        w.u8(p.current[t]);
        for i in 0..crate::PATTERNS {
            let pat = p.pattern(t, i).unwrap_or_default();
            if i == p.current[t] as usize {
                w.u8(2);
            } else if pat == crate::Pattern::default() {
                w.u8(0);
            } else {
                w.u8(1);
                w.u8(pat.length);
                w.u8(Division::ALL.iter().position(|d| *d == pat.division).unwrap_or(2) as u8);
                w.u8(pat.kit as u8);
                for s in &pat.steps {
                    write_step(&mut w, s);
                }
            }
        }
    }
    // version 9: the sixteen scenes. A byte each: 0 never stored; 1 stored, followed by the pattern of each track and the mutes
    for sc in &p.scenes {
        if sc.used {
            w.u8(1);
            for t in 0..TRACKS {
                w.u8(sc.pattern[t]);
            }
            w.u8(sc.mute);
            // version 11: and its harmony
            write_brain(&mut w, &sc.brain);
        } else {
            w.u8(0);
        }
    }
    // version 10: the song. Whether it is followed, how many steps, and a scene and a number of bars for each
    w.u8(p.song.on as u8);
    w.u8(p.song.len);
    for s in &p.song.steps[..p.song.len as usize] {
        w.u8(s.scene);
        w.u8(s.bars);
    }
    // version 12: the sync of the first LFO and the whole second one, for each track
    for t in &p.tracks {
        w.u8(t.lfo.sync);
        w.u8(LfoShape::ALL.iter().position(|k| *k == t.lfo2.shape).unwrap_or(0) as u8);
        w.u8(t.lfo2.rate);
        w.u8(t.lfo2.depth);
        w.u8(t.lfo2.target);
        w.u8(t.lfo2.sync);
    }
    w.0
}

/// The harmony: key, scale, mode, number of chords and each chord (a degree, a kind and a length).
fn write_brain(w: &mut W, b: &Brain) {
    w.u8(b.key);
    w.u8(Scale::ALL.iter().position(|s| *s == b.scale).unwrap_or(0) as u8);
    w.u8(b.mode as u8);
    w.u8(b.len);
    for slot in &b.progression {
        w.u8(slot.degree);
        w.u8(slot.kind as u8);
        w.u8(slot.length);
    }
}

fn read_brain(r: &mut R) -> Option<Brain> {
    let key = r.u8()?;
    let scale = *Scale::ALL.get(r.u8()? as usize)?;
    let mode = match r.u8()? {
        0 => BrainMode::Transpose,
        1 => BrainMode::Chord,
        2 => BrainMode::Scale,
        _ => return None,
    };
    let len = r.u8()?;
    let mut progression = [ChordSlot::default(); MAX_PROGRESSION];
    for slot in progression.iter_mut() {
        slot.degree = r.u8()?;
        slot.kind = match r.u8()? {
            0 => ChordKind::Triad,
            1 => ChordKind::Seventh,
            2 => ChordKind::Sus2,
            3 => ChordKind::Sus4,
            _ => return None,
        };
        slot.length = r.u8()?;
    }
    Some(Brain { key: key % 12, scale, mode, progression, len: len.clamp(1, MAX_PROGRESSION as u8), live: None })
}

/// A project from bytes, or `None` if they are not a project of a version this build knows.
pub fn decode(data: &[u8]) -> Option<Project> {
    let mut r = R(data);
    let version = r.u8()?;
    if !(1..=VERSION).contains(&version) {
        return None;
    }
    let mut p = Project::default();
    p.bpm = r.f32()?.clamp(20.0, 300.0);
    p.swing = r.f32()?.clamp(0.5, 0.75);
    p.seed = r.u64()?;
    p.brain = read_brain(&mut r)?;
    for t in p.tracks.iter_mut().take(TRACKS) {
        let mut tr = Track::default();
        tr.length = r.u8()?.clamp(1, MAX_STEPS as u8);
        tr.division = *Division::ALL.get(r.u8()? as usize)?;
        let flags = r.u8()?;
        (tr.brain_link, tr.muted, tr.kit) = (flags & 1 != 0, flags & 2 != 0, flags & 4 != 0);
        if version >= 2 {
            tr.players = Players {
                mode: *PlayMode::ALL.get(r.u8()? as usize)?,
                chord: *ChordType::ALL.get(r.u8()? as usize)?,
                speed: r.u8()?.min(4),
                octaves: r.u8()?.clamp(1, 3),
            };
            tr.fx = TrackFx { kind: *FxKind::ALL.get(r.u8()? as usize)?, a: r.u8()?, b: r.u8()?, c: r.u8()? };
            tr.lfo = Lfo {
                shape: *LfoShape::ALL.get(r.u8()? as usize)?,
                rate: r.u8()?,
                depth: r.u8()?,
                target: r.u8()?.min(LFO_TARGETS - 1),
                sync: 0,
            };
        }
        if version >= 3 {
            tr.level = r.u8()?.min(127);
            tr.pan = r.u8()?.min(127);
        }
        for s in tr.steps.iter_mut() {
            *s = read_step(&mut r)?;
        }
        *t = tr;
    }
    if version >= 4 {
        for i in 0..COMP_V4 {
            let v = r.u8()?;
            p.comp.set(i, v);
        }
    }
    if version >= 5 {
        for i in 0..crate::EQ_PARAMS {
            let v = r.u8()?;
            p.eq.set(i, v);
        }
    }
    if version >= 6 {
        for t in p.tracks.iter_mut() {
            t.send_a = r.u8()?.min(127);
            t.send_b = r.u8()?.min(127);
        }
        for i in 0..SENDS_V6 {
            let v = r.u8()?;
            p.sends.set(i, v);
        }
    }
    if version >= 7 {
        for i in COMP_V4..crate::COMP_PARAMS {
            let v = r.u8()?;
            p.comp.set(i, v);
        }
        for i in SENDS_V6..crate::SENDS_PARAMS {
            let v = r.u8()?;
            p.sends.set(i, v);
        }
    }
    if version >= 8 {
        for t in 0..TRACKS {
            p.current[t] = r.u8()?.min(crate::PATTERNS as u8 - 1);
            for i in 0..crate::PATTERNS {
                match r.u8()? {
                    0 | 2 => {}
                    1 => {
                        let mut pat = crate::Pattern::default();
                        pat.length = r.u8()?.clamp(1, MAX_STEPS as u8);
                        pat.division = *Division::ALL.get(r.u8()? as usize)?;
                        pat.kit = r.u8()? != 0;
                        for s in pat.steps.iter_mut() {
                            *s = read_step(&mut r)?;
                        }
                        p.stored[t][i] = pat;
                    }
                    _ => return None,
                }
            }
        }
    }
    if version >= 9 {
        for sc in p.scenes.iter_mut() {
            match r.u8()? {
                0 => {}
                1 => {
                    sc.used = true;
                    for t in 0..TRACKS {
                        sc.pattern[t] = r.u8()?.min(crate::PATTERNS as u8 - 1);
                    }
                    sc.mute = r.u8()?;
                    // before version 11 a scene had no harmony of its own: it keeps the project's
                    sc.brain = if version >= 11 { read_brain(&mut r)? } else { p.brain };
                }
                _ => return None,
            }
        }
    }
    if version >= 10 {
        p.song.on = r.u8()? != 0;
        let len = r.u8()?;
        if len as usize > crate::SONG_STEPS {
            return None;
        }
        p.song.len = len;
        for s in p.song.steps[..len as usize].iter_mut() {
            s.scene = r.u8()?.min(crate::SCENES as u8 - 1);
            s.bars = r.u8()?.clamp(1, 16);
        }
    }
    if version >= 12 {
        for t in p.tracks.iter_mut() {
            t.lfo.sync = r.u8()?.min(crate::rack::LFO_SYNC.len() as u8);
            t.lfo2 = Lfo {
                shape: *LfoShape::ALL.get(r.u8()? as usize)?,
                rate: r.u8()?,
                depth: r.u8()?,
                target: r.u8()?.min(LFO_TARGETS - 1),
                sync: r.u8()?.min(crate::rack::LFO_SYNC.len() as u8),
            };
        }
    }
    Some(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What version 6 adds at the end: two bytes of sends for each track and the settings of the effects.
    const SENDS_BYTES: usize = 2 * TRACKS + SENDS_V6;
    /// What version 7 adds after that: the side-chain setting and the two taps.
    const V7_BYTES: usize = (crate::COMP_PARAMS - COMP_V4) + (crate::SENDS_PARAMS - SENDS_V6);
    /// What version 8 adds after that, for a project with a single pattern each: the shown one and a byte for each of the sixteen.
    const V8_BYTES: usize = TRACKS * (1 + crate::PATTERNS);
    /// What version 9 adds after that, for a project with no scenes: a byte for each of the sixteen.
    const V9_BYTES: usize = crate::SCENES;
    /// What version 10 adds after that, for a project with no song: whether it is followed and how many steps.
    const V10_BYTES: usize = 2;

    /// What version 12 adds at the very end: six bytes for each track.
    const V12_BYTES: usize = 6 * TRACKS;
    /// A current file without its last part (the one of version 12), the start of every older file.
    fn encode_before_12(p: &Project) -> Vec<u8> {
        let mut v = encode(p);
        v.truncate(v.len() - V12_BYTES);
        v
    }

    /// The bytes of a version 3 file for `p`: the current ones without the compressor at the end.
    fn as_version_3(p: &Project) -> Vec<u8> {
        let mut v = encode_before_12(p);
        v.truncate(v.len() - COMP_V4 - crate::EQ_PARAMS - SENDS_BYTES - V7_BYTES - V8_BYTES - V9_BYTES - V10_BYTES);
        v[0] = 3;
        v
    }

    // F-F01
    #[test]
    fn a_project_round_trips_through_bytes() {
        let mut p = Project::default();
        p.bpm = 97.5;
        p.swing = 0.6;
        p.brain.key = 7;
        p.brain.scale = Scale::Dorian;
        p.tracks[2].kit = true;
        p.tracks[2].muted = true;
        p.tracks[2].length = 11;
        p.tracks[2].division = Division::Eighth;
        p.tracks[2].steps[3] = Step::kit(0b1010_0001)
            .with(StepComponent::Ratchet(3))
            .with(StepComponent::Every { n: 2, of: 4 })
            .with(StepComponent::Velocity(-20))
            .with(StepComponent::ParamLock { index: 5, value: 200 });
        p.tracks[5].steps[0] = Step::on(61).with(StepComponent::Octave(-1));
        p.tracks[1].players = Players { mode: PlayMode::UpDown, chord: ChordType::MinorSeventh, speed: 3, octaves: 2 };
        p.tracks[1].fx = TrackFx { kind: FxKind::Delay, a: 10, b: 200, c: 77 };
        p.tracks[1].lfo = Lfo { shape: LfoShape::Saw, rate: 33, depth: 250, target: 4, sync: 0 };
        p.tracks[2].level = 31;
        p.tracks[2].pan = 120;
        p.comp = crate::MasterComp { threshold: 90, ratio: 200, attack: 10, release: 250, makeup: 77, mix: 128, side: 150 };
        p.eq = crate::MasterEq { low: 10, mid: 200, freq: 33, high: 250 };
        p.tracks[4].send_a = 90;
        p.tracks[4].send_b = 127;
        p.sends = crate::MasterSends { time: 7, feedback: 200, size: 33, tone: 250, tap_a: 200, tap_b: 30 };
        let bytes = encode(&p);
        let q = decode(&bytes).expect("decodes");
        assert_eq!(q, p);
    }

    // F-F01
    #[test]
    fn a_version_1_file_still_opens_with_the_extras_off() {
        let mut p = Project::default();
        p.bpm = 101.0;
        p.tracks[3].steps[2] = Step::on(50);
        let v3 = as_version_3(&p);
        // no components in this project, so each track is 3 header bytes, 14 extras (version 2's 12 and the level and pan) and 16 steps of 6 bytes
        let head = v3.len() - TRACKS * (3 + 14 + MAX_STEPS * 6);
        let mut v1 = v3[..head].to_vec();
        v1[0] = 1;
        for t in 0..TRACKS {
            let at = head + t * (3 + 14 + MAX_STEPS * 6);
            v1.extend_from_slice(&v3[at..at + 3]);
            v1.extend_from_slice(&v3[at + 17..at + 17 + MAX_STEPS * 6]);
        }
        assert_eq!(decode(&v1).expect("a version 1 file opens"), p);
    }

    // F-F01
    #[test]
    fn a_version_2_file_still_opens_with_the_mix_at_its_defaults() {
        let mut p = Project::default();
        p.tracks[3].steps[2] = Step::on(50);
        p.tracks[4].lfo = Lfo { shape: LfoShape::Saw, rate: 33, depth: 250, target: 4, sync: 0 };
        let v3 = as_version_3(&p);
        let per_track = 3 + 14 + MAX_STEPS * 6;
        let head = v3.len() - TRACKS * per_track;
        let mut v2 = v3[..head].to_vec();
        v2[0] = 2;
        for t in 0..TRACKS {
            let at = head + t * per_track;
            v2.extend_from_slice(&v3[at..at + 15]); // the header and version 2's twelve extras
            v2.extend_from_slice(&v3[at + 17..at + per_track]); // not the level and the pan
        }
        assert_eq!(decode(&v2).expect("a version 2 file opens"), p, "the mix is at its defaults, as the project made it");
    }

    // F-F01
    #[test]
    fn a_version_3_file_still_opens_with_the_compressor_doing_nothing() {
        let mut p = Project::default();
        p.tracks[1].level = 40;
        let q = decode(&as_version_3(&p)).expect("a version 3 file opens");
        assert_eq!(q, p);
        assert_eq!(q.comp, crate::MasterComp::default());
    }

    // F-F01
    #[test]
    fn a_version_4_file_still_opens_with_the_eq_flat() {
        let mut p = Project::default();
        p.comp.threshold = 70;
        let mut v = encode_before_12(&p);
        v.truncate(v.len() - crate::EQ_PARAMS - SENDS_BYTES - V7_BYTES - V8_BYTES - V9_BYTES - V10_BYTES);
        v[0] = 4;
        let q = decode(&v).expect("a version 4 file opens");
        assert_eq!(q, p);
        assert_eq!(q.eq, crate::MasterEq::default());
    }

    // F-F01
    #[test]
    fn a_version_5_file_still_opens_with_nothing_sent() {
        let mut p = Project::default();
        p.eq.low = 30;
        let mut v = encode_before_12(&p);
        v.truncate(v.len() - SENDS_BYTES - V7_BYTES - V8_BYTES - V9_BYTES - V10_BYTES);
        v[0] = 5;
        let q = decode(&v).expect("a version 5 file opens");
        assert_eq!(q, p);
        assert!(q.tracks.iter().all(|t| t.send_a == 0 && t.send_b == 0));
    }

    // F-F01
    #[test]
    fn a_version_6_file_still_opens_with_no_side_chain_and_the_sends_after_the_fader() {
        let mut p = Project::default();
        p.sends.time = 3;
        let mut v = encode_before_12(&p);
        v.truncate(v.len() - V7_BYTES - V8_BYTES - V9_BYTES - V10_BYTES);
        v[0] = 6;
        let q = decode(&v).expect("a version 6 file opens");
        assert_eq!(q, p);
        assert_eq!((q.comp.side, q.sends.tap_a, q.sends.tap_b), (0, 0, 0));
    }

    // F-F01
    #[test]
    fn a_version_7_file_still_opens_with_one_pattern_in_each_track() {
        let mut p = Project::default();
        p.tracks[1].steps[2] = Step::on(50);
        let mut v = encode_before_12(&p);
        v.truncate(v.len() - V8_BYTES - V9_BYTES - V10_BYTES);
        v[0] = 7;
        let q = decode(&v).expect("a version 7 file opens");
        assert_eq!(q, p);
        assert_eq!(q.current, [0; TRACKS]);
        assert_eq!(q.pattern(1, 0).unwrap().steps[2], Step::on(50));
    }

    // F-F01
    #[test]
    fn the_patterns_of_the_tracks_round_trip() {
        let mut p = Project::default();
        p.tracks[3].steps[0] = Step::on(60);
        p.apply(&crate::Command::SetPattern { track: 3, index: 5, now: false });
        p.tracks[3].steps[7] = Step::on(70).with(StepComponent::Ratchet(2));
        p.tracks[3].length = 11;
        p.tracks[3].division = Division::Eighth;
        p.apply(&crate::Command::SetPattern { track: 3, index: 1, now: false });
        p.apply(&crate::Command::SetPattern { track: 6, index: 15, now: false });
        let q = decode(&encode(&p)).unwrap();
        assert_eq!(q.current, p.current);
        assert_eq!(q.pattern(3, 0), p.pattern(3, 0), "the first, with its note");
        assert_eq!(q.pattern(3, 5), p.pattern(3, 5), "the one with its own length and division");
        assert_eq!((q.pattern(3, 5).unwrap().length, q.pattern(3, 5).unwrap().division), (11, Division::Eighth));
        assert_eq!(q.tracks[3], p.tracks[3]);
        assert_eq!(q.tracks[6].steps, p.tracks[6].steps);
    }

    // F-F01
    #[test]
    fn a_version_8_file_still_opens_without_scenes() {
        let mut p = Project::default();
        p.tracks[1].steps[2] = Step::on(50);
        let mut v = encode_before_12(&p);
        v.truncate(v.len() - V9_BYTES - V10_BYTES);
        v[0] = 8;
        let q = decode(&v).expect("a version 8 file opens");
        assert_eq!(q, p);
        assert!(q.scenes.iter().all(|s| !s.used));
    }

    /// What version 11 adds to each stored scene: its harmony.
    const BRAIN_BYTES: usize = 4 + 3 * MAX_PROGRESSION;

    /// A version 10 file with scene 2 stored (and nothing else in the scenes, nor a song): the harmony taken out of the scene.
    fn v10_with_scene_2(p: &Project) -> Vec<u8> {
        let mut v = encode_before_12(p);
        // after scene 2: the 13 flags of the scenes 3 to 15, then the song (two bytes)
        let end = v.len() - V10_BYTES - 13;
        v.drain(end - BRAIN_BYTES..end);
        v[0] = 10;
        v
    }

    // F-F01
    #[test]
    fn a_version_9_file_still_opens_without_a_song() {
        let mut p = Project::default();
        p.apply(&crate::Command::StoreScene { index: 2 });
        let mut v = v10_with_scene_2(&p);
        v.truncate(v.len() - V10_BYTES);
        v[0] = 9;
        let q = decode(&v).expect("a version 9 file opens");
        assert_eq!(q, p);
        assert_eq!(q.song.len, 0);
    }

    // F-F01
    #[test]
    fn a_version_10_scene_keeps_the_harmony_of_the_project() {
        let mut p = Project::default();
        p.apply(&crate::Command::SetKey(7));
        p.apply(&crate::Command::StoreScene { index: 2 });
        p.apply(&crate::Command::SetKey(2)); // the project moved on; the file's own harmony is the second
        let q = decode(&v10_with_scene_2(&p)).expect("a version 10 file opens");
        assert_eq!(q.brain.key, 2);
        assert_eq!(q.scenes[2].brain.key, 2, "an old scene has no harmony of its own: it takes the project's");
    }

    // F-F01
    #[test]
    fn the_harmony_of_a_scene_round_trips() {
        let mut p = Project::default();
        p.apply(&crate::Command::SetKey(9));
        p.apply(&crate::Command::SetScale(Scale::Dorian));
        p.apply(&crate::Command::StoreScene { index: 1 });
        p.apply(&crate::Command::SetKey(3));
        let q = decode(&encode(&p)).unwrap();
        assert_eq!((q.scenes[1].brain.key, q.scenes[1].brain.scale), (9, Scale::Dorian));
        assert_eq!(q.brain.key, 3, "and the project keeps its own");
    }

    // F-F01
    #[test]
    fn the_second_lfo_and_the_sync_round_trip_and_a_version_11_file_opens_without_them() {
        let mut p = Project::default();
        p.tracks[2].lfo = Lfo { shape: LfoShape::Saw, rate: 90, depth: 200, target: 4, sync: 3 };
        p.tracks[2].lfo2 = Lfo { shape: LfoShape::Square, rate: 12, depth: 99, target: 1, sync: 7 };
        p.tracks[5].fx = TrackFx { kind: FxKind::Phaser, a: 1, b: 2, c: 3 };
        let q = decode(&encode(&p)).unwrap();
        assert_eq!((q.tracks[2].lfo, q.tracks[2].lfo2), (p.tracks[2].lfo, p.tracks[2].lfo2));
        assert_eq!(q.tracks[5].fx.kind, FxKind::Phaser);
        // a file from version 11 has neither: the sync is off and the second LFO moves nothing
        let mut v = encode_before_12(&p);
        v[0] = 11;
        let q = decode(&v).expect("a version 11 file opens");
        assert_eq!((q.tracks[2].lfo.sync, q.tracks[2].lfo2.target), (0, 0));
        assert_eq!(q.tracks[2].lfo.depth, 200, "the rest of the first LFO is as it was");
    }

    // F-F01
    #[test]
    fn the_song_round_trips() {
        let mut p = Project::default();
        p.apply(&crate::Command::SetSongStep { index: 0, scene: 3, bars: 2 });
        p.apply(&crate::Command::SetSongStep { index: 2, scene: 7, bars: 16 });
        p.apply(&crate::Command::SetSongOn(true));
        let q = decode(&encode(&p)).unwrap();
        assert_eq!(q.song, p.song);
        assert_eq!((q.song.len, q.song.steps[1].bars, q.song.steps[2].scene), (3, 4, 7));
    }

    // F-F01
    #[test]
    fn the_scenes_round_trip() {
        let mut p = Project::default();
        p.apply(&crate::Command::SetPattern { track: 2, index: 3, now: false });
        p.apply(&crate::Command::SetMute { track: 5, muted: true });
        p.apply(&crate::Command::StoreScene { index: 4 });
        let q = decode(&encode(&p)).unwrap();
        assert_eq!(q.scenes[4], p.scenes[4]);
        assert_eq!((q.scenes[4].pattern[2], q.scenes[4].mute), (3, 1 << 5));
        assert!(!q.scenes[0].used);
    }

    // F-F01
    #[test]
    fn garbage_and_other_versions_are_refused() {
        assert!(decode(&[]).is_none());
        assert!(decode(&[VERSION + 1, 0, 0]).is_none());
        assert!(decode(&[0, 0, 0]).is_none());
        let bytes = encode(&Project::default());
        assert!(decode(&bytes[..bytes.len() - 3]).is_none(), "a truncated file is refused");
        let mut bad = bytes.clone();
        bad[0] = 200;
        assert!(decode(&bad).is_none());
    }
}
