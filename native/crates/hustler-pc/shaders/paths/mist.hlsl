// From VIPT by noasden (https://github.com/noasden/VIPT), GPL-3.0-or-later, changed for NEAT.
// Changed for NEAT: this file is new and stands on its path tracer, its lamps and its hints.
// The light in the haze, finely: for a column of air behind each 8 x 8 pixels or so, in 64 steps that grow with the distance.
// The title goes through its haze for every fourth pixel by itself. There it has the sun with the sun's own shadow maps, looked up at each step: finer than any
// grid, so that stays its own. It has each lamp's beam and picture as well, but next to no lamp of its streets has a shadow map: they shine in the haze
// through walls, cars and people. And it has nothing of what glows. These two are found here.
//  - How much of the lamps' light gets to each place. Of all that reach it one is taken, the likelier the more light it gives there, and one ray asks for it.
//    What comes of it is only the part that something stands before: "fogLight" (instead.hlsl) takes that part from the title's own light. No lamp counts twice, all
//    that the title has in its beams stays, and where nothing is in the way there is no noise. (All light worked out, only the shadows by chance, and one
//    divided by the other: Heitz, Hill and McGuire 2018, "Combining Analytic Direct Illumination and Stochastic Shadows".)
//  - What glows, neon, screens and lit panels, by the spots that are known of it (signs.hlsli). Of some, one is taken by how much light it promises there
//    (resampled importance sampling: Talbot, Cline and Egbert 2005), and one way goes to it. What it meets counts if it is of that very spot; what is of no
//    spot, "fog" (path.hlsl) finds by chance, and leaves out all that is of one ("spotHit").
// What walls and streets send into the haze is soft, and "fog" has it on its coarse grid.
#include "path.hlsl"
#define MIST_TURNS 4u      // a column gets new rays in every fourth frame, what is new in the picture at once
#define MIST_AGES 10.0     // for how many of its turns what is known of the lamps counts,
#define MIST_CAR_AGES 3.0  // and for slices lit by moving vehicle lamps, so headlight cones stay locked to the car
#define GLOW_AGES 16.0     // and of what glows
#define MIST_LEAST 0.002   // lamps that give less than this of the picture's usual light get no ray
#define MIST_DIM 0.03      // what promises less than this gets one now and then, and counts for more
#define MIST_OTHERS 3u     // each cell goes by one in so many of the spots that its column picked by chance, others each time
#define MIST_MOST 64.0     // the most that one way to what glows may bring, of the picture's usual light
#define MIST_MIE_STRENGTH 0.28 // subtle wet-air dual-lobe Mie aerosol scatter scale on unoccluded outdoor lamps
#define MIST_MIE_MOST 12.0 // exposure-normalized luminance cap for wet-air Mie lamp scatter
#define SHAFT_AGES 16.0    // slow temporal mean turns for volumetric sun shafts so shafts never crawl
#define CAR_GAP 1.2        // how near a vehicle's lamp things are its own body

// A spot that shines into a column, and for how many it stands.
struct Shiny { float3 to, i, l, face; float worth, stands; uint which; };
groupshared Shiny gsShiny[64];
groupshared float gsRank[64];
groupshared float gsDeep[64]; // how far away what is seen is, over the column and as much again around it
groupshared float gsOpen[64]; // outdoor sky openness of those pixels (-1 if unknown), to keep indoor rooms haze-free

// Local atmospheric extinction per kilometre from airAt(2, 6), or 0 when unavailable/stale.
float airExtinctionKm()
{
    uint2 airNear = world.Load2(airAt(2u, 6u));
    bool airOk = gTick - facts.Load(OFF_AIR) <= 8u && (airNear.y >> 16) != 0u;
    float airTakes = airOk ? lum(float3(f16tof32(airNear.x), f16tof32(airNear.x >> 16), f16tof32(airNear.y))) : 0.0;
    return isfinite(airTakes) ? max(airTakes, 0.0) : 0.0;
}

// Dual-lobe Henyey-Greenstein phase for wet-air / rain aerosol scattering (v0.18.5 path when FOG_AGAIN is off):
// broad mist envelope (g = 0.35) plus narrow forward Mie diffraction corona (g = 0.86).
float dualMie(float c) { return 0.72 * scattered(c, 0.35) + 0.28 * scattered(c, 0.86); }

// Phase function for fog droplets: Jendersie & d'Eon (2023) HG+Draine blend matching mean g when FOG_AGAIN is on,
// or bit-exact v0.18.5 Henyey-Greenstein when FOG_AGAIN is off.
float mistPhase(float c, float g, float dropletUm)
{
    return FOG_AGAIN ? miePhase(c, g, dropletUm) : scattered(c, g);
}

// How strongly wet/rainy atmospheric aerosols are active in the live scene (strictly 0 on dry sunny days and clear dry nights).
float wetAirFactor(out float airTakes)
{
    airTakes = airExtinctionKm();
    if (!(WET != 0u)) return 0.0;
    float sunLum = facts.Load(60) != 0u ? lum(asfloat(facts.Load3(64))) * saturate(asfloat(facts.Load(380))) : 0.0;
    float lowSun = isfinite(sunLum) ? 1.0 - smoothstep(50.0, 2500.0, sunLum) : 1.0;
    if (!(lowSun > 0.0)) return 0.0;
    float mistDensity = smoothstep(0.14, 0.75, airTakes);
    uint wetWord = facts.Load(OFF_PATH + 596u);
    float wetSurfaces = smoothstep(8.0, 96.0, float((wetWord & 0xffffu) + (wetWord >> 16)));
    float dampWet = wetSurfaces * smoothstep(0.05, 0.20, airTakes);
    return lowSun * max(mistDensity, 0.65 * dampWet);
}

// Even rows of numbers for one cell, by its turns.
float row1(uint use) { return float((hash32(gSeed ^ (use * 0x9e3779b9u)) + (gTick / MIST_TURNS) * 0x9e3779b9u) >> 8) / 16777216.0; }
float2 row2(uint use)
{
    uint a = hash32(gSeed ^ (use * 0x9e3779b9u)), b = hash32(a ^ 0x5bd1e995u), n = gTick / MIST_TURNS;
    return float2((a + n * 3242174889u) >> 8, (b + n * 2447445414u) >> 8) / 16777216.0;
}
// Where in the picture each of the 64 looks: over the column and half of those beside it.
float2 lookAt(uint2 column, uint which) { return (float2(column) + (float2(which & 7u, which >> 3) + 0.5) * 0.25 - 0.5) / float2(MIST_X, MIST_Y); }

// How much one of the title's lamps lights the haze at a place, without its colour and its brightness, as its own passes over the haze have it: what its
// fittings take of its beam is left to those. "to": to the lamp, from there. "mieLit": wet-air Mie aerosol weight for outdoor lamps in wet air.
float hazeLit(Lamp i, float3 p, float3 view, float g, float dropletUm, bool wantMie, out float3 to, out float mieLit)
{
    mieLit = 0.0;
    float3 b = i.axis;
    uint2 c = uint2(i.cone, i.type);
    to = i.at - p;
    if (c.y == 2u) { float len = 0.5 * f16tof32(c.x >> 16); to += b * clamp(-dot(to, b), -len, len); }
    float d2 = dot(to, to), lit = window(d2, i.reach);
    if (!(lit > 0.0)) return 0.0;
    float3 l = to * rsqrt(max(d2, 1e-8));
    float r2 = i.r2;
    uint4 e = i.e;
    lit *= saturate(d2 * asfloat(e.y) + asfloat(e.x));
    if (c.y == 1u)
    {
        float3 o = to + b * (float(i.more >> 24) / 255.0);
        float s = saturate(-dot(l, b.xyz) * f16tof32(c.x & 65535u) + f16tof32(c.x >> 16)), s2 = s * s;
        uint narrow = i.g.y;
        float along = -dot(to, b.xyz), t = saturate(max(0.0, along - f16tof32(e.w >> 16)) * f16tof32(e.w & 65535u));
        float x = saturate(lerp(f16tof32(narrow >> 16), f16tof32(narrow & 65535u), t * t * (3.0 - 2.0 * t)) * length(to + b.xyz * along));
        lit *= s * (s2 * s2 * (3.0 - 2.0 * s2) + s - s2) * (1.0 - x * x * (3.0 - 2.0 * x)) / (dot(o, o) + r2 + gClose);
    }
    // (Of a flat one it takes how large it is seen. That is no third of it, as on what is lit by it: so the title has it.)
    else if (c.y == 3u) { lit *= min(saturate(-dot(l, b.xyz)) / (d2 + 0.25 * r2 + gClose), 6.2831853 / r2); lit *= doors(i, to); }
    else lit /= d2 + gClose;
    if (!(lit > 0.0)) return 0.0;
    uint own = i.haze;
    float base = lit * clipped(i, p) * r2 * f16tof32(own & 65535u);
    if (!(base > 0.0) || !isfinite(base)) return 0.0;
    float cosTheta = dot(l, view);
    // Exclude room-clipped interior lamps ((clip & 255) != 0 && (clip & 256) == 0) from wet-air aerosol scatter,
    // and soften the core right inside the bulb housing (d2 / (d2 + 0.16)).
    if (wantMie && !((i.clip & 255u) != 0u && (i.clip & 256u) == 0u))
    {
        float phaseWet = FOG_AGAIN ? miePhase(cosTheta, 0.72, max(dropletUm, 18.0)) : dualMie(cosTheta);
        float m = base * (d2 / (d2 + 0.16)) * phaseWet;
        mieLit = isfinite(m) ? max(m, 0.0) : 0.0;
    }
    lit = base * mistPhase(cosTheta, g * (1.0 - float((own >> 16) & 127u) / 127.0), dropletUm);
    return isfinite(lit) ? max(lit, 0.0) : 0.0;
}
// The light of all lamps at a place, how much of it something stands before, the share from moving vehicle lamps,
// and unoccluded wet-air Mie aerosol scattering reusing the exact same visibility ray.
void lampsIn(float3 p, float3 view, float g, float dropletUm, float wetScale, out float3 all_, out float3 blocked, out float carShare, out float3 mie)
{
    all_ = 0.0; blocked = 0.0; carShare = 0.0; mie = 0.0;
    uint cell = gridAt(p);
    uint4 low = world.Load4(cell), high = world.Load4(cell + 16u);
    uint n = cell ? low.x & 255u : 0u, count = min(n, GRID_HELD), pick = 0xffffffffu;
    float many = n > GRID_HELD ? float(n - GRID_SURE) / float(GRID_HELD - GRID_SURE) : 1.0, total = 0.0, u = row1(1u), its = 0.0, carW = 0.0;
    float3 way = 0.0, light = 0.0, miePick = 0.0;
    bool wantMie = wetScale > 0.0;
    [loop] for (uint j = 0u; j < count; j++)
    {
        Lamp lamp = lampWhole(lampHere(low, high, j));
        uint i = lamp.i;
        float3 to;
        float mieLit, scale = j >= GRID_SURE ? many : 1.0;
        float lit = hazeLit(lamp, p, view, g, dropletUm, wantMie, to, mieLit) * scale;
        if (!(lit > 0.0)) continue;
        float3 e = lamp.rgb * lit;
        float w = lum(e);
        if (!(w > 0.0) || !isfinite(w)) continue;
        all_ += e; total += w;
        if ((lamp.haze & 0x800000u) != 0u) carW += w;
        float q = w / total;
        if (u < q) { pick = i; its = w; light = e; way = to; miePick = lamp.rgb * (mieLit * scale); u /= q; }
        else u = (u - q) / max(1.0 - q, 1e-6);
        u = min(u, 0.99999994);
    }
    if (total > 0.0) carShare = saturate(carW / total);
    if (pick == 0xffffffffu || !(total * gCam.exposure > MIST_LEAST * gLevel)) return;
    float invP = total / its;
    light *= invP;
    // To some place on it: its size makes the edge of its shadow soft.
    Lamp taken = lampOf(pick);
    float size = taken.size, away = length(way);
    if (taken.type < 2u && size > 0.0 && away > 3.0 * size)
    {
        float2 v = row2(2u);
        float up = 1.0 - 2.0 * v.x, r = sqrt(max(1.0 - up * up, 0.0)), phi = 6.28318530718 * v.y;
        way += float3(r * cos(phi), r * sin(phi), up) * size;
        away = length(way);
    }
    uint own = taken.haze;
    float gap = (own & 0x800000u) ? CAR_GAP : gapOf(taken, way / max(away, 1e-4));
    if (away <= gap + 0.01 || clear(p, way / away, away - gap))
    {
        if (wantMie && any(miePick > 0.0))
            mie = bounded(miePick * (invP * wetScale * MIST_MIE_STRENGTH), MIST_MIE_MOST * gLevel / gCam.exposure);
        return;
    }
    // Has it a shadow of its own there, the title has taken that part already.
    float takes = float(own >> 24) / 255.0;
    takes *= takes;
    all_ = max(all_ - light * takes, 0.0);
    blocked = light * (1.0 - takes); // (More than there is of a colour, now and then: that evens out with the times it takes another lamp.)
}

// How much light a spot may send into the haze there and on to the eye ("spotWeight" has it for a surface).
float shinyWeight(Shiny s, Spot o, float3 view, float g, float dropletUm, out float3 v)
{
    v = ballOf(o, o.to);
    float v2 = dot(v, v), d2 = dot(o.to, o.to);
    if (!(v2 > SPOT_OUT) || !(d2 > 1e-8) || !isfinite(v2)) return 0.0;
    float k2 = v2 / d2, wide = min(6.28318530718 * ballCone(v2) * k2 * sqrt(k2) / (o.i.x * o.i.y * o.i.z), 6.28318530718);
    float3 l = o.to * rsqrt(d2);
    float w = sqrt(o.worth) * wide * mistPhase(dot(l, view), g, dropletUm) * clamp((1.0 - length(o.face) - dot(o.face, l)) * 8.0 + 0.2, 0.02, 1.0) * s.stands;
    return isfinite(w) ? max(w, 0.0) : 0.0;
}
Spot shinyFrom(Shiny s, float3 p)
{
    Spot o;
    o.there = true; o.to = s.to - p; o.i = s.i; o.l = s.l; o.face = s.face; o.worth = s.worth;
    return o;
}
// (Those that gave the most count for each of its cells. Of the others, that are there so that none is missed, each cell takes its own part: the most of the work was these.)
Shiny shinyOf(uint j)
{
    uint turn = (hash32(gSeed ^ 0x2545f491u) + gTick / MIST_TURNS) % MIST_OTHERS;
    Shiny s = gsShiny[j < MIST_SPOTS ? j : MIST_SPOTS + (j - MIST_SPOTS) * MIST_OTHERS + turn];
    if (j >= MIST_SPOTS) s.stands *= float(MIST_OTHERS);
    return s;
}
#define MIST_CHOICE (MIST_SPOTS + (64u - MIST_SPOTS) / MIST_OTHERS)
float3 glowsIn(float3 p, float3 view, float g, float dropletUm)
{
    float total = 0.0, its = 0.0, u = row1(3u), all_ = 0.0;
    uint pick = 64u, j;
    float3 v;
    [loop] for (j = 0u; j < MIST_CHOICE; j++)
    {
        Shiny s = shinyOf(j);
        if (!(s.worth > 0.0)) continue;
        float w = shinyWeight(s, shinyFrom(s, p), view, g, dropletUm, v);
        if (!(w > 0.0)) continue;
        total += w;
        float q = w / total;
        if (u < q) { pick = j; its = w; u /= q; }
        else u = (u - q) / max(1.0 - q, 1e-6);
        u = min(u, 0.99999994);
    }
    if (pick == 64u) return 0.0;
    float often = clamp(total / MIST_DIM, 0.02, 1.0);
    if (row1(4u) >= often) return 0.0;
    Shiny s = shinyOf(pick);
    Spot o = shinyFrom(s, p);
    if (!(shinyWeight(s, o, view, g, dropletUm, v) > 0.0)) return 0.0;
    float3 way = spotWay(o, v, row2(5u));
    float chance = spotChance(o, v, way);
    if (!(chance > 0.0) || !isfinite(chance)) return 0.0;
    uint what;
    float distant = length(s.to);
    gRays++;
    // (Its shape lies in its box, or nearly.)
    Hit h = beyond(p, way, 0.0, length(o.to) + spotSize(distant > 640.0 ? 3u : distant > 160.0 ? 2u : distant > 20.0 ? 1u : 0u));
    if (h.kind == 0u || (spotHit(h) & 0x7fffu) != (s.which & 0x7fffu)) return 0.0;
    albedo(h, 0.004 + 0.05 * h.t, what);
    // How likely this way was: that this spot was among the 64, that it was taken of them, and this way of all to it.
    float3 found = max(glow(h, way), 0.0) * (mistPhase(dot(way, view), g, dropletUm) * s.stands * total / (its * chance * often));
    return bounded(found, MIST_MOST * gLevel / gCam.exposure);
}

// Single visibility ray toward the sun disc for volumetric sun shafts: knows leaves, curtains, tinted glass and people.
float3 sunShaftSample(float3 p)
{
    uint4 sun = facts.Load4(48);
    float3 dir = asfloat(sun.xyz);
    if (sun.w == 0u || !(dir.z > 0.01) || !all(isfinite(dir))) return 0.0;
    float discSin2 = asfloat(facts.Load(928));
    float radius = discSin2 > 0.0 && isfinite(discSin2) ? sqrt(min(discSin2, 0.01)) : 0.00465;
    float2 v = row2(9u);
    float r = radius * sqrt(v.x), phi = 6.28318530718 * v.y;
    float3 t, k;
    frame(dir, t, k);
    float3 ray = normalize(dir + (t * cos(phi) + k * sin(phi)) * r);
    gRays++;
    if (!clear(p, ray, min(reach, 400.0), pictures() ? (SUN_SEES | 0x04u) : LAMP_SEES)) return 0.0;
    float3 vis = TINTED ? panes() : 1.0.xxx;
    return all(isfinite(vis)) ? saturate(vis) : 1.0.xxx;
}

[RootSignature(RS)]
[numthreads(64, 1, 1)]
void mist(uint3 group : SV_GroupID, uint lane : SV_GroupIndex)
{
    header();
    loadLamps();
    uint2 column = group.xy;
    uint4 head = facts.Load4(OFF_MIST);
    uint side = head.y & 1u, how = head.w, j;
    bool good = head.x == gTick && column.x < MIST_X && column.y < MIST_Y && gFull.x * gFull.y <= PIXELS && all(gFull > 0u) && gCam.exposure > 0.0;
    bool turn = good && ((column.x + 2u * column.y) & (MIST_TURNS - 1u)) == (gTick & (MIST_TURNS - 1u));
    MistCamera is = mistPictures(gTick), its = mistFrom(mistCameraAt(side));
    // (Places count from the camera of the picture here, as everywhere; the cells' own may lie beside it.)
    float3 beside = its.position - is.position;
    float2 middle = (float2(column) + 0.5) / float2(MIST_X, MIST_Y);
    float airTakes = 0.0;
    float wetAir = good ? wetAirFactor(airTakes) : 0.0;
    float dropletUm = mieDropletSize(airTakes, wetAir);
    float seen = 0.0, skyOpen = -1.0;
    if (good)
    {
        float2 at = mistPlace(is, mistWay(its, saturate(lookAt(column, lane))) * 20.0 + beside).xy / float2(MIST_X, MIST_Y);
        uint2 q = min(uint2(saturate(at) * float2(gFull)), gFull - 1u);
        seen = depthAt(int2(q));
        if (!(seen > 0.0)) seen = 1e9;
        if (wetAir > 0.0)
        {
            if (seen >= 1e8) skyOpen = 1.0;
            else
            {
                uint hinted = world.Load(OFF_HINTED + (q.y * gFull.x + q.x) * 4u);
                if (hinted != 0u) skyOpen = openThere(hinted >> 18);
            }
        }
    }
    gsDeep[lane] = seen;
    gsOpen[lane] = skyOpen;
    GroupMemoryBarrierWithGroupSync();
    float far = 0.0, openSum = 0.0;
    uint farthest = 0u, openN = 0u;
    [loop] for (j = 0u; j < 64u; j++)
    {
        if (gsDeep[j] > far) { far = gsDeep[j]; farthest = j; }
        if (gsOpen[j] >= 0.0) { openSum += gsOpen[j]; openN++; }
    }
    float colOpen = openN > 0u ? openSum / float(openN) : 0.0;

    // The spots that shine into this column: those that gave the most when it had its turn last, and some of the others, one out of each of 48 parts of them all.
    Shiny own = (Shiny)0;
    float rank = 0.0;
    uint many = SIGNS && turn ? min(facts.Load(OFF_SPOTS + 8u), SPOTS) : 0u; // (it runs before "signs", which puts them in order anew)
    float3 along = normalize(mistWay(its, middle));
    gSeed = hash32(column.x + (column.y << 8) + (lane << 16) + 0x6d000000u);
    if (many)
    {
        uint which = 0u;
        own.stands = 1.0;
        if (lane < MIST_SPOTS) which = world.Load(mistColumn(column) + lane * 4u);
        else
        {
            uint n = 64u - MIST_SPOTS, m = lane - MIST_SPOTS, low = m * many / n, high = (m + 1u) * many / n;
            if (high > low)
            {
                uint at = low + min(uint(row1(6u) * float(high - low)), high - low - 1u);
                which = (world.Load(OFF_SPOTS + 16u + at * 4u) & 0x7fffu) + 1u;
                own.stands = float(high - low);
                [loop] for (j = 0u; j < MIST_SPOTS; j++) if (world.Load(mistColumn(column) + j * 4u) == which) { which = 0u; break; }
            }
        }
        if (which)
        {
            Spot s = spotFrom(which - 1u, 0.0);
            float size = pow(max(s.i.x * s.i.y * s.i.z, 1e-12), -2.0 / 3.0);
            float3 off = s.to - along * clamp(dot(s.to, along), MIST_NEAR, min(far, FOG_FAR));
            float its_ = sqrt(max(s.worth, 0.0)) * size / (dot(off, off) + size);
            if (s.there && its_ > 0.0 && isfinite(its_))
            {
                own.to = s.to; own.i = s.i; own.l = s.l; own.face = s.face; own.worth = s.worth; own.which = which - 1u;
                rank = its_;
            }
        }
    }
    gsShiny[lane] = own;
    gsRank[lane] = rank;
    AllMemoryBarrierWithGroupSync();
    if (many)
    {
        uint place = 0u, count = 0u;
        [loop] for (j = 0u; j < 64u; j++)
        {
            float other = gsRank[j];
            count += other > 0.0 ? 1u : 0u;
            place += other > rank || (other == rank && j < lane) ? 1u : 0u;
        }
        if (rank > 0.0 && place < MIST_SPOTS) world.Store(mistColumn(column) + place * 4u, own.which + 1u);
        if (lane < MIST_SPOTS && lane >= count) world.Store(mistColumn(column) + lane * 4u, 0u);
    }
    if (!good) return;

    // From here on each lane has a cell of the column. What is known of it:
    uint3 cell = uint3(column, lane);
    MistLight now = (MistLight)0;
    bool useExtra = (FOG_AGAIN != 0u) || (SHAFTS != 0u);
    uint extraWrite = gTick & 1u, extraRead = extraWrite ^ 1u;
    FogExtra fe = (FogExtra)0;
    bool extraFresh = false;
    if (useExtra)
    {
        uint2 eh = dump.Load2(0u);
        extraFresh = eh.x == FOG_EXTRA_MAGIC && gTick - eh.y <= 2u;
    }
    if (how == MIST_STAYS)
    {
        now = mistOf(world.Load3(mistCell(cell, side)));
        if (useExtra && extraFresh) fe = fogExtraUnpack(dump.Load2(fogExtraCell(cell, extraRead)));
    }
    else if (how == MIST_MOVED)
    {
        MistCamera was = mistFrom(mistCameraAt(side ^ 1u));
        float3 to = mistWay(its, middle) * mistDepth(float(lane) + 0.5), then = to + (its.position - was.position), at = mistPlace(was, then);
        if (all(at.xy > 0.0) && all(at.xy < float2(MIST_X, MIST_Y)) && at.z > 0.0 && at.z < float(MIST_Z))
        {
            float brighter = its.exposure / max(was.exposure, 1e-20);
            now = mistAt(side ^ 1u, at);
            now.glows *= brighter; now.lamps *= brighter; now.blocked *= brighter;
            // How much the haze sends on to the eye depends on from where it is seen: who goes past it close by has to look anew.
            now.age = now.age > 1.0 ? 1.0 + (now.age - 1.0) * exp(-5.0 * distance(normalize(to), normalize(then))) : now.age;
            if (useExtra && extraFresh)
            {
                fe = fogExtraAt(dump, extraRead, at);
                fe.scatter *= brighter;
                fe.shaftAge = min(fe.shaftAge * 0.75, 127.0);
            }
        }
    }
    if (!all(isfinite(now.glows + now.lamps + now.blocked))) now = (MistLight)0;
    if (!all(isfinite(fe.scatter + fe.sunVis))) fe = (FogExtra)0;
    bool before = mistDepth(float(lane)) < far, write = how != MIST_STAYS;
    fe.solid = !before;
    // (Behind what is seen nothing is asked for. What is known there is worth little by the time it comes in sight.)
    if (!before)
    {
        write = write || now.age > 3.0;
        now.age = min(now.age, 3.0);
        fe.scatter = 0.0;
        fe.shaftAge = 0.0;
    }
    else if (turn || now.age < 1.0)
    {
        // A place in the cell, on the way to one of the pixels looked at: not behind what it shows, if that goes for any of them. (Behind a wall it may be bright.)
        float3 u = float3(row2(7u), row1(8u));
        float deep = mistDepth(float(lane) + u.z);
        uint look = uint(u.y * 4.0 + 2.0) * 8u + uint(u.x * 4.0 + 2.0);
        [loop] for (j = 0u; j < 6u && gsDeep[look] <= deep; j++)
        {
            look = hash32(gSeed ^ hash32(gTick + j));
            look = (2u + ((look >> 8) & 3u)) * 8u + 2u + (look & 3u);
        }
        if (gsDeep[look] <= deep) { look = farthest; deep = min(deep, 0.97 * far); }
        float3 p = mistWay(its, lookAt(column, look)) * deep + beside, view = normalize(p), all_, blocked, mie;
        float g = forward(), turns = max(now.age - 1.0, 0.0), changed = asfloat(facts.Load(992)), carShare;
        changed = changed >= 0.0 ? saturate(4.0 * changed) : 0.0;
        float localOpen = gsOpen[look] >= 0.0 ? gsOpen[look] : colOpen;
        float outdoor = smoothstep(0.08, 0.25, max(localOpen, 0.7 * colOpen));
        float wetScale = wetAir * outdoor * smoothstep(0.8, 2.5, deep);
        lampsIn(p, view, g, dropletUm, wetScale, all_, blocked, carShare, mie);
        all_ *= its.exposure; blocked *= its.exposure; mie *= its.exposure;
        float jump = 0.0, drop = 0.0;
        if (all(isfinite(all_ + blocked)))
        {
            // Lamps that go on or off, and the lights of cars that pass: what was known of others says nothing of them. (Within a cell it is not five times as light
            // in one place as in another, unless the lamp is right there.)
            // Slices lit by moving vehicle lamps converge over MIST_CAR_AGES (3 turns) with a >45% luminance reset edge so headlight cones do not trail.
            float had = lum(now.lamps), has = lum(all_), other = abs(had - has) / max(max(had, has), 1e-9);
            float lampAges = lerp(MIST_AGES, MIST_CAR_AGES, carShare);
            float resetEdge = lerp(0.80, 0.45, carShare);
            jump = saturate((other - resetEdge) / max(1.0 - resetEdge, 0.05));
            drop = saturate((had - has) / max(had, 1e-9));
            float part = max(1.0 / min(turns + 1.0, lampAges), max(jump, 0.5 * changed));
            now.lamps = lerp(now.lamps, all_, part);
            now.blocked = lerp(now.blocked, blocked, part);
        }
        if (turn)
        {
            float3 found = (many ? glowsIn(p, view, g, dropletUm) * its.exposure : 0.0) + (all(isfinite(mie)) ? mie : 0.0);
            if (all(isfinite(found)))
            {
                float glowAges = lerp(GLOW_AGES, MIST_CAR_AGES, max(changed, carShare));
                float glowPart = max(1.0 / min(turns + 1.0, glowAges), max(carShare * jump, jump * drop));
                now.glows = lerp(now.glows, found, glowPart);
            }
        }
        else if (wetScale > 0.0 && now.age == 0.0 && all(isfinite(mie))) now.glows = mie;
        if (SHAFTS && (turn || fe.shaftAge < 1.0))
        {
            float3 vis = sunShaftSample(p);
            float shaftPart = max(1.0 / min(fe.shaftAge + 1.0, SHAFT_AGES), 0.5 * changed);
            fe.sunVis = fe.shaftAge > 0.0 ? lerp(fe.sunVis, vis, shaftPart) : vis;
            fe.shaftAge = min(fe.shaftAge + 1.0, 127.0);
        }
        now.age = turn ? min(turns + 2.0, 200.0) : 1.0;
        write = true;
    }
    if (write) world.Store3(mistCell(cell, side), mistKeep(now, rnd()));
    if (useExtra)
    {
        if (!FOG_AGAIN) fe.scatter = 0.0;
        dump.Store2(fogExtraCell(cell, extraWrite), fogExtraPack(fe, rnd()));
        if (all(column == 0u) && lane == 0u)
        {
            uint flags = (FOG_AGAIN ? FOG_EXTRA_FLAG_AGAIN : 0u) | (SHAFTS ? FOG_EXTRA_FLAG_SHAFTS : 0u);
            dump.Store4(0u, uint4(FOG_EXTRA_MAGIC, gTick, extraWrite, flags));
        }
    }
    tellWrong();
}

// Point 5 (Fog) Step 2: energy-conserving 6-neighbor multi-scatter diffusion across the mist grid.
// Reads previous-frame scatter (extraRead) + this frame's direct mist light (world) + solid-wall boundary mask
// (word1 of extraWrite), and writes new order >= 2 multi-scattered radiance to word0 of extraWrite (race-free).
// Zero light leaks across solid walls (FOG_EXTRA_CELL_SOLID) and zero false glow in clear air (sigmaT == 0).
[RootSignature(RS)]
[numthreads(64, 1, 1)]
void mistScatter(uint3 group : SV_GroupID, uint lane : SV_GroupIndex)
{
    header();
    uint2 column = group.xy;
    if (!FOG_AGAIN || column.x >= MIST_X || column.y >= MIST_Y) return;
    uint4 head = facts.Load4(OFF_MIST);
    if (head.x != gTick) return;
    uint mistSide = head.y & 1u, how = head.w;
    // On camera reprojection or reset frames, mist() already reprojected/zeroed extraWrite.scatter cleanly.
    if (how != MIST_STAYS) return;
    uint extraWrite = gTick & 1u, extraRead = extraWrite ^ 1u;
    uint3 cell = uint3(column, lane);
    uint cellOff = fogExtraCell(cell, extraWrite);
    uint myWord1 = dump.Load(cellOff + 4u);
    if ((myWord1 & FOG_EXTRA_CELL_SOLID) != 0u)
    {
        dump.Store(cellOff, 0u);
        return;
    }
    float sigmaT = airExtinctionKm() * 0.001;
    if (!(sigmaT > 1e-6))
    {
        dump.Store(cellOff, 0u);
        return;
    }
    MistCamera its = mistFrom(mistCameraAt(mistSide));
    float midDepth = mistDepth(float(lane) + 0.5);
    float dz = max(mistDepth(float(lane) + 1.0) - mistDepth(float(lane)), 0.25);
    float dx = max(2.0 * midDepth * length(its.x) / float(MIST_X), 0.25);
    float dy = max(2.0 * midDepth * length(its.y) / float(MIST_Y), 0.25);
    float3 prevSelf = mistUnpack(dump.Load(fogExtraCell(cell, extraRead)));
    if (!all(isfinite(prevSelf))) prevSelf = 0.0;

    static const int3 offsets[6] = {
        int3(-1, 0, 0), int3(1, 0, 0),
        int3(0, -1, 0), int3(0, 1, 0),
        int3(0, 0, -1), int3(0, 0, 1)
    };
    float stepLen[6] = { dx, dx, dy, dy, dz, dz };
    float3 diffused = 0.0;
    [unroll] for (uint k = 0u; k < 6u; k++)
    {
        int3 nb = int3(cell) + offsets[k];
        if (any(nb < 0) || any(nb >= int3(MIST_X, MIST_Y, MIST_Z))) continue;
        uint3 nbu = uint3(nb);
        // Dirichlet solid-wall boundary: never diffuse light from or across occluded wall cells.
        if ((dump.Load(fogExtraCell(nbu, extraWrite) + 4u) & FOG_EXTRA_CELL_SOLID) != 0u) continue;
        uint3 mv = world.Load3(mistCell(nbu, mistSide));
        if ((mv.z >> 24) == 0u) continue;
        MistLight mn = mistOf(mv);
        float3 direct = max(mn.lamps - mn.blocked, 0.0) + max(mn.glows, 0.0);
        float3 prevNb = mistUnpack(dump.Load(fogExtraCell(nbu, extraRead)));
        if (!all(isfinite(direct + prevNb))) continue;
        float opt = 1.0 - exp(-sigmaT * clamp(stepLen[k], 0.25, 12.0));
        float w = (MIST_MS_ALBEDO / 6.0) * opt;
        diffused += (prevNb + direct) * w;
    }
    float3 next = lerp(prevSelf, diffused, 0.35);
    float cap = MIST_MS_MOST * max(gLevel, 1e-4);
    next = all(isfinite(next)) ? bounded(max(next, 0.0), cap) : 0.0;
    gSeed = hash32(column.x + (column.y << 8) + (lane << 16) + 0x6d530000u) ^ hash32(gTick);
    gDimension = 0u;
    dump.Store(cellOff, mistPack(next, rnd()));
}

