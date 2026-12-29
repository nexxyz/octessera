# Shape Menu Tree

Part of the authoritative menu/control spec; see [`../menu-tree-spec.md`](../menu-tree-spec.md) for
the index and notation. Shape is the sound side: eight instrument slots, four FX buses, and the
global FX on the main mix.

## Tree

```
Shape
├── <overview label> (group)                     ← one per slot, e.g. `I1: Synth direct`, `I2: FM B1`, `I3: Plucked direct`, `I4: Drum direct`, `I5: Sampler B1`, `I6: MIDI Inst. ch1`, `I7: MIDI Drum ch10`, `I8: None`
│   ├── Type: [none | synth | sampler | midi | fm | pluck | drum | midi_drum]       ← fm shows as FM, pluck as Plucked, drum as Drum, midi as MIDI Inst., midi_drum as MIDI Drum
│   ├── Note Mode: [oneshot | hold]              ← default oneshot; hidden for none, Drum and MIDI Drum (both are always one-shot)
│   ├── Note Off: [cut | ignore]                 ← default ignore; One-Shot instruments only, hidden in hold and for none
│   ├── Gate Mode: [ms | note]                   ← default ms; One-Shot Synth, FM, Plucked and MIDI Inst. only
│   ├── Gate: [Off, 10..2000] ms (time steps)    ← Gate Mode ms; default 150; Off is 0, one step below 10 ms, not on MIDI Inst.
│   ├── Gate Note: [1/32T..1/1]                  ← Gate Mode note instead of Gate; default 1/16
│   ├── Synth (group)                            ← type synth
│   │   ├── Preset (group)                       ← Init | Round Bass | Acid Bass | Saw Lead | Soft Pad | Bright Pluck | Brass Stab | Organ | Hollow PWM | Chip Blip | Zap
│   │   ├── Osc 1 (group)                        ← Wave, Octave, Level, Detune, Pulse Width (Wave pulse only)
│   │   ├── Osc 2 (group)                        ← same menu rows
│   │   ├── Filter (group)                       ← Type [lowpass | highpass | bandpass | notch], Cutoff, Res, Env Amount, Key Tracking
│   │   ├── Level (group)                        ← Gain, Vel Sens, Vel Scale, Vel Curve
│   │   ├── Amp Env (group)                      ← Attack, Decay, Sustain, Release
│   │   ├── Filter Env (group)                   ← Attack, Decay, Sustain, Release
│   │   └── Load Defaults (action)               ← confirm, then Synth's settings back to their defaults; every type group ends with it
│   ├── FM (group)                               ← type fm
│   │   ├── Preset (group)                       ← Init | Soft Keys | Tine EP | Thump Bass | Swell Bass | Reed Lead | Warm Pad | Mallet | Bell | Glass | Clang
│   │   ├── Tone (group)                         ← Ratio, Fine, Index, Vel to Index, Mod Shape, Mod Mix
│   │   ├── Index Env (group)                    ← Attack, Decay, Sustain, Release
│   │   ├── Filter (group)                       ← Type, Cutoff, Res, Env Amount, Key Tracking
│   │   ├── Level (group)                        ← Gain, Vel Sens, Vel Scale, Vel Curve
│   │   ├── Amp Env (group)
│   │   ├── Filter Env (group)
│   │   └── Load Defaults (action)
│   ├── Plucked (group)                          ← type pluck
│   │   ├── Preset (group)                       ← Init | Nylon | Steel | Muted | Harp | Koto | Kalimba | Pizz | Pluck Bass | Sitar Buzz | Droplet
│   │   ├── String (group)                       ← Decay, Brightness, Pick Pos, Pick Depth, Stiffness, Body Amt, Body Freq
│   │   ├── Filter (group)                       ← Type, Cutoff, Res, Env Amount, Key Tracking
│   │   ├── Level (group)                        ← Gain, Vel Sens, Vel Scale, Vel Curve
│   │   ├── Amp Env (group)
│   │   ├── Filter Env (group)
│   │   └── Load Defaults (action)
│   ├── Drum (group)                             ← type drum
│   │   ├── Kit (group)                          ← Default | Tight | Heavy | Boom | Lo-Fi | Electro | Brush | Hand Perc | Minimal | Toy Box
│   │   ├── Voice: [V1: Kick .. V8: Rim]         ← names follow each voice's current Sound
│   │   ├── Edit (group)                         ← Sound, Tune, Decay, Tone, Attack, Sweep Pitch, Sweep Time, Noise, Level of the selected voice
│   │   ├── Pad Tune: [-24..24] st              ← stamp value
│   │   ├── Pad Fine: [-100..100] cents         ← stamp value
│   │   ├── Pad Level: [Base | High | Medium | Low]      ← stamp value; only while Vel Levels is on
│   │   ├── Assign (action)                      ← stamps voice + Pad values onto grid tiles
│   │   ├── Preview (action)                     ← selected voice at its own Tune, no pad offset
│   │   ├── Follow Transp.: [on | off]           ← default off
│   │   ├── Follow Pitch: [on | off]             ← default off
│   │   ├── Filter (group)                       ← Type, Cutoff, Res, Env Amount, Key Tracking
│   │   ├── Level (group)
│   │   │   ├── Gain: [0..100] %                 ← kit-wide; default 80
│   │   │   ├── Vel Sens: [0..100]
│   │   │   ├── Base Vel: [1..127]               ← used by Base-level tiles; default 96; 127 plays the trigger velocity as it comes
│   │   │   ├── Vel Levels (group)               ← Enabled: [on | off] (default on; off: every tile plays at Base Vel, stamped levels kept), then High 120, Medium 85, Low 45: [1..127] only while on
│   │   │   ├── Vel Scale: [0..200] step 5 %     ← default 100; every type has it (`instruments.N.velocityScalePct`)
│   │   │   └── Vel Curve: [linear | soft | hard] ← default linear, just before Vel Scale (`instruments.N.velocityCurve`)
│   │   ├── Filter Env (group)                   ← Attack, Decay, Sustain, Release; default A 5 / D 120 / S 70 / R 180
│   │   └── Load Defaults (action)               ← stamped tiles stay
│   ├── Sampler (group)                          ← type sampler
│   │   ├── Kit (group)                          ← SDB Kit | Synth Kit | Dist Kit
│   │   ├── Sample Slot: [1 | 2 | 3 | 4 | 5 | 6 | 7 | 8]
│   │   ├── Edit (group)                         ← the selected sample slot
│   │   │   ├── S<n>: <loaded sample> (picker)   ← opens the browser in its folder; `(empty)` when unset
│   │   │   ├── S<n> Browse (group)              ← browses the sample tree (WAV only)
│   │   │   ├── Start: [0..99] %                 ← default 0
│   │   │   ├── Loop: [off | forward | pingpong] ← default off; pingpong shows as Ping-Pong; loops only in Note Mode hold
│   │   │   ├── Loop Start: [0..99] %            ← default 0; only while Loop is not off
│   │   │   ├── Loop End: [1..100] %             ← default 100; only while Loop is not off
│   │   │   └── Loop Fade: [Off, 1..100] ms      ← default 10; only while Loop is forward
│   │   ├── Pad Tune: [-24..24] st              ← stamp value
│   │   ├── Pad Fine: [-100..100] cents         ← stamp value
│   │   ├── Pad Level: [Base | High | Medium | Low]      ← stamp value; only while Vel Levels is on
│   │   ├── Assign (action)                      ← stamps sample slot + Pad values onto grid tiles
│   │   ├── Tune: [-24..24] st                   ← slot-wide
│   │   ├── Follow Transp.: [on | off]           ← default off
│   │   ├── Follow Pitch: [on | off]             ← default off
│   │   ├── Filter (group)                       ← Type, Cutoff, Res, Env Amount, Key Tracking
│   │   ├── Level (group)
│   │   │   ├── Gain: [0..300] %                 ← default 100, the sample as recorded
│   │   │   ├── Vel Sens: [0..100]
│   │   │   ├── Base Vel: [1..127]               ← used by Base-level tiles; default 96, like the Drum
│   │   │   ├── Vel Levels (group)               ← Enabled: [on | off] (default on, like the Drum; off: every tile plays at Base Vel, stamped levels kept), then High / Medium / Low [1..127] only while on
│   │   │   ├── Vel Scale: [0..200] step 5 %     ← default 100; every type has it (`instruments.N.velocityScalePct`)
│   │   │   └── Vel Curve: [linear | soft | hard] ← default linear, just before Vel Scale (`instruments.N.velocityCurve`)
│   │   ├── Amp Env (group)                      ← default A 0 / D 0 / S 100 / R 5 ms
│   │   ├── Filter Env (group)                   ← moves Cutoff by Env Amount
│   │   └── Load Defaults (action)               ← loaded samples and stamped tiles stay
│   ├── MIDI Inst. (group)                       ← type midi
│   │   ├── Enabled: [on | off]
│   │   ├── Channel: [1..16]                     ← default the slot number (I3 on channel 3), factory patch included
│   │   ├── Velocity: [1..127]                   ← default 100; what Link's base velocity sends; Intensity, X/Y Velocity and Vel Scale/Curve move it
│   │   ├── Vel Scale: [0..200] step 5 %         ← default 100; the last step of every note this slot sends
│   │   ├── Vel Curve: [linear | soft | hard]    ← default linear, just before Vel Scale
│   │   └── Load Defaults (action)               ← Enabled and Channel stay
│   ├── MIDI Drum (group)                        ← type midi_drum
│   │   ├── Enabled: [on | off]                  ← default off
│   │   ├── Channel: [1..16]                     ← default 10, the GM drum channel, in every slot; a Clone keeps the source's
│   │   ├── Gate Mode: [ms | note]               ← default ms; the same three Gate menu rows as a One-Shot instrument
│   │   ├── Gate: [Off, 10..2000] ms (time steps)          ← Gate Mode ms; default 100; Off is 0, one step below 10 ms
│   │   ├── Gate Note: [1/32T..1/1]              ← Gate Mode note instead of Gate; default 1/16
│   │   ├── Note: [0..127]                       ← stamp value, default 36; shows number, note name and GM drum name, e.g. `36 C2 Kick`
│   │   ├── Pad Vel: [1..127]                   ← stamp value, default 100
│   │   ├── Assign (action)                      ← stamps Note + Pad Vel onto grid tiles
│   │   ├── Vel Scale: [0..200] step 5 %         ← default 100; the last step of every note this slot sends
│   │   ├── Vel Curve: [linear | soft | hard]    ← default linear, just before Vel Scale
│   │   └── Load Defaults (action)               ← stamped tiles, Enabled and Channel stay
│   ├── Mixer (group)                            ← internal types only (synth, sampler, fm, pluck, drum)
│   │   ├── Route: [direct | B1 | B2 | B3 | B4]  default direct; stored as fx_bus_n
│   │   ├── Volume: [0..100]                 default 100
│   │   └── Pan: [0..32]                         ← 33-position scale, 16 = center; bus-routed slots show a dim `Pan: from bus` menu row instead (bus inputs are mono; the bus pans them)
│   ├── Signal (action)                          ← internal types only; full-screen scope / spectrum / waterfall of this slot
│   ├── Bend Range: [0..24] st                   ← internal types only; saved (`instruments.N.bendRange`), default 2; how far a full pitch bend moves this slot; 0 means the wheel bends no pitch, so it is free to drive targets through CC In PB
│   ├── Bend: [-100..100] %                      ← internal types and MIDI Inst. (which sends it as a pitch bend ramp on its channel); live only, never saved, 0 after a load, Panic, Clone or Reset; an internal slot's share of its Bend Range, a MIDI Inst.'s share of a full pitch bend (it has no Bend Range menu row); a binding target (Aux, faders, XY, LFOs, CC In, X/Y)
│   ├── Vibrato (group)                          ← internal types only; saved with the patch (`instruments.N.vibrato`); every voice runs its own LFO in the engine, on top of the slot's bend; in Hz mode, or in Note mode with Phase Lock off, it restarts at Phase on each note; with Phase Lock on every voice sits on the beat; never sent to MIDI out
│   │   ├── Enabled: [on | off]                  ← default off; the menu rows below show while it is on; off or Depth 0 leave every voice on its plain path
│   │   ├── Depth: [0..100] c                    ← default 20; the swing either way, in cents
│   │   ├── Rate Mode: [Hz | note]               ← default Hz; saved `rateMode` 0 (Hz) or 1 (note); only the matching rate menu row shows; switching back to Hz writes the rate the Rate Note played at the clock's tempo into Rate (to 0.01 Hz, inside 0.5..12), so the speed stays put
│   │   ├── Rate: [0.5..12] Hz (frequency steps) ← Hz mode; default 5.5; saved in hundredths of a hertz (`rateHz` 50..1200)
│   │   ├── Rate Note: [1/32T..1/1]              ← note mode; default 1/16; saved `rateNote` as its index (0..11); one LFO cycle per note value at the engine tempo clock's tempo (the set tempo with a BPM LFO's share, under external sync the measured one); a note past 0.5..12 Hz plays at that end
│   │   ├── Phase Lock: [on | off]               ← note mode; default on; on: every voice of the slot shares one LFO position on the beat (it keeps running while stopped and lands on the beat at Start), so notes started at different times wobble together and Phase offsets the wobble from the beat; each note starts on the beat; a Rate Mode, Rate Note, Phase or Phase Lock change while a note sounds glides its LFO onto the beat like a bus LFO's (see Phase Lock in the spec); while the note is clamped to 0.5..12 Hz it runs free at the clamped rate and glides back onto the beat once the note is in range; off: each note restarts at Phase
│   │   ├── Delay: [0..2000] ms (time steps)     ← default 0; each note starts straight and the depth fades in linearly over Delay; an edit reaches new notes only, sounding ones keep the Delay they started with
│   │   └── Phase: [0..360] deg step 5           ← default 0; where each note's LFO starts (with Phase Lock on, where the shared LFO sits against the beat, and an edit eases sounding voices onto the new offset): 0 the middle rising, 90 the top
│   ├── Glide (group)                            ← Synth, FM, Plucked and Sampler only (Drum has its own Sweep Pitch); saved with the patch (`instruments.N.glide`); the engine slides each new note in from the slot's previous chord
│   │   ├── Time: [Off, 10..2000] ms (time steps) ← default Off (0); the slide takes this long whatever the interval, linear in semitones; Off keeps every note on its plain path
│   │   └── Mode: [always | legato]              ← default always; legato glides only into a note that starts while another note of the slot is still held (Hold mode, a long Gate); always also glides from a released one
│   ├── Unison (group)                           ← Synth, FM and Plucked only (a Sampler thickens with the Chorus FX); saved with the patch (`instruments.N.unison`)
│   │   ├── Voices: [1..4]                       ← default 1 (off); each note sounds this many copies at 1/sqrt(Voices) level each, each one a voice of the slot's Max Voices and of CPU Guard's budget (at 4, two notes fill a slot at the default 8); a note sounds all its copies or none, and a steal takes them together
│   │   └── Detune: [0..50] c                    ← while Voices is above 1; default 12; cents between the lowest and highest copy, the copies spaced evenly and centered on the note; Synth and FM copies start at their own phases (at Detune 0, 3 or 4 copies of a sine, saw, square, triangle or default FM note stay within 1 dB of one voice with none of the first 8 harmonics more than 3 dB down; 2 copies start nearly together and play up to 3 dB louder), Plucked copies from their own pluck; all copies sit at the slot's pan (bus effects are mono, so Chorus adds no width: only Delay's Spread widens, and Auto Pan moves the sound)
│   ├── Max Voices: [1..64]                      ← Synth, FM, Plucked, Drum and Sampler; default 8 (a grid row of tiles; 64 is the whole grid, 1 plays mono); saved with the patch (`instruments.N.maxVoices`); the most voices the slot sounds at once, Unison copies included, in every CPU Guard mode: a new note past it fades the slot's quietest voice; a note's Unison copies always fit, so below the copy count the slot plays one whole note at a time and 1 stays mono; lowering it fades the excess at once; bindable as a stepped target; CPU Guard's device budget still applies on top
│   ├── Auto Label: [on | off]                   ← on: label follows Type (`Synth`, `FM`, `Plucked`, `Drum`, `Sampler`, `MIDI Inst.`, `MIDI Drum`)
│   ├── Name: (text, max 32)                     ← editing sets Auto Label off; uppercase, lowercase, digits, space, `_`, `-`
│   └── Slot Actions (group)                     ← hidden for none
│       ├── Clone (action)                       ← confirm, then copy to the first empty slot, MIDI off, its MIDI Inst. channel on that slot's number
│       └── Reset (action)                       ← confirm, then empty the slot (Type none, fresh settings, MIDI channel = slot number)
├── FX Buses (group)
│   ├── B<n>: <bus name> (group)                 ← four buses
│   │   ├── Slot 1: <Effect> (group)             ← e.g. `Slot 1: Delay`
│   │   │   ├── Type: [none | tremolo | delay | vibrato | chorus | flanger | filter_lfo | wah | vinyl | eq | compressor | reverb | glitch | auto_pan | duck | gate | filter_follow | vocoder | saturator | distortion | bitcrusher]
│   │   │   ├── ... params of that Type (see FX parameters); keys `mixer.buses.N.slotK.<type>.<param>`
│   │   │   └── Load Defaults (action)           ← confirm, then this effect's settings back to their defaults; not on a `none` slot
│   │   ├── Slot 2: <Effect> (group)
│   │   ├── Slot 3: <Effect> (group)
│   │   ├── Volume: [0..100]
│   │   ├── Pan: [0..32]                         ← 33-position scale, 16 = center
│   │   ├── Signal (action)                      ← full-screen picture of this bus's output
│   │   ├── Auto Label: [on | off]               ← on: name built from the slot types, e.g. `Delay+Duck`, or `None`
│   │   └── Name: (text, max 32)                 ← editing sets Auto Label off
└── Global FX (group)
    ├── Slot 1..N: <Effect> (group)              ← N = globalFxSlotCount (2)
    │   ├── Type: [none | vinyl | eq | compressor | saturator | distortion | bitcrusher]
    │   ├── ... params of that Type; keys `mixer.master.slots.N.<type>.<param>`
    │   └── Load Defaults (action)
    └── Signal (action)                          ← full-screen picture of the master mix
```

- `Signal` opens the Shape signal view (see the signal band in the main spec): Main press
  cycles `Scope`, `Spectrum` and `Waterfall`, Main turn adjusts the shown one for the session
  (scope window, spectrum bands, waterfall history), Back closes it.

- Type `none` keeps Type, Auto Label, and Name and hides everything else without deleting stored
  config.
- Each instrument type remembers its own settings, and bindings to a type the slot is not
  playing wait for it; see [Typed slots](../menu-and-controls-spec.md#typed-slots).
- Slot group labels name the loaded effect: `None`, `Delay`, `Duck`, `Gate`, `Filter Follow`,
  `Vocoder`, `Reverb`, `Tremolo`, `Saturator`, `Distortion`, `Bitcrusher`, `Vibrato`, `Chorus`,
  `Flanger`, `Filter LFO`, `Wah`, `Auto Pan`, `Glitch`, `Compressor`, `EQ`, `Vinyl`.
- Bus naming: with Auto Label on, the name is built from the slot display names (`Delay+Reverb`,
  or `None` when every slot is empty); manual names are kept exactly. Legacy raw auto names are
  normalized only when Auto Label is on and the stored name is missing or equals the old raw
  auto-derived value.

## Instruments

### Note Mode and Gate

- Note Mode `hold` sounds a note until its note-off. In `oneshot` a Drum or Sampler plays its
  sample in full, and a Synth, FM, Plucked or MIDI Inst. holds each note for its Gate, as if its
  key were held that long: attack, decay and sustain, then the release (on MIDI out, the
  note-off). Note Off `cut` ends either sooner on a note-off. A Notes In key plays a `oneshot`
  slot the same way; its key-up is that note-off.
- `Gate Mode` (`instruments.N.gateMode`), `Gate` (`instruments.N.gateMs`, 10..2000 ms, or `Off`) and
  `Gate Note` (`instruments.N.gateNote`, the delay's `1/32T`..`1/1` note values) are saved with
  the patch; defaults `ms`, 150 ms and `1/16`. Only the menu row the mode uses shows, and changing the
  mode swaps it in place. In note mode the length is taken from the tempo, under external sync the
  incoming clock's measured tempo, when the note lands, with no 2000 ms top (a `1/1` at 40 BPM
  holds 6 s), and the note plays as the slot's Note Mode is then: one still
  waiting for its tile's Delay Stamp when the slot turns `oneshot` takes the Gate, and one
  waiting when it turns `hold` holds until its release. Gate is a binding target that changes
  the next notes' length; Gate Mode and Gate Note are not. Gate `Off` is offered only where notes
  end on their own: Synth, FM and Plucked, and the MIDI Drum. There it gives a note no length of
  its own: it rings until it fades, a note-off with Note Off `cut`, a voice steal, a drain, Stop
  or Panic (a Pause leaves it ringing), and a binding moved to its bottom turns the Gate Off. A
  MIDI Inst. note would hang until Panic, so its Gate starts at 10 ms, and a saved `Off` (from a
  slot switched from Synth) plays 10 ms there. A MIDI Drum has its own
  three Gate menu rows, alike in every way, and a pitched Arp turn, or one of a `hold` Sampler's pad, its
  Gate of the Arp Speed.

### Loading presets and kits

- An entry in FM/Plucked/Synth `Preset` or Sampler/Drum `Kit` opens a confirmation with Cancel
  selected (`Confirm Synth`, `Confirm FM`, `Confirm Plucked`, `Confirm Sampler`, `Confirm Drum`,
  each asking `Load I<n> <type> preset|kit <entry>?`, for example `Load I2 FM preset Soft Keys?`).
  Nothing changes until Confirm.
- A confirmed load changes only that slot and shows which slot, type, and entry loaded, with the
  same names as the confirmation (`Loaded I2 FM Soft Keys`). The custom name and mixer routing
  stay. No load plays a preview.
- `System > Presets` and `System > Saves` remain the separate whole-patch workflow; there is no per-slot kit save manager.
- The Synth, FM, Plucked and Drum lists come from `resources/instrument-presets.json`: each entry
  is a set of overrides on that type's default, and the first entry (Init, or Default for Drum) is
  the default itself. Every entry has its own help entry carrying its one-liner. A load copies values
  into the slot and saves no preset id, so renaming or reworking a preset never breaks a save.

### FM

- A sine carrier and a sine modulator. The top level has eight menu rows, a full OLED body.
- Tone, in order:
  - Ratio `0.5|1|2|3|4|5|6|8` (default `2`), displayed `1:2|1:1|2:1|3:1|4:1|5:1|6:1|8:1`: the
    modulator-to-carrier pitch relationship.
  - Fine `-100..100` (default `0`, shown signed with `c`): offsets the modulator interval,
    not carrier tuning.
  - Index `0..100` (default `50`), mapped to `0..4` radians: adds harmonics.
  - Vel to Index `0..100%` (default `0`): scales harmonic depth, not amplitude or Volume.
  - Mod Shape `0..100%` (default `0`): blends a second harmonic when Index is above 0.
  - Mod Mix `0..100%` (default `0`): adds audible modulator tone even at Index 0 and can reinforce
    the carrier at Ratio 1.
- Tone edits can reshape notes already ringing. Index Env shapes modulation depth independently of
  the amp and filter envelopes.
- Defaults: Index Env Attack 0 ms, Decay 250 ms, Sustain 20%, Release 120 ms; Level Gain 80%,
  Vel Sens 100%; Amp Env 5/300/70/350; Filter Env 5/120/70/180. Filter uses Synth's control scales,
  saved under the slot's own `fm` block.

### Plucked

- A ringing string colored by Decay, Brightness, picking, stiffness, and body. The top level has
  eight menu rows, a full OLED body.
- String, in order: Decay `100..5000 ms` (default `1070`), Brightness `0..100%` (`65`), Pick Pos
  `5..50%` (`25`), Pick Depth `0..100%` (`65`), Stiffness `0..100%` (`0`), Body Amt `0..100%`
  (`0`), Body Freq `100..2000 Hz` (`500`). The seven menu rows fit the OLED body.
- Decay and Brightness edits can reshape ringing notes. Pick Pos, Pick Depth, Stiffness, Body Amt,
  and Body Freq apply to the next pluck.
- Pick Depth changes excitation color, not Pick Pos or Brightness. Stiffness shapes wire-like
  inharmonic upper partials; it is not a literal material, weight, or tension model, so measure
  rendered pitch rather than assume it. Body Amt adds coloration outside the string feedback, and
  Body Freq moves that coloration (not the shared filter cutoff); Body Freq does nothing at zero Body
  Amt.
- Defaults: Level Gain 80%, Vel Sens 100%; Amp Env 0/300/100/900, so turning Sustain down
  shapes the note while Decay runs; Filter Env 5/120/70/180. The presets other than Init keep
  Decay 0. Filter uses Synth's scales, saved under the slot's `pluck` block.

### Preset and kit loads

- Every Preset and Kit load, on Synth, FM, Plucked, Drum and Sampler alike, replaces the sound,
  its Filter and its envelopes (and Vel Sens), and keeps that type's Gain, so a load of the
  slot's own type never jumps the level. Each type saves its own Gain on its own scale, so a load
  that changes the slot's type plays at the Gain the slot last had as that type (its default if
  never). Mixer, Note Mode, Gate, name and stamped tiles stay. A load that changes the slot's type
  first ends the keys it holds, as a Type change does.

### Drum

- Eight one-shot voices and no assigned tiles to start with. The twelve Drum menu rows scroll in the
  eight-row OLED body down to Level without covering the footer.
- A `Kit` load resets all eight voices to the kit, Sound included (Sound, Tune, Decay, Tone, Attack,
  Sweep, Noise, Level), and the kit's Filter, envelopes and Vel Sens; it keeps Gain, Base Vel, the Vel Levels,
  Follow Transp./Follow Pitch and the stamped tiles (see [Preset and kit loads](#preset-and-kit-loads)).
- Voice lists `V1: Kick` through `V8: Rim`, each name taken from the voice's current Sound.
- Edit acts on the selected voice: Sound (`kick`, `snare`, `closed_hat`, `open_hat`, `low_tom`,
  `high_tom`, `clap`, `rim`), Tune `-12..12` st, Decay `20..2000 ms`, Tone `0..100%`, Attack
  `0..50 ms`, Sweep Pitch `0..36`, Sweep Time `0..200`, Noise `0..100`, Level `0..100`. The nine menu rows
  scroll in the OLED body.
- Changing Sound resets that voice's style controls; other voices and stamped tiles stay. Data
  missing the sweep/noise/level controls uses per-Sound defaults (Sweep Pitch/Sweep Time/Noise/Level):
  Kick 24/55/12/100, Snare 3/25/80/100, Closed and Open Hat 0/0/95/100, Low Tom 8/70/15/100, High
  Tom 6/50/15/100, Clap 0/0/95/100, Rim 0/0/35/100.
- Sweep and Noise shape the next hit, not one already ringing. Sweep Time 0 means no pitch excursion
  even with a positive Sweep Pitch. Noise blends noise against the pitched tone. Level attenuates
  the selected voice, not the kit-wide Gain.
- Filter and Level are Drum's own values on Synth's control scales (default Gain 80%, Vel Sens
  100%). Key Tracking moves Cutoff with how far a hit is tuned from its Sound's own note (Tune plus
  the tile's tune), as the Sampler does with a sample's own pitch: an untuned hit plays at Cutoff.
  Level also holds Base Vel and the Vel Levels group (its Enabled switch, then the levels only while on), with the
  Sampler's rule; a new kit, like a new Sampler, starts at Base Vel 96 with Vel Levels on, so Base tiles sit below High; a kit
  saved before the menu row existed loads at 127 and plays as it did. Filter Env (default A 5,
  D 120, S 70 %, R 180 ms) is what Env Amount moves the kit's cutoff with on each hit; there is no
  Amp Env page.
- Preview plays the selected voice at its own Tune with no pad offset, from the Main encoder,
  without Space or the sample browser.

### Sampler

- Menu row order: Kit, Sample Slot, Edit, Pad Tune, Pad Fine, Pad Level (only while Vel Levels is
  on), Assign, Tune, Follow Transp., Follow Pitch, Filter, Level, Amp Env, Filter Env.
- As Drum picks a Voice and edits it, Sample Slot picks a slot and Edit holds that slot's loaded
  sample, Browse, Start, Loop, Loop Start and Loop End (only while Loop is not off) and Loop Fade
  (only while Loop is forward). Level holds Gain, Vel Sens, Base Vel and the Vel Levels group: its
  Enabled switch, then High, Medium and Low only while on.
- SDB Kit, Synth Kit, and Dist Kit replace the slot's eight sample paths, reset each sample
  slot's Start and Loop menu rows to their defaults, and put Filter, Amp Env, Filter Env and Vel Sens
  back to the Sampler's defaults. Gain, Tune, Base Vel and the Vel Levels, tile assignments and
  the selected Sample Slot stay.
- Gain 100% plays a sample at its recorded level; 300% is three times louder. Drum voices are
  synthesized, so Drum Gain stays on Synth's scale.
- Start, Loop, Loop Start, Loop End, and Loop Fade belong to the selected sample slot and save
  with it as `instruments[i].sample.slots[n].startPct`, `loop`, `loopStartPct`, `loopEndPct`, and
  `loopFadeMs`; the other Sampler menu rows are slot-wide. Start and the loop points are percent of the
  sample's length; Loop Fade is milliseconds of the sample. Only Start and Loop are mapping
  targets.
- Start (default 0 %) is where a hit starts reading, in oneshot and hold alike.
- Loop (default off) only acts in Note Mode `hold`: a held note keeps looping between Loop Start
  and Loop End until its note-off, then Amp Env's release fades it. In `oneshot` the sample plays
  once to its end whatever Loop says. `forward` runs to Loop End and starts again from Loop Start.
  Over its last Loop Fade (`Off`, saved as 0, or `1..100` ms, default 10) it crossfades linearly into the loop's first
  Loop Fade, then carries on from there, so the seam does not click and every pass lasts the loop
  less the fade. Linear suits steady or periodic material; on noise or reverb tails the blend
  dips about 3 dB mid-fade, a soft pulse at longer fades. Loop Fade `Off` plays exactly the loop with
  a hard seam. The fade is at most half the loop, and a loop under 20 ms of the sample (a grain
  or a single cycle) never fades. `pingpong` (shown `Ping-Pong`) reverses at Loop End and again
  at Loop Start; the turn mirrors the read position, so the waveform stays continuous. A looping
  hit that starts past Loop End starts at Loop Start. Settings apply from the next hit.
- Loop Start (`0..99`) and Loop End (`1..100`) stop 1 % short of each other; an edit that would
  cross the other point stops there and the menu row shows where it stopped.
- The defaults (Start 0 %, Loop off, Loop Start 0 %, Loop End 100 %) play a sample exactly as
  before sample looping existed.
- Samples play neutral by default: the filter starts as a lowpass at the top of Cutoff with Res
  0, which skips the filter entirely. Drum and FM slots start the same way; Synth and Plucked start
  as an unresonant lowpass at 8 kHz. Cutoff's 0..255 spans 20 Hz to 20 kHz and Res runs 0..100 on
  every instrument; a lowpass at 255 or a highpass at 0 with Res 0 does no filter work.
- The browser's sample preview plays the file exactly as recorded, at its own pitch and level,
  straight into the master: none of the slot's sampler settings, mixer, bus FX or route apply.
- Filter Type picks lowpass, highpass, bandpass or notch. Env Amount (-100..100) lets Filter Env
  move Cutoff, and Key Tracking moves Cutoff with the played pitch (Tune plus the tile's tune),
  100 % being an octave per octave. Amp Env shapes each hit; a note-off starts its release. The
  default Amp Env (A 0, D 0, S 100 %, R 5 ms) plays a sample exactly as recorded, and with Env
  Amount and Key Tracking at 0 the filter stays fixed.
- The loaded-sample menu row reads `S<n>: <filename> >` and opens `S<n> Browse` in the file's folder with
  the cursor and pointer on the file.
- A loaded sample that cannot be found, will not decode or is too long shows `N/A-<filename>` (the saved path's
  basename) on the loaded-sample menu row and the matching browser menu row. The saved path stays the
  replacement action's source and is unchanged in patch/config payloads. Only that slot goes
  silent; the rest of the instrument loads. The host reports affected paths once per audio
  preparation, and the runtime opens a scrollable `Samples missing` popup listing each newly
  unavailable slot as `I<n> <path>`. Slots already shown as `N/A-` do not reopen it. A patch load
  that plays none of the missing files closes it; one that still plays one keeps it.
- Picking the same file again from the browser drops the `N/A-` mark (the browser just listed
  it); if it still fails to load, the mark comes back.

### Tile stamps (Sampler and Drum)

- The `Pad ...` menu rows are stamp values, not live sound settings. Assign copies Pad Tune
  (`-24..24` st), Pad Fine (`-100..100` cents), and Pad Level (Base, High, Medium, Low) onto the
  pad of each grid tile you press (every tile plays its own pad, one to one), together with the
  selected sample slot (Sampler) or voice (Drum). Stamps carry a
  level only while the slot's Vel Levels is on. With Vel Levels off, every tile plays as a Base
  tile; the High, Medium and Low its tiles carry stay saved and play again once it is back on.
- Each instrument saves its stamp values with the patch as `instruments[i].tileStamp`, with
  `level: null` for Base. Loading a patch replaces them; a patch saved without them loads
  Pad Tune 0, Pad Fine 0 and Base.
- Base-level tiles play Base Vel scaled by the trigger velocity (a Drum's Base Vel 127 passes the
  trigger velocity through). High/Medium/Low tiles play the Vel Levels velocities, scaled the same way.
- Stamped values are offsets, so slot-wide Tune, Gain, Filter, velocity shaping, and their
  modulation bindings still act on every stamped tile.
- Follow Transp. (default off) lets Play Transpose shift this instrument's tiles too (see
  [Transpose](play.md#transpose) for which layers transpose).
- Follow Pitch (default off) plays each tile at the incoming Link note, an Arp's Octaves and Custom steps
  included, relative to C4 (MIDI 60); the
  stamped Pad Tune/Fine then says how far to retune the sample so it sounds right at C4.
- The combined tile pitch is clamped to ±48 semitones.
- Note Off (`instruments.N.noteOff`, saved with the patch, default `ignore`) decides what a
  note-off from any source (a layer, Keys, Notes In, the Looper) does to a One-Shot note: `cut`
  ends it early (the Sampler sample stops, the Drum hit fades through the kit's 30 ms release),
  `ignore` lets it play its length while the key still lets go. It shows on every One-Shot
  instrument, Drum and MIDI Drum always, and hides in Note Mode `hold`, where a note-off always
  ends the note. A drain (Stop, a gate, a retarget, a patch load) ends every sound whatever it
  says, except Pause and Play from Stopped, which keep what a held key sounds and send the rest
  plain note-offs: there a One-Shot whose Note
  Off is `ignore` rings out, internal or MIDI, an Arp turn included. A Send MIDI copy of a hit is a fixed 100 ms note with its own note-off either way. Note
  Off is not a binding target.
- On these slots a key is the pitch on one sample pad (sample slot or kit voice): tiles on
  different pads never cut each other, not even on one note, and the same pad again strikes its
  key again.

### Binding targets

Instrument menu rows offered as modulation, XY, and Aux targets:

- Every slot: Type and Note Mode, and the Mixer's Route, Volume and Pan. Volume and Pan move live;
  while the slot plays through a bus, Pan is not active and a mapped turn changes nothing.
- Synth: every Synth menu row: Osc 1 and Osc 2 Wave, Octave, Level, Detune and Pulse Width, Gain and
  Vel Sens, Filter Type, Cutoff, Res, Env Amount and Key Tracking, Amp Env and Filter Env.
- MIDI Inst.: Enabled, Channel and Velocity.
- FM: Ratio, Fine, Index, Vel to Index, Mod Shape, Mod Mix, Index Env, Level Gain and Vel Sens,
  Filter Type, Cutoff, Res, Env Amount and Key Tracking, Amp Env and Filter Env. Their saved labels
  carry an `FM` prefix; a long one scrolls on the selected `Current:` menu row. A Ratio or Filter Type
  change rebuilds the voice, as its menu edit does; the others move live as engine parameters.
- Plucked: Decay, Brightness, Pick Pos, Pick Depth, Stiffness, Body Amt, Body Freq, Gain, Vel Sens,
  Filter Type, Cutoff, Res, Env Amount and Key Tracking, Amp Env and Filter Env. Decay and
  Brightness adjust ringing strings; Pick Pos, Pick Depth, Stiffness and the Body menu rows shape the
  next pluck; a Filter Type change rebuilds the voice; the rest move live.
- The envelope menu rows, Vel Sens, Env Amount, Key Tracking and Filter Type are no LFO targets: they
  are not single live values.
- Synth, FM, Plucked and MIDI Inst. in One-Shot: Gate, while Gate Mode is `ms`; MIDI Drum's Gate
  the same way.
- Drum: the slot's Gain, Vel Sens, Filter Cutoff, Res, Env Amount and Key Tracking (live), its
  Filter Env (read when a hit starts), its Filter Type (rebuilds the kit, as its menu edit does),
  Base Vel, the Vel Levels switch, Vel Levels High, Medium and Low, Follow Transp. and Follow Pitch
  (read when a stamped tile fires),
  the Voice selector (picks the voice the Edit menu rows show, like the Sampler's Sample Slot), plus each
  voice's Tune, Decay, Tone, Attack, Sweep Pitch, Sweep Time, Noise and Level, which change the next
  hits and never ringing ones.
- MIDI Drum: Enabled, Channel and Gate, like MIDI Inst.'s Enabled, Channel and Gate; a mapped
  Enabled or Channel change ends its held notes, as the menu edit does.
- Sampler: every Sampler menu row except Loop Start, Loop End, Loop Fade and the `Pad ...` menu rows. Tune,
  Gain, Vel Sens and Filter Cutoff/Res move live; Base Velocity and the Vel Levels velocities apply
  to the next hits. Env Amount, Key Tracking and the Amp Env and Filter Env menu rows, mapped or edited,
  reach the engine as live parameters the next hits read, so a sounding hit keeps the attack,
  decay, sustain and filter sweep it started with and only a Release change reaches its
  note-off; a Filter Type change reloads the slot, as its menu edit does. Follow Transp. and Follow
  Pitch apply to the next tile hits; each sample slot's Start and Loop (`S3 Start`), mapped or
  edited, whichever slot is selected, reach
  the engine as live parameters the next hits read, so sounding hits play on without a slot
  reload; outside Note Mode `hold` the engine still plays once whatever Loop says. A mapped Loop
  shows or hides that slot's loop menu rows.
- No instrument offers its `Pad ...` stamp menu rows (MIDI Drum's Note and Pad Vel included), Sound,
  Gate Mode, Gate Note or Note Off as targets.
- FM Index, Plucked Decay, and a Drum voice's Tone emit typed controls without reinitializing the
  slot.

## Assignment modes

### Sample assignment

- Enter with `Shape > <slot> > Sampler > Assign`. The OLED toasts
  `S<n>: press tiles to assign`; Back exits without changing mappings. Each press stamps the
  Sample Slot selected at that moment, so turning `Sample Slot` (by its menu row or a bound Aux) while
  assigning moves on to the next slot, as a MIDI Drum's Note does. The menu row and the auto-mapped
  `Slot` click enter with the slot selected now; a bound `Sample Assign` click selects the slot it
  was bound with as it enters (slot 1 when picked from the Click list).
- One stamp per tile. A plain press stamps that tile, Shift + press its whole world-space grid row
  (bottom grid row `y=0`), and combined modifier + press its column, with the same values on every tile.
- If every target tile already holds exactly that stamp, the press clears them and toasts
  `Cleared`. Anything else is overwritten and the toast shows the stamp, for example
  `S1 +7 -25c High` (levels read `Base`, `High`, `Med`, `Low`). A grid row or column toast names the
  line in place of the slot, so the longest stamp still fits: `row +7 -25c High`,
  `col +0 +0c Base`, `Cleared row`, `Cleared col`. A press off the grid does nothing.
- Auto-map Aux layouts are off while assigning; manual Aux bindings still work.
- To change a tile, stamp it again; there is no per-tile editor. Assignments start empty and never
  auto-fill the grid.
- LED colors are listed under
  [Overlays and priority](../menu-and-controls-spec.md#overlays-and-priority).

### Drum assignment

- Drum `Assign` uses the same gestures, clear rule, and toast (prefix `V`, for example
  `V1 +7 -25c High`). Back exits without undoing work. Each press stamps the Voice selected at
  that moment; a bound `Drum Assign` click selects its voice as it enters.
- Drum hits follow the normal behavior/Link/probability/timing path. To finger-drum, give a layer
  the `keys` behavior and map it to the Drum slot.

### MIDI Drum assignment

- MIDI Drum `Assign` stamps Note and Pad Vel with the same gestures and clear rule. The mode
  toasts `N36 v100: press tiles to assign`; a stamp toasts `N36 v100`, `row N36 v100` or
  `col N36 v100`, and a clear `Cleared`, `Cleared row` or `Cleared col`. Back exits.
- When Link strikes a stamped tile (any note-on routed to the slot), the slot sends that tile's
  note and velocity on its Channel and the note-off after Gate, as Gate is when the hit
  lands after its Delay. Link's own pitch does not change it; Link's Intensity and X/Y Velocity
  move the velocity in proportion to the base velocity, and its Vel Curve and Vel Scale shape it last,
  as for a MIDI Inst. Unstamped tiles send nothing. Note-offs from Link are ignored. A Link Arp
  re-times these notes like Drum hits and never re-pitches them; each turn plays the slot's
  Gate, a Notes In key's turns included.
- Gate Mode `note` holds each hit for its Gate Note at the tempo the hit starts at, as a One-Shot
  instrument's Gate does.
- Gate `Off` (saved as `gateMs` 0; nothing between 0 and 10 turns, binds or loads) sends
  a Link hit, its Arp turns and its Retrig copies as note-ons alone, with no note-off of their
  own, for gear that ignores or dislikes note-offs. The slot still remembers the notes, so a drain,
  Stop or Panic sends their note-offs as for any other note it never held down. A Notes In key on
  the slot ignores Gate with the Arp off: it is held and ends at its key-up.
- It is a MIDI instrument: no audio, no audio FX, no Mixer or Signal menu rows. It follows MIDI Active,
  the MIDI output, Play Mix mute, the trigger gate and trigger probability; Send MIDI does not
  touch it. Link CC lanes go out on its Channel.
- Each slot saves its stamps and menu rows with the patch as `instruments[i].midiDrum`
  (`enabled`, `channel`, `gateMode`, `gateMs`, `gateNote`, `tileNote`, `tileVelocity`,
  `assignments: [{x, y, note, velocity}]`). A patch saved before 0.9.0 named Gate `durationMs` and
  loads it as `gateMs`; one saved before Gate Mode loads in `ms` mode at Gate Note `1/16`.

### Sample browser

- The browser menu carries the slot context (`S1 Browse`). Its menu rows are browser entries: `..`,
  folders as `[folder]`, files, then at the sample root the built-in/user favorites other than the
  root itself, or `(empty)`, then one blank separator and a current-folder favorite action.
- Opening a folder, or going up with `..`, puts the cursor on `..`. Before directory entries
  arrive it shows `(loading...)` instead of `(empty)`. Long highlighted names are clipped to the
  menu row width and never overlap other display areas.
- Space previews the highlighted WAV straight into the master (folders and `..` do
  nothing). The last press always wins: it replaces any preview still being prepared, also
  when the preparation queue is busy. While that preview sounds, its menu row shows a play triangle in the marker column. The favorite action toggles the current folder in `runtimeConfig.sampleFavouriteDirs`.
  Platform built-in favorites are added dynamically and cannot be removed from that config.
- Pi built-in favorites are `Samples` (`/home/pi/samples`, the root itself, so it lists no menu row
  there and only marks the root `Built-in fav`) and `SD card`
  (`/home/pi/samples/sd-card/octessera/samples`, with `/home/pi/samples/sd-card` expected to be the
  mount point of the single FAT32/exFAT partition on the OLED SD2 card). An unmounted SD card shows a clear unavailable message, and a card whose automatic pre-mount check failed shows `SD card needs repair. Fix or reformat it on a computer.` instead. A card that check repaired and then mounted opens the `SD card repaired` popup once per repair while the app runs, after the startup splash if it arrives during it (it ranks below `Samples missing`, see [Display priority](../menu-and-controls-spec.md#display-priority)).
  Desktop has a built-in `User data` favorite.
- Assigned sample playback follows the instrument route, pan, volume, bus FX, and master output gain.
  The browser preview skips all of those and joins the master directly, centered, before master FX.
- Runtime audio commands and full audio-config payloads use the same native normalization on desktop
  and Pi. Malformed instrument/FX payloads keep the last good audio state and raise a typed audio
  failure. Sample preview resolves and decodes through the host adapter, then plays straight into the
  master.

## FX parameters

| Type | Menu rows, in order |
|---|---|
| `reverb` | Mix, Decay, Damp |
| `delay` | Mix, Spread, Time Mode [ms \| note], Time (ms mode) or Time Note (note mode), Feedback |
| `tremolo` | Rate Mode [Hz \| note], Rate (Hz mode) or Rate Note, Phase Lock and Phase (note mode, Phase while locked), Depth |
| `vibrato`, `chorus`, `flanger` | Mix, Rate Mode, Rate or Rate Note, Phase Lock and Phase, Depth, Base, Feedback |
| `filter_lfo`, `wah` | Rate Mode, Rate or Rate Note, Phase Lock and Phase, Center, Depth, Q |
| `auto_pan` | Rate Mode, Rate or Rate Note, Phase Lock and Phase, Depth |
| `vinyl` | Mix, Saturation, Crackle, Warp Depth |
| `eq` | Mix, Low Gain, Mid Gain, High Gain (dB), Mid Freq, Mid Q |
| `compressor` | Mix, Threshold, Ratio, Attack, Release, Makeup |
| `duck`, `gate` | Source, Source Tap, Threshold, Amount, Attack, Release Mode [ms \| note], Release (ms mode) or Release Note (note mode) |
| `filter_follow` | Source, Source Tap, Center, Amount, Q, Attack, Release Mode [ms \| note], Release (ms mode) or Release Note (note mode) |
| `vocoder` | Source, Source Tap, Mix, Shift, Noise, Attack, Release |
| `saturator` | Mix, Drive |
| `distortion` | Mix, Drive, Clip |
| `bitcrusher` | Mix, Bits, Downsample |
| `glitch` | Mix, Chance, Slice Mode [ms \| note], Slice (ms mode) or Slice Note (note mode) |

- Selecting a slot Type initializes that effect's parameter defaults immediately. Loaded presets or
  defaults with missing or invalid params are repaired to those defaults.
- Vibrato, Chorus and Flanger sweep their delay from `Base` up to `Base + Depth`, never past
  100 ms: the Depth menu row stops at `100 ms - Base` (its top drops as Base rises), and a saved or
  mapped Depth beyond that plays as that cap.
- Reverb `Decay` is stored as a feedback coefficient (`0..0.995`) and displayed as approximate tail
  time in seconds (for example `3.1s`) in menu rows and Aux toasts.
- Delay: `Time Mode` is the only mode switch, and only the menu row of the active mode shows: `Time`
  in ms mode, `Time Note` in note mode. Changing `Time Mode` swaps that menu row in place. `timeMode`
  saves `0` (ms) or `1` (note) and `timeNote` the index of its note value (`1/32T..1/1`, default
  `1/8`). In note mode the engine plays the note at the engine tempo clock's tempo (the set tempo
  with its fraction and a BPM LFO's share, under external sync the measured one), so BPM edits, an
  LFO on BPM, a measured tempo moving or a patch load glide the delay to its new time (see Retiming
  in the spec); `timeMs` keeps the ms menu row's value. Switching back to ms mode writes the time the
  note played into `timeMs` once, so the echoes stay put. `Time Mode` and `Time Note` are mapping
  targets (Aux turns, Faders, MIDI CC In, XY, layer X/Y; no LFO), offered while their menu row shows:
  a mapped change stores them as the menu edit does, swaps the menu row on a mode change, and reaches
  the delay as a live parameter without resetting the slot; a target on `Time Note` steps through
  the note values. A binding to `Time` is not stale in note mode: its toast shows the stored
  ms time, which the turn cannot change (see the spec's rule on hidden timing menu rows). `Spread` (`0..100`) widens only the final bus
  output; with Mix 0 and Spread 100 there is no widening.
- Rates, Slice and Release: the seven LFO types (Tremolo, Vibrato, Chorus, Flanger, Filter LFO,
  Wah, Auto Pan) have a `Rate Mode`, Glitch a `Slice Mode`, Duck, Gate and Filter Follow a `Release Mode`, each working
  like the Delay's `Time Mode`: it sits above the menu row it switches, saves `0` (Hz or ms, the
  default, so a patch that never switches sounds as before) or `1` (note), and only the active
  mode's menu rows show. The note menu rows (`rateNote`, `sliceNote`, `releaseNote`) save an index of their
  note value: `Rate Note` `1/32T..8/1` (defaults Tremolo 1/8, Vibrato 1/4, Chorus 1/1, Flanger
  2/1, Filter LFO 1/1, Wah 1/4, Auto Pan 1/2), `Slice Note` `1/32T..1/4` (default 1/16), `Release
  Note` `1/32T..1/1` (default 1/8). The engine plays them on its tempo clock like the note Delay
  (see Retiming in the spec), clamped to the fixed menu row's range (Rate 0.05..40 Hz on Tremolo,
  0.02..20 Hz on the others; Slice 5..500 ms; Release 1..5000 ms). Switching back to Hz or ms
  writes the rate or time the note played at the clock's tempo into the fixed menu row once, so what
  you hear stays put. `Phase Lock` [Off | On] (`phaseLock`, default On) shows under `Rate Note` in
  note mode only and pins the LFO's phase to the beat, at its Phase (default the low point of
  what it moves) on each multiple of its note (see Phase Lock in the spec). `Phase` [0..360] deg
  step 5 (`phaseDeg`, default 270) shows under it only while Phase Lock is on in note mode, and
  sets where in its wave the LFO sits on the beat, read as the instrument Vibrato's Phase: 0 the
  middle rising, 90 the top, 270 the bottom (the low point, as before the menu row existed). Vibrato,
  Chorus and Flanger move a delay time, so 90 is their longest delay and their pitch is highest
  at 180 and lowest at 0. An edit eases the LFO onto its new grid. Turning Phase Lock off hides
  it in place, as Rate Mode swaps its menu rows, and a binding to it then follows the rule for hidden menu rows.
  The Mode, note, Phase Lock and Phase menu rows are mapping targets like the Delay's (no LFO; Phase
  takes whole steps like the instrument Vibrato's); an Aux turn on `Rate`, `Slice` or `Rel` turns
  the menu row the Mode shows. Global FX slots offer none of these types.
- Duck: `Source` lists `I1..I8`, then the other buses `B<n>` (never the duck's own bus). `Source Tap`
  stores `pre|post` and displays `Pre|Post`; a missing value in a legacy patch behaves as `pre`.
  `Threshold` is `0..1` (shown as `0..100`), `Amount` `0..100`, `Attack` `1..500 ms`, `Release`
  `1..5000 ms` (or its note, above). These menu, saved-config, and realtime ranges are the same; accepted values go to the
  ducking renderer without a narrower range. Tap points are under
  [Routing semantics](#routing-semantics).
- Gate: `Source` and `Source Tap` as on the Duck. The gate opens once the source's peaks reach
  `Threshold` (`0..1`, shown as `0..100`, default 30; 0 waits for -60 dBFS) and closes once they
  fall below half of it, 6 dB lower, so a fading source does not make it chatter; its reading of
  the peaks falls over 20 ms. `Amount` `0..100` (default 100) is how far it closes, `Attack`
  `1..500 ms` (default 2) how fast it opens and `Release` `1..5000 ms` (default 100, or its note)
  how fast it closes. While its own bus is silent it goes on following the source.
- Filter Follow: `Source` and `Source Tap` as on the Duck. A resonant lowpass, the Filter LFO's,
  rests at `Center` (`40 Hz..12 kHz`, default 500 Hz) and moves with the source's loudness, which
  rises over `Attack` (`1..500 ms`, default 5) and falls over `Release` (`1..5000 ms`, default 100,
  or its note). `Amount` (`-100..100`, default 70) sets how far: above 0 a loud source opens the
  filter, below 0 it closes it, and 100 is four octaves at full scale. The loudness counts by its
  square root, so a quarter-scale source moves it half as far. The cutoff stays within
  40 Hz..18 kHz; `Q` is `0.25..20` (default 2). While its own bus is silent it goes on following
  the source.
- Vocoder: `Source` and `Source Tap` as on the Duck; the bus is the carrier and the source the
  voice. Both run through the same 16 bands, spaced evenly in pitch from 90 Hz to 9 kHz, and how
  loud each band is in the source sets how loud the bus plays there. `Mix` `0..100` (default 100),
  `Shift` `-12..12` semitones (default 0) moves the source's bands along the bus and leaves its
  notes alone, `Noise` `0..100` (default 30) adds noise that follows the bus's own level to the
  bands from about 2.6 kHz up, `Attack` `1..100 ms` (default 5) and `Release` `1..5000 ms`
  (default 40) are how fast each band rises and falls. A silent source silences the wet part.
- Each bus and Global FX slot remembers every effect it played: switching back brings that
  effect's settings back, a first pick starts from its defaults, and bindings to the effect the
  slot left wait for it (see [Typed slots](../menu-and-controls-spec.md#typed-slots)).
- When bus 1's config is missing, the menu shows its shipped defaults (`Slot 1: Delay`,
  `Slot 2: Duck`, `Slot 3: None`) rather than the first option; buses 2-4 show `None` slots. Old configs without `slot3` load it as `none`; saved
  configs always include `slot3`.

## Routing semantics

- Instrument `Volume` is a post-voice per-slot fader, also driven by `Play > Mix`.
- `Route=direct` sends post-fader output to the main mix using the instrument's `Pan`.
- `Route=fx_bus_n` sends post-fader output to that bus as an exclusive send. The instrument's own
  pan is not editable there because the bus output pan places it.
- `Vel Curve` and then `Vel Scale` are the last step of every velocity an instrument plays: Link's
  steps, live presses, Arp turns, Delay and Retrig copies, Looper replays, Notes In and Notes Thru
  keys and the pad previews alike, never below 1. Each slot has its own pair, whatever its type: a
  type change keeps it, Clone copies it, and Reset and the type's Load Defaults set it back to `100`
  and `linear`.
- Synth, FM, Plucked, Drum, and Sampler use the same route/pan/bus-FX mixer path. MIDI Inst. and
  MIDI Drum emit external MIDI and never pass through audio FX.
- A MIDI Inst. sends every Link note, its Arp turns and Delay Stamp copies included, at its
  Velocity when the trigger plays the base velocity; Link's Intensity or an X/Y Velocity lane moves
  it in proportion (Velocity x velocity / 96), and its Vel Curve and Vel Scale shape it last. A Notes
  Thru key sends the velocity it was played with, through the layer's Intensity and then its Vel
  Curve and Vel Scale.
- Bus input and the Slot 1→2→3 chain are mono; a `none` slot passes through. Bus `Volume`, `Pan`,
  and delay `Spread` apply only at the final bus output stage before summing into the main mix.
- `auto_pan` moves the bus stereo output position after the slot chain.
- Global FX runs `Slot 1..N` in order on the stereo main mix after direct and bus outputs are summed,
  before global momentary FX and `Master Vol`. Global FX stays two stereo slots and is limited to
  `none | vinyl | eq | compressor | saturator | distortion | bitcrusher` for Pi Zero 2 W
  performance. A Global FX bitcrusher holds and quantizes each channel the same way the bus one does.
- `Source Tap` of an FX that listens to a source (Duck, Gate, Filter Follow, Vocoder):
  - Instrument source: `Pre` is the raw source before its fader; `Post` applies its fader, before
    instrument-target momentary FX and pan. A Play Mix mute is a fader at 0, so a muted source
    still drives a `Pre` listener and stops driving a `Post` one.
  - Bus source: `Pre` is the bus input before its fader and slot chain; `Post` applies that bus
    fader to the same pre-chain input. A bus input already includes routed instruments' faders and
    instrument-target momentary FX.
  - Both exclude the source bus's slot FX, bus-target momentary FX, spread/pan, global FX, and
    master volume.
