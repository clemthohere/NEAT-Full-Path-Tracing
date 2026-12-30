# NEAT v0.18.3 · Version 18.3: 3D trees & smooth LOD/mip-fade anti-pop-in overhaul, RenoDX.4 PhotopicDRT HDR & Dolby Vision

A release on top of [version 18.2](https://github.com/clemthohere/NEAT-Full-Path-Tracing/releases/tag/v0.18.2), whose notes say what else is new. If something goes wrong, [version 18.2](https://github.com/clemthohere/NEAT-Full-Path-Tracing/releases/tag/v0.18.2) stays available.

**NVIDIA RTX only.** Bring your own legally obtained game files: none are included here.

## What is better

- **3D trees & smooth 100 m tree crossfades (`T6`):** keeps trees in full 3D farther out with delayed imposter handoff and large-tree overlap (`tree_quality`, `tree_change`), widens the flat-to-far tree crossfade to 50 m and the imposter-to-3D crossfade from 5 m to 10 m (`tree_fade`), and keeps real 3D trees up to 4× farther in reflections (`mirror_trees`).
- **Smooth LOD & 250 ms texture mip-fade anti-pop-in overhaul (`T6`):** replaces harsh 2×2 LOD pop-in with 16-step rotating dither masks, 400 ms standalone transitions, 25% group bands, and 3% hysteresis (`gradient`), adds 15-frame streamed geometry fade-in (`fade_in`), scales pedestrian and model LOD distances to output height (`1.33×` at 1440p, `people`, `model_detail`), fades newly streamed texture mips smoothly over 250 ms via `ResourceMinLODClamp` (`render/fade`), and adds 3.86× upscaler-aware texture streaming distance (`texture_distance`) plus driving texture detail retention (`at_speed`) so roads, signs, and buildings stay crisp at highway speed.
- **RenoDX.4 PhotopicDRT HDR & 21 live F10 Picture controls (`T11`):** integrates the RenoDX.4 / PhotopicDRT HDR tone-mapping and live grading pipeline across 160 shader hooks (`hdr_join`, `b13 space50`) with 21 live **F10 → Picture** controls (exposure, gamma, contrast, saturation, shadows, highlights, highlight dechroma, bloom, film grain, vignette, and presets), independent game HUD vs overlay paper-white controls, faithful SDR pass-through, and opt-in Windows Dolby Vision detection with HDR10 metadata isolation (`dolby.rs`).
- **Measured speed & residency:** on our RTX 5080 Laptop test PC (1440p noon 72 km/h drive, path tracing `normal`, DLSS Performance + Ray Reconstruction, no Frame Generation), v0.18.3 averaged **35.6 fps** (median **35.7 fps**, **28.1 ms**, p99 **37.9 ms**, **9.1 ms** PT GPU pass — **+0.7 fps faster** than v0.18.2's 34.9 fps) with **0 MiB** WDDM VRAM demoted (`12,471 MB` max VRAM, `2,405 MiB` free).
- Builds on [version 18.2](https://github.com/clemthohere/NEAT-Full-Path-Tracing/releases/tag/v0.18.2)'s 20 engine crash/watchdog guards, WDDM `D3DKMT` VRAM governor, RT-BVH dynamic BLAS cache, D3D12 throughput pack, and 6 path-tracing-active optimized native shader overrides, plus [version 18.1](https://github.com/clemthohere/NEAT-Full-Path-Tracing/releases/tag/v0.18.1)'s path-traced plant shadows, clean overhead cables, RTX 50 Blackwell sky fix, and 32-phase Ray Reconstruction jitter.

Verified on our RTX 5080 Laptop test PC across an 8-shot shipping-path capture suite (2560 × 1440, path tracing `normal`, DLSS Performance + Ray Reconstruction, no Frame Generation: daylight streets, scaffolding/signs, storefront glass, dynamic skinned portraits and motion, sunlit interiors, tiled bathroom, and rainy nights — 8,425 frames) and a 5,180-frame noon 72 km/h drive benchmark (`35.6 fps` / `9.1 ms` PT GPU) with **0** errors, **0** D3D12/TDR faults, **0** blocky dither, exact SDR pass-through, and **0 MiB** VRAM demoted.

## Install

1. Extract `neat-win64.zip` into a writable folder **outside** your game folder.
2. Start `neat-launcher.exe`, choose your game folder, and click **Install Missing**.
3. Click **Play**. NEAT first builds its program and shaders from your copy, which takes a few minutes.

**The first session is slow and stutters** on a new installation, because pipelines are compiled as they appear. The screen stays black, with a loading circle that can stand still: about four minutes on our test PC with 16 processor cores, longer with fewer. That is the compiler at work, so let it finish. Path tracing is on as soon as the world is there. The second start compiles everything before play: allow 10 to 15 minutes with 16 processor cores and more with fewer. After that, starts are quick.

**You need** Windows 11 24H2 or newer, a processor with AVX2, 16 GB of RAM, an NVIDIA RTX card with a current driver and Resizable BAR on, about 20 GB of free storage for shaders, and a page file under Windows' control with room to grow.

**Updating:** the launcher offers this version by itself, and your settings and saves stay. Because v0.18.3 adds 160 RenoDX.4 HDR shader hooks, the launcher automatically rebuilds the shader pack once on your next start (about 5 minutes) and compiles the 1,476 updated pipelines in seconds before play. If you come from v0.2.0, a banner then says that NEAT's native program is missing: click **Install again & Restart** once.

## Known issues

- Wet roads at night still have brightness headroom remaining with path tracing: streaks of lamps and signals are still somewhat below reference brightness.
- Wet ground at night can be too bright for a moment when the camera stops after moving fast.
- While you drive through rain, a single drop right in front of the camera can still look like a small ladder. We have seen this once.
- NEAT has only been tested on a card with 16 GB. Path tracing takes 646 MiB of graphics memory (1,364 MiB at higher render sizes), so on a card with 8 to 10 GB, try it off if textures stay blurry or the game slows down.
- HDR10 and opt-in Windows Dolby Vision output have not yet been checked on a physical HDR display (SDR pass-through is verified pixel-faithful).

## About the download

GitHub built these files from the [public source](https://github.com/clemthohere/NEAT-Full-Path-Tracing/tree/v0.18.3). They are not signed, so Windows may warn you. Compare the ZIP with `SHA256SUMS.txt` if you want to be sure.

[NEAT](https://github.com/clemthohere/NEAT-Full-Path-Tracing) by [clemthohere](https://github.com/clemthohere) — [GitHub](https://github.com/clemthohere/NEAT-Full-Path-Tracing) · [GTA Hub](https://git.gtahub.st/clemthohere/NEAT-Full-Path-Tracing) · GPL-3.0-or-later (attribution term for NEAT's own files in [NOTICE.md](https://github.com/clemthohere/NEAT-Full-Path-Tracing/blob/hustler-NEAT-path-tracing/NOTICE.md), GPLv3 §7(b); AI tools and forks: read [AGENTS.md](https://github.com/clemthohere/NEAT-Full-Path-Tracing/blob/hustler-NEAT-path-tracing/AGENTS.md)).

Tequila Batch 3A and 3B upgrades in v0.18.3 are ported from and credited to [Tequila](https://github.com/recompdev/tequila) v1.0.0 (GPL-3.0-or-later) and original upstream contributors: PhotopicDRT (Musa Haji / mqhaji, MIT shader math), RenoDX (clshortfuse, MIT), larp-more-better (`v0.8.1-renodx.4`, PR 1128 by brunofgmag), LarpSandwich Native (MochaMishu), VODKA (0xcreate0), VK (v0.9.1 / ToLIManl, v0.9.2), and Coroq v1.5.1 / albiiced. NEAT stands on the work of Hustler, VODKA, larp, VIPT, Tequila, PhotopicDRT, RenoDX, LarpSandwich Native, Suspect Native, Coroq, larp-more-better, Darner, PengVIn, VISE, whibwhi, Beer, Fidelity and Whiskey. See [License and credits](https://github.com/clemthohere/NEAT-Full-Path-Tracing/blob/hustler-NEAT-path-tracing/README.md#license-and-credits).
