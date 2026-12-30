# NEAT v0.17.8 · Version 17.8: vehicle wear & clearcoat reflections, distant night lamps, dull skin specular smoothing, and zenith sky openness

A release on top of [version 17.7](https://github.com/clemthohere/NEAT-Full-Path-Tracing/releases/tag/v0.17.7), whose notes say what else is new. If something goes wrong, [version 17.7](https://github.com/clemthohere/NEAT-Full-Path-Tracing/releases/tag/v0.17.7) stays available.

**NVIDIA RTX only.** Bring your own legally obtained game files: none are included here.

## What is better

- **Vehicle dirt, mud, wear, rust, and 3-coat clearcoat reflections:** reflections now carry vehicle dirt, mud, wear, rust, and three-coat clearcoat roughness alongside energy-conserving GGX VNDF clearcoat bounce, keeping glossy and weathered vehicles rich, crisp, and firefly-free.
- **Distant night lamps and crisp storefront glass:** distant and off-screen night lamps stay lit and stably reflected down wet streets without popping, paired with lamp identity fingerprinting, seamless window-behind-lamp continuity, and crisper near-mirror reflections across storefront glass and chrome.
- **Zenith sky-openness interior GI and cache robustness:** zenith sky-openness indoor detection and stronger radiance-cache cell fallbacks bring tiled bathroom indirect bounce to `1.01×` of 320-frame path-traced truth, keep dark unlit rooms cleaner and darker, and maintain zero ceiling leaks.
- **Zero-ghosting matte skin and clothing specular smoothing:** smooths specular grain on daytime skin and matte fabrics while keeping wet eyes, metal hardware, and backlit hair strands razor-sharp with zero motion ghosting.
- **Cleaner curved shadows and grazing terrain contact:** lifts curved shadow-terminator banding on vehicle panels and cleans up grazing terrain shadow seams.
- Builds on [version 17.7](https://github.com/clemthohere/NEAT-Full-Path-Tracing/releases/tag/v0.17.7)'s interior GI truth, wet dark clothing balance, moving-NPC shadow stability, and wet-night lamp mist.

Verified on our RTX 5080 Laptop test PC across 15 shipping-path captures (2560 × 1440, path tracing `normal`, DLSS Performance + Ray Reconstruction, no Frame Generation) covering day, night, wet daylight, wet rainy roads, storefront glass, sunlit and dark interiors, moving characters, and reference-truth checks with zero crashes.

## Install

1. Extract `neat-win64.zip` into a writable folder **outside** your game folder.
2. Start `neat-launcher.exe`, choose your game folder, and click **Install Missing**.
3. Click **Play**. NEAT first builds its program and shaders from your copy, which takes a few minutes.

**The first session is slow and stutters** on a new installation, because pipelines are compiled as they appear. The screen stays black, with a loading circle that can stand still: about four minutes on our test PC with 16 processor cores, longer with fewer. That is the compiler at work, so let it finish. Path tracing is on as soon as the world is there. The second start compiles everything before play: allow 10 to 15 minutes with 16 processor cores and more with fewer. After that, starts are quick.

**You need** Windows 11 24H2 or newer, a processor with AVX2, 16 GB of RAM, an NVIDIA RTX card with a current driver and Resizable BAR on, about 20 GB of free storage for shaders, and a page file under Windows' control with room to grow.

**Updating:** the launcher offers this version by itself, and your settings and saves stay. If you come from version 16 or older, the first start compiles the changed programs of path tracing once: expect a few minutes. If you come from v0.2.0, a banner then says that NEAT's native program is missing: click **Install again & Restart** once.

## Known issues

- Thin street-sign posts do not yet cast direct sun shadows on their own (planned for a follow-up update).
- Wet roads at night still have brightness headroom remaining with path tracing: streaks of lamps and signals are still somewhat below reference brightness.
- Wet ground at night can be too bright for a moment when the camera stops after moving fast.
- While you drive through rain, a single drop right in front of the camera can still look like a small ladder. We have seen this once.
- NEAT has only been tested on a card with 16 GB. Path tracing takes 646 MiB of graphics memory (1,364 MiB at higher render sizes), so on a card with 8 to 10 GB, try it off if textures stay blurry or the game slows down.
- HDR has not been checked on an HDR display.

## About the download

GitHub built these files from the [public source](https://github.com/clemthohere/NEAT-Full-Path-Tracing/tree/v0.17.8). They are not signed, so Windows may warn you. Compare the ZIP with `SHA256SUMS.txt` if you want to be sure.

[NEAT](https://github.com/clemthohere/NEAT-Full-Path-Tracing) by [clemthohere](https://github.com/clemthohere) — [GitHub](https://github.com/clemthohere/NEAT-Full-Path-Tracing) · [GTA Hub](https://git.gtahub.st/clemthohere/NEAT-Full-Path-Tracing) · GPL-3.0-or-later (attribution term for NEAT's own files in [NOTICE.md](https://github.com/clemthohere/NEAT-Full-Path-Tracing/blob/hustler-NEAT-path-tracing/NOTICE.md), GPLv3 §7(b); AI tools and forks: read [AGENTS.md](https://github.com/clemthohere/NEAT-Full-Path-Tracing/blob/hustler-NEAT-path-tracing/AGENTS.md)).

Wave-3 path-tracing adaptations in v0.17.8 are credited to [VIPT](https://github.com/noasden/VIPT) 0.3.4 / 0.4.0 by noasden (GPL-3.0-or-later). NEAT stands on the work of Hustler, VODKA, larp, VIPT, Tequila, larp-more-better, Darner, VISE, whibwhi, Beer, Fidelity and Whiskey. See [License and credits](https://github.com/clemthohere/NEAT-Full-Path-Tracing/blob/hustler-NEAT-path-tracing/README.md#license-and-credits).
