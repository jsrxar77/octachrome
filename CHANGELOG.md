# Changelog

All notable changes are written here, newest first. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the versions follow [Semantic Versioning](https://semver.org/).

To publish a version: move what is under *Unreleased* to a new `## [x.y.z] - date` section, bump `version` in the root `Cargo.toml`, and push the tag `vx.y.z`; the *Release* workflow builds the binaries and uses that section as the notes of the release.

## [Unreleased]

### Added
- The app for Android shows what is going on: the connection, the tempo and the beat, the eight tracks lighting up with their sound, the sound, the processor, the MIDI and the battery, with a button to reconnect the MK3 and one to quit.
- The website and the manual in Spanish too: they open in the language of the browser, and a link in the header changes it.
- MIDI on Android, through the sockets of the MK3: notes and clock out, and notes, controllers and clock in, chosen in SETTINGS as on the Mac. Built and not tried on a device yet.

### Changed
- Newer versions of five libraries (rtrb, anyhow, cc, futures-lite and libc).

## [0.1.2-alpha] - 2026-12-23

Android stops asking each time the MK3 is plugged in. The rest is as in 0.1.1-alpha: the app for the Mac is not registered with Apple, the one for Android is signed with a development key (it installs over 0.1.1-alpha). Only for the Mac and Android for now: there are no packages for the Raspberry Pi.

### Fixed
- On Android, plugging the MK3 in again brought up a warning and a question every time. The app now asks once for the permission to record audio (the MK3 has an audio input; nothing is recorded), and with it Android offers to open Octachrome always. Pulling the cable and plugging it in again, awake and asleep, is now tried on an AYN Thor: the music goes on where it was.

## [0.1.1-alpha] - 2026-12-23

The first alpha to download and play, on Android, on the Mac and on the Raspberry Pi. The app for the Mac is not registered with Apple and the one for Android is signed with a development key: both systems ask before opening it, and a later version for Android may ask you to uninstall this one first.

### Added
- **Octachrome on Android** (13 or newer, 64-bit ARM): the device is only the brain, asleep if you want, and everything is played, seen and heard on the MK3, which it powers. If the cable comes out the music waits, and goes on when it is back (new, not tried on a device yet). The rest is tried on an AYN Thor. MIDI, recording from the input and copying files in are not there yet.
- Packages to download: an `.apk` for Android, a `.dmg` for Macs with Apple Silicon, and one more for the Raspberry Pi 4. The ones for the Pi have not been tried on a Pi.

### Changed
- The eight styles have colour and not only space: their tracks had almost nothing but reverb and delay. Now a slow phaser turns the electric piano of house, the arpeggio of trance and the cloud of ambient; drive dirties the acid of techno, the reese of dnb and the log drum of amapiano; crush ages the cut voice of garage and the kit of lo-fi. Each track keeps its level, and the melodic ones keep their echo or their room from the shared sends.
- The eight songs in eight styles are made again. Each keeps its style and has the newest instruments, other chords in its last part, bars that change, and a moment of its own: a choir that opens the drop of house, an acid that opens until it screams in techno, a chopped voice that answers the bass in garage, strings alone before the drop of dnb, a supersaw and a last drop a tone higher in trance, a flute over the log drum in amapiano, a choir from nothing in ambient, a clarinet in lo-fi. The balance is new: the kick covered the melodies.
- **daybreak** is composed again from the first bar: 76 bars at 126, every note in key (the first version put minor chords over major ones, which is why it sounded out of tune), a sung melody, a choir that opens in the breakdown, patterns that hardly repeat and a last chorus a tone higher.
- The pad stays in tune: DETUNE reaches 65 cents instead of almost two semitones, and its filter opens with the note.
- The riser is in key: TONE is two sawtooths at the note you play, and a sweep keeps the path it started with.
- The voice keeps its body on high notes: the first formant goes up to the note.
- An LFO that follows the tempo begins its cycle when the music starts.
- The pad, voice and keys are louder and acid is softer, so that the new instruments sit at the level of the older ones (found by playing them from KEYBOARD on the bench).

### Fixed
- The MIDI out is never lost: opening a piece that does not use it, or putting another instrument on its track, left the program without it until it was started again.
- The drawings of pad, acid, keys, voice, riser, poly, wind and bow use the colours of the knobs that move them (5 to 8); they had the colours of knobs 1 to 4.
- ERASE is lit in FILE, BROWSER, PATTERN, SCENE and ARRANGER, where it already worked.
- A project whose instrument does not exist no longer leaves on the track the instrument that was there before.
- PLAY could light up and not move: after the audio device reset, the stream could stay open and dead with no error. Octachrome now notices within two seconds and opens it again.

### Added
- A second bank of sixteen in PLUG-IN, for instruments you install (PAGE ▶ opens it). An instrument is a small text file copied into `~/.config/octachrome/instruments/`: it says its knobs, its icon, its presets and how the sound is made, and it appears by itself, with no restart. Three examples come in it: **comet** (zaps and falls), **glass** (bells) and **reese** (a moving bass). ERASE and two touches take one away, and a project that asks for one that is not there opens with that track silent and its name on it.
- Every instrument has an icon, its own drawing made small, with its name in PLUG-IN, in the header of the instrument, in BROWSER, beside the track's letter in MIXER and in the mix, and in the manual, the home page and the twin. All are drawn from one text (`crates/octachrome-ui/icons.txt`).
- Three new instruments that fill the sixteen places of PLUG-IN, each with eight presets and its explanation in the manual: **poly** (a warm analogue synthesiser, six notes), **wind** (a blown tube, from a flute to a clarinet, with slurs) and **bow** (bowed strings, from a cello to a violin, one player or a section).
- A tenth project that comes with it, **horizon**: film music for the new instruments, 56 bars at 95. A cello alone, a flute that sings the theme, strings that open into brass, a fall to almost nothing and a finale in another key. The player's places in FILE are now six (the eleventh to the sixteenth pad).
- A ninth project that comes with it, **daybreak**: a whole song of almost two and a half minutes made only with the new instruments (acid, keys, pad, voice and riser, over the kit). It takes the first place of the bottom row of FILE, so the player's places are now seven (the tenth to the sixteenth pad). The twin plays it too.
- A live-play level test for the extra instruments (F-I10).
- A new instrument, riser: a one-shot sweep of noise, a rise or a fall with an impact, in the thirteenth place of PLUG-IN, with eight presets and its explanation in the manual.
- A new instrument, voice: a formant voice that sings vowels, four notes, in the twelfth place of PLUG-IN, with eight presets and its explanation in the manual.
- A new instrument, keys: a drawbar organ and an electric piano with tines, eight notes, in the eleventh place of PLUG-IN, with eight presets and its explanation in the manual.
- A new instrument, acid: a mono bass and lead with a resonant filter, accent and slide, in the tenth place of PLUG-IN, with eight presets and its explanation in the manual.
- The manual shows the real screen of every instrument (both pages) in "What each one is for, and where it comes from".
- A new instrument, the pad: a polyphonic supersaw (seven detuned saws per note, six notes, a filter), in the ninth place of PLUG-IN, with eight presets and its explanation in the manual.
- On Linux (the Pi) the audio thread asks for real-time priority when it starts, and the log says whether it got it.
- MIDI out and the MIDI clock leave at their sample time, 4 ms after their block, instead of in bursts at the end of each audio block.
- Parameter locks land on the exact frame of their step (they used to apply at the start of the block, up to 2.7 ms early).
- SAMPLING keeps up to thirty seconds (it was ten), and a WAV copied into the samples folder can be named on the unit.
- A second LFO per track, an LFO that follows the tempo, and two more track effects (crush and phaser).
- Players: an arpeggio can take its notes from the Brain's chord, and a drum kit can roll.
- MIDI out: the song position pointer before a continue, and aftertouch from the pads on the MIDI out track.
- DUPLICATE in FILE: a copy of a project in one of your empty places.
- SHIFT + PERFORM: choose the effect of each pad of PERFORM.
- PITCH, MOD and NOTES: the Smart Strip bends the pitch, sweeps the filter (where it starts) or plays the notes of the scale.
- PAGE ◀ ▶: the previous and the next page of the right screen, settings or the mixer.
- REC writes the chords of CHORDS: a chord pad pressed while it plays goes into the slot of the progression that sounds.
- MACRO: the auxiliary places on one button (the Brain, the sends of the mixer, the inputs and outputs), one for each press.
- LOCK: SHIFT + LOCK saves the eight knobs of the track, LOCK puts them back.
- AUTO: hold it (or SHIFT + AUTO to leave it on, or arm REC) and turn an instrument knob while playing: the movement is written into the steps as parameter locks.
- NOTE REPEAT: a pad held sounds again and again (several held: one after the other, an arpeggio); SHIFT + NOTE REPEAT changes the rate. It no longer opens PERFORM.
- FOLLOW: what is shown follows the pattern that plays; SHIFT + FOLLOW changes how REC rounds a note (nearest, down, up).
- VARIATION: a press varies the selected track a little (velocities, and a chance on some steps).
- SHIFT + ERASE: replace on or off; with REC armed a note played over a step takes its place instead of adding to it.
- DUPLICATE: hold it and touch a step, a group or a pattern (in PATTERN), then another, and the first is copied over the second.
- SHIFT + RESTART repeats the section of the song that plays, and again lets the song go on.
- SHIFT + REC, stopped, counts three beats (a click on each, the number on the left screen) and then records and plays.
- SELECT held while composing chooses a pad or a group without sounding it: a step is not toggled (EVENTS opens it), a drum sound in PAD MODE is chosen silently.
- One command installs Octachrome on macOS or Linux, Rust included, and the same command updates it: `curl -fsSL https://raw.githubusercontent.com/jsrxar77/octachrome/main/scripts/install.sh | bash`. It adds the `octachrome` command (`octachrome` plays, `octachrome sim`, `hw-test`, `usb-reset`, `-h`) and checks the result on a simulated MK3.

### Fixed
- The manual (*If something is odd*), the README and architecture.md say what to do when the unit plays faster than it should or a fix does not show: an old copy of the code is playing; read `octachrome`'s `== Code:` line, start it again on `main`, and check the output is at 48 kHz.
- `octachrome` says which code it plays and brings a clean `main` up to GitHub's before building; a clone on another branch or behind GitHub is warned about, so old code is never taken for the published one.
- The twin no longer starts a piece louder than it plays: a track effect starts at its values instead of gliding down from full, and steps that came late on a busy page are no longer heard all at once.
- `scripts/run.sh` no longer starts an older build when the new one fails, and keeps the folder it is called from, so `--script f.ocs` and `sim -o out` take paths from there.

### Changed
- EVENTS and screen button 2 open the components of the last step touched on the track, not always step 1; EVENTS again closes them (phase 10, item 5).
- SOLO + a group: only that track sounds; the same again lets them all sound (phase 10, item 4). Not saved with the project.
- ERASE + a group empties that track: every step of the pattern it shows, its sound kept (phase 10, item 3).
- PLAY pauses: PLAY while playing stops where it is, and PLAY again carries on from there; STOP goes back to step 1. The MIDI clock out sends continue after a pause.
- STOP pressed again, already stopped, silences everything at once: every voice, and the tails of the track effects, the delay, the reverb and PERFORM's echo.

## [0.1.0] - 2026-11-19

First public version. What the project is today, as [docs/roadmap.md](docs/roadmap.md) keeps it; the screens, the colour order and the buttons have been checked on a real MK3, the rest of the hardware side has not.

### Added
- A sequencer inspired by the OP-XY: per-track polymeter, Step Components (ratchet, chance, every, velocity, parameter locks), the Brain harmony track, scenes and a song (ARRANGER), a mixer with compressor, EQ and two sends, REC, TAP and the metronome, MIDI in and MIDI clock out.
- Eight instruments as cartridges: drums, KickSyn, FmBass, resonator, sampler, granular, a 24-engine macro oscillator (from Mutable Instruments' Plaits) and a MIDI out; presets for each.
- Eight songs that come with the project (house, techno, garage, dnb, trance, amapiano, ambient, lo-fi) and eight places for your own projects (FILE).
- The Maschine MK3 as the only control surface: pads, eight knobs, Smart Strip, 4D encoder, every light and both 480×272 screens, in three themes (matte, glossy, chrome).
- A simulator, a test bench and an interactive twin in HTML that runs in a browser.
- The manual and the home page, published with GitHub Pages from `guide/`, `twin/` and `docs/buttons.md`; the twin and the manual draw the real panel of the MK3.

### Known limits
- Not verified on hardware: the LED palette beyond red and orange, the CPU load on a Raspberry Pi 5, MIDI in on Linux.

[Unreleased]: https://github.com/jsrxar77/octachrome/compare/v0.1.2-alpha...HEAD
[0.1.2-alpha]: https://github.com/jsrxar77/octachrome/compare/v0.1.1-alpha...v0.1.2-alpha
[0.1.1-alpha]: https://github.com/jsrxar77/octachrome/releases/tag/v0.1.1-alpha
[0.1.0]: https://github.com/jsrxar77/octachrome/releases/tag/v0.1.0
