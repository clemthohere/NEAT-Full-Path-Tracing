// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
// The drops of rain and DLSS (render/drops.rs). It is given the picture without them (`drops_apart`), and they fall into what it made of that (`drops_fall`).
// How the wind blows them is worked out from all of them (`drops_wind`).
// Where the picture as it was before them is not there, their motion goes into the motion vectors it is given, and their depth does not go into its depth.
cbuffer Constants : register(b0)
{
    uint2 size;   // of the picture DLSS is given
    uint2 whole;  // of the one it makes
    float2 scale; // from a motion vector to pixels
    uint flags;   // bit 0: the depth can be read; bit 1: the nearer, the larger it is; bit 2: the picture without the drops is there; bit 3: "then" is known
    uint unused;
    float4 then[4]; // from this picture to the last one, for what stands still: rows, for a place (-1 to 1, depth, 1) before them
    // The world's three directions in the last picture's camera: x and y as in a picture one metre away, z how far ahead. In w of the first two: depth is the one plus
    // the other over the distance.
    float4 ways[3];
};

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
// Of each 8 x 8 pixels, side by side: how far the drops there fall, in pixels, and how much of them there is; and two of what they say of the wind (`Says`).
RWTexture2D<float4> tiles : register(u4);
// How far the wind blows a drop from one picture to the next, in metres of the world's first two directions, how far one falls in the middle, and how light the
// picture is.
RWTexture2D<float4> wind : register(u5);

groupshared float4 gsSince[64];
groupshared float3 gsFall[64];
groupshared float4 gsSays[2][64];

// What a drop says: how it moved from the last picture to this one is what the wind did, the same for all, and how far it fell, which is its own.
struct Says
{
    float2 way;    // of its streak in this picture, in pixels
    float4 of[2];  // the wind's two equations with one unknown less each: how much it counts, twice the left side, how far it fell | the right side, and nothing
};

// The title draws a streak along the way the drop takes through the world, wherever the camera goes: from here to where it was. Its motion is that way as well, but
// for what the camera did (`stood`), and that it was nearer or farther then: how far the wind blows it to or from the camera shows the more, the farther from the
// middle of the picture it is, and for the last camera a near drop was elsewhere. Each dot of a near streak drawn out along that was a rung of a ladder.
Says said(uint2 pixel, float depth, float2 moved)
{
    Says says = (Says)0;
    says.way = moved;
    if ((flags & 8u) == 0u)
        return says;
    float2 half_ = float2(0.5, -0.5) * float2(size), at = (float2(pixel) + 0.5) / half_ - float2(1.0, -1.0);
    float4 was = at.x * then[0] + at.y * then[1] + depth * then[2] + then[3];
    // The same direction with the last camera's eyes from this one's place: that of what is there without end.
    float4 far = at.x * then[0] + at.y * then[1] + ways[0].w * then[2] + then[3];
    float away = ways[1].w / (depth - ways[0].w), then_away = away * was.w;
    if (!(away > 0.0 && away < 1e4 && far.w > 0.0))
        return says;
    float2 there = far.xy / far.w;
    float3 blown = wind[uint2(0, 0)].xyz;
    float3 way = blown.x * ways[0].xyz + blown.y * ways[1].xyz + blown.z * ways[2].xyz;
    // Beside the last camera or behind it, it was nowhere in its picture: then it falls as they do in the middle.
    if (!(then_away > 0.1 && then_away - way.z > 0.1))
    {
        float2 falls = (there * way.z - way.xy) * half_ / away;
        says.way = any(falls != 0.0) ? falls : moved;
        return says;
    }
    float2 stood = was.xy / was.w, last = at + moved / half_, fell = (last - stood) * half_;
    // Where it was then, seen through the last picture: a + b + c = -fell * then_away, for the wind's two parts and the fall, each in pixels a metre away.
    float2 a = (ways[0].xy - last * ways[0].z) * half_, b = (ways[1].xy - last * ways[1].z) * half_, c = (ways[2].xy - last * ways[2].z) * half_;
    float2 all_ = -fell * then_away;
    float cc = dot(c, c);
    if (!(cc > 1e-3 * dot(half_, half_)))
        return says; // It falls at the camera.
    float fallen_ = dot(c, all_ - blown.x * a - blown.y * b) / cc;
    float ahead = blown.x * ways[0].z + blown.y * ways[1].z + fallen_ * ways[2].z;
    float2 now = was.w * fell - ahead / away * (last - there) * half_;
    if (all(abs(now) < 65000.0))
        says.way = now;
    // Across the fall it does not count how far it fell.
    float2 across = float2(-c.y, c.x) / sqrt(cc);
    float3 e = float3(dot(across, a), dot(across, b), dot(across, all_));
    float norm = dot(e.xy, e.xy);
    [branch] if (norm > 1e-3 * dot(half_, half_) && all(abs(fell) < 4096.0))
    {
        e /= sqrt(norm);
        // (Far away they say it less well.)
        float much = 16.0 / (16.0 + then_away * then_away);
        if (abs(e.z) < 4.0 && abs(fallen_) < 4.0)
        {
            says.of[0] = float4(1.0, e.x * e.x, e.x * e.y, fallen_) * much;
            says.of[1] = float4(e.x * e.z, e.y * e.z, 0.0, 0.0) * much;
        }
    }
    return says;
}

// A drop before a lamp may be hundreds of times as light as white, and where it is thin the drawing has it as one such pixel in twenty. Drawn out over a streak that was
// still white to its very ends, and showed the pixels it was made of as steps. So none is lighter than so many times what the picture is, by its pixels' roots, for which
// a few lamps in the night do not count much: that is 10 to 40 times white in a street at night, and by day so much that it changes nothing.
#define BRIGHT 1500.0

float3 bounded(float3 light, float usual)
{
    float most = BRIGHT * usual, few = 0.25 * most, is = max(light.r, max(light.g, light.b));
    return usual > 0.0 && is > few ? light * ((most - (most - few) * exp((few - is) / (most - few))) / is) : light;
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
    // What came over the picture since, where there is no drop: the glow of a lamp is drawn after them.
    gsSince[lane] = there && drop.y == 0u ? float4(now.rgb - was.rgb, 1.0) : (float4)0.0;
    GroupMemoryBarrierWithGroupSync();
    uint i;
    float2 motion = inside ? vectors_in.Load(int3(id.xy, 0)).xy : (float2)0.0;
    float4 fall = 0.0;
    gsFall[lane] = 0.0;
    gsSays[0][lane] = 0.0;
    gsSays[1][lane] = 0.0;
    [branch] if (drop.y != 0u)
    {
        float2 falls = float2(f16tof32(drop.x), f16tof32(drop.x >> 16u));
        [branch] if (there)
        {
            // It came over the drop as well, as much as over the pixels around, the nearest first. (Left to DLSS as they were, the drops before a lamp were rows of
            // hard squares. In a tile that is all drop nothing is known of it.)
            float4 since = 0.0;
            [loop] for (i = 0u; i < 64u; ++i)
            {
                int2 far = int2(i & 7u, i >> 3) - int2(id.xy & 7u);
                float near = 1.0 / float(max(dot(far, far), 1));
                since += gsSince[i] * (near * near);
            }
            if (since.a > 0.0 && all(abs(since) < 1e6))
                was.rgb = max(was.rgb + since.rgb / since.a, 0.0);
            // They hide as little as can be, so that what they add is nowhere less than nothing. (The picture is noise here, and at night one spark in it is a hundred times
            // as light as what DLSS makes of the place. Taken from that, what a drop hides of a spark left dark strokes, or red and blue ones.)
            fall.a = saturate(1.0 - min(now.r / max(was.r, 1e-9), min(now.g / max(was.g, 1e-9), now.b / max(was.b, 1e-9))));
            fall.rgb = max(now.rgb - was.rgb * (1.0 - fall.a), 0.0);
            if (!all(fall < 65000.0))
                fall = 0.0;
            fall.rgb = bounded(fall.rgb, wind[uint2(0, 0)].w);
            fall.a = max(fall.a, 1e-4);
            now = was;
            float much = fall.a + dot(fall.rgb, (float3)1.0) / (dot(abs(was.rgb), (float3)1.0) + 1e-6);
            [branch] if (all(abs(falls * scale) < 4096.0))
            {
                Says says = said(id.xy, asfloat(drop.y), falls * scale);
                gsFall[lane] = float3(clamp(says.way, -4096.0, 4096.0), 1.0) * min(much, 1.0);
                gsSays[0][lane] = says.of[0];
                gsSays[1][lane] = says.of[1];
            }
        }
        else
            motion = falls;
    }
    [branch] if (there)
    {
        float light = dot(now.rgb, float3(0.2126, 0.7152, 0.0722));
        gsSays[1][lane].zw = float2(light > 0.0 && light < 65000.0 ? sqrt(light) : 0.0, 1.0) / 64.0;
    }
    [branch] if (inside)
    {
        vectors_out[id.xy] = motion;
        dry[id.xy] = now;
        fallen[id.xy] = fall;
    }
    GroupMemoryBarrierWithGroupSync();
    [branch] if (lane == 0u)
    {
        float3 sum = 0.0;
        float4 first = 0.0, second = 0.0;
        [unroll] for (i = 0u; i < 64u; ++i)
        {
            sum += gsFall[i];
            first += gsSays[0][i];
            second += gsSays[1][i];
        }
        uint2 tile = uint2(group.x * 3u, group.y);
        tiles[tile] = float4(sum.z > 0.0 ? sum.xy / sum.z : (float2)0.0, sum.z, 0.0);
        tiles[tile + uint2(1, 0)] = first;
        tiles[tile + uint2(2, 0)] = second;
    }
}
#endif

#ifdef WIND
RWTexture2D<float4> tiles : register(u4);
RWTexture2D<float4> wind : register(u5);

groupshared float4 gsFirst[64];
groupshared float4 gsSecond[64];

// The wind that fits what all the drops of the picture say, for the next one, and how light this one is. Where few say something the wind stays much as it was.
[numthreads(64, 1, 1)]
void drops_wind(uint lane : SV_GroupIndex)
{
    uint2 all_ = (size + 7u) >> 3;
    float4 first = 0.0, second = 0.0;
    [loop] for (uint n = lane; n < all_.x * all_.y; n += 64u)
    {
        uint2 tile = uint2(n % all_.x * 3u, n / all_.x);
        first += tiles[tile + uint2(1, 0)];
        second += tiles[tile + uint2(2, 0)];
    }
    gsFirst[lane] = first;
    gsSecond[lane] = second;
    GroupMemoryBarrierWithGroupSync();
    [branch] if (lane == 0u)
    {
        first = 0.0;
        second = 0.0;
        [unroll] for (uint i = 0u; i < 64u; ++i)
        {
            first += gsFirst[i];
            second += gsSecond[i];
        }
        float4 old = wind[uint2(0, 0)];
        const float held = 0.5;
        float xx = first.y + held, xy = first.z, yy = first.x - first.y + held;
        float2 right = second.xy + held * old.xy;
        float3 now = float3(float2(yy * right.x - xy * right.y, xx * right.y - xy * right.x) / (xx * yy - xy * xy), (first.w + held * old.z) / (first.x + held));
        float root = second.z / max(second.w, 1e-6);
        wind[uint2(0, 0)] = float4(all(abs(now) < 4.0) ? now : (float3)0.0, second.w > 0.0 ? root * root : old.w);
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
#define OPEN 0.25  // so much of its way to either side
#define LEAST 2.0  // pixels: dots lie that far apart in a steep line
#define MOST 12.0  // and up to 15 in a thin one near by

groupshared float3 gsTile[16];

[numthreads(8, 8, 1)]
void drops_fall(uint3 id : SV_DispatchThreadID, uint3 group : SV_GroupID, uint lane : SV_GroupIndex)
{
    // (A tile is 8 pixels of the smaller picture. Around these 8 x 8 of the larger one the 4 x 4 are enough, for they are at most one tile wide.)
    float2 ratio = float2(size) / float2(whole);
    int2 all_ = int2((size + 7u) >> 3), first = int2(floor((float2(group.xy * 8u) + 0.5) * ratio / 8.0 - 0.5)) - 1;
    if (lane < 16u)
    {
        int2 q = first + int2(lane & 3u, lane >> 2);
        gsTile[lane] = all(q >= 0) && all(q < all_) ? tiles.Load(int3(q.x * 3, q.y, 0)).xyz : (float3)0.0;
    }
    GroupMemoryBarrierWithGroupSync();
    float much = 0.0;
    uint i;
    [unroll] for (i = 0u; i < 16u; ++i)
        much += gsTile[i].z;
    if (!(much > 0.0) || any(id.xy >= whole))
        return;
    float2 at = (float2(id.xy) + 0.5) * ratio, tile = at / 8.0 - 0.5 - float2(first);
    float3 way = 0.0;
    [unroll] for (i = 0u; i < 16u; ++i)
    {
        float2 far = abs(tile - float2(i & 3u, i >> 2));
        way += float3(gsTile[i].xy, 1.0) * (gsTile[i].z * max(2.0 - far.x, 0.0) * max(2.0 - far.y, 0.0));
    }
    if (!(way.z > 0.0))
        return;
    way.xy /= way.z;
    // Two steps for a row, or for a column: then a dot is as light in one place of its streak as in the next. (With 17 steps for all, a lone one was a string of beads.)
    float along = length(way.xy);
    float2 stride = along > 1e-3 ? way.xy / along : float2(0.0, 1.0);
    stride *= 0.5 / max(abs(stride.x), abs(stride.y));
    float reach = clamp(along * OPEN, LEAST, MOST) / length(stride) + 1.0;
    float4 sum = 0.0;
    float weights = 0.0;
    int steps = int(reach);
    [loop] for (int n = -steps; n <= steps; ++n)
    {
        float w = 1.0 - float(n * n) / (reach * reach);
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
