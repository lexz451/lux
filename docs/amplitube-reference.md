# AmpliTube under Wine: a setup that works

2026-12-22. Alex's own Fedora 45 machine runs AmpliTube 5 (x86_64), played
through a Focusrite Scarlett Solo. It was read, not changed or run, for this
note. It is the reference for the Wine and the sound decisions in
`decisions.md`: Lux should give the same result without any of the handwork
below.

## What it is made of

| Part | There |
| --- | --- |
| Wine | 11.23 from the COPR `patrickl/wine-staging-dev`, not Fedora's build |
| ASIO | `pipewire-wineasio` 1.3.0, same COPR: Windows sound straight to PipeWire's JACK side |
| Plugins in Linux DAWs | `yabridge` 5.1.1 (a git build), same COPR; AmpliTube's VST3 is bridged |
| Host for the plugin | Carla |
| Sound server | Fedora's PipeWire 1.6 with its JACK libraries |
| Wine prefix | one of its own for AmpliTube, 64-bit |
| Installing and activating | IK Product Manager, in the same prefix |
| Real-time priority | the user is in the `pipewire` group: priority 70, 4 GB locked memory |
| Kernel | Fedora's normal one, booted with `preempt=full` |
| Processor | performance governor, tuned's `throughput-performance` |

## What had to be done by hand

A start script does all of this before each launch:

1. **Buffer:** 256 samples at 48 kHz (5.3 ms a cycle), in PipeWire's latency
   request, WineASIO's registry key and AmpliTube's settings file, which must
   agree. 128 (2.7 ms) dropped out under heavy load.
2. **AmpliTube's sound settings** are written into its settings file (ASIO,
   WineASIO, input and output channels), because its drop-down menus don't
   open under Wine on GNOME. To check on Wayfire.
3. **Wine's own sound driver is set to ALSA.** The PulseAudio one asks every
   virtual device at start and hung for a minute when one didn't answer. No
   driver at all crashes Wine 11.
4. **Wiring:** WineASIO doesn't connect itself; the script waits for its ports
   and links the interface's instrument input and the headphone output.
5. **Leftovers:** logging out with AmpliTube open can leave it running without
   a window, and every new start is then handed to that copy. The script finds
   and ends it.

The installer's own menu entry skips all of this, so there are two entries for
AmpliTube, and only one works well.

## What that asks of Lux

- Wine, an ASIO driver and yabridge that are built for each other. Fedora has
  only Wine. Either rely on that COPR, or build the three ourselves: to settle.
- One place for the buffer size and rate that PipeWire, WineASIO and the
  program all follow, on the sound page in Settings. Done 2026-12-23 for
  PipeWire. WineASIO is a JACK program: with "Fixed buffersize" on, its default,
  it should follow without a registry key. To check with Wine.
- Instrument input and output connected by themselves, to whatever interface
  is plugged in, and again after it is unplugged.
- Real-time priority as an image default (done 2026-12-23; `preempt=full` turned
  out to make no difference, see `decisions.md`), and full processor speed only
  while such a program runs.
- Programs of a session ended at logout, Wine's too.
- One menu entry per program, the one that works.

## The test

Install through IK Product Manager, activate, play, on a fresh Lux: no
terminal, no file edited, menus open, no dropouts for ten minutes at 256
samples with a browser playing video, then at 128. Measure the round trip, and
do the same with the plugin in a DAW. Activating uses one of the license's
machines, so ask Alex first.

## On Lux, 2026-12-28

In `luxdev`'s real session on the same computer (Ryzen 9 9900X, Scarlett Solo 4th Gen, Fedora 45), with Wine 11.23 from
the COPR. `session/lux-amplitube` replaces the start script, `decisions.md` has the reasons. AmpliTube 5.12.1, installed and
authorized by Alex through IK Product Manager 1.1.16, plays the guitar here. IK's server gives the installer only to a browser.

| By hand there | Here |
| --- | --- |
| Buffer and rate in three places | read from PipeWire at the start; a change in Settings while it runs is followed |
| AmpliTube's settings file | nothing: it chooses WineASIO by itself, and its menus and drop-downs open under Wayfire, with the mouse too |
| Wine's own sound driver is ALSA | set when the prefix is made |
| Wiring | WineASIO connects the default devices; made again when the interface is back |
| Leftovers after logging out | a systemd unit that ends with the session |
| Two menu entries | one: Wine makes none in this prefix |
| `pipewire` group | not needed to start or for real-time priority (rtkit gives 20) |

With AmpliTube, Alex playing through its default amplifier, a video with sound running in Brave, 48 kHz:

| Buffer | Time | PipeWire's errors | AmpliTube's part of each cycle, median and most |
| --- | --- | --- | --- |
| 256 | 10 min | 0 | 0.22 and 0.38 ms of 5.3 |
| 128 | 10 min | 0 | 0.11 and 0.19 ms of 2.7 |

Alex heard no clicks in either. The buffer was changed from 256 to 128 and back while it played: a short gap, then the sound goes on.

With `dev/asio-test.c`, which burns half of each cycle, three of 24 threads busy with something else:

| Buffer at 48 kHz | Time | Cycles, expected | Errors | Longest gap |
| --- | --- | --- | --- | --- |
| 256 | 40 s | 7504, 7500 | 0 | 9.7 ms (a cycle is 5.3) |
| 128 | 40 s | 15008, 15000 | 0 | 7.5 ms (a cycle is 2.7), one gap over two cycles |
| 64 | 10 s | 7502, 7500 | 0 | 3.8 ms (a cycle is 1.3), one gap over two cycles |

The round trip, measured with a cable from the Scarlett's first line output to its first input (`asio-test.exe 24 0 loop`,
119 clicks each, 48 kHz):

| Buffer | Measured, middle | From, to | What WineASIO reports, in and out together |
| --- | --- | --- | --- |
| 256 | 1617 samples, 33.7 ms | 1491, 1698 | 768 samples, 16 ms |
| 128 | 1325 samples, 27.6 ms | 1187, 1387 | 448 to 512 samples, 9.3 to 10.7 ms |

That is about 17 ms more than reported, for two reasons:

- About 14 ms wait in the kernel's USB driver, which PipeWire doesn't count. How much depends on the size of the hardware
  buffer. Measured with `aplay` and silence, periods of 128 samples: 670 to 770 samples with 8 periods or more (PipeWire takes
  256), about 460 with 4, 330 with 3, 200 with 2. PipeWire can't run a longer buffer than half of the hardware's, so
  a small one (`api.alsa.period-num`) would force a short buffer on all sound of the interface. Not tried with PipeWire.
- One more buffer goes by between the program and PipeWire's port: at the ports the round trip was about 1350 samples at 256.

Alex plays with 34 ms and hears no delay, so it stays as it is (2026-12-28). If playing ever feels late, which shows
first in fast muted notes to a metronome, in this order:

1. Settings > Sound, Buffer Size 128: 6 ms less, no dropouts in ten minutes.
2. A smaller hardware buffer for the interface: `api.alsa.period-num` 4 with periods of 128, in a WirePlumber rule for that
   device. By the numbers above 4 to 5 ms less, up to 8 with 3 periods. All its sound then runs at 256 samples or less, so
   try videos and calls too. On the live node first (`pw-cli set-param`), which unplugging takes back.
3. The extra buffer in WineASIO: 5 ms at 256, 3 at 128. Not looked into.

Measure each with the cable again.

The delay moves by up to 200 samples in the first ten seconds or so after a start, and then stays.

What went wrong with the packages as they are:

- `wineasio-register` does nothing with Wine 11 and says it went well: it looks for `wine64`.
- WineASIO hangs at the start where little memory may be locked, crashes the program when the buffer or rate changes, and
  when `WINEASIO_CLIENT_NAME` is longer than 5 letters. `apps/patches/wineasio/` fixes these.

The Scarlett was unplugged while it played and plugged in again nine seconds later: guitar and headphones were connected
again within 0.2 s of its ports being back. Meanwhile AmpliTube plays through another output, here the monitor's.

Good to know:

- AmpliTube is silent while its settings panel is open. It opened by itself at the first starts, which were all ended
  without closing the program. After a normal end it stayed closed.
- "Couldn't open the input device!" came once, while Wine's other sound was kept from the interface for a test. Not
  with a normal start.
- Pasting into Wine's windows needs `lux-x11-paste`.
- A song for the recorder is dragged onto its track area; 5.12.1 has no menu entry for it. With Wine 12 that needs `lux-x11-drop`.
  Without it, a Files window on X11 does: `nautilus -q; GDK_BACKEND=x11 nautilus`.

Started from the menu entry, before and after a logout with AmpliTube open: sound both times, and the settings panel stayed
closed. At the logout two copies were open. Both units ended within 0.1 s, and nothing of Wine from before was left.

Closing its window ends all of it: no unit and no Wine process was left (checked twice).

Starting it while it is open brings its window to the front. Until 2026-12-29 that started a second full copy (1.4 GB), and
both played into the interface.

Open, in `roadmap.md`: the plugin in a DAW.

Wine 12.0-rc3, which the COPR has since 2026-12: WineASIO as built with 11.23 works with it, also when the buffer changes
(`dev/asio-test.c` on a PipeWire without hardware), and so does pasting. AmpliTube itself wasn't tried with it. The COPR no longer has
11.23; Fedora's updates do.
