# Plan: path traced light like a photo

Written on 1 January 2027 from NEAT's code on branch `hustler-vipt-042` and from the measurements in [PC_RENDER.md](PC_RENDER.md). Nothing of it is built yet.

Goal: a picture that holds up beside a photo. Graphics come first and speed second, as decided for path tracing. Only NVIDIA RTX cards count. No frame generation.

**What is known and what is not.** "Today" was read in the code or measured before. "Budget" is the most a step may cost, a limit and not a measurement. Where something
still has to be found out on a card, the step says so.

## Order of work

The numbers are those of the list this plan was asked for. The order differs, because skin and hair need the sun's light to be ours first.

| Turn | Point | Needs | Mostly | Size | Budget at `normal` | Memory |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | [0 Ground work](#0-ground-work) | nothing | cloud, one run | small | 0 ms in play | 0 |
| 2 | [3 Direct sun](#3-direct-sun) | 0 | cloud | medium | 0.3 ms | 0 |
| 3 | [1 Skin](#1-skin) | 3 | cloud | large | 0.8 ms with a face near | 16 MiB |
| 4 | [2 Hair](#2-hair) | 3 | half and half | large | 1.0 ms with a face near | 256 MiB |
| 5 | [4 Reflected world](#4-reflected-world) | 0, 2 for hair | half and half | large | 0.6 ms | 200 MiB |
| 6 | [5 Fog](#5-fog) | 0 | cloud | medium | 0.5 ms in fog | 30 MiB |
| 7 | [6 Glass and water](#6-glass-and-water) | 3 | cloud | medium | 0.6 ms with either in view | 24 MiB |
| beside | [7 Materials](#7-materials) | 0 | cloud | medium | 0.2 ms | 0 |
| beside | [8 Light changes](#8-light-changes) | 0 | cloud | medium | 0.2 ms | 2 MiB |

7 and 8 touch other files than the rest, so they can go on at the same time. Path tracing takes 9.1 ms of a 28.1 ms frame today (version 0.18.3, 1440p, DLSS Performance,
RTX 5080 Laptop). Not all budgets fall due at once: a close face in fog beside water is rare. If all of `normal` grows by more than 3 ms in the usual drive, the dearer half
of a step goes to `high` and `ultra`.

## Rules for every point

1. **Measure first.** The reference (`truth.hlsl`) or the lab gets the new effect before the normal way does, so there is a number to reach.
2. **One switch each**, `set path_<name> off` in a scene, in `PARTS` of `paths.rs`. Off has to give the picture of before, bit for bit.
3. **Cloud first**: lab scene, all 200 programs compiled, `made.txt`, the path tests. Then one short run on the test PC with an F6 capture that somebody looks at.
4. **One release for each point**, as soon as its "Done when" holds. Nothing waits for the next point.
5. **Mind the software card.** Its compiler fails on large programs, so new work gets programs of its own, or shares a ray (`lookOn`), and does not go into `shade` or `truth` as one more block.
6. **Licences.** NVIDIA's character, light cache and denoising kits are under NVIDIA's own licence: no code from them. Methods are written anew from papers. The headers of NVAPI are MIT and may be used.

## 0 Ground work

1. **Finish what is there.** Run `hustler-vipt-042` on the test PC (kitchen with a light tube, curtain, face by lamplight, dark bay, rain at night) and merge it. The plan builds on its
   `startOf`, `onThisLamp` and `lampGives`.
2. **A program that compares the rays' world with the picture** (`compare`, new, `shaders/paths/compare.hlsl`). One ray goes through the middle of each pixel. For each material number it
   adds up: pixels, how many have nothing in the rays' world within 3 cm of the picture's depth, and how far colour, normal, metal and roughness are off.
   The log line `path tracing: compared` names the 16 worst. It runs only when a scene asks (`set path_compare on`). Points 4 and 7 work down its list.
3. **Lab scenes** beside the kitchen: `face` (the made-up head), `strands` (the same with 28,800 hairs), `pool`, `bottle`, `fogroom`, and `switch`, a lamp that goes off at a given frame.
4. **A fixed set of pictures** on the card, `docs/scenes/photo-set.txt`: noon street, late sun, overcast, face in the sun, face by a lamp, black and fair hair against light, room by day, bath, wet
   street at night, fog at dawn, pool, drive at 72 km/h. Same places, same hours, each with the reference's numbers. This is the baseline table that every point is held against.

**Done when** the twelve baseline pictures and their numbers exist and `compare` has named the worst materials.

## 3 Direct sun

**Today.** The sun's shadows are traced by the engine's own rays, 2 to 16 a pixel, and are good. Its light on what is seen is the engine's shading: `add_sun` in
`native/shaders/replace/tiled_lighting.hlsli`. Three things in there keep it from looking like a photo:

- The highlight comes from one point of the sun's disc, the one nearest to the mirrored ray. On smooth curved metal and wet ground its shape and edge are wrong.
- Under clouds it mixes in the sky's light from the sun's side (seven slices of harmonics). Our rays bring the sky's light already, so part of it may count twice.
- In some tiles the shadow is the mean of 12 pixels up to 4 pixels away, which softens fine shade.

**Steps**

1. Reference: in `truth.hlsl`, `sunOn` beside `lampsOn`. It takes a random spot on the disc (`sunRecords`, `sunDisc`) and uses the same layers (`mirrorsOf`, `lampGives`). Measure how much the
   engine's sun differs on matte, gloss, varnish and water, clear and overcast. This number decides how much the next steps are worth.
2. Take the engine's sun out. All lighting tiles are drawn with one vertex program (`TILES` in `edges.rs`), and the sun's strength comes from one buffer (register `t8`, table 0, entry 29).
   While ours is on they get a buffer of zeros there, as `edges.rs` does for the rim on people. Two leftovers need care: the harmonics term does not use that buffer, so it is cut in
   the hand-written classes and through the constants for the translated ones; and `ground_light`, the sun thrown up by water, uses it too and moves to point 6.
3. Put ours in. New entry `sunGives` in `stages.hlsl` beside `lampsGive`. The sun is a round lamp without end: direction, angular size, colour after air and clouds (`cloudAt`). It uses
   `inside` and `shine`, so the highlight has the disc's size on each layer. Shadow: the engine's raw one. Light from behind leaves and cloth by `throughOf`.
4. People: the sun goes to skin without the skin's colour, as the lamps' light does now, so the scattering treats all light alike. Hair gets the
   sun by the fit that its lamps have now (`people.hlsli`), until point 2.
5. Contact: where the engine's shadow rays start too high, the first 5 cm are looked up in the picture's depth (`intoSeen`), as for lamps.
6. Ray Reconstruction: the sun's highlight goes into the mirrored signal with its distance, so that it stays sharp in motion.

**Tests.** Lab: a matte wall, a steel ball, a wet road. Card: noon, late sun, overcast, drive. **Done when** matte walls at clear noon keep their brightness within 2 %, each of the 48 parts of the
picture has 0.97 to 1.03 of the reference, and overcast streets show no light that the reference lacks. **Risk**: translated lighting classes that read the sun elsewhere. Step 2 logs every class
drawn while ours is on, and a class that is not known keeps the engine's sun. **Switch**: `path_sun`.

## 1 Skin

**Today.** Light on skin goes to the engine without the skin's colour and through its scattering, a blur on the screen. Thin parts, such as ears, let light through (`flesh`). In low sun the lab's
head has in red, green and blue: in the eye socket .250 .161 .153 where .398 .214 .158 is exact, under the nose .123 .094 .104 where .164 .098 .087 is exact. So 63 % of the red there, and 75 %.
The known causes: half is light ways that find the lit skin beside them too seldom, a third is how `skin` lays light into folds, a seventh is the bound on single finds.

**Steps**

1. **Find lit skin on purpose.** For each skin pixel near the camera, one way in two goes to a spot within 3 cm that the last picture shows as bright skin, chosen from a small list for each
   tile of 8 pixels, and is weighed by its chance (`intoThem`, `fromThem`). This is the largest share of what is missing.
2. **Folds.** `skin` lays light out by how deep a fold is, and does not know that its lit side shines on the other. It gets the direction that `leansAt` already keeps: the side a fold's light comes
   from is taken at full weight, the rest by the measure as now.
3. **Path traced scattering.** New entry `under` in `people.hlsl`:
   - pick a distance by the Christensen and Burley profile with the lengths `flesh` uses, and an axis (half along the normal, a quarter along each side);
   - find the skin there: first in the picture's depth, within 5 cm, else by a short ray through the body (`OF_PEOPLE`);
   - take the light that falls there: sun, lamps and bounced light are all ours after point 3. What the picture shows costs no ray;
   - weigh by profile over chance and give it on. The engine's blur is switched off for these pixels, or light would spread twice. Which program that blur is has to be found first
     (`LARP_PC_RENDER_LOOK` on a face), and how it is told to do nothing: by its constants, as `mirror_leaves.rs` does.
4. **Single scattering** for ears, nostrils, lips and fingers against the light: one step inside by the medium's free path, one ray out. The main pass of NVIDIA's own version (2025) takes 2.4 ms on
   an RTX 5090 at 1080p, so ours is for faces nearer than 4 m, every other pixel a frame.
5. **Highlights**: two lobes instead of one, a sharp oily one and a wide one, with the roughness widened by the pores that are smaller than a pixel. Eyes and wet lips keep their own film.
6. Reuse between neighbours (the ReSTIR method for scattering of 2024) only if step 3 is too noisy. People keep nothing from frame to frame today, so that is a larger change.

**Tests.** `face` in low sun, at noon, in a room, by one lamp and by two, against light followed step by step through the medium. Card: the two faces of the fixed set, from 0.5, 1, 3 and 10 m.
**Done when** eye socket, nose and lip have 0.9 to 1.1 of each exact colour, the relief of pores is no weaker than now (0.83 in low sun), and noise stays below 0.20 a frame. **Risk**: the rays' body lies up to 1 cm beside the drawn
one, so the picture's depth has the first say within 5 cm. **Switches**: `path_skin_finds`, `path_under`.

## 2 Hair

**Today.** Our rays know hair only as a closed shell around the head. How much hair light passes is guessed: six looks into the picture for the first 4 cm, then 400 hairs a metre. The sun on hair is the
engine's, with bands. Against the lab's 28,800 strands the outline has 0.45 to 0.9 of its light, black hair 0.84 to 0.95 in all, brown hair 0.76 to 0.95.

**What helps: the engine draws real strands, and their points can be read.** From its strand program (`b6df66af105d8b2d`), to be confirmed on the card:

| Where | What |
| --- | --- |
| a head's record, 336 bytes | +84 how many points a strand has, one number for near and one for far; +88 which instance; +96, +100, +104 the bounds as half floats; +108 first point; +124 and +128 the same for further sets, of which the far one is used |
| a point, 16 bytes | its place as three 16-bit parts of the bounds; a half float in the last word, which is 0 at the end of strands that are not drawn. Whether that is the thickness is open |
| the instance's record, 176 bytes | its matrix at +48 |

**Steps**

1. On the card, one capture with `LARP_PC_RENDER_LOOK` on those programs: heads, strands and points in a crowd and from near. Log line `hair:` with these counts.
2. **Strands for the rays**: new `shaders/hair_points.hlsl` turns the points into places and radii each frame, and new `render/strands.rs` builds them.
   - On RTX 50 cards: linear swept spheres through NVAPI (`NVAPI_D3D12_RAYTRACING_GEOMETRY_TYPE_LSS_EX`, two points in a row form a piece). NVIDIA measures 22 % less time and 28 % less memory with them than with crossed strips.
   - On RTX 20 to 40 cards: crossed flat strips of triangles.
   - Nearest four heads within 6 m, every second strand from 3 m on, each twice as thick. Updated each frame, built anew one head a frame. Never more than 256 MiB.
3. **A structure of its own** for hair, one instance a head. The programs there are stay as they are, and only those that ask for hair trace it. Our programs trace inline; NVAPI has the matching calls
   for that (`NvRtCommittedIsLss`, `NvRtCommittedLssHitParameter`).
4. **Light through hair**: a ray to a lamp, the sun or the sky counts the strands it crosses. Each takes its part by its own colour (`hairOwn`), light scattered forwards is kept by the dual scattering of
   Zinke and others. This takes the place of the six looks, the shell and the 400 hairs a metre.
5. **Light on a strand**: the two highlights and the light that goes through, as the physically based model of Chiang and others has them, in place of the fit in `people.hlsli`. The sun joins in.
6. **Hair's shade on skin and clothes** by the same rays, in place of "a lock is 1 cm thick" (`hairOn`).
7. **Hair in mirrors**: rays from mirrors and bounces ask for it too, for the nearest four heads. It counts for point 4.

**Tests.** Rust tests for the unpacking and for the structure against a made-up head. `strands` in black, brown and fair. Card: fair and black hair against the sun, against a lamp and in the wind (`hair-walk.txt`).
**Done when** the outline has 0.9 to 1.1 of the exact light, whole heads 0.95 to 1.05 in all three colours, and no band or net is left. **Risk**: how the driver copes with many updates a frame, so the count of heads
is a setting. Without NVAPI or memory the shell stays. **Switch**: `path_strands`.

## 4 Reflected world

**Today.** The rays' world has no grass, no strands and little of what is small. The picture's depth stands in for the first stretch of a ray (`among`), which knows nothing behind the camera or off the screen. Some
500 small things within 35 m already come over from the structure of the lamps' rays (`more` in `rays.hlsl`). Trees stay real four times as far as in the engine, and bushes sway up to 48 m.

**Steps**

1. Run `compare` on the fixed set. Its list of what is missing, by pixels, sets the order of the steps below.
2. **Small things**: take `more` from 35 m to 60 m and let mirrors see all it has. Build structures for things the engine draws but gives to no list: their corners are in its files, and `structures.rs` builds from there.
3. **Grass**: find the passes that draw it and where its places come from (`LARP_PC_RENDER_LOOK`, unknown so far). One structure for each kind of tuft with an opacity micromap, one instance for each place within 20 m of the
   camera. Wind by leaning the instance's matrix, which costs no update. Farther away the ground takes the grass's mean colour and roughness.
4. **Signs, dirt and paint on walls** (decals): the engine lays them over the picture, so mirrors miss them. Keep the nearest 64 with their boxes and pictures, and lay them over what a ray hits.
5. **Sharper far things**: the next finer model for things that a smooth mirror shows within 30 m.
6. **Hair** from point 2.

**Tests.** `compare` again, plus a mirror over a lawn, a shop window, chrome and a puddle. **Done when** less than 2 % of the picture within 20 m is missing from the rays' world, and a lawn in a mirror has the brightness
and colour of the lawn itself within 5 %. **Risk**: memory and the time to build. Grass has a fixed number of places (60,000) and goes first when memory is short (`governor.rs`). **Switches**: `path_grass`, `path_small`, `path_decals`.

## 5 Fog

**Today.** The engine walks through its fog for every fourth pixel, in 32 kinds of tiles. That program is ours in source (`gather_classified.hlsli`). The sun's shafts in it come from shadow maps, light that scatters more than once
from a table. Lamps and glowing signs are ours, each with a ray (`mist`, a grid of 160 x 90 x 64 cells).

**Steps**

1. Reference: a fog mode for the lab (`fogroom`: a window with sun, a lamp, a sign) that follows light through the fog as often as it scatters.
2. **Light that scatters again**: each cell of `mist` also keeps how much light passes it from all sides. Each frame it takes from its six neighbours what they scatter, by density and the fog's own brightness. After some
   frames that is light scattered many times: a lamp in fog gets its halo, and thick fog glows. The engine's table goes out where ours counts, or it is there twice.
3. **The sun's shafts**: one ray to the sun for each pixel of the march, to a place chosen by how much it would add. It knows leaves, curtains, tinted glass and people, which the maps lack. Near edges stay with the maps, which are finer
   than any grid of ours. Which share each of them gets is decided in the lab by error for equal noise.
4. **How fog scatters**: the close fit to real droplets by Jendersie and d'Eon, by droplet size: haze, mist and rain differ. The mean stays the engine's (`forward`), so the weather keeps its brightness.
5. Mirrors and glass see the same fog (`hazed`, `mistLamps`).

**Tests.** `fogroom`, then `fog.txt`, `paths-air.txt`, `paths-haze.txt` and the dawn of the fixed set. **Done when** the lab's fog has 0.95 to 1.05 of the reference in every part of the picture and no light leaks through a wall. **Risk**: shafts that crawl.
If they do, the rays only correct the maps, by a slow mean for each cell. **Switches**: `path_fog_again`, `path_shafts`.

## 6 Glass and water

**Today.** Glass colours the light that goes through (`panes`), but light goes straight on. Water throws moving light onto hulls and quays: its strength is ours (`putWaves`), its pattern is the engine's picture. On shallow ground a simple
formula stands for the waves' gathering (`glassTrace`, 0.55 to 1.35). So there are patterns, but not those of the waves that are seen.

**Steps**

1. **Thick glass bends the view**: bottles, tumblers, glass blocks, lamp globes, headlights. For a pixel with glass in front, the ray goes in, finds the back face within 30 cm, and comes out, with index 1.5 and the loss at both faces. What it meets is shaded
   as for mirrors. The result replaces what lies behind the glass before the engine draws the glass over it, so its colour and dirt stay. Flat panes need none of this.
2. **Frosted glass**: the same with the ray spread by its roughness.
3. **Light thrown by waves**: a grid of 256 x 256 rays over 32 m of the water in view. Each takes the slope of the wave drawn there, bends or mirrors the sun and goes up to 15 m. Where it lands it adds its light, by how much the bundle has narrowed, to the
   picture's places, kept for four frames. It takes the place of the formula on shallow ground and of the engine's moving picture on walls, and of `ground_light` from point 3. Plain splatting of light as published in the 1990s and 2000s. Some newer variants are patented and stay out.
4. **Pools and baths at night**: the same from the brightest lamp under water.
5. **Small glass that throws light** (a bottle on a table in the sun): the same grid aimed at the nearest smooth curved thing. On `high` and `ultra` only.

**Tests.** `pool` and `bottle` against exact light. Card: pool by day and night, quay, bar with bottles, wet windscreen. **Done when** the light on the pool's floor has the exact mean within 3 % and its bright lines lie where the waves put them, and a bottle shows
the room upside down as a real one does. **Risk**: Ray Reconstruction gets the depth of the glass while the view through it moves otherwise, so it is told how far away the bent view is, as for mirrors. **Switches**: `path_bends`, `path_waves`.

## 7 Materials

**Today.** What a ray hits finds its colour by a rule for each material number, made from the engine's own programs (`rules.hlsli`). 177 of 512 numbers have one; how many of the others are used is not known. Those are matte in
mirrors and bounced light. The log names them as `materials_taken_for_matte`.

**Steps**

1. Collect: the list from all logs there are, then from a drive through city, coast and country. `compare` adds how many rays meet each, and which known rules give a wrong colour.
2. Write the script that makes the rules (`native/tools/material_rules.py`, the one used before is not in the repository): from a resolve program to colour, tint, metal, roughness, glow and cut-out.
   What it cannot read is done by hand, the most frequent first.
3. Add them in lots of 16. After each lot: table test, one program compiled in both sizes, `compare`.
4. **Normal maps in smooth mirrors**: what a mirror shows within 15 m gets the relief of its surface, not only its triangles. Brick and tyres in chrome look flat now.
5. **Second layers** on what is hit: varnished wood, car paint and wet ground, by the table that the picture's own pixels use.

**Tests.** A test that each rule's pictures exist in the material's list. Card: chrome, shop windows, the drive. **Done when** fewer than 1 % of the rays in the fixed set meet an unknown material, and the 50 most frequent are within 5 % of the picture's own
colour. **Risk**: a wrong rule looks worse than matte, so a rule that `compare` finds more than 20 % off is left out. **Switch**: `path_rules_new`.

## 8 Light changes

**Today.** Light that bounced comes from the light cache. A cell gets new light every seven frames or so and forgets a seventh each time, which is some 50 frames, 1.4 seconds at 36 fps. Two things help already: a cell that notices a change forgets faster (`quick`, `strays`),
and one number for the whole picture says how much is changing. A single lamp that goes off moves that number little.

**Steps**

1. Measure: `switch` in the lab and on the card (light switch, opened door, headlights passing, flickering sign). The number is how many frames until nine tenths of the change are there, for cells, pixels, mirrors and fog each.
2. **Lamps tell their cells.** `ready` knows which lamp is which from frame to frame. If one changes by more than a tenth, the cells in its reach (the lamp grid, `gridAt`) count as young: new light in the next frame, and little weight for what was.
3. **Changing cells first.** `cellsFind` keeps a tenth of each frame's turns for cells whose `quick` has left their mean, and gives them one every frame.
4. **Change by tile.** For each tile of 8 pixels one way of the last frame is sent again with the same dice. What differs is real change and no noise (Schied and others, 2018). This number for each tile takes the place of the one for
   the whole picture: in `settle`, `settleGleam`, `mist`, the hints, and in what Ray Reconstruction is told.
5. **Doors**: a thing that moves marks the cells within 2 m of where it was and is.

**Tests.** `switch`, and the standing and driving pictures for noise. **Done when** nine tenths of a change are there within 0.25 s for straight light and 0.5 s for bounced light, with no more than 5 % more noise in a still picture and no new flashes (`tools/blink.py`).
**Risk**: noise taken for change, which makes still rooms shimmer. Step 4 is there to prevent it and comes before the thresholds of 2 and 3 are made sharp. **Switch**: `path_quick`.

## Runs on the card

Each is short, ends by itself and has one F6 capture. What can be combined is combined.

| Run | With | Answers |
| --- | --- | --- |
| A | point 0 | proves `hustler-vipt-042`, baseline pictures, `compare`, counts of hair, the program that blurs skin, the passes that draw grass |
| B | 3 and 7 | sun clear, late and overcast; new materials |
| C | 1 and 8 | faces; switch, door, headlights |
| D | 2 | hair against light and in wind, memory |
| E | 4 | lawn, shop window, memory in the city drive |
| F | 5 and 6 | fog at dawn, pool, bottles |

After each run its numbers go into this file beside "Done when", and what was wrong in the plan is put right.

## Sources

- Skin: Christensen and Burley 2015; King and others 2013; [Werner and others 2024](https://cg.ivd.kit.edu/publications/2024/restir-sss/restir-sss.pdf); [Zhang and d'Eon 2025](https://www.advances.realtimerendering.com/s2025/content/sss-siggraph-2025-advances-published.pdf)
- Hair: Zinke and others 2008; Chiang and others 2016; [swept spheres](https://developer.nvidia.com/blog/render-path-traced-hair-in-real-time-with-nvidia-geforce-rtx-50-series-gpus), [their cost](https://github.com/NVIDIA-RTX/RTXCR/blob/main/docs/RtxcrLssPerf.md), [NVAPI](https://github.com/NVIDIA/nvapi)
- Fog: [Jendersie and d'Eon 2023](https://research.nvidia.com/labs/rtr/approximate-mie)
- Light through water: [Ray Tracing Gems II, chapter 30](https://developer.download.nvidia.com/ray-tracing-gems/rtg2-chapter30-preprint.pdf), for comparison only
- Light changes: [Schied and others 2018](https://momentsingraphics.de/HPG2018.html)
