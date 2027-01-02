# NEAT v0.18.6 · Version 18.6: Ultrawide, Native Mod Compat & Launcher QoL, RTX 50 Breaking-Glass TDR Guard, Tequila v1.1.0 Hotfixes & World Visual Polish

A release on top of [version 18.5](https://github.com/clemthohere/NEAT-Full-Path-Tracing/releases/tag/v0.18.5), whose notes say what else is new. If something goes wrong, [version 18.5](https://github.com/clemthohere/NEAT-Full-Path-Tracing/releases/tag/v0.18.5) stays available.

**NVIDIA RTX only.** Bring your own legally obtained game files: none are included here.

## What is better

- **Ultrawide & custom resolutions (`Q1`):** full ultrawide (`>16:9`) HUD, menus, cutscenes, scopes, and mini-games (`larp-wide`, 13 ultrawide-only shader rules with exact identity no-op at 16:9), HUD placement options, 26 resolution presets including `3840×1200`, and custom even `W×H` resolutions.
- **Native mod compatibility suite & Launcher QoL (`Q9`/`Q11`):** native mod compatibility layer (original title `SizeOfImage` retention, title-watch, late plugins, TrueKeys, GameInput shim, Opus subtitle hook), `Ctrl+K` accent-folded ranked settings search, 1-click anonymized bug-report zip bundler, `LARP_DISPLAY` monitor selector, non-blocking Resizable BAR guidance, `--play` desktop shortcut creator, and hardened GitHub version rollback.
- **RTX 50 breaking-glass TDR guard & engine crash guards (`N1`):** automatically skips the breaking-glass pass on RTX 50 GPUs to prevent TDR hangs (`LARP_BROKEN_GLASS=1` overrides), doubles the engine record pool to 40,000 (`record_room`, `release_lists`), guards `s_ff1_i32_b32` count-zero (`FIRST_BITS_OF_NOTHING`), and adds `vehcontacts`, `junctionguard`, `wheelguard`, `aim_selection`, `job_room`, and `saves` crash guards.
- **10 Tequila `v1.1.0` hotfixes:** fixes mip-fade / `texture_distance`, one-shot pipeline wait (`LARP_PC_NO_DROP_ONCE`), RenoDX.4 LUT & HDR constants, 4-slot FG copy ring / 15-FPS lock / RTX 50 MFG tick hold, VRAM governor / `files_card`, `view_guard` / `PART` + `PED_FIELD_AT` crash guards, `pipelines.bin` antivirus fallback, Faster Startup camera flight, and DualSense phone / KBM shooting range / TrueKeys-gated `scopelook` / first-person chord polish.
- **World visual polish (`N6`), 14 PT-active game shaders (`N12`) & diagnostics (`N13`):** 64-frame `long_noise` dither, 850 m distant `street_lamps`, frame-rate-independent shallow water (`water_step`), `drawn_steps` anti-flicker, negative-bloom clamp replacements (eliminating black bloom squares), smooth rain dry-edge blend, 14 PT-active game shader fixes (`untraced_rays_opt` reflection/water-blur patches, `07c93bfb77fecebb` compute wave-counter fix, negative-bloom clamps, and `FIRST_BITS_OF_NOTHING`), plus zero-overhead diagnostics (7-site watchdog stack dumps and opt-in `LARP_PC_HITCH_CHAIN`, `LARP_UPDATE_PROFILE`, `LARP_PC_SUBMIT_WARM`).
- Builds on [version 18.5](https://github.com/clemthohere/NEAT-Full-Path-Tracing/releases/tag/v0.18.5)'s crisp lamp & contact shadows, backlit curtains, whole-tube specular, water reflections, firefly-free night water, and faster ray programs, plus [version 18.4](https://github.com/clemthohere/NEAT-Full-Path-Tracing/releases/tag/v0.18.4)'s faster startup, DLSS-G continuity, full-res sun shadows, and DualSense/Xbox haptics.

Verified across Windows CI (`1,268/1,268` tests + `166/166` launcher + `programs`) and our RTX 5080 Laptop test PC across an 8-shot static + 4-shot 0.5 s in-motion 1440p shipping-path suite (daylight streets, portraits, sunlit motel & bath, backlit night curtains, wall/tube shadows, dark night river, rainy wet night, active camera fly/pan, and walking character) and 1440p noon 72 km/h drive benchmark (**35.7 fps** avg / **36.0 fps** median, **38.3 fps** still, **all-time best 1% low 27.5 fps** [`p99 36.3 ms`, `max 48.9 ms`], **9.2 ms** PT GPU, **26,452 MiB** Peak Private Commit [**-2.3 GiB** vs version 18.5], `12,430 MB` Max VRAM, **0 MiB** WDDM demoted) with **0** errors, **0** D3D12/TDR faults, **0** motion trails/artifacts, and clean shutdown.

## Install

1. Extract `neat-win64.zip` into a writable folder **outside** your game folder.
2. Start `neat-launcher.exe`, choose your game folder, and click **Install Missing**.
3. Click **Play**. NEAT first builds its program and shaders from your copy, which takes a few minutes.

**The first session is slow and stutters** on a new installation, because pipelines are compiled as they appear. The screen stays black, with a loading circle that can stand still: about four minutes on our test PC with 16 processor cores, longer with fewer. That is the compiler at work, so let it finish. Path tracing is on as soon as the world is there. The second start compiles everything before play: allow 10 to 15 minutes with 16 processor cores and more with fewer. After that, starts are quick.

**You need** Windows 11 24H2 or newer, a processor with AVX2, 16 GB of RAM, an NVIDIA RTX card with a current driver and Resizable BAR on, about 20 GB of free storage for shaders, and a page file under Windows' control with room to grow.

**Updating:** the launcher offers this version by itself, and your settings and saves stay. Because v0.18.6 updates shader replacements and ultrawide/Tequila v1.1.0 shader rules, NEAT automatically refreshes `render.pack` once on your first launch after updating from v0.18.5. If you come from v0.2.0, a banner then says that NEAT's native program is missing: click **Install again & Restart** once.

## Known issues

- Wet roads at night still have brightness headroom remaining with path tracing: streaks of lamps and signals are still somewhat below reference brightness.
- Wet ground at night can be too bright for a moment when the camera stops after moving fast.
- While you drive through rain, a single drop right in front of the camera can still look like a small ladder. We have seen this once.
- NEAT has only been tested on a card with 16 GB. Path tracing takes 646 MiB of graphics memory (1,364 MiB at higher render sizes), so on a card with 8 to 10 GB, try it off if textures stay blurry or the game slows down.
- HDR10 and opt-in Windows Dolby Vision output have not yet been checked on a physical HDR display (SDR pass-through is verified pixel-faithful).

## About the download

GitHub built these files from the [public source](https://github.com/clemthohere/NEAT-Full-Path-Tracing/tree/v0.18.6). They are not signed, so Windows may warn you. Compare the ZIP with `SHA256SUMS.txt` if you want to be sure.

[NEAT](https://github.com/clemthohere/NEAT-Full-Path-Tracing) by [clemthohere](https://github.com/clemthohere) — [GitHub](https://github.com/clemthohere/NEAT-Full-Path-Tracing) · [GTA Hub](https://git.gtahub.st/clemthohere/NEAT-Full-Path-Tracing) · GPL-3.0-or-later (attribution term for NEAT's own files in [NOTICE.md](https://github.com/clemthohere/NEAT-Full-Path-Tracing/blob/hustler-NEAT-path-tracing/NOTICE.md), GPLv3 §7(b); AI tools and forks: read [AGENTS.md](https://github.com/clemthohere/NEAT-Full-Path-Tracing/blob/hustler-NEAT-path-tracing/AGENTS.md)).

Ultrawide, native mod compatibility, launcher QoL, RTX 50 safety/crash guards, world polish, shader fixes, and diagnostics in v0.18.6 are ported from [Tequila](https://github.com/recompdev/tequila) v1.0.0 / v1.1.0 (GPL-3.0-or-later) with upstream credits preserved: UnknownSafe, sikrohytv125, EngineHook, Rum, Suspect Native, Darner, crsN, PsyX84, ka1qux, Zlizz3R (`faster-startup` v1.2.5, MIT), PengVIn, Coroq, LarpSandwich Native (MochaMishu), FiveNine, TibixDev, iceboerg00, r3d, Ranyery Coutinho, Marc Mas, Ememas07, Kole, albiiced, and contributors. NEAT stands on the work of Hustler, VODKA, larp, VIPT, Tequila, PhotopicDRT, RenoDX, LarpSandwich Native, Suspect Native, Coroq, larp-more-better, Darner, PengVIn, VISE, whibwhi, Beer, Fidelity and Whiskey. See [License and credits](https://github.com/clemthohere/NEAT-Full-Path-Tracing/blob/hustler-NEAT-path-tracing/README.md#license-and-credits).
