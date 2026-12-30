# NEAT v0.17.6 · Version 17.6: rich shadowed leather, chromatic curtain bounce, and warm lampshade rim light

A release on top of [version 17.5](https://github.com/clemthohere/NEAT-Full-Path-Tracing/releases/tag/v0.17.5), whose notes say what else is new. If something goes wrong, [version 17.5](https://github.com/clemthohere/NEAT-Full-Path-Tracing/releases/tag/v0.17.5) stays available.

**NVIDIA RTX only.** Bring your own legally obtained game files: none are included here.

## What is better

- **Natural shadowed dark leather and two-layer clothing:** honors velvet sheen and coated clothing top layers on characters with tighter fold self-occlusion, eliminating the chalky metallic blue-white specular washout on shadowed dark leather while keeping eyes, skin, hair, and wet mirrors untouched.
- **Chromatic curtain bounce and safe air-gap translucency:** preserves full RGB cloth transmission tint so sunlit colored curtains cast true colored indirect bounce onto nearby walls, while keeping solid architectural walls and ceiling cavities 100% opaque with zero light leaks.
- **Cleaner translucent lampshade rim lighting:** prevents close bulbs from being clipped near lampshade rims for smooth, warm translucent glow.
- Builds on [version 17.5](https://github.com/clemthohere/NEAT-Full-Path-Tracing/releases/tag/v0.17.5)'s strand-lit hair, truer sunlit room bounce, crisp fabric weave, and grounded wet-road crevices.

Verified on our RTX 5080 Laptop test PC with clean captures across day, night, wet roads, sunlit interiors, and close-up characters with no crashes.

## Install

1. Extract `neat-win64.zip` into a writable folder **outside** your game folder.
2. Start `neat-launcher.exe`, choose your game folder, and click **Install Missing**.
3. Click **Play**. NEAT first builds its program and shaders from your copy, which takes a few minutes.

**The first session is slow and stutters** on a new installation, because pipelines are compiled as they appear. The screen stays black, with a loading circle that can stand still: about four minutes on our test PC with 16 processor cores, longer with fewer. That is the compiler at work, so let it finish. Path tracing is on as soon as the world is there. The second start compiles everything before play: allow 10 to 15 minutes with 16 processor cores and more with fewer. After that, starts are quick.

**You need** Windows 11 24H2 or newer, a processor with AVX2, 16 GB of RAM, an NVIDIA RTX card with a current driver and Resizable BAR on, about 20 GB of free storage for shaders, and a page file under Windows' control with room to grow.

**Updating:** the launcher offers this version by itself, and your settings and saves stay. If you come from version 16 or older, the first start compiles the changed programs of path tracing once: expect a few minutes. If you come from v0.2.0, a banner then says that NEAT's native program is missing: click **Install again & Restart** once.

## Known issues

- Wet roads at night still have brightness headroom remaining with path tracing: streaks of lamps and signals are still somewhat below reference brightness.
- Wet ground at night can be too bright for a moment when the camera stops after moving fast.
- While you drive through rain, a single drop right in front of the camera can still look like a small ladder. We have seen this once.
- NEAT has only been tested on a card with 16 GB. Path tracing takes 646 MiB of graphics memory (1,364 MiB at higher render sizes), so on a card with 8 to 10 GB, try it off if textures stay blurry or the game slows down.
- HDR has not been checked on an HDR display.

## About the download

GitHub built these files from the [public source](https://github.com/clemthohere/NEAT-Full-Path-Tracing/tree/v0.17.6). They are not signed, so Windows may warn you. Compare the ZIP with `SHA256SUMS.txt` if you want to be sure.

[NEAT](https://github.com/clemthohere/NEAT-Full-Path-Tracing) by [clemthohere](https://github.com/clemthohere) — [GitHub](https://github.com/clemthohere/NEAT-Full-Path-Tracing) · [GTA Hub](https://git.gtahub.st/clemthohere/NEAT-Full-Path-Tracing) · GPL-3.0-or-later (attribution term for NEAT's own files in [NOTICE.md](https://github.com/clemthohere/NEAT-Full-Path-Tracing/blob/hustler-NEAT-path-tracing/NOTICE.md), GPLv3 §7(b); AI tools and forks: read [AGENTS.md](https://github.com/clemthohere/NEAT-Full-Path-Tracing/blob/hustler-NEAT-path-tracing/AGENTS.md)).

NEAT stands on the work of Hustler, VODKA, larp, VIPT, Tequila, larp-more-better, Darner, VISE, whibwhi, Beer, Fidelity and Whiskey. See [License and credits](https://github.com/clemthohere/NEAT-Full-Path-Tracing/blob/hustler-NEAT-path-tracing/README.md#license-and-credits).
