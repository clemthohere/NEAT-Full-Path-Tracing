// From VIPT 0.3.4 by noasden (https://github.com/noasden/VIPT), GPL-3.0-or-later.
// Runs on the root signature of tiled_lighting:CS_GenerateMaterialMasks
// (f0c91b4d2578f5bf), after it: which way the threads of satin and the grain of
// brushed metal run, before the title forgets it. Its shading alone reads it
// later, for lamps and mirrors that ours stand in for. And how much light
// comes through from behind: leaves, curtains, lampshades, frosted glass, thin cloth.
// And of people's hair the way it runs and its colour, for "people.hlsl".
#include "shared.hlsli"
RWByteAddressBuffer worldBytes : register(u247, space1);
#include "bounds.hlsli"
Texture2D<float4> sorts : register(t6, space2);
Texture2D<float4> normals : register(t10, space2);
Texture2D<float4> more : register(t14, space2);
Texture2D<float4> shines : register(t11, space2);
Texture2D<float4> whose : register(t12, space2); // the title's stencil: 3 plants
Texture2D<float4> beside : register(t13, space2);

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
    if ((kind == 5u || kind == 27u) && thin && (asuint(whose.Load(int3(id.xy, 0)).y) & 7u) == 3u) v |= STUFF_PLANT;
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
    world.Store(stuffAt(id.y * f.x + id.x), v);
    // For the log.
    uint2 sum = uint2(WaveActiveCountBits(woven), WaveActiveCountBits(velvet));
    uint unused, thins = WaveActiveCountBits(cloth || thin > 5u);
    if (WaveIsFirstLane())
    {
        if (thins) world.InterlockedAdd(OFF_PATH + 560u, thins, unused);
        if (sum.x) world.InterlockedAdd(OFF_PATH + 540u, sum.x, unused);
        if (sum.y) world.InterlockedAdd(OFF_PATH + 544u, sum.y, unused);
    }
}
