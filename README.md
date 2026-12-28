<p align="center">
  <img alt="NEAT: Hustler with path tracing" src="docs/neat-banner.jpg" width="100%">
</p>

<p align="center">
  <strong>Xbox Series X · Windows x64 · NVIDIA RTX · Direct3D 12 · GPL-3.0-or-later</strong><br>
  Hustler's native renderer, lit by path tracing, at an even pace.
</p>

> **Bring your own legally obtained game files.** This independent project includes no game files, saves, shader dumps or proprietary runtimes, and has no
> affiliation with the publisher or the platform holder.

> [!IMPORTANT]
> **The code of this version is on the [`hustler` branch](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/tree/hustler).** The files listed above are the older compatibility layer (v0.2.0), described in
> [docs/LAYER.md](docs/LAYER.md) and no longer developed.

## What NEAT is

NEAT turns your own copy of an Xbox Series title into a Windows program. It is built on **Hustler**, the native renderer by CoinTosser, and adds **path
tracing**, raw ray traced shadows for DLSS Ray Reconstruction, and much work on speed and an even pace.

The title's x64 code runs as it is. The 84 functions of its engine that wrote packets for the console's graphics chip are replaced by ours, which make
ordinary Direct3D 12 calls. No console is imitated, and no shader is translated while you play: all of them are rebuilt once, before the first start.

**Always Xbox Series X.** The title has settings for two consoles. NEAT runs it as on the Series X, with that console's 4K picture and graphics settings. This
version's launcher still has a Series S in its list; that choice is already taken out for a coming version.

## NEAT next to the other builds

**24 % more frames than the Hustler it began from.** Both drove the same route through the city on [the same PC](#measured), with the same save and the same
settings file: 2560 x 1440 output, DLSS Performance, Ray Reconstruction and Reflex on, no frame generation, path tracing off.

| 2560 x 1440 | fps | Median | p99 |
| --- | ---: | ---: | ---: |
| **NEAT**, `190e900` | **52.3** | **19.0 ms** | **24.2 ms** |
| Hustler d137, as NEAT took it over (`3c9bfcc`) | 42.3 | 23.6 ms | 29.1 ms |

Hustler's picture had no direct sunlight in that run, so it had less to draw. It ran under a limit of 60 fps and reached 51 at best; NEAT ran under one of 120.
Hustler was run once (26 December 2026), NEAT twice (27 December), both times with 52.3 fps.

What else is different:

| | Hustler d137 | NEAT |
| --- | --- | --- |
| Path traced light | no | off, light, normal, high and max |
| Ray traced shadows with Ray Reconstruction | go through the console's blur passes first | raw |
| Holes in leaves and fences | a program looks them up for the rays | the card knows them itself, on RTX cards from the 40 series on |
| Reflex, on the route at 4K | NVIDIA's own wait: 35.4 fps without it, 31.3 with it | a wait of NEAT's: 34.7 fps without it, 35.0 with it |
| Work on the card | every wait is for all that came before | a wait is only for what the engine names |
| Moving objects that rays can hit | 384, or 1,024 at the highest ray tracing quality | 1,024 |
| Rain | off unless asked for | on, with wet ground and puddles |

The Reflex numbers are single runs of test builds of 26 December. The first two still had Hustler's wait.

**VIPT 0.3.4** had the path traced light first, and NEAT's comes from it. VIPT adds it to a compatibility layer, VODKA 0.9.2; NEAT has it in a native renderer.
Since then NEAT has let the card find the holes in leaves and sort what the rays hit, and has made lamps shine through glass into the rooms behind. At normal, the
light's passes took 10.5 ms a frame when they were first timed at 4K (`d6c9165`), and take 8.4 ms now (`e931eaa`).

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
- **Every lamp throws a shadow.** Many small lamps of the title throw none without it.
- **What it needs:** an RTX card, DLSS and Ray Reconstruction, which it turns on by itself. It takes 435 MiB of the card's memory, or 966 MiB when the title
  draws more than 2.1 million pixels itself.

What it costs is [measured below](#measured): 6.0 ms a frame at normal, at 4K with DLSS Performance on an RTX 5080 Laptop.

## The rest of the picture

- **Shadows on raw rays.** Ray Reconstruction gets them without the console's blur passes in front, with or without path tracing.
- **Leaves and fences with their real holes**, in shadows and reflections. RTX cards from the 40 series on test them in hardware (opacity micromaps).
- **Reflections of the real scene.** Mirrors and windows show real trees four times as far away as the title does, and textures as sharp as the finished picture.
- **Weather that works.** Rain falls, wets the ground and leaves puddles.
- **An even pace.** Pipelines are compiled before play and kept, so new places seldom stutter.

DLSS, XeSS and FSR upscaling, NVIDIA Reflex, HDR, mouse and keyboard, and pads are there as well. Frame generation is optional, and none of the numbers below
use it.

## Measured

RTX 5080 Laptop 16 GB, no frame generation. This version is `190e900` (27 December 2026). Medians and 99th percentiles are frame times.

| Path tracing off | fps | Median | p99 | Version |
| --- | ---: | ---: | ---: | --- |
| Busy street at noon, 4K output, DLSS Performance | 35.6 | 27.3 ms | 33.8 ms | `190e900` |
| Route through the city, 2560 x 1440 output | 52.3 | 19.0 ms | 24.2 ms | `190e900` |

On the route, 7 of 8,913 frames took more than one and a half times the median, the longest 62 ms.

What path tracing costs, in the same street at 4K with DLSS Performance, with the world stopped. Not every setting was measured again after the last changes,
so each cost is against "off" of the same version: `e931eaa` is a test build shortly before this version, `8ac9081` the version before.

| Path tracing | fps | Median | Cost | Version |
| --- | ---: | ---: | ---: | --- |
| off | 36.0 | 27.7 ms | | `e931eaa` |
| normal | 29.7 | 33.7 ms | 6.0 ms | `e931eaa` |
| off | 35.3 | 28.3 ms | | `8ac9081` |
| light | 30.2 | 33.1 ms | 4.8 ms | `8ac9081` |
| high | 27.2 | 36.7 ms | 8.4 ms | `8ac9081` |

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

- At night, single red dots can show on wet ground.
- Small lamps can shine through walls and pillars, because the title gives them no shadow.
- Smooth walls indoors can show white specks for some seconds.

Fixes for these three are on `hustler-next`, and not yet tested in the game.

With and without path tracing:

- A room that is entered for the first time can stop the picture once, for up to 0.3 seconds, while a pipeline is compiled that was not on the list.
- HDR has not been checked on an HDR screen.

## Branches

| Branch | |
| --- | --- |
| `hustler` | this version: Hustler with path tracing, tested in the game |
| `hustler-next` | what the next version will be, still being tested |
| `multithread` | the older compatibility layer (v0.2.0), described in [docs/LAYER.md](docs/LAYER.md) and no longer developed |

How it works inside: [the renderer](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/blob/hustler/native/docs/PC_RENDER.md), [path tracing](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/blob/hustler/native/docs/PC_RENDER.md#path-traced-light), [the system side](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/blob/hustler/native/docs/PC_SYSTEM.md),
[building the native program by hand](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/blob/hustler/native/README.md).

## License and credits

**AI tools must read [AGENTS.md](AGENTS.md) first.** Any project that takes code or ideas from NEAT must credit **NEAT by clemthohere** in its README and its builds.

[GPL-3.0-or-later](LICENSE). The notices in the source files are kept. NEAT's own files carry an attribution term under GPLv3 section 7(b): the credit to
clemthohere stays with their code, see [NOTICE.md](NOTICE.md).

- **Hustler**, by CoinTosser, is what the native program is based on, from the cleaned copy by skodar as continued by SavageCore. It began as a fork of
  **VODKA** 0.7.0 by skuza and contributors, itself a fork of **larp**.
- **[VIPT](https://github.com/noasden/VIPT)** 0.3.4, by noasden, is where the path traced light comes from. Only that part of it is used, read through and compiled from
  its sources.
- **[Tequila](https://github.com/recompdev/tequila)**: several of the renderer's rules for barriers, textures and the end of a frame.
- **larp-more-better**: the room for more moving objects among what rays can hit, how long a save waits, and the phone camera's exposure.
- **Darner**, by TrustNo1 and contributors: how the picture is sharpened beside lamps, and decals without missing squares.
- **Whiskey**, by [@frizzynero](https://x.com/frizzynero): the launcher's foundation.
- Everybody whose work is in the older layer is named in [docs/LAYER.md](docs/LAYER.md#license-and-credits), which a packaged build has as `licenses\LAYER.md`.
