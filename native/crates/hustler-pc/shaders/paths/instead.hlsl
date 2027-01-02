// From VIPT by noasden (https://github.com/noasden/VIPT), GPL-3.0-or-later, changed for NEAT.
// Puts the path traced light in the places the title's own final shading
// reads. Each entry runs on the root signature of one of the title's passes,
// right after it:
//  putLight    34fb51b8a0312e82, its filter of the indirect light
//  putWaves    the same pass, the light that waves throw on what is above them
//  putGleam    71883e40620a567a, its filter of the reflections
//  putGleamB   dce085c07b9414b6, the blur after that (-DBLUR)
//  lampsKnown, lampsTaken  307e048e4cdd99d4, its lamps of each tile
//  lampsKnown, lampsTold   before 96ccb14ef981fd85, its first rays to those lamps
//  wideCone    117143a278e9a631, what it takes to hide a pixel's mirror
//  fogLight, airKnown  9c15f00bc28065f6, the last over the lamps in its haze
//  fogSlices   c7feccae4e01e454, the last that fills the volume of its haze
//  noProbes    b538852f58c99307, where it puts its light probes
//  noTiles     2cc4c197ee29e291, its lists of the tiles that mirror
//  tellWanted  6d7fe7745ab9c6d8 and its like, its rays for what mirrors
#include "shared.hlsli"
cbuffer UserData : register(b0, space0) { uint4 ud[3]; };
#ifdef FOG
cbuffer CbMain : register(b128, space1) { uint4 cbMain_d[172]; };
#elif defined(WANTED)
cbuffer CbMain : register(b128, space1) { uint4 cbMain_d[49]; };
#elif defined(FOG_SLICES)
cbuffer CbCam : register(b128, space1) { uint4 cbCam_d[30]; };
#elif !defined(FAR)
cbuffer CbMain : register(b128, space1) { uint4 cbMain_d[43]; };
#endif
RWByteAddressBuffer worldBytes : register(u247, space1);
#include "bounds.hlsli"
#ifdef TABLES
ByteAddressBuffer lists : register(t252, space1);
#endif

uint pack9e5(float3 rgb)
{
    float3 c = min(max(rgb, 0.0), 65408.0);
    float m = max(1.52587891e-05, max(c.x, max(c.y, c.z)));
    uint e = (asuint(m) + 125845504u) & 2139095040u;
    float b = asfloat(e);
    uint r = asuint(b + c.x) & 511u;
    return ((e << 4) + 268435456u) | (asuint(b + c.z) << 18) | ((asuint(b + c.y) & 511u) << 9) | r;
}
float3 unpack9e5(uint v)
{
    float s = exp2(float(v >> 27) - 24.0);
    return float3(v & 511u, (v >> 9) & 511u, (v >> 18) & 511u) * s;
}
// Whether this pixel takes ours: by how much, 0 where the title's stays.
float share(uint2 id, uint2 full)
{
    uint2 f = world.Load2(16);
    if (world.Load(4) != MAGIC || world.Load(OFF_PATH + 392u) == 0u || any(full != f.xy) || any(id >= f.xy) || f.x * f.y > PIXELS) return 0.0;
    float z = asfloat(world.Load(OFF_FG + (id.y * f.x + id.x) * 16u));
    return z > 0.0 ? saturate((FAR_FADE - z) / (0.2 * FAR_FADE)) : 0.0;
}

// What of the title's own work was left out: its places hold nothing then.
uint cut() { return world.Load(112); }
bool bare(uint2 id, uint2 full)
{
    uint2 f = world.Load2(16);
    return all(full == f.xy) && all(id < f.xy) && !(asfloat(world.Load(OFF_FG + (id.y * f.x + id.x) * 16u)) > 0.0);
}

#ifdef LIGHT
Texture2D<uint4> giFlags : register(t12, space2);
RWTexture2D<float4> lightFloat : register(u6, space2);
RWTexture2D<float4> lightPacked : register(u7, space2);
RWTexture2D<float4> thruPacked : register(u4, space2);
RWTexture2D<float4> thruFloat : register(u5, space2);
cbuffer CbTone : register(b131, space1) { uint4 cbTone_d[43]; };
[numthreads(8, 8, 1)]
void putLight(uint3 id : SV_DispatchThreadID)
{
    uint2 full = uint2(asfloat(cbMain_d[1].xy) + 0.5);
    if (all(id.xy == 0u)) { MARK(4u) world.Store2(OFF_PATH + 404u, full); }
    float part = share(id.xy, full);
    bool packed = cbMain_d[2].w != 0u;
    bool tight = cbTone_d[42].x != 0u, empty = (cut() & 4u) != 0u;
    if (empty && bare(id.xy, full))
    {
        if (packed) lightPacked[id.xy] = asfloat(pack9e5(0.0)).xxxx; else lightFloat[id.xy] = 0.0;
        if (tight) thruPacked[id.xy] = asfloat(pack9e5(0.0)).xxxx; else thruFloat[id.xy] = 0.0;
    }
    if (part <= 0.0) return;
    float3 was = packed ? unpack9e5(asuint(lightPacked[id.xy].x)) : lightFloat[id.xy].rgb;
    float4 kept = unpackHalf4(world.Load2(OFF_LIGHT + (id.y * full.x + id.x) * 8u));
    uint beside = world.Load(OFF_THRU + (id.y * full.x + id.x) * 4u);
    // People's was smoothed ("skin"), and lies in the other place.
    bool skin = kept.w > 0.5 && beside != 0xffffffffu;
    float3 ours = skin ? unpack9e5(beside) : kept.rgb;
    if (all((id.xy & 15u) == 7u))
    {
        world.InterlockedAdd(OFF_PATH + 440u, uint(min(lum(was) * 4096.0, 262143.0)));
        world.InterlockedAdd(OFF_PATH + 444u, uint(min(lum(ours) * 4096.0, 262143.0)));
        world.InterlockedAdd(OFF_PATH + 448u, 1u);
    }
    if (empty) was = ours;
    // What lies under a varnish, water or the sheen of cloth.
    if (giFlags.Load(int3(id.xy, 0)).y & 8u)
    {
        float3 behind = tight ? unpack9e5(asuint(thruPacked[id.xy].x)) : thruFloat[id.xy].rgb;
        uint v = skin ? 0xffffffffu : beside;
        // Not known before this frame: about what comes to its front.
        float3 far_ = v != 0xffffffffu ? unpack9e5(v) : cut() & 5u ? 0.6 * ours : behind;
        behind = lerp(behind, far_, part);
        if (tight) thruPacked[id.xy] = asfloat(pack9e5(behind)).xxxx; else thruFloat[id.xy] = float4(behind, 0.0);
    }
    else if (empty) { if (tight) thruPacked[id.xy] = asfloat(pack9e5(0.0)).xxxx; else thruFloat[id.xy] = 0.0; }
    ours = lerp(was, ours, part);
    if (packed) lightPacked[id.xy] = asfloat(pack9e5(ours)).xxxx;
    else lightFloat[id.xy] = float4(ours, 0.0);
}
#endif

#ifdef WAVES
// The title lets moving patches of light play on hulls, piers and quays where water
// lies below. How strong they are its light probes tell: how high above the water
// a place is, how much of the sun and of the sky the waves send there (6, 5 and 5
// bits, for every other pixel). Those probes are left out while ours is the light
// (CUT 1), and what they last knew would be read again at places that change with
// each frame: that flickers. This works the same out from where water was seen
// ("tides", glass.hlsl), with the same ways for every pixel in every frame.
RWTexture2D<float4> waves : register(u10, space2);
cbuffer CbAll : register(b129, space1) { uint4 cbAll_d[181]; };
cbuffer CbTone : register(b131, space1) { uint4 cbTone_d[43]; };
// How surely there is water of this level around here, and how much of it has sun.
float2 waterAt(float2 at, float level)
{
    float2 f = at - 0.5;
    int2 base = int2(floor(f));
    f -= float2(base);
    float2 sum = 0.0;
    [unroll] for (uint i = 0u; i < 4u; i++)
    {
        int2 c = base + int2(i & 1u, i >> 1);
        uint2 had = world.Load2(shoreAt(c));
        if ((had.x & 255u) != shoreTag(c) || !(abs(asfloat(had.y) - level) < 1.0)) continue;
        float w = ((i & 1u) ? f.x : 1.0 - f.x) * ((i >> 1) ? f.y : 1.0 - f.y) * saturate(float(had.x >> 24) / 12.0);
        sum += float2(w, w * float((had.x >> 16) & 255u) / 255.0);
    }
    return sum;
}
bool levelAt(float2 at, out float level)
{
    float2 f = at / SHORE_WIDE;
    int2 mid = int2(floor(f));
    float best = 0.0;
    level = 0.0;
    [loop] for (int i = 0; i < 9; i++)
    {
        int2 c = mid + int2(i % 3 - 1, i / 3 - 1);
        uint2 had = world.Load2(wideAt(c));
        if ((had.x & 255u) != wideTag(c) || (had.x >> 24) < 4u) continue;
        float w = saturate(1.6 - length(float2(c) + 0.5 - f));
        if (w > best) { best = w; level = asfloat(had.y); }
    }
    float near_ = level, sum = 0.0, all_ = 0.0;
    if (!(best > 0.0)) return false;
    [loop] for (int j = 0; j < 9; j++)
    {
        int2 c = mid + int2(j % 3 - 1, j / 3 - 1);
        uint2 had = world.Load2(wideAt(c));
        if ((had.x & 255u) != wideTag(c) || (had.x >> 24) < 4u || !(abs(asfloat(had.y) - near_) < 1.0)) continue;
        float w = saturate(1.6 - length(float2(c) + 0.5 - f));
        sum += w * asfloat(had.y); all_ += w;
    }
    level = all_ > 0.0 ? sum / all_ : near_;
    return isfinite(level);
}
// How strong the title has them here: a map of the world tells.
float wavesHere(float2 at)
{
    uint3 had = world.Load3(OFF_WORN + 48u); // "materials"
    if (world.Load(976) == 0u || had.x == 0u || had.x >= 606783u || int(had.z) <= 0) return 0.0;
    ByteAddressBuffer about = ResourceDescriptorHeap[had.x];
    Texture2D<float4> tells = ResourceDescriptorHeap[min(had.z & 0xfffffffu, 606782u)];
    float3 b = asfloat(about.Load3(836u + had.y));
    float2 uv = (at - b.xy) / (b.z - b.x), size;
    if (!all(uv >= 0.0) || !all(uv <= 1.0)) return 0.0;
    tells.GetDimensions(size.x, size.y);
    float2 p = uv * size - 0.5, f = frac(p);
    int2 q = int2(floor(p));
    float v = 0.0;
    [unroll] for (uint i = 0u; i < 4u; i++)
        v += tells.Load(int3(clamp(q + int2(i & 1u, i >> 1), 0, int2(size) - 1), 0)).z * ((i & 1u) ? f.x : 1.0 - f.x) * ((i >> 1) ? f.y : 1.0 - f.y);
    v *= asfloat(cbAll_d[118].x);
    return isfinite(v) ? saturate(v) : 0.0;
}
[numthreads(8, 8, 1)]
void putWaves(uint3 id : SV_DispatchThreadID)
{
    uint2 full = uint2(asfloat(cbMain_d[1].xy) + 0.5), p = id.xy * 2u;
    if (!(cut() & 1u) || any(p >= full)) return;
    uint2 known = world.Load2(16);
    if (any(known != full)) return;
    uint found = 63u;
    uint2 g = world.Load2(OFF_FG + (p.y * full.x + p.x) * 16u);
    float z = asfloat(g.x), level = 0.0, range = asfloat(cbAll_d[172].w);
    if (z > 0.0 && z < 80.0 && range > 0.0)
    {
        uint a = OFF_CAM + (world.Load(0) & 1u) * 96u;
        float2 uv = (float2(p) + 0.5) / float2(full);
        float3 at = (asfloat(world.Load3(a)) * (uv.x * 2.0 - 1.0) + asfloat(world.Load3(a + 16u)) * (1.0 - 2.0 * uv.y) + asfloat(world.Load3(a + 32u))) * z + asfloat(world.Load3(a + 48u));
        if (levelAt(at.xy, level) && at.z > level - 0.05 && at.z < level + range)
        {
            float3 n = unpackNormal(g.y), l = asfloat(world.Load3(48));
            float high = max(at.z - level, 0.02), lobe = asfloat(cbTone_d[29].w), sky = 0.0, sun = 0.0;
            if (!(lobe >= 0.0 && lobe < 0.98)) lobe = 0.6;
            [loop] for (uint i = 0u; i < 12u; i++)
            {
                float down = (float(i) + 0.5) / 12.0, wide = sqrt(1.0 - down * down), turn = 2.39996323 * float(i);
                float3 d = float3(cos(turn) * wide, sin(turn) * wide, -down);
                float front = saturate(0.5 + 4.0 * dot(n, d)), away = high / down;
                if (front <= 0.0 || away * wide > 60.0) continue;
                float2 has = waterAt(at.xy + d.xy * away, level);
                float k = 1.0 + lobe * lobe - 2.0 * lobe * dot(l, float3(d.xy, down));
                sky += front * has.x;
                sun += front * has.y * (1.0 - lobe * lobe) / (k * sqrt(k));
            }
            if (sky > 0.0)
            {
                float much = wavesHere(at.xy) / 12.0;
                found = uint(63.0 * saturate(high / range)) | uint(31.0 * saturate(sun * much) + 0.5) << 6 | uint(31.0 * saturate(sky * much) + 0.5) << 11;
            }
        }
    }
    waves[id.xy] = asfloat(found).xxxx;
}
#endif

#ifdef GLEAM
#ifdef BLUR
RWTexture2D<float4> gleamFloat : register(u0, space2);
RWTexture2D<float4> gleamPacked : register(u1, space2);
#endif
[numthreads(8, 8, 1)]
void putGleam(uint3 id : SV_DispatchThreadID)
{
    uint2 full = uint2(asfloat(cbMain_d[3].xy) + 0.5);
    bool packed = cbMain_d[42].x != 0u;
#ifdef BLUR
    packed = packed && cbMain_d[40].z != 0u;
    if (all(id.xy == 0u)) { MARK(6u) world.Store3(OFF_PATH + 424u, uint3(full, packed)); }
#else
    if (all(id.xy == 0u)) { MARK(5u) world.Store3(OFF_PATH + 412u, uint3(full, packed)); }
    uint slot = lists.Load(((ud[1].y >> 5) << 2) + (packed ? 72u : 64u)) & 0xfffffffu;
    if (slot == 0u || slot >= 999999u) return;
    RWTexture2D<float4> gleamFloat = ResourceDescriptorHeap[slot], gleamPacked = ResourceDescriptorHeap[slot];
#endif
    float part = share(id.xy, full);
    if ((cut() & 2u) && bare(id.xy, full)) { if (packed) gleamPacked[id.xy] = asfloat(pack9e5(0.0)).xxxx; else gleamFloat[id.xy] = 0.0; }
    if (part <= 0.0) return;
    float3 was = packed ? unpack9e5(asuint(gleamPacked[id.xy].x)) : gleamFloat[id.xy].rgb;
    if (part >= 1.0) was = max(was, 0.0);
    uint idx = id.y * full.x + id.x;
    float3 ours = unpackHalf4(world.Load2(OFF_GLOW + idx * 8u)).rgb;
    // Dull skin & matte cloth specular smoothed by "skin" is staged in the idle half of OFF_HELD.
    float personW = f16tof32(world.Load(OFF_LIGHT + idx * 8u + 4u) >> 16);
    if (personW > 0.5 && personW < 2.5 && world.Load(OFF_THRU + idx * 4u) != 0xffffffffu && (world.Load(OFF_PLANE + idx * 4u) >> 22) > 256u)
        ours = unpack9e5(world.Load(heldAt(idx, (world.Load(0) & 1u) ^ 1u)));
#ifndef BLUR
    if ((world.Load(OFF_PATH + 392u) & 4u) == 0u) return;
    if (all((id.xy & 15u) == 7u))
    {
        world.InterlockedAdd(OFF_PATH + 452u, uint(min(lum(was) * 4096.0, 262143.0)));
        world.InterlockedAdd(OFF_PATH + 456u, uint(min(lum(ours) * 4096.0, 262143.0)));
    }
#endif
    ours = lerp(was, ours, part);
    if (packed) gleamPacked[id.xy] = asfloat(pack9e5(ours)).xxxx;
    else gleamFloat[id.xy] = float4(ours, 0.0);
}
#endif

#ifdef CONE
// The final shading darkens the mirrors by how narrow this cone is. Ours come
// from rays that already met what is in the way: a full cone leaves them be.
RWTexture2D<float4> cone : register(u0, space2);
[numthreads(8, 8, 1)]
void wideCone(uint3 id : SV_DispatchThreadID)
{
    uint2 full; cone.GetDimensions(full.x, full.y);
    if (all(id.xy == 0u)) { MARK(8u) }
    if (any(id.xy >= full) || (world.Load(OFF_PATH + 392u) & 4u) == 0u) return;
    float4 v = cone[id.xy];
    uint2 f = world.Load2(16);
    if (world.Load(4) == MAGIC && all(full == f.xy) && f.x * f.y <= PIXELS)
    {
        // As it was, for "light": it has the grass, the rays' scene has not.
        uint3 c = uint3(saturate(v.xyz) * 255.0 + 0.5);
        world.Store(OFF_FG + (id.y * f.x + id.x) * 16u + 12u, c.x | c.y << 8 | c.z << 16);
    }
    float part = share(id.xy, full);
    if (part <= 0.0) return;
    float3 way = v.xyz * 2.0 - 1.0;
    float size = length(way);
    way = size > 0.02 ? way / size : float3(0.0, 0.0, 1.0);
    cone[id.xy] = float4(way * lerp(size, 1.01, part) * 0.5 + 0.5, v.w);
}
#endif

#ifdef LAMPS
ByteAddressBuffer lampBuf : register(t0, space2);
ByteAddressBuffer shifts : register(t253, space1);
// What the title's rays to its lamps are told of them (`taken_lamps.hlsli` of its shaders): the frame it is said for and how many tiles a row has, the
// name each lamp of its list has among ours, and what "fitAt" has for each tile.
#define TOLD_OPEN 606789u
#define TOLD_NAMES 16u
#define TOLD_LAMPS 512u
#define TOLD_FIT 4096u
uint lampWord(uint at) { return lampBuf.Load(at + ((ud[1].w >> 28) & 12u)); }
[numthreads(32, 1, 1)]
void lampsNone(uint3 id : SV_DispatchThreadID)
{
    world.Store(OFF_PATH + id.x * 4u, 0u); world.Store(OFF_FAR + 16u + id.x * 4u, 0u);
    if (id.x == 0u) { MARK(7u) world.Store(OFF_FAR + 12u, world.Load(0)); world.Store(OFF_PATH + 396u, 0u); world.Store(OFF_PATH + 436u, 0x7f7fffffu); world.Store(OFF_PATH + 508u, 0u); world.Store(OFF_PATH + 504u, 0u); world.Store(OFF_PATH + 556u, 0u); }
}
// Which of the lamps the title lights the picture with are on our list.
[numthreads(64, 1, 1)]
void lampsKnown(uint3 id : SV_DispatchThreadID)
{
    uint size, i = id.x, at = i << 9;
    lampBuf.GetDimensions(size);
    RWByteAddressBuffer told = ResourceDescriptorHeap[TOLD_OPEN];
    if (i < TOLD_LAMPS) told.Store(TOLD_NAMES + i * 4u, 0xffffffffu);
    if (i >= 1024u || at + 512u > size || (world.Load(OFF_PATH + 392u) & 2u) == 0u) return;
    float3 place = asfloat(uint3(lampWord(at), lampWord(at + 4u), lampWord(at + 8u)));
    if (all(place == 0.0) || !all(isfinite(place))) return;
    // Those that light nobody but people ("ALIKE" of trace.hlsl) go, and none of ours comes in their place.
    if ((world.Load(OFF_PATH + 392u) & 16u) && (lampWord(at + 24u) & 0x20000u))
    {
        world.Store(OFF_NAME + i * 4u, 255u);
        world.InterlockedOr(OFF_PATH + (i >> 5) * 4u, 1u << (i & 31u));
        // (Taken, and on no tile's list: the title sends no rays to them.)
        if (i < TOLD_LAMPS) told.Store(TOLD_NAMES + i * 4u, 256u);
        return;
    }
    world.InterlockedAdd(OFF_PATH + 508u, 1u);
    uint count = min(world.Load(76), 256u);
    float nearest = 3e38;
    // The two lists name the same lamp differently: its reach, cone and size tell.
    uint3 own = uint3(asuint(f16tof32(lampWord(at + 12u) & 65535u)), lampWord(at + 28u), lampWord(at + 44u));
    uint mark = 0u, which = 255u, type = lampWord(at + 24u) >> 30;
    bool beside = false;
    // Both lists are of this frame: the same lamp lies in the very same place.
    [loop] for (uint k = 0; k < count; k++)
    {
        uint a = OFF_LAMP + k * LAMP_SIZE;
        uint v = world.Load(a + 76u);
        float away = distance(asfloat(world.Load3(a)), place);
        uint4 its = world.Load4(a + 56u);
        // Two lamps may share a place, a long one that makes a fitting shine and
        // a small one that lights the room: ours may have only one of them, and
        // the other is not to go with it.
        if (away < 0.02 && (world.Load(a + 28u) != type || its.z != own.z || (world.Load(a + 12u) != own.x && its.x != own.y))) { beside = true; continue; }
        away += world.Load(a + 12u) == own.x && its.x == own.y ? 0.0 : 0.01;
        if (away < 0.02 && away < nearest) { mark = v; which = k; }
        nearest = min(nearest, away);
    }
    world.InterlockedMin(OFF_PATH + 436u, asuint(nearest));
    if (mark != 0u) world.InterlockedAdd(OFF_PATH + 504u, 1u);
    else if (beside) world.InterlockedAdd(OFF_PATH + 556u, 1u);
    world.Store(OFF_NAME + i * 4u, which);
    if (mark == 0u || (mark & 1u)) return;
    uint slot;
    world.InterlockedAdd(OFF_PATH + 396u, 1u, slot);
    if (slot >= 256u) return;
    // Its place in the world, for the next frame's light to shine with it. The
    // title stops only once ours did: neither both nor none, or it flickers.
    // (The lowest bit: it throws no shadow in the title. This list is sure to say so.)
    world.Store4(OFF_GONE + slot * 16u, uint4(asuint(place + asfloat(world.Load3(80))), (mark & ~3u) | (lampWord(at + 24u) & 0x10000000u ? 0u : 1u)));
    if ((mark & 2u) == 0u)
    {
        world.InterlockedOr(OFF_PATH + (i >> 5) * 4u, 1u << (i & 31u));
        if (i < TOLD_LAMPS) told.Store(TOLD_NAMES + i * 4u, which);
    }
}
// Said before the title's first rays to its lamps: those that "lampsTaken" takes out of its tiles need none. By the number of the title's frame, so that
// what was said once does not count for another one.
[numthreads(8, 8, 1)]
void lampsTold(uint3 id : SV_DispatchThreadID)
{
    RWByteAddressBuffer told = ResourceDescriptorHeap[TOLD_OPEN];
    uint width = world.Load(16), wide = (width + 7u) >> 3;
    if (all(id.xy == 0u))
    {
        uint slot = min(lists.Load(((ud[1].x + 768u) >> 5) << 2), 999999u);
        ByteAddressBuffer scene = ResourceDescriptorHeap[slot];
        told.Store2(0u, uint2((world.Load(OFF_PATH + 392u) & 2u) ? scene.Load((1808u + shifts.Load(slot << 2)) & ~3u) : 0u, wide));
    }
    if (id.x < wide) told.Store2(TOLD_FIT + (id.y * wide + id.x) * 8u, world.Load2(fitAt(id.xy, width)));
}
// Takes them out of every tile's lamps: ours light the pixel already.
[numthreads(8, 8, 1)]
void lampsTaken(uint3 id : SV_DispatchThreadID)
{
    if (all(id.xy == 0u))
    {
        RWByteAddressBuffer told = ResourceDescriptorHeap[TOLD_OPEN];
        told.Store(0u, 0u);
    }
    uint slot = lists.Load(((ud[1].y >> 5) << 2) + 4u) & 0xfffffffu;
    if (slot == 0u || slot >= 999999u || (world.Load(OFF_PATH + 392u) & 2u) == 0u) return;
    RWTexture3D<float4> tiles = ResourceDescriptorHeap[slot];
    uint3 size; tiles.GetDimensions(size.x, size.y, size.z);
    if (any(id.xy >= size.xy)) return;
    uint range = asuint(tiles[uint3(id.xy, 0u)].x);
    if (range == 0xffffffffu) return;
    uint last = min(range >> 16, 31u);
    uint2 fit = world.Load2(fitAt(id.xy, world.Load(16)));
    [loop] for (uint k = range & 65535u; k <= last; k++)
    {
        if (k + 1u >= size.z) return;
        uint3 at = uint3(id.xy, k + 1u);
        uint v = asuint(tiles[at].x);
        if (v & ~world.Load(OFF_FAR + 16u + k * 4u)) world.InterlockedOr(OFF_FAR + 16u + k * 4u, v);
        uint taken = v & world.Load(OFF_PATH + k * 4u);
        // But for the lamp of a bulb this tile shows: ours leaves that one out here.
        if (any(fit != 0xffffffffu)) for (uint rest = taken; rest; rest &= rest - 1u)
        {
            uint bit = firstbitlow(rest), name = world.Load(OFF_NAME + (k * 32u + bit) * 4u);
            [unroll] for (uint f = 0u; f < 8u; f++) if (name < 255u && ((fit[f >> 2] >> ((f & 3u) * 8u)) & 255u) == name) taken &= ~(1u << bit);
        }
        uint left = v & ~taken;
        if (left != v) tiles[at] = asfloat(left).xxxx;
    }
}
#endif

#ifdef SAME
// Before our light: which of our lamps the title had in the last frame. Those
// are ours to shine on what the picture shows; it leaves them out in this one.
[numthreads(64, 1, 1)]
void lampsSame(uint3 id : SV_DispatchThreadID)
{
    if (id.x >= min(world.Load(76), 256u)) return;
    uint a = OFF_LAMP + id.x * LAMP_SIZE, v = world.Load(a + 76u), count = min(world.Load(OFF_PATH + 396u), 256u);
    float3 p = asfloat(world.Load3(a)) + asfloat(world.Load3(80));
    bool gone = false, same = false, plain = false;
    [loop] for (uint k = 0; k < count && !same; k++)
    {
        uint4 g = world.Load4(OFF_GONE + k * 16u);
        float away = distance(asfloat(g.xyz), p);
        same = (g.w & ~3u) == (v & ~3u) && away < SAME_LAMP;
        if (same || (away < 0.1 && !gone)) plain = (g.w & 1u) != 0u;
        gone = gone || same || away < 0.1;
    }
    world.Store(a + 76u, gone ? v & ~2u : v | 2u);
    if (plain) world.Store(OFF_CLIP + id.x * 256u, world.Load(OFF_CLIP + id.x * 256u) | LAMP_PLAIN);
}
#endif

#ifdef PROBES
// Every pixel has light of its own: none of the title's probes is worth its
// rays for that. They are marked as it marks those that look at the sky.
// But where these rays end the title keeps the light of its walls and streets
// (its cache in five grids around the camera), and only for 64 frames after a
// ray asked. Its haze takes that light and asks for none: without any probe the
// haze had an eighth less light at dawn, for more and more of its rays found
// nothing. So a quarter of them stays, others in each frame, and what their
// rays meet is counted by nobody ("noHits").
cbuffer CbTile : register(b129, space1) { uint4 cbTile_d[32]; };
RWByteAddressBuffer probes : register(u0, space2);
[numthreads(8, 8, 1)]
void noProbes(uint3 id : SV_DispatchThreadID)
{
    uint2 count = cbTile_d[4].xy;
    if (all(id.xy == 0u)) { MARK(9u) }
    if (any(id.xy >= count) || ((id.x & 1u) | (id.y & 1u) << 1) == ((world.Load(0) + (world.Load(0) >> 2)) & 3u)) return;
    probes.Store((id.y * count.x + id.x) * 12u + ((ud[1].z >> 20) & 12u) + 4u, 0xbf800000u);
}
#endif

#ifdef HITS
// How many of these rays met what kind of material: from that the title makes the
// numbers of groups of some hundred programs that shade what was met. None does.
RWByteAddressBuffer hits : register(u0, space2);
[numthreads(64, 1, 1)]
void noHits(uint id : SV_DispatchThreadID)
{
    if (id == 0u) { MARK(18u) }
    if (id < 16385u) hits.Store(((ud[1].z >> 28) & 12u) + id * 4u, 0u);
}
#endif

#ifdef TILES
// No tile left for its rays and filters of what the picture mirrors.
RWByteAddressBuffer tilesA : register(u0, space2);
RWByteAddressBuffer tilesB : register(u1, space2);
[numthreads(4, 1, 1)]
void noTiles(uint3 id : SV_DispatchThreadID)
{
    if (id.x == 0u) { MARK(10u) }
    tilesA.Store(id.x * 32u + ((ud[2].z >> 28) & 12u), 0u);
    tilesB.Store(id.x * 32u + ((ud[2].z >> 26) & 12u), 0u);
}
#endif

#ifdef WANTED
// The title's rays for its mirrors write down which things they met, 8 bytes each: its name and the frame. It has the pictures, the glow and the colours of
// those at hand then, as of what the camera sees. Without these rays that is for ours to do (OFF_WANTED). A thing counts if its material says so (the first
// half), or a mark on it where the title lists what stands where, far and near (the second; as many as its programs can count).
ByteAddressBuffer things : register(t0, space2);
ByteAddressBuffer farOnes : register(t1, space2);
ByteAddressBuffer nearOnes : register(t2, space2);
RWByteAddressBuffer told : register(u0, space2);
void tell(uint thing)
{
    told.Store2(thing * 8u + ((ud[2].z >> 28) & 12u), uint2(things.Load(thing * 68u + 24u + ((ud[2].z >> 26) & 12u)), cbMain_d[48].z));
}
void tellIf(uint half_, uint thing)
{
    uint last = world.Load(OFF_WANTED + (half_ * THINGS + thing) * 4u);
    if (last != 0u && world.Load(0) - last < WANTED_FOR) tell(thing);
}
void tellMarked(uint said) { if (said & 0x40000000u) tellIf(1u, (said >> 10) & (THINGS - 1u)); }
[numthreads(128, 1, 1)]
void tellWanted(uint3 id : SV_DispatchThreadID)
{
    if (world.Load(4) != MAGIC) return;
    if (id.x < THINGS) tellIf(0u, id.x);
    tellMarked(farOnes.Load(id.x * 64u + 48u + ((ud[2].z >> 24) & 12u)));
    tellMarked(nearOnes.Load(id.x * 64u + 48u + ((ud[2].z >> 22) & 12u)));
}
#endif

#ifdef FAR
// Each lamp of the title's lists of the picture that its rays do not know (OFF_FAR), on its last
// pass over the lamps that shine in the haze (9c15f00bc28065f6), which has them all and their colours.
ByteAddressBuffer pictured : register(t0, space2);
ByteAddressBuffer hues : register(t2, space2);
uint lightWord(uint at) { return pictured.Load(at + ((ud[2].x >> 28) & 12u)); }
uint hueShift() { return (ud[2].x >> 24) & 12u; }
#include "lamp.hlsli"
uint mixed(uint x) { x ^= x >> 16; x *= 0x7feb352du; x ^= x >> 15; x *= 0x846ca68bu; return x ^ (x >> 16); }
[numthreads(64, 1, 1)]
void farLamps(uint3 id : SV_DispatchThreadID)
{
    uint i = id.x, at = i << 9, now = world.Load(0);
    if (i >= 1024u || world.Load(4) != MAGIC || world.Load(OFF_FAR + 12u) != now || !((world.Load(OFF_FAR + 16u + (i >> 5) * 4u) >> (i & 31u)) & 1u)) return;
    uint size;
    pictured.GetDimensions(size);
    if (at + 512u > size) return;
    if (world.Load(OFF_NAME + i * 4u) < world.Load(OFF_FAR + 4u)) return;
    float4 colour = asfloat(hues.Load4(((lightWord(at + 16) & 511u) << 4) + hueShift()));
    float3 pos = lampPlace(at), rgb = lampColour(at, colour);
    float r2 = lampSize2(at), bounce = lampBounce(at, asfloat(world.Load(OFF_FAR + 8u)));
    if (!all(isfinite(rgb)) || !all(isfinite(pos)) || !(lum(rgb) * r2 > 0.0) || (lightWord(at + 24) & 0x20000u)) return;
    float3 place = pos + asfloat(world.Load3(80));
    int3 q = int3(floor(place * 10.0));
    uint what = mixed(lightWord(at + 12) ^ mixed(lightWord(at + 28) ^ mixed(lightWord(at + 44) ^ lightWord(at + 24) >> 30)));
    uint key = mixed(uint(q.x) ^ mixed(uint(q.y) ^ mixed(uint(q.z) ^ what))) | 1u;
    [loop] for (uint k = 0; k < 8u; k++)
    {
        uint slot = (key + k) % FAR_N, head = OFF_FAR_HEAD + slot * 32u, was;
        world.InterlockedCompareExchange(head, 0u, key, was);
        if (was != 0u && was != key) continue;
        uint2 past = world.Load2(head + 4u);
        world.Store2(head + 4u, uint2(now, was == 0u ? 1u : min(past.y + 1u, 255u)));
        world.Store4(head + 16u, uint4(asuint(place), what));
        uint body = OFF_FAR_BODY + slot * FAR_SIZE;
        lampKeep(at, body, body + LAMP_SIZE, body + 128u, pos, rgb, r2, bounce, 255u, true);
        return;
    }
}
#endif

#if defined(FOG) || defined(FOG_SLICES)
#include "mist.hlsli"
// The finer light of the haze ("mist", mist.hlsl), if its sums were made in this frame or the last: a scene can switch it off, and then the coarse one is all there is.
bool mistMade() { uint made = world.Load(OFF_MIST + 8u), tick = world.Load(0); return made != 0u && tick - made <= 1u && world.Load(4) == MAGIC; }
// All between the eye and a place in the picture that lies so far away: what the title lacks, the light of its lamps, and what of that is really there.
struct Mist { float3 light, lamps, left; };
Mist mistTo(float2 uv, float far)
{
    Mist o = (Mist)0;
    float2 at = uv * float2(MIST_X, MIST_Y) - 0.5, f = frac(at);
    float deep = min(mistSlice(far), float(MIST_Z) - 1e-3), part = frac(deep);
    uint k = uint(deep);
    // (The first cell has all the air before it, too.)
    if (k == 0u) part = saturate(far / mistDepth(1.0));
    [loop] for (uint i = 0u; i < 4u; i++)
    {
        uint2 beside = uint2(i & 1u, i >> 1), column = uint2(clamp(int2(floor(at)) + int2(beside), 0, int2(MIST_X, MIST_Y) - 1));
        float2 share = lerp(1.0 - f, f, float2(beside));
        float w = share.x * share.y;
        uint3 to = world.Load3(mistSum(uint3(column, k)));
        o.light += mistUnpack(to.x) * (w * part); o.lamps += mistUnpack(to.y) * (w * part); o.left += mistUnpack(to.z) * (w * part);
        if (k == 0u) continue;
        uint3 from = world.Load3(mistSum(uint3(column, k - 1u)));
        w *= 1.0 - part;
        o.light += mistUnpack(from.x) * w; o.lamps += mistUnpack(from.y) * w; o.left += mistUnpack(from.z) * w;
    }
    return o;
}
// The title's light with its lamps' only as far as it gets there: "before" is what it had without them. What they give beyond our own sum of them, as one that is
// not among ours or lies far away, stays (but for a quarter more: a little of that is how roughly the sum is made).
float3 lampsLeft(float3 now, float3 before, Mist m)
{
    float3 lamps = max(now - before, 0.0), gone = max(m.lamps - m.left, 0.0) / max(max(m.lamps, 0.8 * lamps), 1e-12);
    return all(isfinite(gone)) ? now - lamps * saturate(gone) : now;
}
#endif

#define FOG_AMOUNT 0.9
#ifdef FOG
// The haze in the title's own picture of it, on its last pass over the lamps
// that shine in it: how much of the light all around each stretch of air
// sends to the eye, by how much the title lets through before and after it.
ByteAddressBuffer farBuf : register(t128, space1);
Texture3D<float4> letThrough : register(t9, space2);
Texture2D<float4> ends : register(t15, space2);
Texture2D<float4> nearEnds : register(t18, space2);
RWTexture3D<float4> lampAir : register(u0, space2); // what the title's lamps add to each slice of its volume
RWTexture2D<float4> airNear : register(u1, space2);
RWTexture2D<float4> airAll : register(u2, space2);
uint mixed(uint x) { x ^= x >> 16; x *= 0x7feb352du; x ^= x >> 15; x *= 0x846ca68bu; return x ^ (x >> 16); }
[numthreads(8, 8, 1)]
void fogLight(uint3 id : SV_DispatchThreadID)
{
    uint2 made = world.Load2(OFF_FOG), size;
    uint tick = max(made.x, made.y), side = made.y > made.x ? 1u : 0u;
    if (all(id.xy == 0u)) { MARK(12u) }
    airAll.GetDimensions(size.x, size.y);
    if (any(id.xy >= size) || world.Load(4) != MAGIC || tick == 0u || tick + 3u < world.Load(0)) return;
    float2 uv = (float2(id.xy) + 0.5) * 2.0 * asfloat(cbMain_d[27].xy);
    if (any(uv >= 1.0)) return;
    uint shift = (ud[2].x & 3u) << 2;
    float2 rule = asfloat(farBuf.Load2(592u + shift));
    float reach = asfloat(farBuf.Load(576u + shift)), end = min(ends.Load(int3(id.xy, 0)).y, FOG_FAR), close = nearEnds.Load(int3(id.xy, 0)).x;
    if (!(end > FOG_NEAR) || !(reach > 0.0)) return;
    bool split = asuint(close) != 0xffffffffu;
    [branch] if (mistMade())
    {
        Mist all_ = mistTo(uv, end), part_ = (Mist)0;
        if (split) part_ = mistTo(uv, min(max(close, 0.0), end));
        float3 whole = airAll[id.xy].rgb, front = airNear[id.xy].rgb;
        // What the title had before its lamps shone in it, if that was kept in this very frame.
        uint index = id.y * size.x + id.x;
        uint3 kept = world.Load3(OFF_MIST + 16u);
        if (kept.x == world.Load(0) && all(kept.yz == size) && index < MIST_HAD)
        {
            uint2 had = world.Load2(OFF_MIST_HAD + index * 8u);
            float3 before = mistUnpack(had.x), lit = whole;
            whole = lampsLeft(whole, before, all_);
            if (split) front = lampsLeft(front, mistUnpack(had.y), part_);
            if (all((id.xy & 7u) == 3u))
            {
                world.InterlockedAdd(OFF_HAZY, uint(clamp(lum(lit - before) * 4096.0, 0.0, 65535.0)));
                world.InterlockedAdd(OFF_HAZY + 4u, uint(clamp(lum(lit - whole) * 4096.0, 0.0, 65535.0)));
                world.InterlockedAdd(OFF_HAZY + 8u, uint(clamp(lum(all_.light) * (FOG_AMOUNT * 4096.0), 0.0, 65535.0)));
                world.InterlockedAdd(OFF_HAZY + 12u, 1u);
            }
        }
        whole += all_.light * FOG_AMOUNT; front += part_.light * FOG_AMOUNT;
        if (all(isfinite(whole))) airAll[id.xy] = float4(whole, airAll[id.xy].w);
        if (split && all(isfinite(front))) airNear[id.xy] = float4(front, airNear[id.xy].w);
        return;
    }
    uint3 deep; letThrough.GetDimensions(deep.x, deep.y, deep.z);
    uint seed = mixed(id.x + id.y * 4096u + mixed(world.Load(0)));
    float2 u = float2(seed & 65535u, seed >> 16) / 65536.0;
    int2 column = clamp(int2(floor(uv * float2(deep.xy) - 0.5 + u)), 0, int2(deep.xy) - 1);
    int2 cell = clamp(int2(floor(uv * float2(FOG_X, FOG_Y) - 0.5 + u.yx)), 0, int2(FOG_X, FOG_Y) - 1);
    float3 sum = 0, part = 0, before = 1.0, light = 0;
    float from = 0.0;
    float2 theirs = asfloat(farBuf.Load2(1024u + shift));
    [loop] for (uint k = 0u; k <= FOG_Z; k++)
    {
        // The first step is all the air before the first cell.
        float z = min(fogDepth(float(k)), end);
        float w = saturate(rule.x * log2(saturate(z / reach) * rule.y + 1.0)) * float(deep.z) - 0.5;
        int s = int(floor(w));
        float3 t = lerp(letThrough.Load(int4(column, clamp(s, 0, int(deep.z) - 1), 0)).rgb, letThrough.Load(int4(column, clamp(s + 1, 0, int(deep.z) - 1), 0)).rgb, w - floor(w));
        if (!all(isfinite(t))) break;
        t = min(t, before);
        // (a cell that nothing is known of is as light as the one before it)
        float4 its = unpackHalf4(world.Load2(fogCell(uint3(cell, k > 0u ? k - 1u : 0u), side)));
        if (its.w > 0.0 && all(isfinite(its))) light = its.rgb;
        float3 add = light * (before - t) * oursInHaze(0.5 * (from + z), theirs);
        sum += add;
        // (of the last cell before a clear thing only what lies before that)
        if (split) part += add * saturate((close - from) / max(z - from, 1e-4));
        before = t; from = z;
        if (z >= end) break;
    }
    if (all((id.xy & 7u) == 3u))
    {
        world.InterlockedAdd(OFF_PATH + 516u, uint(min(lum(airAll[id.xy].rgb) * 4096.0, 65535.0)));
        world.InterlockedAdd(OFF_PATH + 520u, uint(min(lum(sum) * FOG_AMOUNT * 4096.0, 65535.0)));
        world.InterlockedAdd(OFF_PATH + 524u, 1u);
    }
    airAll[id.xy] += float4(sum * FOG_AMOUNT, 0.0);
    if (split) airNear[id.xy] += float4(part * FOG_AMOUNT, 0.0);
}
// Before the first of the title's passes over the lamps that shine in its haze: what its picture and the first slices of its volume have without them.
[numthreads(8, 8, 1)]
void mistBefore(uint3 id : SV_DispatchThreadID)
{
    uint2 size; airAll.GetDimensions(size.x, size.y);
    uint3 deep; lampAir.GetDimensions(deep.x, deep.y, deep.z);
    uint index = id.y * size.x + id.x, place = (id.y * deep.x + id.x) * MIST_DEEP;
    if (all(id.xy == 0u)) world.Store3(OFF_MIST + 16u, uint3(world.Load(0), size));
    if (all(id.xy < size) && index < MIST_HAD) world.Store2(OFF_MIST_HAD + index * 8u, uint2(mistPack(airAll[id.xy].rgb, 0.5), mistPack(airNear[id.xy].rgb, 0.5)));
    if (any(id.xy >= deep.xy) || deep.x * deep.y * MIST_DEEP > MIST_AIR) return;
    [loop] for (uint i = 0u; i < min(deep.z, MIST_DEEP); i++) world.Store(OFF_MIST_AIR + (place + i) * 4u, mistPack(lampAir[uint3(id.xy, i)].rgb, 0.5));
}
// And behind the last: what each slice of the volume has of them, for glass and rain that hang in it, only as far as it gets there. (As in "fogSlices".)
[numthreads(8, 8, 1)]
void mistLamps(uint3 id : SV_DispatchThreadID)
{
    uint3 deep; lampAir.GetDimensions(deep.x, deep.y, deep.z);
    uint tick = world.Load(0), side = world.Load(OFF_MIST + 4u) & 1u, place = (id.y * deep.x + id.x) * MIST_DEEP;
    if (all(id.xy == 0u)) { MARK(17u) }
    if (any(id.xy >= deep.xy) || deep.x * deep.y * MIST_DEEP > MIST_AIR || !mistMade() || world.Load(OFF_MIST + 16u) != tick) return;
    uint shift = (ud[2].x & 3u) << 2;
    float2 rule = asfloat(farBuf.Load2(592u + shift)), uv = (float2(id.xy) + 0.5) / float2(deep.xy);
    float reach = asfloat(farBuf.Load(576u + shift));
    if (!(reach > 0.0) || !all(rule > 0.0)) return;
    MistCamera is = mistFrom(MIST_THEIRS), its = mistFrom(mistCameraAt(side));
    float3 way = mistWay(is, uv);
    [loop] for (uint i = 0u; i < min(deep.z, MIST_DEEP); i++)
    {
        float4 has = lampAir[uint3(id.xy, i)];
        float3 lamps = max(has.rgb - mistUnpack(world.Load(OFF_MIST_AIR + (place + i) * 4u)), 0.0);
        if (!any(lamps > 0.01 * has.rgb) || !all(isfinite(lamps))) continue;
        float z = reach * (exp2((float(i) + 0.5) / (float(deep.z) * rule.x)) - 1.0) / rule.y;
        if (z > FOG_FAR) break;
        float3 at = mistPlace(its, way * z + (is.position - its.position));
        MistLight m = mistAt(side, float3(clamp(at.xy, 0.5, float2(MIST_X, MIST_Y) - 0.5), at.z));
        if (!(m.age > 0.0) || !any(m.lamps > 0.0)) continue;
        has.rgb -= lamps * saturate(m.blocked / max(m.lamps, 1e-12));
        lampAir[uint3(id.xy, i)] = has;
    }
}
// How much of the light the title's haze lets through, by the way's rise and length, for what
// is mirrored ("hazed", path.hlsl): 64 looks into that picture, others in each frame.
groupshared float4 gsLook[64 * AIR_FAR]; // what a kilometre takes; how much the look counts
groupshared float gsRise[64];
groupshared float2 gsHaze[64]; // the light of the haze itself before what is seen there, and how much of that it hides
groupshared float4 gsAir[AIR_UP * AIR_FAR];
[numthreads(64, 1, 1)]
void airKnown(uint lane : SV_GroupIndex)
{
    uint tick = world.Load(0), k, i;
    uint2 size; ends.GetDimensions(size.x, size.y);
    uint3 deep; letThrough.GetDimensions(deep.x, deep.y, deep.z);
    uint shift = (ud[2].x & 3u) << 2, seed = mixed(lane + mixed(tick));
    float2 rule = asfloat(farBuf.Load2(592u + shift)), uv = (float2(lane & 7u, lane >> 3) + float2(seed & 65535u, seed >> 16) / 65536.0) / 8.0;
    float reach = asfloat(farBuf.Load(576u + shift)), end;
    uint2 at = min(uint2(uv / max(2.0 * asfloat(cbMain_d[27].xy), 1e-6)), size - 1u);
    end = ends.Load(int3(at, 0)).y;
    uint a = OFF_CAM + (tick & 1u) * 96u;
    float3 way = asfloat(world.Load3(a)) * (uv.x * 2.0 - 1.0) + asfloat(world.Load3(a + 16u)) * (1.0 - 2.0 * uv.y) + asfloat(world.Load3(a + 32u));
    float long_ = length(way);
    bool ready = world.Load(4) == MAGIC && reach > 0.0 && long_ > 0.5 && long_ < 8.0;
    int2 column = clamp(int2(uv * float2(deep.xy)), 0, int2(deep.xy) - 1);
    gsRise[lane] = ready ? way.z / long_ : -9.0;
    gsHaze[lane] = 0.0;
    if (ready && end > 0.0)
    {
        float w = saturate(rule.x * log2(saturate(end / reach) * rule.y + 1.0)) * float(deep.z) - 0.5;
        int s = int(floor(w)), last = int(deep.z) - 1;
        float hides = 1.0 - lum(lerp(letThrough.Load(int4(column, clamp(s, 0, last), 0)).rgb, letThrough.Load(int4(column, clamp(s + 1, 0, last), 0)).rgb, w - floor(w)));
        float glow = lum(airAll[at].rgb);
        if (isfinite(hides) && isfinite(glow) && hides > 0.15) gsHaze[lane] = float2(glow, hides);
    }
    [loop] for (k = 0u; k < AIR_FAR; k++)
    {
        float far = AIR_NEAR * exp2(0.5 * float(k)), z = far / max(long_, 0.5);
        float4 look = 0.0;
        if (ready && z <= min(end, reach))
        {
            float w = saturate(rule.x * log2(saturate(z / reach) * rule.y + 1.0)) * float(deep.z) - 0.5;
            int s = int(floor(w)), last = int(deep.z) - 1;
            float3 t = lerp(letThrough.Load(int4(column, clamp(s, 0, last), 0)).rgb, letThrough.Load(int4(column, clamp(s + 1, 0, last), 0)).rgb, w - floor(w));
            // (thicker than this its last digits tell nothing)
            if (all(isfinite(t)) && all(t > 0.02)) look = float4(-log(min(t, 1.0)) * (1000.0 / far), 1.0);
        }
        gsLook[lane * AIR_FAR + k] = look;
    }
    GroupMemoryBarrierWithGroupSync();
    [loop] for (i = lane; i < AIR_UP * AIR_FAR; i += 64u)
    {
        float up = -0.15 + 0.1 * float(i / AIR_FAR);
        float4 sum = 0.0;
        [loop] for (k = 0u; k < 64u; k++)
        {
            float4 look = gsLook[k * AIR_FAR + i % AIR_FAR];
            sum += float4(look.rgb, 1.0) * (look.w * max(1.0 - abs(gsRise[k] - up) / 0.1, 0.0));
        }
        gsAir[i] = sum.w > 0.05 ? float4(sum.rgb / sum.w, 1.0) : 0.0;
    }
    GroupMemoryBarrierWithGroupSync();
    [loop] for (i = lane; i < AIR_UP * AIR_FAR; i += 64u)
    {
        // What this frame does not show, for the ground or for what stands there: as nearer
        // by on such a way, or as on the next one that is known, there or nearer by. (Dense haze
        // shows nothing that lies far, on no way: overhead it stayed as thin as before the rain.)
        float4 now = gsAir[i];
        uint far = i % AIR_FAR, up = i / AIR_FAR;
        [loop] for (k = 1u; k <= far && now.w == 0.0; k++) now = gsAir[i - k];
        [loop] for (k = 1u; k < AIR_UP && now.w == 0.0; k++)
            [loop] for (uint j = 0u; j <= far && now.w == 0.0; j++)
            {
                if (up >= k) now = gsAir[i - k * AIR_FAR - j];
                if (now.w == 0.0 && up + k < AIR_UP) now = gsAir[i + k * AIR_FAR - j];
            }
        uint2 had = world.Load2(airAt(up, far));
        float4 was = float4(f16tof32(had.x), f16tof32(had.x >> 16), f16tof32(had.y), f16tof32(had.y >> 16));
        bool kept = tick - world.Load(OFF_AIR) < 8u && was.w == 1.0 && all(isfinite(was));
        if (now.w == 0.0) now = kept ? was : 0.0;
        else if (kept) now.rgb = lerp(was.rgb, now.rgb, 0.1);
        uint3 h = f32tof16(clamp(now.rgb, 0.0, 60000.0));
        world.Store2(airAt(up, far), uint2(h.x | h.y << 16, h.z | (now.w > 0.0 ? 0x3c000000u : 0u)));
    }
    AllMemoryBarrierWithGroupSync();
    if (lane == 0u)
    {
        MARK(15u)
        // How light it is by itself, unexposed ("airLight", path.hlsl): where it hides enough of what stands behind it.
        float2 sum = 0.0;
        [loop] for (k = 0u; k < 64u; k++) sum += gsHaze[k];
        uint3 had = world.Load3(OFF_AIR);
        float glow = asfloat(had.y), exposure = asfloat(world.Load(28)), now = sum.y > 1.5 && exposure > 0.0 ? sum.x / (sum.y * exposure) : 0.0;
        if (now > 0.0 && isfinite(now))
        {
            bool kept = tick - had.x < 8u && tick - had.z < AIR_KEPT && glow > 0.0 && isfinite(glow);
            had.yz = uint2(asuint(kept ? lerp(glow, now, 0.2) : now), tick);
        }
        world.Store3(OFF_AIR, uint3(tick, had.yz));
        world.Store3(OFF_FOG + 16u, uint3(farBuf.Load2(1024u + shift), tick)); // ("fog", path.hlsl)
        world.Store4(OFF_HAZY + 16u, world.Load4(OFF_HAZY));
        world.Store4(OFF_HAZY, 0u);
        // How much more light it sends on than to the sides ("forward", path.hlsl): the title has one number for clear air and one for all that hangs in it.
        // Which there is more of tells how much a kilometre takes: clear air a thirtieth or so.
        uint2 near_ = world.Load2(airAt(2u, 6u));
        float2 most = asfloat(cbMain_d[72].xy);
        float takes = lum(float3(f16tof32(near_.x), f16tof32(near_.x >> 16), f16tof32(near_.y))), on = lerp(most.x, most.y, saturate(1.0 - 0.03 / max(takes, 1e-6)));
        world.Store(OFF_AIR + 12u, asuint((near_.y >> 16) && isfinite(on) ? clamp(on, 0.0, 0.9) : 0.0));
    }
}
#endif

#ifdef FOG_SLICES
// The same light once more, in the title's volume of its haze's light. The picture of the haze knows two distances for each pixel: that of what stands there and
// that of the nearest clear thing before it. What is neither, as the glass of a tower around every streak of rain, takes its haze from the volume, and came out
// dark there while only the picture had ours. This runs right behind the last pass that fills the volume: the title's blur of it, over its columns and over
// frames, comes after. How the slices lie: as in "fogLight", solved for the distance.
ByteAddressBuffer farBuf : register(t128, space1);
ByteAddressBuffer exposures : register(t129, space1); // the title's, and one through it: the volume's light is not exposed, that of the cells is
ByteAddressBuffer camBuf : register(t130, space1); // its camera, as "view" of gather.hlsl reads it
RWTexture3D<float4> through : register(u1, space2);
RWTexture3D<float4> shone : register(u2, space2);
RWByteAddressBuffer fogExtra : register(u246, space1);
bool fogExtraMade(uint now, out uint extraSide, out uint extraFlags)
{
    uint4 eh = fogExtra.Load4(0u);
    extraSide = eh.z & 1u;
    extraFlags = eh.w;
    return eh.x == FOG_EXTRA_MAGIC && now - eh.y <= 2u && eh.w != 0u;
}
// First the finer light, added up along each column of it from the eye on, by how much the haze takes on its way: for the volume here, and for the picture of the
// haze later ("fogLight"). What is known of it lies in the cells of a camera beside the picture's (mist.hlsli), and all of it may be of the last frame: whichever
// comes first in a frame, the title's haze or our light. By the title's own camera of this pass it comes to where the picture has it now.
groupshared float3 gsThrough[64], gsGlows[64], gsAround[64], gsLamps[64], gsLeft[64];
groupshared float3 gsLeast[64];
groupshared uint gsBits[6]; // a bit for each cell, 64 each: known by the coarse grid, known by the finer one, nothing to be read there
// Which of 64 cells up to this one has its bit, the last of them; 64 if none has.
uint lastOf(uint2 bits, uint2 upTo)
{
    bits &= upTo;
    return bits.y != 0u ? 32u + firstbithigh(bits.y) : bits.x != 0u ? firstbithigh(bits.x) : 64u;
}
[numthreads(64, 1, 1)]
void mistSums(uint3 group : SV_GroupID, uint lane : SV_GroupIndex)
{
    uint4 head = world.Load4(OFF_MIST);
    uint2 made = world.Load2(OFF_FOG);
    uint now = world.Load(0), tick = max(made.x, made.y), side = made.y > made.x ? 1u : 0u, i, known = 0u;
    uint3 deep; through.GetDimensions(deep.x, deep.y, deep.z);
    uint shift = (ud[2].x & 3u) << 2;
    float2 rule = asfloat(farBuf.Load2(592u + shift)), uv = (float2(group.xy) + 0.5) / float2(MIST_X, MIST_Y);
    float reach = asfloat(farBuf.Load(576u + shift));
    bool good = world.Load(4) == MAGIC && head.x != 0u && now - head.x < 3u && tick != 0u && now - tick < 3u && reach > 0.0 && all(rule > 0.0) && group.x < MIST_X && group.y < MIST_Y;
    uint from = (ud[2].x >> 2) & 12u;
    float4 c16 = asfloat(camBuf.Load4(from + 16u)), c32 = asfloat(camBuf.Load4(from + 32u));
    float2 c48 = asfloat(camBuf.Load2(from + 48u));
    float3 axes_[3] = { float3(c16.x, c16.w, c32.z), float3(c16.y, c32.x, c32.w), float3(c16.z, c32.y, c48.x) };
    MistCamera is = mistSeen(float4(axes_[0], asfloat(exposures.Load((ud[2].x & 12u) + 4u))), axes_[1], axes_[2], -asfloat(cbCam_d[12].xyz));
    good = good && all(isfinite(is.u + is.v + is.w + is.position)) && is.exposure > 0.0 && isfinite(is.exposure);
    float3 passes_ = 1.0, glows = 0.0, around = 0.0, lamps = 0.0, left = 0.0;
    if (good)
    {
        // How much the haze lets through up to the cell's far end.
        float w = saturate(rule.x * log2(saturate(mistDepth(float(lane) + 1.0) / reach) * rule.y + 1.0)) * float(deep.z) - 0.5;
        int low = clamp(int(floor(w)), 0, int(deep.z) - 1), high = min(low + 1, int(deep.z) - 1);
        float2 at = uv * float2(deep.xy) - 0.5, f = frac(at);
        passes_ = 0.0;
        [loop] for (i = 0u; i < 4u; i++)
        {
            int2 beside = int2(i & 1u, i >> 1);
            uint2 column = uint2(clamp(int2(floor(at)) + beside, 0, int2(deep.xy) - 1));
            float2 share = lerp(1.0 - f, f, float2(beside));
            passes_ += lerp(through[uint3(column, low)].rgb, through[uint3(column, high)].rgb, saturate(w - float(low))) * (share.x * share.y);
        }
        MistCamera its = mistFrom(mistCameraAt(head.y));
        float mid = mistDepth(float(lane) + 0.5);
        float3 viewWay = mistWay(is, uv);
        float3 place = mistPlace(its, viewWay * mid + (is.position - its.position));
        float3 clampedPlace = float3(clamp(place.xy, 0.5, float2(MIST_X, MIST_Y) - 0.5), place.z);
        MistLight m = mistAt(head.y & 1u, clampedPlace);
        if (m.age > 0.0)
        {
            float brighter = is.exposure / max(its.exposure, 1e-20);
            glows = m.glows * brighter; lamps = m.lamps * brighter; left = (m.lamps - m.blocked) * brighter;
            uint extraSide, extraFlags;
            if (fogExtraMade(now, extraSide, extraFlags))
            {
                FogExtra fe = fogExtraAt(fogExtra, extraSide, clampedPlace);
                if (!fe.solid)
                {
                    if ((extraFlags & FOG_EXTRA_FLAG_AGAIN) != 0u && all(isfinite(fe.scatter)))
                        glows += fe.scatter * brighter;
                    if ((extraFlags & FOG_EXTRA_FLAG_SHAFTS) != 0u && fe.shaftAge >= 1.0 && world.Load(60u) != 0u)
                    {
                        float rayShare = 1.0 - fogShaftMapShare(mid);
                        if (rayShare > 0.0)
                        {
                            float3 sunDir = asfloat(world.Load3(48u));
                            float3 sunRgb = asfloat(world.Load3(64u));
                            float cloud = saturate(asfloat(world.Load(380u)));
                            float g = clamp(asfloat(world.Load(OFF_AIR + 12u)), 0.0, 0.9);
                            uint2 airNear = world.Load2(airAt(2u, 6u));
                            float takes = (now - world.Load(OFF_AIR) <= 8u && (airNear.y >> 16) != 0u)
                                ? lum(float3(f16tof32(airNear.x), f16tof32(airNear.x >> 16), f16tof32(airNear.y))) : 0.0;
                            float phase = miePhase(dot(sunDir, normalize(viewWay)), g, mieDropletSize(isfinite(takes) ? takes : 0.0, 0.0));
                            float3 shaft = max(sunRgb * fe.sunVis, 0.0) * (cloud * phase * rayShare * is.exposure);
                            float level = max(asfloat(world.Load(124u)), 1e-4);
                            float shaftLum = lum(shaft);
                            if (shaftLum > MIST_SHAFT_MOST * level) shaft *= (MIST_SHAFT_MOST * level) / shaftLum;
                            if (all(isfinite(shaft))) glows += shaft;
                        }
                    }
                }
            }
            known |= 2u;
        }
        // What comes from walls and streets, between the coarse cells: those lie before the camera of their own frame.
        MistCamera coarse = mistPictures(tick);
        float3 there = mistWay(is, uv) * mid + (is.position - coarse.position);
        float away = max(dot(there, coarse.w), 0.05);
        float3 cells = float3(saturate(float2(dot(there, coarse.u), -dot(there, coarse.v)) / away * 0.5 + 0.5) * float2(FOG_X, FOG_Y), fogSlice(away)) - 0.5, g = frac(cells);
        float total = 0.0;
        [loop] for (i = 0u; i < 8u; i++)
        {
            int3 beside = int3(i & 1u, (i >> 1) & 1u, i >> 2);
            float3 share = lerp(1.0 - g, g, float3(beside));
            float4 its_ = unpackHalf4(world.Load2(fogCell(uint3(clamp(int3(floor(cells)) + beside, 0, int3(FOG_X, FOG_Y, FOG_Z) - 1)), side)));
            float part = share.x * share.y * share.z;
            if (its_.w > 0.0 && all(isfinite(its_))) { around += its_.rgb * part; total += part; }
        }
        if (total > 1e-3) { around *= is.exposure / (total * max(coarse.exposure, 1e-20)); known |= 1u; }
        float ours = oursInHaze(mid, asfloat(farBuf.Load2(1024u + shift)));
        if (!(ours > 0.0)) { around = 0.0; known |= 1u; }
        around *= ours;
        if (!all(isfinite(glows + lamps + left))) known &= 1u;
        if (!all(isfinite(around))) known &= 2u;
    }
    gsThrough[lane] = passes_; gsGlows[lane] = glows; gsAround[lane] = around; gsLamps[lane] = lamps; gsLeft[lane] = left;
    if (lane < 6u) gsBits[lane] = 0u;
    GroupMemoryBarrierWithGroupSync();
    if (all(group.xy == 0u) && lane == 0u)
    {
        world.Store(OFF_MIST + 8u, good ? now : 0u);
        world.Store4(MIST_THEIRS, uint4(asuint(is.x), asuint(is.exposure)));
        world.Store4(MIST_THEIRS + 16u, uint4(asuint(is.y), 0u)); world.Store4(MIST_THEIRS + 32u, uint4(asuint(is.z), 0u)); world.Store4(MIST_THEIRS + 48u, uint4(asuint(is.position), 0u));
    }
    if (!good) return;
    // Added up by all threads at once, eight cells each and then the eights before them: by one thread for all it was 64 steps in which 63 waited.
    uint word = lane >> 5, bit = 1u << (lane & 31u), first = lane & ~7u;
    uint2 upTo = lane < 32u ? uint2(0xffffffffu >> (31u - lane), 0u) : uint2(0xffffffffu, 0xffffffffu >> (63u - lane));
    if (known & 1u) InterlockedOr(gsBits[word], bit);
    if (known & 2u) InterlockedOr(gsBits[2u + word], bit);
    if (!all(isfinite(passes_))) InterlockedOr(gsBits[4u + word], bit);
    // What is left of the light before this cell: haze only takes.
    float3 before = 1.0;
    [loop] for (i = first; i < lane; i++) before = min(before, max(gsThrough[i], 0.0));
    gsLeast[lane] = min(before, max(passes_, 0.0));
    GroupMemoryBarrierWithGroupSync();
    [loop] for (i = 7u; i < first; i += 8u) before = min(before, gsLeast[i]);
    float3 takes = any(uint2(gsBits[4], gsBits[5]) & upTo) ? (float3)0.0 : before - min(before, max(passes_, 0.0));
    // (A cell that nothing is known of is as light as the one before it.)
    uint one = lastOf(uint2(gsBits[0], gsBits[1]), upTo), two = lastOf(uint2(gsBits[2], gsBits[3]), upTo);
    around = one < 64u ? gsAround[one & 63u] : (float3)0.0;
    glows = 0.0; lamps = 0.0; left = 0.0;
    if (two < 64u) { glows = gsGlows[two & 63u]; lamps = gsLamps[two & 63u]; left = gsLeft[two & 63u]; }
    glows = (glows + around) * takes; lamps *= takes; left *= takes;
    GroupMemoryBarrierWithGroupSync();
    gsGlows[lane] = glows; gsLamps[lane] = lamps; gsLeft[lane] = left;
    GroupMemoryBarrierWithGroupSync();
    [loop] for (i = first; i < lane; i++) { glows += gsGlows[i]; lamps += gsLamps[i]; left += gsLeft[i]; }
    gsThrough[lane] = glows; gsAround[lane] = lamps; gsLeast[lane] = left;
    GroupMemoryBarrierWithGroupSync();
    [loop] for (i = 7u; i < first; i += 8u) { glows += gsThrough[i]; lamps += gsAround[i]; left += gsLeast[i]; }
    // (Rounded up as often as down, by another number for each column: else the sums would have steps.)
    uint seed = (group.x * 0x9e3779b1u) ^ (group.y * 0x85ebca77u) ^ (now * 0xc2b2ae3du);
    seed ^= seed >> 15; seed *= 0x2c1b3c6du; seed ^= seed >> 12;
    float by = float(seed >> 8) / 16777216.0;
    world.Store3(mistSum(uint3(group.xy, lane)), uint3(mistPack(glows, by), mistPack(lamps, by), mistPack(left, by)));
}
[numthreads(8, 8, 1)]
void fogSlices(uint3 id : SV_DispatchThreadID)
{
    uint2 made = world.Load2(OFF_FOG);
    uint tick = max(made.x, made.y), side = made.y > made.x ? 1u : 0u, i, j;
    uint3 deep; shone.GetDimensions(deep.x, deep.y, deep.z);
    if (all(id.xy == 0u)) { MARK(16u) }
    if (any(id.xy >= deep.xy) || world.Load(4) != MAGIC || tick == 0u || tick + 3u < world.Load(0)) return;
    uint shift = (ud[2].x & 3u) << 2;
    float2 rule = asfloat(farBuf.Load2(592u + shift));
    float reach = asfloat(farBuf.Load(576u + shift)), exposure = asfloat(exposures.Load(ud[2].x & 12u));
    if (!(reach > 0.0) || !all(rule > 0.0) || !(exposure > 0.0) || !isfinite(exposure)) return;
    [branch] if (mistMade())
    {
        [loop] for (i = 0u; i < deep.z; i++)
        {
            float z = reach * (exp2((float(i) + 0.5) / (float(deep.z) * rule.x)) - 1.0) / rule.y;
            float3 light = mistTo((float2(id.xy) + 0.5) / float2(deep.xy), min(z, FOG_FAR)).light;
            if (any(light > 0.0) && all(isfinite(light))) shone[uint3(id.xy, i)] += float4(light * (FOG_AMOUNT * exposure), 0.0);
        }
        return;
    }
    float2 at = (float2(id.xy) + 0.5) / float2(deep.xy) * float2(FOG_X, FOG_Y) - 0.5, f = frac(at);
    float3 sum = 0, before = 1.0, light = 0;
    float from = 0.0;
    float2 theirs = asfloat(farBuf.Load2(1024u + shift));
    [loop] for (i = 0u; i < deep.z; i++)
    {
        float z = reach * (exp2((float(i) + 0.5) / (float(deep.z) * rule.x)) - 1.0) / rule.y;
        float3 t = through[uint3(id.xy, i)].rgb;
        if (!all(isfinite(t))) break;
        t = min(t, before);
        if (from < FOG_FAR)
        {
            // Of the four cells around it, as far as they are known; else as light as the air before it.
            uint k = min(uint(fogSlice(0.5 * (from + z))), FOG_Z - 1u);
            float4 all_ = 0.0;
            [loop] for (j = 0u; j < 4u; j++)
            {
                int2 beside = int2(j & 1u, j >> 1), cell = clamp(int2(floor(at)) + beside, 0, int2(FOG_X, FOG_Y) - 1);
                float4 its = unpackHalf4(world.Load2(fogCell(uint3(cell, k), side)));
                float2 share = lerp(1.0 - f, f, float2(beside));
                if (its.w > 0.0 && all(isfinite(its))) all_ += float4(its.rgb, 1.0) * (share.x * share.y);
            }
            if (all_.w > 1e-3) light = all_.rgb / all_.w;
            sum += light * (before - t) * saturate((FOG_FAR - from) / max(z - from, 1e-4)) * oursInHaze(0.5 * (from + z), theirs);
        }
        if (any(sum > 0.0)) shone[uint3(id.xy, i)] += float4(sum * (FOG_AMOUNT * exposure), 0.0);
        before = t; from = z;
    }
}
#endif
