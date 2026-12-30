# NEAT v0.18.2 · Version 18.2: 20 engine crash/watchdog guards, WDDM VRAM governor, RT-BVH BLAS cache, D3D12 throughput & 6 PT-active native shaders

A release on top of [version 18.1](https://github.com/clemthohere/NEAT-Full-Path-Tracing/releases/tag/v0.18.1), whose notes say what else is new. If something goes wrong, [version 18.1](https://github.com/clemthohere/NEAT-Full-Path-Tracing/releases/tag/v0.18.1) stays available.

**NVIDIA RTX only.** Bring your own legally obtained game files: none are included here.

## What is better

- **20 engine crash & 30 s watchdog deadlock guards:** prevents visible-list overflows, startup frame-heap races, infinite hash-probe loops, motion-task lock leaks and hangs, empty upload-queue faults, vehicle buffer-pool freelist loops, null model-info and freed child-entity crashes, and O(n²) render-target page overlap checks, alongside 8 toggleable game null/bounds crash guards (`LARP_PC_GAME_GUARDS`).
- **WDDM `D3DKMT` VRAM governor & 8–12 GB stability pack:** tracks live WDDM local video memory residency (`LARP_MEMORY_GOVERNOR`) and dedicated + shared eviction budgets, retires completed DLSS/NGX handles cleanly on reset (`LARP_PC_DLSS_RESET_RETIRE`), retains spare file-texture heaps for 5 seconds and releases them immediately under VRAM pressure, lazily creates depth twins with early pressure eviction, keeps compute pipelines resident on low-RAM systems (`LARP_PC_KEEP_COMPUTE`), and enforces a shared 8 ms per-frame pipeline wait budget (`LARP_PIPELINE_WAIT_MS`).
- **Lower memory footprint:** on our RTX 5080 Laptop test PC (1440p noon 72 km/h drive, path tracing `normal`, DLSS Performance + Ray Reconstruction, no Frame Generation), Peak Private Commit dropped by **2.6 GB** (`24,768 MiB` vs `27,355 MiB` in v0.17.8) and Max VRAM dropped by **686 MB** (`10,707 MB` vs `11,393 MB`) with **0 MiB demoted** by WDDM.
- **RT-BVH dynamic BLAS cache (`LARP_PC_RT_V2`):** caches ray-tracing prebuild sizes, dynamic BLAS update scratch, and unpacked 16-bit index buffers (with destination-buffer filtering and bounds checks so Opacity Micromap builds never collide with cached index buffers), narrowing unpack barriers across moving characters and foliage.
- **D3D12 command recording, DMA & worker throughput pack:** adds in-place barrier emission (`LARP_PC_BARRIER_V2`), a 4-way cache-line transient buffer SRV cache and batched stale-view sweep (`LARP_PC_VIEWS_V2`), bitmask-tracked root-slot command recording (`LARP_PC_RECORDER_V2`), early 8+ graphics command-list batch hand-over (`LARP_PC_HAND_OVER`), coalesced DMA reads with 4 KiB thread-local small-upload sub-allocation (`LARP_PC_DMA_FILES_V2`), coalesced adjacent streamed-memory page runs (`LARP_PC_STREAM_SMOOTH`), RAM-scaled `mimalloc` purge delay, and `ABOVE_NORMAL` process priority on 14+ CPU systems with `NtGetNextThread` enumeration.
- **6 path-tracing-active optimized native shader overrides:** embeds 6 BLAKE3-verified native DXIL overrides (including volumetric clouds and the road normal bias fix) directly in `hustler_game.dll`.
- Builds on [version 18.1](https://github.com/clemthohere/NEAT-Full-Path-Tracing/releases/tag/v0.18.1)'s path-traced shrub/fern and 48 m wind-swaying tree-leaf shadows, clean overhead power cables, RTX 50 Blackwell sky/cloud fix, 32-phase Ray Reconstruction jitter, Developer-Mode `D3DSCache` fix, steady reflections, and hardened small-prop sun-shadow merging.

Verified on our RTX 5080 Laptop test PC across both an 8-shot shipping-path capture suite (2560 × 1440, path tracing `normal`, DLSS Performance + Ray Reconstruction, no Frame Generation: daylight streets, scaffolding/signs, storefront glass, dynamic skinned portraits and motion, sunlit interiors, tiled bathroom, and rainy nights) and a 5,125-frame noon 72 km/h drive benchmark (`34.9 fps` / `28.6 ms` with `v0.18.1`'s added path-traced plant, small-prop, and reflection rays; non-PT frame cost unchanged) with **0** errors, **0** D3D12/TDR faults, **0** micromap failures, and **0 MiB** VRAM demoted.

## Install

1. Extract `neat-win64.zip` into a writable folder **outside** your game folder.
2. Start `neat-launcher.exe`, choose your game folder, and click **Install Missing**.
3. Click **Play**. NEAT first builds its program and shaders from your copy, which takes a few minutes.

**The first session is slow and stutters** on a new installation, because pipelines are compiled as they appear. The screen stays black, with a loading circle that can stand still: about four minutes on our test PC with 16 processor cores, longer with fewer. That is the compiler at work, so let it finish. Path tracing is on as soon as the world is there. The second start compiles everything before play: allow 10 to 15 minutes with 16 processor cores and more with fewer. After that, starts are quick.

**You need** Windows 11 24H2 or newer, a processor with AVX2, 16 GB of RAM, an NVIDIA RTX card with a current driver and Resizable BAR on, about 20 GB of free storage for shaders, and a page file under Windows' control with room to grow.

**Updating:** the launcher offers this version by itself, and your settings and saves stay. Upgrading from v0.18.1 needs no shader-pack rebuild (the 6 optimized native shader overrides are embedded inside `hustler_game.dll`). If you come from v0.17.8 or older, the launcher rebuilds the shader pack once on your next start (a few minutes). If you come from v0.2.0, a banner then says that NEAT's native program is missing: click **Install again & Restart** once.

## Known issues

- Wet roads at night still have brightness headroom remaining with path tracing: streaks of lamps and signals are still somewhat below reference brightness.
- Wet ground at night can be too bright for a moment when the camera stops after moving fast.
- While you drive through rain, a single drop right in front of the camera can still look like a small ladder. We have seen this once.
- NEAT has only been tested on a card with 16 GB. Path tracing takes 646 MiB of graphics memory (1,364 MiB at higher render sizes), so on a card with 8 to 10 GB, try it off if textures stay blurry or the game slows down.
- HDR has not been checked on an HDR display.

## About the download

GitHub built these files from the [public source](https://github.com/clemthohere/NEAT-Full-Path-Tracing/tree/v0.18.2). They are not signed, so Windows may warn you. Compare the ZIP with `SHA256SUMS.txt` if you want to be sure.

[NEAT](https://github.com/clemthohere/NEAT-Full-Path-Tracing) by [clemthohere](https://github.com/clemthohere) — [GitHub](https://github.com/clemthohere/NEAT-Full-Path-Tracing) · [GTA Hub](https://git.gtahub.st/clemthohere/NEAT-Full-Path-Tracing) · GPL-3.0-or-later (attribution term for NEAT's own files in [NOTICE.md](https://github.com/clemthohere/NEAT-Full-Path-Tracing/blob/hustler-NEAT-path-tracing/NOTICE.md), GPLv3 §7(b); AI tools and forks: read [AGENTS.md](https://github.com/clemthohere/NEAT-Full-Path-Tracing/blob/hustler-NEAT-path-tracing/AGENTS.md)).

Tequila Batch 2A and 2B upgrades in v0.18.2 are ported from and credited to [Tequila](https://github.com/recompdev/tequila) v1.0.0 (GPL-3.0-or-later) and original upstream contributors: LarpSandwich Native (MochaMishu), Suspect Native 3.1.1 (PengVIn, Clancy / ka1qux, Polka / tomk134, Kelvaroq-Resurrectum), Darner (TrustNo1), VK / skuzadev, grosterr, sanleesam, onydhserf, MagdalenaBaie, larp-more-better (v0.6.3), and mayathaim-hue. NEAT stands on the work of Hustler, VODKA, larp, VIPT, Tequila, LarpSandwich Native, Suspect Native, larp-more-better, Darner, PengVIn, VISE, whibwhi, Beer, Fidelity and Whiskey. See [License and credits](https://github.com/clemthohere/NEAT-Full-Path-Tracing/blob/hustler-NEAT-path-tracing/README.md#license-and-credits).
