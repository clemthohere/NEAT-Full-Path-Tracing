# NEAT v0.17.0 · Version 17: calmer wet roads and rain

A small step on top of [version 16](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/releases/tag/v0.16.0), which switched path tracing on by default and brought the new launcher.

> **Released before all of its long tests had ended.** The comparison with NEAT's reference path tracer and with version 16's speed on the same walk are still to come. If something goes wrong, [version 16](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/releases/tag/v0.16.0) stays available.

**NVIDIA RTX only.** Bring your own legally obtained game files: none are included here.

## What is new

- **Wet ground at night:** ground that has just come into view is calmer. In our test scenes its small squares of light are gone, and it is far less too bright after the camera has moved backwards.
- **Lamps and signals far down a wet road** keep their reflection on a rainy night: glints of the road close by no longer push them out. Their streaks are still too weak.
- **Rain from a car:** streaks lie the way the drops fall. Farther drops are clean streaks instead of ladders of dots. Drops close to the camera still look like small ladders.

The two changes to wet roads came in last and have hardly been seen in the game yet.

## Speed

About as fast as version 16, and not faster. Path tracing's own work takes 7.7 ms a frame by day, as in version 16, and 11.1 ms on a rainy night, 0.5 to 0.9 ms more (RTX 5080 Laptop, 1440p, DLSS Performance).

The first drives averaged 36.4 fps at noon and 31.2 fps on a rainy night with path tracing on Normal, without Frame Generation. They met more traffic than version 16's drives (38.6 and 36.7 fps), so the two do not compare directly. The [README](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/blob/hustler-NEAT-path-tracing/README.md#benchmarks) has all figures.

## Install

1. Extract `neat-win64.zip` into a writable folder **outside** your game folder.
2. Start `neat-launcher.exe`, choose your game folder, and click **Install Missing**.
3. Click **Play**. NEAT first builds its program and shaders from your copy, which takes a few minutes.

**The first session is slow and stutters** on a new installation, because pipelines are compiled as they appear. The screen stays black, with a loading circle that can stand still: about four minutes on our test PC with 16 processor cores, longer with fewer. That is the compiler at work, so let it finish. Path tracing is on as soon as the world is there. The second start compiles everything before play: allow 10 to 15 minutes with 16 processor cores and more with fewer. After that, starts are quick.

**You need** Windows 11 24H2 or newer, a processor with AVX2, 16 GB of RAM, an NVIDIA RTX card with a current driver and Resizable BAR on, about 20 GB of free storage for shaders, and a page file under Windows' control with room to grow.

**Updating:** the launcher offers this version by itself, and your settings and saves stay. The first start of version 17 compiles what changed before play. If you come from version 16, expect a few minutes for that, once. If you come from v0.2.0, a banner then says that NEAT's native program is missing: click **Install again & Restart** once.

## Known issues

- Wet roads at night are too dark and too smooth with path tracing: the wide shine of headlights is mostly missing, and the streaks of lamps and signals are too weak.
- Wet ground at night can be too bright for a moment when the camera stops after moving fast.
- While you drive through rain, drops close to the camera look like small ladders, and bright streaks can have a stepped edge.
- Skin looks too smooth from close by, hair in the shade is too dark, and bathrooms lack some red light.
- NEAT has only been tested on a card with 16 GB. Path tracing takes 646 MiB of graphics memory (1,364 MiB at higher render sizes), so on a card with 8 to 10 GB, try it off if textures stay blurry or the game slows down.
- HDR has not been checked on an HDR display.

## About the download

GitHub built these files from the [public source](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/tree/v0.17.0). They are not signed, so Windows may warn you. Compare the ZIP with `SHA256SUMS.txt` if you want to be sure.

NEAT stands on the work of Hustler, VODKA, larp, VIPT, Tequila, larp-more-better, Darner, VISE, whibwhi, Beer, Fidelity and Whiskey. See [License and credits](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/blob/hustler-NEAT-path-tracing/README.md#license-and-credits).
