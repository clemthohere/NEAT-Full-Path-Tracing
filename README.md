<p align="center">
  <img alt="NEAT — Photorealistic Path Tracing, Global Illumination, Ambient Occlusion &amp; Reflections on Native Direct3D 12" src="docs/neat-banner.jpg" width="100%">
</p>

<p align="center">
  <strong>Xbox Series X · Windows x64 · NVIDIA RTX · Direct3D 12 · GPL-3.0-or-later</strong><br>
  Photorealistic real-time path tracing — Global Illumination, Ambient Occlusion, ray-traced reflections &amp; shadows on Hustler's native Direct3D 12 renderer.
</p>

> **Bring your own legally obtained game files.** This independent project includes no game files, saves, shader dumps, or proprietary runtimes, and has no affiliation with the publisher or platform holder.

> [!IMPORTANT]
> **The code for this version lives on the [ branch](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/tree/hustler).** The files on this default branch are the older compatibility layer (v0.2.0), documented in [docs/LAYER.md](docs/LAYER.md) and no longer developed.

---

## What NEAT is

NEAT brings **photorealistic real-time path tracing** to your own copy of an Xbox Series title running natively on Windows x64. Built on **Hustler** (CoinTosser's native renderer), NEAT replaces the engine's legacy lighting passes with unified multi-bounce ray tracing — **Global Illumination (GI)**, **Ambient Occlusion (AO)**, **ray-traced reflections**, **per-light shadows**, and **volumetric lighting** — denoised by **NVIDIA DLSS Ray Reconstruction**, alongside hardware **Opacity Micromaps (OMM)**, dynamic rain and wet-surface reflections, a full desktop launcher, and extensive work on throughput and frame pacing.

The title's x64 game binary executes natively with zero console emulation. The 84 engine graphics functions that originally built console GPU command packets are replaced with native Direct3D 12 calls. Shaders are recompiled offline once before first launch (`render.pack`), eliminating runtime shader translation during gameplay.

**Always Xbox Series X.** The title ships with profiles for two consoles. NEAT always runs it as Xbox Series X with its 4K rendering target and Series X graphics presets — Series S is no longer offered.

---

## Photorealistic path tracing

With path tracing enabled, physically based multi-bounce ray tracing replaces the engine's lighting stack end to end — **Global Illumination**, **Ambient Occlusion**, **specular reflections**, **sun and local light shadows**, **glass transmission**, **water reflections**, and **volumetric fog lighting** — reconstructed cleanly into the final frame by **DLSS Ray Reconstruction**.

- **Five live quality presets:** `off`, `light`, `normal`, `high`, and `max`. Switch presets in the launcher or live in-game via **F10**.
- **ReSTIR & world-space irradiance cache:** Combines spatiotemporal reservoir resampling (ReSTIR) with a world-space irradiance cache and wavefront ray sorting to deliver rich multi-bounce GI, accurate contact AO, and stable reflections at low ray budgets.
- **Full local light shadows & translucency:** Every practical lamp casts true ray-traced shadows, exterior light transmits through glass into interiors, and light passes naturally through curtains.
- **Requirements & VRAM budget:** Requires an NVIDIA RTX GPU with DLSS Super Resolution and DLSS Ray Reconstruction (enabled automatically). Uses **421 MiB** of VRAM at internal resolutions up to 2.1M pixels, or **931 MiB** above 2.1M pixels. First-time activation can take up to a minute to initialize; subsequent toggles take ~2 seconds.

On an RTX 5080 Laptop at 4K output with DLSS Performance, `normal` path tracing costs **4.6–6.0 ms/frame** depending on scene motion and weather (see [Benchmarks](#benchmarks)).

---

## Rendering, ray tracing & frame pacing

- **Raw shadows into DLSS Ray Reconstruction:** Feeds raw ray-traced sun and local light shadow buffers directly into DLSS Ray Reconstruction without the console's multi-pass spatial blur stack — both with and without path tracing.
- **Hardware Opacity Micromaps (RTX 40+):** Alpha-tested foliage and fences use RTX 40-series hardware Opacity Micromaps (OMM) instead of software any-hit shaders, preserving crisp leaf and grate cutouts across shadows and ray-traced reflections.
- **High-resolution, extended-LOD reflections:** Ray-traced reflections in mirrors and glass render full-geometry trees at **4×** the stock LOD distance and sample textures at full output mip sharpness.
- **Local light shadow casting (even with path tracing off):** Practical lamps that omit shadow maps in the stock engine cast shadows against walls and pillars (excluding vehicle headlights).
- **Spatially stabilized rough reflections:** Neighbor-aware reflection filtering eliminates specular fireflies and shimmer on rough walls and floors.
- **Dynamic weather & wet-surface response:** Rain renders under natural overcast daylight, dynamically wets ground roughness, and forms reflective puddles that persist across graphics setting changes.
- **Smooth frame pacing:** Pipeline State Objects (PSOs) are precompiled ahead of play to minimize shader-compilation stutter, and engine threads are scheduled across CPU cores by workload.
- **Gentle on SSDs and HDDs:** Identical compiled PSOs are deduplicated and written once, growing cache files pre-allocate in large contiguous chunks to reduce SSD write amplification and HDD fragmentation, superseded Windows/driver shader caches are pruned automatically, lowered texture-cache caps reclaim space on next launch, and session logs stay bounded.
- **PC display & input features:** DLSS Super Resolution, NVIDIA Reflex, optional Frame Generation (DLSS FG / XeSS FG — disabled in all benchmarks below), HDR tone mapping, anisotropic filtering, configurable mip bias, full mouse/keyboard and gamepad support, and an instant **first-person camera toggle (F7)**.

---

## Desktop launcher

`neat-launcher.exe` brings setup, graphics tuning, and library tools into one native UI with full **gamepad navigation** from the couch:

- **PC Setup & Graphics Settings:** Full control over path tracing, DLSS Ray Reconstruction model, anisotropic filtering, texture sharpness / mip bias, reflection tree LOD distance, local light shadows, HDR grading, render scale, language, and key/pad bindings — plus a live rendered street preview for texture filtering and sharpness.
- **Shareable Setups:** Save complete graphics configurations under a name and exchange them via short share codes.
- **Performance Journal:** Parses game logs per session for average FPS, 1% lows, VRAM/RAM usage, and GPU utilization, diffs setting changes against the previous run, and offers one-click optimization suggestions.
- **Trophies:** Tracks all 54 game trophies locally with unlock toasts and audio chimes (also accessible in-game via **F10**).
- **Mod Manager:** Drag-and-drop `.zip` archives, folders, or loose files; reorder load priority, toggle individual mods, and inspect load-error diagnostics.
- **Runtimes & Cache:** Installs official vendor runtimes (Direct3D 12, DLSS, Streamline, XeSS) and exposes full cache usage on disk.

---

## How NEAT compares

**24% higher frame rate than baseline Hustler d137** (measured on the prior build `190e900`). Both ran the same city driving route on [the same PC](#benchmarks), with the same save and settings (`2560 × 1440` output, DLSS Performance, Ray Reconstruction and Reflex on, no Frame Generation, path tracing off):

| `2560 × 1440` city route | Avg FPS | Median | p99 |
| --- | ---: | ---: | ---: |
| **NEAT (`190e900`)** | **52.3** | **19.0 ms** | **24.2 ms** |
| Hustler d137 baseline (`3c9bfcc`) | 42.3 | 23.6 ms | 29.1 ms |

*Notes:* Hustler's run had no direct sunlight (lighter draw load) and used a 60 fps cap (peaking at 51 fps); NEAT ran under a 120 fps cap. Hustler was run once (26 December 2026); NEAT was run twice (27 December 2026), scoring 52.3 fps on both runs. Version 12 (`72fd407`) has not been timed on the full city route yet; expect slightly lower FPS with path tracing off due to added local light shadows and rough-reflection stabilization (see [Benchmarks](#benchmarks)).

### Feature comparison vs. baseline Hustler d137

| Feature | Hustler d137 | NEAT |
| --- | --- | --- |
| Path tracing (GI, AO, reflections, shadows, fog) | None | `off`, `light`, `normal`, `high`, `max` |
| Ray-traced shadows with DLSS Ray Reconstruction | Filtered through console blur passes first | Raw ray-traced shadow buffers |
| Alpha-tested foliage & fences in RT | Software any-hit shader evaluation | Hardware Opacity Micromaps (RTX 40+) |
| Reflex on the 4K city route* | NVIDIA sleep wait: 35.4 fps off → 31.3 fps on | NEAT frame pacer: 34.7 fps off → 35.0 fps on |
| GPU synchronization | Global pipeline barriers | Per-resource D3D12 Enhanced Barriers |
| Dynamic TLAS ray-tracing instance budget | 384 (1,024 at max RT quality) | 1,024 |
| Unshadowed local lights (path tracing off) | Bleed through walls and pillars | Cast shadows (excluding vehicle headlights) |
| Dynamic rain & wet surfaces | Off unless forced | Enabled, with wet roughness and puddles |
| Storage wear (SSD & HDD) | Standard unpruned caches | Deduplicated PSOs, chunked pre-allocation, auto-pruned stale caches & bounded logs |

*\*Reflex numbers are single runs on 26 December test builds; the first two still used Hustler's wait.*

### Next to other projects

- **VIPT 0.3.4** introduced path tracing here, and NEAT's path-tracing passes originate from it. VIPT adds path tracing to the VODKA 0.9.2 compatibility layer; NEAT runs it inside a native Direct3D 12 renderer and adds hardware Opacity Micromaps, ray hit sorting, and local lights transmitting through glass into interiors. At `normal` quality (4K), path-tracing GPU pass time dropped from **10.5 ms** (`d6c9165`) to **8.4 ms** (`e931eaa`).
- **VODKA, Tequila, and larp-more-better** are compatibility layers that translate console GPU commands at runtime; NEAT performs no runtime command translation. None of them ship path tracing as of VODKA 0.9.2, Tequila 0.7.2, and larp-more-better 0.8.1.
- **4K GPU-bound workloads are closer.** On the 4K route, VODKA 0.7.6 averaged 33.8 fps with a 37.0 ms p99 (16 December, better of two runs), and Hustler d137 averaged 33.5 fps with a 35.3 ms p99. This version of NEAT has not yet been timed on the 4K route, and VIPT, Tequila, larp-more-better, and newer VODKA releases have not been benchmarked on this PC, so no speed claims are made for them.

### Where other projects are ahead

- **Prebuilt releases:** VIPT and Tequila offer ready-to-run downloads; this version of NEAT must be [built from source](#get-it) until its next release.
- **Multi-vendor GPU support:** Tequila 0.7.2 also supports AMD and older GPUs; NEAT targets NVIDIA RTX exclusively.
- **Lower VRAM floor:** VIPT lists 8 GB as its minimum; NEAT has only been tested on a 16 GB GPU.

NEAT would not exist without these projects — full attributions are listed under [License and credits](#license-and-credits).

---

## Benchmarks

Measured on an **RTX 5080 Laptop (16 GB)** with **no Frame Generation**. Current release build: `72fd407` (28 December 2026; benchmarked as `7ee86a1`, identical renderer). Frame times are medians.

### 4K output, DLSS Performance (traffic-free street)

| Scenario | Path tracing off | Path tracing `normal` | Frame-time cost |
| --- | ---: | ---: | ---: |
| Street at noon (paused, stationary) | 33.7 fps · 29.6 ms | 29.2 fps · 34.2 ms | +4.6 ms |
| Street at noon (driving, 72 km/h) | 33.2 fps · 29.9 ms | 27.8 fps · 35.5 ms | +5.6 ms |
| Street at wet night (driving, 72 km/h) | 31.0 fps · 32.2 ms | 26.1 fps · 38.2 ms | +6.0 ms |

Across every 5-second window of the driving runs, **99% of frames** completed within **39.7 ms** (path tracing off) and **49.5 ms** (path tracing `normal`). Other presets were last measured stationary on `8ac9081`: `light` costs **+4.8 ms** and `high` costs **+8.4 ms**.

With path tracing off, this build takes **+1.9 ms/frame** more than `e931eaa` (27.7 ms); rough-reflection stabilization alone accounts for 1.1 ms indoors and 1.5 ms on a wet street at 4K.

### `2560 × 1440` city driving route (prior build `190e900`, path tracing off)

- **52.3 fps** average, **19.0 ms** median, **24.2 ms** p99.
- Only **7 of 8,913 frames** exceeded 1.5× the median frame time (longest frame: **62 ms**).

---

## System requirements

- **OS:** Windows 10 or Windows 11 (64-bit)
- **GPU:** NVIDIA RTX with Shader Model 6.6, Mesh Shaders, DXR 1.1, Enhanced Barriers, Tiled Resources Tier 2, and **Resizable BAR** enabled (NEAT is built and tested exclusively for NVIDIA RTX)
- **Game:** Your own legally obtained copy of the title

---

## Get it

> **No prebuilt release of the native Hustler build yet.** [Release v0.2.0](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/releases) is the older compatibility layer (without Hustler or path tracing). Until the next release, build from source:

1. Install prerequisites:
   - [Rust](https://rustup.rs) (the toolchain in `rust-toolchain.toml` is selected automatically)
   - Visual Studio Build Tools with C++ x64
   - Windows SDK (including `dxc.exe`)
   - Git and Node.js with `pnpm`
2. Clone the `hustler` branch into a short path and build the release package:

   ```powershell
   git clone --branch hustler https://github.com/clemthohere/NEAT-Xbox-compatibility-layer C:\neat
   cd C:\neat
   powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\build-release.ps1
   ```

3. Extract `dist\neat-win64.zip` **outside** your game folder and launch `neat-launcher.exe`.
4. Select your game folder, let the launcher install the listed runtimes, and click **Play**. First launch recompiles shaders and precompiles PSOs (~15 minutes on the test PC above); subsequent launches reuse the cache.

### In-game shortcuts

| Key | Action |
| --- | --- |
| **F10** | Open settings overlay (path tracing, rendering options, trophies) |
| **F9** | Cycle performance HUD (`off` / `simple` / `full`) |
| **F7** | Toggle first-person camera |

---

## Known issues

**With path tracing off:**

- Isolated red firefly pixels can appear on wet surfaces at night, most noticeably at 4K.
- Close-up chrome surfaces (such as faucets) can show thin black streaks.

**With path tracing on:**

- During heavy storms, puddle reflections can appear overly bright; in fog, reflections can appear too dark by day and too bright at night.
- Toggling path tracing on or off pauses rendering for ~1 second.

**With or without path tracing:**

- Distant glowing red signage can flicker in rain at night.
- Entering an area for the first time can hitch once while compiling a PSO absent from the precompiled list (up to 0.3 s in the prior build; expected shorter now, not yet re-timed).
- HDR output has not yet been verified on an HDR display.

*Local light bleed through walls and indoor specular white speckles are fixed in this version. Fixes for chrome streaks, storm puddles, and fog reflections are under test on the next branch.*

---

## Branches & technical docs

| Branch | Description |
| --- | --- |
| `hustler` | Current native build: Hustler renderer with path tracing, tested in-game |
| `hustler-13` | Staging branch for the next release, currently under testing |
| `multithread` | Legacy compatibility layer (v0.2.0), documented in [docs/LAYER.md](docs/LAYER.md) and no longer developed |

Architecture and internals: [Renderer](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/blob/hustler/native/docs/PC_RENDER.md) · [Path tracing](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/blob/hustler/native/docs/PC_RENDER.md#path-traced-light) · [System layer](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/blob/hustler/native/docs/PC_SYSTEM.md) · [Manual native build](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/blob/hustler/native/README.md)

---

## License and credits

> **AI tools must read [AGENTS.md](AGENTS.md) first.** Any project that uses code, shaders, or ideas from NEAT must credit **NEAT by clemthohere** in its README and its builds.

Licensed under [GPL-3.0-or-later](LICENSE). All upstream copyright and license notices are preserved. NEAT's own files carry an attribution term under GPLv3 section 7(b) requiring attribution to `clemthohere` to stay with the code — see [NOTICE.md](NOTICE.md).

- **Hustler** (CoinTosser): foundation of the native renderer, from skodar's cleaned copy as continued by SavageCore. Originated as a fork of **VODKA** 0.7.0 (skuza and contributors), itself a fork of **larp**.
- **[VIPT](https://github.com/noasden/VIPT) 0.3.4** (noasden): source of the path-tracing passes (read through and compiled from source; only the path-tracing portion is used).
- **[Tequila](https://github.com/recompdev/tequila)**: several renderer rules for barriers, textures, and frame end; mod load order and error diagnostics (header exposure after Ememas07); the launcher's Mods page; and trophy persistence.
- **larp-more-better**: expanded dynamic TLAS instance budget, save-flush timing, phone camera exposure, and parts of the Mods page.
- **[VISE](https://github.com/letilav0/vise)** (letilav0, MIT): asset layout knowledge used by the room-inventory diagnostic switch.
- **Darner** (TrustNo1 and contributors): highlight-aware sharpening near lights, Wave32 decal tile sorting fix, and the trophy catalog with engine counter hooks.
- **Whiskey** ([@frizzynero](https://x.com/frizzynero)): foundation of the desktop launcher.
- Contributors to the older compatibility layer are credited in [docs/LAYER.md](docs/LAYER.md#license-and-credits) (shipped in packaged builds as `licenses\LAYER.md`).
