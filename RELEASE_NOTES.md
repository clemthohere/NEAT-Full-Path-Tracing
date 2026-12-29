# NEAT v0.16.0 · Version 16: path tracing on by default, closer to the exact light

Real-time path tracing is why NEAT exists, so this version switches it on for everybody, at the preset **Normal**. It is also closer to the exact light, calmer on wet roads at night, and faster than in version 15.

**NVIDIA RTX only.** Bring your own legally obtained game files: none are included here.

## Highlights

- **Path tracing on by default.** The launcher explains the four levels, and F10 changes the level or switches it off while you play. If you chose Off or another level before, it stays that way.
- **Close to the exact light:** in our test pictures, a street at noon has 99 % of the light that NEAT's own reference path tracer finds there, trees and leaves 97 %, a dry street at night 98 %. A wet street at night is the weakest, with 89 %.
- **Wet roads at night:** the streaks of signs, signals and street lamps stand calmly in the road and change colour together with the signal.
- **Rain and fog:** rain falls as whole, soft streaks. Fog, haze and covered places have the title's own light with path tracing too.
- **Distant signs:** thin letters no longer flicker in rain at night.
- **Launcher:** a new design, next to no computing power while it is open, and a note under Play when the next start will be a slow one.

## Path tracing levels

| Level | Light paths per pixel, at most | Bounces, up to |
| --- | ---: | ---: |
| Light | 1 on every other pixel | 3 |
| **Normal** (default) | 1 | 6 |
| High | 2 | 6 |
| Max | 4 | 8 |

Higher levels also test more lamps and let light travel farther. Only Normal has been measured in this version.

## Speed, without Frame Generation

RTX 5080 Laptop at 2560 × 1440 with DLSS Performance, on a scripted 72 km/h drive along a city street without traffic (average frame rate, version 15 in brackets):

| | Noon | Rainy night |
| --- | ---: | ---: |
| Path tracing Normal | **38.6 fps** (37.5) | **36.7 fps** (33.7) |
| Path tracing off | **48.0 fps** (46.0) | **49.1 fps** (45.9) |

Without path tracing, on a scripted walk at 1440p, version 16 averaged 49.1 fps, and Hustler 0.1.5, the renderer NEAT began with, 42.3 (one run each). The [README](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/blob/hustler-NEAT-path-tracing/README.md#how-neat-compares) has the details, the comparison with other projects, and where they are ahead.

## Install

1. Extract `neat-win64.zip` into a writable folder **outside** your game folder.
2. Start `neat-launcher.exe`, choose your game folder, and click **Install Missing**.
3. Click **Play**. NEAT first builds its program and shaders from your copy, which takes a few minutes.

**The first session is slow and stutters** on a new installation, because pipelines are compiled as they appear. The screen stays black, with a loading circle that can stand still: about four minutes on our test PC with 16 processor cores, longer with fewer. That is the compiler at work, so let it finish. Path tracing is on as soon as the world is there. The second start compiles everything before play: allow 10 to 15 minutes with 16 processor cores and more with fewer. After that, starts are quick.

**You need** Windows 11 24H2 or newer, a processor with AVX2, 16 GB of RAM, an NVIDIA RTX card with a current driver and Resizable BAR on, about 20 GB of free storage for shaders, and a page file under Windows' control with room to grow.

**Updating:** the launcher offers this version by itself, and your settings and saves stay. If you come from v0.2.0, a banner then says that NEAT's native program is missing: click **Install again & Restart** once.

## Known issues

- Wet roads at night are too dark and too smooth with path tracing: the wide shine of headlights is mostly missing, and the streaks of lamps and signals are too weak.
- Skin looks too smooth from close by, and bathrooms lack some red light.
- While you drive through rain, streaks close to the camera can look like ladders, and ground that has just come into view can show small squares of light for a moment.
- NEAT has only been tested on a card with 16 GB. Path tracing takes 644 MiB of graphics memory (1,359 MiB at higher render sizes), so on a card with 8 to 10 GB, try it off if textures stay blurry or the game slows down.
- HDR has not been checked on an HDR display.

## About the download

GitHub built these files from the [public source](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/tree/v0.16.0). They are not signed, so Windows may warn you. Compare the ZIP with `SHA256SUMS.txt` if you want to be sure.

NEAT stands on the work of Hustler, VODKA, larp, VIPT, Tequila, larp-more-better, Darner, VISE, whibwhi, Beer, Fidelity and Whiskey. See [License and credits](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/blob/hustler-NEAT-path-tracing/README.md#license-and-credits).
