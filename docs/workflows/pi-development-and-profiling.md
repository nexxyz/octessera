# Pi development and profiling

Host-only Pi builds, board profiling, the shared-path timing smoke, and the
on-device scenario suite. Deploying to a board is in the
[deployment workflow](deployment.md); board IDs and feature owners are in
[`board-profiles.md`](../board-profiles.md). The two boards' images, pinouts,
port roles, and deployment adapters are not interchangeable.

## Builds without hardware

```bash
# Host-stub Pi app build:
cargo build -p octessera-pi
# HAL target check, when the Rust target is installed:
cargo check --target aarch64-unknown-linux-gnu -p octessera-hal --features raspberry-pi-zero-2w
```

There are two cross-builders, both building in WSL Docker:

- `tools/pi/build-rpi-opi-cross.ps1` builds `octessera-pi` for either board
  (`-BoardProfile`, default Raspberry) into `target/pi-cross/` or `-OutDir`.
  Raspberry deploys use it.
- `tools/orange-pi/build-opi-cross.ps1` writes the Orange `octessera-pi` under
  `target/orange-pi-cross/`. Orange deploys use its `-Profile release` output. It never contacts a board, keeps Cargo and rustup
  caches in named Docker volumes, and `-DryRun` prints the command without
  starting Docker. It builds a development binary, not a production image or
  its `production-runtime` bundle.

```powershell
./tools/orange-pi/build-opi-cross.ps1 -Binary octessera-pi -Profile release
./tools/orange-pi/test-build-opi-cross.ps1
```

### Cortex-A53 erratum 843419

Both boards are Cortex-A53, which can load a wrong value after an ADRP at a
page's last 8 bytes followed by certain loads and stores. GNU ld 2.40 left one
such sequence unpatched, and the Raspberry segfaulted at startup. So:

- `.cargo/config.toml` links every `aarch64-unknown-linux-gnu` binary with lld
  and `--fix-cortex-a53-843419`.
- Both cross-builders, CI, and the release runtime jobs run
  `tools/quality/check_a53_erratum_843419.py` on the linked binary; it fails
  with the address of any unpatched sequence.
- A build anywhere else (for example on a board) needs `lld` installed and
  should run the same check before the binary is deployed.

## Pi UI and audio profiling

UI/render profiling is quiet by default. Enable summaries with
`OCTESSERA_PI_UI_PROFILE=1` or `--profile-ui`, through an `octessera.service`
drop-in (`Environment=OCTESSERA_PI_UI_PROFILE=1`). Summaries include loop
cadence, runtime tick lateness/advance, render overruns, snapshot/config sync,
hardware polling, and LED/NeoKey/OLED phase timings.

### Running the binary outside the service

The binary refuses to start without `OCTESSERA_OLED_BOOT_HANDOFF=v1`, and it
starts only through the boot OLED handoff. A run outside the service works only
once the service has run this boot and is stopped: it takes the OLED over from
the handoff state the stopped service left in `/run/octessera-boot`, without
waiting for the boot splash. That directory's owner and mode checks mean it
must run as the service user (`pi` on the Raspberry, `octessera-runtime` on the
Orange) with the unit's environment. `tools/pi/board-timing-smoke.sh` starts
its candidate that way, through `systemd-run`.

### Checking the grid fault screen

`OCTESSERA_DEV_DEAD_TRELLIS=0x31` (a comma list such as `0x30,0x31` works too)
names NeoTrellis boards that fail every I2C transaction while
`/run/octessera-dev-dead-trellis` exists, as if they had gone silent. The
service reads the variable when it starts; the marker is checked on every
transaction. Put the variable in a `/run` drop-in (a reboot clears both) and
restart the service once:

```sh
sudo mkdir -p /run/systemd/system/octessera.service.d
printf '[Service]\nEnvironment=OCTESSERA_DEV_DEAD_TRELLIS=0x31\n' |
  sudo tee /run/systemd/system/octessera.service.d/50-dead-trellis.conf
sudo systemctl daemon-reload && sudo systemctl restart octessera.service
```

- Stall while playing: `sudo touch /run/octessera-dev-dead-trellis`. After
  5 s without a successful scan the runtime writes the exit save and exits with
  status 1; the restart then fails to open the grid and enters hardware fault
  mode.
- Startup fault: create the marker before the restart to go straight to the
  fault screen.

The fault screen shows `Grid board` / `lower right 0x31` / `not found`, the
other three boards light in their Hardware Test corner colors, and the named
board stays dark. To return to normal play, remove the marker and the drop-in,
`daemon-reload` and restart (fault mode stays up until a restart).

### The profiling build

The offline DSP profile (`--profile-dsp`), the Aux timing study, the load ramp,
and the Raspberry hardware noise test (`--hardware-noise-test`) exist only in
the instrumented `profiling` build. Production images and fast deploys leave
them out and refuse those flags. Build one and copy it to the board:

```powershell
# Raspberry, writes target/pi-cross-diagnostics/profiling/octessera-pi
./tools/pi/build-rpi-opi-cross.ps1 -Profiling
# Orange, writes under target/orange-pi-cross-diagnostics/profiling/
./tools/orange-pi/build-opi-cross.ps1 -Binary octessera-pi -Profile release -Profiling
```

Run the DSP profile by hand with the service stopped:
`sudo systemctl stop octessera.service`, then `<binary> --profile-dsp`, then
start the service again.

- `OCTESSERA_PI_PROFILE_MODE=fx-limits` or `soak` selects the FX budget or soak
  profile.
- `OCTESSERA_AUDIO_RENDER_QUANTUM_FRAMES` tries an alternate render quantum.

From 0.9.7 the DSP profile's fixed-count scenarios (`synth_cross_slot_16`,
`sample_8`, `sample_cross_slot_64`, `mixed_16_synth_32_sample` and the
`fixed_8_synth_8_sample` FX cases) run on CPU Guard Max 64, which never cuts on
load, so they always measure the voices their names promise. The scenarios that
measure Auto (`synth_shipped_policy_8` and the steal scenarios) stay on Auto.
Costs of the fixed-count scenarios are therefore not directly comparable with
baselines from before 0.9.7. The CPU Guard Off scenarios stay on Off on purpose:
they measure capacity and stress, and the `default_capacity` ones go past 64
voices.

With `OCTESSERA_RUNTIME_TIMING_TRACE=1` (the timing smoke sets it) every build
logs a `runtime-timing playing` line per 5 s window. Its timings cover only the
internal clock's pulse steps while playing (those that play pulses or ask for a
snapshot) and the follow-up sends the runtime makes for one in the same
dispatch, such as a store result; key presses, MIDI and external clock sends
are not timed. A profiling build appends where `runner_send` spent its time:

- `rs_clock`, `rs_engine`, `rs_link`, `rs_arp`, `rs_modulation`, `rs_emit`,
  `rs_status`, `rs_other`: `[n= avg_us= max_us=]` spans that add up to each
  timed `runner_send`. Clock is the transport and swing bookkeeping before the
  layers step; Engine the behavior ticks with their trigger probability draws,
  and an engine taking its layer's Link settings; Link the queue landings,
  drains, storing the probability random stream, the sequencer page sync, step
  counting, routing to the Arp and grouping the ticks; Arp the Arp clocks,
  turns, windows and live tiles; Modulation the global LFO, the short LFOs
  between pulses and step modulation; Emit building the output messages;
  Status the snapshot/status append; Other getting to and back from the step.
- A timed pulse-free step (one asking for a snapshot between pulses, which
  also moves the short LFOs) shows only `rs_modulation`, `rs_arp`, `rs_emit`
  and `rs_status`, plus its way in and out in `rs_other`. A timed follow-up
  send is not a pulse step and lands whole in `rs_other`.
- `max_pulse_events`: the most musical events one pulse sounded in the window.
- `slowest_send=[us= clock= engine= link= arp= modulation= emit= status= other= events=]`:
  the window's slowest `runner_send`, its stage split in microseconds, and the
  most events one of its pulses sounded.

The probes cost time themselves, so a profiling build's `runner_send` and
`dispatch` numbers run a little higher than a production build's and are not
comparable with profiling baselines taken before these fields existed. The
extra fields go at the end, so the smoke's and the scenario checks' parsing of
the earlier fields is unchanged.

PC-side probes do not measure hardware audio timing. For rhythmic timing on the
real loop, use the timing smoke below.

## Shared-path timing smoke

Changes to shared audio processing or musical-event emission (bus-FX routing,
general parameter modulation, transport, event dispatch) need this smoke on
both boards. PC-only or DSP-only results would not have caught a Playing
display/control stall, which is the whole reason it exists. An individual new
instrument or Build behavior can use focused tests and its own on-device
profile unless it changes one of those shared paths.

```bash
tools/pi/board-timing-smoke.sh rpi "$PiTarget" target/pi-cross/octessera-pi
tools/pi/board-timing-smoke.sh opi "$OrangeTarget" target/orange-pi-cross/octessera-pi
```

`board-timing-smoke.sh` plays the board's default patch with a candidate
binary (the production build is fine) from a cloned store, OLED awake, for 10
minutes by default; an optional fourth argument sets the seconds. Either Orange
cross-build output works. It runs detached on the board, so no SSH traffic
disturbs the measurement, and it works on clean production images.

Afterwards it restores the installed service, checks that the original presets
are unchanged, and prints underruns, pulse cadence, and runtime lateness for
the last 5 s window, plus the whole-run maxima `runtime_late_wholerun_max` and
`loop_gap_wholerun_max` and the count of windows over the limit (a window is
5 s, numbered from 1). A profiling candidate's summary also shows that window's
`max_pulse_events` and `slowest_send`. Logs land in
`target/board-timing-smoke/`.

- It fails with a `FAILED: runtime loop stall` line when the whole-run
  `runtime_late` max exceeds `runtime_late_limit_us` (1000 us, at the top of
  the script). Baselines on both boards are 260-520 us; real stalls are
  1.6-7.5 ms.
- Do not call a shared-path change qualified if underruns appear, pulses batch
  (`max_pulses` above 1), or cadence drifts from 240-241 dispatches per 5 s.
- Compare each board with a smoke of its previous build under the same
  conditions. Both boards may run at once.
- Harness processes (payloads, pollers, key drivers, samplers) must never run
  on the DSP worker cores 2-3. The smoke and the scenario payloads run on
  CPU 0, because polling on 2-3 preempts a worker and shows up as missed
  Capacity quanta.

### Aux/autosave and load studies

The smoke passes extra `OCTESSERA_TIMING_*=value` arguments (after the
seconds) to the candidate, and its cloned store is a valid study store, so the
same script runs the opt-in studies on either board. They need a `-Profiling`
candidate; a production binary refuses to start with them.

```bash
# Aux timing: scripted Cutoff turns through the real menu, then an automatic save.
tools/pi/board-timing-smoke.sh rpi "$PiTarget" target/pi-cross-diagnostics/profiling/octessera-pi 60   OCTESSERA_TIMING_AUTOAUX=1 OCTESSERA_TIMING_KEEP_AWAKE=1
# Load ramp: held notes from 8 to 64 in steps of 8, 20 seconds each.
tools/pi/board-timing-smoke.sh opi "$OrangeTarget" target/orange-pi-cross-diagnostics/profiling/octessera-pi 600   OCTESSERA_TIMING_LOAD=8,8,64,20
```

- **Aux timing** (`OCTESSERA_TIMING_AUTOAUX=1`): both boards share one driver
  and one report format; only the `raspberry-autoaux`/`orange-autoaux` prefix
  differs. The candidate turns Auto Save on in the clone through the Saves
  menu, so the final edit has a due save, and the report line (printed at the
  end) carries that save's revision and timing.
- **Sequenced-output delay** (`OCTESSERA_TIMING_SEQUENCED_DELAY_US=<microseconds>`):
  replaces the delay the board derives from its audio profile, to find the
  smallest delay that still logs no `late timed events`.
- **Load ramp** (`OCTESSERA_TIMING_LOAD=start,step,max,seconds`, `max` up to
  256): ramps held 2-second notes through the host musical-event path on top of
  the loaded patch, spread round-robin over every Synth, FM, Plucked and Sampler
  slot of that patch (a Drum note needs a tile's drum voice, so the ramp skips
  Drum slots; the journal's `timing-load slots=[...]` line names them), logging
  one `timing-load step=...` line per step. Every ~0.7 s it also presses grid tile (0,0) through the real input
  dispatch and reports `probe_wait` (arrival to dispatch) and
  `probe_dispatch_to_audio` (dispatch to the note reaching the audio service).
  Correlate the step lines with `underrun occurred` lines and the
  `pi-ui-profile` windows in the journal. The runtime loop also logs
  `audio output underruns: <new> new, <total> since start; mirror <new> new, <total> since start`
  once per load-status drain that found output xruns the vendored cpal reported
  on the board's exact output PCMs, in every CPU Guard mode; one line can cover
  several. ALSA prints its own `underrun occurred` only for an xrun a write
  found, so this line also counts the ones cpal found while polling. Weak to
  Strong answer each engine-stream xrun as a miss; Max 32, Max 64 and Off only
  count it. The mirror counts are the USB/HDMI mirror stream's xruns, logged
  only: they never reach CPU Guard.
  - The smoke clones the board's own patch, so set it up on the board first and
    put it back afterwards: a Keys layer with Link events enabled on the active
    layer (or the probe reports `probe_silent`), and CPU Guard `Off` (`none`; confirm
    its dialog), so stealing does not hide the limit. Even with `none` each load
    slot keeps to its Max Voices, so raise them (up to 64) for a ramp that should
    reach the 256-voice pool; with CPU Guard on an Auto mode the same ramp shows
    the budget holding the board below its limit.
  - For the heavy case add `OCTESSERA_TIMING_HEAVY=1`: the payload runs
    `tools/pi/heavy-load-patch.py` on the cloned patch, so every bus plays Delay,
    Chorus or Flanger and Reverb, every internal instrument routes to a bus at
    Max Voices 64, and the Synth, FM and Plucked slots add 4 Unison copies,
    Vibrato and Glide. From the factory patch it builds the same patch every
    time; the board's own store stays untouched. The script also works on any
    saved patch file (`python3 tools/pi/heavy-load-patch.py <patch.json>`).
    Example: `tools/pi/board-timing-smoke.sh rpi "$PiTarget" <profiling binary> 600
    OCTESSERA_TIMING_LOAD=8,8,256,20 OCTESSERA_TIMING_STEALING=auto-hard
    OCTESSERA_TIMING_HEAVY=1`.
  - The profiling build also logs one `voice-load` line a second while audio
    runs: `ratio` (inline render load), `worker` (Capacity worker utilization,
    `-` in Latency), `voices_peak_block` (voices in the slowest block),
    `voices_median` and `voices_max` (sounding voices across the second's load
    statuses), `budget_min` and `budget` (the lowest and the last voice count
    CPU Guard allowed; 256, the pool, under `none` and while an Auto mode has
    room) and `missed` (the misses CPU Guard answered in that second: output
    underruns and worker deadline misses alike). Run the ramp with an Auto CPU
    Guard mode to see the budget follow the load.
  - On any other active layer the probe press changes the patch (on Life it
    toggles tile (0,0) and soon breaks the oscillator, so the background load
    drops at a random point). For an underrun-only comparison of the unchanged
    patch, add `OCTESSERA_TIMING_LOAD_PROBE=0` to skip the probe presses.
  - Add `OCTESSERA_TIMING_RECORD=1` to run the study while a Rec A+V take
    records (up to 120 minutes) into the board's screen-recordings folder;
    delete the take afterwards.

Keep the board quiet while measuring, and compare underrun counts one board at
a time. A shell loop that spawns processes every second on the board shows up
as rare extra underruns. Sampling over SSH with `sudo` is not quiet either:
each `sudo` wakes D-Bus and systemd, and over a long soak a 20-second sampler
roughly tripled the Raspberry's underrun count and turned a clean Orange into
one that clicked every few minutes. Judge long runs only with sampling off.

### Known underrun causes

These are fixed in the images, on both boards unless an entry names one. Each
entry says what to look for if it comes back.

- **Ordinary tasks on the audio cores.** Symptom: underruns or missed DSP
  quanta while the system looks idle. The callback runs on CPU 1 and the DSP
  workers on cores 2 and 3, and the kernel's fair server lets an ordinary task
  that wakes there take a core for a few milliseconds even against real-time
  threads. Traces caught the network-health job, D-Bus, cron, NetworkManager's
  dispatcher on every DHCP renewal, `armbian-truncate-logs` with journald
  logging it, `bluetoothd` and D-Bus answering the Bluetooth status poll,
  `avahi-daemon`, and `systemd-udevd` hotplug workers.
  - Fix: both images keep every system daemon, the login and SSH sessions
    (`user.slice`, `getty@`) and systemd itself on CPU 0 through
    `10-octessera-background.conf` drop-ins with `AllowedCPUs=0`;
    `tools/armbian-image/test-daemon-cpu-fence.sh` pins the list.
    `init.scope` keeps no persistent drop-ins, so the Raspberry's
    `octessera-performance-governor.service` and the Orange's
    `octessera.service` set it at every start. bluealsa stays on cores 2 and 3
    at `Nice=10`, below the DSP workers. The work is rarer too: the Bluetooth
    worker sleeps until BlueZ signals a change, the Raspberry network-health
    job runs every 10 minutes and Live Show Mode stops it, and avahi answers
    over IPv4 only, without the workstation record or wide-area browsing.
  - Exception: NetworkManager and wpa_supplicant run on every core. Fenced to
    CPU 0, the Raspberry's Wi-Fi failed its scheduled scans
    (`Failed to initiate sched scan`) and dropped 177 times in about 33 hours,
    with outages of hours; on every core it held for 10 hours without one.
  - Look for: the callback switched out while still runnable (`prev_state=R`)
    on CPU 1, or, with `audio quantum missed its deadline` lines, a non-worker
    task between a worker's `sched_wakeup` and its `sched_switch` on CPU 2 or 3.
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
  (moving them to cores 2 and 3 was tried and reverted: the DSP workers
  suffered more), and the store worker runs
  at nice 10 so the rolling backup does not hold dispatches off. Look for: the
  same CPU 0 trace.
- **Daemon bursts on CPU 0.** Symptom: the runtime thread delayed by 4 to
  10 ms, so timed MIDI and note events came out late; the sources were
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
  start, gives the `ksoftirqd` threads `SCHED_FIFO` 2, below the callback's 70
  but above writeback and the FIFO 1 runtime thread. On the Orange, the same
  unit also demotes the `irq/*-6000000.hdmi` thread to `SCHED_OTHER`: it runs
  at FIFO 50 on CPU 0 and spends about 24 ms re-reading EDID on each monitor
  hot-plug, which delayed the runtime thread by up to 7 ms. Look for:
  `ksoftirqd` threads back at `SCHED_OTHER`
  (`ps -eo pid,cls,rtprio,comm | grep ksoftirqd`).
- **Memory compaction during recording.** Symptom: the callback waits in
  state `D` while a long take fills the page cache and the kernel moves locked
  pages as it compacts. Fix: `/etc/sysctl.d/60-octessera-audio.conf` sets
  `vm.compact_unevictable_allowed = 0`, so locked memory stays put. Look for:
  `kcompactd` next to callback `D` states in a trace.

### Tools that found real problems

- Orange has `perf`: `perf record -k CLOCK_MONOTONIC -C 1` on the audio core,
  or `-g -t <runtime tid>` for the runtime thread, lines up with journal
  timestamps.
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
tests the installed build, so deploy a candidate first. Board-side scenarios
may run on both boards at once; the host-driven `usb_*` and `tempo_mod`
scenarios run one board at a time:

```bash
tools/board-dev/board-scenarios.sh rpi "$PiTarget"
tools/board-dev/board-scenarios.sh opi "$OrangeTarget"
```

Name scenarios to run a subset: `boot save_restore recording oled soak keymap
presets stop_save show_mode update_fail fuzz resets bad_stores full_card usb_midi
usb_midi_cc usb_looper usb_notes_in usb_hold_trig usb_echo_repeat usb_two_layers tempo_mod usb_audio
usb_audio_fx usb_audio_hold`.

### How a run works

- `boot` reboots the board and only reads the live service.
- The board-side scenarios run detached (about 42 minutes, no SSH until they
  end) on the real service, through a temporary `95-octessera-scenarios.conf`
  drop-in under `/run/systemd/system/octessera.service.d/` (a reboot clears it;
  it sorts after `90-octessera-dev.conf`), on a cloned store. `board-keys.py`
  types on a uinput keyboard; the Raspberry uses the Bluetooth bus, so
  Bluetooth must be on there.
- `soak`, `stop_save`, `resets`, `bad_stores` and `full_card` run in the
  `fuzz` sandbox (see `fuzz`); only in these scenarios' windows are its
  refusals excused.
- The `usb_*` scenarios and `tempo_mod` are driven from this host over the
  board's USB connection. Plug both boards in and install `python-rtmidi`,
  `sounddevice` and `numpy` (`pip install python-rtmidi sounddevice numpy`);
  `ffmpeg` decodes the recording. The payload waits at a gate for each host
  measurement, and SSH is used only between measurements. Run these one board
  at a time: Windows names neither board in its capture device
  (`Octessera Audio` on the Orange, `Octessera Line In` on the Raspberry).
- Host timing can be void. Windows timestamps are good to about 1 ms;
  intervals next to a clock pulse the host itself sent more than 1 ms late are
  skipped and counted, and so are intervals and note lengths stamped after the
  host's own loop went more than 1 ms between two polls (a PC stall delays the
  stamp, not the board). When more than 10% of the intervals are skipped, the
  run reports `VOID`: neither a pass nor a fail. Rerun it on a quiet host. A
  busy host voids only timing judgments: a key that never came back, a wrong
  note count and a note that never ended still fail.
  `python -m unittest tools/board-dev/test_host_usb_midi.py` checks the
  skipping and the void path on synthetic data.
- A case listed in `EXPECTED_FAIL` in `board-scenarios-check.py` reports
  `XFAIL` while it fails and `XPASS` once it passes; neither counts as FAIL.

Each run writes its evidence and a `summary.txt` of PASS/FAIL/VOID lines and
their totals to `target/board-scenarios/<board>-<stamp>/`, and exits non-zero
on any FAIL or VOID. Afterwards the payload stops any `board-keys.py` or
updater switch it started, restores the service, removes the drop-in, clone and
recordings, and checks the live store (every file in it, `patches/` and
`backups/` included). Every run also gets a `restore` check: every payload
launched must leave a last line reading `service=active
live_store_unchanged=yes dropin_left=no gadget_restored=yes clone_mounted=no`.

### Board-side scenarios

The exact thresholds live in `tools/board-dev/board-scenarios-check.py` and
its check modules; this list says what each scenario exercises and what must
hold.

- `boot`: kernel, splash, service, audio and menu-ready times from the journal
  and readiness marker, an advancing playback stream, no Octessera errors or
  failed units, and unchanged live store hashes.
- `save_restore`: changes Grid Bright, Button Bright, Num Style and BPM through
  the menu, restarts, checks the saved files, then turns one more detent to
  show the restarted runtime loaded them.
- `recording`: records about 20 s with Rec A+V while the default patch plays
  and checks the AVI with `ffprobe`/`ffmpeg`: frames at 20 fps against the
  recorded time, matching audio length, moving and non-blank frames,
  non-silent audio. The board copy is deleted.
- `oled`: sets OLED Sleep to 10 s, wakes the display and turns OLED Bright four
  detents. An ftrace instance on the OLED's SPI command bytes checks that the
  contrast is re-sent after the restart, the display goes off on the timer
  with no frame writes while asleep, comes back on with input, and each detent
  sends the next contrast step.
- `soak`: plays the default patch for 25 minutes
  (`OCTESSERA_SCENARIO_SOAK_SECONDS`) with scripted navigation and Aux turns,
  OLED awake, sampled once a minute from CPU 0. It needs 0 underruns, 0 late
  timed events, 0 missed Capacity quanta, no steady fd growth, and flat RSS
  after the first 20 minutes (at most 256 kB of growth over the last 5, and
  not rising at every sample). The 25 minutes are deliberate: memory is locked
  with `MCL_ONFAULT`, so preallocated buffers count toward RSS as they are
  first touched, and RSS warms up for 15 to 20 minutes before it stays put. A
  shorter soak only ever sees the warm-up.
- `keymap`: turns Auto Save on, empties L1's sequencer and types on the grid
  keys (the bottom row, Left Alt + the leftmost key of each row, and
  Left Alt + `;`). The autosaved tiles must be exactly the world-space set
  (x 0..7, y 0), (0, 4..7) and (6, 5).
- `presets`: starts on a clone with presets `A` and `AB`, Auto Save on and View
  on Back off. The presets differ in I1 Gate (301 and 302 ms), not BPM, because
  BPM also moves the tempo-derived delay times. Without Refresh List it runs
  Save As `AC`, turns BPM up three detents, Loads `A` over that unsaved change,
  Renames `AC` to `ACD`, Renames `A` onto `AB` with the overwrite confirmed, and
  Deletes `ACD`. After each step it waits for the store to stay unchanged for 3
  s, longer than the 2.15 s autosave coalesce window, so a save still owed from
  the step before is not taken for this step's own. The edit must save BPM + 15;
  after the load the saved patch must hold every value of `A`'s `runtimeConfig`
  (`presets-diff.log` lists any difference); `ACD` must be byte-identical to the
  saved `AC`, and `AB` to the original `A`; only `AB` may be left.
- `stop_save`: with Auto Save on, turns Grid Bright up two detents and BPM up
  three and stops the service as soon as the last key's mark is written: both
  values must be saved, and systemd's `Stopping` line must come within 200 ms
  of that mark. Then it records 5 s of Audio and stops the service: no
  `.partial.wav` may be left, the take must last at least 4 s and decode
  cleanly, and each stop must return in under 12 s.
- `show_mode`: starts a show from the menu with its length rewritten to 70 s and
  the installed `octessera-show-hold-apply` bind-mounted with a 20 s step, so
  the re-arm runs four times. At 45 s the show must have banked 40 s with
  exactly one release timer armed; the scenario then restarts the service. At
  100 s `length` and `elapsed` must be gone, the radio unblocked, the
  Raspberry's network-health timer active again, and no release run failed. A
  second show ended from the menu must unblock the radio within 5 s and leave no
  `length` and no release timer. The board is off Wi-Fi for about two minutes;
  the cleanup ends any show it left.
- `update_fail`: runs this tree's `octessera-update switch` against scratch
  releases beside the clone (`0.9.91` the binary under test, `0.9.92` a script
  that exits 1, `0.9.93` one that ignores SIGTERM and never reports ready),
  switching to `0.9.91`, back to `0.9.90`, then to each failing one. It clears
  the unit's start limit before each switch; that is needed only while an Orange
  still has a unit older than 8421caec (3 starts in 30 s). After each switch the
  links must point at a release that runs, the service must be ready within 120
  s, the clone's `system.json` and `default.patch.json` must be byte-identical,
  and the message must name the version it ended on; a last restart must load
  the clone. Each fake release carries a versioned probe root file installed
  into a scratch system root (`OCTESSERA_UPDATE_SYSTEM_ROOT`, never `/`), which
  checks the `root-replaced/` and `root-added` bookkeeping after each switch.
  The journal is not checked for errors (the failing releases log them by
  design), and the real `/opt/octessera` links are never touched.
- `fuzz`: types random taps for 5 minutes on the store's own patch, 600 per
  round, each round seeded with the run's seed plus the round number (grid keys
  with and without Alt, the dials, Back, Play, Shift and Fn chords and short
  holds). Set `OCTESSERA_SCENARIO_FUZZ_SEED` to replay a seed from the summary.
  It ends with one known edit, Grid Bright two detents, which must reach the
  clone, so a walk that switched the keyboard off cannot pass silently. The
  drop-in keeps the service away from root's power, device-apply, update,
  setup-portal, Orange storage-control and Live Show Mode paths. It needs no
  panic, no exit other than the restart request (75) (except a plain exit right
  after such a refused power request), no error line other than the sandbox's
  refusals, the service active at the end, and the clone loading after a
  restart. RSS is only reported (see `soak`).
- `resets`: with Auto Save on and the clone's USB and audio outputs at factory
  values (so Factory System asks root for no device change), runs Empty Patch,
  then Factory Patch, turns Grid and Button Bright up two detents each, runs
  Factory System, declines the restart, and stops and starts the service. After
  Empty Patch every layer must be `none`; after Factory Patch the saved patch
  must hold every non-null value of the patch half of
  `config/defaults/base.json` (BPM-derived delay times are left out, and
  `sound.optimizeFor` stays with System). After the restart the changed System
  values must be back at the factory ones, so the exit save did not write the
  old values back. Exactly one new `system.json.pre-reset-*` copy must be kept,
  as a copy, and a root loop polling every 20 ms must never find `system.json`
  missing. On the Raspberry, Factory System turns Bluetooth off and with it the
  uinput keyboard, so the dialog stays open; either way the app's MainPID must
  not change.
- `bad_stores`: a System file with an unknown top-level key, one with an
  unknown key in `runtimeConfig`, and a patch cut to half its bytes must each
  stop at the restore screen: the journal announces it once, systemd does not
  restart the app, and the files stay byte-identical. The screen's choices take
  only the hardware encoders; `store_fault/tests.rs` covers what each choice
  writes.
- `full_card`: copies the clone onto a 16 MB ext4 loop image, fills it to
  48 kB free and, with Auto Save on, runs Save As and turns Grid Bright and
  BPM. Every `.json` must stay non-empty and parseable; the small System file
  must take the new Grid Bright while the 157 kB patch keeps its old BPM, and
  the journal must say `No space left`. After the filler is removed, the
  retried autosave must write the new BPM and a second Save As must add one
  preset, in the same process.

Two UAT cases are runner tests instead of scenarios: bindings across an FX
type change
(`a_bus_slot_binding_keeps_the_patch_valid_after_the_slot_type_changes`,
`a_play_fx_binding_keeps_the_patch_valid_after_the_play_fx_type_changes`), and
Backup and restore over HTTP, which needs the transfer code only the OLED
shows (`user_data_transfer` and `user_data_restore` tests).

### Host-driven USB scenarios

The MIDI scenarios (`usb_midi` through `tempo_mod`) also need no underruns and
no late timed events in the journal between their gates, like the timing smoke.
The `usb_audio*` scenarios check underruns only: `usb_audio` during the level
take, `usb_audio_fx` while the tape stop is held, and `usb_audio_hold` for the
whole take.

- `usb_midi`: external sync, Follow S/S and Send MIDI All L1
  steps a Drum on every bottom tile at 1/8 (its kick mirrored on channel 1), L2
  a MIDI Drum on channel 10 with two stamped tiles and a 150 ms Gate.
  `host_usb_midi.py` sends Start and 24 PPQN clock at 100 BPM for 120 s, 140
  BPM for 60 s, then Stop. It needs 300 ± 2 ms between notes at 100 BPM, under
  2 ms of drift against the host clock, 214.29 ± 2 ms from one bar after the
  tempo change, 100 ms mirrored and 150 ms MIDI Drum notes (± 3 ms), and after
  Stop every note ended and nothing more for 2.7 s. A second pass with Swing
  4:5 needs the offbeat on clock pulse 11 (275 / 325 ms).
- `usb_midi_cc`: `usb_midi` with CC1 on any channel mapped to the Drum's Vel Scale, sent
  at 16, 48 and 96 for 12 s each at 100 BPM. From one step after each CC, the
  mirrored Drum must play a single velocity, rising with the CC values.
- `usb_looper`: the `usb_midi` rig with Auto Save on and L1 an empty 8-step
  1/8 Looper on a Synth with Hold. Keyboard notes at 10 ms, early in step 3,
  late in step 5, and one 1 s after Stop must each sound once live and replay
  once a pass within half a step of the press time; the autosaved steps must
  hold one press and one release per tile, on steps 1, 3, 6 and, for the
  stopped tap, the step the loop waits on (1).
- `usb_notes_in`: L1 a Keys layer on slot 1, a Synth with Hold, whose tiles play
  notes 60 to 123, and L2 stepping slot 5, a MIDI Inst. on channel 1, on note 60.
  The host plays 20 keys, 10 with a 5 ms echo, holds key 60 and releases it 2 ms
  after the sequenced note-off, then plays 10 with an 80 ms echo and sends Stop. Every key needs its mirrored note-on and a
  note-off within 1 s of the release, echoed keys at most 2 mirrored note-ons,
  every mirrored note 60 ended within 1 s of its release, and nothing from 1 s
  after Stop. The remaining Notes In cases are runner tests
  (`notes_in_off_ignores_notes_and_switching_it_off_releases_held_ones`,
  `stop_releases_held_keyboard_notes`,
  `panic_releases_held_keyboard_notes`,
  `a_sampler_slot_plays_only_notes_36_to_43`).
- `usb_hold_trig`: only the store's Life layer, with Note Preview on, On none,
  Stays On = note on and Off = note off for a Synth with Hold, seeded so one
  cell stays lit for one step. Exactly one mirrored Hold note must sound,
  lasting that step (150 ± 3 ms at 100 BPM), and end at least 1 s before Stop.
  (With Off at `none` a Stays On note keeps sounding by design.) It uses the
  same void rule as `usb_midi`.
- `usb_echo_repeat`: Notes In on, L2 stepping C4 every 1/16 (Gate 150 ms) and L1
  a Keys layer on the same slot, first on a MIDI Inst., then on a Synth mirrored
  by Send MIDI All. `host_usb_midi_echo.py` echoes every note back after 3 ms at
  120 BPM, then sends Stop. It needs one C4 per step (32), none after Stop, and
  no echoed note-off cutting a C4 short (each paired note lasts at least
  100 ms). With the MIDI Inst., stopped: 10 key-60 presses 60 ms apart must all
  be forwarded, a press 150 ms after a sequenced C4 must not be (the 250 ms
  own-note rule), and a key held 1 s through a 200 ms echo must come out
  as exactly one note-on and one note-off.
- `usb_two_layers`: a Synth with Hold mirrored by Send MIDI All, and two
  scanning layers on note 60 overlapping on row 0. `host_usb_midi_layers.py`
  clocks five 8-step passes with L1 selected, then L2. Passes 2-4 must release
  note 60 by their last step and play the same notes on the same steps, nothing
  may sound after Stop, and the pattern must not depend on the selected layer.
- `tempo_mod`: the store's own patch on the internal clock with Clock Out on
  USB MIDI, Link LFO 1 on BPM (1/4, depth 75%) and CC1 on BPM. The host sweeps
  CC1 0-127-0 four times, the last stopping at 64, and records the clock out.
  From 1 s after the last CC, the clock must average the held BPM (about
  140.8) within 3 BPM per pulse and still swing by at least 20 BPM, with at
  most 1 pulse per runtime dispatch (the peak 240 BPM pulses every 10.4 ms and
  the runtime dispatches every 8 ms, so a second pulse in one dispatch means
  the runtime fell behind). After Stop, the saved patch must hold the
  held BPM within 1, not an LFO value.
- `usb_audio`: USB Audio on in the clone, gadget rebuilt. `host_usb_audio.py`
  records 90 s of the store's own patch through WASAPI exclusive mode (shared
  mode runs the Windows microphone effects, which reshape the level). It needs
  RMS within 3 dB of the first run's baseline
  (`target/board-scenarios/usb-audio-baseline-<board>.json`), no exact-zero
  run of 64 frames or more while sounding, no full-scale sample and no
  underruns; the first 2 s are reported apart as `startup_gaps`. Then synth
  notes pushed past full scale must show flat-topped full-scale runs while a
  Rec A+V take shows the red `CLIP` in the OLED header, and after Master Vol
  goes down to 20, `CLIP` must clear 2 to 3 s after the last clipped sample.
- `usb_audio_fx`: `usb_audio` with a tape stop on master mapped to Play FX
  tile (3, 3), held for 6 s through `board-keys.py`. The level must fall at
  least 20 dB below the take's opening level for 3 s or more and come back
  within 3 dB of it after the release.
- `usb_audio_hold`: `usb_audio` with L1 scanning row 0 on a Sampler with Hold
  that loops a sustained sample, routed direct. `board-keys.py` taps the bottom
  row's eight keys about 11 s in, so every tile goes dark while the transport
  runs on. The take must sound from its start with no block below -60 dBFS and
  no exact-zero run of 64 frames before the taps, stop within the tap window,
  and stay below -60 dBFS for its last 6 s.
