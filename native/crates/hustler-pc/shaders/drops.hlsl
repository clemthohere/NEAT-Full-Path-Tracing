// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
// The drops of rain and DLSS (render/drops.rs). It is given the picture without them (`drops_apart`), and they fall into what it made of that (`drops_fall`).
// Where they can not be had apart, their motion goes into the motion vectors it is given, and their depth does not go into its depth.
cbuffer Constants : register(b0)
{
    uint2 size;   // of the picture DLSS is given
    uint2 whole;  // of the one it makes
    float2 scale; // from a motion vector to pixels
    uint flags;   // bit 0: the depth can be read; bit 1: the nearer, the larger it is; bit 2: the picture without the drops is there
};

// How long a tile's way is where its dots do not say it.
#define UNKNOWN 0.05

#ifdef APART
Texture2D<float> depth_in : register(t0);
Texture2D<float4> vectors_in : register(t1);
Texture2D<float4> picture : register(t2);
// The picture as it was before the first drop was drawn into it.
Texture2D<float4> before : register(t3);
// What the drops left: their motion as two halves in x, the depth of the nearest in y (0: none was there). Whoever has read it empties it.
RWTexture2D<uint2> drops : register(u0);
RWTexture2D<float2> vectors_out : register(u1);
RWTexture2D<float4> dry : register(u2);
// What the drops add to each pixel, and in alpha how much of what is behind them they hide: never 0 where there are some (rr_mask.hlsl).
RWTexture2D<float4> fallen : register(u3);
// Of each 8 x 8 pixels: which way the streaks there lie, as twice its angle and the longer the surer that is ("lies"), how much of them there is, and how many pixels
// the drops move.
RWTexture2D<float4> tiles : register(u4);

groupshared uint gsSame[64];
groupshared float3 gsFall[64];
groupshared float gsLine[64];

// Which way a streak lies says the row of its dots. It is no matter of how the drop moves on the screen: seen from a car that is far more to the side than the title
// draws it, and each dot drawn out that way made a ladder of the streak. So 16 ways are tried, and what counts is how often a dot has another one 2 to 7 pixels on.
#define WAYS 16u
float2 twice(float angle) { return float2(cos(2.0 * angle), sin(2.0 * angle)); }
float rows(uint lane)
{
    float angle = float(lane % WAYS) * (3.14159265 / float(WAYS)), found = 0.0;
    float2 way = float2(cos(angle), sin(angle));
    uint first = lane / WAYS * 16u;
    [loop] for (uint i = first; i < first + 16u; ++i)
    {
        float here = gsFall[i].z;
        [branch] if (here > 0.0)
        {
            [loop] for (uint n = 2u; n < 8u; ++n)
            {
                int2 q = int2(floor(float2(i & 7u, i >> 3) + way * float(n) + 0.5));
                if (all(q >= 0) && all(q < 8))
                    found += min(here, gsFall[q.y * 8 + q.x].z);
            }
        }
    }
    return found;
}

[numthreads(8, 8, 1)]
void drops_apart(uint3 id : SV_DispatchThreadID, uint3 group : SV_GroupID, uint lane : SV_GroupIndex)
{
    bool inside = all(id.xy < size), there = inside && (flags & 4u) != 0u;
    uint2 drop = 0u;
    float4 now = 0.0, was = 0.0;
    [branch] if (inside)
    {
        drop = drops[id.xy];
        [branch] if (drop.y != 0u)
        {
            drops[id.xy] = 0u;
            // (A pane that is drawn later may be in front of it.)
            float away = asfloat(drop.y), scene = depth_in.Load(int3(id.xy, 0));
            if ((flags & 1u) != 0u && ((flags & 2u) != 0u ? away < scene : away > scene))
                drop = 0u;
        }
        [branch] if (there)
        {
            now = picture.Load(int3(id.xy, 0));
            was = before.Load(int3(id.xy, 0));
        }
    }
    // Something else may have been drawn there after the drops, or it was another picture they fell into: then the pixels beside them are not what they were.
    bool same = all(abs(now.rgb - was.rgb) <= 0.02 * max(now.rgb, was.rgb) + 1e-6);
    gsSame[lane] = there && drop.y == 0u ? (same ? 1u : 0x10000u) : 0u;
    GroupMemoryBarrierWithGroupSync();
    uint counted = 0u, i;
    [unroll] for (i = 0u; i < 64u; ++i)
        counted += gsSame[i];
    bool known = (counted & 0xffffu) > (counted >> 16);
    float2 motion = inside ? vectors_in.Load(int3(id.xy, 0)).xy : (float2)0.0;
    float4 fall = 0.0;
    gsFall[lane] = 0.0;
    [branch] if (drop.y != 0u)
    {
        float2 falls = float2(f16tof32(drop.x), f16tof32(drop.x >> 16u));
        [branch] if (known)
        {
            // They hide as little as can be, so that what they add is nowhere less than nothing. (The picture is noise here, and at night one spark in it is a hundred times
            // as light as what DLSS makes of the place. Taken from that, what a drop hides of a spark left dark strokes, or red and blue ones.)
            fall.a = saturate(1.0 - min(now.r / max(was.r, 1e-9), min(now.g / max(was.g, 1e-9), now.b / max(was.b, 1e-9))));
            fall.rgb = max(now.rgb - was.rgb * (1.0 - fall.a), 0.0);
            if (!all(fall < 65000.0))
                fall = 0.0;
            fall.a = max(fall.a, 1e-4);
            now = was;
            float much = fall.a + dot(fall.rgb, (float3)1.0) / (dot(abs(was.rgb), (float3)1.0) + 1e-6);
            if (all(abs(falls * scale) < 4096.0))
                gsFall[lane] = float3(falls * scale, 1.0) * min(much, 1.0);
        }
        else
            motion = falls;
    }
    [branch] if (inside)
    {
        vectors_out[id.xy] = motion;
        dry[id.xy] = now;
        fallen[id.xy] = fall;
    }
    GroupMemoryBarrierWithGroupSync();
    gsLine[lane] = rows(lane);
    GroupMemoryBarrierWithGroupSync();
    [branch] if (lane == 0u)
    {
        float3 sum = 0.0;
        [unroll] for (i = 0u; i < 64u; ++i)
            sum += gsFall[i];
        float4 tile = 0.0;
        [branch] if (sum.z > 0.0)
        {
            float2 moves = sum.xy / sum.z, lies = 0.0;
            float along = length(moves), most = 0.0, all_ = 0.0;
            uint k;
            [unroll] for (k = 0u; k < WAYS; ++k)
                most = max(most, gsLine[k] + gsLine[k + 16u] + gsLine[k + 32u] + gsLine[k + 48u]);
            [branch] if (most > 0.0)
            {
                [unroll] for (k = 0u; k < WAYS; ++k)
                {
                    float its = (gsLine[k] + gsLine[k + 16u] + gsLine[k + 32u] + gsLine[k + 48u]) / most;
                    its *= its; its *= its;
                    lies += twice(float(k) * (3.14159265 / float(WAYS))) * its;
                    all_ += its;
                }
                lies *= saturate(most / sum.z) / all_;
            }
            // Where it is the way they move after all, that is known better. A lone dot says nothing: then those beside it do, and if they do not either, how it moves.
            float2 moved = along > 1e-3 ? twice(atan2(moves.y, moves.x)) : float2(-1.0, 0.0);
            float sure = length(lies);
            lies = sure > UNKNOWN ? lerp(lies, moved * sure, smoothstep(0.7, 0.9, dot(lies, moved) / sure)) : moved * UNKNOWN;
            tile = float4(lies, sum.z, along);
        }
        tiles[group.xy] = tile;
    }
}
#endif

#ifdef FALL
Texture2D<float4> fallen : register(t0);
Texture2D<float4> tiles : register(t1);
SamplerState even : register(s0);
RWTexture2D<float4> made : register(u0);

// A drop is thinner than the pixels it is drawn in: only here and there one has its middle in it, so its streak is a row of dots, and DLSS made a ring of each.
// In a photograph it is a line, for it falls while the picture is taken. So it falls here too, for half of the time from one picture to the next, and the dots
// become the line whose light they are.
#define OPEN 0.25  // so much of what it moves to either side, along the row of its dots
#define LEAST 2.0  // pixels: dots lie that far apart in a steep line
#define MOST 8.0
#define STEPS 6

groupshared float4 gsTile[16];

[numthreads(8, 8, 1)]
void drops_fall(uint3 id : SV_DispatchThreadID, uint3 group : SV_GroupID, uint lane : SV_GroupIndex)
{
    // (A tile is 8 pixels of the smaller picture. Around these 8 x 8 of the larger one the 4 x 4 are enough, for they are at most one tile wide.)
    float2 ratio = float2(size) / float2(whole);
    int2 all_ = int2((size + 7u) >> 3), first = int2(floor((float2(group.xy * 8u) + 0.5) * ratio / 8.0 - 0.5)) - 1;
    if (lane < 16u)
    {
        int2 q = first + int2(lane & 3u, lane >> 2);
        gsTile[lane] = all(q >= 0) && all(q < all_) ? tiles.Load(int3(q, 0)) : (float4)0.0;
    }
    GroupMemoryBarrierWithGroupSync();
    float much = 0.0;
    uint i;
    [unroll] for (i = 0u; i < 16u; ++i)
        much += gsTile[i].z;
    if (!(much > 0.0) || any(id.xy >= whole))
        return;
    float2 at = (float2(id.xy) + 0.5) * ratio, tile = at / 8.0 - 0.5 - float2(first);
    float4 way = 0.0;
    [unroll] for (i = 0u; i < 16u; ++i)
    {
        float2 far = abs(tile - float2(i & 3u, i >> 2));
        way += float4(gsTile[i].xyw, 1.0) * (gsTile[i].z * max(2.0 - far.x, 0.0) * max(2.0 - far.y, 0.0));
    }
    if (!(way.w > 0.0))
        return;
    float angle = any(abs(way.xy) > 1e-6) ? 0.5 * atan2(way.y, way.x) : 1.57079633;
    float2 stride = float2(cos(angle), sin(angle)) * (clamp(way.z / way.w * OPEN, LEAST, MOST) / float(STEPS));
    float4 sum = 0.0;
    float weights = 0.0;
    [unroll] for (int n = -STEPS; n <= STEPS; ++n)
    {
        float w = 1.0 - float(n * n) / float((STEPS + 1) * (STEPS + 1));
        sum += fallen.SampleLevel(even, (at + stride * float(n)) / float2(size), 0.0) * w;
        weights += w;
    }
    sum /= weights;
    [branch] if (any(sum != 0.0))
    {
        float4 light = made[id.xy];
        made[id.xy] = float4(max(light.rgb * (1.0 - sum.a) + sum.rgb, 0.0), light.a);
    }
}
#endif
