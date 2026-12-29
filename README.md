<p align="center">
  <img alt="NEAT: photorealistic path tracing, global illumination, ambient occlusion and reflections on native Direct3D 12" src="docs/neat-banner.jpg" width="100%">
</p>

<p align="center">
  <strong>Xbox Series X · Windows x64 · NVIDIA RTX · Direct3D 12 · GPL-3.0-or-later</strong><br>
  Real-time path tracing with ReSTIR, path guiding, a world-space radiance cache and DLSS Ray Reconstruction, on a native Direct3D 12 renderer.
</p>

<p align="center">
  <a href="https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/releases/tag/v0.15.0"><strong>Download NEAT v0.15.0 (version 15)</strong></a>
  · <a href="#get-it">Install</a> · <a href="#benchmarks">Benchmarks</a> · <a href="#known-issues">Known issues</a> · <a href="https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/blob/hustler-NEAT-path-tracing/CHANGELOG.md">Changelog</a>
</p>

> **Bring your own legally obtained game files.** This independent project includes no game files, saves, shader dumps or proprietary runtimes, and has no affiliation with the publisher or platform holder.

> [!IMPORTANT]
> **The source is on the main branch, [`hustler-NEAT-path-tracing`](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/tree/hustler-NEAT-path-tracing), which is at version 16 by now.** The download above is version 15, built from the tag [`v0.15.0`](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/tree/v0.15.0). The files on this branch, `multithread`, are the older compatibility layer (v0.2.0), described in [docs/LAYER.md](docs/LAYER.md) and no longer developed.

---

## What NEAT is

NEAT runs your own copy of an Xbox Series title as a native Windows x64 program and can replace its lighting with **photorealistic real-time path tracing**: multi-bounce **global illumination**, ray-traced **ambient occlusion**, **specular reflections**, **area-light and local-light shadows**, **emissive lighting**, **subsurface transmission** and **volumetric in-scattering**, reconstructed by **NVIDIA DLSS Ray Reconstruction**. Path tracing is off at first: switch it on with **F10** or in the launcher.

- **No console emulation.** The title's x64 code runs as it is. The engine functions that built packets for the console's GPU are replaced by a Direct3D 12 renderer.
- **No shader translation during play.** Every console shader is recompiled to DXIL once on your PC, before the first launch.
- **Built on Hustler**, CoinTosser's native renderer, with path-tracing passes that originate in noasden's **VIPT**. Full credits are [below](#license-and-credits).
- **Always Xbox Series X**, with its graphics presets. Series S is no longer offered.

---

## Path tracing

With path tracing on, one light transport solution replaces the engine's light probes, its ray-traced reflections, its diffuse gather and that gather's denoiser. It is a **wavefront path tracer** on DXR 1.1 inline ray queries, written for low sample counts: at `normal` it takes one sample per pixel (a path for diffuse light, and one for the reflection on smoother surfaces) and gets its quality from importance sampling and reuse, not from brute force.

### Light transport

| Technique | What it does in NEAT |
| --- | --- |
| **Multi-bounce global illumination** | Light carried over up to 6 bounces at `normal` and 8 at `max`, with colour bleeding from every surface on the way. Reflections are followed off the first two surfaces, later ones count as diffuse |
| **Ambient occlusion** | Comes from real ray visibility, so contact shadows and dark corners follow the geometry. The engine's own AO term is cut to a quarter of its strength on the world, and to about half on characters |
| **ReSTIR** | Spatiotemporal reservoir resampling of light paths. Neighbours' samples are checked with visibility rays, so light does not leak through walls, and light that enters through narrow gaps is not lost |
| **Path guiding** | Each region of space learns where its light comes from in 64 directions, with a 4 × 4 finer grid for the four strongest, so rays find a small window across a dark room |
| **World-space radiance cache** | Hashed cells from 12.5 cm near the camera end long paths early. By day, interior and exterior light are kept in separate cells to stop leaks around windows and doors |
| **Next-event estimation** | Shadow rays to the sun's disc and to the title's local lights at each path vertex. Lamps stop at walls, pillars and people |
| **Emissive importance sampling** | Neon, screens, signals and lit panels act as light sources, combined with BSDF sampling through **multiple importance sampling (MIS)**. Reflections on wet ground also aim at headlights and street lamps |
| **Shader Execution Reordering** | On RTX 40 and newer, the GPU regroups hit shading by material for better coherence |

### Materials and media

| Technique | What it does in NEAT |
| --- | --- |
| **Layered BSDFs** | Clear coat, car paint and water films get a reflection ray of their own on top of the layer below, each with its own normal and roughness. Satin and velvet have a separate sheen layer |
| **Metals and gloss in secondary hits** | Chrome in a mirror looks like chrome, and its highlights use the same shadow rays |
| **Glass** | Fresnel losses and coloured transmission for bounced light, shadow rays and reflections |
| **Window sun reflections** | Panes in direct sun throw sharp patches of light onto streets and façades (specular caustics) |
| **Skin and hair** | Light through thin parts of the body with the Christensen-Burley diffusion profile. Local lights on hair use a Marschner/Karis BSDF |
| **Foliage and fabric** | Leaves, curtains, lampshades and awnings transmit light, both in view and in secondary hits |
| **Interior mapping** | Shops and rooms behind flat windows show up, lit, in reflections |
| **Froxel volumetrics** | A camera-aligned grid of 160 × 90 × 64 cells (240 × 108 × 64 at higher internal resolutions) gives haze its in-scattered light from emissive surfaces and shadows the title's lamps in it |

### Checked against ground truth

NEAT contains a **reference path tracer** for development: up to 12 bounces, no cache, no resampling and no clamping, accumulated over hundreds of frames. In the last comparison before release, at `normal`, the whole picture had on average this share of the reference's light: 0.91 on a wet street at night, 1.06 on a street with people at night, 1.07 among foliage, 1.05 in a motel room by day and 1.20 in its bathroom. Single parts differ more (see [Known issues](#known-issues)).

### Presets

Switch live with **F10**, or set it in the launcher for the next start.

| Preset | Samples per pixel, at most | Max bounces | Cache cells relit per frame (target) | Ray length |
| --- | ---: | ---: | ---: | ---: |
| `light` | 1 on every other pixel | 3 | 32,768 | 1.2 km |
| `normal` | 1 | 6 | 49,152 | 2.0 km |
| `high` | 2 | 6 | 98,304 | 2.5 km |
| `max` | 4 | 8 | 131,072 | 3.5 km |

- **Ray budget:** a frame has room for about 4 million rays at internal resolutions up to 1920 × 1080. At 4K DLSS Performance, `high` and `max` therefore trace about the same number, a little under 2 rays per pixel. `max` still follows light over more bounces, samples more lamps and relights more of the cache.
- **VRAM:** 544 MiB at internal resolutions up to 2.1 million pixels (4K DLSS Performance, 1440p Quality), 1,166 MiB up to 5 million (4K DLSS Quality, 1440p DLAA). Above that, for example with DLAA at 4K, path tracing does not run. Nothing is allocated while it is off.
- **Start-up:** from the second start on, its programs are compiled before play, and it is ready 2 to 3 seconds after you switch it on. In the first session on a new installation it can take some minutes (see [Install](#install)).
- **Needs** an NVIDIA RTX card and the upscaler set to DLSS, which is the default (DLAA counts). NEAT turns Ray Reconstruction on by itself.

---

## The renderer

These features work with path tracing on or off unless noted. Raw shadows and the sharper, calmer reflections need DLSS Ray Reconstruction, which is on by default with DLSS.

**Ray tracing**

- **Raw shadows into Ray Reconstruction:** sun and local-light shadows reach the neural denoiser as raw rays, a few per pixel, without the console's temporal and spatial filters.
- **Opacity Micromaps (OMM):** on RTX 40 and newer, the hardware skips the holes in leaves, fences and grates instead of running a shader for each.
- **Sharper hybrid reflections (path tracing off):** traced at full internal resolution, with real trees up to 4 × as far away as in the title, cars and people up to about 150 m away (75 to 100 m in the title), and textures sampled for the output resolution.
- **Lamp shadows (path tracing off):** lamps that the title gives no shadow no longer shine through walls and pillars. Vehicle headlights are the exception.
- **Stable specular (path tracing off):** rough reflections are resolved from neighbouring rays, so walls, ceilings and wet ground sparkle far less.
- **Larger dynamic TLAS:** room for 1,024 moving objects instead of 384 at every quality level, on cards with more than 10 GB.

**Direct3D 12**

- **Enhanced Barriers** that name the pipeline stages for most waits, instead of a global wait each time.
- **Async compute** beside graphics, with six to eight command-recording threads depending on the processor (the title has five).
- **Bindless resources** (Shader Model 6.6), **mesh shaders** and **tiled resources**.
- **PSO precompilation:** pipelines are compiled before play and kept. If the driver's compiler crashes or memory runs short, the preparation continues in a new process.

**Image and latency**

- **DLSS Super Resolution and DLAA**, with RCAS or CAS sharpening.
- **DLSS Frame Generation:** 2× on RTX 40, up to 6× on RTX 50. **XeSS Frame Generation** at 2× on other RTX cards. Off in every benchmark here.
- **NVIDIA Reflex** with NEAT's own frame pacer, which predicts CPU and GPU load to start each game tick as late as possible.
- **HDR10** with a choice of tone mappers (RenoDRT, ACES, DICE, Reinhard and others), not yet verified on an HDR display.

**World and comfort**

- **Weather:** working rain with overcast skylight, wet roughness and puddles.
- **Sound:** 5.1 and 7.1 output next to headphones.
- **View and colour:** first-person camera (**F7**) and an adjustable yellow filter.
- **Kind to drives:** identical pipelines are stored once, cache files grow in large blocks, and outdated driver caches are removed.

---

## What is new in version 15

Compared with version 12, which this page described until now:

- **Path tracing:** emissive importance sampling, a ray of its own for each material layer, coloured glass, window sun reflections, skin and hair, bounced light through curtains and awnings, and fine froxel volumetrics. Puddles in storms and reflections in fog are fixed. Once its programs are compiled before play, it comes on in 2 to 3 seconds instead of up to a minute.
- **Picture:** farther reflections, chrome without black streaks, calmer rough reflections.
- **Stability:** shader preparation goes on when the driver's compiler crashes, textures that Windows moved out of graphics memory come back (not yet tested on a small card), and furniture no longer goes missing from rooms.
- **Launcher:** a yellow filter setting, and `neat-launcher.exe --play` for a shortcut or Steam.

The [changelog](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/blob/hustler-NEAT-path-tracing/CHANGELOG.md) has the full list since v0.2.0. At its top is **version 16**, which has no download yet: street lamps and signs stand calmly in wet roads at night, rain falls as whole soft streaks, thin letters no longer flicker, and path tracing costs less.

---

## Benchmarks

RTX 5080 Laptop (16 GB), Ryzen 9 8940HX, 16 GB RAM, NVIDIA driver 635.05. DLSS Performance, Ray Reconstruction and Reflex on, **no Frame Generation**, 120 fps cap.

### Version 15 at 2560 × 1440

A repeatable 72 km/h drive along a city street without traffic, measured on 28 December 2026. Frame rates here come from the median frame time:

| Drive | Frame rate | Median | 95th percentile | 99th percentile | Longest frame |
| --- | ---: | ---: | ---: | ---: | ---: |
| Path tracing `normal`, noon | **37.4 fps** | 26.8 ms | 33.0 ms | 36.0 ms | 41.1 ms |
| Path tracing `normal`, rainy night | **33.9 fps** | 29.5 ms | 36.9 ms | 41.1 ms | 57.1 ms |
| Path tracing off, noon | **47.1 fps** | 21.2 ms | 26.9 ms | 33.8 ms | 71.9 ms |
| Path tracing off, rainy night | **46.2 fps** | 21.6 ms | 26.1 ms | 28.7 ms | 48.0 ms |

- **Cost of path tracing:** 5.6 ms per frame at noon and 7.9 ms on a rainy night. Its own GPU passes take 9.1 and 11.2 ms, part of which comes back from the engine passes they replace.
- **Against earlier versions:** version 14 reached 35.1 and 32.8 fps with path tracing. Version 13 was faster (42.9 and 38.6 fps) because its path tracing did less.
- **Memory on that drive:** 12.0 GiB on the graphics card and 26.3 GiB committed (RAM and page file together).

### 3840 × 2160

Version 15 has not been measured at 4K yet. These are the latest figures from earlier versions. Path tracing does more work per frame since version 12, so expect it to run slower than shown here:

| Scene | Path tracing | Version | Median |
| --- | --- | ---: | ---: |
| Street at noon | off | 14 | 31.3 fps · 31.9 ms |
| Street on a rainy night | off | 14 | 30.5 fps · 32.8 ms |
| Street at noon, 72 km/h | `normal` | 12 | 28.2 fps · 35.5 ms |
| Street on a wet night, 72 km/h | `normal` | 12 | 26.2 fps · 38.2 ms |

---

## How NEAT compares

### Baseline Hustler d137

Same PC, save, settings and scripted city route of nearly three minutes at 2560 × 1440, path tracing off:

| Build | Average | Median | 99th percentile |
| --- | ---: | ---: | ---: |
| **NEAT version 13** | **46.7 fps** | **21.3 ms** | **26.6 ms** |
| Hustler d137 (`3c9bfcc`) | 42.3 fps | 23.6 ms | 29.1 ms |

That is **10 % more frames per second** with more shadow and reflection work in the picture. Version 15 has not driven this route. With path tracing off, it was about level with version 13 on the street drive above at noon (47.1 and 47.6 fps, with some longer frames) and faster on a rainy night (46.2 and 43.7 fps). Hustler's run had no direct sunlight and a 60 fps cap. Each build was driven once.

| Feature | Hustler d137 | NEAT |
| --- | --- | --- |
| Path tracing | None | `light`, `normal`, `high`, `max` |
| Shadows for Ray Reconstruction | Filtered by console passes first | Raw rays |
| Alpha-tested foliage and fences | Shader code tests every hole | Opacity Micromaps (RTX 40 and newer) |
| GPU synchronization | Global waits | Enhanced Barriers with named pipeline stages for most waits |
| Moving objects rays can hit | 384 (1,024 at the highest quality) | 1,024 on cards with more than 10 GB |
| Local lights without shadows | Shine through walls | Cast shadows (vehicle headlights only with path tracing) |
| Rain and wet ground | Off unless forced | On, with puddles |

### Other projects

- **[VIPT](https://github.com/noasden/VIPT)** brought path tracing to this title, and NEAT's passes come from its version 0.3.4. NEAT runs them in a native renderer and has extended them with the emissive, material, volumetric and reordering work above.
- **[Tequila](https://github.com/recompdev/tequila) and larp-more-better** have path-tracing modes of their own by now. We have not measured them against NEAT.
- **Where others are ahead:** Tequila has early support for AMD and Intel cards, while NEAT is for NVIDIA RTX only. VIPT lists 8 GB cards as its minimum, while NEAT has only been tested on 16 GB. At 4K without path tracing, version 13 averaged 30.0 fps on the city route, behind Hustler d137 (33.5) and VODKA 0.7.6 (33.8): NEAT's extra shadow and reflection passes cost more there.

NEAT would not exist without these projects.

---

## Get it

### Requirements

- **System:** Windows 11 24H2 or newer, and a processor with AVX2. Older versions of Windows lack Direct3D 12's GPU upload heaps
- **Graphics card:** NVIDIA RTX with a current driver and **Resizable BAR** switched on. NEAT also checks for Shader Model 6.6, mesh shaders, DXR 1.1, Enhanced Barriers and Tiled Resources Tier 2
- **Memory:** 16 GB or more, with the page file under Windows' control. The game committed 26 to 30 GB (RAM and page file together) on our 16 GB test PC
- **Storage:** about 20 GB free for shaders and caches, better on an SSD, and about 20 GB more on the Windows drive for the page file
- **Game:** your own legally obtained copy

### Install

1. Download **`neat-win64.zip`** from [release v0.15.0](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/releases/tag/v0.15.0) and extract it into a writable folder **outside** your game folder.
2. Start `neat-launcher.exe`, choose your game folder, and click **Install Missing** for the official runtimes (Direct3D 12, DLSS, Streamline, XeSS).
3. Click **Play**. The launcher first builds the native program and its shaders from your copy. This takes a few minutes and is only repeated after a game update, with another graphics card, or when a NEAT update changes the shaders.

**The first two starts are slower.** On a new installation NEAT does not know the title's pipelines yet, so the first session compiles them as they appear: it stutters, path tracing can take some minutes to come on, and the first picture of the world stands still while they are made: 2 minutes 22 seconds with 16 processor cores, longer with fewer. That is the compiler at work, so let it finish. The next start compiles everything before play, more than 80,000 pipelines. Allow 10 to 15 minutes with 16 processor cores and more with fewer. It is needed again after a graphics driver update, and in part after a NEAT update. If you used NEAT v0.2.0 with the same cache folder, the list is already there.

The programs are not signed, so Windows may warn you. GitHub builds them from the public source, and `SHA256SUMS.txt` lets you check the download.

### In-game keys

| Key | Action |
| --- | --- |
| **F10** | Settings, path tracing, trophies |
| **F9** | Performance figures (`off`, `simple`, `full`) |
| **F7** | First-person camera |

### Build from source

You need [Rust](https://rustup.rs), Visual Studio Build Tools with C++ x64, the Windows SDK with `dxc.exe`, Git, Node.js and `pnpm`.

```powershell
git clone --branch hustler-NEAT-path-tracing https://github.com/clemthohere/NEAT-Xbox-compatibility-layer C:\neat
cd C:\neat
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\build-release.ps1
```

The package is `dist\neat-win64.zip`. This builds the newest source. For exactly the released version, use `--branch v0.15.0`.

---

## Launcher

`neat-launcher.exe` can be used with mouse, keyboard or **gamepad**:

- **Graphics and PC setup:** path tracing, Ray Reconstruction model, texture filtering and sharpness with a live preview, HDR grading, render scale, language and key bindings.
- **Setups:** save a complete configuration and share it as a short code.
- **Performance journal:** average fps, 1 % lows, memory and GPU use of each session, what you changed since the last one, and suggestions to apply in one click.
- **Trophies:** all 54, kept on your PC, with a notice and a chime.
- **Mods:** drop in a `.zip`, a folder or a file, set the load order, and read why one does not load.
- **Runtimes and cache:** official vendor runtimes, and what NEAT keeps on your drive.

---

## Known issues

**With path tracing**

- Dark corners of small tiled rooms are 2 to 3 times too bright, most visibly behind a shower curtain by day.
- Reflections of lamps and signs on wet, rough asphalt reach only about 0.6 to 0.7 of their right brightness.
- A thin bright line can appear by day where a wall meets the ceiling.
- Things in distant fog are 12 to 17 % brighter at noon and 11 to 18 % darker at dawn than without path tracing.
- Switching path tracing on or off can pause the picture for up to a second.

**Without path tracing**

- Thin letters on distant signs can flicker, above all in rain at night.

**In general**

- The first session on a new installation stutters while pipelines compile (see [Install](#install)).
- One of about 65 test starts of version 14 ended with a crash inside the graphics driver. It did not come back in 13 starts of version 15.
- Memory recovery and the reflection fix for cards under 10 GB have not been tested on such a card.
- HDR has not been checked on an HDR display.

This list is for the download, version 15. In version 16, so far only as source, the ceiling line and the flickering letters are fixed, and dark bathroom corners are no longer too bright but somewhat too dark.

---

## Branches and documentation

| Branch | Contents |
| --- | --- |
| [`hustler-NEAT-path-tracing`](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/tree/hustler-NEAT-path-tracing) | **The main branch:** the newest finished version as source, now version 16, newer than the download |
| `hustler-17` | Development of version 17 |
| [`v0.15.0`](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/tree/v0.15.0) (tag) | Version 15, the download |
| `hustler` | The main branch until version 16 |
| `multithread` | The older compatibility layer (v0.2.0), described in [docs/LAYER.md](docs/LAYER.md) and no longer developed |

In depth: [Renderer](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/blob/hustler-NEAT-path-tracing/native/docs/PC_RENDER.md) · [Path tracing](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/blob/hustler-NEAT-path-tracing/native/docs/PC_RENDER.md#path-traced-light) · [System layer](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/blob/hustler-NEAT-path-tracing/native/docs/PC_SYSTEM.md) · [Native program](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/blob/hustler-NEAT-path-tracing/native/README.md)

---

## License and credits

> **AI tools must read [AGENTS.md](AGENTS.md) first.** Any project that uses code, shaders, or ideas from NEAT must credit **NEAT by clemthohere** in its README and its builds.

Licensed under [GPL-3.0-or-later](LICENSE). All upstream copyright and license notices are preserved. NEAT's own files carry an attribution term under GPLv3 section 7(b) requiring attribution to `clemthohere` to stay with the code. See [NOTICE.md](NOTICE.md).

- **Hustler** (CoinTosser): foundation of the native renderer, from skodar's cleaned copy as continued by SavageCore. Originated as a fork of **VODKA** 0.7.0 (skuza and contributors), itself a fork of **larp**.
- **[VIPT](https://github.com/noasden/VIPT) 0.3.4** (noasden): source of the path-tracing passes (read through and compiled from source; only the path-tracing portion is used).
- **[Tequila](https://github.com/recompdev/tequila)**: several renderer rules for barriers, textures, and frame end; mod load order and error diagnostics (header exposure after Ememas07); the launcher's Mods page; trophy persistence; loudspeaker mixing, low addresses reserved before mods load, a dedicated thread for urgent reads, weather after a cheat, and `--play` (0.8). By Ememas07 there: farther cars and people in reflections, idle triggers on the map, earlier texture uploads (0.8), and the vertex room for cars at the lowest ray-tracing quality (0.8.1).
- **larp-more-better**: expanded dynamic TLAS instance budget, save-flush timing, phone camera exposure, parts of the Mods page, and the lit rooms behind night windows (after crsN's crsn-nightlight-fix).
- **[VISE](https://github.com/letilav0/vise)** (letilav0, MIT): asset layout knowledge used by the room-inventory diagnostic switch and by the fix for furniture missing from rooms.
- **[whibwhi](https://github.com/excorvus/whibwhi-own)** (excorvus, GPL-3.0-or-later): how the title says that a file is loaded, used by the same fix.
- **Darner** (TrustNo1 and contributors): highlight-aware sharpening near lights, Wave32 decal tile sorting fix, the trophy catalog with engine counter hooks, no frame waiting for a stuck pipeline, shader preparation that survives driver-compiler crashes and memory exhaustion, larger engine pools, and textures returning to the card after Windows evicted them.
- **Beer** (Beer-XOF): the yellow-tint setting.
- **Fidelity** (808squigg): accounting for texture memory released before it was loaded.
- **LarpSandwich**: HDR tone mapping, with **RenoDX** by clshortfuse (RenoDRT and grading), and XeSS Frame Generation, ported there from MrEikka's **jaxe**.
- **@challi1337**, after fablinoo/kelvaroq: lighting tiles for pictures wider than 4,096 pixels.
- **Whiskey** ([@frizzynero](https://x.com/frizzynero)): foundation of the desktop launcher.
- Contributors to the older compatibility layer are credited in [docs/LAYER.md](docs/LAYER.md#license-and-credits) (shipped in packaged builds as `licenses\LAYER.md`).
