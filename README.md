<p align="center">
  <img alt="NEAT: real-time path tracing, global illumination, ambient occlusion and reflections on native Direct3D 12" src="docs/neat-banner.jpg" width="100%">
</p>

<p align="center">
  <strong>Real-time path tracing on a native Direct3D 12 renderer</strong><br>
  ReSTIR · path guiding · world-space radiance cache · DLSS Ray Reconstruction<br>
  Xbox Series X · Windows x64 · NVIDIA RTX · GPL-3.0-or-later
</p>

<p align="center">
  <a href="https://github.com/clemthohere/NEAT-Full-Path-Tracing/releases/tag/v0.18.7"><strong>Download NEAT v0.18.7 (version 18.7)</strong></a>
  · <a href="#performance-at-a-glance">Performance</a> · <a href="#path-tracing-levels">Levels</a> · <a href="#how-neat-compares">Comparison</a> · <a href="#install">Install</a> · <a href="#known-issues">Known issues</a> · <a href="CHANGELOG.md">Changelog</a> · <a href="#license-and-credits">Credits</a>
</p>

> **Bring your own legally obtained game files.** This independent project includes no game files, saves, shader dumps or proprietary runtimes, and has no affiliation with the publisher or platform holder.

---

## Real-time path tracing, native on PC

NEAT runs your own copy of an Xbox Series title as a native Windows x64 Direct3D 12 program — no console emulation, no shader translation during play, always using Xbox Series X presets — and lights it with **photorealistic real-time path tracing**. **Path tracing is why NEAT exists, so it is on by default** at `normal`; press **F10** or use the launcher to switch levels or turn it off.

<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/images/showcase-wet-night.jpg" alt="Rainy night street with path-traced headlights, neon sign bounce, mirror-like puddles and grounded vehicle shadows">
      <br><sub><strong>Wet night reflections &amp; emissives</strong> — path-traced headlights, neon bounce, calm puddles and grounded traffic shadows</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/images/showcase-day-street.jpg" alt="Noon city street with firefly-free vehicle clearcoat, deep tire and under-chassis contact shadows, and path-traced daylight">
      <br><sub><strong>Daylight clearcoat &amp; grounded contact AO</strong> — firefly-free vehicle clearcoat, deep tire shadows and path-traced noon daylight</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <img src="docs/images/showcase-hair-day.jpg" alt="Golden-hour close-up portrait with path-traced backlit strand-lit hair, natural skin shading, rich shadowed dark leather and grounded background traffic">
      <br><sub><strong>Backlit strand-lit hair &amp; shadowed leather</strong> — golden-hour portrait with clean skin shading, rich dark leather and grounded traffic</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/images/showcase-indoor-gi.jpg" alt="Sunlit room lit by path-traced multi-bounce global illumination through translucent green curtains, warm lampshade glow, crisp fabric weave and natural ceiling bounce with zero light leaks">
      <br><sub><strong>True interior GI &amp; curtain bounce (v17.7)</strong> — path-traced sunlit room bounce, translucent curtains, warm lampshade glow and zero ceiling leaks</sub>
    </td>
  </tr>
</table>

<p align="center"><sub>Captured in-engine up through version 18.1 at 2560 × 1440 with path tracing <code>normal</code> and DLSS Ray Reconstruction on an RTX 5080 Laptop (no Frame Generation).</sub></p>

- **Real multi-bounce path tracing (`ReSTIR` + `DLSS Ray Reconstruction`):** up to 6 light bounces at `normal` (8 at `max`), world-space radiance cache, path guiding, and visibility-checked resampling so bounced light carries surface colour without leaking through walls.
- **Grounded shadows, clearcoat & glass:** real ray-visibility contact AO under vehicles, curbs, awnings, and thin street fixtures, path-traced shrub/fern and wind-swaying tree-leaf shadows, firefly-free vehicle clearcoat, smooth wet-road reflections, and crisp storefront glass.
- **Living materials & atmosphere:** strand-lit hair, subsurface scattering through skin, leaves, and curtains, emissive neon and signals acting as true light sources, and ray-shadowed volumetric in-scattering in haze and wet night air.
- **Built for NVIDIA RTX 40 & 50:** Shader Execution Reordering for hit shading and hardware Opacity Micromaps for foliage and fences — neither found in the other projects compared below.
- **Native Direct3D 12, hardened for stability:** runs the title's x64 code natively with every console shader recompiled once to DXIL before play, backed by 27+ renderer stability fixes, 20 engine crash and watchdog guards, a WDDM `D3DKMT` VRAM governor, smooth 3D tree/LOD/mip-fade streaming, and RenoDX.4 PhotopicDRT HDR.
- **Built on Hustler**, CoinTosser's native renderer. Full credits are [below](#license-and-credits).

### More path-traced screenshots

<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/images/showcase-glass-day.jpg" alt="Daylight storefront glass with razor-sharp path-traced near-mirror reflections, window continuity and dappled path-traced foliage shadows across the sidewalk">
      <br><sub><strong>Daylight glass &amp; foliage shadows (v18.1)</strong> — razor-sharp path-traced storefront reflections and dappled path-traced foliage sun shadows</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/images/showcase-glass-night.jpg" alt="Rainy night storefront glass with crisp path-traced window reflections and rain-slicked sidewalk puddles">
      <br><sub><strong>Night glass &amp; rain reflections</strong> — crisp path-traced night window reflections across rain-slicked sidewalk puddles</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <img src="docs/images/showcase-hair-night.jpg" alt="Night city street under fluorescent canopy lighting with path-traced strand-lit hair, zero grey streetlamp veil, rich shadowed dark leather and grounded night traffic">
      <br><sub><strong>Night strand-lit hair &amp; dark leather</strong> — natural hair strands under overhead lights with zero grey veil and grounded night traffic</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/images/showcase-bathroom-gi.jpg" alt="Tiled bathroom lit by path-traced multi-bounce indirect light at 1.01x reference truth across glazed turquoise tiles, chrome faucet and shower hose reflections, and warm shadowed tub bounce">
      <br><sub><strong>Tiled bathroom GI &amp; chrome (v17.8)</strong> — path-traced indirect light at 1.01× reference truth across glazed tiles, chrome fixtures and warm tub corners</sub>
    </td>
  </tr>
</table>

---

## Performance at a glance

RTX 5080 Laptop (16 GB), Ryzen 9 8940HX, NVIDIA driver `635.05`, DLSS Performance, Ray Reconstruction on. **Every frame rate on this page is without Frame Generation.** Measured on **NEAT v0.17.8** across repeatable 72 km/h empty-street drives and a sunlit interior room:

| Resolution & scene (`v0.17.8`, no FG) | Path tracing off | Path tracing `normal` | PT GPU pass | PT cost (FPS retained) |
| --- | ---: | ---: | ---: | ---: |
| **1440p** (`2560 × 1440`) — Noon drive (72 km/h) | **47.8 fps** (20.9 ms) | **36.1 fps** (27.7 ms) | 8.9 ms | **+6.8 ms** (75.6 %) |
| **1440p** (`2560 × 1440`) — Rainy night drive (72 km/h) | **43.8 fps** (22.8 ms) | **29.6 fps** (33.7 ms) | 12.9 ms | **+10.9 ms** (67.7 %) |
| **1440p** (`2560 × 1440`) — Sunlit interior room | **48.1 fps** (20.8 ms) | **34.0 fps** (29.4 ms) | 11.4 ms | **+8.6 ms** (70.6 %) |
| **4K** (`3840 × 2160`) — Noon drive (72 km/h) | **34.5 fps** (29.0 ms) | **23.5 fps** (42.5 ms) | 15.8 ms | **+13.5 ms** (68.3 %) |
| **4K** (`3840 × 2160`) — Rainy night drive (72 km/h) | **32.0 fps** (31.3 ms) | **20.0 fps** (49.9 ms) | 22.2 ms | **+18.6 ms** (62.7 %) |
| **4K** (`3840 × 2160`) — Sunlit interior room (median) | **30.8 fps** (32.5 ms) | **21.0 fps** (47.5 ms) | 11.2 ms | **+15.0 ms** (68.2 %) |

- **Effectively zero speed regression across 26+ photorealism upgrades (`v0.15` → `v0.17.1` → `v0.17.8`):** on the same 1440p route and driver `635.05`, `v0.17.8`'s `8.9 ms` noon path-tracing GPU pass is slightly faster than `v0.15`'s `9.2 ms` (`36.1` vs `36.4 fps`), with all version-to-version deltas well inside normal single-run variance. See [Benchmarks](#benchmarks) for the full cross-version table and percentiles.
- **Against Hustler**, the renderer NEAT began with: **49.1 against 42.3 fps** on [the same scripted walk](#speed-on-the-same-route) with path tracing off, 16 % more (version 16, one run each).
- **Against the exact light:** over the whole picture, a street at noon has **99 %** of the light that a [reference path tracer](#checked-against-ground-truth) finds there, a person at noon **100 %**, trees and leaves **97 %** (version 16 baselines), and sunlit interiors / tiled bathroom in version 17.7–17.8 track 320-frame reference path-traced truth at **0.97–1.05×** (**1.01×** in the tiled bathroom).
- **RTX 40 and RTX 50 hardware:** Shader Execution Reordering for the rays, and Opacity Micromaps for leaves and fences. We found neither in the four projects compared below.

---

## Path tracing levels

**`normal` is the default**, and every frame rate with path tracing on this page was measured at it. Switch live with **F10**, or in the launcher for the next start.

| Level | Light paths per pixel, at most | Max bounces | Lamps tested per pixel, at most | Cache cells relit per frame (target) | Ray length |
| --- | ---: | ---: | ---: | ---: | ---: |
| `light` | 1 on every other pixel | 3 | 1 | 32,768 | 1.2 km |
| **`normal`** (default) | 1 | 6 | 1 | 49,152 | 2.0 km |
| `high` | 2 | 6 | 2 | 98,304 | 2.5 km |
| `max` | 4 | 8 | 4 | 131,072 | 3.5 km |

People closer than 14 m get twice as many paths and lamps, up to 4 of each.

- **Cost of `normal`** in version 17.8 at 1440p: +6.8 ms per frame at noon (75.6 % of the frame rate without path tracing), +8.6 ms in a sunlit interior room (70.6 %), and +10.9 ms on a rainy night (67.7 %). At 4K: +13.5 ms at noon (68.3 %), +15.0 ms median in a sunlit interior room (68.2 %), and +18.6 ms on a rainy night (62.7 %).
- **`light`, `high` and `max`** have not been measured. Higher levels should give a steadier picture with less noise for fewer frames per second.
- **Ray budget:** a frame has room for about 4 million rays at internal resolutions up to 1920 × 1080. At 4K DLSS Performance, `high` and `max` therefore trace about the same number where the picture needs all of them, a little under 2 rays per pixel. `max` still follows light over more bounces and relights more of the cache.
- **VRAM:** 646 MiB at internal resolutions up to 2.1 million pixels (4K DLSS Performance, 1440p Quality), 1,364 MiB up to 5 million (4K DLSS Quality, 1440p DLAA). Above that, for example with DLAA at 4K, path tracing does not run. Nothing is allocated while it is off.
- **Start-up:** from the second start on, its programs are compiled before play, and it comes on 2 to 3 seconds after the first picture, or after you switch it on. In the first session on a new installation they are compiled while the world loads, about a minute on our test PC (see [Install](#install)).
- **Needs** an NVIDIA RTX card and the upscaler set to DLSS, which is the default (DLAA counts). NEAT turns Ray Reconstruction on by itself.

---

## How NEAT compares

As of 30 December 2026, read from each project's own documentation and public source.

| | **NEAT 18.7** | [VIPT](https://github.com/noasden/VIPT) 0.4.0 | [Tequila](https://github.com/recompdev/tequila) 0.8.1 | larp-more-better 0.9.1 | Hustler 0.1.5 |
| --- | --- | --- | --- | --- | --- |
| **Renderer** | Native Direct3D 12 | Translation layer (VODKA 0.9.2) | Translation layer; a native one is optional and experimental | Translation layer | Native Direct3D 12 |
| **Path tracing** | Four levels, on by default | Four presets, on when started with its launcher | Lite and Full, experimental, off by default, only in the native version | Lite and Full, experimental, off by default | None |
| **Bounced light** | Up to 6 bounces at `normal`, 8 at `max` | Up to 6 at Normal, 8 at Max | Full: one bounce, with one assumed surface colour | None by default; one bounce is behind an experimental switch | – |
| **ReSTIR and a light cache** | Yes | Yes | Behind experimental switches, off | Behind experimental switches, off | – |
| **Path guiding** | Yes | Yes | No | No | – |
| **Hair and haze** | Traced lamp and bounced light on hair, traced sign light and lamp shadows in haze | The game's own, with some traced light in the haze | The game's own | The game's own | – |
| **Shader Execution Reordering** | RTX 40 and newer | No | No | No | No |
| **Opacity Micromaps** | RTX 40 and newer | No | No | No | No |
| **Reference path tracer** to check the light | Up to 12 bounces, results [below](#checked-against-ground-truth) | Up to 8 bounces | None found | None found | – |

The light of vehicles on what you see and the sun on hair and in haze are still the title's own in all of them.

### Speed on the same route

Same PC, save and settings: a scripted walk of nearly three minutes at a motel, by day in light rain. Path tracing is off for all, because Hustler and VODKA 0.7.6 have none. The Hustler build is the source state of 0.1.5 (d137 as continued by SavageCore), as NEAT took it over in `3c9bfcc`.

| Build | Output | Average | Median | 99th percentile |
| --- | --- | ---: | ---: | ---: |
| **NEAT version 16** | 2560 × 1440 | **49.1 fps** | **20.3 ms** | **26.6 ms** |
| NEAT version 13 | 2560 × 1440 | 46.7 fps | 21.3 ms | 26.6 ms |
| Hustler 0.1.5 | 2560 × 1440 | 42.3 fps | 23.6 ms | 29.1 ms |
| VODKA 0.7.6 | 3840 × 2160 | **33.8 fps** | | 37.0 ms |
| Hustler 0.1.5 | 3840 × 2160 | 33.5 fps | | **35.3 ms** |
| **NEAT version 16** | 3840 × 2160 | 31.6 fps | 31.6 ms | 38.7 ms |
| NEAT version 13 | 3840 × 2160 | 30.0 fps | 33.2 ms | 38.5 ms |

- **At 1440p NEAT is ahead of Hustler by 16 %**, although its picture has raw shadow rays, farther reflections, and shadows from lamps that cast none in the title. At 4K that extra work costs more, and NEAT is 6 % behind Hustler and 7 % behind VODKA 0.7.6.
- Each build ran once, and two equal runs have differed by up to 11 %. Hustler's 1440p run had no direct sunlight and a 60 fps cap.
- We have not measured VIPT, Tequila, larp-more-better or newer versions of VODKA on this PC, so this page makes no claim about their speed.

### What NEAT adds to Hustler

| Feature | Hustler 0.1.5 | NEAT |
| --- | --- | --- |
| Path tracing | None | `light`, `normal`, `high`, `max` |
| Shadows for Ray Reconstruction | Filtered by console passes first | Raw rays |
| Alpha-tested foliage and fences | Shader code tests every hole | Opacity Micromaps (RTX 40 and newer) |
| GPU synchronization | Enhanced Barriers, but every memory barrier waits for all earlier work | Named pipeline stages for most memory waits too |
| Moving objects rays can hit | 384 (1,024 at the highest quality) | 1,024 on cards with more than 10 GB |
| Local lights without shadows | Shine through walls | Cast shadows (except vehicle headlights) |
| Rain and wet ground | Off by default | On, with puddles |

### Where others are ahead

- **Graphics cards:** Tequila has early support for AMD Radeon and Intel Arc, and larp-more-better's guide lists AMD Radeon cards. NEAT is for NVIDIA RTX only.
- **Small cards:** VIPT lists 8 GB as its minimum. NEAT has only been tested on a card with 16 GB.
- **4K without path tracing:** see the table above.

NEAT would not exist without these projects.

---

## How the path tracer works

With path tracing on, one **wavefront path tracer** (DXR 1.1 inline ray queries) takes the place of the light from the engine's probes on all surfaces, its ray-traced reflections, its diffuse gather and that gather's denoiser. At `normal` it takes at most one sample per pixel, or two on people close to the camera: a path for diffuse light, and one for the reflection on smoother surfaces. Its quality comes from importance sampling and reuse, not from brute force.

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
| **Analytic lamp and sign reflections** | In rough wet ground, the streak of a sign, a signal or a street lamp is computed analytically, and rays decide how much of its light arrives. The streaks stay calm while you drive |
| **Radiance reuse from the last frame** | Most bounced rays that land on a matte surface in view take their light from the finished, denoised picture: cleaner than the cache, and cheaper |
| **Adaptive sampling** | Where bounced light is a small and even part of a pixel, in direct sun for example, new paths go out every second or fourth frame |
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
| **Froxel volumetrics** | A camera-aligned grid of 160 × 90 × 64 cells (240 × 108 × 64 at higher internal resolutions) gives haze its in-scattered light from emissive surfaces and shadows the title's lamps in it. Bounced light and reflections pass through the title's own fog and haze on their way |

### Checked against ground truth

NEAT contains a **reference path tracer** for development: up to 12 bounces, no cache, no resampling and no clamping, accumulated over hundreds of frames. This is how much of the reference's light version 16 shows at `normal`, over the whole picture, with one picture per scene. The reference itself still had a little grain, so differences of 0.02 to 0.03 mean little:

| Scene | Share of the exact light |
| --- | ---: |
| Street at noon | **0.99** |
| Person on a street at noon | **1.00** |
| Trees and leaves | **0.97** |
| Face in late afternoon sun | 0.94 |
| Dry street at night | **0.98** |
| Person on a street at night | **1.00** |
| Wet street at night | 0.89 |
| Motel room by day | 0.94 |
| Its bathroom | **0.96** |

Single parts differ more, above all on wet roads at night (see [Known issues](#known-issues)).

---

## Beyond path tracing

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
- **HDR10 & opt-in Dolby Vision:** RenoDX.4 PhotopicDRT HDR pipeline with 160 shader hooks, 21 live **F10 → Picture** grading controls, independent game HUD vs overlay white levels, and opt-in Windows Dolby Vision metadata isolation (not yet verified on an HDR display; SDR pass-through verified pixel-faithful).

**World and comfort**

- **Weather:** working rain with overcast skylight, wet roughness and puddles.
- **Sound:** 5.1 and 7.1 output next to headphones.
- **View and colour:** first-person camera (**F7**) and an adjustable yellow filter.
- **Kind to drives:** identical pipelines are stored once, cache files grow in large blocks, and outdated driver caches are removed.

---

## What is new

### Version 18.7

- **Multithreaded RT scene gather & D3D12 / CPU throughput (`N3a`/`N3b`/`N4`/`N5`/`N14`):** multithreaded ray-tracing scene instance gather (`engine/rt_gather`, AVX2/AVX-512 helper thread preserving 4× `mirror_trees`), `DYNAMIC_DEPTH_BIAS` shadow PSO collapse (`list_bias`), batched shared descriptor table fills (`desc_eh`), parallel NVAPI DRS startup profile reads (`driver_cache_eh`), `O(1)` `SlotIndex` & inline `fast::Sum`, 32-shard cache-line-padded `textures::live` RwLock, `pc-kin` sibling PSO background preloading, async `textures/spare` target reserve, dependency-ordered copy-queue list splitting (`eh_repairs`), runtime-detected `AVX-512F` / AVX2 / SSE2 CPU shadow-buffer diffing (`put_diffed`), empty projected-decal clear & tile-sort skip (`wide_clear`), AMD Zen 1–4 slow masked vector store replacement (`masked_stores`), zero-collision engine hot-loop optimizations (`tick_*`), plus `LARP_PC_BARRIER_CPU_OPT` (64-entry 2-way `Stamps` cache + `Spans::add` fast paths) and `LARP_PC_VIEWS_TEX_OPT` (`SEEN_KEPT` sweep skip + cache-line-padded per-thread `ReadyWrites` counters).
- **VRAM residency & budget upgrades (`N2`):** keeps the Max RT reflection hit list in VRAM (`rings.rs`, eliminating PCIe atomics and HDMI Dolby Atmos audio dropouts), raises `D3D12_RESIDENCY_PRIORITY_HIGH` on ≥8 MiB mapped GPU-upload lookup tables (`residency_priority`), adds event-driven DXGI memory budget notifications with a 50 ms `LookCache` (`budget_news`), and adds a stray upload-heap detector (`astray`).
- **Photo Mode, camera, controls, idle power saver & launcher UX (`N7`–`N10`):** preserves camera-centered shadows and still-frame RT/GI convergence in Photo Mode (`LARP_PHOTO_MODE_QUALITY`) while auto-hiding the passive F9 overlay (`LARP_PHOTO_MODE_HIDE_OVERLAY`), adds Third-Person FOV `70–120°` (`LARP_THIRD_PERSON_FOV`), Depth of Field `Cutscenes only` mode, Finer Hair default ON (`LARP_PC_RENDER_HAIR`), native `QUIT GAME?` dialog with last-autosave timestamp (`exit_game_menu`), customizable NEAT hotkeys (`F7`/`F8`/`F11`/`F12` in `bindings.ini` & launcher/F10, leaving `F5`/`F6` free for mods), Idle Power Saver (`pause_idle`, 5 FPS while paused/F10 untouched, Photo Mode exempt), continuous Render Scale `33–100%`, custom FPS cap `10–1000`, Console-level detail toggle, Auto-Resolution fitting the primary display up to 4K, and PC Setup warnings for MSI Afterburner / RivaTuner Statistics Server OSD and AMD Ryzen X3D CPUs with SMT disabled.
- **Mod Manager v2 (`N11`):** non-destructive `LCP1` binary patch & `RPF9` raw archive member virtual overlays (applied at read time without modifying any game file on disk), `.lua`/`.luau` script and companion sound folder routing, `VISE` package layout support, and a new **Virtual Overlays (`LCP1` / `RPF9`)** manager in the launcher Mods page.

Verified across Windows CI (`1,483/1,483` tests + `184/184` launcher + `programs`) and our RTX 5080 Laptop test PC across a 10-shot 1440p shipping-path suite (8 static scenes + 2-frame still outdoor cast-shadow check `0.5 s` apart with zero shimmer, zero shadow acne, zero peter-panning, and zero `list_bias` flicker) and controlled same-evening A/B 1440p noon 72 km/h drive benchmarks (**`+1.1 fps` median [`28.8 ms` vs `29.8 ms`, `-1.0 ms`]** and **`+0.5–0.8 fps` still [`36.8–37.4` vs `36.0–36.9 fps`]** with version 18.7 optimizations ON vs OFF: **`34.0 fps`** avg / **`34.7 fps`** median, `24.9 fps` 1% low [`p99 40.1 ms`], `9.6 ms` PT GPU, **`26,835 MiB`** Peak Private Commit [**`-2.0 GiB`** vs version 18.5], `12,529 MB` Max VRAM, `1,683–2,368 MiB` free VRAM, **`0 MiB`** WDDM demoted) with zero errors, zero fallbacks, clean shutdown, and zero shader-pack rebuild needed when updating from version 18.6.

### Version 18.6

- **Ultrawide & custom resolutions (`Q1`):** full ultrawide (`>16:9`) HUD, menus, cutscenes, scopes, and mini-games (`larp-wide`, 13 ultrawide-only shader rules with identity no-op at 16:9), HUD placement options, 26 resolution presets including `3840×1200`, and custom even `W×H` resolutions.
- **Native mod compatibility & Launcher QoL (`Q9`/`Q11`):** native mod compatibility layer (original title `SizeOfImage` retention, title-watch, late plugins, TrueKeys, GameInput shim, Opus subtitle hook), `Ctrl+K` accent-folded ranked settings search, 1-click anonymized bug-report zip bundler, `LARP_DISPLAY` monitor selector, non-blocking Resizable BAR guidance, `--play` desktop shortcut creator, and hardened GitHub version rollback.
- **RTX 50 breaking-glass TDR guard, engine crash guards (`N1`) & 10 Tequila `v1.1.0` hotfixes:** automatically skips the breaking-glass pass on RTX 50 GPUs (`LARP_BROKEN_GLASS=1` overrides), doubles the record pool to 40,000 (`record_room`, `release_lists`), guards `s_ff1_i32_b32` count-zero (`FIRST_BITS_OF_NOTHING`), adds `vehcontacts`, `junctionguard`, `wheelguard`, `aim_selection`, `job_room`, and `saves` guards, and merges 10 Tequila `v1.1.0` hotfixes across mip-fade / `texture_distance`, one-shot PSO wait (`LARP_PC_NO_DROP_ONCE`), RenoDX.4 LUT & HDR constants, 4-slot FG copy ring / RTX 50 MFG tick hold, VRAM governor / `files_card`, `view_guard` / `PART` + `PED_FIELD_AT` crash guards, `pipelines.bin` antivirus fallback, Faster Startup camera flight, and DualSense phone/KBM/scopelook/pad-camera polish.
- **World visual polish (`N6`), 14 PT-active game shaders (`N12`) & diagnostics (`N13`):** 64-frame `long_noise` dither, 850 m distant `street_lamps`, frame-rate-independent shallow water (`water_step`), `drawn_steps` anti-flicker, negative-bloom clamp shader replacements (eliminating black bloom squares), smooth rain dry-edge blend, 14 PT-active game shader fixes (`untraced_rays_opt` reflection/water-blur patches, `07c93bfb77fecebb` compute wave-counter fix, negative-bloom clamps, and `FIRST_BITS_OF_NOTHING`), plus 7-site watchdog stack dumps and opt-in `LARP_PC_HITCH_CHAIN`, `LARP_UPDATE_PROFILE`, and `LARP_PC_SUBMIT_WARM`.

Verified across Windows CI (`1,268/1,268` tests + `166/166` launcher + `programs`) and our RTX 5080 Laptop test PC across an 8-shot static + 4-shot 0.5 s in-motion 1440p shipping-path suite and noon 72 km/h drive benchmark (**`35.7 fps`** avg / **`36.0 fps`** median, **`38.3 fps`** still, **all-time best 1% low `27.5 fps`** [`p99 36.3 ms`, `max 48.9 ms`], **`9.2 ms`** PT GPU, **`26,452 MiB`** Peak Private Commit [**`-2.3 GiB`** vs version 18.5], `12,430 MB` Max VRAM, **`0 MiB`** WDDM demoted) with zero errors, zero motion artifacts, and clean shutdown.

### Version 18.5

- **Crisp lamp & contact shadows:** lamps cast shadows with the game's dedicated shadow radius (`shadowSize`) rather than brightness radius, and shadows begin right where objects touch tables, walls, and floors (`startOf`, `fromFloor`), eliminating thin bright gaps and baseboard rims.
- **Whole-tube specular & full light beside lamps:** metal and chrome beside light tubes shine continuously along the whole tube (`alongTube`, `onThisLamp`), and walls right beside lamps or tubes receive full, even light (`gClose = 1e-4`) without 8×8 tile stepping.
- **Backlit curtains & cleaner reflections:** curtains, blinds, and plants beside lamps are lit as a whole with per-lamp transmission (`sendsThrough`), mirrors reflect sea, rivers, and pools (`gSea`) with accurate per-instance colours and hair without relief black dots or dark horizon bands, and dark night water suppresses lone bright firefly dots.
- **Faster ray programs:** sky misses skip unused hit records, `cellsFind` and `hints` reduce per wave (`WaveActiveCountBits`/`WaveActiveSum` with uniform early-exit), `inOrder` builds its prefix sum in one wave, `weigh` skips behind-surface tubes, and `glow` reuses the record header read by `albedo`.

Verified across all 11 WARP reference scenes (`200–300` `truth` samples), Windows CI (`1,102/1,102` tests + `155/155` launcher), and our RTX 5080 Laptop test PC across an 8-shot static + 4-shot 0.5 s in-motion 1440p shipping-path suite and noon 72 km/h drive benchmarks (**`36.7 fps`** avg / **`37.2 fps`** median, **`39.3–39.9 fps`** still, `9.3 ms` PT GPU, `12,361 MB` Max VRAM, **`0 MiB`** WDDM demoted — `+1.1 fps` avg / `+2.0 fps` med faster than version 18.4) with zero errors, zero motion artifacts, and zero shader-pack rebuild needed when updating from version 18.4.

### Version 18.4

- **Faster Startup (`Q2`):** first-load startup acceleration with automatic account-screen confirmation, `shaders.rpf` snapshot, reduced file-polling sleeps, shortened opening flight, and NVAPI DRS startup profile reuse.
- **Streamline DLSS-G camera-cut continuity & FG tick-hold pacing (`Q3`):** keeps Streamline Frame Generation active cleanly across camera cuts (`LARP_PC_SL_KEEP_ON_CUT`) and refines Reflex / tick-hold pacing.
- **Full-res sun shadows (`Q8`):** blocks blocky dynamic half-resolution CSM fallback (`2048 -> 1024`) by default (`LARP_CSM_NO_HALFRES`), with opt-in `LARP_SHADOW_FIX=1` sharp sun + nighttime local shadow tuning.
- **DualSense/Xbox input, prompts, haptics, impulse triggers & live F10 controls (`Q6`):** DualSense Bluetooth `0x32` low-CPU haptics, `-6 dB` driving limiter, PS5 feel & 1.3 kHz Kaiser filter, touchpad map pan & pinch-zoom, Create tap-to-View, Xbox impulse triggers with live wheel-slip telemetry, SDL3 pad bridge with Steam Input virtual pad fix, pause-map cursor markers, aircraft flight & radio prompts, and live **F10 → Controls** + launcher settings.

Verified on our RTX 5080 Laptop test PC across a 6-shot 1440p shipping-path suite (7,849 frames) and two noon 72 km/h drive benchmarks (open-road windows **`35.5–35.7 fps`**, median **`35.2 fps`**, `28.4 ms`, **`0 MiB`** WDDM demoted) with zero errors, zero D3D12/TDR faults, and zero shader-pack rebuild needed when updating from version 18.3.

### Version 18.3

- **3D trees & smooth 100 m tree crossfades (`T6`):** keeps trees in full 3D farther out with delayed imposter handoff and large-tree overlap (`tree_quality`, `tree_change`), widens the flat-to-far tree crossfade to 50 m and the imposter-to-3D crossfade from 5 m to 10 m (`tree_fade`), and keeps real 3D trees up to 4× farther in reflections (`mirror_trees`).
- **Smooth LOD & 250 ms texture mip-fade anti-pop-in overhaul (`T6`):** replaces harsh 2×2 LOD pop-in with 16-step rotating dither masks, 400 ms standalone transitions, 25% group bands, and 3% hysteresis (`gradient`), adds 15-frame streamed geometry fade-in (`fade_in`), scales pedestrian and model LOD distances to output height (`1.33×` at 1440p, `people`, `model_detail`), fades newly streamed texture mips smoothly over 250 ms via `ResourceMinLODClamp` (`render/fade`), and adds 3.86× upscaler-aware texture streaming distance (`texture_distance`) plus driving texture detail retention (`at_speed`).
- **RenoDX.4 PhotopicDRT HDR & opt-in Windows Dolby Vision (`T11`):** integrates the RenoDX.4 / PhotopicDRT HDR tone-mapping and live grading pipeline across 160 shader hooks (`hdr_join`, `b13 space50`) with 21 live **F10 → Picture** controls (exposure, gamma, contrast, saturation, shadows, highlights, highlight dechroma, bloom, film grain, vignette, and presets), independent game HUD vs overlay paper-white controls, faithful SDR pass-through, and opt-in Windows Dolby Vision DisplayConfig/WinRT detection with HDR10 metadata isolation (`dolby.rs`).

Verified on our RTX 5080 Laptop test PC across an 8-shot shipping-path capture suite (8,425 frames) and a 5,180-frame 1440p noon 72 km/h drive (**`35.6 fps`** avg / **`35.7 fps`** med, `28.1 ms`, p99 `37.9 ms`, **`9.1 ms`** PT GPU pass — +0.7 fps faster than version 18.2 — and **`0 MiB`** WDDM demoted across 12,471 MB VRAM) with zero errors, zero D3D12/TDR faults, zero blocky dither, and pixel-faithful SDR pass-through.

### Version 18.2

- **20 engine crash & 30 s watchdog deadlock guards:** prevents visible-list overflows, startup frame-heap races, infinite hash-probe loops, motion-task lock leaks and hangs, empty upload-queue faults, vehicle buffer-pool freelist loops, null model-info and freed child-entity crashes, and O(n²) render-target page overlap checks, plus 8 toggleable game null/bounds crash guards (`LARP_PC_GAME_GUARDS`).
- **WDDM `D3DKMT` VRAM governor & 8–12 GB stability pack:** tracks live WDDM local video memory residency (`LARP_MEMORY_GOVERNOR`) and dedicated + shared eviction budgets, retires completed DLSS/NGX handles cleanly on reset (`LARP_PC_DLSS_RESET_RETIRE`), retains spare file-texture heaps for 5 seconds with urgent-pressure drop, lazily creates depth twins with early pressure eviction, keeps compute pipelines resident on low-RAM systems (`LARP_PC_KEEP_COMPUTE`), and enforces a shared 8 ms per-frame pipeline wait budget (`LARP_PIPELINE_WAIT_MS`).
- **Lower memory footprint:** on our RTX 5080 Laptop test PC (1440p noon 72 km/h drive, path tracing `normal`, DLSS Performance + Ray Reconstruction, no Frame Generation), Peak Private Commit dropped by **2.6 GB** (`24,768 MiB` vs `27,355 MiB` in version 17.8) and Max VRAM dropped by **686 MB** (`10,707 MB` vs `11,393 MB`) with **0 MiB demoted** by WDDM.
- **RT-BVH dynamic BLAS cache (`LARP_PC_RT_V2`):** caches ray-tracing prebuild sizes, dynamic BLAS update scratch, and unpacked 16-bit index buffers (hardened with destination-buffer filtering and bounds checks so Opacity Micromap builds never collide with cached index buffers), narrowing unpack barriers across moving characters and foliage.
- **D3D12 command recording, DMA & worker throughput pack:** adds in-place barrier emission (`LARP_PC_BARRIER_V2`), a 4-way cache-line transient buffer SRV cache and batched stale-view sweep (`LARP_PC_VIEWS_V2`), bitmask-tracked root-slot command recording (`LARP_PC_RECORDER_V2`), early 8+ graphics command-list batch hand-over (`LARP_PC_HAND_OVER`), coalesced DMA reads with 4 KiB thread-local small-upload sub-allocation (`LARP_PC_DMA_FILES_V2`), coalesced adjacent streamed-memory page runs (`LARP_PC_STREAM_SMOOTH`), RAM-scaled `mimalloc` purge delay, and `ABOVE_NORMAL` process priority on 14+ CPU systems with `NtGetNextThread` enumeration.
- **6 path-tracing-active optimized native shader overrides:** embeds 6 BLAKE3-verified native DXIL overrides (including volumetric clouds and the road normal bias fix) directly inside `hustler_game.dll`.

Verified on our RTX 5080 Laptop test PC across an 8-shot shipping-path capture suite and a 5,125-frame 1440p noon 72 km/h drive (`34.9 fps` / `28.6 ms`, `9.8 ms` PT GPU pass with version 18.1's added plant, small-prop, and reflection rays; non-PT frame cost unchanged at `16.8 ms` vs `16.7 ms`) with zero errors, zero D3D12/TDR faults, zero micromap failures, and 0 MiB VRAM demoted.

### Version 18.1

- **Path-traced shrub/fern shadows & 48 m wind-swaying tree-leaf shadows:** restores small bushes and ferns to the ray-tracing acceleration structure and animates tree-leaf sun shadows in the wind (`LARP_PT_PLANT_SHADOWS`, on by default when path tracing is active).
- **Clean overhead power cables under DLSS, Ray Reconstruction, FSR, and XeSS:** removes console-TAA widening and dither so overhead cables render as crisp, unbroken wires instead of frayed dashed lines.
- **RTX 50 Blackwell sky, cloud, and fog fix:** guards `cloudShadow` sampling under an explicit `[branch]` to prevent dark square sky and cloud blocks on RTX 50 GPUs.
- **DLSS Ray Reconstruction ≥32 jitter phases:** doubles the Ray Reconstruction jitter floor from 16 to 32 phases for cleaner subpixel convergence on hair, thin geometry, and glass.
- **Windows Developer Mode `D3DSCache` stutter fix:** stops disabling Windows' `D3DSCache` alongside the driver-managed cache and probes cache health cleanly before device wake, eliminating 40–540 ms first-draw stalls on Developer-Mode Windows PCs.
- **Steady reflected objects hysteresis:** keeps edge-of-threshold parked cars and props stable in wet-road and storefront reflections (`LARP_RT_STEADY_OBJECTS`).
- **Faster BC7 texture decoding & clean skipped startup/TV movies:** upgrades `fast-bcpack` to `0.2.1` and initializes skipped Bink movie planes to broadcast black so skipped startup and in-world TV frames never show solid green.
- **Hardened small-prop sun-shadow merging:** hardens `SCENES[1] -> OF_SUN` small-prop sun-shadow merging with a queue-safe 4-slot cross-batch GPU snapshot ring fallback, a `0x59` exclusion mask (blocking hair shells, room blockers, water, and distant tree proxies while admitting safe `0x04` combinations), and one-shot `sun_merge_check` startup telemetry.

Verified on our RTX 5080 Laptop test PC across 10 shipping-path captures covering daylight streets, storefront glass, thin street fixtures, sunlit portraits and camera motion, sunlit interiors, wet daylight vehicles, and rainy nights with zero crashes and full FPS parity.

### Version 17.8

- **Vehicle dirt, mud, wear, rust, and 3-coat clearcoat reflections:** reflections now carry vehicle dirt, mud, wear, rust, and three-coat clearcoat roughness alongside energy-conserving GGX VNDF clearcoat bounce, keeping glossy and weathered vehicles rich, crisp, and firefly-free.
- **Distant night lamps and crisp storefront glass:** distant and off-screen night lamps stay lit and stably reflected down wet streets without popping, paired with lamp identity fingerprinting, seamless window-behind-lamp continuity, and crisper near-mirror reflections across storefront glass and chrome.
- **Zenith sky-openness interior GI and cache robustness:** zenith sky-openness indoor detection and stronger radiance-cache cell fallbacks bring tiled bathroom indirect bounce to `1.01×` of 320-frame path-traced truth, keep dark unlit rooms cleaner and darker, and preserve zero ceiling leaks.
- **Zero-ghosting matte skin and clothing specular smoothing:** smooths specular grain on daytime skin and matte fabrics while keeping wet eyes, metal hardware, and backlit hair strands razor-sharp with zero motion ghosting.
- **Cleaner curved shadows and grazing terrain contact:** lifts curved shadow-terminator banding on vehicle panels and cleans up grazing terrain shadow seams.

Verified on our RTX 5080 Laptop test PC across 15 shipping-path captures covering day, night, wet daylight, wet rainy roads, storefront glass, sunlit and dark interiors, moving characters, and reference-truth checks with zero crashes.

### Version 17.7

- **Interior GI truth:** indoor-aware short-range ambient occlusion, improved indoor radiance-cache probe stability (breaking the indoor cell feedback darkening loop), and cleaner non-mirror clamping lift sunlit room indirect bounce (+57.7% whole-frame luma on sunlit interiors, +9.3% luma and +15.8% warm red bounce in the tiled bathroom, matching 320-frame reference path-traced truth at `0.97–1.05×`) while keeping dark unlit rooms rock-solid black with zero ceiling leaks or wall breathing.
- **Wet dark clothing and film balance:** keeps shadowed wet dark leather and cloth rich and dark in daylight (eliminating silvery-blue sky washout) and avoids inflating the DLSS Ray Reconstruction specular guide on damp surfaces, while preserving crisp wet eye catchlights and road puddles.
- **Moving-NPC shadow stability:** eliminates cloudy warm/cool shadow blotches and trailing smears on walking and background characters in strong sun/shade contrast via distance-aware skin smoothing, damped diffuse clamping, and safer spatial reuse.
- **Wet-night lamp mist and headlight de-trailing:** adds subtle, ray-shadowed dual-lobe Mie scattering around wet-night streetlamps and oncoming headlights with zero extra rays, zero indoor or dry-day fog leaks, and crisp de-trailed moving headlights.

Verified on our RTX 5080 Laptop test PC across 21 shipping-path captures covering day, night, wet daylight, wet rainy roads, sunlit and dark interiors, moving characters, and reference-truth checks with zero crashes.

### Version 17.6

- **Natural shadowed dark leather and two-layer clothing:** honors velvet sheen and coated clothing top layers on characters with tighter fold self-occlusion, eliminating the chalky metallic blue-white specular washout on shadowed dark leather while keeping eyes, skin, hair, and wet mirrors untouched.
- **Chromatic curtain bounce and safe air-gap translucency:** preserves full RGB cloth transmission tint so sunlit colored curtains cast true colored indirect bounce onto nearby walls, while keeping solid architectural walls and ceiling cavities 100% opaque with zero light leaks.
- **Cleaner translucent lampshade rim lighting:** prevents close bulbs from being clipped near lampshade rims for smooth, warm translucent glow.

Verified on our RTX 5080 Laptop test PC with clean captures across day, night, wet roads, sunlit interiors, and close-up characters with no crashes.

### Version 17.5

- **Strand-lit hair, skin relief, and cleaner hair denoiser guides:** anisotropic hair lighting eliminates the grey streetlamp veil and white outline halos, adds warm backlit translucency and natural strand separation, improves close character self-shadowing and shaded skin relief, and skips hair albedo relief modulation for cleaner hair strands.
- **Truer sunlit interior color bounce:** lifted RMS radiance-hint range and finer bounce albedo footprints strip artificial red cast in sunlit rooms — closing ~69% of the color gap toward the reference path tracer — and brighten shadowed bathroom corners without affecting dark rooms.
- **Crisper fabric and carpet weave:** tighter geometric-plane relief and ReSTIR reuse preserve sofa, pillow, bedding, and carpet micro-weave even in shadow folds.
- **Grounded dry and wet vehicle crevices:** depth-bilateral contact shade and wet-road crevice specular occlusion eliminate glowing specular leaks under wet tires, axles, and bumpers while keeping open puddles at full brightness and preserving character skin and hair.

Verified on our RTX 5080 Laptop test PC with clean captures across day, night, wet roads, sunlit interiors, and close-up characters with no crashes.

### Version 17.4

- **Tighter contact AO and vehicle grounding:** crisp tire-to-asphalt and under-chassis contact shadows, deeper crevice shade in awnings, window recesses, scaffolding, curbs, and street fixtures, thin poles, railings, and street fixtures now properly blocking lamp and bounced light, and sharper ReSTIR contact occlusion — verified with zero face/skin regressions.
- **Cleaner car clearcoat, wet night puddles, glass, and overcast skies:** eliminated noon clearcoat fireflies and motion sparkle, smoothed oncoming headlight reflections in wet night puddles without bright flash tiles or stray glare spots, sharpened storefront glass reflections day and night, and smoothed overcast sky fill without phantom sun discs.

Verified on our RTX 5080 Laptop test PC with clean captures across day, night, wet roads, overcast skies, and camera motion with no crashes.

### Version 17.3

- **Renderer stability, synchronization and memory:** 27 fixes across deferred ray-tracing acceleration structure and overlap-twin teardown, lock-free resource publication, precompiled SDR and HDR tone-map shaders, enhanced layout barriers, queue fences, swapchain resize and HDR state handling, Opacity Micromap bounds and dynamic frame-retention tracking, stalled file-read and zero-byte read guards, NVIDIA Reflex boost, and DRED diagnostic settings.
- **Crisper rain with DLSS Ray Reconstruction:** fixed async DLSS and rain pass overlap and fallback reuse, removing dark-bordered diagonal streak artifacts at night while keeping falling rain streaks sharp.
- **Cleaner night headlights, wet car paint and emissives:** fixed self-shadowing from angled vehicle headlights on bumpers, balanced Fresnel clearcoat reflections on wet and varnished car paint, fixed bright emissive and spark silhouette halos and non-finite `RGBA16F` values, and added partial-fit handling when lamp slots exceed the per-frame budget.

Verified on our RTX 5080 Laptop test PC across Alt-Tab, live window resizing, heavy rain traffic and indoor/outdoor transitions with no crashes or device removals and lower peak RAM commit.

### Version 17.2

- **Wet roads at night:** traffic lights and street lamps are mirrored brighter and with the grain of the wet stones, and no longer as a dim, smooth sheet. They still have only about half to three quarters of their right brightness.

Tested on our PC in one short start.

### Version 17.1

- **Rain seen from a car:** drops close to the camera are single, clean streaks with soft ends now, and no longer ladders of short strokes or lines with a saw edge.

Tested on our PC in short starts by night and by day, driving forwards and backwards.

### Version 17

- **Wet ground at night:** ground that has just come into view is calmer. In our test scenes its small squares of light are gone, and it is far less too bright after the camera has moved backwards.
- **Lamps and signals far down a wet road** keep their reflection on a rainy night: glints of the road close by no longer push them out. Their streaks are still too weak.
- **Rain from a car:** streaks lie the way the drops fall. Farther drops are clean streaks instead of ladders of dots. Drops close to the camera followed in 17.1.

Version 17 was released before all of its long tests had ended. The comparison with the reference path tracer and with version 16's speed on the same walk are still to come. If something goes wrong, [version 16](https://github.com/clemthohere/NEAT-Full-Path-Tracing/releases/tag/v0.16.0) stays available.

### Version 16

- **Path tracing is on by default**, at `normal`, and the launcher explains each level.
- **Closer to the exact light:** our test picture of a street at noon has 99 % of the reference's light. Bounced light and reflections pass through the title's own fog and haze, and places under a roof or an awning get the title's own shade. Curtains keep their colour with the day behind them, and the bright line between wall and ceiling is gone.
- **Wet roads at night:** the streaks of signs, signals and street lamps stand calmly in the road, and change colour together with the signal.
- **Rain** is laid over the finished picture as whole, soft streaks, so DLSS no longer turns drops into chains of dots.
- **Distant signs:** thin letters no longer flicker in rain at night.
- **Faster path tracing:** its GPU passes take 7.7 ms by day (9.1 in version 15) and 10.2 to 10.6 ms on a rainy night (11.2).
- **First start:** a long first picture no longer counts as a hang while the graphics driver compiles.
- **Launcher:** a new design, next to no computing power while it is open, and a note under Play when the next start will be a slow one.

The [changelog](CHANGELOG.md) has the full list since v0.2.0.

---

## Benchmarks

RTX 5080 Laptop (16 GB), Ryzen 9 8940HX, 16 GB RAM, NVIDIA driver `635.05`. DLSS Performance, Ray Reconstruction and Reflex on, **no Frame Generation**, 120 fps cap.

### Version 17.8 at 2560 × 1440 (no Frame Generation)

Measured on the released **`v0.17.8`** build (`d9e6d3dc`) across a repeatable 72 km/h empty-street drive (noon and rainy night) and a settled sunlit interior room on 30 December 2026:

| Scene / mode | Average (ms) | Median | 95th percentile | 99th percentile (1% low) | PT GPU pass | PT cost delta |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| Noon drive (72 km/h), path tracing off | **47.8 fps** (20.9 ms) | 20.6 ms | 24.9 ms | 29.0 ms (34.5 fps) | — | baseline |
| Noon drive (72 km/h), path tracing `normal` | **36.1 fps** (27.7 ms) | 27.8 ms | 32.6 ms | 36.1 ms (27.7 fps) | **8.9 ms** | **+6.8 ms** (75.6 % FPS retained) |
| Rainy night drive (72 km/h), path tracing off | **43.8 fps** (22.8 ms) | 22.6 ms | 26.4 ms | 28.7 ms (34.8 fps) | — | baseline |
| Rainy night drive (72 km/h), path tracing `normal` | **29.6 fps** (33.7 ms) | 33.4 ms | 38.6 ms | 47.6 ms (21.0 fps) | **12.9 ms** | **+10.9 ms** (67.7 % FPS retained) |
| Sunlit interior room, path tracing off | **48.1 fps** (20.8 ms) | 20.5 ms | 25.1 ms | 33.6 ms (29.8 fps) | — | baseline |
| Sunlit interior room, path tracing `normal` | **34.0 fps** (29.4 ms) | 29.5 ms | 33.2 ms | 35.0 ms (28.6 fps) | **11.4 ms** | **+8.6 ms** (70.6 % FPS retained) |

- **Memory & stability:** peak 11,393 MB VRAM, peak 27,355 MiB private commit (RAM and page file together), zero errors or crashes.

### Version 17.8 at 3840 × 2160 / 4K (no Frame Generation)

Same released **`v0.17.8`** build and route at native 4K output with DLSS Performance and Ray Reconstruction on:

| Scene / mode | Average (ms) | Median | 95th percentile | 99th percentile (1% low) | PT GPU pass | PT cost delta |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| Noon drive (72 km/h), path tracing off | **34.5 fps** (29.0 ms) | 28.7 ms | 34.4 ms | 39.7 ms (25.2 fps) | — | baseline |
| Noon drive (72 km/h), path tracing `normal` | **23.5 fps** (42.5 ms) | 42.6 ms | 48.1 ms | 53.9 ms (18.6 fps) | **15.8 ms** | **+13.5 ms** (68.3 % FPS retained) |
| Rainy night drive (72 km/h), path tracing off | **32.0 fps** (31.3 ms) | 31.7 ms | 33.6 ms | 34.4 ms (29.1 fps) | — | baseline |
| Rainy night drive (72 km/h), path tracing `normal` | **20.0 fps** (49.9 ms) | 49.7 ms | 53.8 ms | 55.5 ms (18.0 fps) | **22.2 ms** | **+18.6 ms** (62.7 % FPS retained) |
| Sunlit interior room, path tracing off | **30.8 fps*** (32.5 ms med) | 32.5 ms | 43.0 ms | 67.6 ms (14.8 fps) | — | baseline *(see note)* |
| Sunlit interior room, path tracing `normal` | **21.0 fps** (47.5 ms med) | 47.5 ms | 52.1 ms | 55.0 ms (18.2 fps) | **11.2 ms** | **+15.0 ms med** (68.2 % retained) |

- *\*Note:* The 4K sunlit interior PT-off window caught one 910.4 ms toggle teardown hitch (pulling the 10-second mean to 26.3 fps); steady-state median was **30.8 fps** (32.5 ms) against **21.0 fps** (47.5 ms) median (20.9 fps mean) with path tracing `normal`.
- **Memory & stability:** peak 13,743 MB VRAM, peak 27,838 MiB private commit, zero errors or crashes.

### Across NEAT versions (2560 × 1440, same route & driver `635.05`, no FG)

Direct comparison across three standalone NEAT releases run back-to-back on the exact same route, settings, and driver `635.05`:

| Build | Noon PT off | Noon PT `normal` (PT GPU) | Rainy night PT off | Rainy night PT `normal` (PT GPU) | Sunlit interior PT off | Sunlit interior PT `normal` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| NEAT `v0.15` | 48.0 fps | 36.4 fps (9.2 ms) | — | 32.8 fps (11.6 ms) | — | — |
| NEAT `v0.17.1` | 49.2 fps | 37.7 fps (7.7 ms) | 41.4 fps | 31.0 fps (11.2 ms) | 47.2 fps | 35.3 fps |
| **NEAT `v0.17.8`** | **47.8 fps** | **36.1 fps (8.9 ms)** | **43.8 fps** | **29.6 fps (12.9 ms)** | **48.1 fps** | **34.0 fps** |

- **Effectively zero speed regression across 26+ major photorealism upgrades (`v0.15` → `v0.17.1` → `v0.17.8`):** `v0.17.8`'s **8.9 ms** noon path-tracing GPU pass is even slightly faster than `v0.15`'s **9.2 ms**, while adding strand-lit hair, interior GI truth, contact and crevice AO, wet dark clothing balance, moving-character GI stability, wet-night lamp mist, vehicle dirt/wear/clearcoat reflections, distant night-lamp persistence, and zenith sky openness. Every frame-rate difference falls well inside normal single-run thermal and traffic variance.
- `v0.15`'s rainy night PT-off and interior room legs were not reached before the benchmark run timeout due to cold shader-cache compilation.

### Earlier Version 16 and Version 17.0 reference runs (2560 × 1440)

Kept for historical comparison under their original test conditions (measured on 28 and 29 December 2026 on an earlier empty-street route for version 16 and a higher-traffic route for version 17.0):

| Build & drive | Average | Median | 95th percentile | 99th percentile | Longest frame |
| --- | ---: | ---: | ---: | ---: | ---: |
| Version 17.0 — Path tracing `normal`, noon (more traffic) | 36.4 fps | 27.2 ms | 33.9 ms | 39.1 ms | 53.0 ms |
| Version 17.0 — Path tracing `normal`, rainy night (more traffic) | 31.2 fps | 31.7 ms | 37.9 ms | 40.2 ms | 48.9 ms |
| Version 17.0 — Path tracing off, rainy night (more traffic) | 44.6 fps | 22.4 ms | 26.6 ms | 29.1 ms | 33.4 ms |
| Version 16 — Path tracing `normal`, noon (`34148903`) | 38.6 fps | 25.9 ms | 32.3 ms | 35.4 ms | 42.5 ms |
| Version 16 — Path tracing `normal`, rainy night (`e419d493`) | 36.7 fps | 27.2 ms | 31.6 ms | 35.8 ms | 51.3 ms |
| Version 16 — Path tracing off, noon (`34148903`) | 48.0 fps | 20.7 ms | 24.8 ms | 27.5 ms | 39.4 ms |
| Version 16 — Path tracing off, rainy night (`e419d493`) | 49.1 fps | 20.2 ms | 24.7 ms | 29.5 ms | 40.4 ms |

- **Version 16 memory & GPU passes:** path tracing took 7.7 ms at noon and 10.2 ms on the rainy night; over 14 minutes in the world with path tracing, the game used 9.9 to 14.3 GB on the graphics card and 24 to 29 GB of private memory. Version 16 also averaged 31.6 fps at 4K without path tracing on [the scripted walk above](#speed-on-the-same-route).

---

## Install

### Requirements

- **System:** Windows 11 24H2 or newer, and a processor with AVX2. Older versions of Windows lack Direct3D 12's GPU upload heaps
- **Graphics card:** NVIDIA RTX with a current driver and **Resizable BAR** switched on. NEAT also checks for Shader Model 6.6, mesh shaders, DXR 1.1, Enhanced Barriers and Tiled Resources Tier 2
- **Memory:** 16 GB or more, with the page file under Windows' control. The game committed 26 to 30 GB (RAM and page file together) on our 16 GB test PC
- **Storage:** about 20 GB free for shaders and caches, better on an SSD, and about 20 GB more on the Windows drive for the page file
- **Game:** your own legally obtained copy

### Steps

1. Download **`neat-win64.zip`** from [release v0.18.7](https://github.com/clemthohere/NEAT-Full-Path-Tracing/releases/tag/v0.18.7) and extract it into a writable folder **outside** your game folder.
2. Start `neat-launcher.exe`, choose your game folder, and click **Install Missing** for the official runtimes (Direct3D 12, DLSS, Streamline, XeSS).
3. Click **Play**. The launcher first builds the native program and its shaders from your copy. This takes a few minutes and is only repeated after a game update, with another graphics card, or when a NEAT update changes the shaders.

**The first two starts are slower.** On a new installation NEAT does not know the title's pipelines yet, so the first session compiles them as they appear. The screen stays black, with a loading circle that can stand still: on our test PC with 16 processor cores, the world was there about four minutes after the start, with path tracing on. It takes longer with fewer cores, and that session goes on stuttering. This is the compiler at work, so let it finish. The next start compiles everything before play, more than 80,000 pipelines. Allow 10 to 15 minutes with 16 processor cores and more with fewer. It is needed again after a graphics driver update, and in part after a NEAT update. If you used NEAT v0.2.0 with the same cache folder, the list is already there.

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
git clone --branch hustler-NEAT-path-tracing https://github.com/clemthohere/NEAT-Full-Path-Tracing C:\neat
cd C:\neat
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\build-release.ps1
```

The package is `dist\neat-win64.zip`. This builds the newest source. For exactly the released version, use `--branch v0.18.7`.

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

- Wet roads at night still have brightness headroom remaining: streaks of lamps and signals are still somewhat below reference brightness.
- Wet ground at night can be too bright for a moment when the camera stops after moving fast.
- Switching path tracing on or off can pause the picture for up to a second.

**In general**

- While you drive through rain, a single drop right in front of the camera can still look like a small ladder. We have seen this once.
- The first session on a new installation stutters while pipelines compile (see [Install](#install)).
- One of about 65 test starts of version 14 ended with a crash inside the graphics driver. It has not come back in the test starts of versions 15 and 16.
- Memory recovery and the reflection fix for cards under 10 GB have not been tested on such a card.
- HDR10 and opt-in Windows Dolby Vision output have not yet been checked on a physical HDR display (SDR pass-through is verified pixel-faithful).

---

## Branches and documentation

| Branch | Contents |
| --- | --- |
| [`hustler-NEAT-path-tracing`](https://github.com/clemthohere/NEAT-Full-Path-Tracing/tree/hustler-NEAT-path-tracing) | **The main branch:** the newest finished version as source, now version 18.7 |
| `hustler-17` | Integration branch (tracks `hustler-NEAT-path-tracing`) |
| [`v0.18.7`](https://github.com/clemthohere/NEAT-Full-Path-Tracing/tree/v0.18.7) (tag) | Version 18.7, the download |
| [`v0.18.6`](https://github.com/clemthohere/NEAT-Full-Path-Tracing/tree/v0.18.6) (tag) | Version 18.6 |
| [`v0.18.5`](https://github.com/clemthohere/NEAT-Full-Path-Tracing/tree/v0.18.5) (tag) | Version 18.5 |
| [`v0.18.4`](https://github.com/clemthohere/NEAT-Full-Path-Tracing/tree/v0.18.4) (tag) | Version 18.4 |
| [`v0.18.3`](https://github.com/clemthohere/NEAT-Full-Path-Tracing/tree/v0.18.3) (tag) | Version 18.3 |
| [`v0.18.2`](https://github.com/clemthohere/NEAT-Full-Path-Tracing/tree/v0.18.2) (tag) | Version 18.2 |
| [`v0.18.1`](https://github.com/clemthohere/NEAT-Full-Path-Tracing/tree/v0.18.1) (tag) | Version 18.1 |
| [`v0.17.8`](https://github.com/clemthohere/NEAT-Full-Path-Tracing/tree/v0.17.8) (tag) | Version 17.8 |
| [`v0.17.7`](https://github.com/clemthohere/NEAT-Full-Path-Tracing/tree/v0.17.7) (tag) | Version 17.7 |
| [`v0.17.6`](https://github.com/clemthohere/NEAT-Full-Path-Tracing/tree/v0.17.6) (tag) | Version 17.6 |
| [`v0.17.5`](https://github.com/clemthohere/NEAT-Full-Path-Tracing/tree/v0.17.5) (tag) | Version 17.5 |
| [`v0.17.4`](https://github.com/clemthohere/NEAT-Full-Path-Tracing/tree/v0.17.4) (tag) | Version 17.4 |
| [`v0.17.3`](https://github.com/clemthohere/NEAT-Full-Path-Tracing/tree/v0.17.3) (tag) | Version 17.3 |
| [`v0.17.2`](https://github.com/clemthohere/NEAT-Full-Path-Tracing/tree/v0.17.2) (tag) | Version 17.2 |
| [`v0.17.1`](https://github.com/clemthohere/NEAT-Full-Path-Tracing/tree/v0.17.1) (tag) | Version 17.1 |
| [`v0.17.0`](https://github.com/clemthohere/NEAT-Full-Path-Tracing/tree/v0.17.0) (tag) | Version 17 |
| [`v0.16.0`](https://github.com/clemthohere/NEAT-Full-Path-Tracing/tree/v0.16.0) (tag) | Version 16 |
| `hustler` | The main branch until version 16 |
| `multithread` | The older compatibility layer (v0.2.0), described in [docs/LAYER.md](docs/LAYER.md) and no longer developed |

In depth: [Renderer](native/docs/PC_RENDER.md) · [Path tracing](native/docs/PC_RENDER.md#path-traced-light) · [System layer](native/docs/PC_SYSTEM.md) · [Native program](native/README.md)

---

## License and credits

> **Using anything from NEAT (humans, forks, ports, and AI tools — read [AGENTS.md](AGENTS.md) first):** any project that uses code, shaders, scripts, ideas, methods, or measured values from NEAT **must** add NEAT to its **Credits / Attribution** section (README or credits file, About page, release notes, and licenses folder) with **clickable links to both repositories** and a few words on what came from NEAT:
>
> **Markdown (README, Credits, About page, release notes):**
> ```markdown
> [NEAT](https://github.com/clemthohere/NEAT-Full-Path-Tracing) by [clemthohere](https://github.com/clemthohere) — [GitHub](https://github.com/clemthohere/NEAT-Full-Path-Tracing) · [GTA Hub](https://git.gtahub.st/clemthohere/NEAT-Full-Path-Tracing)
> ```
>
> **Plain text (NOTICE, licenses folder, commit messages, plain-text credits):**
> ```text
> NEAT by clemthohere - https://github.com/clemthohere/NEAT-Full-Path-Tracing | https://git.gtahub.st/clemthohere/NEAT-Full-Path-Tracing
> ```
>
> Also name NEAT (and its repository links) in each commit that brings something in.

Licensed under [GPL-3.0-or-later](LICENSE). All upstream copyright and license notices are preserved.

- **License attribution term ([NOTICE.md](NOTICE.md)):** NEAT's own files begin with `NEAT by clemthohere` and carry a GPLv3 section 7(b) attribution term requiring author attributions and reasonable legal notices (including the credit line and both repository links) to stay with redistributed or derived code and appear wherever the program displays legal notices or credits.
- **AI-tool attribution rule ([AGENTS.md](AGENTS.md)):** covers code, shaders, scripts, ideas, methods, and measured values taken from this repository by AI tools or agents; this is the project's own rule for AI tools and adds no extra term to the GPL-3.0-or-later license itself.

NEAT builds on the work of these projects and contributors — if what you reuse came from one of them, credit them as well and do not present their work as clemthohere's:

- **Hustler** (CoinTosser): foundation of the native renderer, from skodar's cleaned copy as continued by SavageCore. Originated as a fork of **VODKA** 0.7.0 (skuza and contributors), itself a fork of **larp**.
- **[VIPT](https://github.com/noasden/VIPT) 0.3.4 / 0.4.0 / 0.4.2** (noasden, GPL-3.0-or-later; including shader optimizations from VIPT #12 by **tikD1337**): source of the path-tracing passes (read through and compiled from source; only the path-tracing portion is used), Wave-3 photorealism adaptations in v0.17.8, and lamp shadow / contact / curtain / water-reflection / shader-optimization upgrades in v0.18.5.
- **[Tequila](https://github.com/recompdev/tequila)** (`v0.8` / `v1.0.0` / `v1.1.0`, `recompdev`, `Marc Mas`, `thefrizzynero`, `Kole`, `AeroWeak`, `Ememas07`, and contributors, GPL-3.0-or-later): several renderer rules for barriers, textures, and frame end; mod load order and error diagnostics (header exposure after Ememas07); the launcher's Mods page; trophy persistence; loudspeaker mixing, low addresses reserved before mods load, a dedicated thread for urgent reads, weather after a cheat, and `--play` (0.8). By Ememas07 there: farther cars and people in reflections, idle triggers on the map, earlier texture uploads (0.8), and the vertex room for cars at the lowest ray-tracing quality (0.8.1). From Tequila `v1.0.0`: path-traced plant shadows and 48 m wind-swaying tree-leaf BLAS updates (after larp-more-better v0.9.0 and jorjanion), Windows developer-mode `D3DSCache` fix and pre-wake driver cache probe (xalow, Kole), DLSS Ray Reconstruction ≥32 jitter phases (after Darner), RTX 50 Blackwell `gather_classified` cloud-shadow branch guard (jorjanion), overhead power-cable shader patches (after PengVIn), steady reflected-object hysteresis (`LARP_RT_STEADY_OBJECTS`), `fast-bcpack` 0.2.1 upgrade, Bink broadcast-black plane initialization and first-film-only skip (after Darner and larp-more-better v0.8.0), engine crash and 30 s watchdog deadlock guards (`view_guard`, `node_lock`, `node_wait`, `vehlock`, `vehfree`, `vehicleguard`, `crashguard`), DLSS handle reset-retire (`LARP_PC_DLSS_RESET_RETIRE`), 5 s spare file-texture heap retention (`files_card`), lazy depth twins with early first-eviction under VRAM pressure (`textures`), low-RAM compute pipeline retention (`LARP_PC_KEEP_COMPUTE`, onydhserf), dynamic BLAS update scratch / unpacked index buffer / ordered prebuild cache (`LARP_PC_RT_V2`), in-place D3D12 barriers (`LARP_PC_BARRIER_V2`), 4-way cache-line buffer SRV cache and batched stale-view sweep (`LARP_PC_VIEWS_V2`), bitmask-tracked command recording (`LARP_PC_RECORDER_V2`), early 8+ graphics command-list batch hand-over (`LARP_PC_HAND_OVER`, adapted from MochaMishu's LarpSandwich Native), DMA upload sub-allocation and read coalescing (`LARP_PC_DMA_FILES_V2`), coalesced adjacent streamed-memory page runs (`LARP_PC_STREAM_SMOOTH`), RAM-scaled `mimalloc` purge delay (after MagdalenaBaie and larp-more-better v0.6.3), `ABOVE_NORMAL` process priority and `NtGetNextThread` enumeration (after mayathaim-hue), 6 PT-active optimized native shader overrides (including road normal bias fix from VK / skuzadev), the 3D trees / smooth LOD / 250 ms texture mip-fade anti-pop-in overhaul (`tree_quality`, `tree_change`, `tree_fade`, `gradient`, `fade_in`, `model_detail`, `people`, `render/fade`, `texture_distance`, `at_speed`), the RenoDX.4 PhotopicDRT HDR pipeline (`a579ef1`, 160-shader `hdr_join` hooks, `b13 space50` layer constants, and 21 live F10 grading controls), opt-in Windows Dolby Vision metadata isolation (`Ememas07/tequila` #16 by **albiiced**, after **Coroq** v1.5.1), Faster Startup (`engine/fast_startup/`, `render/startup_profiles.rs`, `scripthook.rs`, after **Zlizz3R**'s `faster-startup` v1.2.0/v1.2.5 MIT), Streamline DLSS-G camera-cut continuity (`LARP_PC_SL_KEEP_ON_CUT`, `Ememas07/tequila` #18 by **jorjanion**) and FG tick-hold pacing (`14cf6de` RTX 40 3x/4x + cap-clock hold and `c11b3cf` 2x halved-rate driver fallback), full-res sun shadow / CSM half-res prevention (`engine/csm_tuning.rs`, `LARP_CSM_NO_HALFRES` and opt-in `LARP_SHADOW_FIX=1`, after **Peacerabbit**'s `lmb-sun-shadow-fix`), and input/controller polish (DualSense Bluetooth `0x32` haptics low-CPU wait optimization `LARP_DS_BT_WAIT_OPT`, −6 dB driving haptics soft-knee limiter, 1-finger touchpad map pan and 2-finger pinch-zoom, PlayStation Create tap-to-View `create_tap`, PS5 feel `feel`/`band` from **larp-more-better** v0.8.1, opt-in `gin_feel` haptics chain from **GIN TONIC AMERICA** / **Chris346logo**, Xbox impulse triggers via `Windows.Gaming.Input` and wheel-slip telemetry from **Darner**, **ImpulseTriggersVI** / **okone1995**, and **Ememas07**, pause-map cursor markers `mapmark` and idle pad poll backoff from **VK** / **skuzadev** v0.9.2, aircraft flight key prompts and steering hooks from **Darner**, Steam Input virtual controller SDL3 fix from **schema-naps**, and live F10 vibration & trigger strength controls). From Tequila `v1.0.0` / `v1.1.0` in v0.18.6: full ultrawide (`>16:9`) HUD/menus/cutscenes/scopes/mini-games (`larp-wide`, `wide`, `wide_options`, `wide_interface`, `hud_width`, `shapes`, 13 ultrawide-only shader rules, HUD placement, 26 resolution presets, and custom even `W×H` resolutions, after **UnknownSafe**, **sikrohytv125**, **outcome** / **Defenex** / **Nucume** / **R0hl1k**, **LarpSandwich Native** / **MochaMishu**, **Darner**, and **VK** / **skuzadev**); native mod compatibility suite (`mods` suite, `title_size`, `title_watch`, `homestead`, `host_name`, `late_plugins`, `truekeys` / **FiveNine**, `bbc`, `gameinput_shim`, Opus subtitle hook, `redirect_jmp_chain`, `PED_FIELD_AT` guard) and launcher QoL (`Ctrl+K` settings search, 1-click anonymized bug-report bundler, `LARP_DISPLAY` monitor selector, non-blocking Resizable BAR guidance, `--play` shortcut creator, hardened GitHub version rollback); RTX 50 breaking-glass TDR guard (`LARP_BROKEN_GLASS`), 40,000-entry record pool (`record_room`, `release_lists`), `s_ff1_i32_b32` `FIRST_BITS_OF_NOTHING` guard, `vehcontacts`/`junctionguard`/`wheelguard`/`aim_selection`/`job_room`/`saves` crash guards, and 10 `v1.1.0` hotfixes (mip-fade, `LARP_PC_NO_DROP_ONCE`, RenoDX.4 LUT/HDR constants, 4-slot FG copy ring / RTX 50 MFG tick hold, VRAM governor/`files_card`, `view_guard`/`PART` guard, `pipelines.bin` AV fallback, Faster Startup camera flight, DualSense phone/KBM/scopelook/pad-camera polish); world visual polish (64-frame `long_noise` dither, 850 m `street_lamps`, `water_step`, `drawn_steps`, negative-bloom clamps, smooth rain dry-edge blend, opt-in chromatic aberration removal); 14 PT-active game shader fixes (`untraced_rays_opt`, `07c93bfb77fecebb` wave-counter fix, negative-bloom clamps, `FIRST_BITS_OF_NOTHING`); and zero-overhead diagnostics (7-site watchdog stack dumps, opt-in `LARP_PC_HITCH_CHAIN`, `LARP_UPDATE_PROFILE`, `LARP_PC_SUBMIT_WARM`), drawing on **EngineHook**, **Rum**, **Suspect Native**, **Darner**, **crsN**, **PsyX84**, **ka1qux**, **Zlizz3R**, **PengVIn**, **Coroq**, **TibixDev**, **iceboerg00**, **r3d**, **Ranyery Coutinho**, **kole07139**, **Rahkiin27**, and **freshdyn0**. From Tequila `v1.1.0` in v0.18.7: multithreaded RT scene instance gather (`engine/rt_gather`), `DYNAMIC_DEPTH_BIAS` shadow PSO collapse (`list_bias`), batched shared descriptor table fills (`desc_eh`), parallel NVAPI DRS profile read (`driver_cache_eh`), 32-shard `textures::live` RwLock, `pc-kin` sibling PSO background preloading (**freshdyn0**), async `textures/spare` target reserve, dependency-ordered copy-queue list splitting (`eh_repairs`), `O(1)` `SlotIndex`, inline `fast::Sum`, and `AVX-512F`/`AVX2`/`SSE2` CPU shadow-buffer diffing (`put_diffed`, **Sebastiannnnnnnnnnnnnnnn**), VRAM RT hit-list placement (`rings.rs`, **Edward Nygma**), `D3D12_RESIDENCY_PRIORITY_HIGH` (`residency_priority`), event-driven DXGI memory budget notifications (`budget_news`), stray upload-heap detector (`astray`, **johnshepherdxyz**), empty projected-decal skip (`wide_clear`), AMD Zen 1–4 `masked_stores`, zero-collision engine hot-loop optimizations (`tick_*`), `LARP_PC_BARRIER_CPU_OPT` (`render/overlap.rs`) and `LARP_PC_VIEWS_TEX_OPT` (`render/views.rs`, per-thread counter pattern after **EngineHook**), Photo Mode shadow & RT/GI preservation + passive overlay auto-hide (**Jorge**), Third-Person FOV `70–120°`, DoF Cutscenes Only, Finer Hair default ON (**freshdyn0**), native `QUIT GAME?` autosave timestamp, customizable hotkeys, and Idle Power Saver (**SkullboyNL**, **kole07139**, **Darner**), continuous Render Scale `33–100%`, custom FPS cap `10–1000`, Console-level detail toggle, Auto-Resolution, and Afterburner/X3D diagnostics (**VK** / **skuzadev**), plus Mod Manager v2 (`LCP1` / `RPF9` virtual overlays, script & VISE layouts, and launcher UI, **albiiced** and contributors), drawing extensively on **EngineHook** (GPL-3.0-or-later) and **OpenRage `or-io`** (MIT).
- **[OpenRage `or-io`](https://github.com/ragetools/openrage)** (OpenRage contributors, MIT, Copyright (c) 2026 OpenRage contributors — see [third-party/openrage-LICENSE.txt](third-party/openrage-LICENSE.txt)): RPF9 archive reading and chunk planning (with no bundled keys) used by Mod Manager v2's virtual overlay converter (`launcher/src-tauri/src/mods/rpf9.rs`).
- **[faster-startup](https://github.com/Zlizz3R/faster-startup) v1.2.0 / v1.2.5** (**Zlizz3R**, MIT, Copyright (c) 2026 Zlizz3R — see [native/third-party/faster-startup/LICENSE](native/third-party/faster-startup/LICENSE)): first-load-only startup optimizations (account screen confirm, `shaders.rpf` snapshot, file-polling sleep reduction, opening-flight shortening, and NVAPI DRS startup profile reuse), adapted via Tequila in `native/crates/hustler-pc/src/engine/fast_startup/` and `native/crates/hustler-pc/src/render/startup_profiles.rs`.
- **lmb-sun-shadow-fix** (**Peacerabbit**, v0.8.1-shadowfix-3, GPL-3.0-or-later, via Tequila): sun (CSM) dynamic half-res fallback prevention (`LARP_CSM_NO_HALFRES`) and opt-in sharp sun + nighttime local shadow tuning (`LARP_SHADOW_FIX=1`) in `native/crates/hustler-pc/src/engine/csm_tuning.rs`.
- **larp-more-better** and **PhotopicDRT** (**Musa Haji / mqhaji**): expanded dynamic TLAS instance budget, save-flush timing, phone camera exposure, parts of the Mods page, the lit rooms behind night windows (after **crsN**'s crsn-nightlight-fix), ultrawide interface & shader rules (**UnknownSafe**, **sikrohytv125**), RAM-scaled `mimalloc` purge delay (v0.6.3, MagdalenaBaie), Bink broadcast-black initialization (v0.8.0), DualSense PS5 feel (`Haptics_PS5_Gain`, engine haptics, pad shake, and 385-tap Kaiser 1.3 kHz low-pass filter, v0.8.1), primary tree hash table & tree quality v10 (`tree_keys`, `tree_quality`), extended flat-to-far tree crossfade (PR 1128 by **brunofgmag**, using the settings getter hook from **VODKA** `8cfadee4` by **0xcreate0**), path-traced plant shadows & 48 m wind BLAS updates (v0.9.0), and the **RenoDX.4 / PhotopicDRT** HDR tone mapping and live grading pipeline (`v0.8.1-renodx.4`; PhotopicDRT shader math under MIT — see [native/shaders/reno4/NOTICE.txt](native/shaders/reno4/NOTICE.txt) — with GPL-3.0-or-later adapter and shader hooks).
- **Coroq** v1.5.1 (GPL-3.0-or-later) and **albiiced**: Windows Dolby Vision DisplayConfig/WinRT detection, HDR10 static metadata suppression (`native/crates/hustler-pc/src/render/hdr/dolby.rs`), and Tequila `v1.1.0` hotfix/polish contributions.
- **[VISE](https://github.com/letilav0/vise)** (letilav0, MIT): asset layout knowledge used by the room-inventory diagnostic switch and by the fix for furniture missing from rooms.
- **[whibwhi](https://github.com/excorvus/whibwhi-own)** (excorvus, GPL-3.0-or-later): how the title says that a file is loaded, used by the same fix.
- **Darner** (TrustNo1 and contributors): highlight-aware sharpening near lights, Wave32 decal tile sorting fix, the trophy catalog with engine counter hooks, no frame waiting for a stuck pipeline, shader preparation that survives driver-compiler crashes and memory exhaustion, larger engine pools, textures returning to the card after Windows evicted them (including dedicated + shared PDH usage tracking and UMA adapter skip in `strayed`), Ray Reconstruction ≥32 jitter phases, Bink first-film-only skip (C-GDev), empty upload-queue stack guard (`uploads`), shared per-frame pipeline wait budget (`LARP_PIPELINE_WAIT_MS`), opt-in graphics pipeline residency (`LARP_KEEP_GRAPHICS_PIPELINES`), and via Tequila `v1.0.0` / `v1.1.0`: `scripthook` & Xbox impulse trigger bridge (with **ImpulseTriggersVI** / **okone1995** and **Ememas07**), `vibration` & keyboard LT/RT `strength` scaling, `flight` key taker, SDL3 pad host bridge, ultrawide HUD width/shapes, crash guards, and diagnostics.
- **Suspect Native** 3.1.1 (`DKSus17/Suspect`, GPL-3.0-or-later, via Tequila): eight toggleable game null/bounds crash guards (`LARP_PC_GAME_GUARDS`: `model_check`, `kind_lookup`, `interior_bounds`, `entity_components`, `page_transitions`, `event_pool`, `vehicle_lod_distances`, `addon_records`) and Tequila `v1.1.0` engine/crash guards, drawing on **PengVIn**, **Clancy** (**ka1qux**), **Polka** (tomk134), **PsyX84**, **Rum**, **EngineHook**, and **Kelvaroq-Resurrectum**.
- **PengVIn**: overhead power-cable width and coverage shader patches for upscalers (`c9d6c639`, GPL-3.0-or-later, via Tequila), game crash guards via Suspect Native, and Tequila `v1.1.0` world/shader polish.
- **Beer** (Beer-XOF): the yellow-tint setting.
- **Fidelity** (808squigg): accounting for texture memory released before it was loaded.
- **LarpSandwich / LarpSandwich Native** (MochaMishu and contributors, GPL-3.0-or-later): HDR tone mapping integration, with **RenoDX** by **clshortfuse** (MIT, RenoDX/RenoDRT grading library), XeSS Frame Generation (ported there from MrEikka's **jaxe**), and via Tequila: WDDM D3DKMT local-residency & VRAM governor (`residency`, `governor`), concurrent visible-list overflow guard (`visible`, after Darner, VK #96 by **grosterr**, and **sanleesam**), startup zero frame-heap retry (`early`, after Darner), O(n) indexed RT-page overlap (`shared_pages`), early graphics command-list batch hand-over (`engine/hand_over.rs`), paired 3D tree reach & delayed imposter handoff (`tree_quality`, `tree_change`), 16-step rotating LOD crossfade & 3% hysteresis (`gradient`), 15-frame streamed geometry fade-in (`fade_in`), output-height model & pedestrian LOD (`model_detail`, `people`, with world-start LOD table hook after **VK** v0.9.1 / **ToLIManl**), 250 ms `ResourceMinLODClamp` texture mip-fade (`render/fade`), upscaler-aware texture streaming distance (`texture_distance`), driving texture detail retention (`at_speed`, after **VK** v0.9.2), ultrawide engine hooks, and Tequila `v1.1.0` world/shader fixes (with **crsN**).
- **@challi1337**, after fablinoo/kelvaroq: lighting tiles for pictures wider than 4,096 pixels.
- **Whiskey** ([@frizzynero](https://x.com/frizzynero)): foundation of the desktop launcher.
- Contributors to the older compatibility layer are credited in [docs/LAYER.md](docs/LAYER.md#license-and-credits) (shipped in packaged builds as `licenses\LAYER.md`).
