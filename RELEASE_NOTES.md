# NEAT v0.18.4 · Version 18.4: Faster Startup, DLSS-G Camera-Cut Continuity, Full-Res Sun Shadows, DualSense/Xbox Input & Impulse Triggers

A release on top of [version 18.3](https://github.com/clemthohere/NEAT-Full-Path-Tracing/releases/tag/v0.18.3), whose notes say what else is new. If something goes wrong, [version 18.3](https://github.com/clemthohere/NEAT-Full-Path-Tracing/releases/tag/v0.18.3) stays available.

**NVIDIA RTX only.** Bring your own legally obtained game files: none are included here.

## What is better

- **Faster Startup (`Q2`):** adds first-load startup acceleration — automatic account-screen confirmation via direct virtual pad claim, `shaders.rpf` startup snapshot, reduced file-polling sleep intervals, shortened opening flight, and NVAPI DRS startup profile reuse (`LARP_FAST_STARTUP=0` disables; automatically skipped on scripted runs).
- **Streamline DLSS-G Camera-Cut Continuity & FG Tick-Hold Pacing (`Q3`):** keeps Streamline Frame Generation active cleanly across camera cuts without dropping or stuttering (`LARP_PC_SL_KEEP_ON_CUT`), and refines Reflex / tick-hold pacing for RTX 40 3×/4× cap-clock holds and 2× halved-rate driver fallback.
- **Full-Res Sun Shadow / CSM Dynamic Half-Res Prevention (`Q8`):** disables the title's blocky dynamic half-resolution sun-shadow fallback (`2048 -> 1024`) by default (`LARP_CSM_NO_HALFRES`, `0x03282450`), with opt-in `LARP_SHADOW_FIX=1` sharp sun + nighttime local shadow tuning.
- **DualSense/Xbox Input, Prompts, Haptics, Impulse Triggers & Live F10 Controls (`Q6`):** adds DualSense Bluetooth `0x32` low-CPU haptics wait (`LARP_DS_BT_WAIT_OPT`), `-6 dB` driving soft-knee limiter, PS5 feel & 385-tap Kaiser 1.3 kHz low-pass filter, opt-in `gin_feel`, 1-finger touchpad map pan & 2-finger pinch-zoom, Create tap-to-View, Xbox impulse triggers via `Windows.Gaming.Input` + live wheel-slip & vehicle telemetry through a single unified script-update hook, SDL3 pad host bridge with Steam Input virtual pad fix (`28DE:11FF`), idle pad poll backoff, pause-map cursor markers, aircraft flight key prompts, right-stick car radio prompts, and live **F10 → Controls** + launcher vibration/trigger/touchpad settings.
- Builds on [version 18.3](https://github.com/clemthohere/NEAT-Full-Path-Tracing/releases/tag/v0.18.3)'s 3D trees, smooth LOD/mip-fade anti-pop-in overhaul, and RenoDX.4 PhotopicDRT HDR + opt-in Windows Dolby Vision, plus [version 18.2](https://github.com/clemthohere/NEAT-Full-Path-Tracing/releases/tag/v0.18.2)'s 20 crash/watchdog guards, WDDM VRAM governor, and RT-BVH dynamic BLAS cache.

Verified on our RTX 5080 Laptop test PC across a 6-shot shipping-path capture suite (2560 × 1440, path tracing `normal`, DLSS Performance + Ray Reconstruction, no Frame Generation: daylight streets, scaffolding/signs, storefront glass, dynamic skinned portraits, sunlit interior GI, and rainy wet night — 7,849 frames) and two 1440p noon 72 km/h drive benchmarks (open-road windows **35.5–35.7 fps**, median **35.2 fps**, `28.4 ms` — matching version 18.3 with zero frame-time overhead — and **0 MiB** WDDM VRAM demoted) with **0** errors, **0** D3D12/TDR faults, single clean `script update: hooked`, and clean shutdown.

## Install

1. Extract `neat-win64.zip` into a writable folder **outside** your game folder.
2. Start `neat-launcher.exe`, choose your game folder, and click **Install Missing**.
3. Click **Play**. NEAT first builds its program and shaders from your copy, which takes a few minutes.

**The first session is slow and stutters** on a new installation, because pipelines are compiled as they appear. The screen stays black, with a loading circle that can stand still: about four minutes on our test PC with 16 processor cores, longer with fewer. That is the compiler at work, so let it finish. Path tracing is on as soon as the world is there. The second start compiles everything before play: allow 10 to 15 minutes with 16 processor cores and more with fewer. After that, starts are quick.

**You need** Windows 11 24H2 or newer, a processor with AVX2, 16 GB of RAM, an NVIDIA RTX card with a current driver and Resizable BAR on, about 20 GB of free storage for shaders, and a page file under Windows' control with room to grow.

**Updating:** the launcher offers this version by itself, and your settings and saves stay. Upgrading from v0.18.3 requires **no** shader-pack rebuild (existing `render.pack` and pipeline cache are reused directly). If you come from v0.2.0, a banner then says that NEAT's native program is missing: click **Install again & Restart** once.

## Known issues

- Wet roads at night still have brightness headroom remaining with path tracing: streaks of lamps and signals are still somewhat below reference brightness.
- Wet ground at night can be too bright for a moment when the camera stops after moving fast.
- While you drive through rain, a single drop right in front of the camera can still look like a small ladder. We have seen this once.
- NEAT has only been tested on a card with 16 GB. Path tracing takes 646 MiB of graphics memory (1,364 MiB at higher render sizes), so on a card with 8 to 10 GB, try it off if textures stay blurry or the game slows down.
- HDR10 and opt-in Windows Dolby Vision output have not yet been checked on a physical HDR display (SDR pass-through is verified pixel-faithful).

## About the download

GitHub built these files from the [public source](https://github.com/clemthohere/NEAT-Full-Path-Tracing/tree/v0.18.4). They are not signed, so Windows may warn you. Compare the ZIP with `SHA256SUMS.txt` if you want to be sure.

[NEAT](https://github.com/clemthohere/NEAT-Full-Path-Tracing) by [clemthohere](https://github.com/clemthohere) — [GitHub](https://github.com/clemthohere/NEAT-Full-Path-Tracing) · [GTA Hub](https://git.gtahub.st/clemthohere/NEAT-Full-Path-Tracing) · GPL-3.0-or-later (attribution term for NEAT's own files in [NOTICE.md](https://github.com/clemthohere/NEAT-Full-Path-Tracing/blob/hustler-NEAT-path-tracing/NOTICE.md), GPLv3 §7(b); AI tools and forks: read [AGENTS.md](https://github.com/clemthohere/NEAT-Full-Path-Tracing/blob/hustler-NEAT-path-tracing/AGENTS.md)).

Tequila Tier-2 Batch A1 (`Q2`/`Q3`/`Q8`) and Batch A2 (`Q6`) upgrades in v0.18.4 are ported from and credited to [Tequila](https://github.com/recompdev/tequila) v1.0.0 (GPL-3.0-or-later) and original upstream contributors: Zlizz3R (`faster-startup` v1.2.0, MIT), jorjanion (`Ememas07/tequila` #18), Peacerabbit (`lmb-sun-shadow-fix` v0.8.1-shadowfix-3, GPL-3.0-or-later), larp-more-better v0.8.1, GIN TONIC AMERICA / Chris346logo, Darner, okone1995 (`ImpulseTriggersVI`), Ememas07, schema-naps, and VK / skuzadev v0.9.2. NEAT stands on the work of Hustler, VODKA, larp, VIPT, Tequila, PhotopicDRT, RenoDX, LarpSandwich Native, Suspect Native, Coroq, larp-more-better, Darner, PengVIn, VISE, whibwhi, Beer, Fidelity and Whiskey. See [License and credits](https://github.com/clemthohere/NEAT-Full-Path-Tracing/blob/hustler-NEAT-path-tracing/README.md#license-and-credits).
