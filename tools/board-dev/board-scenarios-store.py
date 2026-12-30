"""Rewrites a cloned board store for one host-driven board-scenarios setup (run as root on the board).

usage: board-scenarios-store.py <store-dir> <setup>
setups:
  usb_midi        external sync on USB MIDI, Send MIDI all inst.; L1 steps a Drum on every bottom tile
                  at 1/8, L2 a MIDI Drum with two stamped tiles; no autoplay
  usb_midi_swing  usb_midi with Swing 4:5
  usb_midi_cc     usb_midi with CC1 (any channel) mapped to the Drum's Vel Scale
  usb_audio       USB Audio on, the store's own patch and Master Vol
  usb_audio_fx    usb_audio with a tape stop on master mapped to Play FX tile (3, 3)
  usb_audio_clip  USB Audio on, Master Vol 100, eight centered synth notes per step pushed past full scale
  usb_audio_hold  USB Audio on, keyboard capture allowed; L1 scans all of row 0 on slot 2, a Sampler with
                  Hold whose row-0 slot plays a sustained sample with no silent frames, looping forward
                  and routed direct (no FX tail), so its notes sound without a gap until an Off ends them
  keymap          Auto Save on, L1 a sequencer with an empty grid, keyboard capture allowed
  usb_looper      the usb_midi rig with Auto Save, Notes In on and Notes Thru off; L1 an empty 8-step 1/8
                  Looper on a Synth with Hold, tile (x, y) playing note 60 + x + 8y
  usb_notes_in    the usb_midi rig with Notes In on and Notes Thru off; slot 1 a Synth with Hold that L1, a
                  Keys layer with a tile for every note from 60 to 123, plays; L2 steps slot 5, a MIDI
                  Inst. on channel 1, on tile (0, 0), which plays note 60
  resets          Auto Save on, View on Back off, keyboard capture allowed, USB and audio outputs at
                  their factory values (so Factory System changes no device setting)
  unknown_key     System with an unknown top-level key
  unknown_runtime_key  System with an unknown key in runtimeConfig
  truncated_patch the patch cut to half its bytes
  full_card       Auto Save on, View on Back off, keyboard capture allowed
  usb_hold_trig   the usb_midi rig; only the store's Life layer (L1) without Aux bindings, Delay or Retrig,
                  Note Preview on, On none, Hold = note on and Off = note off for slot 1, a Synth with Hold,
                  seeded with a diagonal of three cells whose middle one stays lit for one step and then
                  dies with the rest
  usb_echo_midi   the usb_midi rig; slot 1 a MIDI Inst. on channel 1 with its Gate at 150 ms, Notes In on; L2 steps
                  C4 on it every 1/16 (all of row 0 plays note 60), and L1, a Keys layer, plays it too, so an
                  echo that gets through sounds again
  usb_echo_synth  usb_echo_midi with slot 1 a Synth instead, mirrored by Send MIDI all inst.
  usb_two_layers_l1  the usb_midi rig; slot 1 a Synth with Hold, mirrored by Send MIDI all inst.; L1 scans
                  row 0 columns 0-3 and L2 columns 2-5 on slot 1, every tile playing note 60; L1 selected
  usb_two_layers_l2  usb_two_layers_l1 with L2 selected
  tempo_mod       the store's own patch with Auto Save on, internal clock with Clock Out on USB MIDI,
                  Link LFO 1 on BPM (1/4, depth 75%) and CC1 (any channel) on BPM
  presets         Auto Save on, View on Back off, keyboard capture allowed; presets A and AB, the
                  store's patch with I1 Gate 301 and 302 ms (BPM would also move the
                  tempo-synced delay times the runtime derives from it)
"""
import json
import os
import sys
from pathlib import Path

MIDI_DRUM_TILES = [(0, 1, 38), (4, 1, 42)]
MIDI_DRUM_MS = 150
VEL_SCALE = {"invert": False, "key": "instruments.0.velocityScalePct", "kind": "number", "label": "Vel Scale",
             "max": 200, "min": 0, "step": 1}
# config/defaults/base.json's USB and audio output settings, the ones Factory System writes.
FACTORY_DEVICE = {"usb": {"dataRole": "gadget", "midiOutEnabled": False},
                  "audioOutputs": {"dac": True, "hdmi": False, "usb": False}}
BPM = {"invert": False, "key": "transport.bpm", "kind": "number", "label": "BPM", "max": 240, "min": 40, "step": 1}
# Sustained and free of exact-zero runs, unlike the factory kick (20 ms of leading silence on every
# retrigger), so usb_audio_hold's dropout check sees only real gaps in the stream.
HOLD_SAMPLE = "samples/FX/guitar-fx/a-harm.wav"
TAPE_STOP = {"fxType": "tape_stop", "params": {"startMs": 300, "stopMs": 200}, "targetKey": "master"}


def none_layer(layer):
    layer["build"] = {"behaviorId": "none", "seeded": False}
    layer["name"] = "none"


def sequencer(layer, slot, tiles):
    none_layer(layer)
    layer["build"].update(behaviorId="sequencer", sequencer={}, stepRate="1/8",
                          savedState={"tiles": [(i % 8, i // 8) in tiles for i in range(64)], "width": 8, "height": 8})
    layer["name"] = "sequencer"
    link = layer["link"]
    link.update(notePreview=True, scanAxis="columns", scanDirection="forward",
                scanMode="scanning", scanSections=1, scanUnit="1/8", triggerProbabilityMode="full",
                triggerProbabilityMap=["full"] * 64, delayStampTiles=[0] * 64)
    # A scan plays the On, Hold and Off rows: dark to lit fires On, lit to lit Hold, so Hold = note on
    # sounds every lit step.
    actions = {"activate": "note_on", "deactivate": "note_off", "stable": "note_on"}
    link["mapping"] = {event: {"action": action, "slot": slot}
                       for event, action in actions.items()}


def chromatic(layer):
    """Tile (x, y) plays note 60 + x + 8y."""
    link = layer["link"]
    link["pitch"].update(root="C", scale="chromatic", startingNote=60, lowestNote=0, highestNote=127)
    link["pitch"].update(xSteps=1, ySteps=8)


def keys(layer, slot):
    """Every key of channel 1's keyboard strikes its tile at once."""
    sequencer(layer, slot, set())
    del layer["build"]["sequencer"], layer["build"]["savedState"]
    layer["build"].update(behaviorId="keys", keys={"quantize": "immediate"})
    layer["link"].update(scanMode="none")
    layer["link"]["mapping"]["stable"]["action"] = "none"
    chromatic(layer)
    layer["name"] = "keys"


def looper(layer, slot, length):
    sequencer(layer, slot, set())
    config = {"lengthSteps": length, "mode": "overdub"}
    del layer["build"]["sequencer"]
    layer["build"].update(behaviorId="looper", looper=config,
                          savedState=dict(config, steps=[[] for _ in range(length)]))
    layer["link"].update(notePreview=True, scanMode="none")
    layer["name"] = "looper"


def midi_rig(config):
    config["midi"].update(enabled=True, syncMode="external", clockOutEnabled=False,
                          respondToStartStop=True, sendInstruments="all")
    config["usb"]["midiOutEnabled"] = True


def play_as(instrument, kind, name, block, settings):
    """A store keeps only the block of the type an instrument plays, so this brings the whole block."""
    instrument.update(type=kind, name=name, autoName=True)
    instrument[block] = settings


def midi_inst(instrument):
    play_as(instrument, "midi", "MIDI", "midi", {"enabled": True, "channel": 1, "velocity": 100})


def allow_keyboard(config):
    """board-keys.py types on a uinput keyboard: off the terminal HDMI mode, and on the Raspberry over Bluetooth."""
    if config["hdmi"]["mode"] == "terminal":
        config["hdmi"]["mode"] = "live-grid"
    config["bluetooth"]["enabled"] = True


def patch_layers(music, layers):
    for index, layer in enumerate(music["layers"]):
        if index in layers:
            sequencer(layer, *layers[index])
        else:
            none_layer(layer)
    music.update(activeBehavior="sequencer", activeLayerIndex=0)


def main():
    store, setup = Path(sys.argv[1]), sys.argv[2]
    system = json.loads((store / "system.json").read_text())
    patch = json.loads((store / "default.patch.json").read_text())
    config, music = system["runtimeConfig"], patch["runtimeConfig"]
    config.update(autoSaveDefault=False, dimTimerSeconds=0, screenSleepSeconds=0)
    instruments = music["instruments"]
    if setup.startswith("usb_midi"):
        midi_rig(config)
        patch_layers(music, {0: (0, {(x, 0) for x in range(8)}), 1: (7, {(x, y) for x, y, _ in MIDI_DRUM_TILES})})
        drum = next((i["drum"] for i in instruments if i["type"] == "drum"), None)
        if drum is None:
            sys.exit("usb_midi needs a Drum in the store's patch")
        play_as(instruments[0], "drum", "Drum", "drum", dict(
            drum, assignments=[{"x": x, "y": 0, "voice": 0} for x in range(8)]))
        play_as(instruments[7], "midi_drum", "MIDI Drum", "midiDrum", {
            "enabled": True, "channel": 10, "gateMode": "ms", "gateMs": MIDI_DRUM_MS, "gateNote": "1/8",
            "tileNote": 36, "tileVelocity": 100,
            "assignments": [{"x": x, "y": y, "note": note, "velocity": 100} for x, y, note in MIDI_DRUM_TILES]})
        music["transport"].update(swingA=4, swingB=5 if setup == "usb_midi_swing" else 4)
        if setup == "usb_midi_cc":
            music["midiCcMappings"][0].update(cc=1, channel=0, target=VEL_SCALE)
    elif setup.startswith("usb_audio"):
        config["audioOutputs"]["usb"] = True
        if setup == "usb_audio_fx":
            allow_keyboard(config)
            music["playFx"]["assignments"] = [{"config": TAPE_STOP, "x": 3, "y": 3}]
        if setup == "usb_audio_hold":
            allow_keyboard(config)
            patch_layers(music, {0: (1, {(x, 0) for x in range(8)})})
            instruments[1]["noteBehavior"] = "hold"
            instruments[1]["mixer"]["route"] = "direct"
            sample = instruments[1]["sample"]
            row = {a["sampleSlot"] for a in sample["assignments"] if a["y"] == 0}
            if len(row) != 1:
                sys.exit("usb_audio_hold needs the store's Sampler to play one slot on row 0")
            sample["slots"][row.pop()].update(path=HOLD_SAMPLE, loop="forward", startPct=0, loopStartPct=0,
                                              loopEndPct=100)
        if setup == "usb_audio_clip":
            allow_keyboard(config)
            config["masterVolume"] = 100
            patch_layers(music, {0: (0, {(x, y) for x in range(8) for y in range(8)})})
            instruments[0].update(type="synth", name="Synth", autoName=True, noteBehavior="oneshot")
            synth = instruments[0]["synth"]
            synth["amp"]["gainPct"] = 100
            synth["ampEnv"].update(attackMs=5, sustainPct=100)
            synth["filter"].update(cutoffHz=20000, resonance=0)
            synth["osc1"].update(waveform="saw", octave=0, detuneCents=0, levelPct=100)
            synth["osc2"].update(waveform="square", octave=0, detuneCents=0, levelPct=100)
            synth["filter"].update(envAmountPct=0, keyTrackingPct=0)
            for lfo in music["linkLfos"]:
                lfo["enabled"] = False
            mixer = instruments[0]["mixer"]
            mixer.update(route="direct", volume=100)
            mixer["pan" if "pan" in mixer else "panPos"] = 16
            # The engine keeps eight full voices near -6 dBFS, so 12 dB of compressor makeup at ratio 1 drives it
            # to about 2x full scale; Master Vol 20 brings it back to about -8 dBFS.
            slots = music["mixer"]["master"]["slots"]
            slots[:] = [{"compressor": {"attackMs": 36, "makeupDb": 12, "mixPct": 100, "ratio": 1, "releaseMs": 100,
                                    "thresholdDb": 0}, "type": "compressor"}] + [{"type": "none"}] * (len(slots) - 1)
            instruments[0].update(velocityScalePct=200)
    elif setup in ("usb_looper", "usb_notes_in"):
        midi_rig(config)
        config["midi"].update(notesIn=True, notesThru=False)
        instruments[0].update(type="synth", name="Synth", autoName=True, noteBehavior="hold")
        if setup == "usb_looper":
            config["autoSaveDefault"] = True
            patch_layers(music, {})
            looper(music["layers"][0], 0, 8)
            chromatic(music["layers"][0])
            music["activeBehavior"] = "looper"
        else:
            # Channel 1 is L1's: its keys play the Synth while L2 steps the MIDI Inst.
            patch_layers(music, {1: (4, {(0, 0)})})
            keys(music["layers"][0], 0)
            music["activeBehavior"] = "keys"
            chromatic(music["layers"][1])
            midi_inst(instruments[4])
    elif setup == "usb_hold_trig":
        midi_rig(config)
        life = json.loads(json.dumps(music["layers"][0]))
        if life["build"]["behaviorId"] != "life":
            sys.exit("usb_hold_trig needs the store's L1 to be Life")
        patch_layers(music, {})
        music["layers"][0] = life
        music.update(activeBehavior="life", activeLayerIndex=0)
        instruments[0].update(type="synth", name="Synth", autoName=True, noteBehavior="hold")
        # The factory L1's: no X/Y slot mod retunes Life, and no Delay or Retrig on any row or tile.
        life["paramMods"] = {"x": [None, None], "y": [None, None]}
        life["link"].update(notePreview=True, delayStampTiles=[0] * 64,
                            delayStamps=[{"delay": "0", "retriggerCount": 0} for _ in range(4)])
        for row in life["link"]["mapping"].values():
            row.pop("delay", None)
            row.pop("retriggerCount", None)
        life["link"]["mapping"]["activate"].update(action="none", slot=0)
        life["link"]["mapping"]["stable"].update(action="note_on", slot=0)
        life["link"]["mapping"]["deactivate"].update(action="note_off", slot=0)
        life["build"]["savedState"].update(cells=[i in (18, 27, 36) for i in range(64)], triggerTypes=["none"] * 64,
                                           gliderSpawnInterval=0, randomCellsPerTick=0)
    elif setup in ("usb_echo_midi", "usb_echo_synth"):
        midi_rig(config)
        config["midi"]["notesIn"] = True
        config["midi"]["notesThru"] = setup == "usb_echo_midi"
        patch_layers(music, {1: (0, {(x, 0) for x in range(8)})})
        keys(music["layers"][0], 0)
        music["activeBehavior"] = "keys"
        layer = music["layers"][1]
        layer["build"]["stepRate"] = "1/16"
        chromatic(layer)
        layer["link"].update(scanUnit="1/16")
        instruments[0].update(gateMode="ms", gateMs=150)
        layer["link"]["pitch"]["xSteps"] = 0
        if setup == "usb_echo_midi":
            midi_inst(instruments[0])
        else:
            instruments[0].update(type="synth", name="Synth", autoName=True, noteBehavior="oneshot")
    elif setup.startswith("usb_two_layers"):
        midi_rig(config)
        instruments[0].update(type="synth", name="Synth", autoName=True, noteBehavior="hold")
        patch_layers(music, {0: (0, {(x, 0) for x in range(4)}), 1: (0, {(x, 0) for x in range(2, 6)})})
        for layer in music["layers"][:2]:
            chromatic(layer)
            layer["link"]["pitch"]["xSteps"] = 0
        music["activeLayerIndex"] = 0 if setup.endswith("l1") else 1
    elif setup == "tempo_mod":
        config.update(autoSaveDefault=True, perfViewOnBack=False)
        allow_keyboard(config)
        config["midi"].update(enabled=True, syncMode="internal", clockOutEnabled=True,
                              respondToStartStop=False)
        config["usb"]["midiOutEnabled"] = True
        music["linkLfos"][0].update(enabled=True, period="1/4", depthPct=75, target=BPM)
        music["midiCcMappings"][0].update(cc=1, channel=0, target=BPM)
    elif setup == "presets":
        # Back on the home page would toggle the performance view, so how many Back presses reach the
        # home page would depend on the menu depth each step ends at.
        config.update(autoSaveDefault=True, perfViewOnBack=False)
        allow_keyboard(config)
        owner = os.stat(store)
        (store / "patches").mkdir(exist_ok=True)
        os.chown(store / "patches", owner.st_uid, owner.st_gid)
        for name, note_length in (("A", 301), ("AB", 302)):
            preset = json.loads(json.dumps(patch))
            preset["runtimeConfig"]["instruments"][0]["gateMs"] = note_length
            path = store / "patches" / f"{name}.json"
            path.write_text(json.dumps(preset, separators=(",", ":")))
            os.chown(path, owner.st_uid, owner.st_gid)
    elif setup in ("resets", "unknown_key", "unknown_runtime_key", "truncated_patch", "full_card"):
        allow_keyboard(config)
        config.update(autoSaveDefault=setup in ("resets", "full_card"), perfViewOnBack=False)
        if setup == "resets":
            config.update(json.loads(json.dumps(FACTORY_DEVICE)))
        if setup == "unknown_key":
            system["fromTheFuture"] = True
        if setup == "unknown_runtime_key":
            config["fromTheFuture"] = True
    elif setup == "keymap":
        config["autoSaveDefault"] = True
        allow_keyboard(config)
        patch_layers(music, {0: (0, set())})
    else:
        sys.exit(f"unknown setup {setup}")
    (store / "system.json").write_text(json.dumps(system, separators=(",", ":")))
    text = json.dumps(patch, separators=(",", ":"))
    (store / "default.patch.json").write_text(text[: len(text) // 2] if setup == "truncated_patch" else text)


main()
