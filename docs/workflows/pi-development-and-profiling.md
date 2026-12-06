# Pi development and profiling

This page covers host-only Pi builds and board profiling. It does not replace
the ordered Orange bring-up procedure or the [deployment runbook](deployment.md).

Canonical board IDs are `raspberry-pi-zero-2w` and `orange-pi-zero-2w`; their
images, pinouts, port roles, and deployment adapters are not interchangeable.
See [`../board-profiles.md`](../board-profiles.md) for feature owners and
supported board IDs.

## Builds without hardware

Host-stub Pi app build:

```bash
cargo build -p octessera-pi
```

Hardware HAL target check when the Rust target is installed:

```bash
cargo check --target aarch64-unknown-linux-gnu -p octessera-hal --features raspberry-pi-zero-2w
```

There are two cross-builders:

- `tools/pi/build-rpi-opi-cross.ps1` builds `octessera-pi` for either board
  (`-BoardProfile`, default Raspberry) into `target/pi-cross/` or `-OutDir`.
  Raspberry deploys use it.
- `tools/orange-pi/build-opi-cross.ps1` is WSL Docker-only and writes the Orange
  `octessera-pi` under `target/orange-pi-cross/`.
  Orange deploys use its `-Profile release` output.

```powershell
./tools/orange-pi/build-opi-cross.ps1 -Binary octessera-pi -Profile release
./tools/orange-pi/test-build-opi-cross.ps1
```

The Orange builder never contacts a board. Cargo and rustup caches live in
persistent named Docker volumes, and `-DryRun` prints the command without
starting Docker. It builds a local Orange `octessera-pi` development binary,
not a production image or its `production-runtime` bundle.

Both boards are Cortex-A53, which can load a wrong value after an ADRP at a
page's last 8 bytes followed by certain loads and stores (erratum 843419). GNU
ld 2.40 left one such sequence unpatched, and the Raspberry segfaulted at
startup. `.cargo/config.toml` therefore links every `aarch64-unknown-linux-gnu`
binary with lld and `--fix-cortex-a53-843419`. Both cross-builders, CI, and the
release runtime jobs then run `tools/quality/check_a53_erratum_843419.py` on
the linked binary, which fails with the address of any unpatched sequence. A
build anywhere else (for example on a board) needs `lld` installed and should
run the same check before the binary is deployed.

## Pi UI and audio profiling

Pi UI/render profiling is quiet by default. Enable summaries with
`OCTESSERA_PI_UI_PROFILE=1` or `--profile-ui`, through an `octessera.service`
drop-in (`Environment=OCTESSERA_PI_UI_PROFILE=1`). Summaries include loop cadence, runtime tick lateness/advance, render overruns, snapshot/config sync, hardware polling, and LED/NeoKey/OLED phase timings.

The binary starts only through the boot OLED handoff and refuses to start
without `OCTESSERA_OLED_BOOT_HANDOFF=v1`. A run outside the service works only
once the service has run this boot and is stopped: it takes the OLED over from
the handoff state in `/run/octessera-boot` that the stopped service left behind,
without waiting for the boot splash. That directory's owner and mode checks mean
it must run as the service user (`pi` on the Raspberry, `octessera-runtime` on
the Orange) with the unit's environment. `tools/pi/board-timing-smoke.sh` starts
its candidate that way, through `systemd-run`.

The offline DSP profile (`--profile-dsp`), the Aux timing study, and the
Raspberry hardware noise test (`--hardware-noise-test`) live only in the
instrumented `profiling` build; production images and fast deploys leave them
out and refuse those flags. Build one with
`./tools/pi/build-rpi-opi-cross.ps1 -Profiling` (writes
`target/pi-cross-diagnostics/profiling/octessera-pi`) or, on the Orange,
`./tools/orange-pi/build-opi-cross.ps1 -Binary octessera-pi -Profile release -Profiling`
(`target/orange-pi-cross-diagnostics/profiling/`), and copy it to the board.
Run the DSP profile by hand with the service stopped:
`sudo systemctl stop octessera.service`, then `<binary> --profile-dsp`, then
start the service again. `OCTESSERA_PI_PROFILE_MODE=fx-limits` or `soak`
selects the FX budget or soak profile, and `OCTESSERA_AUDIO_RENDER_QUANTUM_FRAMES`
tries an alternate render quantum. For rhythmic timing on the real loop, use the
shared-path timing smoke below; PC-side probes do not measure hardware audio
timing. The 10-minute `board-timing-smoke.sh` runs the production binary; only
its Aux study and load ramp need the profiling build.

## Shared-path timing smoke

Changes to shared audio processing or musical-event emission (bus-FX routing,
general parameter modulation, transport, event dispatch) need a short on-device
smoke on both boards. `tools/pi/board-timing-smoke.sh` plays the board's default
patch with a candidate binary from a cloned store, OLED awake, for 10 minutes by
default (an optional fourth argument sets the seconds). It runs detached on the
board, so no SSH traffic disturbs the measurement. Afterwards it restores the
installed service, checks that the original presets are unchanged, and prints
underruns, pulse cadence, and runtime lateness (the last 5 s window), plus the
whole-run maxima `runtime_late_wholerun_max` and `loop_gap_wholerun_max` and the
count of windows over the limit (a window is 5 s, numbered from 1). The smoke fails with a `FAILED: runtime loop
stall` line when the whole-run `runtime_late` max exceeds
`runtime_late_limit_us` (1000 us, at the top of the script; baselines on both
boards are 260-520 us, real stalls 1.6-7.5 ms). Harness processes (payloads,
pollers, key drivers, samplers) must never run on the DSP worker cores 2–3:
the smoke and the scenario payloads run on CPU 0, because polling on 2–3
preempts a worker and shows up as missed Capacity quanta.

```bash
tools/pi/board-timing-smoke.sh rpi "$PiTarget" target/pi-cross/octessera-pi
tools/pi/board-timing-smoke.sh opi "$OrangeTarget" target/orange-pi-cross/octessera-pi
```

Either Orange cross-build output works here. Logs land in
`target/board-timing-smoke/`. Run one board at a time, and compare with a smoke
of the previous build under the same conditions. Do not call a shared-path
change qualified if underruns appear, pulses batch (`max_pulses` above 1), or
cadence drifts from 240-241 dispatches per 5 s. It works on clean production
images.

An individual new instrument or Build behavior can use focused tests and its
own on-device profile unless it changes one of those shared paths. PC-only or
DSP-only results would not have caught a Playing display/control stall, which
is the whole reason this smoke exists.

### Aux/autosave and load studies

The smoke passes extra `OCTESSERA_TIMING_*=value` arguments (after the seconds)
to the candidate, and its cloned store is a valid study store, so the same
script runs the two opt-in studies on either board. Both need a `-Profiling`
candidate; a production binary refuses to start with them:

```bash
# Aux timing: scripted Cutoff turns through the real menu, then an automatic save.
tools/pi/board-timing-smoke.sh rpi "$PiTarget" target/pi-cross-diagnostics/profiling/octessera-pi 60   OCTESSERA_TIMING_AUTOAUX=1 OCTESSERA_TIMING_KEEP_AWAKE=1
# Load ramp (profiling build only): held notes from 8 to 64 in steps of 8, 20 seconds each.
tools/pi/board-timing-smoke.sh opi "$OrangeTarget" target/orange-pi-cross-diagnostics/profiling/octessera-pi 600   OCTESSERA_TIMING_LOAD=8,8,64,20
```

Raspberry and Orange share one Aux timing driver and one report format; only
the `raspberry-autoaux`/`orange-autoaux` prefix differs. The candidate turns
Auto Save on in the clone through the Saves menu, so the final edit has a due
save, and the report line carries that save's revision and timing. The smoke
prints the report line at the end, and the original presets stay untouched.

`OCTESSERA_TIMING_SEQUENCED_DELAY_US=<microseconds>` (also `-Profiling` only)
replaces the sequenced-output delay the board derives from its audio profile, to
find the smallest delay that still logs no `late timed events`.

`OCTESSERA_TIMING_LOAD=start,step,max,seconds` needs a `-Profiling` candidate;
a production binary refuses to start with it. It ramps held 2-second
notes across Synth, Pluck, and FM through the host musical-event path on top of
the loaded patch, logging one `timing-load step=...` line per step. Every ~0.7 s
it also presses grid tile (0,0) through the real input dispatch and reports
`probe_wait` (arrival to dispatch) and `probe_dispatch_to_audio` (dispatch to
the note reaching the audio service). The smoke clones the board's own patch,
so set it up on the board first and put it back afterwards: a Keys layer with
Link events enabled on the active layer (or the probe reports `probe_silent`),
and Voice Stealing `none`, so stealing does not hide the limit. On any other active layer the probe
press changes the patch (on Life it toggles tile (0,0) and soon breaks the oscillator, so the
background load drops at a random point); for an underrun-only capacity comparison of the unchanged
patch, add `OCTESSERA_TIMING_LOAD_PROBE=0` to skip the probe presses. Correlate the step lines with `underrun occurred` lines and the
`pi-ui-profile` windows in the journal. Add
`OCTESSERA_TIMING_RECORD=1` to run the same study while an Audio+Video take
records (up to 120 minutes) into the board's screen-recordings folder; delete
the take afterwards.

Run boards one at a time when comparing underrun counts, and keep the study
host quiet: a shell loop that spawns processes every second on the board shows
up as rare extra underruns. Sampling over SSH with `sudo` is not quiet either:
each `sudo` wakes D-Bus and systemd, and over a long soak a 20-second sampler
roughly tripled the Raspberry's underrun count and turned a clean Orange into
one that clicked every few minutes. Judge long runs only with sampling off.

### Underrun causes found so far

These are fixed in the images, on both boards unless an entry names one; each
entry says what to look for if it comes back.

- **Ordinary tasks on the audio cores.** Symptom: underruns or missed DSP
  quanta while the system looks idle. The callback runs on CPU 1 and the DSP
  workers on cores 2 and 3, and the kernel's fair server lets an ordinary task
  that wakes there take a core for a few milliseconds even against real-time
  threads. Traces caught the network-health job, D-Bus, cron, NetworkManager's
  dispatcher on every DHCP renewal, `armbian-truncate-logs` with journald
  logging it, `bluetoothd` and D-Bus answering the Bluetooth status poll,
  `avahi-daemon`, and `systemd-udevd` hotplug workers. Fix: both images keep
  every system daemon, the login and SSH sessions (`user.slice`, `getty@`) and
  systemd itself on CPU 0 through `10-octessera-background.conf` drop-ins with
  `AllowedCPUs=0`; `tools/armbian-image/test-daemon-cpu-fence.sh` pins the
  list. NetworkManager and wpa_supplicant are the exception and run on every
  core: fenced to CPU 0, the Raspberry's Wi-Fi failed its scheduled scans
  (`Failed to initiate sched scan`) and dropped 177 times in about 33 hours,
  with outages of hours; on every core it held for 10 hours without one.
  `init.scope` keeps no persistent drop-ins, so the Raspberry's
  `octessera-performance-governor.service` and the Orange's `octessera.service`
  set it at every start. bluealsa stays on cores 2 and 3 at `Nice=10`, below
  the DSP workers. The work is rarer too: the Bluetooth worker sleeps until
  BlueZ signals a change, the Raspberry network-health job runs every 10
  minutes and Live Show Mode stops it, and avahi answers over IPv4 only,
  without the workstation record or wide-area browsing. Look for: the callback
  switched out while still runnable (`prev_state=R`) on CPU 1, or, with `audio
  quantum missed its deadline` lines, a non-worker task between a worker's
  `sched_wakeup` and its `sched_switch` on CPU 2 or 3.
- **Unbound kernel workers.** Symptom: underruns during long recordings;
  writeback slices preempted the Raspberry callback, and one held the Orange's
  CPU 1 for about 2 ms with preemption off. Fix: unbound workers stay off the
  audio core (`/sys/devices/virtual/workqueue/cpumask` = `d`, set by the
  Raspberry's governor unit and the Orange's
  `/etc/tmpfiles.d/octessera-audio.conf`). Look for: writeback workers on
  CPU 1, and `audio block overran: ...` lines, which log render blocks that
  took longer than their audio with their event and voice counts.
- **Runtime lateness** (`runtime_late`). Symptom: sub-millisecond, not
  audible; a CPU 0 trace with scheduler, IRQ and hrtimer events showed about
  50 µs of timer slack on every wakeup and `avahi-daemon` and `polkitd` waits
  of up to about 0.7 ms on the Raspberry. Fix: the app sets its timer slack to
  1 ns at startup, the Raspberry runs avahi and polkitd at `Nice=10` on CPU 0
  (moving them to cores 2 and 3 was tried and reverted, because the DSP workers
  suffered more), and the store worker runs at nice 10 so the rolling backup
  does not hold dispatches off. Look for: the same CPU 0 trace.
- **Daemon bursts on CPU 0.** Symptom: the runtime thread delayed by 4 to 10
  ms, so timed MIDI and note events came out late; the sources were
  `systemd-tmpfiles-clean`, a daemon reload, the kernel's HDMI probe and udev.
  Fix: the runtime thread raises itself to `SCHED_FIFO` 1 on CPU 0 just before
  its loop starts. FIFO 1 is the lowest realtime priority, below both boards'
  `ksoftirqd` threads (2), the MIDI threads (50), the mirror callback (60) and
  the IRQ threads (50). Reset-on-fork starts every thread or process it spawns
  at `SCHED_OTHER` nice 0, not the service's `Nice=-10`. Look for: the startup
  line `runtime thread scheduling qualified: cpu=0 policy=SCHED_FIFO
  priority=1 reset_on_fork=1`; a `runtime thread RT placement not qualified`
  line means it kept running at normal priority.
- **Spinning at FIFO 1.** Symptom: a runtime stall of close to a second, until
  the kernel's RT throttle stops it, because a `std::sync::mpsc` receive can
  spin while a preempted lower-priority sender finishes its push. Fix: the
  queues the runtime thread receives from, or shares with other senders, on
  CPU 0 are `runtime_handoff` queues (a mutex and condvar, whose polling
  receive gives up when the lock is held); the MIDI connect commands stay on
  `mpsc` because the runtime is their only sender. The Orange's
  callback-scheduling check waits on a condvar for the same reason. When the
  loop returns, the runtime thread drops back to `SCHED_OTHER`; the exit save
  runs before that, and its store barriers sleep on `runtime_handoff` queues.
  Reset-on-fork stays, because clearing it needs `CAP_SYS_NICE`, which the
  Orange service does not have. Look for: RT throttling messages in `dmesg`
  and a runtime thread at 100% of CPU 0.
- **Orange frequency dips.** Symptom: Armbian's `ondemand` governor dipped to
  480 and 720 MHz in the runtime's heavy layer steps and doubled the worst
  dispatch time. Fix: the image sets `MIN_SPEED=1200000` in
  `/etc/default/cpufrequtils`, which `armbian-hardware-optimize` applies at
  boot as the floor (a separate unit lost the race against that script, which
  keeps writing after it reports finished). The Raspberry runs the
  `performance` governor at a fixed 1 GHz. Look for: `scaling_min_freq`
  below 1200000.
- **Raspberry Wi-Fi DMA hangs.** Symptom: underruns with Wi-Fi traffic; the
  SDIO controller (`mmcnr`, mmc-bcm2835) sometimes hangs mid DMA transfer
  (raspberrypi/linux#5770) and stalls the I2S audio DMA for about 10 ms. Fix:
  the `octessera-wifi-pio` overlay withholds its DMA channel, and
  `tools/pi-kernel/patches/0001-mmc-bcm2835-mmc-threaded-irq.patch` moves the
  PIO copying into an interrupt thread that the governor unit pins to cores 2
  and 3. Look for: `Controller never released inhibit bit(s)` in `dmesg`, and
  `taskset -pc` on the `irq/*-mmc1` thread.
- **Deferred audio interrupt work.** Symptom: a recording underrun where
  `ksoftirqd/2` waited about 3 ms behind the SD-card writeback worker, so the
  callback missed two periods; the audio DMA interrupt can land on any
  Raspberry core, and the step that wakes the callback often runs in that
  core's `ksoftirqd`. Fix: `octessera.service` on both boards, before each
  start, gives the `ksoftirqd` threads
  `SCHED_FIFO` 2, below the callback's 70 but above writeback and the FIFO 1
  runtime thread. Look for: `ksoftirqd` threads back at `SCHED_OTHER`
  (`ps -eo pid,cls,rtprio,comm | grep ksoftirqd`). On the Orange, the same
  unit also demotes the `irq/*-6000000.hdmi` thread to `SCHED_OTHER`: it runs
  at FIFO 50 on CPU 0 and spends about 24 ms re-reading EDID on each monitor
  hot-plug, which delayed the runtime thread by up to 7 ms.
- **Memory compaction during recording.** Symptom: the callback waits in
  state `D` while a long take fills the page cache and the kernel moves locked
  pages as it compacts. Fix: `/etc/sysctl.d/60-octessera-audio.conf` sets
  `vm.compact_unevictable_allowed = 0`, so locked memory stays put. Look for:
  `kcompactd` next to callback `D` states in a trace.

### Tools that found real problems

- Orange has `perf`: `perf record -k CLOCK_MONOTONIC -C 1` on the audio core, or
  `-g -t <runtime tid>` for the runtime thread, lines up with journal timestamps.
- Both boards have ftrace: `sched_switch`/`sched_wakeup` on CPU 1 with
  `trace_clock=mono` separates "callback busy" from "callback not scheduled".
- `/proc/<pid>/task/<cpal tid>/stat` fields 10 and 12 (minor/major faults)
  sampled around playback start or background load show SD-card page faults in
  the audio thread.
- A memory-bandwidth hog on the other cores (copying a 48 MB buffer in a loop)
  starves the Raspberry's audio core; CPU-only and network load barely do.

After live probes, inspect the current boot's service journal:

```powershell
$PiTarget = "pi@<PI_HOST>"
./tools/board-dev/with-board-ssh.ps1 ssh -Board rpi -Target $PiTarget 'sudo journalctl -u octessera.service -b --no-pager'
```

These probes measure timing and audio-path behavior; they do not replace board
bring-up or image checks.

## On-device scenario suite

Before an image build or a release, run the scenario suite on both boards. It
covers what desktop e2e, golden tests, board-check and the timing smoke cannot
see: a real cold boot, persistence across a service restart, a recording, the
OLED's sleep and contrast commands on the SPI bus, and a mixed-load soak. It
tests the installed build, so deploy a candidate first. Both boards may run at
once:

```bash
tools/board-dev/board-scenarios.sh rpi "$PiTarget"
tools/board-dev/board-scenarios.sh opi "$OrangeTarget"
```

Name scenarios to run a subset: `boot save_restore recording oled soak keymap
presets stop_save show_mode update_fail fuzz resets bad_stores full_card usb_midi
usb_midi_cc usb_looper usb_notes_in usb_hold_trig usb_echo_repeat usb_two_layers tempo_mod usb_audio
usb_audio_fx usb_audio_hold`.

- `boot` reboots the board and only reads the live service: kernel, splash,
  service, audio and menu-ready times from the journal and readiness marker, an
  advancing playback stream, no Octessera errors or failed units, and unchanged
  live store hashes.
- The rest run detached (about 42 minutes, no SSH until they end) on the real
  service through a temporary `95-octessera-scenarios.conf` drop-in under
  `/run/systemd/system/octessera.service.d/` (a reboot clears it; it sorts after
  `90-octessera-dev.conf`) and a cloned store. `board-keys.py` types on a uinput keyboard; the Raspberry uses the
  Bluetooth bus, so Bluetooth must be on there.
- `save_restore` changes Grid Bright, Button Bright, Num Style and BPM through
  the menu, restarts, checks the saved files, then turns one more detent to show
  the restarted runtime loaded them.
- `recording` records about 20 s of Audio+Video while the default patch plays
  and checks the AVI with `ffprobe`/`ffmpeg`: frames at 20 fps against the
  recorded time, matching audio length, moving and non-blank frames, non-silent
  audio. The board copy is deleted.
- `oled` sets OLED Sleep to 10 s, wakes the display and turns OLED Bright four
  detents. An ftrace instance on the OLED's SPI command bytes checks that the
  contrast is re-sent after the restart, the display goes off on the timer with
  no frame writes while asleep, comes back on with input, and each detent sends
  the next contrast step.
- `soak` plays the default patch for 25 minutes (`OCTESSERA_SCENARIO_SOAK_SECONDS`)
  with scripted navigation and Aux turns, OLED awake. It needs 0 underruns, 0
  late timed events, 0 missed Capacity quanta, no steady fd growth, and RSS that
  is flat after the first 20 minutes (at most 256 kB of growth over the last 5,
  and not rising at every sample), sampled once a minute from CPU 0. The 25
  minutes are deliberate: memory is locked with `MCL_ONFAULT`, so preallocated
  buffers count toward RSS as they are first touched, and a 90-minute
  measurement showed RSS warming up for 15 to 20 minutes and then staying put.
  A shorter soak only ever sees the warm-up.
- `keymap` turns Auto Save on, empties L1's sequencer and types on the grid
  keys: the bottom row, Left Alt + the leftmost key of each row, and
  Left Alt + `;`. The autosaved tiles must be exactly the world-space set
  (x 0..7, y 0), (0, 4..7) and (6, 5).
- `presets` starts on a clone with presets `A` and `AB` (the store's patch
  with I1 Gate 301 and 302 ms; BPM would also move the tempo-synced delay
  times the runtime derives from it), Auto Save on and View on Back off (so
  Back presses always land in the menu). A name edit only appends at the end,
  so the names grow rather than change. Without Refresh List it runs Save As
  `AC` (the draft `A` comes from picking `A` in Rename), turns BPM up three
  detents, Loads `A` over that unsaved change, Renames `AC` to `ACD`, Renames
  `A` onto `AB` with the overwrite confirmed, and Deletes `ACD`. After each
  step it waits for the store to change and then stay unchanged for 3 s,
  longer than the 2.15 s autosave coalesce window, so a save still owed from
  the step before is not taken for this step's own. The edit must save
  BPM + 15; after the load the saved patch must have I1 Gate 301 and hold
  every value of `A`'s `runtimeConfig` (`presets-diff.log` lists any
  difference); `ACD` must be byte-identical to the saved `AC`, and `AB` to the
  original `A`; only `AB` may be left.
- `stop_save` turns Grid Bright up two detents and BPM up three with Auto Save
  on and stops the service as soon as the last key's mark is written: both
  values must be in the saved files after the restart, and systemd's
  `Stopping` line must come within 200 ms of that mark (the `sudo systemctl
  stop` itself is logged too). Then it records 5 s of Audio and stops the
  service: the take is the `.wav` in the Audio recordings folder newer than a
  marker touched just before it, no `.partial.wav` may be left, it must last
  at least 4 s and decode cleanly, and each stop must return in under 12 s.
- `show_mode` starts a show from the menu, rewrites its length to 70 s as the
  runtime would, and bind-mounts the installed `octessera-show-hold-apply`
  with only its step changed to 20 s, so the re-arm runs four times. At 45 s
  (after which it restarts the service) the show must have banked 40 s with
  exactly one release timer armed; at 100 s `length` and `elapsed` must be gone, the radio
  unblocked, the Raspberry's network-health timer active again and no release
  run failed in the journal. A second show ended from the menu must unblock
  the radio within 5 s and leave no `length` and no release timer. The board is off Wi-Fi for about two minutes; the
  cleanup ends any show it left.
- `update_fail` runs this tree's `octessera-update switch` against scratch
  releases beside the clone, with the service's binary pointed at their
  `current` link: `0.9.91` is the binary under test, `0.9.92` a script that
  exits 1, and `0.9.93` a script that ignores SIGTERM and never reports ready.
  It switches to `0.9.91`, back to `0.9.90`, then to each failing one,
  clearing the unit's start limit before each switch (only needed while an
  Orange still has a unit older than 8421caec, which allows 3 starts in 30 s). After
  each switch the links must point at a release that runs, the service must be
  ready within 120 s, the clone's `system.json` and `default.patch.json` must
  be byte-identical, and the message must name the version it ended on. A
  last restart on the release it ended on must load the clone. Each fake
  release also carries `root/usr/local/sbin/octessera-probe` holding its
  version (0.9.91 one extra file) and an empty `root-retired`, installed into a scratch system root
  (`OCTESSERA_UPDATE_SYSTEM_ROOT`, never `/`) that starts with 0.9.90's probe:
  after `good` the probe reads 0.9.91 and 0.9.90 keeps its probe in
  `root-replaced/` and lists the extra file in `root-added`; after `back`
  the probe reads 0.9.90, the extra file is gone and neither release keeps
  `root-added` or `root-replaced`; after `dies` and `hangs` the probe reads
  0.9.90, nothing 0.9.91 added is left and 0.9.90 has no `root-added`. The journal is
  not checked for errors: the failing releases log them by design. The real
  `/opt/octessera` links are never touched.
- `fuzz` types random taps for 5 minutes on the store's own patch, 600 per
  round, each round seeded with the run's seed plus the round number: grid keys
  with and without Alt, the dials, Back, Play, Shift and Fn chords and short
  holds. Set `OCTESSERA_SCENARIO_FUZZ_SEED` to replay a seed from the summary.
  It ends with one known edit, Grid Bright two detents, which must reach the
  clone: a walk that switched the keyboard off (Bluetooth, on the Raspberry)
  would otherwise make the rest a silent no-op. The drop-in keeps the service away from root's power,
  device-apply, update, setup-portal, Orange storage-control (SD2 transfer)
  and Live Show Mode paths. It needs no panic, no exit other than the restart
  request (75) except a plain exit right after such a refused power request,
  no error line other than the sandbox's refusals, the service active at the
  end, and the clone loading after a restart. RSS is only reported, because it
  warms up for 20 minutes (see `soak`).
- `soak`, `stop_save`, `resets`, `bad_stores` and `full_card` run in the
  `fuzz` sandbox; only in these scenarios' windows are its refusals excused.
- `resets` (Auto Save on, the clone's USB and audio outputs at factory values,
  so Factory System asks root for no device change) runs Empty Patch, then
  Factory Patch, turns Grid and Button Bright up two detents each, runs
  Factory System, declines the restart, and stops and starts the service.
  After Empty Patch every layer must be `none`; after Factory Patch the saved
  patch must hold every non-null value of the patch half of
  `config/defaults/base.json` (the Pi overlay matches its brightness): the
  runtime fills that file's nulls for instrument types a slot does not use, delay times derived from BPM are left
  out, and `sound.optimizeFor` stays with System. After the restart, the changed System values
  must be back at that file's, so the exit save did not write the old ones
  back. Exactly one new `system.json.pre-reset-*` copy must be kept, as a copy
  (its inode is not the old `system.json`'s), and a root loop polling every
  20 ms must never find `system.json` missing. On the Raspberry, Factory
  System turns Bluetooth off and with it the uinput keyboard, so the decline
  is never typed and the dialog stays open; the app's MainPID must be the same
  before and after Factory System either way.
- `bad_stores` starts on three clones. A System file with an unknown
  top-level key, one with an unknown key in
  `runtimeConfig`, and a patch cut to half its bytes must each
  stop at the restore screen: the journal announces it once, systemd does not
  restart the app, and the files stay byte-identical. The screen's choices
  take only the hardware encoders, so the scenario cannot pick one;
  `store_fault/tests.rs` covers what each choice writes.
- `full_card` copies the clone onto a 16 MB ext4 loop image (the stores share
  the root file system; the copy must match), fills it to 48 kB free and, with
  Auto Save on, runs Save As and turns Grid Bright and BPM. Every `.json` in
  the clone must stay non-empty and parseable; the small System file must take
  the new Grid Bright while the 157 kB patch keeps its old BPM, and the journal
  must say `No space left` for the BPM edit. After the filler is removed, the
  retried autosave must write the new BPM and a second Save As must add one
  preset, both in the same process. A recording is not part of it: recordings
  go to the media folders, not the store.

Two UAT cases are not scenarios. Bindings across an FX type change are runner
logic, covered by `a_bus_slot_binding_keeps_the_patch_valid_after_the_slot_type_changes`
and `a_play_fx_binding_keeps_the_patch_valid_after_the_play_fx_type_changes`.
Backup and restore over HTTP needs the transfer code that only the OLED shows;
`user_data_transfer` and `user_data_restore` tests cover the interrupted upload,
the staging leftovers and the restore.

`usb_midi`, `usb_midi_cc`, `usb_looper`, `usb_notes_in`, `usb_hold_trig`, `usb_echo_repeat`, `usb_two_layers`, `tempo_mod`, `usb_audio`, `usb_audio_fx` and `usb_audio_hold` are driven from this
host over the board's USB connection, so plug both boards in and install `python-rtmidi`,
`sounddevice` and `numpy` (`pip install python-rtmidi sounddevice numpy`);
`ffmpeg` decodes the recording. The payload waits at a gate for each host
measurement, and SSH is used only between measurements. Run one board at a
time: Windows names neither board in its capture device (`Octessera Audio`
on the Orange, `Octessera Line In` on the Raspberry).

- `usb_midi` sets external sync, Clock In, Follow S/S and Send MIDI all inst.
  in the clone. L1 steps a Drum on every bottom tile at 1/8 (its kick is
  mirrored on channel 1), L2 a MIDI Drum on channel 10 with two stamped tiles
  and a 150 ms Duration. `host_usb_midi.py` sends Start and 24 PPQN clock at
  100 BPM for 120 s, 140 BPM for 60 s, then Stop, and stamps every incoming
  message with `perf_counter` in the loop that sends the clock. It needs
  300 ± 2 ms between notes at 100 BPM, under 2 ms of drift against the host
  clock, 214.29 ± 2 ms from one bar after the tempo change, 100 ms mirrored
  and 150 ms MIDI Drum notes (± 3 ms), and after Stop every note ended and
  nothing more for the next 2.7 s. A second pass with Swing 4:5 needs the
  offbeat on clock pulse 11 (275 / 325 ms). The journal must show no underruns
  and no late timed events, like the timing smoke. Windows timestamps are good
  to about 1 ms; intervals next to a clock pulse the host itself sent more
  than 1 ms late are skipped and counted. So are the intervals and note
  lengths whose stamps were taken after the host's own loop went more than
  1 ms between two polls (a PC stall delays the stamp, not the board). When
  more than 10% of the intervals are skipped, the run reports `VOID`: the host
  was too busy to judge the board, which counts as neither a pass nor a fail.
  Rerun it on a quiet host. `usb_hold_trig` applies the same rule to its one
  note. `python -m unittest tools/board-dev/test_host_usb_midi.py` checks the
  skipping and the void path on synthetic data.
- `usb_midi_cc` is `usb_midi` with CC1 on any channel mapped to Vel Scale.
  `host_usb_midi.py` sends Start and 100 BPM clock for 36 s with CC1 at 16, 48
  and 96 for 12 s each. From one step after each CC, the mirrored Drum must
  play a single velocity, and the three velocities must rise with the CC
  values. The journal must show no underruns and no late timed events.
- `usb_looper` is the `usb_midi` rig with Auto Save on and L1 an empty 8-step
  1/8 Looper on a Synth with Hold, tile (x, y) playing note 60 + x + 8y.
  `host_usb_midi.py ... looper` sends Start and 100 BPM clock for four passes
  and keyboard notes on channel 1 at 10 ms, early in step 3 and late in step 5,
  and one more 1 s after Stop. Each must sound once live and replay once a
  pass within half a step of its press time plus whole loops; the autosaved
  steps must hold one press and one release per tile, on steps 1, 3, 6 and,
  for the stopped tap, the step the playhead waits on (1).
- `usb_notes_in` is the `usb_midi` rig with slot 1 a Synth with Hold and L1
  stepping slot 5, a MIDI Inst. on channel 1, on a tile that plays note 60.
  The host plays 20 keys, then 10 with every note echoed back after 5 ms,
  holds key 60 (well over 250 ms after the last sequenced note 60, since MIDI In
  drops a note-on of a key Octessera itself played within the last 250 ms)
  and releases it 2 ms after the sequenced note-off of note 60,
  then plays 10 with an 80 ms echo and sends Stop. Every key needs its mirrored
  note-on and a note-off within 1 s of the release, the echoed keys at most 2
  mirrored note-ons each, every mirrored note-on of the held key's note 60 ended by 1 s after its release, and
  no note may arrive from 1 s after Stop on. The UAT design's other Notes In
  steps stay with the runner tests, which run the same code without the USB
  path: Notes In off while a key is held
  (`notes_in_off_ignores_notes_and_switching_it_off_releases_held_ones`),
  Stop and Panic while held (`stop_releases_held_keyboard_notes_including_forwarded_midi_ones`,
  `panic_releases_held_keyboard_notes`), and the Sampler's note range
  (`a_sampler_slot_plays_only_notes_36_to_43`).
- `usb_hold_trig` is the `usb_midi` rig with only the store's Life layer: Note
  Preview on, On none, Hold Trig = note on and Off = note off for slot 1, a
  Synth with Hold, seeded with a diagonal of three cells whose middle one stays
  lit for one step and then dies. (With Off at `none` a Hold Trig note keeps
  sounding by design: nothing releases a key no Off reaches.) `host_usb_midi.py ... hold_trig` clocks 100 BPM for 6 s. Exactly
  one mirrored Hold note must sound, last the one step its tile stays lit
  (a 1/16 at 100 BPM, 150 ± 3 ms) and end at least 1 s before Stop.
  A case listed in `EXPECTED_FAIL` in `board-scenarios-check.py` reports
  `XFAIL` while it fails and `XPASS` once it passes; neither counts as FAIL.
- `usb_echo_repeat` is the `usb_midi` rig with Notes In on and L1 stepping C4
  every 1/16 on slot 1 (Gate 150 ms), first a MIDI Inst. on channel 1 with Notes Thru on,
  then a Synth mirrored by Send MIDI all inst. `host_usb_midi_echo.py` clocks
  120 BPM for 4 s while it echoes every note back after 3 ms, then sends Stop
  and echoes for 3 s more: one C4 per step (32), none after Stop, and no
  echoed note-off cutting a C4 short: before Stop every C4 note-off must pair
  with a C4 note-on, and each note so paired must last at least 100 ms (its
  Gate is 150 ms). With the MIDI Inst. it then plays, echo off and stopped, 10
  key 60 presses 60 ms apart, which must all be forwarded (a released key
  takes its echo only within 20 ms), and one key 60 press 150 ms after a
  sequenced C4, which must not be (the 250 ms own-note rule), and key 60 held
  for 1 s through a 300 ms echo, which must be forwarded as exactly one
  note-on and one note-off.
- `usb_two_layers` is the `usb_midi` rig with slot 1 a Synth with Hold,
  mirrored by Send MIDI all inst., and two scanning layers on one pitch: L1
  lights row 0 columns 1-4 and L2 columns 3-6 at 1/8, every tile on note 60.
  `host_usb_midi_layers.py` clocks 100 BPM for five 8-step passes, first with
  L1 selected, then with L2. In passes 2-4 note 60 must be released by each
  pass's last step and every pass must play the same note-ons and note-offs
  on the same steps; nothing may sound after Stop, and the pass pattern must
  be the same whichever layer is selected.
- `tempo_mod` plays the store's own patch on the board's internal clock with
  Clock Out on USB MIDI, Link LFO 1 on BPM (1/4, depth 75%) and CC1 on BPM.
  `host_usb_midi.py ... tempo_mod` sends no clock: it sweeps CC1 0-127-0 (254
  messages in about 1 s) four times, 3 s apart, the last sweep stopping at 64,
  and records the board's clock out. From 1 s after the last CC, the clock
  must average the held BPM (40 + 64/127 × 200, about 140.8) within 3 BPM per
  pulse and still swing by at least 20 BPM (the LFO). The journal must show no
  underruns or late timed events and at most 1 pulse per runtime dispatch
  while the host plays (the peak 240 BPM pulses every 10.4 ms, the runtime
  dispatches every 8 ms); the summary also gives dispatch and runtime_late
  avg/max for comparison with the timing smoke. After Stop, the saved patch
  must hold the held BPM within 1, not an LFO value.
- `usb_audio` turns USB Audio on in the clone and rebuilds the USB gadget from
  it (the cleanup rebuilds it from the live store). `host_usb_audio.py` waits
  for the capture device and records 90 s of the store's own patch through
  WASAPI in exclusive mode, because shared-mode capture (ffmpeg dshow) runs
  the Windows microphone effects, which rounded off the clipped tops and
  slowly turned the level down. It needs RMS within 3 dB of the first run's
  baseline (`target/board-scenarios/usb-audio-baseline-<board>.json`), no
  exact-zero run of 64 frames or more while sounding, no full-scale sample and
  no underruns. The first 2 s after the stream opens are reported apart, as
  `startup_gaps`. Then eight synth notes per step pushed past full scale at
  Master Vol 100 must show flat-topped full-scale runs, while an Audio+Video
  recording shows the red `CLIP` in the OLED header; after Master Vol goes
  down to 20, `CLIP` must clear 2 to 3 s after the recording's last clipped
  sample.
- `usb_audio_fx` is `usb_audio` with a tape stop on master mapped to Play FX
  tile (3, 3). With the store's own patch playing, `board-keys.py` opens the
  FX page (Shift+Ctrl+`/`, that is Shift+Fn + the right column's bottom tile)
  and holds key `7` for 6 s while `host_usb_audio.py ... fx` records 32 s. The
  level must fall at least 20 dB below the take's opening level for 3 s or
  more and come back within 3 dB of it after the release, with no underruns
  while held.
- `usb_audio_hold` is `usb_audio` with L1 scanning all of row 0 on slot 2, a
  Sampler with Hold whose row-0 slot loops a sustained sample with no silent
  frames (the factory kick starts every retrigger with 20 ms of silence),
  routed direct so no FX tail follows it: every lit step holds its note on.
  While `host_usb_audio.py ... hold` records 24 s, `board-keys.py` taps the
  bottom grid row's eight keys about 11 s after the gate opens, so every tile
  goes dark while the transport runs on. The check places the taps in the take from the board's tap marks
  and the host's gate and capture times, with 1 s of clock slack before them
  and the 2 s scan pass plus 1 s after them. The take must sound in its first
  1.5 s, have no block below -60 dBFS and no exact-zero run of 64 frames or
  more before the taps (the sound may break up while they darken the tiles
  one by one), stop within that window and stay below -60 dBFS for its last
  6 s, with no underruns.

Each run writes its evidence and a `summary.txt` of PASS/FAIL lines (a `VOID` line marks a host-timed run the busy PC could not judge; rerun it) and their totals to
`target/board-scenarios/<board>-<stamp>/`, and exits non-zero on any FAIL or VOID. A busy host voids only
timing judgments: a key that never came back, a wrong note count over the run
and a note that never ended still fail. Afterwards the payload stops any
`board-keys.py` or updater switch it started, restores the service, removes
the drop-in, clone and recordings, and checks the live store (every file in
it, `patches/` and `backups/` included). Every run also gets a `restore`
check: every payload launched must leave a last line reading `service=active
live_store_unchanged=yes dropin_left=no gadget_restored=yes clone_mounted=no`.
