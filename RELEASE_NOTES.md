# NEAT v0.15.0 · Version 15: real-time path tracing on native Direct3D 12

The first download of the new NEAT. The compatibility layer of v0.2.0 is replaced by a **native Direct3D 12 renderer** based on Hustler, with **real-time path tracing** for global illumination, ambient occlusion, reflections, shadows, emissive light and volumetric haze.

**NVIDIA RTX only.** Bring your own legally obtained game files: none are included here.

## Highlights

- **Path tracing** at four levels (`light`, `normal`, `high`, `max`). It is off at first: switch it on with F10 or in the launcher. It brings multi-bounce global illumination, ReSTIR, path guiding, a world-space radiance cache, emissive importance sampling with MIS, layered BSDFs, light through glass, skin, leaves and fabric, and froxel volumetrics.
- **RTX hardware:** Shader Execution Reordering and Opacity Micromaps on RTX 40 and newer, and raw ray-traced shadows straight into DLSS Ray Reconstruction.
- **Native renderer:** Enhanced Barriers, async compute, bindless resources, mesh shaders, and pipelines compiled before play.
- **Weather:** rain, wet ground and puddles.
- **Launcher:** Trophies and Mods pages, a performance journal, setups you can share, the options of the native renderer, and full gamepad control.

The [README](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/blob/hustler-NEAT-path-tracing/README.md) explains each technique. The [changelog](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/blob/hustler-NEAT-path-tracing/CHANGELOG.md) has the full list.

## Speed

RTX 5080 Laptop at 2560 × 1440 with DLSS Performance and no Frame Generation, on a scripted drive along a city street without traffic (from the median frame time):

| | Noon | Rainy night |
| --- | ---: | ---: |
| Path tracing `normal` | 37.4 fps | 33.9 fps |
| Path tracing off | 47.1 fps | 46.2 fps |

Version 15 has not been measured at 4K yet.

## Install

1. Extract `neat-win64.zip` into a writable folder **outside** your game folder.
2. Start `neat-launcher.exe`, choose your game folder, and click **Install Missing**.
3. Click **Play**. NEAT first builds its program and shaders from your copy, which takes a few minutes.

**The first session stutters** on a new installation, because pipelines are compiled as they appear, path tracing can take some minutes to come on, and the first picture of the world can stand still for some minutes on a slower processor. That is the compiler at work, so let it finish. The second start compiles everything before play: allow 10 to 15 minutes with 16 processor cores and more with fewer. After that, starts are quick.

**You need** Windows 11 24H2 or newer, a processor with AVX2, 16 GB of RAM, an NVIDIA RTX card with a current driver and Resizable BAR on, about 20 GB of free storage for shaders, and a page file under Windows' control with room to grow.

**Updating from v0.2.0:** the launcher offers this version by itself. The old launcher does not know the native renderer and leaves it out, so after the update a banner says that NEAT's native program is missing. Click **Install again & Restart** once. Until then, Play starts the older layer without path tracing, which is also the way to stay if your PC does not meet the requirements above. Your settings and saves stay.

## Known issues

- With path tracing: small tiled rooms are too bright in dark corners, reflections of lamps on wet asphalt are too weak, a thin bright line can appear where wall and ceiling meet by day, and distant fog is up to 18 % too bright at noon or too dark at dawn.
- Without path tracing: thin letters on distant signs can flicker in rain at night.
- HDR has not been checked on an HDR display, and NEAT has only been tested on a card with 16 GB.

## About the download

GitHub built these files from the [public source](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/tree/v0.15.0). They are not signed, so Windows may warn you. Compare the ZIP with `SHA256SUMS.txt` if you want to be sure.

NEAT stands on the work of Hustler, VODKA, larp, VIPT, Tequila, larp-more-better, Darner, VISE, whibwhi, Beer, Fidelity and Whiskey. See [License and credits](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/blob/hustler-NEAT-path-tracing/README.md#license-and-credits).
