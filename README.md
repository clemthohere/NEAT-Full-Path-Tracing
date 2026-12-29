<p align="center">
  <img alt="NEAT: real-time path tracing, global illumination, ambient occlusion and reflections on native Direct3D 12" src="docs/neat-banner.jpg" width="100%">
</p>

<p align="center">
  <strong>Real-time path tracing on a native Direct3D 12 renderer</strong><br>
  Xbox Series X · Windows x64 · NVIDIA RTX · Direct3D 12 · GPL-3.0-or-later
</p>

<p align="center">
  <a href="https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/releases/tag/v0.15.0"><strong>Download NEAT v0.15.0 (version 15)</strong></a>
  · <a href="#performance-at-a-glance">Performance</a> · <a href="#path-tracing-levels">Levels</a> · <a href="#how-neat-compares">Compare</a> · <a href="#install">Install</a> · <a href="#known-issues">Known issues</a> · <a href="CHANGELOG.md">Changelog</a>
</p>

> **Bring your own legally obtained game files.** This independent project includes no game files, saves, shader dumps or proprietary runtimes, and has no affiliation with the publisher or platform holder.

---

## Real-time path tracing, native on PC

NEAT runs your own copy of an Xbox Series title as a native Windows x64 program and replaces its lighting with **real-time path tracing** — global illumination, ray-traced ambient occlusion, reflections, local-light shadows, emissive lighting, glass, subsurface transmission and volumetric haze. Path tracing is off at first: toggle it live with **F10** or in the launcher.

- **Global illumination (GI):** light bounces up to 6 times at `normal` (8 at `max`), carrying colour bleeding from every surface.
- **Ambient occlusion (AO):** contact shadows and dark corners come from real ray visibility, so they follow the geometry.
- **ReSTIR:** reuses good light paths from nearby pixels and previous frames, checking visibility with rays so light does not leak through walls or vanish through narrow gaps.
- **DLSS Ray Reconstruction:** NVIDIA's neural denoiser reconstructs clean lighting, reflections and raw shadows from low sample counts.
- **No console emulation or live shader translation:** the title's x64 code runs natively on Direct3D 12, and every console shader compiles to DXIL once before first launch.
- **Foundation:** built on CoinTosser's **Hustler** renderer with path-tracing passes from noasden's **VIPT 0.3.4** ([credits](#license-and-credits)). Always uses Xbox Series X presets (Series S is no longer offered).

---

## Performance at a glance

Measured on an **RTX 5080 Laptop (16 GB)** at **1440p**, **DLSS Performance**, **Ray Reconstruction** on, **no Frame Generation**:

| Build and mode | Daytime | Rainy night | Notes |
| --- | ---: | ---: | --- |
| **Path tracing `normal` (v16, source)** | **38.6 fps** | **36.7 fps** | Last builds before v16's final lamp fix |
| **Path tracing off (v16, source)** | **48.0 fps** | **49.1 fps** | Last builds before v16's final lamp fix |
| Path tracing `normal` (v15, download) | 37.4 fps | 33.9 fps | 72 km/h street drive; 5.6 / 7.9 ms PT cost |
| Path tracing off (v15, download) | 47.1 fps | 46.2 fps | 72 km/h street drive |

Frame Generation (DLSS up to 6× on RTX 50, 2× on RTX 40; XeSS 2× on other RTX cards) was off in every benchmark. See [More benchmarks](#more-benchmarks) for v15 percentiles, memory use, 4K numbers and the Hustler d137 route.

---

## Path tracing levels

Switch live with **F10**, or set it in the launcher for the next start. Only `normal` has been benchmarked (above); `light`, `high` and `max` have no measured fps.

| Level | Paths per pixel | Max bounces | Cache cells relit / frame | Ray length |
| --- | --- | ---: | ---: | ---: |
| `light` | 1 on every other pixel | 3 | 32,768 | 1.2 km |
| `normal` | 1 | 6 | 49,152 | 2.0 km |
| `high` | 2 | 6 | 98,304 | 2.5 km |
| `max` | 4 | 8 | 131,072 | 3.5 km |

- **Ray budget:** up to ~4 million rays per frame at internal resolutions up to 1920 × 1080. At 4K DLSS Performance, `high` and `max` therefore trace roughly the same count (just under 2 rays per pixel), though `max` still uses more bounces, samples more lamps and relights more of the cache.
- **VRAM:** 544 MiB up to 2.1 million internal pixels (4K DLSS Performance, 1440p Quality); 1,166 MiB up to 5 million (4K DLSS Quality, 1440p DLAA). Above that (for example 4K DLAA), path tracing does not run. Nothing is allocated while it is off.
- **Start-up:** from the second start on, path-tracing programs are compiled before play and turn on in 2 to 3 seconds. On a new installation, first-session compilation can take some minutes (see [Install](#install)).
- **Requires:** an NVIDIA RTX card and DLSS enabled (the default; DLAA counts). NEAT enables Ray Reconstruction automatically.

---

## How NEAT compares

| Project | Relationship to NEAT | Where it is ahead of NEAT |
| --- | --- | --- |
| **Hustler d137** (`3c9bfcc`) | Base native renderer. NEAT adds path tracing, raw shadows, Opacity Micromaps, Enhanced Barriers, shadowed local lights, rain/puddles and **+10 % fps at 1440p** (PT off, v13: 46.7 vs 42.3 fps) | Faster at **4K with path tracing off** on the city route: 33.5 fps (VODKA 0.7.6: 33.8 fps) vs NEAT v13's 30.0 fps, because NEAT's extra shadow and reflection passes cost more there |
| **[VIPT](https://github.com/noasden/VIPT)** | Brought path tracing to this title; NEAT's passes come from v0.3.4 and are extended in a native renderer with emissive, material, volumetric and Shader Execution Reordering work | Lists **8 GB GPUs** as its minimum; NEAT has only been tested on **16 GB** |
| **[Tequila](https://github.com/recompdev/tequila)** | Has its own path-tracing mode (not measured against NEAT) | Early support for **AMD and Intel GPUs**; NEAT is **NVIDIA RTX only** |
| **larp-more-better** | Has its own path-tracing mode (not measured against NEAT) | Not measured against NEAT |

NEAT would not exist without these projects. See [NEAT vs baseline Hustler d137](#neat-vs-baseline-hustler-d137) for the full feature and route breakdown.

---

## How the path tracer works

With path tracing on, one **wavefront path tracer** (DXR 1.1 inline ray queries) replaces the engine's light probes, ray-traced reflections, diffuse gather and gather denoiser. At `normal`, it traces one diffuse path per pixel plus a reflection ray on smoother surfaces, getting its quality from importance sampling and reuse rather than brute force.

### Light transport

| Technique | What it does in NEAT |
| --- | --- |
| **Multi-bounce global illumination** | Bounces light up to 6 times at `normal` and 8 at `max` with colour bleeding on every surface. Reflections are followed off the first two surfaces; later bounces are diffuse |
| **Ambient occlusion** | Derived from real ray visibility. The engine's own AO term is cut to a quarter on the world and about half on characters |
| **ReSTIR** | Spatiotemporal reservoir resampling of light paths. Neighbouring samples are checked with visibility rays to stop light leaking through walls and keep light through narrow gaps |
| **Path guiding** | Each region learns incoming light directions in 64 bins, with a 4 × 4 finer grid for the four strongest, so rays find a small window across a dark room |
| **World-space radiance cache** | Hashed cells from 12.5 cm near the camera end long paths early. By day, interior and exterior light use separate cells to prevent leaks around windows and doors |
| **Next-event estimation** | Shadow rays to the sun's disc and local lights at every path vertex, so lamps stop at walls, pillars and people |
| **Emissive importance sampling** | Neon, screens, signals and lit panels act as real light sources, combined with BSDF sampling via **multiple importance sampling (MIS)**. Wet-ground reflections also aim at headlights and street lamps |
| **Shader Execution Reordering** | On RTX 40 and newer, the GPU regroups hit shading by material for better coherence |

### Materials and media

| Technique | What it does in NEAT |
| --- | --- |
| **Layered BSDFs** | Clear coat, car paint and water films get their own reflection ray above the base layer, each with its own normal and roughness. Satin and velvet use a separate sheen layer |
| **Metals and gloss in secondary hits** | Chrome in a mirror looks like chrome, and its highlights use the same shadow rays |
| **Glass** | Fresnel losses and coloured transmission for bounced light, shadow rays and reflections |
| **Window sun reflections** | Sunlit panes cast sharp patches of light onto streets and façades (specular caustics) |
| **Skin and hair** | Subsurface transmission through thin body parts (Christensen-Burley diffusion profile). Local lights on hair use a Marschner/Karis BSDF |
| **Foliage and fabric** | Leaves, curtains, lampshades and awnings transmit light both directly and in secondary hits |
| **Interior mapping** | Shops and rooms behind flat windows appear lit inside reflections |
| **Froxel volumetrics** | A camera-aligned 160 × 90 × 64 grid (240 × 108 × 64 at higher internal resolutions) adds emissive in-scattering to haze and shadows local lamps in it |

### Checked against ground truth

NEAT includes a development **reference path tracer**: up to 12 bounces, no cache, no resampling and no clamping, accumulated over hundreds of frames.

- **Version 15 pre-release (`normal` vs reference):** whole-frame average brightness was 0.91 on a wet street at night, 1.06 on a street with people at night, 1.07 in foliage, 1.05 in a daytime motel room and 1.20 in its bathroom. Single parts differ more (see [Known issues](#known-issues)).
- **Version 16 (source):** a daytime street is within 1 % of the reference picture.

---

## Beyond path tracing

These renderer features work with path tracing on or off unless noted. Raw shadows and sharper, calmer reflections need DLSS Ray Reconstruction (on by default with DLSS).

**Ray tracing**

- **Raw shadows into Ray Reconstruction:** sun and local-light shadows go straight to the neural denoiser as raw rays (a few per pixel), skipping the console's temporal and spatial filters.
- **Opacity Micromaps (OMM):** on RTX 40 and newer, hardware skips transparent holes in leaves, fences and grates instead of running a shader for each.
- **Sharper hybrid reflections (PT off):** traced at full internal resolution, with real trees up to 4× farther away, cars and people up to ~150 m (75–100 m in the title), and textures sampled for the output resolution.
- **Lamp shadows (PT off):** unshadowed local lights no longer shine through walls and pillars (vehicle headlights are the exception).
- **Stable specular (PT off):** rough reflections resolve from neighbouring rays, reducing sparkle on walls, ceilings and wet ground.
- **Larger dynamic TLAS:** 1,024 moving objects instead of 384 at every quality level on cards with more than 10 GB.

**Direct3D 12**

- **Enhanced Barriers** naming pipeline stages for most waits instead of global waits.
- **Async compute** beside graphics, with 6 to 8 command-recording threads depending on CPU (the title uses 5).
- **Bindless resources** (Shader Model 6.6), **mesh shaders** and **tiled resources**.
- **PSO precompilation:** pipelines compile before play and persist. If the driver compiler crashes or memory runs short, preparation continues in a new process.

**Image and latency**

- **DLSS Super Resolution and DLAA** with RCAS or CAS sharpening.
- **DLSS Frame Generation** (2× on RTX 40, up to 6× on RTX 50) and **XeSS Frame Generation** (2× on other RTX cards).
- **NVIDIA Reflex** paired with NEAT's frame pacer, which predicts CPU and GPU load to start each tick as late as possible.
- **HDR10** with selectable tone mappers (RenoDRT, ACES, DICE, Reinhard and others; not yet verified on an HDR display).

**World and comfort**

- **Weather:** working rain with overcast skylight, wet roughness and puddles.
- **Sound:** 5.1 and 7.1 speaker output beside headphones.
- **View and colour:** first-person camera (**F7**) and an adjustable yellow filter.
- **Drive-friendly caches:** identical pipelines are stored once, cache files grow in large blocks, and outdated driver caches are removed.

---

## What is new

### Version 16 (source only, no download yet)

- **Accurate daytime path tracing:** daytime streets match the multi-second reference within 1 %; backlit curtains keep their colour; the daytime wall-ceiling bright line is gone; dark bathroom corners are no longer too bright (now somewhat too dark).
- **Calm, full-brightness wet-road reflections at night:** street lamps, signs and signals reflect at full brightness, stay steady while driving, update immediately when a signal changes colour, and leave no round spots when lights turn on.
- **Cleaner rain and haze:** rain falls as whole, soft streaks without drops sticking to sign letters; fog and rain keep the engine's light and haze with path tracing (including under cover and in mirrors); thin letters on distant signs no longer flicker at night in rain.
- **Lower path-tracing cost:** GPU pass time drops to 7.7 ms by day (v15: 9.1 ms) and 10.2–10.6 ms on a rainy night (v15: 11.2 ms).
- **Smoother first starts and idle launcher:** the watchdog recognises driver shader compilation so a long first frame does not terminate the game, and the open launcher uses next to no CPU.

### Version 15 (current download, vs version 12)

- **Path tracing:** emissive importance sampling, layered BSDF rays, coloured glass, window sun caustics, skin and hair, light through curtains/awnings, fine froxel volumetrics, fixed storm puddles and fog reflections, and 2–3 second toggle start-up once precompiled.
- **Picture:** farther reflections, chrome without black streaks, calmer rough reflections.
- **Stability:** shader prep survives driver-compiler crashes, evicted textures return to VRAM (untested on small cards), and furniture no longer goes missing from rooms.
- **Launcher:** yellow filter control and `neat-launcher.exe --play` for shortcuts or Steam.

See [CHANGELOG.md](CHANGELOG.md) for the full history since v0.2.0.

---

## More benchmarks

RTX 5080 Laptop (16 GB), Ryzen 9 8940HX, 16 GB RAM, NVIDIA driver 635.05. DLSS Performance, Ray Reconstruction and Reflex on, **no Frame Generation**, 120 fps cap.

### Version 15 at 2560 × 1440

Repeatable 72 km/h drive along a city street without traffic (28 December 2026). Frame rates are from the median frame time:

| Drive | Frame rate | Median | 95th percentile | 99th percentile | Longest frame |
| --- | ---: | ---: | ---: | ---: | ---: |
| Path tracing `normal`, noon | **37.4 fps** | 26.8 ms | 33.0 ms | 36.0 ms | 41.1 ms |
| Path tracing `normal`, rainy night | **33.9 fps** | 29.5 ms | 36.9 ms | 41.1 ms | 57.1 ms |
| Path tracing off, noon | **47.1 fps** | 21.2 ms | 26.9 ms | 33.8 ms | 71.9 ms |
| Path tracing off, rainy night | **46.2 fps** | 21.6 ms | 26.1 ms | 28.7 ms | 48.0 ms |

- **Path-tracing cost:** 5.6 ms/frame at noon and 7.9 ms on a rainy night (its own GPU passes take 9.1 and 11.2 ms, partly offset by engine passes they replace).
- **Earlier versions:** v14 hit 35.1 and 32.8 fps with path tracing; v13 was faster (42.9 and 38.6 fps) because its path tracer did less.
- **Memory on that drive:** 12.0 GiB VRAM and 26.3 GiB committed (RAM + page file).

### 3840 × 2160 (earlier versions)

Version 15 has not been measured at 4K yet. Path tracing does more work per frame since version 12, so expect it to run slower than shown here:

| Scene | Path tracing | Version | Median |
| --- | --- | ---: | ---: |
| Street at noon | off | 14 | 31.3 fps · 31.9 ms |
| Street on a rainy night | off | 14 | 30.5 fps · 32.8 ms |
| Street at noon, 72 km/h | `normal` | 12 | 28.2 fps · 35.5 ms |
| Street on a wet night, 72 km/h | `normal` | 12 | 26.2 fps · 38.2 ms |

### NEAT vs baseline Hustler d137

Same PC, save, settings and scripted ~3-minute city route at 2560 × 1440, path tracing off:

| Build | Average | Median | 99th percentile |
| --- | ---: | ---: | ---: |
| **NEAT version 13** | **46.7 fps** | **21.3 ms** | **26.6 ms** |
| Hustler d137 (`3c9bfcc`) | 42.3 fps | 23.6 ms | 29.1 ms |

That is **10 % more fps** with more shadow and reflection work. Hustler's run had no direct sunlight and a 60 fps cap; each build was driven once. Version 15 has not run this route, though with path tracing off on the street drive above it matched v13 at noon (47.1 vs 47.6 fps, with some longer frames) and led on a rainy night (46.2 vs 43.7 fps).

| Feature | Hustler d137 | NEAT |
| --- | --- | --- |
| Path tracing | None | `light`, `normal`, `high`, `max` |
| Shadows for Ray Reconstruction | Filtered by console passes first | Raw rays |
| Alpha-tested foliage and fences | Shader code tests every hole | Opacity Micromaps (RTX 40+) |
| GPU synchronization | Global waits | Enhanced Barriers with named pipeline stages for most waits |
| Moving objects rays can hit | 384 (1,024 at highest quality) | 1,024 on cards with more than 10 GB |
| Local lights without shadows | Shine through walls | Cast shadows (vehicle headlights only with path tracing) |
| Rain and wet ground | Off unless forced | On, with puddles |

---

## Install

### Requirements

- **OS & CPU:** Windows 11 24H2 or newer (older versions lack D3D12 GPU upload heaps), CPU with AVX2.
- **GPU:** NVIDIA RTX with a current driver and **Resizable BAR** enabled. Checks for Shader Model 6.6, mesh shaders, DXR 1.1, Enhanced Barriers and Tiled Resources Tier 2.
- **RAM:** 16 GB or more with the Windows page file enabled (committed 26–30 GB RAM + page file on our 16 GB test PC).
- **Storage:** ~20 GB free for shaders and caches (SSD recommended), plus ~20 GB on the Windows drive for the page file.
- **Game:** your own legally obtained copy.

### Steps

1. Download **`neat-win64.zip`** from [release v0.15.0](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/releases/tag/v0.15.0) and extract it to a writable folder **outside** your game folder.
2. Run `neat-launcher.exe`, pick your game folder, and click **Install Missing** for the official runtimes (Direct3D 12, DLSS, Streamline, XeSS).
3. Click **Play**. The launcher builds the native program and shaders from your copy once (a few minutes; repeated only after a game update, a GPU change, or a NEAT shader update).

**The first two starts are slower.** On a fresh install, NEAT compiles pipelines as they appear in the first session: expect stutter, several minutes before path tracing turns on, and a frozen first world frame while compiling (2 minutes 22 seconds on 16 CPU cores; longer on fewer — let it finish). The second start precompiles everything before play (80,000+ pipelines: 10–15 minutes on 16 cores, longer on fewer). Precompilation repeats after a GPU driver update and partly after a NEAT update. If you already used NEAT v0.2.0 with the same cache folder, the pipeline list is reused.

Binaries are unsigned, so Windows may warn you. GitHub builds them from public source; verify downloads with `SHA256SUMS.txt`.

### In-game keys

| Key | Action |
| --- | --- |
| **F10** | Settings, path tracing, trophies |
| **F9** | Performance figures (`off`, `simple`, `full`) |
| **F7** | First-person camera |

### Build from source

Requires [Rust](https://rustup.rs), Visual Studio Build Tools (C++ x64), Windows SDK with `dxc.exe`, Git, Node.js and `pnpm`.

```powershell
git clone --branch hustler-NEAT-path-tracing https://github.com/clemthohere/NEAT-Xbox-compatibility-layer C:\neat
cd C:\neat
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\build-release.ps1
```

Outputs `dist\neat-win64.zip` from the newest source (currently version 16). For the released v0.15.0 build, use `--branch v0.15.0`.

---

## Launcher

`neat-launcher.exe` works with mouse, keyboard or **gamepad**:

- **Graphics and PC setup:** path tracing, Ray Reconstruction model, texture filtering and sharpness with a live preview, HDR grading, render scale, language and key bindings.
- **Setups:** save a full configuration and share it as a short code.
- **Performance journal:** per-session average fps, 1 % lows, memory and GPU use, what changed since the last run, and one-click suggestions.
- **Trophies:** all 54 tracked locally with an overlay notice and chime.
- **Mods:** drop in a `.zip`, folder or file, set load order, and see why a mod failed to load.
- **Runtimes and cache:** manage official vendor runtimes and local cache files.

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

This list is for the download, version 15. In version 16 (source only so far), the ceiling line and flickering letters are fixed, wet-road lamp and sign reflections reach full brightness, and dark bathroom corners are no longer too bright but somewhat too dark.

---

## Branches and documentation

| Branch | Contents |
| --- | --- |
| [`hustler-NEAT-path-tracing`](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/tree/hustler-NEAT-path-tracing) | **Main branch:** newest finished version as source (now version 16, newer than the download) |
| `hustler-17` | Development of version 17 |
| [`v0.15.0`](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/tree/v0.15.0) (tag) | Version 15, the download |
| `hustler` | Main branch until version 16 |
| `multithread` | Older compatibility layer (v0.2.0), documented in [docs/LAYER.md](docs/LAYER.md) and no longer developed |

In depth: [Renderer](native/docs/PC_RENDER.md) · [Path tracing](native/docs/PC_RENDER.md#path-traced-light) · [System layer](native/docs/PC_SYSTEM.md) · [Native program](native/README.md)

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
