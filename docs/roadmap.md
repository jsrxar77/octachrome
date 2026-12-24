# Octachrome — Roadmap

It comes from the [button map](buttons.md) and from [instruments.md](instruments.md): each MK3 button has an idea assigned, and this roadmap is the order in which they are built. Each step is tried first in the Twin (`twin/octachrome-twin.html`) and then in Rust. Status as of **2026-12-24**. Whether a button is built is said in [buttons.md](buttons.md), checked against the code; this roadmap follows it.

Phases 1 to 9 (2026-11 to 2026-12) are built and are summed up in *Done*, by area; the detail of each step is in the git history and in `CHANGELOG.md`. Phases 10 to 12 were finished by 2026-12-18; what is left is the measurements on the Pi (phase 12) phase 13 (Android), of which steps 1 to 5 of 7 are done and 6 and 7 are begun, and phases 14 and 15, which have not been started. *What comes next*, just below, puts what is left in order. Development goes on first and everything is tried on the MK3 together afterwards: unless a line says otherwise, what is done has been tested without hardware and **not yet tried on the unit** (see *Hardware status*).

## What comes next

Android is paused by the owner since 2026-12-24: it is published and played, and what is left of it is mostly to try. The order, when it is taken up again:

| # | What | Who | Where |
| :-- | :-- | :-- | :-- |
| 1 | Try on the Thor, with the MK3 plugged in, what is built and not tried: saving a project and opening it after closing the app (F-F05), MIDI in and out through the MK3's sockets (F-M13), the panel with its reconnect and quit buttons (F-H11) | The owner | phase 13, step 6 |
| 2 | Correct what those trials find, and publish the next alpha: the panel and MIDI are in `main` and **not** in `v0.1.2-alpha` | Claude, when the owner asks | phase 13, step 6 |
| 3 | Measure a whole battery, and the screens at more than 50 | The owner and Claude | phase 13, step 7 |
| 4 | A signing key of its own for the APK, before a stable version. The APK signed with it will not install over the alphas: they have to be uninstalled first, and that deletes the projects saved in the app | The owner decides | phase 13 |
| 5 | The FM-1 as an instrument: step 0 of 3 | Claude, when the owner asks | phase 14 |
| 6 | The Pi: nothing has run on one yet. Load, latency and screens on a Pi 5 and a Pi 4, and then its packages again | needs a Pi | phase 12, phase 15 |
| 7 | What has not been tried on the MK3 from the Mac | The owner | *To try on the unit* |

Not on Android, and not planned yet: recording from the MK3's input, copying the player's own samples and instruments in, and MIDI devices plugged in anywhere but the MK3's sockets.

## Done

**Buttons** (2026-12-17, [buttons.md](buttons.md)): of 56 rows, 56 done, 0 partial and 0 to do. Phase 10 finished the partial ones that were in use; phase 11 builds the rest.

**Sequencer and structure**
- Engine and sequencer with polymeter, Step Components, the Brain (key, scale, chords; tracks linked to it follow the chord) and Punch-in FX (PERFORM, also with the 4D).
- Eight tracks of up to 16 steps; the bar page (length, division, shift, how REC rounds); the players of button 3 (an arpeggio or a chord over each step).
- PATTERN: 16 patterns per track, played from the next loop (2026-11-17, F-S15, F-K25).
- SCENE: 16 scenes, each the pattern of every track, the mutes and the harmony (2026-11-17, F-S16, F-S18).
- ARRANGER: a song of up to 16 steps of 1 to 16 bars that goes round, steered while it plays, with its progress drawn (2026-11-17, F-S17, F-K27).
- REC writes notes played by hand (PAD MODE, KEYBOARD, MIDI in) at the nearest step, the one sounding or the next.
- TAP (tap tempo; SHIFT + TAP the metronome), TEMPO, SWING and VOLUME with the 4D, FIXED VEL, MUTE (also while a song plays).

**Instruments and sound**
- The eight factory instruments, from the most guttural to the most refined: drums (8 sounds in 8 lanes), KickSyn, FmBass, resonator (from Rings), sampler, granular (from the grain scheduler of Clouds), macro (24 engines from the Plaits code, MIT) and the MIDI out. PLUG-IN puts any of them on a track.
- The pad (2026-12-18): a polyphonic supersaw in the ninth place of PLUG-IN, six notes, eight presets, from the published measurements of the JP-8000's oscillator (F-A35, F-A36, F-I08). Not heard on the unit yet.
- riser (2026-12-18): a one-shot noise sweep, a rise or a fall with an impact, in the thirteenth place of PLUG-IN, eight presets (F-A43, F-A44). Not heard on the unit yet.
- poly, wind and bow (2026-12-19): a warm analogue polyphonic synthesiser, a blown tube and bowed strings, eight presets each; they fill the sixteen places of PLUG-IN (F-A45 to F-A50, F-I02). Not heard on the unit yet.
- voice (2026-12-18): a formant voice that sings vowels, four notes, in the twelfth place of PLUG-IN, eight presets (F-A41, F-A42). Not heard on the unit yet.
- keys (2026-12-18): a drawbar organ and an electric piano with tines, eight notes, in the eleventh place of PLUG-IN, eight presets (F-A39, F-A40). Not heard on the unit yet.
- acid (2026-12-18): a mono bass and lead with resonant filter, accent and slide, in the tenth place of PLUG-IN, eight presets (F-A37, F-A38). Not heard on the unit yet.
- The sampler: eight sounds of its own made on a C (F-A31), the player's WAV files, slices (equal parts or `hits`, F-A26), `tune` of ± 24 semitones.
- SAMPLING: records what Octachrome plays or the audio input, up to thirty seconds, mono; armed recording (SHIFT + REC), count-in (TAP), a cut that moves while it plays, named recordings (F-A23, F-K20, F-A25, F-N18).
- BROWSER: 8 presets that come with each instrument and 8 of the player's, saved, named and erased on the unit (presets checked by measurement, not yet by ear).
- An effect per track (button 7: delay, reverb, chorus, filter, drive) and an LFO per track (button 8).

**Mix**
- A level and a pan per track (VOLUME held and the knobs).
- MIXER: four channels at a time, two sends per track (a ping-pong delay in step with the tempo and a reverb, before or after the fader), the master compressor with a side-chain and the master EQ (2026-11-17, F-K21 to F-K24, F-A27 to F-A30).

**MIDI**
- Out: notes from the MIDI out instrument and the MIDI clock (F-M03).
- In: plays the selected track or the track of each channel, REC writes it, program changes, pitch wheel, learned controllers and the outside clock (F-M04, F-M06, F-M07). Not tried with real gear; the Linux branch of the timestamps has not been compiled.

**Projects and pieces**
- FILE: the ten factory projects (the eight styles, daybreak and horizon, 2026-12-19; the eight styles made again the same day with the newest instruments, a moment of their own each and a new balance, measured and not heard on the unit yet) and the player's six, saved, opened, named on the unit (SELECT + tap) and erased (ERASE + tap, twice). The unit starts empty.
- The eight factory pieces are whole songs in current styles: house, techno, garage, dnb, trance, amapiano, ambient and lo-fi (2026-11-18, F-F08, F-F10 to F-F18), each voiced by rendering every track alone and measuring it. The owner heard techno and found it right (2026-11-18); none of the others is recorded as heard by him.
- What was saved under the old name OP-8 still opens (F-F19, F-F20).

**Screens, lights and navigation**
- MK3 driver (pads, knobs, buttons, LEDs, both screens), `hw-test`, and deployment on the Pi 5 with systemd.
- Screens on the real MK3: full-width row bands with compression, from a thread of their own, with a full refresh every 500 ms ([architecture.md §7](architecture.md)).
- Visual language: 8 knob colours, the themes chrome (the default), matte and glossy, Jost, a drawing per instrument, the touch overlay; ink over a coloured fill is made to read (F-D19).
- The screens name their buttons in a strip along the top; all eight screen buttons work ([design.md §4](design.md)).
- The light of every button follows one rule: lit if and only if it has a function ([design.md §2.6](design.md), F-L09).
- The 4D encoder moves a visible focus in every view; push chooses or grabs a value; TEMPO, SWING and VOLUME are turned only while held (F-N01 to F-N17).
- SETTINGS in four pages: `theme`, `audio`, `midi` and `light` (F-C10 to F-C17).
- The power plan: the app reads what the host grants and sets the backlight and the LEDs to it (see *Hardware status*).
- The audio comes back by itself when the MK3's audio device drops.

**Tools, site and releases**
- Test bench, scripts and feature cases that run without hardware ([features.md](features.md)).
- The Twin: the same screens, the real panel of the MK3 (from `guide/mk3.js`, F-F21), the ten pieces from a copy of `factory.rs` (F-F12) and an approximate sound in WebAudio.
- The name is Octachrome (2026-11-18; it was OP-8) and the brand mark is defined ([design.md §2.3–2.4](design.md)).
- The public site, with the guide, the manual and the Twin, published on 2026-11-18 at https://jsrxar77.github.io/octachrome/; its button list and its panel come from [buttons.md](buttons.md), and `scripts/check-site.py` checks both (F-G05).
- `v0.1.0`, released on 2026-11-19 with the macOS and Pi 5 binaries and the eight songs.

## Hardware status

Checked on a real MK3 (macOS, Apple Silicon):

- Both screens, animated, complete and in step (photo and video review, feature F-D07).
- RGB565 colour order (the first bar of the calibration frame is red).
- Buttons and pads reach the app (PLAY events seen).

Checked with another app, not with Octachrome:

- **An AYN Thor can drive the MK3 (2026-12-23).** Open MK3 0.76.0 on Android 13 (QCS8550), taken out of the battery saving: ten minutes with the screens of the Thor off, ten with the lid closed, and the cable pulled and plugged again. The owner reports that the three went well. Not recorded: the current the Thor gives, the brightness of the MK3's screens, the battery used and the logs of the Thor.

Checked on an AYN Thor (Android 13, QCS8550):

- **Octachrome plays the MK3 from the Thor, without sound (2026-12-23, F-H09).** The owner reports that all of it works: screens, LEDs and controls. It drew 36 to 60 frames a second, for the cause given below. The log covers 6 min 10 s with no error and no reset, until the cable was pulled, which the app noticed.
- **The sound of the MK3 from the Thor, clean for ten minutes (2026-12-23, F-A52).** Factory pieces, with the Thor asleep, 22:03 to 22:13: no gap, no lost packet, no block late, 60 frames a second. The engine took 21 % of real time on average (27 % at most) and its worst block 15 % of the time it had. The MK3's clock asked for 47,995 frames a second. The owner reports that it sounds right.
- **It has to be a foreground service on the fast cores.** The first trial with sound was slow and crackling: the Thor was asleep, so Android kept the app in its background group, which is cores 0 to 2, the slow ones, where the engine needed all of the time. The simulator, sound and screens, 8 s in one thread: 12.7 s on a slow core, 2.3 s on a middle one, 1.4 s on the fastest.
- **Power, with the MK3 on it and the Thor asleep:** 0.88 to 0.98 A from the battery (about 3.9 W, three readings), so about six hours from full by calculation, not by a trial; 80 % to 79 % in the ten minutes, 30 °C, no thermal warning. The Thor reads 0.29 A on its USB port. Memory 48 MB. Of one core, the screens took 41 %, the engine 11 % and the USB audio 11 %.

Not yet checked:

- The SETTINGS button, its LED and the 4D encoder in settings (F-C08), and that the audio, screens and PLAY recover after pulling the cable (F-A07).
- Themes other than glossy on the real screens, and how glossy, matte and chrome look and feel with their backlight and LED levels on the unit; chrome's colours and light are provisional.
- The MK3 plugged straight into the Mac (F-H06): done 2026-12-06 for PLAY (480 mA granted, brightness 80 held five minutes, so the app now picks full there and limited behind a hub). Left: five minutes of knobs, modes and themes at 80 (F-H03). NI's optional power supply is the other fix people point to ([architecture.md §13](architecture.md)).
- The LED hues the three themes use for the pads and group keys (matte's `LightOrange`, `WarmYellow`, `Mint`, `Plum`, `Fuchsia`; chrome's magenta to blue range), and the LED palette beyond red and orange, and whether level 3 comes out white-mixed (Deckard issue #154, [architecture.md §13](architecture.md)).
- CPU load on the Pi 5 (target in [instruments.md §5](instruments.md)), and the same on the Pi 4: audio load with eight slots sounding, latency with real-time priority, and the cost of the screens. Until then the hardware below is an estimate, not a measurement (2026-11-15):
  - **Minimum: Raspberry Pi 4, 2 GB** (Cortex-A72). Should work, but tight; it is the floor only once measured.
  - **Standard: Raspberry Pi 5, 4 GB** (Cortex-A76), with the official 27 W supply so the USB port can power the MK3. This is the product target.
  - **Maximum: Pi 5, 8 GB with the active cooler**, or an RK3588 board (Orange Pi 5, Rock 5B), only if much heavier instruments or effects come; the Linux and audio support of RK3588 is worse.
  - **Discarded: Pi Zero 2 W and Pi 3** (A53 cores too slow, little RAM, weak USB).
- SAMPLING on the unit: the MK3's input (level, microphone permission on the Mac, the stream reopening), the resample source, and the saved file reaching a playing sampler (F-A18).

**The MK3 reset itself as soon as the music played (2026-11-13), and the cause is the screens' backlight.** The symptom was `display bulk transfer: unknown error`, then the audio device disappearing and the app reconnecting in a loop. Each run below was 40–50 s with PLAY pressed at 6–8 s, on a MK3 behind a USB 2.0 hub (480 mA):

| What was changed | Resets |
|---|---|
| Nothing (brightness 80, the old default) | within seconds, every time |
| Audio sent to the Mac's speakers instead of the MK3 | still reset |
| No MIDI to the MK3 | still reset |
| No LED writes | still reset |
| **No screens at all** | **none** |
| Screens at 30 and at 10 rounds a second; bytes cut fourfold | still reset |
| Brightness 10, 40, 50, 60 | none |
| Brightness 70 | one, after 31 s |
| Brightness 50 with whole rows, no limits, 3.4 MB/s, 90 transfers/s | none |

So the screens are needed for the reset, and only their brightness decides it. That fits the 480 mA the hub allows. The default brightness is now 50 (`OCTACHROME_BRIGHTNESS`). Feature F-H03 (five minutes of real use) is still to be checked on the unit. Connecting the MK3 straight to the Mac was tried on 2026-12-06 (F-H06, above).

Known limits of the setup:

- Behind a USB 2.0 hub, macOS gives the MK3 only 480 mA (`UsbPowerSinkAllocation`). A bright backlight resets the device. The app reads what the host grants (`power:` line at start-up) and uses screens at 50 and capped LEDs below 500 mA, screens at 80 from 500 mA up, or at 480 mA when the MK3 hangs straight from a port of the Mac; `OCTACHROME_BRIGHTNESS` and `OCTACHROME_POWER` override it. Connect the MK3 directly to the Mac for more margin. `octachrome usb-reset` recovers a stuck device; run it with octachrome closed.
- NI's services (`NIHardwareAgent`, `NIHostIntegrationAgent`, `NTKDaemon`) and any other `octachrome` take interface 5: close them first.

## Phase 10 — Finish the buttons in use (from 2026-12-17)

Asked by the owner on 2026-12-17: the small fixes that complete buttons a player already uses, before the big ones. One pull request each, in this order. Each one is tried in the Twin first when it changes what is seen or lit, and brings in the same change: its row in [buttons.md](buttons.md), a feature case with its test in [features.md](features.md), its light (`lights::all()`, F-L09, the Twin), [design.md](design.md) if the screen changes, and the manual (the button list follows buttons.md by itself; a recipe only if the use is not obvious). When it is done, its line here is marked ✓ with the date.

| # | Fix | Button now → after | Status |
| :-- | :-- | :-- | :-- |
| 1 | PLAY pauses: PLAY again carries on from where it stopped; STOP goes back to the start (F-T01 changes with it) | PLAY ◐ → ✓ | ✓ 2026-12-17 |
| 2 | STOP pressed twice silences everything, the tails of the delay and the reverb included | STOP ◐ → ✓ | ✓ 2026-12-17 |
| 3 | ERASE + a group empties that track (SHIFT + ERASE, replace, came in phase 11) | ERASE ◐ → ◐ | ✓ 2026-12-17 |
| 4 | SOLO + a group: only that track sounds; again lets it go | SOLO ○ → ✓ | ✓ 2026-12-17 |
| 5 | EVENTS, and screen button 2, open the components of the last step touched, not always step 1 | EVENTS ○ → ✓, button 2 ◐ → ✓ | ✓ 2026-12-17 |
| 6 | SELECT + a pad or a group chooses it without sounding it | SELECT ◐ → ✓ | ✓ 2026-12-17 |
| 7 | The count-in of REC (SHIFT + REC), the way SAMPLING has one (F-K20) | REC ◐ → ✓ (the knobs came with AUTO, the chords in phase 11) | ✓ 2026-12-17 |
| 8 | SHIFT + RESTART repeats the current section (the owner, 2026-12-17): what plays now goes round until SHIFT + RESTART again. What a section is (the song step that plays, or the track's loop when no song is followed) is settled in the Twin first: it is the song step; with no song there is nothing to repeat | RESTART ◐ → ✓ | ✓ 2026-12-17 |

## Phase 11 — The big buttons ✓ 2026-12-18

All the buttons of the unit work: nothing is left of this phase.

## Phase 12 — Sound, instruments and engine ✓ 2026-12-18 (decided by the owner: instruments stay in code, no more send effects, the outside start stays immediate, recordings stay mono)

- A snapshot of the cartridge UI so that `draw_ui` never shares the mutex with the audio: decided 2026-12-18 to wait for the Pi's measurement. Measured on the Mac: a drawing holds the lock 35 µs (resonator) to 350 µs (granular, drums) against a block of 2.7 ms, and the UI only `try_lock`s. Copying the instrument for the UI overflows the stack (the macro voice is several MB); the way is for each instrument to publish the little state its drawing reads into a triple buffer.
- Pi 5: measure the latency and the glitches with the audio thread at real-time priority (done in code, 2026-12-18, but never run on a Pi: the first line of the log on the Pi says `audio: real-time priority` or why not).

## Done — A bank of sixteen for installed instruments (asked by the owner, built on 2026-12-19)

PAGE ▶ in PLUG-IN opens a second bank of sixteen. An installed instrument is a text file copied into `~/.config/octachrome/instruments/` ([instruments.md §3](instruments.md)); three examples come in it. To hear on the unit: comet, glass and reese.

## Phase 13 — Octachrome on Android, played on the MK3 ◐ (steps 1 to 5 of 7 done 2026-12-23)

Asked by the owner: an Android device is only the brain ([architecture.md §10](architecture.md)). First target: an AYN Thor (Android 13).

**What is known**

- The whole of Octachrome builds for Android with NDK 29, the C++ of `octachrome-plaits` included (2026-12-23). It runs on the AYN Thor (*Hardware status*).
- `nusb` 0.1.14 has `Device::from_fd` for Android: it takes the connection Android opens after giving the permission. `Mk3Surface::open_fd` is built on it.
- Load of the ten factory pieces, 60 s each, sound and both screens in one thread, on one core of a 2.3 GHz Xeon: 15 to 24 % on average, 40 % in the worst 100 ms, 74 MB of memory. What it takes on the Thor is in *Hardware status*.

**The order**

| # | Step | Finished when | Status |
| :-- | :-- | :-- | :-- |
| 1 | Try Open MK3 on the Thor with the MK3 | Ten minutes with the screens off, ten with the lid closed, and the cable pulled and plugged again. Done 2026-12-23: the three went well (*Hardware status*) | ✓ |
| 2 | Decide the licence | Decided by the owner on 2026-12-23: an Android layer of our own, with no GPL code ([architecture.md §10](architecture.md)) | ✓ |
| 3 | The smallest app: both screens at brightness 50, the LEDs and the pads. No sound | On the Thor, both screens draw, the LEDs light and a pad answers. Done 2026-12-23 (`android/`, `crates/octachrome-android`, F-H09; *Hardware status*) | ✓ |
| 4 | Sound: `Engine::render` at 48 kHz feeds the MK3 through a USB stream of our own that follows its clock ([architecture.md §13](architecture.md)) | A factory piece plays ten minutes on the Thor with no pops. Done 2026-12-23 (F-A51, F-A52; *Hardware status*) | ✓ |
| 5 | Background: a service that starts when the MK3 is plugged in, plays with the screen off and comes back after the cable is pulled | The three trials of step 1, with Octachrome. Done on 2026-12-23 on the Thor, awake and asleep: the music goes on where it was, and Android does not ask again (F-H10) | ✓ |
| 6 | The rest: the settings and projects folder (from `HOME` on the Mac, the app's private folder on Android) and MIDI (ALSA and CoreMIDI elsewhere, the MK3's own sockets on Android) | A project saved on the Thor opens after closing the app, and MIDI goes in and out. Both are built and neither is tried on the Thor (F-F05, F-M13) | ◐ |
| 7 | Measure on the Thor: processor load, the current it gives the MK3, brightness and battery | The numbers are in *Hardware status*. Missing: a brighter screen than 50, and a whole battery | ◐ |

Published in the meantime (asked by the owner, 2026-12-23): `v0.1.1-alpha` and `v0.1.2-alpha`, with the APK and a DMG for the Mac. Only Mac and Android for now (the owner, 2026-12-23): the packages for the Pi are not published from 0.1.2 on. Left for a stable version: a signing key of its own for the APK.

In `main` and not published yet: MIDI on Android and the panel of the app with its two buttons (2026-12-23). They go in the next alpha.

## Phase 14 — An FM-1 as an instrument ○ (evaluated 2026-12-23, nothing built)

What it is, what was measured and what it needs are in [instruments.md](instruments.md), *FM-1 firmwares*. The order: one cartridge with S1Vave on the Mac (notes, four knobs, screen, audio); then 2, 4 and 8 at once, measured on the Mac; then the same on Android, only when phase 13 works.

## Phase 15 — Toward a Machinista-level catalogue on a Raspberry Pi 4 or 5 ○ (planned 2026-12-06, nothing built)

Asked by the owner: [Machinista](https://github.com/photogeen/machinista) is a development like this one (a groovebox on a Pi 4 and 5 driven by a Maschine, MK3 included) and most of what we want is already done there, so the way is to **follow what it does and not reinvent it**. What it does is in [architecture.md §13](architecture.md); the instrument formats in [instruments.md §3](instruments.md). It is GPL-3.0-or-later, so what is followed is its design, its formats and its numbers, with the same open building blocks; its code is not copied unless the owner decides otherwise (D1 below). The central idea to follow: **a sound is the unit of everything.** A synth, a SoundFont, a recorded hardware synth and a kit all end as a sampler Sound that costs little to play, instead of hosting every instrument live.

**The order, each step a pull request, each tried first in the simulator**

0. **Octachrome on a Pi, first.** Machinista proves that this kind of product runs on a Pi 4 and 5; it does not prove that Octachrome does, and Octachrome has only run on macOS so far (Hardware status above). This step is the measurements on the Pi left in phase 12 (real-time priority, latency) and the MK3 on the Pi's USB, and everything below assumes it.
1. **Budgets and profiles, from their numbers.** Nothing is measured first: Machinista's figures are the starting point (64 sampler voices, 512 MiB of decoded samples held whole in RAM, a 256-frame audio block). One source tree; a profile read at boot (Pi 4, Pi 5) sets them; a sound that does not fit is refused **before it is loaded**, never half loaded; a profile never changes the project format. Only our own engines (Plaits, Clouds) running together with the sampler are measured, because Machinista does not have them.
2. **Mutable Instruments engines, where the product comes from.** Four of the sixteen instruments are already theirs (drums, resonator and macro from Plaits; granular from Clouds). The licence of every module was read on 2026-12-06: Plaits, Braids, Rings, Elements, Clouds, Beads, Warps, Tides, Tides 2, Marbles, Stages, Peaks, Streams, Frames and Yarns are MIT; Grids, Branches and Edges are GPL and stay out ([instruments.md §3](instruments.md)). It needs neither zones nor a new format, so it can go in parallel with the steps below. In order: **Elements** first (a modal synth: strike, blow and a resonator; the one that adds most, and heavier, so this is where its cost is measured on the Pi, because Machinista has nothing like it); then **Warps, Beads and Streams as track or master effects**; then **Tides, Marbles, Stages and Frames** as ideas for the LFO, the Brain and parameter locks; Braids and Peaks only if they add something that Plaits and `drums` do not (not compared yet). Each one carries a name of its own and says in the credits where it comes from: "Mutable Instruments" is a registered trademark and never the name of an instrument.
3. **The Sound, with zones.** The sampler gets multisample zones: key and velocity ranges, a root note, tuning, gain, pan, start and end, a loop with crossfade, one envelope and polyphony, and **its own copies of its samples**. The saved project gains a format version. Everything below needs this.
4. **Autosampler.** Octachrome already has MIDI out, the audio input and SAMPLING, so this is the cheapest way to get new instruments: record an outside synth into a Sound (lowest and highest note, interval of 1 to 24 semitones, up to 8 velocity layers, note length, tail and gap, trim at −60 dB, no automatic looping or pitch detection, 128 zones at most; a cancelled run publishes nothing).
5. **SoundFont import.** A converter, on the Mac first, then on the unit: an `.sf2` instrument becomes a Sound with one shared envelope and filter, a compatibility note for what is not reproduced (modulators, LFOs, delay and hold stages, resonance, scale tuning, exclusive classes), ROM and SF3 refused. Their limits as the starting point: 128 zones, 64 MiB per region, 256 MiB decoded. TinySoundFont (MIT) is one candidate to read the file; whether it is enough was not checked.
6. **The data on the SD card, without commands.** A partition that the Mac sees as a drive (Machinista uses exFAT with `Samples/Library`, `Sample Kits`, `Projects`, `Exports`), where the owner drops files; the unit's FILE, BROWSER and PLUG-IN read from it.
7. **Kits and imports.** Banks of 16 pads (a 4 x 4 grid, which is the MK3's), imported from an audio folder or an MPC XPN/XPM, with a low-priority worker that converts WAV, AIFF, FLAC, MP3 and OGG to PCM WAV. Nothing here may run in the audio callback.
8. **More effects.** From one effect per track, chosen out of seven, to a set of inserts: Machinista has twelve (EQ, compressor, limiter, transient, reverb, delay, chorus, flanger, phaser, tremolo, vibrato, auto pan). Their set of twelve is the reference.
9. **LV2, only if the owner decides it (D2 and D3).** The host, a JSON profile per plug-in that lays its controls on pages of eight, and the ARM64 ports: RaffoSynth is MIT, Dexed and OB-Xd are GPL and would be installed by the player, never bundled. The licence of the host library (`lilv`) has to be checked first.
10. **The product around it, later.** A prepared SD image, first-boot setup, signed updates with a rollback of the code and a small web page for files. `release.yml` already publishes the binaries (`v0.1.0`). Machinista's gotchas apply: an update with playback stopped, and no atomic rollback of system packages.

**Not taken:** stem separation (1.5 GiB of free RAM and several minutes on a Pi), MP3 export, and their clip arranger (Octachrome has PATTERN, SCENE and ARRANGER).

**What to apply already, at no cost:** keep sending whole screens and never a partial rectangle (their tests showed stale contents, and ours sends full-width bands); keep any native helper off by default until it has run for hours (theirs rebooted a Pi once); long jobs on a low-priority worker; a cancelled job leaves nothing behind.

**Decisions for the owner**

- **D1, licence.** Follow the design and use open building blocks (the default of this plan), or reuse Machinista's code, which would make Octachrome GPL-3.0-or-later and needs your decision under `CLAUDE.md`.
- **D2, the 8-knob rule.** [instruments.md §2](instruments.md) says at most 8 parameters; an LV2 plug-in has dozens. Machinista shows them as pages of eight encoders (Dexed: 168 controls on 25 pages). Allow pages for hosted plug-ins, or keep 8 and host none.
- **D3, LV2 at all.** The best plug-ins are GPL; hosting them as separate files the player installs is how Machinista does it, and whether that suits Octachrome's licence was not checked.
- **D4, the floor.** Whether the Pi 4 (2 GB) is a requirement or the Pi 5 is the target; the budgets of step 1 depend on it.

## To try on the unit, all together

- The audio input and SAMPLING; BROWSER and the factory presets; the ten pieces; the focus of the 4D everywhere (PERFORM included, and the 4 % step of its intensity turn); ink over colour and the rings at the edges (F-D19, F-N13); the sounds of a kit chosen with the 4D (F-N14); the themes; SETTINGS (devices, reopening the audio while it plays, the brightness steps); PATTERN, SCENE and ARRANGER; the mixer by ear; MIDI in and out with real gear.
- On the Thor: saving and opening a project, MIDI in and out, and the panel with the MK3 plugged in (*What comes next*, 1).
- Tune the presets and the pieces by ear, with what is heard on the unit.
- Look at the site on a phone and a laptop.

## Outside the code

- The CI of GitHub runs again (on 2026-11-16 it did not start because of the account's billing): pull requests #97 and #98 passed it on 2026-12-06, and the RustSec audit runs every week.
- Publishing the site: done on 2026-11-18 (the repository is public and Pages serves the site). Left: the social preview image in the repository settings (not set, checked 2026-12-17).
- Releases: `v0.1.0` (2026-11-19: macOS, Pi 5 and the eight songs), `v0.1.1-alpha` and `v0.1.2-alpha` (2026-12-23). The alpha 0.1.2 was built and published by hand from the owner's Mac, because GitHub's queue for macOS took too long.
- Upkeep (checked 2026-12-24): no pull request of Dependabot is open. The new minor versions of `nusb`, `cpal`, `midir` and `jni` change their API, so Dependabot leaves them out and they are taken by hand. Issue #92 is open: `ttf-parser` is unmaintained (RUSTSEC-2026-0192).
- A test that depends on how busy the machine is: `messages_leave_at_their_sample_time` (`crates/octachrome/src/midi.rs`) failed on GitHub's macOS on 2026-12-24 (four gaps of 10 ms measured 36.9 ms) and passed on the same code in the next run. Left: make it not depend on the load.
- The README has a GIF of the twin (`assets/twin-demo.gif`). Left: a video of the real unit, a recorded song, and a picture of the unit in the README.
