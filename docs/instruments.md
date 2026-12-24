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

The track's effect and modulation (buttons 7 and 8) are not the instrument's: they are the same for all, which keeps each instrument simple. The effect is one of delay, reverb, chorus, filter, drive, crush or phaser; the LFO can move any of the instrument's eight knobs, so what an instrument offers to move is exactly its parameter list.

## 2. Rules for an instrument

1. **One sound idea.** A kick, an FM bass, a string chord, a resonator. Not a synth with 200 parameters.
2. **Eight knobs are enough.** The first 4 are the ones that change the sound most. One-word names, lowercase (`tune`, `decay`, `color`).
3. **The drawing explains the sound.** Someone who does not know synthesis has to see what changes when each knob is turned. No text in the drawing.
4. **It always sounds good.** Any combination of the 8 knobs has to give a usable sound (as on the OP-1 and OP-XY).
5. **Fast.** It loads in under 100 ms and does not allocate memory while sounding.

## 3. How an instrument is added (extension mechanism)

In three stages. **The one for players is the third, built on 2026-12-19: an instrument is a text file.**

| Stage | How | For whom | Status |
| :-- | :-- | :-- | :-- |
| **1. In code** | A Rust crate that implements `InstrumentCartridge` and is registered in `builtin_names()` / `create()` (`crates/octachrome-cartridges/src/lib.rs`). Compiled with Octachrome. It can wrap MIT-licensed C/C++ code (like macro) | Us and anyone who knows Rust | ◐ (contract and list done; choosing them with PLUG-IN is missing) |
| **2. Separate package** (decided 2026-12-18: not for now, instruments are added in code) | The instrument is compiled as a library (`.so` on the Pi, `.dylib` on Mac) and copied to a `cartridges/` folder. Octachrome loads it at start-up | Anyone who programs, without touching Octachrome | ○ |
| **3. Without compiling** | A small text in a format of our own (below), copied into `~/.config/octachrome/instruments/`. It appears by itself in the second bank of PLUG-IN, with its icon, its drawing, its knobs and its presets; the same file works on the Mac and on the Pi | People who design sound but do not program | ✓ |

### The text of an installed instrument

`crates/octachrome-cartridges/src/patch.rs` reads it and plays it; `crates/octachrome-cartridges/instruments/` has the three examples (**comet**, **glass**, **reese**), which are also written in the player's folder the first time it is made. One thing per line, `#` begins a comment, and the knobs come before the sound:

| Line | What it says |
| :-- | :-- |
| `name reese` | One word of at most ten small letters, digits or `-`, not the name of one that ships |
| `icon P 2,9 8,4 ; D 12,7 2` | Its icon, in the words of `crates/octachrome-ui/icons.txt` (§2.7 of [design.md](design.md)); without it, a dot |
| `knob cutoff hz 60 6000 0.45` | A knob: name, unit (`percent`, `hz`, `ms` with a lowest and a highest value, or `semis`) and the value it starts from, 0 to 1. **Four or eight knobs**: one page or two |
| `voices 6` | Notes at once, 1 to 8 |
| `osc saw level 0.6 semis detune*0.3` | Up to four oscillators: `sine`, `triangle`, `saw` or `square`, with `level`, `semis`, `ratio`, `width` (square) and `fm` (a sine bent by the oscillator on the line before) |
| `noise level dust*env` | White noise |
| `filter low hz cutoff semis env*24 reso 0.3` | Up to two filters in a row: `low`, `high` or `band` |
| `amp attack 3 decay 200 sustain 1 release 70` | The envelope of the loudness, in milliseconds |
| `env attack 1 decay 300 sustain 0 release 200` | A second envelope, for anything |
| `lfo sine hz speed` | One slow wave per note |
| `drive grit` · `chorus 0.4` · `echo ms 340 feedback 0.4 mix echo` · `level level` | What happens to the whole sound |
| `preset deep 0.45 0.40 …` | Up to eight presets for BROWSER, with a value for each knob |

A value is a sum of products, with no spaces: numbers, knobs, and `env`, `lfo`, `vel` (how hard), `key` (semitones from C4) and `random` (its own for each note), such as `0.2+depth*env*0.5`. Nothing in the text is a program: a text that is wrong is refused with its line and the reason (PLUG-IN says it), every value is kept inside safe limits, and what it can cost is bounded (four oscillators, two filters, eight voices). The **drawing** is made from the text: the wave the oscillators add up to, the echoes, the filter at rest and opened, and the envelope, each in the colour of the knob that moves it. What it cannot do is a new kind of synthesis: that is stage 1.

**Its icon:** a new instrument brings a line in `crates/octachrome-ui/icons.txt` (and in the copy of the twin): its own drawing in three or four strokes ([design.md §2.7](design.md)).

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
| **sampler** | Plays recorded sounds with the keyboard and the steps. Sixteen places like everything else: eight sounds that come with it (pluck, bell, pad, voice, thump, sweep, glass, glitch, all made by the code, so nothing has to be installed; the five that have a pitch are made on a C, so that a note plays that note: pluck and pad on C4, bell and glass on C5, voice on C3, and the bell's partials are the octave, the twelfth, two octaves and the fifth above them, so that it plays chords) and eight for the player's own WAV files from `~/.config/octachrome/samples/` (`OCTACHROME_SAMPLES` overrides it), in the order of their names; any rate, 8–32 bit or float, mono or stereo, up to thirty seconds. The folder is read when the instrument is made and again whenever SAMPLING or PLUG-IN is opened: files that are new or changed are put in the instruments that play (a place whose file is gone becomes empty). A note plays the sound at its own pitch for C4 and shifted by the interval for others; eight voices. Sound: `sample`, `start`, `length`, `tune` (± 24 semitones: it is also the root note, to play in tune a sound recorded on another note). Shape: `attack`, `release`, `loop` (`one shot`, `loop`, `slices 8`, `slices 16`, `hits`), `level`. One shot plays through and fades over the last `release`; loop repeats the window while the note is held and fades when it is let go; slices cut the window into equal parts and a note plays one (C3 is the first, the notes go round after the last) at its own pitch; `hits` cuts where the sound hits instead (found when the sound is loaded: a jump of 9 dB or more in loudness, 60 ms apart at least, up to sixteen; a slice runs from one hit to the next) | The wave of the chosen sound across the screen, the part that plays lit between two marks (`start`, `length`), a mark for the tune, a tick between the slices (or at each hit), a white line for every voice that is playing |
| **granular** | Plays a sound as a cloud of grains (very short, overlapping pieces). The sound is one of the sampler's sixteen places (the eight that come with it and the player's own; what SAMPLING records goes in at once). Up to four held notes: each grain takes its pitch from them in turn (C4 is the sound's own). Sound: `sample`, `position` (where in the sound grains are cut), `size` (32 ms to 512 ms), `density` (regular below the middle, random above, a dead zone in the middle where only the grain a note starts is heard). Shape: `tune` (± 24 semitones), `texture` (the window of a grain: a trapezoid when low, a raised cosine when high), `spread` (between the speakers), `level`. Up to 32 grains at once; the quality of their interpolation falls as they get busy. Built on the granular player of Clouds (MIT) | The wave of the chosen sound, a band over the part where grains can start, a line where they are cut from (`position`) and one under it as long as a grain (`size`), and every grain that sounds as a bar where it reads, as tall as its window is open and higher or lower as it sits between the speakers (`spread`); the pitch as a mark on a short scale |
| **pad** | A polyphonic supersaw: seven band-limited sawtooth oscillators per note (one in the middle, three above and three below, tuned with the offsets measured on the Roland JP-8000 by Adam Szabo, *How to Emulate the Super Saw*, KTH 2010, with his two level curves for the middle and the side saws; `detune` reaches about a third of the measured spread, 19 cents at the middle of the knob and 65 at its end, so that it is wide and still in tune), free-running so they drift, through a resonant low-pass (a state-variable filter in the topology-preserving form) that opens with the note, from two octaves below `cutoff`, and an attack-release envelope. Six notes. Sound: `detune`, `mix`, `cutoff`, `resonance`. Shape: `attack`, `release`, `spread` (the saws from the left to the right), `level`. Written for Octachrome, no other code in it (2026-12-18) | Seven ramps side by side (spacing = detune, height = mix), a dot climbing each one, the filter's curve and the envelope |
| **acid** | A monophonic bass and lead with a resonant filter, accent and slide: a band-limited saw or square through two cascaded state-variable low-passes whose cutoff a decaying envelope sweeps on every note. A note that overlaps the next one slides into it (no new attack, no new sweep); a note with velocity of 85 % or more is an accent (louder, a deeper and shorter sweep, more resonance). Sound: `wave`, `cutoff`, `resonance`, `env mod`. Shape: `decay`, `accent`, `slide`, `level`. It points at the sound of the Roland TB-303 bass line, written for Octachrome with no other code in it (2026-12-18) | The wave, the filter's curve with the cutoff marker that each note sweeps, and the sweep |
| **keys** | A keyboard with two models, eight notes. **organ**: nine sine partials at the pitches of a tonewheel organ's drawbars (16', 5⅓', 8', 4', 2⅔', 2', 1⅗', 1⅓', 1'), mixed by `tone` from a flute registration to a full one, plus a short percussion click (a decaying third harmonic). **tines**: two-operator FM in the manner of the electric pianos of the 1970s and 80s, the modulation fading as the note rings, a high ping at the start and a natural decay. Sound: `model`, `tone`, `perc`, `drive`. Shape: `decay`, `release`, `rotary` (the two sides swell against each other), `level`. It points at the Hammond organ and the Rhodes and DX7 pianos, written for Octachrome with no other code in it (2026-12-18) | The nine drawbars with a dot for the percussion (organ) or the curve of a ringing note (tines), the drive's curve and the rotary's two swells |
| **voice** | A formant voice, four notes: a band-limited sawtooth (two, slightly out of tune, with `choir`) and a little noise (`breath`) through three band-pass filters, the formants of a vowel. `vowel` walks the three formants from *a* through *e*, *i* and *o* to *u* (typical values of an adult male voice, Peterson and Barney 1952), `size` scales them; on a note above the first formant, the formant goes up to the note, as a singer opens the mouth. Sound: `vowel`, `size`, `breath`, `vibrato`. Shape: `attack`, `release`, `choir`, `level`. It sings vowels, not words. Written for Octachrome with no other code in it (2026-12-18) | A mouth (open as F1, wide as F2, trembling with the vibrato, dots of breath) and the spectrum with the three formants |
| **riser** | A one-shot sweep, a note that is not stopped by its note-off: noise (and, with `tone`, two sawtooths at the note you play, so that it is in key) through a band-pass whose centre travels on a log axis from `from` to `to` over `time`, a rise growing as the square of its progress and a fall dying away. `impact` adds a sub that falls in pitch and a burst of noise, at the end of a rise or the start of a fall. Sound: `dir`, `time`, `from`, `to`. Shape: `reso`, `tone`, `impact`, `level`. The path is the one the knobs say when the note starts. It does not follow the clock. Written for Octachrome with no other code in it (2026-12-18) | The path of the sweep with a dot travelling along it and the ring of the impact |
| **poly** | A warm analogue polyphonic synthesiser, six notes: one polyBLEP oscillator per note that goes from a saw to a pulse whose width breathes (`wave`), a square an octave under it (`sub`), a four-pole low-pass (two state-variable filters in a row, half of the keyboard's pitch) that a second envelope opens by up to five octaves, more for a hard note (`env`), and a chorus of one delay line read at two places that move in opposite directions. Sound: `wave`, `sub`, `cutoff`, `env`. Shape: `attack`, `release`, `chorus`, `level`. Written for Octachrome with no other code in it (2026-12-19) | The wave with the chorus as its shadows, the sub under it, the filter at rest and opened, the envelope |
| **wind** | A blown tube, one note at a time, slurred when notes overlap: twelve harmonics between those of an open tube (all, a flute) and of a closed one (the odd ones, a clarinet) (`tube`), brighter when blown harder, plus noise through three resonances of the tube (`breath`) and a puff at the start (`tongue`); the vibrato comes in late. Sound: `tube`, `breath`, `bright`, `vibrato`. Shape: `attack`, `release`, `tongue`, `level`. It models the sound of the tube, not the airflow. Written for Octachrome with no other code in it, from the acoustics of pipes (2026-12-19) | The tube with the air going in, its far end open or closed, the wave inside and the twelve harmonics |
| **bow** | Bowed strings, four notes, up to three players each: the Helmholtz motion as a polyBLEP saw less itself a little later (the harmonics that the place of the bow takes away, `position`), a low-pass and the noise of the hair (`pressure`), and five fixed resonances of the body, scaled from a cello to a violin (`body`). Sound: `position`, `pressure`, `body`, `vibrato`. Shape: `attack`, `release`, `section`, `level`. It plays the motion the string settles into, not the friction, so it is always in tune. Written for Octachrome with no other code in it (2026-12-19) | The string with the corner that travels round it, the bow across it and the answer of the body |
| **macro** | 24 engines in one (virtual analogue, FM, wavetable, chords, voice, strings, percussion), from the Plaits code (MIT, `crates/octachrome-plaits`). Sound: `engine`, `harmonics`, `timbre`, `morph`. Shape: `decay`, `color`, `variant`, `level` | A ring of 24 engines, a polar waveform that beats with the level, and a timbre × morph field |

macro is monophonic and uses gate semantics (the 6-operator FM engines need the held gate). It goes to sleep and gives exact zeros when it is not sounding.

### What could be installed as an instrument (analysis, 2026-12-06)

An analysis asked by the owner, **not a decision**: it does not change the three stages above. It sorts the formats that exist by one test. Whatever is installed has to meet five things: a licence without GPL; running on a Mac **and on a Raspberry Pi 4 or 5** (Linux ARM, no desktop); reducing to the 8 knobs of §1; being drawable on the right screen; and not taking the audio down when it fails. Nothing here has been measured on a Pi: the CPU of the Pi 5 and of the Pi 4 is still unmeasured ([§5](#5-budget-on-the-raspberry-pi-5), [roadmap.md](roadmap.md)). From the target of §5 (under 60 % of one core for eight tracks) each instrument gets roughly 7 % of a core.

| | Category | Examples | Licence | On the Pi 4 / Pi 5 | Verdict |
| :-- | :-- | :-- | :-- | :-- | :-- |
| A | **Sample data** (no executable code) | SoundFont (SF2) with TinySoundFont; SFZ with sfizz; the player's own WAV packs | TinySoundFont MIT; sfizz BSD-2 as listed, its dependencies Apache and BSD; each sound library has its own | TinySoundFont is a single C file. sfizz on ARM: not checked. A big SF2 does not fit a 2 GB Pi 4 nor the 100 ms load of §2 | **Yes, small:** a cap on size and on polyphony. SFZ is doubtful |
| B | **Engines in source, inside the project** | Mutable Instruments (Plaits, Beads, and what is already here: macro, resonator, granular) | In the MI repository the STM32 code is MIT and the AVR code GPL (its README does not say which module is which). The source headers were read module by module on 2026-12-06: see the list under the candidates | The only category known to start on a Pi; its load is unmeasured | **Yes.** The safe base |
| C | **Plugins in a standard format** | CLAP, VST3 | CLAP MIT; the VST3 SDK MIT since 3.8 (2025-10) | For VST3 and CLAP specifically, Linux ARM binaries were not checked (this row was written before Machinista was read). The Pi boots without a desktop, and plugins bring their own window; Machinista avoids that by hosting LV2 with its own screens, **so plug-ins on a Pi do work: see row I** | **Not for VST3 and CLAP as such; LV2 is row I.** Before Machinista this row said "out for the Pi", which was too strong. At most a Mac-only extra, which breaks "everything runs on a Pi", and §6 says Octachrome is not a plug-in host |
| D | **The MPC plugin SDK** ("VST2-ish") | Akai's official SDK, 2026-11-12 (MPC OS 3.10.1) | Reported MIT on inMusic's GitHub; **not checked in the repository**: the original press notes give no licence, language or architecture | Plugins are for the MPC, not for Octachrome | **Out.** A design reference only |
| E | **Embedded runtimes** | WebAssembly, Faust, Pure Data (libpd) | Not checked for Faust and libpd | An interpreter is slow for audio; with a JIT the cost is unmeasured | **Conditional** on a measurement on the Pi. Faust can generate Rust or C++ that is compiled beforehand and enters as B |
| F | **External hardware** | MIDI profiles: a file that maps a synth's CCs to the 8 knobs and names them | The player's own data | `MidiOutBridge` already exists; almost no CPU | **Yes** |
| G | **Out of scope** | Surge XT and Vital (GPL); AIR plugins of the MPC (proprietary) | GPL or proprietary | – | No |
| H | **Instruments turned into sampler sounds** (added after reading Machinista, 2026-12-06) | A SoundFont converted once into a sampler Sound; an external synth or a plug-in recorded by an autosampler; kits of 16 pads imported from audio folders and MPC XPN/XPM | The formats are public; each sound library has its own licence | **Proven on a Pi 4 and 5 by Machinista** (64 voices, 512 MiB of samples held whole in RAM): playing a sampled sound costs little CPU, whatever made it | **Yes, and the main way.** It needs multisample zones in the sampler first. Plan: [roadmap.md](roadmap.md), phase 15 |
| I | **LV2 plug-ins** | Dexed, OB-Xd, RaffoSynth, Calf as ARM64 ports | LV2 is open; Dexed and OB-Xd are GPL-3.0, RaffoSynth MIT, Calf LGPL and GPL; the licence of `lilv`, the host library, **was not checked** | **Machinista hosts them on a Pi 4 and 5**; no CPU figure is published | **Possible: it already runs on a Pi in Machinista.** What is left is a decision of the owner (the GPL plug-ins would be installed by the player and never bundled, and a plug-in has far more than 8 knobs). Plan: [roadmap.md](roadmap.md), phase 15 |

What the analysis leaves in the air, to look at before committing to anything: sfizz on the Pi; the licence of Faust and of libpd; the real repository and licence of the MPC SDK; and the cost of a WebAssembly runtime on the Pi. [architecture.md §13](architecture.md) has Machinista, a groovebox that already does this on a Pi 4 and 5: it does not run most instruments live, it converts them into sampler sounds (rows H and I). Native libraries (stage 2) add no CPU on the Pi but a faulty one takes the audio down; loading them in another process softens that and adds latency against a 2.7 ms buffer.

**Order proposed, pending the owner's decision:** first, data that cannot break the audio (A in small sizes, F) and the MIT engines of B; then a tool that renders each instrument and measures its cost per block on the Mac, calibrated once on a Pi 4 and a Pi 5, so that an instrument declares its cost and one that does not fit is refused (§5); only then a runtime (E), and C last, if ever. Sources: [Akai SDK press](https://www.musicradar.com/music-tech/you-can-now-vibe-code-plugins-for-your-mpc-with-the-help-of-akais-official-sdk), [VST3 under MIT](https://sonicstate.com/amped/2025/10/30/vst-3-now-available-under-mit-license/), [CLAP licence](https://cleveraudio.org/1-feature-overview/_open_licnese/), [TinySoundFont](https://github.com/schellingb/TinySoundFont), [sfizz](https://github.com/sfztools/sfizz), [Mutable Instruments code](https://github.com/jorge-dl/pichenettes-eurorack).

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

### FM-1 firmwares (evaluated 2026-12-23, not built)

The [M-VAVE FM-1](https://github.com/aroum/fm1-custom-fw) is a pocket synthesiser (JieLi AC791N, two cores at about 240 MHz, a 240 x 240 screen, four knobs, 27 keys) with close to two hundred community firmwares. They cannot be flashed on the MK3, which has another chip. They can run in `fm1-emu` (MIT, Rust), and an emulated FM-1 fits the contract of a cartridge: it takes notes, gives audio and draws the right screen. One track, one FM-1.

**Measured** with `fm1-soc` 0.6.1 and its compiler on, a chord of three notes for 12 s, on a server with two virtual cores of a 2.3 GHz Xeon (not a Mac, not a phone). More than 1x is faster than real time:

| Firmware | Alone | Both at once |
| :-- | :-- | :-- |
| S1Vave | 3.20x | 2.38x |
| SLOOP 2.8.5 | 2.46x | 1.68x |

Both booted, sounded and drew their screens. Four and eight at once have not been measured anywhere.

**What it needs**

- A thread of its own for each FM-1, never inside `process` (the contract forbids allocating and waiting there); the audio arrives through a queue.
- 44,117 Hz converted to 48,000 Hz, and the lead of that queue compensated so that the track stays in time with the others.
- A place for the firmware's own buttons: the contract has no way to receive them. Proposed: SHIFT + PLUG-IN makes the pads the FM-1's panel. The four knobs of the FM-1 are knobs 5 to 8, and its screen is drawn at its own size, not scaled.
- The MIDI clock of Octachrome sent to each FM-1; which firmwares follow it has to be tried one by one.
- The name of the firmware and the flash sectors it changed, saved in the project.

Synthesisers fit better than grooveboxes, whose own sequencer competes with ours. First candidate: S1Vave.

**Licence.** The emulator is MIT; nearly all the firmwares are GPL-3.0 and a few are closed. Proposed: ship none, and let the player copy the `.fwsc` files into a folder. The owner decides; it has not been checked with a lawyer.

### Proposed order

1. ~~**macro**~~ (from Plaits): done.
2. ~~**resonator**~~: done (string and bells, from the Plaits modal and string engines).
3. ~~**drums**~~: done (eight sounds chosen by the pitch of the note).
4. ~~**sampler**~~, stages 1 and 2 done (plays the eight that come with it and the player's WAV files; SAMPLING records what Octachrome plays or the audio interface's input, cuts it and saves it into one of the player's eight places). Stage 3, BROWSER, is done for every instrument (presets per instrument, the player's eight; the sampler's preset keeps the sound chosen and its cut).

## 5. Budget on the Raspberry Pi 5

It has to be measured on the real Pi, but the target is: 8 tracks sounding at once, 128-sample buffers (2.7 ms), and under 60 % of one core for all the audio. Each instrument declares how many voices it uses and Octachrome warns if a combination does not fit. The CPU on the Pi 5 has not been measured yet.

## 6. What Octachrome is not going to be

- A DAW or a VST plug-in host by default: instruments are few parameters and a drawing, not enormous panels. Hosting LV2 plug-ins on pages of eight, as Machinista does, is possible and is the owner's decision ([roadmap.md](roadmap.md), phase 15, D2 and D3).
- A box of thousands of parameters: if something needs more than 8 knobs, it is two instruments.

## 7. Eight and eight

Everything in Octachrome is built on eight, and the MK3 has sixteen pads. So the library is **16 instruments that ship** (the first eight are the standard tracks; **pad**, **acid**, **keys**, **voice**, **riser**, **poly**, **wind** and **bow** came on 2026-12-18 and 19 and fill the sixteen pads of PLUG-IN; the ones you install will have a bank of sixteen of their own, PAGE ▶ in PLUG-IN, built on 2026-12-19), and the projects are **9 factory projects plus 7 of your own** (the ninth, **daybreak**, was added on 2026-12-19 and takes the first place of the bottom row: it is made only with the new instruments, see [§9](#9-the-nine-pieces-that-come-with-it)). On the pads: the instruments are the sixteen; the projects that ship are pads 1–9 (the top two rows and the first of the third) and the places after are yours. Decided by the owner on 2026-11-13.

| | Factory (pads 1–8) | Yours (pads 9–16) |
| :-- | :-- | :-- |
| **Instruments** (PLUG-IN) | 16 that always ship and cannot be removed: the eight of the standard tracks on pads 1–8 and eight more on pads 9–16 | a second bank of 16 places (PAGE ▶) for the ones you install as text files (§3); three examples come in it |
| **Projects** (FILE) | 10 music projects that always ship (done: eight songs in eight styles: house, techno, garage, dnb, trance, amapiano, ambient, lo-fi, and two made only with the new instruments: daybreak and horizon; [§9](#9-the-ten-pieces-that-come-with-it)) | 6 places for the player's own projects (done) |

The factory eight, confirmed by the owner on 2026-11-14 (all exist since 2026-11-16). **They are ordered from the most guttural to the most refined, drums first, the leads next to last and the MIDI out last (decided by the owner on 2026-11-15)**; that order is the order of the pads of PLUG-IN and of the standard tracks: A drums, B KickSyn, C FmBass, D resonator, E sampler, F granular, G macro, H MIDI out. The MIDI out is last because it makes no sound of its own, and because the MK3 will eventually also take input: MIDI out and sound in. The order of work is drums and resonator (done), sampler (stage 1 done), granular.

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

## 9. The ten pieces that come with it

The factory projects (FILE, the top two rows and the first two places of the third) are **ten whole songs**, eight in eight styles of electronic music and two made only with the new instruments, each of about two minutes, made as the style is made (its tempo, groove, form and sounds), so that the first thing anyone hears is what the machine can do. The eight styles were made again on 2026-12-19: each keeps its style, its groove and its first four tracks, has two or three of the newest instruments, a moment of its own, other chords in the last part and a new balance (the kick used to cover the rest; every track was rendered alone and measured). They use the factory instruments with their presets ([§8](#8-presets-that-come-with-the-instruments)), the sampler, the track effects, the LFO, the Brain, players and step components, and each is a different tempo, feel and mix of tracks. Their levels are brought to about the same loudness (a test measures it). **Like the presets they were made by measurement and are a first set**: keep the ones that move you and replace the rest.

| # | Piece | Tempo | What it shows |
| :-- | :-- | :-- | :-- |
| 1 | **house** | 122 | **A whole song** (72 bars, about 2:22) of deep Chicago house in A minor that plays by itself from PLAY: intro, groove, main, break, a build in two parts, the choir, the drop, the drop again, the drop over other chords, the outro. The kick on every beat with nothing else on it; a bass that lives between the kicks (short ghost notes, the fifth and the octave as accents); **an electric piano** (**keys**, the tines) that plays the sounding chord as stabs on the off-beats, with another rhythm in every second bar, and long in the break; a soft pad (the sampler's bell); a plucked hook (the resonator); a dark cloud (the granular). Am7, Dm7, Fmaj7, Em7. **Its moment:** everything stops and a **choir** (**voice** playing the chord) climbs from far away, Dm7, Em7, Fmaj7, G7, while the mouths open from *u* to *a*; the last beat is empty, the drop lands on Am7 and the choir goes on singing in the holes of the stabs. **Its colour:** a slow phaser on the electric piano, with its echo from the shared delay |
| 2 | **techno** | 124 | **A whole melodic techno song** (76 bars, about 2:27) in D minor. A kick on every beat tuned to the fifth of the key; a rolling bass on the three sixteenths between the kicks; a sixteenth arpeggio (the macro's `va filter`) accented every three, whose filter opens in the build step by step; a hook on a plucked string (the resonator's harp) in the breakdown and the drop; a pad of the sounding chord. Dm, Bb, F, C, and in the second drop Bb, C, Dm, F. No two bars of the groove in a row are the same. **Its moment:** one **acid** line is there from the first bar, nearly shut, and opens a little more each time it comes back; before the drop everything stops and it is alone, hammered four notes a beat for four bars while its filter and its resonance open and the **riser** climbs, until it screams. **Its colour:** drive on the acid, so that the scream is a dirty one |
| 3 | **garage** | 132, heavy swing | **A UK garage (2-step) song** (68 bars, about 2:05) in F minor. The kick leaves two and four, a snare with a clap takes them, the hats drag; a bass that bounces between the root and its octave; an organ (**keys**) in short stabs of the sounding chord; plucks on the off-beats and a breath from the granular. Fm7, Bbm7, Cm7, and at the end Dbmaj7, Eb7, Fm7, Cm7. **Its moment:** a **voice** cut in pieces answers the bass in the places it leaves free, each piece with its own vowel, a stutter here and there; in the break you hear the phrase those pieces are cut from, sung whole, while the organ beats low under it. **Its colour:** crush on the cut voice, as if it came from an old sampler |
| 4 | **dnb** | 174 | **A liquid drum & bass song** (80 bars, about 1:50) in E minor: a two-step break (the kick on one and the "and" of three, the snare on two and four with ghost notes) that changes in every bar of eight; a reese (the bass's growl with an LFO on its index); wide chords (**pad**) with a chorus; a melody on the resonator's harp in an echo; voices from the sampler; shimmer from the granular. Em7, Cmaj7, Gmaj7, D7. **Its moment:** a theme for strings (**bow**) comes in over the intro and answers itself when the break rolls in; then everything stops, the strings are alone and build each chord one bow at a time, and the drop falls. **Its colour:** drive on the reese, which growls |
| 5 | **trance** | 138 | **An uplifting trance song** (80 bars, about 2:20) in A minor on Am, F, C, G: the bass gallops in with a sixteenth arpeggio (the resonator's nylon), the chords are held, a long breakdown where the lead is heard slowly and then whole, a build, the drop. **Its moment:** the real supersaw: one **pad** plays the chords cut in sixteenths (the trance gate) with the filter open, ducking on every beat, and a second **pad** sings the melody, which climbs in its answer; the build goes up through Dm, Em, F and G with the **riser** and leaves two beats of nothing; and the last drop is a tone higher, in B minor. **Its colour:** a phaser on the arpeggio, one sweep in about twelve seconds |
| 6 | **amapiano** | 113, light swing | **An amapiano song** (68 bars, about 2:25) in F minor. Its voice is the log drum: **the KickSyn tuned to C2 (65.4 Hz, so that a note plays that note) with a long decay and little punch**, following the chord with a syncopated line, busier in the drop with a roll. The kit's own soft kick on every beat, shakers that leave holes for rims and toms, a clap on two and four; a jazzy electric piano (**keys**) comping across the bar; a marimba (the resonator's nylon, short); a deep sub, a sung "ah", a cloud. Fm7, Bbm7, Fm7, Cm7, and in the break and the last drop Dbmaj7, Eb7, Fm7, Cm7. **Its moment:** a **flute** (**wind**) that calls in the holes of the log drum and, in the drop, takes off: two solos of four bars, the second one higher. **Its colour:** drive on the log drum, whose harmonics are heard on a small speaker too |
| 7 | **ambient** | 70 | **A slow piece** (40 bars, about 2:15) in F Lydian (the major key with a raised fourth), each chord two bars (F, G, Dm, C): a cloud from the granular whose position drifts (an LFO) and a few notes of a harp (the resonator) in an echo; strings (**bow**, a section) that hold the chord while the bow wanders; a **wind** that begins with a few words and ends with a whole phrase; a sub; in the middle a heartbeat (a soft kick) and a few ticks of the kit. Nothing hits hard: no snare, clap or crash. **Its moment:** it all goes away but the cloud and, from nothing, a **choir** (**voice** playing the chord, two seconds to come up, the mouths opening and closing over four bars) that ends under everything. **Its colour:** a phaser on the cloud, one sweep in almost twenty seconds, with the shared reverb as its room |
| 8 | **lo-fi** | 80, heavy swing | **A lo-fi hip hop song** (40 bars, about 2:00) in D minor: a dusty kit (a soft kick that lands late, a dull snare tuned to D with ghost notes, dragging hats, a stumble at the end of every fourth bar); an electric piano (**keys**) that comes in a little after the beat (a delay on its steps), as a hand plays; a warm sub; a guitar-like phrase on the resonator's nylon; a sung "ah"; crackle from the granular's glitch. Dm7, Am7, Gm7, Am7, and in the break Bbmaj7, Am7, Gm7, C7. **Its moment:** a **clarinet** (**wind**, the closed tube) late at night, behind the beat: it begins over the second verse, the beat stops and it goes on alone with the piano, and the beat comes back under it. **Its colour:** crush on the kit, which comes off a cassette |
| 9 | **daybreak** | 126 | **A melodic song made only with the new instruments** (76 bars, about 2:25), written so that hardly a bar is the same as another (75 different ones of 76, F-F24) and every note is in key: A minor, and the last chorus a tone higher, in B minor. It opens with the **pad** breathing (an LFO on its cutoff over four bars, another that ducks it on every beat), a motif of tines (**keys**) that takes four turns to come round, and a **voice** far away. A sub (an **acid** with its filter closed) runs between the kicks, a second **acid** plays a line where each note has its own cutoff (locks), and a second **pad** is an arpeggio of the sounding chord over two octaves. The voice sings the melody with a vowel on each note; in the breakdown it becomes a choir that stacks a voice on each beat while the mouth opens from *u* to *a*. The **riser** climbs on the fifth of the key under a roll that doubles and doubles again, and leaves the last beat empty. In the last chorus the organ (a lock on `model`) sings with the voice. The chords are degrees of the scale (the Brain in scale mode), never a chord of a fixed kind over another. The kit is the only thing in it that is not new |
| 10 | **horizon** | 95 | **Film music for the new instruments** (56 bars, about 2:20, fourteen sections that are never the same), slow and always growing. A cello (**bow**) is alone for four bars; strings (a **poly**) come up under it; a flute (**wind**) sings the theme over a deep bass (a second **poly**) and an arpeggio of glass (a third); the cello and the flute answer each other while a section of short bows (a second **bow**) starts an ostinato in 3 + 3 + 2 and toms are heard far away. Then the climb: the strings pulse and open into brass (the same sound, its cutoff locked higher on every beat), the **riser** goes up on the fifth of the key, and the last beat is empty. The first peak is half time, with the theme in both voices. After it there is almost nothing, a low flute and the glass, and the second climb is already in another key: the C major chord that closes D minor is the one that opens F minor. The finale has everything, and over the last turn of the theme the bow plays a line that comes down while the flute goes up. It ends in F major with the cello that began it. Every chord is the Brain's own and every note is in key (F-F25) |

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

Four of the sixteen come from Mutable Instruments code (drums, resonator and macro from Plaits; granular from Clouds) and the other twelve are written for Octachrome (KickSyn, FmBass, sampler, midi out, and pad, acid, keys, voice, riser, poly, wind and bow, described in §4). Plaits is by Émilie Gillet (Mutable Instruments). The name "Mutable Instruments" is a registered trademark: it appears only in credits, never as the name of an instrument. The manual says all of this in plain words under "What each one is for, and where it comes from" ([the manual](../guide/manual.tpl.html) is generated into the site).

