# Octachrome — Instruments

**Instruments are the centre of Octachrome.** The sequencer, the Brain, Punch-in and the buttons always do the same and stay small. What grows is the collection of instruments ("cartridges"): it starts with a small set, anyone can add a new one, and each is used as quickly as on an OP-XY.

This document rules together with the [UX/UI Treatise](design.md) and the [button map](buttons.md).

## 1. What an instrument is

An instrument is a piece of code that fulfils the `InstrumentCartridge` contract (`crates/octachrome-cartridge`). It has four parts, always the same:

| Part | What it is | Limit |
| :-- | :-- | :-- |
| **Sound** | Receives notes, returns stereo audio at 48 kHz | Must fit the CPU budget of the Pi (section 5) |
| **Parameters** | 4 of sound (button 5, knobs 5–8) and, if needed, 4 of shape (button 6) | **At most 8.** If the engine has more, the instrument picks the 8 that matter |
| **Drawing** | An animated graphic that shows what the sound does, in the central area of the right screen | Uses the colours of knobs 5–8 for what those knobs move |
| **State** | Save and load its values (presets and parameter locks) | A list of numbers, versioned |

An instrument that has a pitch can also bend it (2026-11-17): `set_pitch_bend(semitones)` is the wheel of a keyboard that plays it by MIDI (±2 at the ends; 0 is the centre), and it is optional, like the rest of what an instrument can add. FM bass, macro, resonator, sampler and granular bend, the MIDI out sends the wheel on, and the drums and the kick have no pitch to bend.

The track's effect and modulation (buttons 7 and 8) are not the instrument's: they are the same for all, which keeps each instrument simple. The effect is one of delay, reverb, chorus, filter or drive; the LFO can move any of the instrument's eight knobs, so what an instrument offers to move is exactly its parameter list.

## 2. Rules for an instrument

1. **One sound idea.** A kick, an FM bass, a string chord, a resonator. Not a synth with 200 parameters.
2. **Eight knobs are enough.** The first 4 are the ones that change the sound most. One-word names, lowercase (`tune`, `decay`, `color`).
3. **The drawing explains the sound.** Someone who does not know synthesis has to see what changes when each knob is turned. No text in the drawing.
4. **It always sounds good.** Any combination of the 8 knobs has to give a usable sound (as on the OP-1 and OP-XY).
5. **Fast.** It loads in under 100 ms and does not allocate memory while sounding.

## 3. How an instrument is added (extension mechanism)

In three stages, from the simplest to the most open:

| Stage | How | For whom | Status |
| :-- | :-- | :-- | :-- |
| **1. In code** | A Rust crate that implements `InstrumentCartridge` and is registered in `builtin_names()` / `create()` (`crates/octachrome-cartridges/src/lib.rs`). Compiled with Octachrome. It can wrap MIT-licensed C/C++ code (like macro) | Us and anyone who knows Rust | ◐ (contract and list done; choosing them with PLUG-IN is missing) |
| **2. Separate package** | The instrument is compiled as a library (`.so` on the Pi, `.dylib` on Mac) and copied to a `cartridges/` folder. Octachrome loads it at start-up | Anyone who programs, without touching Octachrome | ○ |
| **3. Without compiling** | Instruments described in a patch language (for example Faust or a format of our own) that Octachrome converts | People who design sound but do not program | ○ (to investigate) |

**Drawing kit:** `octachrome-gfx` already has what the drawings need (smoothed circles, arcs, lines and boxes, the Jost typeface, theme and per-knob colours). Later a small library of reusable drawings is added: oscilloscope, envelope, polar waveform, keyboard, waves. That way a new instrument looks good without designing everything from scratch.

## 4. Initial set and candidates

### Already done

| Instrument | Idea | Drawing |
| :-- | :-- | :-- |
| **KickSyn** | Synthetic kick: tone, decay, punch, saturation | A drum head seen from above |
| **FmBass** | Two-operator FM bass | A planet and moon in orbit, the envelope as a mountain |
| **MidiOutBridge** | Sends the track out the MK3's DIN MIDI to an external synth | A DIN connector and notes leaving through the cable |
| **resonator** | A string or a bank of bells that rings when a note strikes it; four voices (a fifth note takes the oldest). Sound: `type` (string, bells), `structure`, `bright`, `damping`. Shape: `decay`, `color`, `spread` (how far apart the four voices sit in the stereo field), `level`. Built on the string and modal engines of the Plaits code (MIT) | A string held at both ends that shivers with the sound (structure bows it, bright thickens it), or eight rings spaced as the modes of a bell are, fading outward with the damping |
| **drums** | Eight percussion sounds on one track, chosen by the pitch of the note: C kick, C# snare, D closed hat, D# open hat, E tom, F clap, F# rim, G crash (the notes above G wrap round). The knobs edit the sound picked with the `sound` knob and each sound keeps its own values. Sound: `tune`, `decay`, `tone`, `snap`. Shape: `body`, `level`, `pan`, `sound`. Built on the percussion engines of the Plaits code (MIT) | The eight sounds as a 4 × 2 grid of keys, each with a small picture that flashes when it plays; the chosen one large, with the four colours of knobs 5–8 showing tune (height), decay (size), tone (rings) and snap (spikes) |
| **sampler** | Plays recorded sounds with the keyboard and the steps. Sixteen places like everything else: eight sounds that come with it (pluck, bell, pad, voice, thump, sweep, glass, glitch, all made by the code, so nothing has to be installed; the five that have a pitch are made on a C, so that a note plays that note: pluck and pad on C4, bell and glass on C5, voice on C3, and the bell's partials are the octave, the twelfth, two octaves and the fifth above them, so that it plays chords) and eight for the player's own WAV files from `~/.config/octachrome/samples/` (`OCTACHROME_SAMPLES` overrides it), in the order of their names; any rate, 8–32 bit or float, mono or stereo, up to ten seconds. The folder is read when the instrument is made and again whenever SAMPLING or PLUG-IN is opened: files that are new or changed are put in the instruments that play (a place whose file is gone becomes empty). A note plays the sound at its own pitch for C4 and shifted by the interval for others; eight voices. Sound: `sample`, `start`, `length`, `tune` (± 24 semitones: it is also the root note, to play in tune a sound recorded on another note). Shape: `attack`, `release`, `loop` (`one shot`, `loop`, `slices 8`, `slices 16`, `hits`), `level`. One shot plays through and fades over the last `release`; loop repeats the window while the note is held and fades when it is let go; slices cut the window into equal parts and a note plays one (C3 is the first, the notes go round after the last) at its own pitch; `hits` cuts where the sound hits instead (found when the sound is loaded: a jump of 9 dB or more in loudness, 60 ms apart at least, up to sixteen; a slice runs from one hit to the next) | The wave of the chosen sound across the screen, the part that plays lit between two marks (`start`, `length`), a mark for the tune, a tick between the slices (or at each hit), a white line for every voice that is playing |
| **granular** | Plays a sound as a cloud of grains (very short, overlapping pieces). The sound is one of the sampler's sixteen places (the eight that come with it and the player's own; what SAMPLING records goes in at once). Up to four held notes: each grain takes its pitch from them in turn (C4 is the sound's own). Sound: `sample`, `position` (where in the sound grains are cut), `size` (32 ms to 512 ms), `density` (regular below the middle, random above, a dead zone in the middle where only the grain a note starts is heard). Shape: `tune` (± 24 semitones), `texture` (the window of a grain: a trapezoid when low, a raised cosine when high), `spread` (between the speakers), `level`. Up to 32 grains at once; the quality of their interpolation falls as they get busy. Built on the granular player of Clouds (MIT) | The wave of the chosen sound, a band over the part where grains can start, a line where they are cut from (`position`) and one under it as long as a grain (`size`), and every grain that sounds as a bar where it reads, as tall as its window is open and higher or lower as it sits between the speakers (`spread`); the pitch as a mark on a short scale |
| **macro** | 24 engines in one (virtual analogue, FM, wavetable, chords, voice, strings, percussion), from the Plaits code (MIT, `crates/octachrome-plaits`). Sound: `engine`, `harmonics`, `timbre`, `morph`. Shape: `decay`, `color`, `variant`, `level` | A ring of 24 engines, a polar waveform that beats with the level, and a timbre × morph field |

macro is monophonic and uses gate semantics (the 6-operator FM engines need the held gate). It goes to sleep and gives exact zeros when it is not sounding.

### What could be installed as an instrument (analysis, 2026-12-06)

An analysis asked by Javi, **not a decision**: it does not change the three stages above. It sorts the formats that exist by one test. Whatever is installed has to meet five things: a licence without GPL; running on a Mac **and on a Raspberry Pi 4 or 5** (Linux ARM, no desktop); reducing to the 8 knobs of §1; being drawable on the right screen; and not taking the audio down when it fails. Nothing here has been measured on a Pi: the CPU of the Pi 5 and of the Pi 4 is still unmeasured ([§5](#5-budget-on-the-raspberry-pi-5), [roadmap.md](roadmap.md)). From the target of §5 (under 60 % of one core for eight tracks) each instrument gets roughly 7 % of a core.

| | Category | Examples | Licence | On the Pi 4 / Pi 5 | Verdict |
| :-- | :-- | :-- | :-- | :-- | :-- |
| A | **Sample data** (no executable code) | SoundFont (SF2) with TinySoundFont; SFZ with sfizz; the player's own WAV packs | TinySoundFont MIT; sfizz BSD-2 as listed, its dependencies Apache and BSD; each sound library has its own | TinySoundFont is a single C file. sfizz on ARM: not checked. A big SF2 does not fit a 2 GB Pi 4 nor the 100 ms load of §2 | **Yes, small:** a cap on size and on polyphony. SFZ is doubtful |
| B | **Engines in source, inside the project** | Mutable Instruments (Plaits, Beads, and what is already here: macro, resonator, granular) | In the MI repository the STM32 code is MIT and the AVR code GPL (its README does not say which module is which). The source headers were read module by module on 2026-12-06: see the list under the candidates | The only category known to start on a Pi; its load is unmeasured | **Yes.** The safe base |
| C | **Plugins in a standard format** | CLAP, VST3 | CLAP MIT; the VST3 SDK MIT since 3.8 (2025-10) | For VST3 and CLAP specifically, Linux ARM binaries were not checked (this row was written before Machinista was read). The Pi boots without a desktop, and plugins bring their own window; Machinista avoids that by hosting LV2 with its own screens, **so plug-ins on a Pi do work: see row I** | **Not for VST3 and CLAP as such; LV2 is row I.** Before Machinista this row said "out for the Pi", which was too strong. At most a Mac-only extra, which breaks "everything runs on a Pi", and §6 says Octachrome is not a plug-in host |
| D | **The MPC plugin SDK** ("VST2-ish") | Akai's official SDK, 2026-11-12 (MPC OS 3.10.1) | Reported MIT on inMusic's GitHub; **not checked in the repository**: the original press notes give no licence, language or architecture | Plugins are for the MPC, not for Octachrome | **Out.** A design reference only |
| E | **Embedded runtimes** | WebAssembly, Faust, Pure Data (libpd) | Not checked for Faust and libpd | An interpreter is slow for audio; with a JIT the cost is unmeasured | **Conditional** on a measurement on the Pi. Faust can generate Rust or C++ that is compiled beforehand and enters as B |
| F | **External hardware** | MIDI profiles: a file that maps a synth's CCs to the 8 knobs and names them | The player's own data | `MidiOutBridge` already exists; almost no CPU | **Yes** |
| G | **Out of scope** | Surge XT and Vital (GPL); AIR plugins of the MPC (proprietary) | GPL or proprietary | – | No |
| H | **Instruments turned into sampler sounds** (added after reading Machinista, 2026-12-06) | A SoundFont converted once into a sampler Sound; an external synth or a plug-in recorded by an autosampler; kits of 16 pads imported from audio folders and MPC XPN/XPM | The formats are public; each sound library has its own licence | **Proven on a Pi 4 and 5 by Machinista** (64 voices, 512 MiB of samples held whole in RAM): playing a sampled sound costs little CPU, whatever made it | **Yes, and the main way.** It needs multisample zones in the sampler first. Plan: [roadmap.md](roadmap.md) §10 |
| I | **LV2 plug-ins** | Dexed, OB-Xd, RaffoSynth, Calf as ARM64 ports | LV2 is open; Dexed and OB-Xd are GPL-3.0, RaffoSynth MIT, Calf LGPL and GPL; the licence of `lilv`, the host library, **was not checked** | **Machinista hosts them on a Pi 4 and 5**; no CPU figure is published | **Possible: it already runs on a Pi in Machinista.** What is left is a decision of Javi (the GPL plug-ins would be installed by the player and never bundled, and a plug-in has far more than 8 knobs). Plan: [roadmap.md](roadmap.md) §10 |

What the analysis leaves in the air, to look at before committing to anything: sfizz on the Pi; the licence of Faust and of libpd; the real repository and licence of the MPC SDK; and the cost of a WebAssembly runtime on the Pi. [architecture.md §13](architecture.md) has Machinista, a groovebox that already does this on a Pi 4 and 5: it does not run most instruments live, it converts them into sampler sounds (rows H and I). Native libraries (stage 2) add no CPU on the Pi but a faulty one takes the audio down; loading them in another process softens that and adds latency against a 2.7 ms buffer.

**Order proposed, pending Javi's decision:** first, data that cannot break the audio (A in small sizes, F) and the MIT engines of B; then a tool that renders each instrument and measures its cost per block on the Mac, calibrated once on a Pi 4 and a Pi 5, so that an instrument declares its cost and one that does not fit is refused (§5); only then a runtime (E), and C last, if ever. Sources: [Akai SDK press](https://www.musicradar.com/music-tech/you-can-now-vibe-code-plugins-for-your-mpc-with-the-help-of-akais-official-sdk), [VST3 under MIT](https://sonicstate.com/amped/2025/10/30/vst-3-now-available-under-mit-license/), [CLAP licence](https://cleveraudio.org/1-feature-overview/_open_licnese/), [TinySoundFont](https://github.com/schellingb/TinySoundFont), [sfizz](https://github.com/sfztools/sfizz), [Mutable Instruments code](https://github.com/jorge-dl/pichenettes-eurorack).

### Candidates (known engines that run on a Pi)

| Source | What it brings | Licence | May it be included? |
| :-- | :-- | :-- | :-- |
| **Plaits** (Mutable Instruments) | 16 synthesis engines in one: virtual analogue, FM, wavetable, chords, voice, strings, percussion. Already designed for 3–4 knobs | MIT | **Yes.** There are already partial Rust ports (for example the DX7 engine) |
| **Braids** (Mutable Instruments) | More than 40 oscillators on a single "timbre/colour" control | MIT | **Yes** |
| **Rings / Elements** (Mutable Instruments) | Physical resonators: strings, bells, tubes | MIT | **Yes** |
| **Clouds / Beads** (Mutable Instruments) | Granular on a sample | MIT | **Yes** (useful for the future sampler) |
| **Surge XT** | A huge synth with very many oscillators and filters | GPL-3.0 | **Only if Octachrome becomes GPL**, or if only its ideas are used, without its code |
| **Vital** | Wavetable | GPL-3.0 | Same as Surge |

Clouds' granular code was checked on 2026-11-16: the files carry the MIT notice (Copyright 2014 Emilie Gillet), which is kept in the source of the granular.

**The whole Mutable Instruments repository, checked on 2026-12-06** by reading the licence notice at the top of every source file of each module (the README only splits MIT from GPL by processor family, and names no module). **MIT in the notice of nearly every file:** Plaits, Braids, Rings, Elements, Clouds, Beads, Warps, Tides, Tides 2, Marbles, Stages, Peaks, Streams, Frames and Yarns. **GPL:** Grids, Branches and Edges (the AVR modules). The only GPL notices inside the MIT modules are in their `test/` files, which are not taken. The vendored `stmlib` is MIT (`crates/octachrome-plaits/vendor/LICENSE-stmlib`); `avrlib`, which the AVR modules use, was not read. What each MIT module could be for in Octachrome (none has been measured on a Pi):

| What it is | Modules | In Octachrome |
| :-- | :-- | :-- |
| **Sound sources** | Braids (oscillators; probably overlaps with the engines of Plaits, not compared), Elements (modal synth: strike, blow and a resonator; richer than Rings and probably heavier), Peaks (drum voices; Octachrome has `drums`) | Instruments. **Elements is the one that adds most**, after measuring its cost |
| **Processors** | Warps (meta-modulator and vocoder), Beads (granular effect, Clouds' successor; the README says its code is not verified on a module), Streams (dynamics) | Not instruments: effects of a track or of the master |
| **Modulation and chance** | Tides, Tides 2 (function generators), Marbles (random generator), Stages (envelope segments), Frames (keyframer) | Make no sound: ideas for the LFO, the Brain and parameter locks |
| **Not applicable** | Yarns (MIDI to voltage) | No |

Whatever is taken keeps the notice of its file and a name of its own, like the instruments above.

Legal note on Mutable Instruments: the code of the STM32 modules (Plaits, Braids, Rings, Elements, Clouds, Beads and the others listed above) is MIT, but the name "Mutable Instruments" is a registered trademark and its author asks that the module names not be used in derived works. Octachrome instruments based on that code carry names of their own (for example "macro", "resonator") and say in the credits where they come from.

### Proposed order

1. ~~**macro**~~ (from Plaits): done.
2. ~~**resonator**~~: done (string and bells, from the Plaits modal and string engines).
3. ~~**drums**~~: done (eight sounds chosen by the pitch of the note).
4. ~~**sampler**~~, stages 1 and 2 done (plays the eight that come with it and the player's WAV files; SAMPLING records what Octachrome plays or the audio interface's input, cuts it and saves it into one of the player's eight places). Stage 3, BROWSER, is done for every instrument (presets per instrument, the player's eight; the sampler's preset keeps the sound chosen and its cut).

## 5. Budget on the Raspberry Pi 5

It has to be measured on the real Pi, but the target is: 8 tracks sounding at once, 128-sample buffers (2.7 ms), and under 60 % of one core for all the audio. Each instrument declares how many voices it uses and Octachrome warns if a combination does not fit. The CPU on the Pi 5 has not been measured yet.

## 6. What Octachrome is not going to be

- A DAW or a VST plug-in host by default: instruments are few parameters and a drawing, not enormous panels. Hosting LV2 plug-ins on pages of eight, as Machinista does, is possible and is Javi's decision ([roadmap.md](roadmap.md) §10, D2 and D3).
- A box of thousands of parameters: if something needs more than 8 knobs, it is two instruments.

## 7. Eight and eight

Everything in Octachrome is built on eight, and the MK3 has sixteen pads. So the library is **8 factory instruments plus 8 places for the ones you install**, and the projects are **8 factory projects plus 8 of your own**. On the pads: pads 1–8 (the top two rows) are what ships, pads 9–16 (the bottom two rows) are yours. Decided by Javi on 2026-11-13.

| | Factory (pads 1–8) | Yours (pads 9–16) |
| :-- | :-- | :-- |
| **Instruments** (PLUG-IN) | 8 that always ship and cannot be removed | 8 places for instruments installed as separate packages (stage 2 and 3 of §3) |
| **Projects** (FILE) | 8 music projects that always ship (done: eight songs in eight styles: house, techno, garage, dnb, trance, amapiano, ambient, lo-fi; [§9](#9-the-eight-pieces-that-come-with-it)) | 8 places for the player's own projects (done) |

The factory eight, confirmed by Javi on 2026-11-14 (all exist since 2026-11-16). **They are ordered from the most guttural to the most refined, drums first, the leads next to last and the MIDI out last (decided by Javi on 2026-11-15)**; that order is the order of the pads of PLUG-IN and of the standard tracks: A drums, B KickSyn, C FmBass, D resonator, E sampler, F granular, G macro, H MIDI out. The MIDI out is last because it makes no sound of its own, and because the MK3 will eventually also take input: MIDI out and sound in. The order of work is drums and resonator (done), sampler (stage 1 done), granular.

| # | Instrument | Idea | Status |
| :-- | :-- | :-- | :-- |
| 1 | **drums** | Eight percussion sounds on one track, in eight lanes | ✓ |
| 2 | **KickSyn** | Synthetic kick | ✓ |
| 3 | **FmBass** | Two-operator FM bass | ✓ |
| 4 | **resonator** | Plucked strings and struck bells, four voices | ✓ |
| 5 | **sampler** | Play sounds: eight that come with it and the player's own (SAMPLING records them) | ◐ |
| 6 | **granular** | Granular on a sample (the grain scheduler of Clouds, MIT, rewritten in Rust) | ✓ |
| 7 | **macro** | 24 engines in one (from Plaits): the leads | ✓ |
| 8 | **MidiOutBridge** | The track out to an external synth (later also sound in) | ✓ |

Rules: the factory eight meet §2 like any other instrument; each factory project shows one thing (an instrument, a rhythm idea, the Brain) and is made only with the factory eight, so it always loads. Removing, replacing or overwriting a factory slot is not possible; a user slot starts empty.

### How drums are programmed: eight lanes

A drum track is a **kit** with eight lanes, one per sound, and a step can have several lanes on at once (a kick and a hat together). It is not a melody: a step has no note, its sounds are lanes.

- **Right screen (the sound):** screen button 6 (`shape`) opens the second page, whose last knob, `sound`, chooses the sound; you hear it as you turn. The other knobs edit that sound (tune, decay, tone, snap, body, level, pan) and also play it.
- **Left screen (the sequencer):** the eight lanes by sixteen steps, the chosen lane lit and the playhead marked. The sixteen pads are the steps of the chosen lane: **tap a pad** and that sound is on that step (it plays); tap again and it is off. The other lanes of the step stay as they are.
- **Components** (ratchet, chance, every…), velocity and gate are per step and apply to all its lanes; they are in the step inspector on the left (hold a pad, or screen button 2). A kit step has no `note` knob.
- Lane n plays note 60 + n; its pitch class is what picks the sound (C kick, C# snare, D closed hat, D# open hat, E tom, F clap, F# rim, G crash). A track becomes a kit the first time you tap a pad on a track whose instrument is drums.

Still to come: the chromatic KEYBOARD and PAD MODE, which will play the eight sounds straight from the pads ([buttons.md](buttons.md)).

## 8. Presets that come with the instruments

Each of the six sounding instruments has **eight presets** of its own, shown in the top two rows of BROWSER (the player's eight are the bottom two; see [buttons.md](buttons.md)). A preset is the value of the instrument's eight knobs (a knob it does not name, `-`, stays where it is: the drums' presets leave `sound`, `level` and `pan` alone, so a preset shapes whichever sound is chosen). They live in one text file, `crates/octachrome-cartridges/presets.txt`, read by the program and the tests and copied into the twin (a test keeps the copy equal).

They were written after the kinds of sound that grooveboxes of this family ship (bass, keys, leads, pads, effects and drum kits; no list of any other maker's factory sounds was copied, and the names are our own). The tests check that every one plays, is not silent or clipped, differs from the other seven, and that the names are true (deep is lower than click, boom rings longer than tight, metal is brighter than sub, gong outlasts muted). **They are a first set to be tuned by ear on the unit**: keep the ones that sound right, change the rest by saving yours in BROWSER and sending them over.

| Instrument | The eight presets |
| :-- | :-- |
| KickSyn | deep, punch, boom, tight, click, dirty, soft, hard |
| FmBass | sub, round, growl, metal, pluck, slide, acid, fat |
| resonator | nylon, steel, harp, muted, bell, glass, gong, chime |
| drums | tight, boomy, bright, dull, snappy, loose, lofi, hard (applied to the sound that is chosen) |
| sampler | pluck, bell, pad, voice, thump, sweep, glass, tick (they choose one of the sounds that come with it and how it is cut) |
| macro | lead, strings, chip, organ, chords, swarm, pluck, modal (each on its own engine) |
| midi out | none: its knobs are channel, transpose, velocity and `cc74` |

## 9. The eight pieces that come with it

The factory projects (FILE, the top two rows) are **eight whole songs in eight styles of electronic music**, each of about two minutes, made as the style is made (its tempo, groove, form and sounds), so that the first thing anyone hears is what the machine can do. They use the factory instruments with their presets ([§8](#8-presets-that-come-with-the-instruments)), the sampler, the track effects, the LFO, the Brain, players and step components, and each is a different tempo, feel and mix of tracks. Their levels are brought to about the same loudness (a test measures it). **Like the presets they were made by measurement and are a first set**: keep the ones that move you and replace the rest.

| # | Piece | Tempo | What it shows |
| :-- | :-- | :-- | :-- |
| 1 | **house** | 122 | **A whole song of about two minutes** (67 bars): intro, groove, main, a fill, break, a build in two parts, a bar of breath, the drop, a fill and the drop again, and the outro: eleven scenes in a song of twelve steps that plays by itself from PLAY. Deep Chicago house, made so that every instrument has a job and the mix is balanced by measurement (each track was rendered alone): the kick on every beat with nothing else on it; a bass that lives between the kicks (short ghost notes, the fifth and the octave as accents); **the chords**, an electric piano (the macro's `fm` engine) that plays a minor seventh on the chord that sounds, as stabs on the off-beats that change rhythm every second bar and as long chords in the break; a soft pad (the sampler's bell sound, played as a chord); a plucked hook (the resonator) on the notes of the chord; a dark, quiet cloud (the granular, bells, low) for air; a kit with the clap and the snare forward and the hats back, every step with its own velocity. The harmony is only minor sevenths (Am7, Dm7, Em7), because the instruments stack a minor seventh on the note. The build rises: a clap roll from soft to loud, a kick roll, chords that speed up, and a bar with no drums before the drop. Not in the twin yet: the parameter locks that open the cloud in the build |
| 2 | **techno** | 124 | **A whole melodic techno song** (74 bars, about 2:25) in D minor: intro, groove, the arpeggio comes in, a first peak, a breakdown without the kick, a build in two parts, a bar of breath, the drop, a fill and the outro: eleven scenes in a song that plays by itself. A kick on every beat, tuned to the fifth of the key (A); a rolling bass on the three sixteenths between the kicks whose tone moves slowly (an LFO on its index); a sixteenth arpeggio on the macro's `va filter`, accented every three, whose filter is closed at first and opens in the build step by step (TIMBRE locks) and stays open in the drop; a hook on a plucked string (the resonator's harp) in the breakdown and the drop; a pad on open chords (sus2 on the sampler's bell, which fits every chord of the key) and air from the granular's bells an octave down; hats with accents, a dry clap, rims on a 3-3-2, snare rolls. The chords are Dm, Bb, F and C: the arpeggio and the hook play single notes that the Brain puts on the chord, so each chord sounds as it is. Measured by rendering every track alone: the granular's thump rings at its own pitch (it was out of the key) and a low drone of grains muddies the kick, so the granular is air, not rumble. Not in the twin yet: the locks that open the filter |
| 3 | **garage** | 132, heavy swing | **A UK garage (2-step) song** (68 bars, about 2:05) in F minor: intro, verse, hook, the verse again, break, build, the last hook, outro. The kick leaves two and four (one and the "and" of three: the skip of two-step), a snare with a clap on two and four, hats on the off-beats with ghost sixteenths that the swing drags; a bass that bounces between the root and its octave; organ stabs (the macro's analog voice, short) on minor sevenths; chopped vocals (the sampler's voice, single notes on the chord, a stutter, one a little late); plucks on the off-beats in the last hook; a breath from the granular's bells. Fm7, Bbm7, Cm7. Measured: the macro's phase distortion was shrill (3.6 kHz) for an organ, the kick sat under the bass |
| 4 | **dnb** | 174 | **A liquid drum & bass song** (97 bars, about 2:15) in E minor: a long intro, the break rolls in, a bar of breath, the drop, a break, a build, the drop again, the outro. A two-step break (the kick on one and the "and" of three, the snare on two and four with ghost notes), hats on eighths; a reese (the bass's growl with an LFO on its index) holding the roots; long open pads (sus2) on the macro's analog voice with a chorus; a melody on the resonator's harp in an echo; voices from the sampler; shimmer from the granular's bells. Em, C, G, D. Measured: the reese is loud by nature (it was at -14 dB, over everything) |
| 5 | **trance** | 138 | **An uplifting trance song** (81 bars, about 2:20) in A minor on Am, F, C, G: intro (kick and open hats), the bass gallops in with a sixteenth arpeggio, main (the pad held), a long breakdown where the lead is heard for the first time, a snare build from eighths to sixteenths, a bar of breath, the drop with the lead and the pad gated on every sixteenth (the trance gate), the outro. The lead is the macro's swarm (many detuned saws, the closest the machine has to a supersaw) in fifths and octaves; the arpeggio the resonator's nylon; the pad the sampler's bell; air from the granular's bells. Every melody is single notes that the Brain puts on the chord, the pad open chords (sus2) that fit all four. Measured: the gated pad was at -16 dB |
| 6 | **amapiano** | 113, light swing | **An amapiano song** (68 bars, about 2:25) in F minor. Its voice is the log drum: **the KickSyn tuned to C2 (65.4 Hz, so that a note plays that note) with a long decay and little punch**, following the chord with a syncopated line, busier in the drop with a roll. The kit's own soft kick on every beat, shakers on every sixteenth with accents, rims and toms that talk, a clap on two and four; a jazzy piano (the macro's `fm`) on minor sevenths comping across the bar; a marimba (the resonator's nylon string, short); a deep sub, a sung "ah", a cloud from the granular's bells. Fm7, Bbm7, Fm7, Cm7. Measured: the resonator's bell was shrill as a marimba, its muted string too quiet |
| 7 | **ambient** | 70 | **A slow piece** (40 bars, about 2:15, six sections) in F Lydian (the major key with a raised fourth), each chord two bars (F, G, D, C) as open chords: a pad on the macro's analog voice held and strummed with a chorus, a cloud from the granular's bells whose position drifts (an LFO), slow notes on the resonator's harp in an echo, a low glass line on the sampler, a sub; in the middle a heartbeat (a soft kick) and a few ticks of the kit come and go. Nothing hits hard: no snare, clap or crash. Measured: the resonator's bells ring on partials outside the key |
| 8 | **lo-fi** | 80, heavy swing | **A lo-fi hip hop song** (36 bars, about 1:50) in D minor: a dusty kit (a soft kick that lands late, a dull snare tuned to D with ghost notes, dragging hats); an electric piano (the macro's `fm`) on minor sevenths that comes in a little after the beat (a delay on its steps), as a hand plays; a warm sub; a guitar-like phrase on the resonator's nylon; a sung "ah" from the sampler an octave down; crackle from the granular's glitch. Dm7, Am7, Gm7, Am7 (Gm7 and Am7 in the break). Measured: the snare rang on D#, outside the key |

An empty place of the player's in FILE opens a **new empty project** (the standard instruments, nothing in the steps); SHIFT + tap saves it there.

## 10. Credits and where each instrument comes from

| Instrument | Written for Octachrome or built on | Licence |
| :-- | :-- | :-- |
| drums | The percussion models of Plaits (kick, snare, hi-hat, noise, modal); the lanes, per-sound settings and drawing are Octachrome's | MIT (Plaits, `crates/octachrome-plaits`) |
| KickSyn | Written for Octachrome (a sine with an exponential pitch sweep, a decay, a noise click and a tanh drive) | Octachrome's |
| FmBass | Written for Octachrome (two-operator FM with a sub-octave) | Octachrome's |
| resonator | The string and modal engines of Plaits | MIT |
| sampler | Written for Octachrome | Octachrome's |
| macro | The engines of Plaits (24 in the vendored set), with Octachrome's own pages and drawing | MIT |
| midi out | Written for Octachrome | Octachrome's |
| granular | The granular player of Clouds (Mutable Instruments), rewritten in Rust for a stored sound: how grains are scheduled (regular or random, with a dead zone), the window of a grain, the cut-down of a grain that would run past the end, the gain that follows how many sound, and the interpolation that gets cheaper as grains get busy; the bank of sounds (shared with the sampler), the pages, the drawing and the pitch from held notes are Octachrome's | MIT (Clouds; notice in `crates/octachrome-cartridges/src/granular.rs`) |

Four of the eight come from Mutable Instruments code (drums, resonator and macro from Plaits; granular from Clouds) and four are written for Octachrome (KickSyn, FmBass, sampler, midi out). Plaits is by Émilie Gillet (Mutable Instruments). The name "Mutable Instruments" is a registered trademark: it appears only in credits, never as the name of an instrument. The manual says all of this in plain words under "What each one is for, and where it comes from" ([the manual](../guide/manual.tpl.html) is generated into the site).

