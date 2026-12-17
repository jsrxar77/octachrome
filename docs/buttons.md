# Octachrome — What Each Button Does

Part of the [UX/UI Treatise](design.md). The rules that rule here: each button means one idea, similar to its OP-XY equivalent and to what its silkscreen says; Shift gives the secondary function, never a different idea (rule 12). Above each screen you see what the buttons above it do, and below it what the knobs do (rule 11).

The buttons and the sequencer always do the same and do not grow much further. What grows is the instruments ([instruments.md](instruments.md)).

For each MK3 button: its function in the Maschine software (per the [NI manual](https://docs.native-instruments.com/online-guides/maschine-mk3-manual/en/quick-reference)), its equivalent idea on the OP-XY (per the [TE guide](https://teenage.engineering/guides/chrome/layout)), and what it does in Octachrome. **Status:** ✓ done: everything the row describes is built, its secondary (Shift) function included; ◐ partial: part of it is built and the row says what is missing; ○ to do: nothing of it is built (see [roadmap.md](roadmap.md)). The status says what the code does, checked against `crates/octachrome/src/controller.rs`. Whether a function has been tried on a real MK3 is not part of it: that is in [roadmap.md](roadmap.md), *Hardware status*.

## 1. Main modes (the equivalents of the OP-XY's instrument, auxiliary, arrange and mix)

The left screen always shows time and the right screen always shows sound. A main mode changes which modules the screen buttons 1–8 offer, like M1–M4 on the OP-XY.

| MK3 button | In Maschine | On the OP-XY | In Octachrome | Status |
| :-- | :-- | :-- | :-- | :-- |
| CHANNEL | Channel properties | instrument | **Instrument**: the default mode, for composing. Sequencer on the left, the track's cartridge on the right. CHANNEL goes back here from settings | ✓ |
| PLUG-IN | Channel plug-ins | instrument (engine) | **Instruments**: a main mode that takes both screens. The 16 pads are the 16 places (the top two rows are the factory instruments from the most guttural to the most refined, the bottom two are for installed ones); a tap puts that instrument on the selected track and goes back to composing. The MIDI out (the last of the eight, and on track H) moves from the track that has it. PLUG-IN again leaves ([instruments.md §7](instruments.md)) | ✓ |
| MACRO | Macros | auxiliary | **Auxiliary**: Brain, effect sends and inputs/outputs | ○ |
| ARRANGER | Ideas and song | arrange | **Song** (2026-11-17): both screens, the pads are the steps of a chain of scenes; a tap chooses a step (while the song plays it jumps there at the next bar, SHIFT + tap at once), holding a pad and tapping another, or knob 4, moves the step, knob 5 is its scene (a free step is put in), knob 6 its bars, knob 7 follows the song or not; SHIFT + a tap (stopped) puts a step in front of it, ERASE + a tap takes it out. The song goes round at its end; its scene's mutes are the ones shown while it plays. Again goes back | ✓ |
| MIXER | Mix | mix | **Mixer** (2026-11-17): a main mode that takes both screens (see [design.md §4](design.md)). Left, four channels (buttons 1 and 2 choose A to D or E to H) whose levels are the knobs 1 to 4 and, with SHIFT, their pans; right, the compressor of the master (threshold, ratio, attack, release on the page `comp`, make-up and mix on the page `output`, buttons 5 and 6) and its EQ (page `eq`, button 7: low shelf, mid, mid frequency, high shelf; 2026-11-17). Pressing MIXER again goes back. Buttons 3 and 4 are the sends (`delay`, `reverb`) and button 8 the page of their effects, and again the page `taps` where each is taken from, before or after the fader (2026-11-17); `output` also has the side-chain of the compressor (a track whose sound brings the mix down) | ✓ |
| BROWSER | Browser | (presets) | A main mode (both screens): the sixteen pads are the sixteen presets of the selected track's instrument. A tap loads one (the knobs take its values, and a note plays); SHIFT + tap on the bottom two rows saves the instrument's knobs into that place. Per instrument: the top two rows are the eight presets that come with it ([instruments.md §8](instruments.md); a tap loads one, SHIFT does not write over them), the bottom two rows are the player's. The places are named (the day when saved, or the name the player wrote in the text file next to the preset), SELECT held and a tap renames one of the player's on the unit (2026-11-17), and ERASE + a tap, twice, erases one of the player's (2026-11-16) | ✓ |
| SAMPLING | Sample editor | sample | A main mode (both screens). REC records the source (`resample`, what Octachrome plays, or `input`, the audio interface) and REC again stops, up to ten seconds; knobs 5–8 are `source`, `start`, `end` and `fade`; the top two rows of pads save the kept part into one of the sampler's eight places of its own, the bottom two listen to it. **SHIFT + REC** arms it: it waits for a sound louder than −36 dB and starts ten milliseconds before it (REC again cancels). On entering, the samples folder is read again and the new WAV files are put in the instruments (2026-11-16). Pressing SAMPLING again goes back. **TAP** turns the count-in on (its LED lights): REC then counts three beats of the project's tempo, with a click on each and the number on the right screen, before it records (REC again cancels). Moving knobs 6 and 7 while a part plays moves what is heard (2026-11-16). The sampler can cut a recording into slices at its hits (`hits`, 2026-11-17). Recordings are mono, up to ten seconds | ✓ |
| FILE · Shift: save | Files | projects | **Projects**: a main mode that takes both screens. The 16 pads are the 16 projects (the top two rows are the factory eight, the bottom two are yours); a tap opens one and goes back to composing (a tap on an empty place of yours opens a new empty project), SHIFT + a tap on one of yours saves into it (named by the day and the tempo, e.g. `16 nov 122`, unless it has a name already), ERASE + a tap marks one of yours in red and a second tap erases it (2026-11-16). FILE again leaves. Inside, only the pads, the transport and the pad-mode buttons work | ✓ |
| SETTINGS | Preferences | com | **Settings**: a main mode that takes both screens (see [design.md §4](design.md)). Four pages (2026-11-16), the screen buttons 1 to 4: `theme`, `audio` (the output, the input and the audio block), `midi` (the output port, the input, a test note, silence all, the MIDI clock out on or off, and what an input plays) and `light` (the steps of the backlight and of the pad LEDs); the 4D chooses on them. Pressing SETTINGS again, CHANNEL, STEP, CHORDS or PERFORM goes back to composing. Inside, the pads, knobs and groups do nothing; PLAY, STOP and RESTART still work | ✓ |
| AUTO · Shift: lock | Record modulation | record + encoder | Hold AUTO and turn a knob to record automation on the track; with Shift it stays fixed | ○ |
| PAGE ◀ ▶ | Parameter page | M1–M4 | Previous and next page of the current mode (the same as the screen buttons) | ○ |

## 2. Screen buttons 1–8 (above the screens)

They are the modules of the current mode, like M1–M4 on the OP-XY. Their name is shown in the button strip along the top of each screen, only for the buttons that do something (rule 11, [design.md §4](design.md)). Their LED follows the same table: dark if the button does nothing, dim if it does something, full if its page is open. The same rule holds for every button ([design.md §2.6](design.md)): dark, a very faint white, or a strong white when pressed or in focus. In Instrument mode:

| Button | Module | On the OP-XY | Status |
| :-- | :-- | :-- | :-- |
| 1 | step: step grid and polymeter | seq | ✓ (back to the step view; named in the strip) |
| 2 | components: step inspector | step components | Opens the components of the last step touched on the selected track (a tap, a hold or SHIFT + the 4D on it; step 1 when none was; each track keeps its own, 2026-12-17) | ✓ |
| 3 | players: arpeggio and chords over the track | players | ✓ (knobs 1–4: `play` off, chord, up, down, up-down, random; `chord` major, minor, 7th, m7, sus2, sus4, power; `rate` (notes per step of an arpeggio) or `strum` (a chord); `octaves` 1–3. Choosing `chord` starts all together, choosing an arpeggio starts at four notes a step. Not on a drum kit; the same button again goes back to the steps) |
| 4 | bar: length, division and shift of the track | bar | ✓ (knobs 1–4: `length`, `division`, `shift` (turns the steps round the bar) and `rec rounds` (nearest, down, up: which step REC writes to). The same button again goes back. The step view's own knobs 1–2 stay as they were) |
| 5 | sound: page 1 of the cartridge (the one a track opens on, with what matters most) | M1 | ✓ |
| 6 | shape: page 2 of the cartridge (envelopes) | M2 | ✓ |
| 7 | fx: the track's effect | M3 | ✓ (knob 5 `type`: off, delay, reverb, chorus, filter, drive; knobs 6–8 are that effect's three knobs. One effect per track; it is saved with the project) |
| 8 | mod: the track's LFO | M4 | ✓ (knobs 5–8: `shape` sine, triangle, square, saw, random; `rate` 0.05–20 Hz; `depth`; `moves` nothing, the track's volume, or one of the instrument's eight knobs. One LFO per track; saved with the project) |

## 3. Pads and their modes

| MK3 button | In Maschine | On the OP-XY | In Octachrome | Status |
| :-- | :-- | :-- | :-- | :-- |
| STEP | Step sequencer | seq (steps) | Pads = the 16 steps of the track. Holding a pad opens its components | ✓ |
| KEYBOARD | Chromatic pads | keyboard | Pads = a chromatic keyboard from C3 that plays the track's instrument while a pad is held. 4D encoder ◀ ▶ (or knob 1) = octave (the − and + of the OP-XY). On a drum kit it is PAD MODE (the eight sounds, no octave; 2026-11-16). Pressing KEYBOARD again goes back to STEP. With REC armed and the sequencer running, what is played is written into the track | ✓ |
| CHORDS | Chord mode | players (chords) / brain | **Brain**: chord progression. Pads = degrees; holding one = live chord, and the chord **sounds on the selected track's instrument** for as long as the pad is held (a drum kit has no chords). Pressing CHORDS again goes back to STEP | ✓ |
| PAD MODE | Pads as sounds | (tracks) | The pads play the track's instrument by hand. On a drum kit pads 1–8 are the eight sounds and pads 9–16 are free; on any other instrument the pads climb the Brain's scale from its key. Pressing PAD MODE again goes back to STEP. With REC armed and the sequencer running, what is played is written into the track (a drum kit: into the lane of the sound) | ✓ |
| PERFORM · Shift: choose | Perform FX on the Smart Strip | punch-in fx | **Punch-in FX**: each pad an effect, pressure is the intensity. With the 4D encoder: the focus visits the sixteen effects, push engages one and keeps it, turning is its intensity, push again lets it go. Pressing PERFORM again goes back to STEP | ◐ (SHIFT + PERFORM, choose, is missing) |
| NOTE REPEAT · Shift: arp | Repeat and arpeggiator | players (arp) | Repeat the held note; with Shift, arpeggiator | ○ (today it opens Punch) |
| FIXED VEL | Fixed velocity | — | Toggles a fixed velocity (100): the pads in PAD MODE, KEYBOARD and CHORDS play at it and REC writes it, whatever the strike | ✓ |

## 4. Editing

| MK3 button | In Maschine | On the OP-XY | In Octachrome | Status |
| :-- | :-- | :-- | :-- | :-- |
| Groups A–H | Groups | tracks 1–8 | Choose a track. Shift + group connects or disconnects it from the Brain | ✓ |
| SELECT | Select without triggering | — | Held in FILE or BROWSER, a tap on one of your own places (that has something in it) **names it** (2026-11-17): the NAME view opens on both screens. 4D encoder turns the letter under the cursor (SHIFT: ten at a time), the arrows ◀ ▶ and the pads of the top three rows move the cursor, the last four pads are `clear`, `delete`, `insert` and `save`; push saves the name next to the file; FILE or BROWSER cancels. The same in SAMPLING, with a pad, names a recording (2026-11-17). While composing, held, it chooses without sounding (2026-12-17): a step pad chooses that step (it is not toggled, and EVENTS opens it), a PAD MODE or KEYBOARD pad plays and writes nothing (on a drum kit it chooses that sound), a group selects its track | ✓ |
| MUTE | Mute | shift + track | Hold MUTE + group to mute the track | ✓ |
| SOLO | Solo | — | Hold SOLO + group: only that track sounds, the others are silent and show as muted (their own mutes are not touched); SOLO + the same group lets them all sound again, + another moves the solo there. SOLO is strong while a track is soloed. It is part of the playing, not of the project: it is not saved and opening a project ends it (2026-12-17) | ✓ |
| PATTERN | Patterns | per-track patterns | **Patterns** (2026-11-17): both screens, the pads are the 16 patterns of the selected track (steps, length, division and kit; the sound stays the track's). A tap shows that pattern and plays it from the start of the track's next loop; SHIFT + a tap plays it at once; a pad held and another tapped copies; ERASE + a tap empties. Again goes back | ✓ |
| SCENE | Scenes | scenes (arrange) | **Scenes** (2026-11-17): both screens, the pads are the 16 scenes of the project; a scene is the pattern each track shows, which tracks are muted and the harmony (key, scale and chords of the Brain). A tap brings it back (each track goes to its pattern from its next loop, the mutes and the harmony at once); SHIFT + a tap stores what is now; ERASE + a tap empties. Again goes back | ✓ |
| EVENTS | Edit events | step components | Opens the components of the last step touched on the selected track, like button 2; pressed again, it closes them. Strong while they are open (2026-12-17) | ✓ |
| VARIATION | Humanise and random | component random | Adds random variation to the track (velocity, chance) | ○ |
| DUPLICATE | Duplicate | copy | Hold + source + destination: copies a step, pattern or track | ○ |
| ERASE · Shift: replace | Erase | — | Hold ERASE + pad to erase the step; + group to empty that track (every step of the pattern it shows; its instrument, length and sound stay, and the selected track does not change; 2026-12-17). In FILE and BROWSER, ERASE + a pad of the player's erases that project or preset, on the second touch (the first marks it in red) | ◐ (pad and group yes; SHIFT + ERASE, replace, is missing: phase 11) |
| LOCK · Shift: ext | Parameter snapshot | — | Save and recall the state of all the knobs | ○ |

## 5. Transport and tempo

| MK3 button | In Maschine | On the OP-XY | In Octachrome | Status |
| :-- | :-- | :-- | :-- | :-- |
| PLAY | Play | play | Play / pause (2026-12-17): PLAY starts, PLAY while playing pauses where it is (the notes are let go), and PLAY again carries on from there; after STOP, or with nothing played yet, it starts from step 1. MIDI clock out sends continue after a pause and start from the top | ✓ |
| STOP | Stop | stop (twice: silence) | Stop and go back to step 1 (also from a pause): the notes are let go and the tails of the effects ring on. Pressed again, stopped there, it silences everything at once (2026-12-17): every voice of every instrument, the effect of each track, the delay and the reverb of the sends and PERFORM's echo; the MIDI out lets go of the notes it holds | ✓ |
| REC · Shift: count-in | Record | record | Arms the recording: while the sequencer runs, what you play in PAD MODE or KEYBOARD is written into the track at the nearest step (a drum kit: into the lane of the sound). **SHIFT + REC**, stopped or paused, counts three beats of the project's tempo, with a click on each and the number on the left screen, then arms and plays; REC, PLAY, STOP or RESTART during the count cancel it; while playing it arms at once (2026-12-17). Missing: recording chords (CHORDS) and knob movements (AUTO) | ◐ |
| RESTART · Shift: loop | From the start | play (2nd time) | Go back to step 1 and keep playing. **SHIFT + RESTART** repeats the step of the song that plays, and again lets the song go on (the tag after the tempo says `rep`, RESTART is strong); RESTART, STOP or turning the song off end it. With no song there is nothing to do: every track already goes round (2026-12-17) | ✓ |
| TAP · Shift: metro | Tap tempo | tempo / metronome | In SAMPLING it turns the count-in on and off. Tap tempo: the average gap of the last taps (the first tap after a pause of two seconds only starts counting). **SHIFT + TAP** turns the metronome on and off: a click on every beat while the sequencer runs, higher on the first of each bar | ✓ |
| FOLLOW · Shift: grid | Follow playback | bar | Recording quantisation | ○ |
| TEMPO + 4D encoder | Tempo | tempo | While TEMPO is held, the 4D encoder turns the tempo (Shift = fine) and the left screen shows it big. Without a button held the encoder does not turn the tempo any more: it moves the focus ([design.md §4](design.md)) | ✓ |
| SWING + 4D encoder | Swing | tempo (swing) | While SWING is held, the 4D encoder turns the global swing and the left screen shows it big | ✓ |
| VOLUME + 4D encoder | Volume | volume | While VOLUME is held, the 4D encoder turns the master volume (the number at the top right of the mix) | ✓ |
| VOLUME + knobs 1–8 · SHIFT | A track's volume and pan | mixer | **The mix** (2026-11-16): while VOLUME is held both screens show it (eight faders and pans on the left, the four tracks of each knob under each screen); knob 1 to 8 is the level of track A to H, and with SHIFT held its pan. A turn of one detent moves four of 127. Saved with the project | ✓ |
| SHIFT | Secondary functions | shift | Secondary functions (rule 12) | ✓ |

## 6. Other controls

| Control | In Octachrome | Status |
| :-- | :-- | :-- |
| Knobs 1–4 | What the left footer shows (sequencer or the open module) | ✓ |
| Knobs 5–8 | What the right footer shows (cartridge) | ✓ |
| Touching a knob | Large overlay with its parameter | ✓ |
| 4D encoder: turn | **Moves the focus** along the things to choose in the view that is open (FILE, PLUG-IN, BROWSER, SAMPLING, and composing: screen buttons, tracks, pads of the grid and the values under the screens); with a value grabbed it turns the value. In settings: the items of the page (on the theme page there are none: ◀ ▶ change the theme). In the inspector: the component cursor. It never turns the tempo by itself: only while TEMPO is held (2026-11-15) | ✓ |
| 4D encoder: ◀ ▶ ▲ ▼ | Move the focus across the screens, to the nearest item that way (the right screen is to the right of the left one). In settings, on the theme page ◀ ▶: previous and next theme; on the other pages they move the focus; with KEYBOARD, ◀ ▶: the octave | ✓ |
| 4D encoder: push | Does what tapping the focused item does (SHIFT + push, what SHIFT + tap does); on a value, grabs it (turn changes it, push lets go); on a sound of a drum kit, chooses it; on an effect of PERFORM, engages it and keeps it (turn is its intensity, push lets it go); in the step inspector it closes it | ✓ |
| Smart Strip | Per PITCH, MOD or PERFORM: pitch bend, modulation or punch-in intensity. Today: master filter | ◐ |
| PITCH / MOD / NOTES | Smart Strip mode | ○ |
