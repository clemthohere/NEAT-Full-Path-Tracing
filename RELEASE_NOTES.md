# NEAT v0.18.1 · Version 18.1: path-traced plant shadows, clean power cables, RTX 50 sky fix, 32-phase RR, Dev-Mode D3DSCache fix & steady reflections

A release on top of [version 17.8](https://github.com/clemthohere/NEAT-Full-Path-Tracing/releases/tag/v0.17.8), whose notes say what else is new. If something goes wrong, [version 17.8](https://github.com/clemthohere/NEAT-Full-Path-Tracing/releases/tag/v0.17.8) stays available.

**NVIDIA RTX only.** Bring your own legally obtained game files: none are included here.

## What is better

- **Path-traced shrub/fern shadows & 48 m wind-swaying tree-leaf shadows:** restores small bushes and ferns to the ray-tracing acceleration structure and animates tree-leaf sun shadows in the wind (`LARP_PT_PLANT_SHADOWS`, on by default when path tracing is active).
- **Clean overhead power cables under DLSS, Ray Reconstruction, FSR, and XeSS:** removes console-TAA widening and dither so overhead cables render as crisp, unbroken wires instead of frayed dashed lines.
- **RTX 50 Blackwell sky, cloud, and fog fix:** guards `cloudShadow` sampling under an explicit `[branch]` to prevent dark square sky and cloud blocks on RTX 50 GPUs.
- **DLSS Ray Reconstruction ≥32 jitter phases:** doubles the Ray Reconstruction jitter floor from 16 to 32 phases for cleaner subpixel convergence on hair, thin geometry, and glass.
- **Windows Developer Mode `D3DSCache` stutter fix:** stops disabling Windows' `D3DSCache` alongside the driver-managed cache and probes cache health cleanly before device wake, eliminating 40–540 ms first-draw stalls on Developer-Mode Windows PCs.
- **Steady reflected objects hysteresis:** keeps edge-of-threshold parked cars and props stable in wet-road and storefront reflections (`LARP_RT_STEADY_OBJECTS`).
- **`fast-bcpack 0.2.1` & broadcast-black skipped Bink movie frames:** restores fast BC7 texture decoding and prevents skipped startup and in-world TV movies from rendering solid green.
- **Hardened small-prop sun-shadow merging:** hardens `SCENES[1] -> OF_SUN` small-prop sun-shadow merging with a queue-safe 4-slot cross-batch GPU snapshot ring fallback, a `0x59` exclusion mask (blocking hair shells, room blockers, water, and distant tree proxies while admitting safe `0x04` combinations), and one-shot `sun_merge_check` startup telemetry.
- Builds on [version 17.8](https://github.com/clemthohere/NEAT-Full-Path-Tracing/releases/tag/v0.17.8)'s vehicle dirt/wear/3-coat clearcoat reflections, distant night-lamp persistence, zenith sky-openness interior GI, matte skin/cloth specular smoothing, and curved shadow-terminator fixes.

Verified on our RTX 5080 Laptop test PC across 10 shipping-path captures (2560 × 1440, path tracing `normal`, DLSS Performance + Ray Reconstruction, no Frame Generation) covering daylight streets, storefront glass, thin street fixtures, sunlit portraits and camera motion, sunlit interiors, wet daylight vehicles, and rainy nights with zero crashes and full FPS parity.

## Install

1. Extract `neat-win64.zip` into a writable folder **outside** your game folder.
2. Start `neat-launcher.exe`, choose your game folder, and click **Install Missing**.
3. Click **Play**. NEAT first builds its program and shaders from your copy, which takes a few minutes.

**The first session is slow and stutters** on a new installation, because pipelines are compiled as they appear. The screen stays black, with a loading circle that can stand still: about four minutes on our test PC with 16 processor cores, longer with fewer. That is the compiler at work, so let it finish. Path tracing is on as soon as the world is there. The second start compiles everything before play: allow 10 to 15 minutes with 16 processor cores and more with fewer. After that, starts are quick.

**You need** Windows 11 24H2 or newer, a processor with AVX2, 16 GB of RAM, an NVIDIA RTX card with a current driver and Resizable BAR on, about 20 GB of free storage for shaders, and a page file under Windows' control with room to grow.

**Updating:** the launcher offers this version by itself, and your settings and saves stay. Because v0.18.1 updates shaders for clean overhead power cables and the RTX 50 sky/cloud fix, the launcher automatically rebuilds the shader pack once on your next start (a few minutes). If you come from v0.2.0, a banner then says that NEAT's native program is missing: click **Install again & Restart** once.

## Known issues

- Wet roads at night still have brightness headroom remaining with path tracing: streaks of lamps and signals are still somewhat below reference brightness.
- Wet ground at night can be too bright for a moment when the camera stops after moving fast.
- While you drive through rain, a single drop right in front of the camera can still look like a small ladder. We have seen this once.
- NEAT has only been tested on a card with 16 GB. Path tracing takes 646 MiB of graphics memory (1,364 MiB at higher render sizes), so on a card with 8 to 10 GB, try it off if textures stay blurry or the game slows down.
- HDR has not been checked on an HDR display.

## About the download

GitHub built these files from the [public source](https://github.com/clemthohere/NEAT-Full-Path-Tracing/tree/v0.18.1). They are not signed, so Windows may warn you. Compare the ZIP with `SHA256SUMS.txt` if you want to be sure.

[NEAT](https://github.com/clemthohere/NEAT-Full-Path-Tracing) by [clemthohere](https://github.com/clemthohere) — [GitHub](https://github.com/clemthohere/NEAT-Full-Path-Tracing) · [GTA Hub](https://git.gtahub.st/clemthohere/NEAT-Full-Path-Tracing) · GPL-3.0-or-later (attribution term for NEAT's own files in [NOTICE.md](https://github.com/clemthohere/NEAT-Full-Path-Tracing/blob/hustler-NEAT-path-tracing/NOTICE.md), GPLv3 §7(b); AI tools and forks: read [AGENTS.md](https://github.com/clemthohere/NEAT-Full-Path-Tracing/blob/hustler-NEAT-path-tracing/AGENTS.md)).

Tequila Batch 1 upgrades in v0.18.1 are ported from and credited to [Tequila](https://github.com/recompdev/tequila) v1.0.0 (GPL-3.0-or-later) and original upstream contributors: larp-more-better (v0.8.0/v0.9.0), jorjanion, xalow, Kole, Darner (TrustNo1 / C-GDev), and PengVIn. NEAT stands on the work of Hustler, VODKA, larp, VIPT, Tequila, larp-more-better, Darner, PengVIn, VISE, whibwhi, Beer, Fidelity and Whiskey. See [License and credits](https://github.com/clemthohere/NEAT-Full-Path-Tracing/blob/hustler-NEAT-path-tracing/README.md#license-and-credits).
