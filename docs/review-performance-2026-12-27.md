# Performance review: faster, with the same looks

Done 2026-12-27 by Claude (Opus 5.6) at `9a3fefc`. No code was changed. For this
review the lean is 95% cutting-edge, as Alex asked. Each step says which side it's on.

Each claim says how it was checked: **measured**, **read** (in the source), or
**estimate**. Effort: S is under a day, M a few days, L a week or more.

## Summary

1. **Blur is the main cost, and much of it draws nothing anyone sees.** A moving
   window that is out of reach of the dock's visible glass still takes about 12 times
   the GPU time (0.65 → 7.8 ms a frame), because the dock's and the panel's
   *invisible* surfaces count as glass.
2. **A spinner in a terminal's title redraws the whole window.** 24 times the pixels
   and about 8 times the GPU time a frame, compared with no Lux title bar.
3. **Volume and brightness keys start a whole GTK program per press,** then up to four
   `wpctl` processes, also while the key repeats.
4. **The dock asks for the full window list over and over during a window drag,** even
   with hiding off, when it doesn't need positions.
5. **Idle is already good.** The four shell processes together use under 0.1% of a
   core. Memory is the thing to work on there: 295 MB for the four.

**Start with steps 1, 2, 4 and 5.** They are small or medium, and change no pixel.

**Done since:** steps 1, 4, 5 and 22, on the same day ("Blur only where the glass is" in
`decisions.md`). Step 3 matters less now: the buffer is only used while glass is drawn again.

## Measurements

Private headless Wayfire on the real GPU (Apple M2), 2880x1800 at scale 2, 120 Hz.
GPU time comes from timestamps in a scratch plugin; values are medians.

### Frames while something moves

Two runs each, with a freshly started panel and dock.

| Moving window | No blur: GPU | lux-glass: GPU | Wayfire's blur: GPU | No blur: fps | lux-glass: fps |
|---|---|---|---|---|---|
| Clear of all glass | 0.5–0.6 ms | 0.6–0.7 ms | 0.7 ms | 118 | 117–118 |
| 1000x600, bottom at y=700 | 0.6–0.7 ms | **7.8 ms** | 8.2–8.7 ms | 116–117 | **72–81** |
| Full screen, behind panel and dock | 1.0 ms | **5.7–6.5 ms** | 5.1–6.2 ms | 116–117 | **65–78** |

In the second row the visible dock starts near y=832 and the blur reaches 72 px, so
nothing visible needed a new blur. The dock's window starts at y=749.

With `kawase_iterations = 2` that row drops to 0.7 ms, because the reach halves and no
longer touches the dock's window. That confirms the cause.

### The rest

| What | Result |
|---|---|
| foot, title changing 10 times a second | 2.37 Mpx and 5.9 ms GPU a frame; without `lux-decoration` 0.10 Mpx and 0.7 ms |
| `lux-shell volume up`, shell running | 40 ms before the running shell can act (25 ms with LTO) |
| One `wpctl get-volume` | 10–18 ms |
| Dock while a window is dragged | 25 ms of CPU a second, 248 wakeups a second (idle: 0.35 ms, 3.8) |
| Memory (PSS) | shell 117 MB, dock 86, notifications 81, bridge 11 |
| Start to first window | shell about 290 ms, dock about 190–225 ms |
| Fat LTO, one codegen unit, stripped | binaries 40–54% smaller; start time not measurably different |

**Limits.** The laptop was on battery with a VM running, and GPU clocks vary, so trust
the ratios more than the milliseconds. A headless output has no real display timing:
latency, direct scanout and power are not measured. The scratch dock had few icons.
LTO's 25 ms was measured after the plain build, not alternating with it.

## Steps, in order

### Now: large gains, same pixels

**1. Blur only where there is glass.** M, cutting-edge. *Cause measured, fix not built.*
Give `lux-glass` the visible glass rectangle of each surface, and use it in both the
damage padding (`lux-glass.cpp:743`) and the blur itself. The dock already computes its
area for the input region (`shell/src/dock/view.rs:732`). The panel has no glass to blur
while it is fully clear. Pass the rectangle over IPC first; `ext-background-effect-v1`
is the standard way later, but Wayfire's source has no trace of it yet.
*Done with the protocol instead:* GTK 4.24 and Vicinae already speak it, so only the
plugin's side was missing.
*Done when:* row two of the table is under 1 ms, and screenshots are identical.

**2. Keep the blurred background.** M–L, cutting-edge. *Read; gain is an estimate.*
`lux-glass` blurs again when only the surface on top changed: a clock tick, dock
magnification, a pane's contents. Keep the blurred texture per surface, and rebuild it
only when something behind it changes. niri ships a version of this idea ("xray":
blur the wallpaper once and reuse it), but that ignores windows behind the glass; Lux
should keep them, so its looks don't change.
It doesn't help with video behind glass; step 1 and step 3 do.

**3. Save only the pixels that need saving.** S, stable. *Read.*
`lux-glass.cpp:502` allocates a buffer of the whole screen's size to protect a border.
Allocate the padded region instead.

**4. Damage only the title bar when a title changes.** S, stable. *Measured.*
`lux-decoration.cpp:257` calls `damage_all()`. Damage the title strip, and nothing if
the drawn text is the same. Also check the two calls at lines 374 and 376, which run on
each focus and size change.
*Done:* a changing title draws 0.36 Mpx again instead of 1.81 (`dev/bench.sh title`), most of it the
room Wayfire's `blur` plugin adds around all damage. GPU time went from 1.2 to 0.8 ms a frame: the 5.9 ms
above was mostly blur under the dock, gone with step 1. The other two calls stay: they
run once per change, and then the shadow does look different.

**5. Handle volume and brightness keys without starting programs.** M, cutting-edge.
*Measured in part.*
Let a small plugin send the key over a socket the shell already listens on, with
`lux-shell volume up` as the fallback when the shell is gone. In the shell, talk to
PipeWire directly instead of `wpctl` (`shell/src/audio/mod.rs`), and keep logind's
D-Bus proxy in `backlight.rs` instead of making it on each step.
*Estimate:* from about 80–110 ms to under 10 ms per press.
The `pipewire` crate needs an entry in `docs/decisions.md`.
*Done, without a plugin:* Wayfire's `command` plugin can send the keys over its IPC. The volume
changes 6 ms after a press instead of 63, and the pop-up is there after 10 ms instead of 103.

**6. Stop polling windows when the dock never hides.** S, stable. *Measured.*
`dock/model.rs:125` runs `wayfire::watch_views`, which asks for every window's details
after each move. Start it only when a hiding mode is on, and then apply the event's own
data instead of asking for the full list.

**7. Turn on LTO.** S, stable. *Measured.*
Add to `shell/Cargo.toml`: `lto = "fat"`, `codegen-units = 1`, `strip = "symbols"`.
Expect smaller files and quicker short-lived commands, not a faster start. The build took
63 s against 38 s. Keep separate debug symbols if crash reports need them.

### Next: smoother and more immediate

**8. Paint later in the frame.** S to try, cutting-edge. *Read; needs a real screen.*
Wayfire's `max_render_time` is off, so it paints as soon as a frame begins and what apps
draw waits for the next one. Try `core/max_render_time` with
`workarounds/dynamic_repaint_delay = true`. It can save up to about one refresh: 16 ms
at 60 Hz. **Do step 1 first:** 8 ms paints leave no room for it and would drop frames.
Way back: one setting.

**9. A frame scheduler that knows GPU time.** L, cutting-edge. *Read.*
Wayfire's render manager has a TODO for GPU timers. The scratch plugin here shows that
timestamps work on this GPU. Offer it to Wayfire: Lux only carries merged patches.

**10. Magnify dock icons with a transform.** M, cutting-edge. *Read.*
`dock/item.rs:142` calls `set_pixel_size` for each icon on each frame, which lays out
the row again. Load icons once at the largest size and scale them while drawing, in a
custom layout. Compare screenshots at rest: scaled icons can look softer.

**11. Scale window previews on the GPU.** M–L, cutting-edge. *Read.*
`dock/previews.rs` copies each window at full size through shared memory every second,
then shrinks it on the CPU. Let the compositor draw it small and pass a dmabuf.

**12. Try fewer blur passes, by eye.** S, cutting-edge. *Speed measured, looks not.*
Two iterations with a larger offset may look the same: behind the panel and dock it
took 6.0 ms against 6.8–7.2. The gain is small once step 1 is in. Only if Alex can't
tell them apart.

**13. Test adaptive sync, direct scanout and opaque-region damage.** S each,
cutting-edge. *Read; needs real screens.*
`vrr` and `enable_opaque_region_damage_optimizations` are off by default. Check that a
full-screen video or game reaches the screen without being composited. Turn each on
only after a test for flicker and leftover pixels.

### Memory and startup

**14. Put the wallpaper outside GTK.** M, cutting-edge. *Read; gain is an estimate.*
The shell keeps the decoded picture (44–59 MB at 5120x2880) as well as its texture, and
reads it through a file into a `Vec`. Pass a memfd from the decoder, attach it to a plain
Wayland surface and drop the copy. Write the lock screen's JPEG only when the picture
changes.

**15. Start the session with fewer steps in a row.** M, cutting-edge. *Read.*
`session/lux-session` runs many `gsettings`, `systemctl` and `flatpak` commands before
Wayfire starts. Time it first with `systemd-analyze --user` and timestamps. Then start
Wayfire early and do the rest beside it, except what sets its environment.

**16. Give the desktop priority under load.** S, cutting-edge. *Read.*
The units in `session/systemd/` set no weights. Put Wayfire and the shell in a slice with
a higher `CPUWeight` and `IOWeight` and some `MemoryLow`; start weather, events and
Vicinae after the panel is up. Then test real-time priority for Wayfire's main thread:
it needs a limit, so a hang can't lock the machine.

**17. Ship compiled shaders.** M, cutting-edge. *Read.*
The panes are opened off-screen 2 s after the start to compile shaders. Test whether
Mesa's disk cache already covers that on a second login. If so, prewarm only when
the driver or GTK changed.

**18. Update the clock once a minute.** S, stable. *Read.*
`clock.rs:93` wakes each second, per screen. Wait for the next minute, and watch for
clock changes and resume with a timerfd. A tiny gain, but it lets the CPU sleep.

### Image experiments

Each is one change with a boot entry to go back to. Keep one only if step 22 shows a gain.

- **19. `sched_ext`** (S, cutting-edge): try `scx_lavd` or `scx_bpfland` while compiling.
  If the scheduler exits, the kernel falls back to its own.
- **20. Memory pressure** (S, cutting-edge): this machine's kernel has no MGLRU, and zswap
  is off beside 8 GB of zram. Compare zram settings and MGLRU on the image's kernel.
- **21. Profile-guided builds** (M, cutting-edge): LTO for Wayfire and its plugins, then
  PGO trained on step 22's scenes. Expect little until the GPU work is done. Penguin Mail
  is built with `lto=off` and 64 codegen units (`apps/build-penguin.sh:57`), and
  `apps/build-din.sh` sets no build type: fix both for release images.

### Keep the gains

**22. A benchmark in `dev/`.** M, stable. Do it alongside step 1.
Turn the scratch setup into `dev/bench.sh`: headless session, test window, GPU
timestamps, wakeups and memory. Record GPU ms per scene, and check looks with
screenshots before and after. CI has no GPU, so there check only pixels redrawn and the
number of wakeups. It must restart the shell for each variant and check that glass is
loaded: missing either gave false results during this review.

**23. Measure battery life.** S, stable. Watts at idle, while scrolling and with video, on
the `luxdev` session, before and after steps 1–4. Nobody has measured this yet.

## Bigger bets

- **Vulkan.** Wayfire 0.11 has experimental Vulkan effects, and its color-managed HDR
  needs that renderer. `lux-glass` is GLES only, so this means writing it again. Do step 1
  and 2 first, with the caching kept apart from the drawing, so only the shaders change. L.
- **Glass on its own hardware plane.** With a cached blur, the panel and dock could go to
  display planes, and a video behind them would need no compositing. It depends on the
  display hardware and on wlroots. Research only.
- **One program file for all shell processes.** Still separate processes, so a crash stays
  contained, but shared code pages. Most memory here is private (62–98 MB each for the
  three with windows), so measure before doing it: the gain is probably small.

## What to leave alone

- Separate processes, GTK4 and Wayfire: nothing measured here argues against them.
- Battery, network, sharing and the bridge: they wait for events and cost almost nothing.
- Timers in recording and capture: they run only while in use.
- The title bars' drawing: its textures are cached well. Only the damage is too large.

## A note for testing on this laptop

The toolbox's Mesa has no driver for this machine's GPU (kernel driver `aurora`), so
headless Wayfire in `lux-dev` drew in software. **Speed or smoothness judged there may be
wrong.** This review pointed the test process at the host's Mesa through
`/run/host/usr/lib64`, read-only. `dev/bench.sh` should do that and refuse to run in
software.

## Sources

[Wayfire 0.11](https://wayfire.org/2026/07/24/Wayfire-0-11.html) ·
[Wayfire 0.5, `max_render_time`](https://wayfire.org/2020/08/04/Wayfire-0-5.html) ·
[niri's window effects](https://github.com/niri-wm/niri/wiki/Window-Effects)
