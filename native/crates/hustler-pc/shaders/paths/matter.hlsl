// From VIPT by noasden (https://github.com/noasden/VIPT), GPL-3.0-or-later, changed for NEAT.
// Runs on the root signature of tiled_lighting:CS_GenerateMaterialMasks
// (f0c91b4d2578f5bf), after it: which way the threads of satin and the grain of
// brushed metal run, before the title forgets it. Its shading alone reads it
// later, for lamps and mirrors that ours stand in for. And how much light
// comes through from behind: leaves, curtains, lampshades, frosted glass, thin cloth.
// And of people's hair the way it runs and its colour, for "people.hlsl".
// And the second of two layers that mirror, where water is one of them ("secondLayer").
#include "shared.hlsli"
cbuffer UserData : register(b0, space0) { uint4 ud[2]; };
cbuffer CbRough : register(b130, space1) { uint4 rough_d[47]; };
ByteAddressBuffer matBuf : register(t129, space1);
ByteAddressBuffer envBuf : register(t130, space1);
RWByteAddressBuffer worldBytes : register(u247, space1);
#include "bounds.hlsli"
Texture2D<float4> sorts : register(t6, space2);
Texture2D<float4> waters : register(t7, space2); // which way the water on it faces, and how dry it is
Texture2D<float4> normals : register(t10, space2);
Texture2D<float4> more : register(t14, space2);
Texture2D<float4> shines : register(t11, space2);
Texture2D<float4> whose : register(t12, space2); // the title's stencil: 3 plants
Texture2D<float4> beside : register(t13, space2);

uint srvBias(uint i) { return ((ud[1].w >> (i << 1)) & 3u) << 2; }
uint bits24(float3 v) { uint3 q = uint3(255.0 * v); return q.x | q.y << 8 | q.z << 16; }
uint pack24(float3 n)
{
    n /= abs(n.x) + abs(n.y) + abs(n.z);
    float t = saturate(-n.z);
    uint2 u = uint2(clamp(2047.5 * (n.xy + float2(n.x >= 0.0 ? t : -t, n.y >= 0.0 ? t : -t)) + 2048.0, 0.0, 4095.0));
    return u.x | u.y << 12;
}
// The title's picture of the mirrors' normals has one layer of a pixel, by dice where it has two: the varnish or the water on it. Under that is the thing itself, but
// not where water is on a varnish: that is the second then. And on vehicles the water is no layer over the thing but beside it: wet chrome, glass, rubber and
// all of a car without varnish have themselves in that picture, and the water is the second. This is that second one, by the title's own dice and
// formulas (CS_GenerateMaterialMasks, f0c91b4d2578f5bf): 24 bits which way it faces, 6 how rough it is (water: how much is left of what is below it), 2 which it is:
// 1 water on what mirrors more than water does, 2 water that mirrors the most there, 3 varnish. 0: the second is the thing itself, or there is none.
#define VARNISHED 0x3E002u // its kinds that have one: 1 and 13 to 17
uint secondLayer(uint2 at, uint kind, bool vehicle)
{
    bool varnish = ((1u << kind) & VARNISHED) != 0u;
    if (!vehicle && !varnish) return 0u;
    float4 water = waters.Load(int3(at, 0));
    // (Eyes and skin, 21, 22 and 29, have rules of their own, and are no vehicles.)
    float by = 1.0 / (0.503921568 - f16tof32(matBuf.Load(srvBias(1) + 504u) >> 16)), wet = saturate((isinf(by) ? abs(by) : by) * (1.0 - water.w));
    if (!(wet > 0.0) || kind == 21u || kind == 22u || kind == 29u) return 0u;
    float4 shine = shines.Load(int3(at, 0));
    if (varnish)
    {
        float4 own = more.Load(int3(at, 0));
        float3 n = oct24(bits24(normals.Load(int3(at, 0)).yzw));
        float much, rough = kind == 1u ? own.x : kind == 14u ? own.w : own.y;
        if (kind == 15u || kind == 16u)
        {
            uint two = uint(255.0 * shine.w);
            much = float(two & 15u) / 15.0; rough = float(two >> 4) / 15.0;
        }
        else much = saturate(2.007874 * (shine.w - 0.5019608 * float(uint(shine.w * 1.9921874 + 0.0039216))));
        much *= 1.0 - beside.Load(int3(at, 0)).y;
        float2 c = float2(at) + 5.58823776 * float((envBuf.Load(srvBias(2) + 1520u) + 18u) & 63u);
        if (much > 0.0 && frac(52.9829178 * frac(0.0671105608 * c.x + 0.00583714992 * c.y)) < saturate(2.0 * much))
        {
            uint faces;
            if (kind == 1u) faces = bits24(own.yzw);
            else if (kind == 14u) faces = pack24(n);
            else
            {
                float2 e = own.zw * 2.0 - 1.0;
                e = float2(e.x + e.y, e.x - e.y) * 0.5;
                float3 d = normalize(float3(e, 1.0 - abs(e.x) - abs(e.y)));
                float up = n.z >= 0.0 ? 1.0 : -1.0, a = 1.0 / (up + n.z), b = n.y * a;
                faces = pack24(normalize(float3((up * n.x * n.x * a - 1.0) * d.x + b * n.x * d.y + n.x * d.z, d.x * up * b * n.x + (b * n.y - up) * d.y + n.y * d.z,
                    d.z * n.z + d.x * up * n.x + d.y * n.y)));
            }
            float more_ = asfloat(rough_d[26].x);
            return 3u << 30 | uint(saturate(more_ + saturate(more_ + rough)) * 63.0 + 0.5) << 24 | faces;
        }
    }
    if (!vehicle) return 0u;
    float3 f = shine.xyz * shine.xyz;
    f *= 2.0 - f;
    return (lum(f) > 0.12 ? 1u : 2u) << 30 | uint((1.0 - wet * wet) * 63.0 + 0.5) << 24 | bits24(water.xyz);
}

[numthreads(8, 8, 1)]
void matter(uint3 id : SV_DispatchThreadID)
{
    uint2 f = world.Load2(16);
    if (world.Load(4) != MAGIC || any(id.xy >= f) || f.x * f.y > PIXELS) return;
    uint kind = uint(255.0 * sorts.Load(int3(id.xy, 0)).w) & 31u, v = 0u;
    bool woven = kind == 2u || kind == 13u || kind == 18u || kind == 19u, velvet = kind == 7u || kind == 18u || kind == 19u || kind == 20u;
    // As the title's own gather of the light around has it (940c2635dc1312f4). 5 and 27 are leaves, but
    // curtains too.
    float through = 0.0;
    if ((1u << kind) & 0x181418BCu)
    {
        float layer = shines.Load(int3(id.xy, 0)).w;
        if (kind == 27u) layer = float(uint(255.0 * layer) >> 4) / 15.0;
        through = saturate((1.0 - beside.Load(int3(id.xy, 0)).y) * layer);
    }
    uint thin = uint(through * 63.0 + 0.5);
    // Cloth whose threads show has its colour in the light that comes through ("throughCloth").
    bool cloth = kind == 19u;
    if (cloth) thin = uint(saturate(shines.Load(int3(id.xy, 0)).w) * 31.0 + 0.5) | (uint(255.0 * more.Load(int3(id.xy, 0)).w) >> 7) << 5;
    if (woven || velvet || thin) v = (velvet ? STUFF_VELVET : 0u) | ((world.Load(0) + 1u) & 7u) << 23 | 32u << 16 | thin << 26;
    bool plant = (kind == 5u || kind == 27u) && thin && (asuint(whose.Load(int3(id.xy, 0)).y) & 7u) == 3u;
    if (plant) v |= STUFF_PLANT;
    if (velvet && !woven)
    {
        // The colour of its sheen: its own, or the cloth's.
        float4 own = more.Load(int3(id.xy, 0));
        uint3 c = uint3(saturate(kind == 7u ? own.xyz : sqrt(sorts.Load(int3(id.xy, 0)).xyz) * own.w) * float3(31.0, 63.0, 31.0) + 0.5);
        v |= c.x | c.y << 5 | c.z << 11;
    }
    if (woven)
    {
        uint3 q = uint3(255.0 * normals.Load(int3(id.xy, 0)).yzw);
        float3 n = oct24(q.x | q.y << 8 | q.z << 16);
        float2 m = more.Load(int3(id.xy, 0)).xy;
        // As the title unpacks it: the thread's angle, and how much rougher the
        // surface is along it than across.
        uint turned = uint(m.y * 1.9921874 + 0.0039216) & 1u;
        float much = 2.0 * saturate(2.007874 * (m.y - 0.5019608 * float(turned))) - 1.0;
        if (kind == 13u)
        {
            // Under a varnish: always as much, and both signs beside the angle.
            uint signs = uint(m.x * 3.9843748 + 0.0039216);
            m.x = saturate(4.0476189 * (m.x - 0.2509804 * float(signs)));
            turned = signs & 1u; much = (signs & 2u) ? -0.8 : 0.8;
        }
        much = clamp(much, -0.95, 0.95);
        float s = 0.7071068 * m.x, c = sqrt(1.0 - s * s);
        float along = turned ? s : c, across = turned ? c : s;
        float up = n.z >= 0.0 ? 1.0 : -1.0, a = 1.0 / (up + n.z), b = n.y * a;
        float3 t = float3(b * n.x * along + (up * n.x * n.x * a - 1.0) * across, (b * n.y - up) * along + across * up * b * n.x, along * n.y + across * up * n.x);
        uint2 o = uint2(octEncode(normalize(t)) * 255.0 + 0.5);
        v = (v & ~(63u << 16)) | o.x | o.y << 8 | (velvet ? uint(much * 16.0 + 16.5) << 17 | (cloth ? STUFF_CLOTH : 0u) : uint(much * 32.0 + 32.5) << 16);
    }
    // Hair is kind 6 of the title's, that of plants made of threads too: only people's is meant. How it runs is packed as the threads' way is, with two
    // signs of its own (as the title's own programs write it, that draw hair by the strand).
    // (The title too takes the stencil's 5 for people beside 1.)
    if (kind == 6u && (asuint(whose.Load(int3(id.xy, 0)).y) & 3u) == 1u)
    {
        float4 look = normals.Load(int3(id.xy, 0));
        uint3 q = uint3(255.0 * look.yzw);
        float3 n = oct24(q.x | q.y << 8 | q.z << 16), colour = sqrt(saturate(sorts.Load(int3(id.xy, 0)).xyz));
        float2 m = more.Load(int3(id.xy, 0)).xy;
        uint how = uint(255.0 * m.y + 0.5);
        float s = 0.7071068 * m.x, c = sqrt(1.0 - s * s), along = (how & 16u) ? s : c, across = (how & 16u) ? c : s;
        if (how & 32u) across = -across;
        if (how & 64u) along = -along;
        float up = n.z >= 0.0 ? 1.0 : -1.0, a = 1.0 / (up + n.z), b = n.y * a;
        float3 t = float3(b * n.x * along + (up * n.x * n.x * a - 1.0) * across, (b * n.y - up) * along + across * up * b * n.x, along * n.y + across * up * n.x);
        uint2 o = uint2(octEncode(normalize(t)) * 255.0 + 0.5);
        v = STUFF_HAIR | ((world.Load(0) + 1u) & 7u) << 23 | min(o.x | o.y << 8, 0xfffeu);
        uint4 dye = uint4(float4(colour, saturate(1.0 - look.x)) * 255.0 + 0.5);
        world.Store(OFF_DYE + (id.y * f.x + id.x) * 4u, dye.x | dye.y << 8 | dye.z << 16 | dye.w << 24);
    }
    else world.Store(OFF_DYE + (id.y * f.x + id.x) * 4u, secondLayer(id.xy, kind, (asuint(whose.Load(int3(id.xy, 0)).y) & 7u) == 2u));
    world.Store(stuffAt(id.y * f.x + id.x), v);
    // Only when a scene enables `set path_compare on` (bit 64 of OFF_PATH + 392): stash the picture's base colour and metalness in OFF_THRU
    // (free scratch before `aim` writes it) so `compare.hlsl` can measure material error with 0 extra VRAM.
    [branch] if ((world.Load(OFF_PATH + 392u) & 64u) != 0u)
    {
        float3 f0 = shines.Load(int3(id.xy, 0)).xyz;
        f0 *= f0;
        f0 *= 2.0 - f0;
        float metal = saturate((max(f0.x, max(f0.y, f0.z)) - 0.08) * 10.0);
        float3 base = lerp(saturate(sorts.Load(int3(id.xy, 0)).xyz), saturate(f0), metal);
        uint3 c = uint3(sqrt(base) * 255.0 + 0.5);
        world.Store(OFF_THRU + (id.y * f.x + id.x) * 4u, c.x | (c.y << 8) | (c.z << 16) | (uint(metal * 255.0 + 0.5) << 24));
    }
    // For the log.
    uint2 sum = uint2(WaveActiveCountBits(woven), WaveActiveCountBits(velvet));
    uint unused, thins = WaveActiveCountBits(cloth || thin > 5u), plants = WaveActiveCountBits(plant), theirs = WaveActiveSum(plant ? thin : 0u);
    if (WaveIsFirstLane())
    {
        if (thins) world.InterlockedAdd(OFF_PATH + 560u, thins, unused);
        if (plants) { world.InterlockedAdd(OFF_LEAVES, theirs, unused); world.InterlockedAdd(OFF_LEAVES + 4u, plants, unused); }
        if (sum.x) world.InterlockedAdd(OFF_PATH + 540u, sum.x, unused);
        if (sum.y) world.InterlockedAdd(OFF_PATH + 544u, sum.y, unused);
    }
}
