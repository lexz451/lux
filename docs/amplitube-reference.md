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
  program all follow, on the sound page in Lux Settings. Done 2026-12-23 for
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
