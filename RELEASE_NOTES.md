# NEAT v0.18.5 · Version 18.5: Crisp Lamp & Contact Shadows, Backlit Curtains, Water Reflections, Firefly-Free Night Water & Faster Ray Programs

A release on top of [version 18.4](https://github.com/clemthohere/NEAT-Full-Path-Tracing/releases/tag/v0.18.4), whose notes say what else is new. If something goes wrong, [version 18.4](https://github.com/clemthohere/NEAT-Full-Path-Tracing/releases/tag/v0.18.4) stays available.

**NVIDIA RTX only.** Bring your own legally obtained game files: none are included here.

## What is better

- **Crisp lamp shadows & tight contact shadows:** each lamp casts shadows using the game's dedicated shadow radius (`shadowSize`) instead of its brightness radius, and shadows begin right where objects meet tables, walls, and floors (`startOf`, `fromFloor`), eliminating thin bright gaps and baseboard rims.
- **Whole-tube specular & full light beside lamps:** metal and chrome beside light tubes shine continuously along the whole tube (`alongTube`, `onThisLamp`), and walls right beside lamps or light tubes receive full, even light (`gClose = 1e-4`) without 8×8 tile stepping.
- **Silky backlit curtains & shades:** curtains, blinds, and plants beside lamps or light tubes are lit as a whole (no 8-px blockiness) and transmit each lamp's light as authored (`sendsThrough`).
- **Cleaner mirrors & firefly-free dark night water:** wet floors, cars, and windows reflect sea, rivers, and pools (`gSea`) with accurate per-instance colours and hair in reflections, without relief black dots or dark horizon bands; dark night water suppresses lone bright firefly dots (`LIT` + wave-crest guard).
- **Faster path-tracing ray programs (+1.1 to +3.8 fps):** sky misses skip unused hit records (`loadHit`, `startOfRay`), `cellsFind` and `hints` reduce per wave (`WaveActiveCountBits`/`WaveActiveSum` with uniform early-exit), `inOrder` builds its prefix sum in one wave, `weigh` skips highlights on tubes behind the surface, and `glow` reuses the record header read by `albedo`.
- Builds on [version 18.4](https://github.com/clemthohere/NEAT-Full-Path-Tracing/releases/tag/v0.18.4)'s faster startup, DLSS-G camera-cut continuity, full-res sun shadows, and DualSense/Xbox input & impulse triggers, plus [version 18.3](https://github.com/clemthohere/NEAT-Full-Path-Tracing/releases/tag/v0.18.3)'s 3D trees, smooth LOD/mip-fade anti-pop-in overhaul, and RenoDX.4 PhotopicDRT HDR.

Verified across all 11 WARP path-tracing reference scenes (200–300 `truth` samples, zero stalls, zero NaNs), Windows CI (`1,102/1,102` tests + `155/155` launcher), and our RTX 5080 Laptop test PC across an 8-shot static + 4-shot 0.5 s in-motion 1440p shipping-path suite (daylight streets, portraits, sunlit motel & bath, backlit night curtains, wall/tube shadows, dark night river, rainy wet night, active camera fly/pan, and walking character) and 1440p noon 72 km/h drive benchmarks (**36.7 fps** avg / **37.2 fps** median, **39.3–39.9 fps** still, `9.3 ms` PT GPU, `12,361 MB` Max VRAM, **0 MiB** WDDM demoted — `+1.1 fps` avg / `+2.0 fps` med faster than version 18.4) with **0** errors, **0** D3D12/TDR faults, **0** motion trails/artifacts, and clean shutdown.

## Install

1. Extract `neat-win64.zip` into a writable folder **outside** your game folder.
2. Start `neat-launcher.exe`, choose your game folder, and click **Install Missing**.
3. Click **Play**. NEAT first builds its program and shaders from your copy, which takes a few minutes.

**The first session is slow and stutters** on a new installation, because pipelines are compiled as they appear. The screen stays black, with a loading circle that can stand still: about four minutes on our test PC with 16 processor cores, longer with fewer. That is the compiler at work, so let it finish. Path tracing is on as soon as the world is there. The second start compiles everything before play: allow 10 to 15 minutes with 16 processor cores and more with fewer. After that, starts are quick.

**You need** Windows 11 24H2 or newer, a processor with AVX2, 16 GB of RAM, an NVIDIA RTX card with a current driver and Resizable BAR on, about 20 GB of free storage for shaders, and a page file under Windows' control with room to grow.

**Updating:** the launcher offers this version by itself, and your settings and saves stay. Upgrading from v0.18.4 requires **no** shader-pack rebuild (all 200 updated path-tracing shaders are embedded directly in `hustler_game.dll`, and your existing `render.pack` and pipeline cache are reused directly). If you come from v0.2.0, a banner then says that NEAT's native program is missing: click **Install again & Restart** once.

## Known issues

- Wet roads at night still have brightness headroom remaining with path tracing: streaks of lamps and signals are still somewhat below reference brightness.
- Wet ground at night can be too bright for a moment when the camera stops after moving fast.
- While you drive through rain, a single drop right in front of the camera can still look like a small ladder. We have seen this once.
- NEAT has only been tested on a card with 16 GB. Path tracing takes 646 MiB of graphics memory (1,364 MiB at higher render sizes), so on a card with 8 to 10 GB, try it off if textures stay blurry or the game slows down.
- HDR10 and opt-in Windows Dolby Vision output have not yet been checked on a physical HDR display (SDR pass-through is verified pixel-faithful).

## About the download

GitHub built these files from the [public source](https://github.com/clemthohere/NEAT-Full-Path-Tracing/tree/v0.18.5). They are not signed, so Windows may warn you. Compare the ZIP with `SHA256SUMS.txt` if you want to be sure.

[NEAT](https://github.com/clemthohere/NEAT-Full-Path-Tracing) by [clemthohere](https://github.com/clemthohere) — [GitHub](https://github.com/clemthohere/NEAT-Full-Path-Tracing) · [GTA Hub](https://git.gtahub.st/clemthohere/NEAT-Full-Path-Tracing) · GPL-3.0-or-later (attribution term for NEAT's own files in [NOTICE.md](https://github.com/clemthohere/NEAT-Full-Path-Tracing/blob/hustler-NEAT-path-tracing/NOTICE.md), GPLv3 §7(b); AI tools and forks: read [AGENTS.md](https://github.com/clemthohere/NEAT-Full-Path-Tracing/blob/hustler-NEAT-path-tracing/AGENTS.md)).

Path-tracing lighting, reflection, shadow, and shader-optimization upgrades in v0.18.5 draw partly on [VIPT](https://github.com/noasden/VIPT) 0.4.2 by noasden (GPL-3.0-or-later), including shader optimizations from VIPT #12 by tikD1337. NEAT stands on the work of Hustler, VODKA, larp, VIPT, Tequila, PhotopicDRT, RenoDX, LarpSandwich Native, Suspect Native, Coroq, larp-more-better, Darner, PengVIn, VISE, whibwhi, Beer, Fidelity and Whiskey. See [License and credits](https://github.com/clemthohere/NEAT-Full-Path-Tracing/blob/hustler-NEAT-path-tracing/README.md#license-and-credits).
