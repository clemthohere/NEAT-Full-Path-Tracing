// From VIPT by noasden (https://github.com/noasden/VIPT), GPL-3.0-or-later, changed for NEAT.
// Changed for NEAT: this file is new.
// The finer grid of the haze's light ("mist", mist.hlsl), for who makes it and who reads it. Included behind "world" (bounds.hlsli).
// Its cells are seen from a camera of their own: that of the picture, some frames ago. Only once the picture's has gone half a cell away from it are they laid
// out anew ("mistKept"). Laid out in each frame, all that is known would be read between the cells each time and get softer and softer: the picture shakes by a
// part of a pixel in every frame, even when nobody moves.
#define MIST_STAYS 0u // the cells lie as they did
#define MIST_MOVED 1u // they are laid out anew: what they had lies in the other half, by its own camera
#define MIST_ANEW 2u  // nothing is known any more: another place, or the first frame
struct MistCamera { float3 x, y, z, position; float exposure; float3 u, v, w; };
MistCamera mistSeen(float4 x, float3 y, float3 z, float3 position)
{
    MistCamera c;
    c.x = x.xyz; c.exposure = x.w; c.y = y; c.z = z; c.position = position;
    float3 yz = cross(c.y, c.z), zx = cross(c.z, c.x), xy = cross(c.x, c.y);
    float det = 1.0 / dot(c.x, yz);
    c.u = yz * det; c.v = zx * det; c.w = xy * det;
    return c;
}
MistCamera mistFrom(uint a) { return mistSeen(asfloat(world.Load4(a)), asfloat(world.Load3(a + 16u)), asfloat(world.Load3(a + 32u)), asfloat(world.Load3(a + 48u))); }
uint mistCameraAt(uint side) { return OFF_MIST + 64u + (side & 1u) * 64u; }
#define MIST_THEIRS (OFF_MIST + 192u) // that of the title's haze, when the sums were made
MistCamera mistPictures(uint tick) { return mistFrom(OFF_CAM + (tick & 1u) * 96u); }
float3 mistWay(MistCamera c, float2 uv) { return c.x * (uv.x * 2.0 - 1.0) + c.y * (1.0 - 2.0 * uv.y) + c.z; }
// Where a place, from the camera, lies among the cells; z below 0: not before it.
float3 mistPlace(MistCamera c, float3 p)
{
    float deep = dot(p, c.w);
    if (!(deep > 0.05)) return float3(0.0, 0.0, -1.0);
    return float3((float2(dot(p, c.u), -dot(p, c.v)) / deep * 0.5 + 0.5) * float2(MIST_X, MIST_Y), mistSlice(deep));
}
// As "pack9", rounded up as often as down ("by": 0 to 1): what is mixed a little at a time would else stand still before it is there.
uint mistPack(float3 rgb, float by)
{
    float3 c = min(max(rgb, 0.0), 65000.0);
    float m = max(1.52587891e-05, max(c.x, max(c.y, c.z)));
    c = max(c + (by - 0.5) * exp2(floor(log2(m)) - 8.0), 0.0);
    m = max(1.52587891e-05, max(c.x, max(c.y, c.z)));
    uint e = (asuint(m) + 125845504u) & 2139095040u;
    float b = asfloat(e);
    return ((e << 4) + 268435456u) | (asuint(b + c.z) & 511u) << 18 | ((asuint(b + c.y) & 511u) << 9) | (asuint(b + c.x) & 511u);
}
float3 mistUnpack(uint v)
{
    float s = exp2(float(v >> 27) - 24.0);
    return float3(v & 511u, (v >> 9) & 511u, (v >> 18) & 511u) * s;
}
// What a cell has: what glows around and is seen from there, the light of the title's lamps as it has it, how much of that something stands before; how often
// it was looked at, 0: nothing is known.
struct MistLight { float3 glows, lamps, blocked; float age; };
// (What is left of a colour is known by one lamp at a time. That makes less than nothing now and then: cut off at 0 each time, there would be light behind walls.)
#define MIST_UNDER 0.6
#define MIST_LEFT(v) ((v) * ((1.0 + MIST_UNDER) / 255.0) - MIST_UNDER)
MistLight mistOf(uint3 v)
{
    MistLight m;
    m.age = float(v.z >> 24);
    m.glows = mistUnpack(v.x); m.lamps = mistUnpack(v.y);
    m.blocked = m.lamps * (1.0 - MIST_LEFT(float3(v.z & 255u, (v.z >> 8) & 255u, (v.z >> 16) & 255u)));
    return m;
}
uint3 mistKeep(MistLight m, float by)
{
    uint3 left = uint3(saturate((1.0 + MIST_UNDER - m.blocked / max(m.lamps, 1e-12)) / (1.0 + MIST_UNDER)) * 255.0 + by);
    left = min(left, 255u);
    return uint3(mistPack(m.glows, by), mistPack(m.lamps, by), left.x | left.y << 8 | left.z << 16 | uint(clamp(m.age, 0.0, 255.0)) << 24);
}
// Between the cells around a place, of those that are known.
MistLight mistAt(uint side, float3 at)
{
    MistLight o = (MistLight)0;
    int3 base = int3(floor(at - 0.5));
    float3 f = at - 0.5 - float3(base);
    float total = 0.0;
    [loop] for (uint i = 0u; i < 8u; i++)
    {
        uint3 k = uint3(i & 1u, (i >> 1) & 1u, i >> 2);
        float3 part = lerp(1.0 - f, f, float3(k));
        float w = part.x * part.y * part.z;
        if (!(w > 1e-3)) continue;
        uint3 v = world.Load3(mistCell(uint3(clamp(base + int3(k), 0, int3(MIST_X, MIST_Y, MIST_Z) - 1)), side));
        if (!(v.z >> 24)) continue;
        MistLight m = mistOf(v);
        o.glows += m.glows * w; o.lamps += m.lamps * w; o.blocked += m.blocked * w; o.age += m.age * w; total += w;
    }
    if (!(total > 0.0)) return o;
    total = 1.0 / total;
    o.glows *= total; o.lamps *= total; o.blocked *= total; o.age *= total;
    return o;
}

// Point 5 (Fog): Jendersie-d'Eon (2023) Mie phase + lazy multi-scatter & volumetric sun-shaft state (<= 30 MiB).
#include "mie.hlsli"
#define FOG_EXTRA_MAGIC 0x464f4735u // "FOG5"
#define FOG_EXTRA_HEAD 256u
#define FOG_EXTRA_CELL_SOLID 0x80000000u // cell lies behind solid geometry (blocks multi-scatter diffusion across walls)
#define FOG_EXTRA_FLAG_AGAIN 1u
#define FOG_EXTRA_FLAG_SHAFTS 2u
#define MIST_MS_ALBEDO 0.82 // single-scatter fog albedo (< 1.0 -> unconditional energy conservation)
#define MIST_MS_MOST 16.0   // exposure-normalized luminance cap for multi-scatter halos (T11 HDR safe)
#define MIST_SHAFT_MOST 24.0 // exposure-normalized luminance cap for volumetric sun shafts (T11 HDR safe)

// Header (256 bytes): 0 magic, 4 tick, 8 scatterSide (0 or 1), 12 active flags (FOG_EXTRA_FLAG_*).
// Followed by 2 ping-pong grids of MIST_CELLS x 8 bytes:
//   word0: mistPack(scatterRgb) — multi-scattered radiance (order >= 2) passing through cell, exposure-scaled
//   word1: sunVis.r (8) | sunVis.g (8) | sunVis.b (8) | shaftAge (7, 0..127) | solid (bit 31)
uint fogExtraCell(uint3 c, uint side)
{
    return FOG_EXTRA_HEAD + ((side & 1u) * MIST_CELLS + (c.y * MIST_X + c.x) * MIST_Z + c.z) * 8u;
}

struct FogExtra { float3 scatter; float3 sunVis; float shaftAge; bool solid; };

FogExtra fogExtraUnpack(uint2 v)
{
    FogExtra e;
    e.scatter = mistUnpack(v.x);
    e.sunVis = float3(v.y & 255u, (v.y >> 8) & 255u, (v.y >> 16) & 255u) * (1.0 / 255.0);
    e.shaftAge = float((v.y >> 24) & 127u);
    e.solid = (v.y & FOG_EXTRA_CELL_SOLID) != 0u;
    return e;
}

uint2 fogExtraPack(FogExtra e, float by)
{
    uint3 sv = min(uint3(saturate(e.sunVis) * 255.0 + by), 255u);
    uint age = min(uint(clamp(e.shaftAge, 0.0, 127.0)), 127u);
    return uint2(mistPack(e.scatter, by), sv.x | (sv.y << 8) | (sv.z << 16) | (age << 24) | (e.solid ? FOG_EXTRA_CELL_SOLID : 0u));
}

// Trilinear sample of FogExtra skipping solid-wall cells so multi-scatter and shafts never bleed across walls.
FogExtra fogExtraAt(RWByteAddressBuffer extra, uint side, float3 at)
{
    FogExtra o = (FogExtra)0;
    int3 base = int3(floor(at - 0.5));
    float3 f = at - 0.5 - float3(base);
    float total = 0.0, shaftTotal = 0.0;
    [loop] for (uint i = 0u; i < 8u; i++)
    {
        uint3 k = uint3(i & 1u, (i >> 1) & 1u, i >> 2);
        float3 part = lerp(1.0 - f, f, float3(k));
        float w = part.x * part.y * part.z;
        if (!(w > 1e-3)) continue;
        uint2 v = extra.Load2(fogExtraCell(uint3(clamp(base + int3(k), 0, int3(MIST_X, MIST_Y, MIST_Z) - 1)), side));
        if ((v.y & FOG_EXTRA_CELL_SOLID) != 0u) continue;
        FogExtra e = fogExtraUnpack(v);
        o.scatter += e.scatter * w;
        total += w;
        if (e.shaftAge > 0.0)
        {
            o.sunVis += e.sunVis * w;
            o.shaftAge += e.shaftAge * w;
            shaftTotal += w;
        }
    }
    if (total > 0.0) o.scatter /= total;
    if (shaftTotal > 0.0) { o.sunVis /= shaftTotal; o.shaftAge /= shaftTotal; }
    o.solid = !(total > 0.0);
    return o;
}

// Near edges stay with the engine's shadow maps (finer than the mist grid); mid-field shares 50/50 with ray-traced shafts
// (which know leaves, curtains, tinted glass and people), blending smoothly back to 100% engine past FOG_FAR.
float fogShaftMapShare(float z)
{
    float mid = smoothstep(4.0, 12.0, z) * (1.0 - smoothstep(105.0, 140.0, z));
    return 1.0 - 0.5 * mid;
}

