<p align="center">
  <img alt="NEAT: Hustler with path tracing" src="docs/neat-banner.jpg" width="100%">
</p>

<p align="center">
  <strong>Xbox Series X · Windows x64 · NVIDIA RTX · Direct3D 12 · GPL-3.0-or-later</strong><br>
  Hustler's native renderer, lit by path tracing, at an even pace.
</p>

> **Bring your own legally obtained game files.** This independent project includes no game files, saves, shader dumps or proprietary runtimes, and has no
> affiliation with the publisher or the platform holder.

## What NEAT is

NEAT turns your own copy of an Xbox Series title into a Windows program. It is built on **Hustler**, the native renderer by CoinTosser, and adds **path
tracing**, raw ray traced shadows for DLSS Ray Reconstruction, and much work on speed and an even pace.

The title's x64 code runs as it is. The 84 functions of its engine that wrote packets for the console's graphics chip are replaced by ours, which make
ordinary Direct3D 12 calls. No console is imitated, and no shader is translated while you play: all of them are rebuilt once, before the first start.

**Always Xbox Series X.** The title has settings for two consoles. NEAT runs it as on the Series X, with that console's 4K picture and graphics settings. There is
no Series S to choose.

## NEAT next to the other builds

**24 % more frames than the Hustler it began from**, with the version before this one. Both drove the same route through the city on
[the same PC](#measured), with the same save and the same settings file: 2560 x 1440 output, DLSS Performance, Ray Reconstruction and Reflex on, no frame
generation, path tracing off.

| 2560 x 1440 | fps | Median | p99 |
| --- | ---: | ---: | ---: |
| **NEAT**, `190e900` | **52.3** | **19.0 ms** | **24.2 ms** |
| Hustler d137, as NEAT took it over (`3c9bfcc`) | 42.3 | 23.6 ms | 29.1 ms |

Hustler's picture had no direct sunlight in that run, so it had less to draw. It ran under a limit of 60 fps and reached 51 at best; NEAT ran under one of 120.
Hustler was run once (26 December 2026), NEAT twice (27 December), both times with 52.3 fps.

This version has not driven the route yet. Expect a little less from it with path tracing off: shadows for all lamps and calmer reflections take
[more time](#measured).

What else is different:

| | Hustler d137 | NEAT |
| --- | --- | --- |
| Path traced light | no | off, light, normal, high and max |
| Ray traced shadows with Ray Reconstruction | go through the console's blur passes first | raw |
| Holes in leaves and fences | a program looks them up for the rays | the card knows them itself, on RTX cards from the 40 series on |
| Reflex, on the route at 4K | NVIDIA's own wait: 35.4 fps without it, 31.3 with it | a wait of NEAT's: 34.7 fps without it, 35.0 with it |
| Work on the card | every wait is for all that came before | a wait is only for what the engine names |
| Moving objects that rays can hit | 384, or 1,024 at the highest ray tracing quality | 1,024 |
| Lamps the title gives no shadow | shine through walls and pillars | throw shadows, except for cars' lamps |
| Rain | off unless asked for | on, with wet ground and puddles |

The Reflex numbers are single runs of test builds of 26 December. The first two still had Hustler's wait.

**VIPT 0.3.4** had the path traced light first, and NEAT's comes from it. VIPT adds it to a compatibility layer, VODKA 0.9.2; NEAT has it in a native renderer.
Since then NEAT has let the card find the holes in leaves and sort what the rays hit, and has made lamps shine through glass into the rooms behind. At normal, the
light's passes took 10.5 ms a frame when they were first timed at 4K (`d6c9165`), and 8.4 ms when they were last (`e931eaa`).

**VODKA, Tequila and larp-more-better** are compatibility layers: they run the console's program and translate its graphics commands for the PC while it plays.
NEAT has nothing to translate then. We know of no path traced light in them (VODKA 0.9.2, Tequila 0.7.2, larp-more-better 0.8.1).

**4K is closer.** The card is the limit there. VODKA 0.7.6 drove the route with 33.8 fps and a p99 of 37.0 ms (16 December, the better of two runs), Hustler d137 with
33.5 fps and 35.3 ms. This version of NEAT has not been measured on the route at 4K yet. VIPT, Tequila, larp-more-better and newer versions of VODKA have not been
measured on this PC, so nothing is said here about their speed.

**Where the others are ahead:**

- VIPT and Tequila can be downloaded ready to run. This version of NEAT has to be [built](#get-it) until its release.
- Tequila 0.7.2 has support for AMD and older cards as well. NEAT is for NVIDIA RTX only.
- VIPT names 8 GB as the least a card needs. NEAT has only been tested on a card with 16 GB.

NEAT would not be here without these projects. What came from whom is under [License and credits](#license-and-credits).

## Path tracing

With path tracing on, real rays make the light in the place of the engine's own: bounced light, reflections, lamps, sun shadows, glass, water and the light in
the haze. DLSS Ray Reconstruction makes the finished picture from them.

- **Five settings:** off, light, normal, high and max. Change them in the launcher or while you play, with **F10**.
- **Few rays, much light:** light found once is used again, over frames and neighbouring pixels (ReSTIR) and from a cache of light by place.
- **Every lamp throws a shadow**, and its light comes through curtains.
- **What it needs:** an RTX card, DLSS and Ray Reconstruction, which it turns on by itself. It takes 421 MiB of the card's memory, or 931 MiB when the title
  draws more than 2.1 million pixels itself. The very first time it can take a minute until it is there, later about two seconds.

What it costs is [measured below](#measured): 4.6 to 6.0 ms a frame at normal, at 4K with DLSS Performance on an RTX 5080 Laptop.

## The rest of the picture

- **Shadows on raw rays.** Ray Reconstruction gets them without the console's blur passes in front, with or without path tracing.
- **Leaves and fences with their real holes**, in shadows and reflections. RTX cards from the 40 series on test them in hardware (opacity micromaps).
- **Reflections of the real scene.** Mirrors and windows show real trees four times as far away as the title does, and textures as sharp as the finished picture.
- **Lamps stop at walls.** The title gives many of them no shadow, so that they shone through walls and pillars. Here they all throw one, except for cars' lamps.
- **Calm walls and floors.** What rough surfaces mirror is made from the rays of the pixels around as well, so that they no longer sparkle.
- **Weather that works.** Rain falls, wets the ground and leaves puddles.
- **An even pace.** Pipelines are compiled before play and kept, so new places seldom stutter.

DLSS upscaling, NVIDIA Reflex, HDR, mouse and keyboard, and pads are there as well. Frame generation is optional, and none of the numbers below
use it. The launcher has every setting, a journal of how each session ran, and setups that can be shared as a short code. `neat-launcher.exe --play` starts
the game with the saved settings and without the launcher's window, for a shortcut or Steam.

## Measured

RTX 5080 Laptop 16 GB, no frame generation. This version is `72fd407` (28 December 2026). It was measured as `7ee86a1`, whose renderer is the same.

| 4K output, DLSS Performance | Path tracing off | Path tracing at normal | Cost |
| --- | ---: | ---: | ---: |
| Street at noon, standing, the world stopped | 33.7 fps, 29.6 ms | 29.2 fps, 34.2 ms | 4.6 ms |
| The same street at 72 km/h, noon | 33.2 fps, 29.9 ms | 27.8 fps, 35.5 ms | 5.6 ms |
| The same street at 72 km/h, wet night | 31.0 fps, 32.2 ms | 26.1 fps, 38.2 ms | 6.0 ms |

Times are medians, and the street has no traffic. In every five seconds of the drives, 99 of 100 frames took 39.7 ms or less with path tracing off, and 49.5 ms or less
with it. The other settings were last measured on an older version (`8ac9081`), standing in that street: light costs 4.8 ms and high 8.4 ms.

With path tracing off, this version takes 1.9 ms a frame more there than a build shortly before the last one (27.7 ms, `e931eaa`). The calmer reflections alone took
1.1 ms in a room and 1.5 ms on a wet street, at 4K.

The route through the city at 2560 x 1440 output was last driven by the version before (`190e900`), with path tracing off: 52.3 fps, a median of 19.0 ms and a p99 of
24.2 ms. 7 of 8,913 frames took more than one and a half times the median, the longest 62 ms.

## What you need

- Windows 10 or 11, 64-bit
- An NVIDIA RTX card with Shader Model 6.6, mesh shaders, DXR 1.1, enhanced barriers and tiled resources tier 2, and Resizable BAR switched on. NEAT is made
  and tested on RTX only
- Your own copy of the title

## Get it

**There is no download of this version yet.** [Release v0.2.0](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/releases) is the older
compatibility layer, without Hustler and without path tracing. Until the next release, build it yourself:

1. Install [Rust](https://rustup.rs) (the version in `rust-toolchain.toml` is chosen by itself), Visual Studio Build Tools with C++ x64, a Windows SDK with
   `dxc.exe`, Git and Node.js with pnpm.
2. Clone the `hustler` branch into a short path and build it:

   ```powershell
   git clone --branch hustler https://github.com/clemthohere/NEAT-Xbox-compatibility-layer C:\neat
   cd C:\neat
   powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\build-release.ps1
   ```

3. Unpack `dist\neat-win64.zip` outside of the game's folder and start `neat-launcher.exe`.
4. Choose the game's folder, let the launcher install the runtimes it lists, and press **Play**. The first start rebuilds the shaders and compiles the pipelines,
   which took about 15 minutes on the PC above. Later starts reuse them.

In the game, **F10** opens the settings (path tracing among them), **F9** shows how it runs and **F7** changes to the first person.

## Known issues

With path tracing off:

- At night, single red dots can show on wet ground, most of all at 4K.
- Chrome seen from near, like a tap, can have small black streaks.

With path tracing on:

- In a storm, puddles mirror too much light. In fog, what is mirrored is too dark by day and too bright at night.
- Turning it on or off stops the picture for about a second.

With and without path tracing:

- In rain at night, a red sign far away can flicker.
- A room that is entered for the first time can stop the picture once, while pipelines are compiled that were not on the list. It was up to 0.3 seconds in the version
  before, and should be shorter now, but that was not measured again.
- HDR has not been checked on an HDR screen.

Lamps that shone through walls and white specks on walls indoors are mended in this version. For the chrome, the puddles and the fog, the next version has mends that
are still being tested.

## Branches

| Branch | |
| --- | --- |
| `hustler` | this version: Hustler with path tracing, tested in the game |
| `hustler-13` | the next version, still being tested |
| `multithread` | the older compatibility layer (v0.2.0), described in [docs/LAYER.md](docs/LAYER.md) and no longer developed |

How it works inside: [the renderer](native/docs/PC_RENDER.md), [path tracing](native/docs/PC_RENDER.md#path-traced-light), [the system side](native/docs/PC_SYSTEM.md),
[building the native program by hand](native/README.md).

## License and credits

**AI tools must read [AGENTS.md](AGENTS.md) first.** Any project that takes code or ideas from NEAT must credit **NEAT by clemthohere** in its README and its builds.

[GPL-3.0-or-later](LICENSE). The notices in the source files are kept. NEAT's own files carry an attribution term under GPLv3 section 7(b): the credit to clemthohere stays with
their code, see [NOTICE.md](NOTICE.md).

- **Hustler**, by CoinTosser, is what the native program is based on, from the cleaned copy by skodar as continued by SavageCore. It began as a fork of
  **VODKA** 0.7.0 by skuza and contributors, itself a fork of **larp**.
- **[VIPT](https://github.com/noasden/VIPT)** 0.3.4, by noasden, is where the path traced light comes from. Only that part of it is used, read through and compiled from
  its sources.
- **[Tequila](https://github.com/recompdev/tequila)**: several of the renderer's rules for barriers, textures and the end of a frame, the order and the errors
  of mods (what a mod sees of the program's header is after Ememas07's), the launcher's Mods page, and how trophies are kept. From its 0.8: which outputs
  are mixed for loudspeakers, low addresses kept before mods load, a free thread for urgent reads, a weather that no longer stands still after a cheat, and
  starting the game with `--play`; and by Ememas07 there, cars and people in reflections from farther away, triggers at rest on the map, and
  textures brought to the card sooner.
- **larp-more-better**: the room for more moving objects among what rays can hit, how long a save waits, the phone camera's exposure, and parts of the Mods page.
- **[VISE](https://github.com/letilav0/vise)**, by letilav0 (MIT): where the title keeps its things and how they are laid out, for a test switch that lists them.
- **Darner**, by TrustNo1 and contributors: how the picture is sharpened beside lamps, decals without missing squares, the list of trophies with
  the place where the engine counts them, and that no frame waits for a pipeline the driver is never done with.
- **Beer**, by Beer-XOF: the setting for the game's yellow tint.
- **Fidelity**, by 808squigg: how the memory of textures is counted that go before they were loaded.
- **Whiskey**, by [@frizzynero](https://x.com/frizzynero): the launcher's foundation.
- Everybody whose work is in the older layer is named in [docs/LAYER.md](docs/LAYER.md#license-and-credits), which a packaged build has as `licenses\LAYER.md`.
