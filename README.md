<p align="center">
  <img alt="NEAT: Hustler with path tracing" src="docs/neat-banner.jpg" width="100%">
</p>

<p align="center">
  <strong>Windows x64 · NVIDIA RTX · Direct3D 12 · GPL-3.0-or-later</strong><br>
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

## Path tracing

With path tracing on, real rays make the light in the place of the engine's own: bounced light, reflections, lamps, sun shadows, glass, water and the light in
the haze. DLSS Ray Reconstruction makes the finished picture from them.

- **Five settings:** off, light, normal, high and max. Change them in the launcher or while you play, with **F10**.
- **Few rays, much light:** light found once is used again, over frames and neighbouring pixels (ReSTIR) and from a cache of light by place.
- **Every lamp throws a shadow.** Many small lamps of the title throw none without it.
- **What it needs:** an RTX card, DLSS and Ray Reconstruction, which it turns on by itself. It takes 435 MiB of the card's memory, or 966 MiB when the title
  draws more than 2.1 million pixels itself.

What it costs is [measured below](#measured): 6.1 ms a frame at normal, at 4K with DLSS Performance on an RTX 5080 Laptop.

## The rest of the picture

- **Shadows on raw rays.** Ray Reconstruction gets them without the console's blur passes in front.
- **Leaves and fences with their real holes**, in shadows and reflections. RTX cards from the 40 series on test them in hardware (opacity micromaps).
- **Reflections of the real scene.** Mirrors and windows show real trees farther away than the title does, and textures as sharp as the finished picture.
- **Weather that works.** Rain falls, wets the ground and leaves puddles.
- **An even pace.** Pipelines are compiled before play and kept, so new places do not stutter.

DLSS, XeSS and FSR upscaling, NVIDIA Reflex, HDR, mouse and keyboard, and pads are there as well. Frame generation is optional, and none of the numbers below
use it.

## Measured

RTX 5080 Laptop 16 GB, no frame generation, version `8ac9081` (26 December 2026). Medians and 99th percentiles are frame times.

| Scene | Path tracing | fps | Median | p99 |
| --- | --- | ---: | ---: | ---: |
| Busy street at noon, 4K output, DLSS Performance | off | 35.3 | 28.3 ms | 33.2 ms |
| | light | 30.2 | 33.1 ms | 36.0 ms |
| | normal | 29.1 | 34.4 ms | 37.2 ms |
| | high | 27.2 | 36.7 ms | 39.9 ms |
| Route through the city, 2560 x 1440 output | off | 53.4 | 18.6 ms | 23.3 ms |

On the route, 4 of 9,101 frames took more than one and a half times the median.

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

Mended on `hustler-next`, and in the next version:

- Rain by day makes the picture too dark.
- By day with path tracing, leaves near the camera can throw a hard, dark bar on the ground.
- At native 4K with global illumination at its finest, the lower half of the picture gets no bounced light.

Still open:

- At night, single red dots can show on wet ground.
- Without path tracing, small lamps can shine through walls and pillars, because the title gives them no shadow.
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
- **Whiskey**, by [@frizzynero](https://x.com/frizzynero): the launcher's foundation.
- Everybody whose work is in the older layer is named in [docs/LAYER.md](docs/LAYER.md#license-and-credits), which a packaged build has as `licenses\LAYER.md`.
