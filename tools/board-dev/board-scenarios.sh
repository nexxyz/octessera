#!/usr/bin/env bash
# On-device scenario suite for one board, for what desktop e2e, golden tests, board-check and the
# timing smoke cannot see: cold boot to playable, save/restore through real menu input, an
# Audio+Video recording, OLED sleep/wake and brightness on the SPI bus, and a 10-minute mixed-load
# soak. Run it before image builds and releases.
#
#   tools/board-dev/board-scenarios.sh rpi pi@<PI_HOST> [scenario ...]
#   tools/board-dev/board-scenarios.sh opi octessera@<ORANGE_HOST> [scenario ...]
# Scenarios: boot save_restore recording oled soak keymap presets stop_save show_mode update_fail fuzz
# resets bad_stores full_card usb_midi usb_midi_cc usb_looper usb_notes_in usb_hold_trig usb_echo_repeat
# usb_two_layers tempo_mod usb_audio usb_audio_fx usb_audio_hold (default: all). boot really reboots
# the board and only reads the live service; the others run detached on a cloned store. The usb_ ones
# and tempo_mod are driven from this host over the board's USB connection (host_usb_midi.py,
# host_usb_midi_echo.py, host_usb_midi_layers.py, host_usb_audio.py) and use SSH only between their
# measurements; the rest use none until they end.
# Results and evidence land in target/board-scenarios/<board>-<stamp>/, PASS/VOID/FAIL lines and their
# totals in summary.txt.
set -euo pipefail
board=${1:?board: rpi or opi} target=${2:?target: user@host}
shift 2
[[ "$board" == rpi || "$board" == opi ]] || { echo "board must be rpi or opi" >&2; exit 2; }
scenarios=("$@")
[ ${#scenarios[@]} -gt 0 ] || scenarios=(boot save_restore recording oled soak keymap presets stop_save show_mode update_fail fuzz resets bad_stores full_card usb_midi
  usb_midi_cc usb_looper usb_notes_in usb_hold_trig usb_echo_repeat usb_two_layers tempo_mod usb_audio usb_audio_fx usb_audio_hold)
soak_seconds=${OCTESSERA_SCENARIO_SOAK_SECONDS:-1500}
cd "$(git rev-parse --show-toplevel)"
port=Raspberry
[ "$board" = opi ] && port=Orange
remote() { powershell.exe -NoProfile -ExecutionPolicy Bypass -File tools/board-dev/with-board-ssh.ps1 "$1" -Board "$board" -Target "$target" "${@:2}"; }
local_path() { if command -v cygpath >/dev/null; then cygpath -w "$1"; else printf '%s' "$1"; fi; }
out="target/board-scenarios/$board-$(date +%Y%m%d-%H%M%S)"
root="/tmp/octessera-scenarios-$(date +%s)"
mkdir -p "$out"
upload() {
  remote ssh "mkdir -m 755 $root"
  for file in board-scenarios-payload.sh board-scenarios-system.sh board-scenarios-stores.sh board-keys.py \
    board-scenarios-store.py board-scenarios-state.py; do
    remote scp "$(local_path "tools/board-dev/$file")" "$target:$root/$file" >/dev/null
  done
  remote scp "$(local_path tools/device-update/octessera-update)" "$target:$root/octessera-update" >/dev/null
}
fetch() {
  for file in "$@"; do
    remote scp "$target:$root/$file" "$(local_path "$out/$file")" >/dev/null 2>&1 || echo "not fetched: $file" >> "$out/fetch.log"
  done
  remote ssh "rm -rf $root"
}
# Waits for a detached payload, appends its logs to the run's logs and fetches its evidence.
collect() {
  for _ in $(seq 1 30); do remote ssh "test -f $root/done" && break; sleep 20; done
  remote ssh "test -f $root/done" || { echo "payload still running; $root left on the board" >&2; exit 1; }
  for log in host.log marks.log journal.log; do
    remote scp "$target:$root/$log" "$(local_path "$out/part.log")" >/dev/null 2>&1 && cat "$out/part.log" >> "$out/$log"
  done
  rm -f "$out/part.log"
  fetch "$@"
}
await_gate() {
  for _ in $(seq 1 60); do remote ssh "test -e $root/$1.ready" && return 0; sleep 5; done
  echo "gate $1 never opened" >&2
  return 1
}
open_gate() { remote ssh "touch $root/$1.go"; }

run=()
wait=30
for scenario in "${scenarios[@]}"; do
  case $scenario in
    boot) ;;
    save_restore) run+=("$scenario"); wait=$((wait + 150)) ;;
    recording) run+=("$scenario"); wait=$((wait + 75)) ;;
    oled) run+=("$scenario"); wait=$((wait + 120)) ;;
    soak) run+=("$scenario"); wait=$((wait + soak_seconds + 60)) ;;
    keymap) run+=("$scenario"); wait=$((wait + 45)) ;;
    presets) run+=("$scenario"); wait=$((wait + 90)) ;;
    stop_save) run+=("$scenario"); wait=$((wait + 75)) ;;
    show_mode) run+=("$scenario"); wait=$((wait + 180)) ;;
    update_fail) run+=("$scenario"); wait=$((wait + 330)) ;;
    fuzz) run+=("$scenario"); wait=$((wait + 340)) ;;
    resets) run+=("$scenario"); wait=$((wait + 120)) ;;
    bad_stores) run+=("$scenario"); wait=$((wait + 150)) ;;
    full_card) run+=("$scenario"); wait=$((wait + 120)) ;;
    usb_midi | usb_midi_cc | usb_looper | usb_notes_in | usb_hold_trig | usb_echo_repeat | usb_two_layers | tempo_mod | usb_audio | \
      usb_audio_fx | usb_audio_hold) ;;
    *) echo "unknown scenario: $scenario" >&2; exit 2 ;;
  esac
done

if [[ " ${scenarios[*]} " == *" boot "* ]]; then
  live=/home/pi/presets
  [ "$board" = opi ] && live=/var/lib/octessera/presets
  remote ssh "sudo -n find $live -type f -exec sha256sum {} + | sort -k2" > "$out/live-hashes-before.log"
  remote ssh "sudo -n systemctl reboot" || true
  echo "rebooting $board; no SSH for 90 s"
  sleep 90
  for _ in $(seq 1 30); do remote ssh "systemctl is-active --quiet octessera.service" && break; sleep 10; done
  sleep 10
  upload
  remote ssh "bash $root/board-scenarios-payload.sh $board $root boot"
  fetch boot-host.log ready.json boot-journal.log boot-service.json failed-units.log live-hashes.log
fi

if [ ${#run[@]} -gt 0 ]; then
  upload
  remote ssh "setsid nohup taskset -c 0 bash $root/board-scenarios-payload.sh $board $root run $soak_seconds ${run[*]} > $root/host.log 2>&1 < /dev/null &"
  echo "${run[*]}" >> "$out/launches.log"
  echo "running ${run[*]} on $board; no SSH for ${wait}s"
  sleep "$wait"
  collect save-before-system.json save-before-patch.json save-edited-system.json save-edited-patch.json \
    save-restarted-system.json save-restarted-patch.json save-runtime-system.json save-runtime-patch.json \
    oled-before-system.json oled-trace.txt soak-proc.log recording.avi keymap-patch.json presets.log presets-diff.log \
    stop-before-system.json stop-before-patch.json stop-saved-system.json stop-saved-patch.json stop.log \
    stop-recording.media show.log show-journal.log update.log fuzz.log stores.log poll.log resets-factory-patch.json
fi

for scenario in usb_midi usb_midi_cc usb_looper usb_notes_in usb_hold_trig usb_echo_repeat usb_two_layers tempo_mod usb_audio \
  usb_audio_fx usb_audio_hold; do
  [[ " ${scenarios[*]} " == *" $scenario "* ]] || continue
  upload
  remote ssh "setsid nohup taskset -c 0 bash $root/board-scenarios-payload.sh $board $root run 0 $scenario > $root/host.log 2>&1 < /dev/null &"
  echo "$scenario" >> "$out/launches.log"
  if [ "$scenario" = usb_midi ]; then
    for phase in straight swing; do
      gate=usb_midi
      [ "$phase" = swing ] && gate=usb_midi_swing
      await_gate "$gate" && { python tools/board-dev/host_usb_midi.py "$port" "$phase" "$out/usb-midi-$phase.json" || true; }
      open_gate "$gate"
    done
    collect
  elif [ "$scenario" = usb_echo_repeat ]; then
    for kind in midi synth; do
      await_gate "usb_echo_$kind" && { python tools/board-dev/host_usb_midi_echo.py "$port" "$kind" "$out/usb-midi-echo_$kind.json" || true; }
      open_gate "usb_echo_$kind"
    done
    collect
  elif [ "$scenario" = usb_two_layers ]; then
    for selected in l1 l2; do
      await_gate "usb_two_layers_$selected" && { python tools/board-dev/host_usb_midi_layers.py "$port" "$selected" "$out/usb-midi-two_layers_$selected.json" || true; }
      open_gate "usb_two_layers_$selected"
    done
    collect
  elif [[ " usb_midi_cc usb_looper usb_notes_in usb_hold_trig tempo_mod " == *" $scenario "* ]]; then
    phase=${scenario#usb_}
    phase=${phase#midi_}
    await_gate "$scenario" && { python tools/board-dev/host_usb_midi.py "$port" "$phase" "$out/usb-midi-$phase.json" || true; }
    open_gate "$scenario"
    collect looper-patch.json tempo-system.json tempo-patch.json
  elif [ "$scenario" = usb_audio_hold ]; then
    await_gate usb_audio_hold && open_gate usb_audio_hold && { date +%s.%N > "$out/usb-audio-hold.opened"
      python tools/board-dev/host_usb_audio.py 24 "$out/usb-audio-hold" hold || true; }
    collect
  elif [ "$scenario" = usb_audio_fx ]; then
    await_gate usb_audio_fx && open_gate usb_audio_fx && { python tools/board-dev/host_usb_audio.py 32 "$out/usb-audio-fx" fx || true; }
    collect
  else
    await_gate usb_audio && { python tools/board-dev/host_usb_audio.py 90 "$out/usb-audio-level" \
      "target/board-scenarios/usb-audio-baseline-$board.json" || true; }
    open_gate usb_audio
    await_gate usb_audio_clip && open_gate usb_audio_clip && { python tools/board-dev/host_usb_audio.py 45 "$out/usb-audio-clip" || true; }
    collect clip.avi
  fi
done

# Every payload run ends with a restore line; the restore check reads them all.
checks=("${scenarios[@]}")
[[ " ${scenarios[*]} " == " boot " ]] || checks+=(restore)
# Exits non-zero on any FAIL or VOID: a VOID run judged nothing, so rerun it.
python tools/board-dev/board-scenarios-check.py "$board" "$out" "${checks[@]}" | tee "$out/summary.txt"
