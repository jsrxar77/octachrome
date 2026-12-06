# Octachrome — Architecture

How the system is divided and how everything goes in and out. Read this first, then `CLAUDE.md`.

## What Octachrome is

A standalone groovebox in Rust. It runs on a **Raspberry Pi 4/5** and is developed on **macOS Apple Silicon**. The only control is a **Native Instruments Maschine MK3**: pads, 8 knobs, Smart Strip, LEDs and two 480×272 screens. The product owner is **Javi**, who writes in Rioplatense Spanish; answer in that language.

The model is Teenage Engineering's OP-XY: a sequencer with polymeter, *Step Components*, a harmony track (*Brain*) and *Punch-in FX*. The centre is something else: **instruments are the product**. The sequencer and the buttons stay small and fixed; what grows is the collection of instruments ("cartridges"), each with few knobs and a drawing that explains the sound.

## Documents

These six documents are the only ones in `docs/`. Each fact lives in exactly one of them. The skill `octachrome-docs` (`.claude/skills/octachrome-docs/`) maintains them.

| Document | What it decides |
| :-- | :-- |
| `architecture.md` (this one) | How the system is built, how to build and test it, decisions taken, how to work |
| [design.md](design.md) | UX/UI treatise: the 13 rules, colours, typeface and layout. **If the code disagrees, the code is wrong** |
| [buttons.md](buttons.md) | What each MK3 button does (Maschine → OP-XY → Octachrome) and its status ✓ ◐ ○ |
| [instruments.md](instruments.md) | What an instrument is, its rules (max 8 parameters, one drawing), the extension mechanism and the candidates |
| [features.md](features.md) | The verifiable behaviours with their IDs, and the test case that checks each |
| [roadmap.md](roadmap.md) | Status, hardware status and the order of work |

The interactive twin lives outside `docs/`: `twin/octachrome-twin.html` (HTML/WebAudio). Every UI change is tried there first. The eight factory pieces reach it as data: `crates/octachrome/tests/twin_pieces.rs` writes them from `factory.rs` between the `<pieces>` marks (`OCTACHROME_WRITE_TWIN=1 cargo test -p octachrome --test twin_pieces`) and fails when the twin's copy differs, so a piece is changed in Rust only.

**The public site.** `guide/` holds the sources of a small static site for people who want to know what Octachrome is and how it is used: the home page (`index.tpl.html`: what Octachrome is with its real screens, the three things that make it different, what you need, where it stands (the counts come from [buttons.md](buttons.md)), and then the interactive parts: the map of the unit, a beat to click, what the pads become, the three themes, the instruments, how to start it), the manual (`manual.tpl.html`: a numbered map of the unit, the ideas, seventeen recipes with pictures, the instruments, where Octachrome keeps the player's files, every button with its status, what to do when something is odd, and what is missing) and a 404 page; both pages are drawn in the matte theme (the default of the machine and the twin too) and share a header, a footer and `site.css`. `python3 scripts/build-site.py` assembles them into `site/` (ignored by git) together with the fonts, the pictures, the brand files, the twin (`twin/octachrome-twin.html`, linked as "Try it") and generated `robots.txt`, `sitemap.xml` and social-sharing tags; the manual's list of buttons is generated from [buttons.md](buttons.md) there, so it never drifts. `python3 scripts/check-site.py` checks the result like a visitor would (F-G05, also run by `cargo test`): no broken link, anchor or image, a title, a description and one heading on every page. Everything is self-contained (its own Jost fonts, no network at run time). The **placeholders** for the day it is published are in `guide/site.json` (the address of the site and of the repository) and are overridden by `OCTACHROME_SITE_URL` and `OCTACHROME_REPO_URL`; the check warns while they are still placeholders. `.github/workflows/pages.yml` builds, checks and publishes `site/` to GitHub Pages once Pages is enabled with source "GitHub Actions" (a free plan needs a public repository) and sets the two addresses (the repository variable `OCTACHROME_REPO_URL` is the one to fill in). `guide/brand.html` shows the brand mark ([design.md §2.3](design.md)); it stays apart from the site: not in the menu, not in the sitemap, and marked `noindex`. `guide/themes.js` is the guide's copy of the three themes (keep it in step with `theme.rs`), shared by the pages through `localStorage`; `guide/mk3.js` holds the geometry of the unit that every picture takes ([design.md §2.4](design.md)). The recipes are tests (`crates/octachrome/tests/manual.rs`, F-G04) and `scripts/manual-pictures.sh` takes the pictures from them into `guide/img/` (run it after changing a screen).

## 1. Central idea

There are three worlds that do not know each other:

- **Hardware or simulator** (`octachrome-hw`): emits `ControlEvent` and receives LEDs and screens. It knows nothing about music.
- **Control and UI** (`octachrome::controller`, `octachrome-ui`): turns events into commands and draws. It does not touch audio.
- **Audio engine** (`octachrome-engine`, `octachrome-seq`, cartridges): receives commands, produces sound and MIDI. It knows nothing about screens or the MK3.

Communication between the control thread and the audio thread is **lock-free** (`rtrb`) in both directions, plus atomics for the state that audio publishes (playhead, peaks, active chord, dropped events).

```text
 real MK3 ─┐                                  ┌─ bulk (screens, from their own thread)
           ├─ ControlSurface ── App::frame ───┤
 Mock/sim ─┘   (poll)           │             └─ HID (LEDs)
                                ▼
                       Controller::handle  ──EngineCommand──▶ rtrb ──▶ Engine::render (audio)
                                │                                       │
                       octachrome-ui (draws)                         atomic status, MIDI rtrb
                                                                        │
                                                    midi thread / cpal ◀┘
```

## 2. Crates

| Crate | Responsibility | Depends on |
|---|---|---|
| `octachrome-gfx` | RGB565 480×272 framebuffer, anti-aliased primitives, Jost typeface, themes, dirty rectangles | – |
| `octachrome-cartridge` | The `InstrumentCartridge` contract (`process`, `parameters`, `secondary_parameters`, `draw_ui`, `save_state`/`load_state`…) | gfx |
| `octachrome-seq` | Deterministic sequencer: 96 PPQN, polymeter, Step Components, Brain, `Command` | cartridge |
| `octachrome-engine` | Audio thread: sequencer, 8 slots, mix, the two sends and the EQ and the compressor of the master (`sends.rs`, `eq.rs`, `comp.rs`), master volume, metronome click, Punch-in FX, Smart Strip filter, `EngineStatus`. Lock-free with `rtrb` | seq, cartridge |
| `octachrome-plaits` | The macro oscillator from Plaits in C++, vendored **unchanged** (`vendor/`, eurorack f4cfa76 and stmlib d18def8), built with `cc` (`build.rs`, `-DTEST -include cstdio`) behind a C shim (`src/shim.cc`). 24 engines | – |
| `octachrome-cartridges` | KickSyn, FmBass, MidiOutBridge, **macro** (`macro_osc.rs`) and **drums** (`drums.rs`) and **resonator** (`resonator.rs`). The list is in `builtin_names()` / `create()` of `lib.rs`, which also holds the contract tests every instrument must pass | cartridge, plaits |
| `octachrome-hw` | `ControlSurface`, `ControlEvent`, `Button`, `LedFrame`, `MockSurface`, the MK3 protocol as pure functions, USB transport (feature `mk3`: hidapi or hidraw, plus nusb) | gfx |
| `octachrome-ui` | Left and right screen layouts, `UiState`, `Mode`, footer and touch overlay, animation | gfx, seq, engine |
| `octachrome` | Binary and library: `App`, `Controller`, `demo`, `script`, `bench`, `settings`, cpal audio (with its keeper), MIDI, `sim`, `hw-test`, `usb-reset` | everything |

Rule: the sequencer and the cartridges do not depend on any driver. Hardware enters only through `octachrome-hw` and the binary.

## 3. Flow of a frame (60 fps)

`App::frame(now_ms)` in `crates/octachrome/src/app.rs`:

1. `surface.poll()` brings the events from the hardware or the mock.
2. Injected events (`App::inject`), which come from a script, are added.
3. `Controller::handle` translates each event: it changes `UiState` and sends `EngineCommand` / `Command` to the engine.
4. `Controller::tick` resolves what depends on time (for example, a pad held 300 ms → inspector).
5. `octachrome-ui` draws the two screens into framebuffers.
6. `DirtyTracker` detects the changed rectangles and only those are reported to the surface. On the real MK3 the surface does not use them: it copies the whole frame and returns at once (see §7).
7. `Controller::leds` builds the complete `LedFrame` and it is written.

Audio runs separately, in blocks of 100 to 128 samples at 48 kHz. For each UI frame there are 800 audio samples.

## 4. Audio engine

- `Engine::render` runs the sequencer (`Sequencer::process`), which emits `NoteEvent`s per track. Each track has a cartridge in its slot.
- Each track's audio goes through the track's own **effect** (`crates/octachrome-engine/src/track_fx.rs`: delay, reverb, chorus, filter or drive, with three knobs; its buffers are allocated once when the engine starts, so the audio thread never allocates) before it is mixed, and the track's **LFO** moves one knob of its instrument (or its volume) once per block, around the value the player left it. Both live in the `Track` of the project (`octachrome_seq::rack`), so they are saved with it and edited with `Command::SetFx` and `Command::SetLfo`. The **players** (an arpeggio or a chord over each step's note) are applied by the sequencer, which turns one step into several notes (`Command::SetPlayers`).
- The mix goes through Punch-in FX and the Smart Strip filter and comes out in stereo.
- **Recording (SAMPLING).** `EngineCommand::Record(Some(RecSource))` copies, block by block, either the final mix (`Resample`) or the audio that comes in (`Input`, mono, from an `rtrb` ring that `AudioIn` in `audio.rs` fills from a cpal input stream, opened only while SAMPLING is on the input) into `EngineStatus::take`, a ten-second buffer made once when the engine is built; the engine stops by itself when it is full, and the control thread reads `take` only when nothing records. `EngineCommand::Preview` plays a part of the take to the output without allocating.
- Audio publishes to `EngineStatus` (`playing`, `playhead[t]`, `peak[t]`, `note_count[t]`, `chord_*`, `dropped_events`).
- MIDI cartridges (`MidiOutBridge`) push to an `rtrb<MidiMessage>` queue consumed by a separate thread (`midi.rs`) or by the test bench.
- **MIDI in (2026-11-17).** `midi::open_input` opens an input (CoreMIDI through `midir` on the Mac; on Linux a thread reads the raw-MIDI node without waiting) and hands over whole messages through a channel (`Parser` puts a stream of bytes together, with running status, and drops system exclusive and the real-time messages that mean nothing here; it passes the clock, start, continue and stop as one byte and the song position pointer whole, and the input thread stamps each message with the time it came in, in microseconds); `octachrome run` opens the saved input at start and, each frame before drawing, gives what came in to `Controller::midi_in_at`. A note plays the selected track, or the track of its channel when the player chose that, through the same `LiveNote` the pads use (so REC writes it); a note is let go on the track it began on; controllers 7, 10 and 91 are the level, pan and reverb send of that track, and 120 and 123 release everything. A program change (0 to 7) puts the instrument of that place of PLUG-IN on the track (`Controller::put_instrument`, what a PLUG-IN pad does); the pitch wheel is `EngineCommand::PitchBend` and reaches the instrument through `InstrumentCartridge::set_pitch_bend` (±2 semitones; the instruments that have a pitch use it, the drums ignore it, and the MIDI out sends it on). A learned controller (`learn` on the `midi` page, kept as `midi_map` in the settings) sets a parameter of the track's instrument and wins over 7, 10 and 91. **Clock in** (`clockin.rs`, `midi_clock_in=on`): the tempo is the time that up to 48 pulses took by their own timestamps (so the frame rate of the main loop does not matter), given from 12 pulses on; start, continue and stop are `EngineCommand::Play`, `PlayFrom(tick)` (continue goes from the song position pointer, in sixteenths of 24 ticks) and `Stop`; the engine publishes the tick the song has reached (`EngineStatus::tick`, which a beat repeat does not loop) and the controller compares it, every sixteenth, with where the pulses say it should be (four ticks to a pulse): inside four ticks nothing is done, beyond that the tempo is bent by at most 4 % to catch up, and beyond half a quarter note the sequencer jumps. It is not locked to the sample: a start or a stop is acted on when the frame that follows it is read (a few milliseconds late), and a clock that comes from the same device as the clock out would feed on itself. No input is open until the player chooses one. The Linux branch is only compiled on the Pi.
- **Patterns (2026-11-17).** A track plays a `Pattern` (`octachrome-seq` `project.rs`: steps, length, division and kit), one of sixteen. So that nothing that reads `Track.steps` had to change, the one that is shown and edited, `Project::current[track]`, lives in the track itself and the others in `Project::stored` (the place of the shown one there is always an empty pattern); `Command::SetPattern` swaps them, the same way on the sequencer's copy of the project and on the handle's mirror, so edits keep landing on the same pattern on both. What *plays* is the sequencer's own: `Sequencer` keeps, for each track, the pattern that plays (`play`), the one that waits (`queued`) and the tick at which the playing one began (`origin`, from which the steps are counted); at the tick where the playing pattern's loop starts it swaps to the queued one and counts from there, so a pattern of another length begins on its first step; `now` (or a stopped sequencer) sets it at once. The engine publishes which one plays (`EngineStatus::pattern`). A `Pattern` is 650 bytes and the 128 of them are boxed (`Project::stored`), because kept inline they made a `Project` about 90 KB and the stack of the tests overflowed; a `Project` is therefore `Clone` and no longer `Copy`.
- **Scenes (2026-11-17).** `Project::scenes` holds sixteen `Scene { used, pattern[8], mute }`. `StoreScene` takes `current` and the tracks' `muted`; `LaunchScene` asks for each track's pattern with `SetPattern` (not `now`) and sets the mutes, in `Project::apply`, so the handle's mirror follows; the sequencer, on `LaunchScene`, also queues each track's pattern exactly as `SetPattern` does (`switch_pattern`), so each track changes at the start of its own next loop. The mutes are the project's own and change at once.
- **What is shown follows the song (2026-11-17).** While a song is followed and plays, `Controller::tick` shows on each track the pattern the sequencer is playing (`Command::ShowPattern`: it moves what is shown, with the same swap as `SetPattern`, and the sequencer ignores it, so what plays is not touched). A tap in PATTERN is refused meanwhile, so a pattern chosen by hand cannot fight the song.
- **The song (2026-11-17).** `Project::song` is up to sixteen `SongStep { scene, bars }` and an `on` flag. The sequencer follows it by itself, from the tick (`song_update`, a bar is `4 * PPQN` ticks, so a beat repeat does not move it): it finds the step the tick falls in, enters it when the bars of the one before are over, and goes back to the first at the end. Entering a step queues each track's pattern as `SetPattern` does, except at the start (or from a song position pointer), where it plays at once; the scene's mutes are held in the sequencer (`song_mute`, which is added to `Track::muted` in `playing_track`: a track is silent if either says so) and are not written to the project, so the handle's mirror does not see them: `EngineStatus::song_mute` publishes them (bit 8 set: the song is followed) and the screens and LEDs read the mute through `EngineStatus::muted(track, own)`, the track's own or the scene's. `EngineStatus::song_step` publishes the step (255: none) and `song_tick` how far into it the song is (the screens draw the bar that grows in the cell). `SongJump { step, now }` (a tap on a step while the song plays) makes `song_update` enter that step at the next bar line, or at once; `MoveSongStep { from, to }` moves a step and keeps the playing position on the step that plays.
- **MIDI clock out (2026-11-17).** The sequencer says when it starts, on every fourth tick of its 96 per quarter note (so 24 clocks to the quarter note at any tempo) and when it stops (`BlockEvents::sync`); the engine turns them into the bytes `0xFA`, `0xF8` and `0xFC` and pushes them to a second queue (`EngineHandle::take_midi_sync`) that the MIDI thread drains before the notes. They carry their sample time but leave when the thread takes them, so the jitter is that of the thread (about 1 ms) plus the audio block. A beat repeat does not touch the clock (it counts the ticks that go by, not the ones the pattern loops). Turned on and off with `EngineCommand::MidiClock`; off while playing sends one stop. Start, stop and clock only: no song position (it would only say the top, because the unit always starts from it), and enabling it mid-play sends no start.
- **Forbidden on the audio thread:** allocating memory. Queues are fixed-size.
- The sequencer is deterministic: randomness uses a per-track seeded PRNG that is re-seeded on every Play. Same project, same output, to the sample.
- **The sequencer's clock runs in the audio callback.** If the audio device goes away (the MK3 resets, the cable is pulled) the clock stops with it: PLAY lights up and nothing moves. So the engine does not live inside the stream. `Audio` (`crates/octachrome/src/audio.rs`) owns it behind a mutex that only the callback locks, and its `Keeper` reopens the stream whenever the error callback reports a failure, retrying about once a second while the device is missing. `octachrome run` calls `keep_alive()` every frame, which also covers starting while the device is not there yet.

## 5. Control

`Controller` (`crates/octachrome/src/controller.rs`) holds `UiState` (mode, selected track, open inspector, right-screen page, active punch, live chord) and knob counters. It is the only one that decides what an event means. Its mode table is in its header.

Navigation with the 4D encoder is one mechanism: a view lists its items (`octachrome_ui::nav_items`), `UiState::focus` says which has the focus, the ring is drawn from the same list, and the `Controller` (`nav_turn`, `nav_dir`, `nav_push`) turns the encoder, the arrows and the push into the same calls that a pad or a button makes ([design.md §4](design.md)). Main modes: `Instrument` (composing), `Settings`, `File` (projects), `Plugin` (instruments), `Sampling` (recording a sound) and `Browser` (presets); all but the first take both screens and use the pads to choose. Pad modes: `Step`, `Brain`, `Punch`, `Pads` and `Keys`. They change with STEP, CHORDS, PERFORM, PAD MODE and KEYBOARD (`EngineCommand::LiveNote` plays a pad's note by hand), and the pads mean different things in each.

Above them sit the **main modes** (`Main` in `octachrome-ui`, the "main modes" table of [buttons.md](buttons.md)): `Instrument` for composing (CHANNEL), and `Settings` (SETTINGS), which takes both screens. In `Settings` the controller ignores pads, knobs and groups, turns the 4D encoder and ◀ ▶ into theme changes, and lets PLAY, STOP and RESTART through. Entering it lets go of anything a pad is holding (an engaged effect, a live chord). A pad mode button always returns to `Instrument`. A theme change sets the global theme at once and raises `Controller::theme_changed`; `App` saves it to the settings file if it has a path (`App::settings_path`), so the simulator and the test bench never write to disk.

## 6. Instruments and their contract

Each instrument implements `InstrumentCartridge`. The mandatory methods are `process`, `parameters`, `secondary_parameters`, `draw_ui`, `save_state` and `load_state`; the optional ones have defaults (among them `set_pitch_bend`, the wheel of a keyboard in semitones: an instrument with no pitch leaves it as it is). Limit: **at most 8 parameters** (4 of sound, 4 of shape). The contract tests every instrument must pass are in `crates/octachrome-cartridges/src/lib.rs`. The rules for an instrument are in [instruments.md](instruments.md).

## 7. Screens and LEDs

- Left: time (tempo, chord, polymeter rings, pad mirror, knobs 1–4).
- Right: the track's instrument (knobs 5–8, pages with buttons 5 (`sound`) and 6 (`shape`)), and the track's effect and LFO (buttons 7 and 8).
- Theme: `chrome` (default, and the first of the list), `matte`, `glossy`. Chosen with `-t` or `OCTACHROME_THEME`, or in SETTINGS.
- LEDs: 103 slots (62 buttons, 25 of the strip, 16 pads). The pads are in HID order (top-left = 0), but the pad number the user sees is bottom-left first. See `leds.rs`.

### How the screens reach the MK3

A transfer to a screen takes milliseconds, and both screens animate. If the control loop made the transfer, the drawing would lag and the two screens would update at different moments. So the sending lives in a thread of its own (`crates/octachrome-hw/src/mk3/display.rs`):

- **The control loop hands over and moves on.** `write_screen` copies the finished frame into a shared buffer and returns. If more frames arrive than the device accepts, the thread sends the latest: they do not pile up.
- **One band of rows per screen.** The thread compares the frame with what it last sent and sends only from the first to the last row that changed, **always full width** (x = 0, width 480). That is the only transfer shape the projects that already work with this screen use; rectangles with arbitrary x or width left cut stripes.
- **Compression.** Besides literal pixels (`00`), the protocol accepts the `01` command (one pixel pair repeated N times). The UI is mostly black, so a full screen drops from 261 KB to about 52 KB and a ~30 ms transfer becomes ~3 ms. The format is in `protocol::encode_band`.
- **Full refresh every 500 ms.** Pixels that do not change (titles, labels) are never sent again; if the device dropped or drew a transfer wrongly they would stay wrong forever. The refresh repairs them by itself.
- **Optional limits, off by default.** A token bucket (`Pacer`, `OCTACHROME_DISPLAY_KBPS=<n>`) caps the bytes per second, `OCTACHROME_DISPLAY_FPS=<n>` caps the rounds per second, and `OCTACHROME_DISPLAY_DELTA=1` skips unchanged pixel pairs with the `02` command (a handful of changed pixels then cost under 600 bytes, and the traffic drops about fourfold). They were built when the resets looked like a bandwidth limit. They are not: the cause was the backlight (§10), and at a safe brightness the MK3 took whole rows at 3.4 MB/s and 90 transfers/s for 50 s. Delta has not been looked at on the real screens, which is why it is off.
- **Errors.** If a transfer fails the thread keeps the error, with how many KB it had sent in the last second, and ends; the next `write_screen` returns it and `octachrome run` reconnects, releasing the screens first.
- **Reconnecting waits.** A MK3 that has just reset needs a few seconds; opening it at once made it fail again, and the screens and the sound switched on and off in a loop. `Backoff` (`crates/octachrome/src/backoff.rs`) waits 4 s after a failure, then 8, 16 and 30 s while failures keep coming, and starts over after a steady minute. The audio keeper also lets the device settle for 3 s after its stream dies. The frame clock then continues from now instead of racing through the frames it missed.
- `OCTACHROME_DISPLAY_STATS=1` prints once a second how many transfers, how many KB and how many ms.

Measured on the MK3 behind a USB 2.0 hub, with the demo: ~64 transfers per second, ~1.1 MB/s, ~3.4 ms each; at rest, 4 per second (only the refresh).

The protocol data (commands `00` literal, `01` repeat, `02` skip, `03` show, `40` end) come from public reverse-engineering notes; the code is our own. No code from Deckard (GPL-2.0) is copied.

## 8. Simulator and scripts

`octachrome sim` and `octachrome run --script` use the same `App` and the same engine. The only thing that changes is the surface:

- `octachrome sim`: `MockSurface` (in memory), no hardware.
- `octachrome run`: the real MK3, with cpal audio and MIDI.

A **script** (`crates/octachrome/src/script.rs`) is a text file with one action per line (`<seconds> <command>`); the demo is `crates/octachrome/scripts/demo.ocs` and the hardware battery is `bateria-hw.ocs`. `Script::parse` validates everything on load and gives the line number if there is an error. `Script::due(now_ms)` returns the actions that have come due. Commands: `btn`, `pad`, `knob`, `touch`, `encoder`, `strip`, `shot`.

## 9. Test bench

It is the way to test the whole system without hardware. It has three parts:

| Part | Where | What it does |
|---|---|---|
| **Bench** (`Bench`) | `crates/octachrome/src/bench.rs` | Assembles engine + `App` + `MockSurface`. Advances time like the real program (60 fps UI, audio blocks). Records audio, timed MIDI, LEDs and screens. Exposes helpers (`press`, `tap`, `hold`, `knob`, `send`) and measures (`rms_db`, `peak_db`, `silent`, `lit_pixels`, `screen_hash`). |
| **Cases** | `crates/octachrome/tests/*.rs` | One file per area of [features.md](features.md). Each `#[test]` carries the ID of its feature (`// F-S01`). |
| **Evidence** | `$OCTACHROME_BENCH_DIR` | When run with `OCTACHROME_BENCH_DIR=…`, each case that asks for it saves PNG screenshots and WAV files for review by hand. |

Principles:

- Each case checks **one behaviour** and asserts it with a number or a concrete state, not with "looks fine".
- Cases are deterministic: the same script gives the same audio (a case checks it).
- Cases do not touch hardware. Testing with the real MK3 stays in `hw-test` and `run --script`, which are manual.
- What the bench cannot judge (whether a sound is pleasant, whether a screen is legible) is marked **manual review** in [features.md](features.md).

Cargo runs each crate's tests from the crate's folder, so give `OCTACHROME_BENCH_DIR` as an absolute path.

### Projects on disk

A project file (`crates/octachrome/src/projectfile.rs`) is `OCTP`, a version byte, the project (`octachrome_seq::io`, a plain versioned binary written by hand; version 2 adds each track's players, effect and LFO, and version 3 its level and pan, version 4 the compressor of the master after the tracks, version 5 the EQ of the master after that, version 6 the two sends of each track and the settings of their effects, version 7 the side-chain of the compressor and where the two sends are taken from, version 8 the patterns (for each track the one that is shown and, for each of its sixteen, a byte: empty, the one that is shown, or its length, division, kit and steps), version 9 the sixteen scenes (a byte each: never stored, or the pattern of each track and the mutes), version 10 the song (whether it is followed, its length and a scene and bars for each step), version 11 the harmony of each stored scene (key, scale, mode and the chords; a scene of an older file takes the project's); an older file still opens, with those off or at their defaults) and, for each of the eight tracks, the name and saved state of its instrument. It is written next to its name and renamed, so a crash never leaves half a project, and read defensively. The player's eight live in `~/.config/octachrome/projects/user-1.ocp … user-8.ocp` (`OCTACHROME_PROJECTS` overrides the folder), each with an optional `user-N.name` next to it (a line of text, at most 14 characters: the unit writes the day and the tempo when it saves, the player can change it; presets the same, in `presets/<instrument>/`); the sampler's own WAV files are read from `~/.config/octachrome/samples/` (`OCTACHROME_SAMPLES` overrides it) when the instrument is created and again when SAMPLING or PLUG-IN opens (`Controller::rescan_samples` compares the files with what it last loaded: path, size and date) (`rec-1.wav` to `rec-8.wav`, what SAMPLING saves, are places 1 to 8; the others fill the places that are left, by name), and a sound saved while a sampler plays reaches it through `InstrumentCartridge::load_sample`; the factory eight are built in (`crates/octachrome/src/factory.rs`); the presets that come with each instrument are values of its eight knobs in `crates/octachrome-cartridges/presets.txt` (read by `octachrome_cartridges::presets`, copied into the twin, kept equal by a test); a preset of the player's is the instrument's `save_state` after a small header (`OCTS` and a version byte), one file per place in `presets/<instrument>/user-N.preset`, written through a temporary file and read back with `load_state`, after which the engine is told each knob's value so that it keeps them. Opening one sends `EngineCommand::LoadProject` and loads each instrument (the running MIDI bridge stays, because it owns the MIDI queue); the sequencer restarts from step 1 if it was playing.

## 10. Decisions taken (do not reopen without Javi) and known limits

**Decisions**

- **Closing Octachrome leaves the MK3 clean (Javi, 2026-11-17).** On Ctrl-C, SIGTERM or closing the terminal, `octachrome run` turns every LED off, paints both screens black, lets go of the screens and resets the device on USB as replugging it would (`App::shutdown`, `reset_usb`), so it is not left showing the last thing played. The reset on the real MK3 is manual review (F-H08).
- **A button is lit if and only if it has a function in the current context (Javi, 2026-11-17).** A toggle goes strong when pressed and faint again when pressed again (KEYBOARD, CHORDS). Lights are applied only to the buttons in `lights::all()`: a button missing from that list stays dark on the unit even if the table says otherwise (PATTERN, SCENE, ARRANGER, MIXER, BROWSER and SAMPLING were dark for that reason until this date). Rule: [design.md §2.6](design.md).

- **Licence MIT or Apache-2.0.** No GPL dependencies are added. Encdr, autotel/maschine-mk3-linux and Deckard are GPL: from the MK3 protocol only the facts were taken, not the code. Surge XT and Vital are GPL and stay out unless Javi decides otherwise.
- **Mutable Instruments synthesis engines (MIT).** Javi chose to start there. The code can be used, but **without the module names**, because they are trademarks: the Plaits one is called "macro", the Rings one will be called "resonator", and so on. Credit goes in the vendor README.
- **Eight and eight (2026-11-13).** 8 factory instruments plus 8 places for installed ones, and 8 factory projects plus 8 of the player's own: the 16 pads ([instruments.md §7](instruments.md)). The factory set is confirmed: drums, KickSyn, FmBass, resonator, sampler, granular, macro and the MIDI out last (2026-11-15); the standard tracks A to H follow that order (F stays empty until the granular exists). Everything exists but the granular ([roadmap.md](roadmap.md)).
- **The brand mark and every picture of the unit** follow the MK3's own arrangement of eight and sixteen ([design.md §2.3–2.4](design.md)). The themes are glossy, matte and chrome.
- **Aesthetic:** the language of the OP-1 and OP-XY (colour tied to each physical control, drawings instead of text, absolute black). We take the ideas, never their graphics or fonts. It must not look like a programming project. Details in [design.md](design.md).
- **8 knobs, 8 colours.** Knobs 1–4 drive the sequencer and appear on the left screen; 5–8 drive the instrument and appear on the right. Three themes: chrome (default), matte, glossy.
- **Typeface: Jost** (OFL), weights 300 and 400, tuned by eye to resemble the OP-XY's. FlipMono cannot be used: it is actually SF Mono, licensed only for Apple devices.
- **Instruments:** at most 8 parameters, 4 of sound (button 5) and 4 of shape (button 6). Effects and modulation are per track and the same for all instruments.
- **Settings are chosen on the machine and kept in a small text file** of `key=value` lines (`crates/octachrome/src/settings.rs`): `theme` (chrome, matte or glossy), and, written only when they are not the default, `audio_out`, `audio_in` and `midi_out` (a part of the device's name), `midi_clock` (`off`; on is the default), `midi_in` (a part of the input's name; none by default) and `midi_channels` (`on`: a note plays the track of its channel), `midi_clock_in` (`on`: the tempo, start and stop come from the input), `midi_map` (the learned controls, `controller:parameter` pairs), `buffer` (64, 128 or 256 frames), `screen` (the backlight step, 1 to 4) and `pads` (the pad LED level, 1 to 3). SETTINGS ([design.md §4](design.md)) changes them while the machine runs: the controller does not hold the audio, the MIDI port or the surface, so it queues `Request`s (`controller.rs`) that the main loop of `octachrome run` carries out and answers with `Controller::devices_listed`; the audio streams read the choices from `audio::Prefs` when they open and reopen at once (`Audio::restart`), falling back to the automatic device if the chosen one does not open; the MIDI thread is told through `midi::Link` (switch port, test note, silence); the light asked of the surface is the theme's with the steps put on it (`settings::effective_light`), a share of what the supply allows and never more. The environment variables (`OCTACHROME_AUDIO_DEVICE`, `OCTACHROME_AUDIO_INPUT`, `OCTACHROME_BUFFER`, `OCTACHROME_MIDI_PORT`, `OCTACHROME_BRIGHTNESS`) win over the file. Location: `OCTACHROME_CONFIG`, else `$XDG_CONFIG_HOME/octachrome/settings`, else `$HOME/.config/octachrome/settings`. A missing file, an unknown key or a bad value is ignored (the default is used): a damaged file must never stop the machine from starting. It is written beside itself and renamed, so a power cut leaves the old file or the new one. **At start-up, `-t` / `OCTACHROME_THEME` win over the saved theme, which wins over chrome (the default since 2026-11-16, Javi).** Only `octachrome run` reads it: `sim` always starts from the default so it stays reproducible.

**Known limits**

- The real MK3 has 4 audio channels; the engine produces stereo and it is copied to 1/2 and 3/4.
- On macOS, `NIHardwareAgent` and NI's other services take screen interface 5. If they are running, Octachrome warns `screens unavailable` and carries on without screens.
- **The backlight is what resets the MK3.** Behind a USB 2.0 hub it receives 480 mA, and at the old default brightness of 80 it reset within seconds of the music starting. Measured 2026-11-13, 45 s of PLAY each: brightness 10, 40, 50 and 60 held; 70 failed once at 31 s; 80 failed at once. Audio, MIDI, LEDs, screen bandwidth and transfer rate were each ruled out (details in [roadmap.md](roadmap.md)). `octachrome usb-reset` recovers a stuck device.

  **The app now reads what the host grants the MK3** (`UsbPowerSinkAllocation` in the I/O registry, macOS only; `crates/octachrome-hw/src/mk3/power.rs`) each time it opens it, and prints it at start-up (`power: the host gives the MK3 480 mA -> limited: ...`). Below 500 mA the supply is *limited*: the screens go to 50, colour LEDs are capped at level 2 and the other LEDs scaled to 60 %. From 500 mA up it is *full*: screens at 80 and the LEDs untouched. An unknown supply (Linux, or nothing read) counts as limited, because guessing high resets the device and guessing low only dims it. **The 500 mA threshold is provisional**: it separates the 480 seen behind the hub from what a device asks for, and has to be confirmed with the MK3 plugged straight into the Mac. `OCTACHROME_POWER=full|limited` forces the plan, and `OCTACHROME_BRIGHTNESS` still sets the screens on its own.
- The LED palette is only confirmed for red and orange. The rest is unverified on a unit.

## 11. Build, run and test

A stable Rust and a C++ compiler are needed. On Mac: `xcode-select --install`. On Linux or the Pi: `build-essential` and `libasound2-dev`.

```sh
cargo test --workspace                       # everything, without hardware
cargo clippy --workspace --all-targets
cargo run --release -- sim -s 8 -o out       # simulated MK3: out.wav + .ppm captures
cargo run --release -- sim --script f.ocs    # your own script: wav + captures + loudness table
cargo run --release -- run --script f.ocs    # the script plays the real MK3
cargo run --release -- hw-test               # test frame and rainbow, with the real MK3
cargo run --release -- usb-reset             # reset a stuck MK3 (with octachrome closed)
cargo run --release [-- -t chrome]            # play
scripts/run.sh [-l] [-s] [-r] [args]         # the easy way to play: builds, frees the MK3, waits for it, starts
open twin/octachrome-twin.html                      # the Twin
```

`scripts/render-pieces.sh` renders the eight pieces that come with Octachrome to `out/pieces/piece-N-name.wav` (12 seconds each, from the bench) so they can be heard without the MK3. `scripts/run.sh` closes a running octachrome and NI's background services (`NIHardwareAgent`, `NIHostIntegrationAgent`, `NTKDaemon`, which hold the screens), builds, waits up to 15 s for the MK3 on USB, and starts `octachrome run`. Its own options come first: `-l` prints every control event (`OCTACHROME_LOG_EVENTS`), `-s` the screen traffic (`OCTACHROME_DISPLAY_STATS`), `-r` resets the MK3 on the bus first; anything after them (`-t chrome`, `--script f.ocs`) goes to `octachrome run`.

Environment: `OCTACHROME_THEME`, `OCTACHROME_CONFIG=<file>` (the settings file), `OCTACHROME_BRIGHTNESS` (0–100; by default 50 on a limited supply and 80 on a full one), `OCTACHROME_POWER=full|limited` (forces the power plan), `OCTACHROME_DISPLAY_STATS=1`, `OCTACHROME_DISPLAY_KBPS=<n>`, `OCTACHROME_DISPLAY_FPS=<n>` and `OCTACHROME_DISPLAY_DELTA=1` (optional screen limits, see §7), the diagnostics `OCTACHROME_MIDI=off`, `OCTACHROME_NO_LEDS=1` and `OCTACHROME_NO_SCREENS=1` (each leaves one part of the MK3 alone, to find what makes it misbehave), `OCTACHROME_LOG_EVENTS=1` (prints every control event and every transport change, to tell "the button never arrived" from "it arrived and nothing started"), `OCTACHROME_AUDIO_DEVICE=<name>`, `OCTACHROME_AUDIO_INPUT=<name>`, `OCTACHROME_PRESETS=<dir>` (where the presets are; by default `presets/` next to the settings file), `OCTACHROME_BUFFER=<frames>`, `OCTACHROME_DUMP_DIR=<dir>` (writes `left.png` and `right.png`, up to four times a second), `OCTACHROME_BENCH_DIR=<dir>`.

CI (`.github/workflows/ci.yml`) runs on Linux (tests, clippy, the simulator and `cargo check` for aarch64, with `g++-aarch64-linux-gnu` because octachrome-plaits compiles C++) and on macOS. For the Pi there are `scripts/build-pi.sh` and `deploy/` (systemd, udev, setup). Two more workflows: `audit.yml` (RustSec, when `Cargo.lock` changes and every Monday) and `release.yml` (a tag `vX.Y.Z` builds the macOS and Pi 5 binaries and publishes a release with the matching section of `CHANGELOG.md`); Dependabot keeps Cargo and the actions current (`.github/dependabot.yml`).

## 12. How to work here

- A UI change is tried first in `twin/octachrome-twin.html` and [design.md](design.md) is updated in the same PR. A change to the treatise is approved by Javi.
- When something changes, update [roadmap.md](roadmap.md), [buttons.md](buttons.md), [instruments.md](instruments.md) or [features.md](features.md) as appropriate.
- On screen everything is lowercase and without codes or IDs (rule 8). Each knob paints only what it moves, in its colour (rule 1).
- No memory is allocated on the audio thread. Instruments must pass the contract tests in `octachrome-cartridges/src/lib.rs`.
- Tests that touch the global theme use `THEME_LOCK` (`octachrome-ui`) so they do not fail when run in parallel.
- To vendor third-party code: copy it unchanged, with its licence and a README of origin, as in `crates/octachrome-plaits/vendor/`.
- Every button that gains a function gets its light in the same change (`lights::all()` + `lights::light` + a check in `F-L09` + the twin): lit if and only if it has a function in the context, strong while a toggle is on ([design.md §2.6](design.md)).
- Both screens animate. Never assume either one is still.

## 13. Related projects

Other projects that drive a Maschine MK3 or a similar controller. The first list comes from our own earlier survey (Monolith's `docs/github-ecosystem-references.md` and `docs/deckard-reference-architecture.md`); the details were checked on GitHub on 2026-11-13 (licence, language, last push, open issues). **GPL projects are read for facts only; their code is never copied** (see §10).

| Project | What it is | Licence · language · state | What it gives Octachrome |
|---|---|---|---|
| [Panic-Signals/Deckard](https://github.com/Panic-Signals/Deckard) | NI Maschine-like software with its own MK3 integration | GPL-2.0 · Rust · active (pushed 2026-11-13) | **The closest in spirit**: a standalone groovebox that drives the MK3's pads, LEDs and screens from Rust. Its screen method is the one in §7 (dirty rows, repeated-pair compression, a thread of its own). Monolith's `crates/mk3` is a copy of its driver |
| [autotel/maschine-mk3-linux](https://github.com/autotel/maschine-mk3-linux) | MK3 driver for Linux: MIDI, screens, a config file | GPL-3.0 · Rust · active | The protocol documentation Octachrome's driver was written from (facts only). Issue #1 is the nearest precedent for us: a MK3 on a **Raspberry Pi 5** as a live instrument, both screens working |
| [RufusIbiza/encdr-maschine-bitwig](https://github.com/RufusIbiza/encdr-maschine-bitwig) (Embit) and Encdr | Bitwig controller over HID, in Rust | GPL-3.0 · Rust | A second HID implementation to compare reports against |
| [santiagojorda/maschine-mk3-driver](https://github.com/santiagojorda/maschine-mk3-driver) | Python library for the two screens | no licence declared · Python · active | A simple, working reference of the screen transfer (20–30 fps, only the changed regions) and of reopening after a bus drop |
| santiagojorda/maschine-mk3-as-ableton-push | The MK3 as an Ableton Push, over UDP | not reachable on 2026-11-13 (404: private or renamed) | Only what Monolith's survey says about it |
| [shaduzlabs/cabl](https://github.com/shaduzlabs/cabl), [Drachenkaetzchen/cabl](https://github.com/Drachenkaetzchen/cabl) | Controller abstraction layer in C++ | MIT · C++ · stopped in 2018 | The HID report layout, as history; MK3 support was never finished (issue #9) |
| [chiakibeats/CustomMaschineMK3](https://github.com/chiakibeats/CustomMaschineMK3) | Ableton MIDI Remote Script for the MK3 | GPL-3.0 · Python · active | How Ableton sees the MK3 through NI's own Controller Editor; not a driver |
| [git-moss/DrivenByMoss](https://github.com/git-moss/DrivenByMoss) | Bitwig and Reaper extensions for many controllers, MK3 included | LGPL-3.0 · Java · active | Encoder acceleration and the DAW-side design of a control surface |
| [r00tman/maschine-mikro-mk3-driver](https://github.com/r00tman/maschine-mikro-mk3-driver) | MIDI driver for the Mikro MK3 | MIT · Rust | A different device (no MK3 screens), a small Rust HID example |
| [asutherland/ni-controllers-lib](https://github.com/asutherland/ni-controllers-lib) | Node library for several NI controllers | no licence declared · TypeScript | The original source of the screen packet notes that other projects cite |
| [morluto/rea](https://github.com/morluto/rea) | A reverse-engineering toolkit for AI agents | — | How NI's own agent could be inspected to confirm descriptors |
| [owainlewis/machinist](https://github.com/owainlewis/machinist) | **Not a MK3 project.** Infrastructure for AI coding workflows | MIT · Go | Nothing about the MK3 or audio. Monolith cites it only for its heartbeat and lease design (`docs/synchronization.md`) |
| [photogeen/machinista](https://github.com/photogeen/machinista) | **The closest in hardware**: a groovebox on a **Raspberry Pi 4 and 5** driven by a Maschine (Mikro MK1/MK2, MK1/MK2, **MK3** with its two colour screens, Maschine+ in controller mode); a web page (`machinista.local:8080`) for what the controller cannot do | GPL-3.0-or-later · C++20 audio engine, Python for controllers and web · beta (99 commits on `beta`; the Pi 3B is paused) | Its documents were read in full on 2026-12-06 (not its source code). **GPL-3.0-or-later since 2026-11-04: facts only, no code**, unless Javi decides otherwise ([roadmap.md](roadmap.md) §10). What it does is below |
| [fzero/maschine-mk1](https://github.com/fzero/maschine-mk1) | An early attempt at a "stand-alone(ish)" groovebox from a Maschine MK1 and a Raspberry Pi or a NUC | not checked | Found by a web search on 2026-12-06, not opened. Its state is unknown |
| [terminar/rebellion](https://github.com/terminar/rebellion) | A library for Native Instruments hardware (C++ core, Go daemon); the MK3 is listed as planned | LGPL-3.0 with some closed scripts · Windows and macOS | Found by a web search on 2026-12-06, not opened. No Linux mention |
| Akai's MPC plugin SDK | Not a project to copy: the way a groovebox opened itself to plugins (MPC OS 3.10.1, 2026-11-12) | reported MIT, **not checked in its repository** | What it is and why it does not apply: [instruments.md §3](instruments.md) |

### What they say about the problems we hit

- **The backlight reset.** No project's public issues mention a MK3 that resets when its screens are bright (the issue lists of Deckard, autotel, Embit, santiagojorda, r00tman, CustomMaschineMK3, cabl and DrivenByMoss were read). What does exist: NI lists the MK3's power supply as **optional** and says connecting it makes the LEDs and screens brighter ([NI support](https://support.native-instruments.com/support/solutions/articles/69000879997-which-ni-hardware-devices-require-a-power-supply-)), and a forum user with a long USB run reported the MK3 crashing and a powered hub not matching the supply ([NI community](https://community.native-instruments.com/discussion/comment/36165)). Both are consistent with our measurement (§10) that a bright backlight on 480 mA resets the device, but neither is a specification. The supply is the untried fix: it is an NI accessory, not always in the box.
- **A device stuck on the bus.** autotel issue #1 reports a MK3 that stopped sending HID input after the host re-enumerated it: the interrupt endpoint only NAKed, a USB reset did not help, and unplugging both the MK3's own power and its USB did. Our stuck state (HID writes failing after a reset) was cleared by a USB reset, but the lesson is the same: a MK3 can hold state of its own, and a full power cycle is the last resort.
- **Screens on a Raspberry Pi 5.** The same issue reports Pi 5, Debian 12, kernel 6.12 PREEMPT_RT, JACK2 and a systemd service, with pads, knobs, buttons, LEDs and both screens working, and a local patch to leave interface 5 free for their own screen renderer. The deployment §11 describes is not untried ground.
- **How to send the screens.** Deckard, autotel and santiagojorda's driver all converge on what §7 does: send only the changed rows, at no more than 60 fps, from a thread apart from the controls. autotel measures a single knob move at about 30 KB instead of 261 KB; ours is the same order.
- **LED shades.** Deckard issues #154–#156 report that on the MK3 the "bright" shade the app asks for comes out as the white-mixed flash level, so a selected and a flashing pad look alike. Octachrome uses level 3 for "bright" and 1 for "dim" (`leds.rs`), so expect the same on the unit; it is part of the unverified LED palette ([roadmap.md](roadmap.md)).
- **macOS transfer timeouts.** cabl issue #2 (2017, OS X 10.11) is a libusb `transfer error: timed out` that the author called harmless. We saw none.

### How the closest projects handle instruments (read 2026-12-06)

Kept here so the comparison is not lost; what Octachrome could do with it is in [instruments.md §3](instruments.md). Both projects are GPL: read for ideas, never copied (§10).

| | **Machinista** (Raspberry Pi 4 and 5) | **Deckard** (desktop) |
| :-- | :-- | :-- |
| **Built in** | A four-oscillator "Machinista Synth" with factory patches; a native sampler; twelve stereo insert effects (EQ, compressor, limiter, transient, reverb, delay, chorus, flanger, phaser, tremolo, vibrato, auto pan) | A sampler, an audio-loop player, six drum synths, Bass Synth, Poly Synth, Replicant (its own subtractive synth) and **Plaits** (all 24 engines, MIT) |
| **Plug-ins** | **LV2 only**, and the public image carries none: OB-Xd, Dexed and RaffoSynth are optional, installed from the web page (Upload and check). Each plug-in gets a JSON "profile" (`app/plugin_profiles_data/*.json`) that lays its controls on the controller; a patch format that is not LV2's needs a provider in code | VST3 (and VST2 that has a VST3), Audio Units on macOS; on Linux Windows plug-ins through Wine and yabridge, and NI's have no Linux version |
| **Sounds** | WAV and MP3 (MP3 becomes WAV); **SoundFont import converts an SF2 instrument into a native sampler sound**; root notes set by hand or read from file names like `Rhodes A2.WAV`, pitch is not detected | WAV, AIFF and MP3; Maschine libraries read from the player's own install. SF2 and SFZ are not mentioned |
| **Autosampler** | **Records an LV2 instrument or an external MIDI instrument into a new sampler sound**, so a plug-in becomes a sound that costs no CPU to play | Not mentioned |
| **Extension** | The plug-in profile JSON and the web page; no SDK for writing a native instrument is described | A folder of controller scripts (`docs/controller-api.md`), for controllers, not instruments |
| **Raspberry Pi** | The target. ALSA playback queue of 128 to 4096 frames, DSP blocks of 256; no CPU or voice figures in what was read | Not mentioned |

Not read in Deckard: `DEVELOPMENT.md`, `docs/` and its manual. Machinista is read in depth in the next subsection.

What this changes in the analysis of [instruments.md §3](instruments.md): Machinista shows that a Pi 4 and 5 groovebox can offer a large catalogue by **turning instruments into sampler sounds** (the SF2 import and the autosampler) instead of running them live, and that LV2, not VST3, is the plug-in format that exists for Linux ARM.

### Machinista in depth (read 2026-12-06)

The closest development to Octachrome: a groovebox on a Raspberry Pi 4 and 5 driven by a Maschine, MK3 included. Read from its documents on the `beta` branch (the default; `master` was not compared), v0.1.0-beta.22. Not read: its source code, `SECURITY.md`, `GITHUB_PUBLISH.md`, `MASCHINE_PLUS_SUPPORT.md`, `MK1_MIDI.md` and the manuals on GitHub Pages. **Nothing here is copied code**; the licence is below. Where a number is written, it is theirs, and whether it holds for Octachrome is unmeasured.

**Hardware and the system**
- Pi 4 and 5 are the beta target (Raspberry Pi OS 64-bit, Debian Trixie). The Pi 3B is paused: "controller/network stability and CPU usage". The MK3 gives audio over its own USB (2 in, 4 out at 48 kHz: main L/R on 1/2, headphones on 3/4), so the Pi needs no audio hat; the Mikro, MK1 and MK2 need a USB interface or a hat.
- **One source tree, capability profiles.** `/etc/machinista/hardware-profile` is read at boot (Python in `app/hardware_profiles.py`, the engine in `src/audio/hardware_profile.hpp`). `standard` (Pi 4 and 5): sampler 64 voices and a 512 MiB sample budget, synths, LV2. `pi3b-sampler`: 16 voices, 192 MiB, no synths, no external LV2, buffer 512. **Samples are loaded whole into RAM**, and the budgets count decoded samples only. A profile never changes the project format. Compiled with `-march=armv8-a -mtune=cortex-a53` for the small board, never `-march=native`.
- **Audio:** ALSA playback queue of AUTO, 128, 256, 512, 1024, 2048 or 4096 frames; the DSP and LV2 block stays at **256 frames**; the tested buffer was 512 for the synth effects. No CPU, latency or RAM figures are published.
- **Threads:** audio and recording deadlines come before the display; USB, file jobs, catalogue updates and rendering are separate workers; **no file decoding or plug-in scanning in the audio callback**. Long jobs (SF2 conversion, format conversion, MP3, stems) run on a low-priority worker.
- **Data:** an exFAT partition called MACHINISTA made on first boot, visible on macOS and Windows: `Samples/Library`, `Sample Kits`, `Projects`, `Exports`. A web page at `machinista.local:8080` (no login, for a trusted network; a hotspot is the fallback) uploads and manages the same things. Image written with Raspberry Pi Imager; signed updates in Beta and Release channels with a rollback of the code only.

**The MK3 on the Pi** (compare with §7 and §10 here)
- Screens at 480 x 272, snapshots aimed at 30 Hz. Same packet shape as ours (16-byte rectangle header, literal pixel pairs, blit, end), claiming only USB interface 5.
- **Partial rectangle updates are off** because "physical testing showed stale screen contents": each changed screen is sent whole, and only the newest pending frame is kept. Ours sends full-width row bands, which is the same lesson.
- A native encoder runs as an isolated process (128 MiB address-space limit, a 500 ms deadline, a portable fallback). It is **off by default** after "a spontaneous Pi reboot" in a first accelerated test, the cause not found; they say not to advertise a sustained 30 fps.
- Pads: report 0x02 tells a light contact from a firmware strike; PAD SENS sets a software threshold, PAD CURVE the velocity response. Their 101-step hardware calibration passed; audio by ear, DIN MIDI and long live load are listed as not verified. Protocol checked against autotel/maschine-mk3-linux.

**Instruments**
- **A "Sound" is the unit of everything.** A sampler Sound holds zones (key and velocity ranges, root note, tuning, gain, pan, start and end, loop with crossfade), one envelope, polyphony and release, and an effect strip, and **owns copies of its samples**. A live LV2 Sound stores the plug-in state instead and keeps no binary.
- **SoundFont import** is "a first-stage SF2 converter, not a complete SoundFont synthesis engine": an uncompressed `.sf2` is read, one instrument is inspected (zone count, notes, blocking errors) and converted to a native sampler Sound, with no FluidSynth. Read: 16 and 24-bit PCM, key and velocity ranges, root notes, tuning, attenuation, pan, offsets, sustain loops. **One shared envelope and filter, taken from the first zone.** Not reproduced: custom modulators, modulation LFOs, delay and hold stages, resonance, scale tuning, exclusive classes, fixed key or velocity. **Blocked:** ROM samples and compressed SF3. Limits: 512 MiB per upload, 64 stored fonts; per instrument 128 zones, 64 MiB per sample region, 256 MiB of unique decoded data. An oversized instrument is refused before extraction, never half imported. The result carries a `SoundFont.json` with the compatibility notes; no SoundFont is shipped.
- **Autosampler** records a live LV2 instrument or an external MIDI instrument (MIDI out and the audio input) into a Sound: lowest and highest note, an interval of 1 to 24 semitones, up to 8 velocity layers, note length 0.05 to 30 s, a tail up to 10 s, a gap 0.05 to 5 s, an optional trim at −60 dB keeping 2 ms before the attack. **No automatic looping and no pitch detection.** Up to 128 zones, 64 MiB per zone, polyphony 16. A cancelled run publishes nothing; failed takes are kept; a silent run fails; clipped or partly silent takes are reported after the save.
- **Sample Kits** are separate: banks of 16 pads (4 x 4, pad 1 bottom-left), up to 128 banks and 2,048 pads a set. Imports: their own ZIP, **MPC XPN/XPM** (drum programs keep pad positions, banks and velocity layers; MPC keygroups, layers and round robin are not rebuilt), `.mxgrp` as an editable draft, and audio folders or ZIPs grouped into banks. WAV, AIFF, FLAC, MP3 and OGG become PCM WAV. Protected Native Instruments content is not decoded.
- **WAV naming:** root notes can be read from file names (`Rhodes A2.WAV`, `Piano_F#3_v100.wav`), with a choice of octave convention; pitch is never detected from the audio.
- **LV2 plug-ins:** hosted through lilv; **none ships in the public image**. Four separate ARM64 ports are released from their own repositories: Dexed (GPLv3), OB-Xd (GPLv3, from the 2DaT source), RaffoSynth (MIT) and Calf Essentials (LGPL and GPL parts), uploaded from the web page as a binary ZIP. A JSON **profile** per plug-in URI (`app/plugin_profiles_data/*.json`) lays its controls on **pages of eight encoders** (OB-Xd 77 controls on 11 pages, Dexed 168 on 25, RaffoSynth 32 on 7); a patch format of its own still needs a provider in code. Bank imports: OB-Xd `.fxb` and `.fxp`, Dexed `.syx`. The field names of the profile are not in the documents.
- **Built in:** a four-oscillator synth with 264 factory patches in 13 banks (eight generated 32-frame wavetables, no recordings), a patch may load Chorus, Delay or Reverb as ordinary inserts (16 slots at most), and **twelve stereo insert effects**: EQ, compressor, limiter, transient, reverb, delay, chorus, flanger, phaser, tremolo, vibrato, auto pan.
- **Also built, which Octachrome does not need:** stem separation (a 4-stem ONNX model, 1.5 GiB of free RAM, "several minutes on a Pi", 60 s and 64 MiB at most), MP3 export through FFmpeg, a clip arranger (512 clips, 1,024 bars), a Controller Lab survey page for new controllers.

**Licence and what it means**
- **GPL-3.0-or-later**, authorized by the owner on 2026-11-04 (a source-available licence before; older images still carry its text). Music made with it is not GPL. Third-party and LV2 components keep their own licences, and the image is an "aggregate". Contributions stay GPL-3.0-or-later with no copyright assignment.
- Octachrome's rule is no GPL code and no GPL dependency ([CONTRIBUTING.md](../CONTRIBUTING.md), §10). So what is taken is **what they do, their formats and their numbers**, plus the same open building blocks; their code is not copied, and Dexed and OB-Xd are not bundled.

**Gotchas they wrote down:** image writing erases the card and Imager's customisation must stay off; an update needs playback and recording stopped; APT changes "cannot be atomically rolled back"; moving library files does not rewrite a project's sample paths; read-only USB can be browsed but not written.
