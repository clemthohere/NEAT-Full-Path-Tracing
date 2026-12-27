// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
//
// Whether a lamp can light a place at all: by its range, a spot's cone, a rectangle's edges and the planes that shut a
// lamp up in its room. The lighting multiplies a lamp by these before it looks at its shadow (tiled_lighting.hlsli,
// light_reach and light_mask), so where one of them is nought no shadow is ever read, and no ray is needed.
//
// Every test here lets a little more through than the lighting does: a place is left out only where the lighting's own
// numbers are nought beyond what the last bits of the two reckonings can differ by.

// What a lamp's record says of its reach (the same words tiled_lighting.hlsli reads). All the same for a whole wave.
struct LampReach
{
    uint kind;          // 0 a point, 1 a spot, 2 a tube, 3 a rectangle
    uint set;           // the marks (record +24)
    uint planes;        // how many planes shut it in
    float range;        // 1 / range squared
    float2 fall;        // its falloff: x + y * distance squared
    float3 ahead;       // where a spot or a rectangle looks, a tube's line
    float3 across;      // a rectangle's first side
    float3 beside;      // and its second one
    float2 sides;       // half a rectangle's sides; y is a tube's length
    float2 edge_u;      // a rectangle's edges, or in the first one a spot's cone: x * cosine + y
    float2 edge_r;
    float2 narrow;      // a spot's width near and far
    float2 cone;        // and between which distances it changes
    float end;          // how far along its line a spot shines
};

float reach_low(uint a) { return f16tof32(a & 65535u); }
float reach_high(uint a) { return f16tof32(a >> 16u); }

float3 reach_axis(uint xy, uint z)
{
    float3 a = float3(reach_low(xy), reach_high(xy), reach_low(z));
    return a * rsqrt(max(dot(a, a), 1e-12f));
}

// r12, r20 (20 to 35), r36 (36 to 43), r44, r56 (56 to 63), r68, r92: the record's words at those bytes.
LampReach lamp_reach_of(uint r12, uint4 r20, uint2 r36, uint r44, uint2 r56, uint r68, uint r92, float end)
{
    LampReach r;
    r.set = r20.y;
    r.kind = r20.y >> 30u;
    r.planes = ((r20.y & 0x1000000u) != 0u && (r20.y & 0x8000000u) == 0u) ? min(r56.y >> 24u, 16u) : 0u;
    r.range = reach_low(r12);
    r.fall = float2(asfloat(r56.x), reach_low(r56.y));
    r.ahead = reach_axis(r20.x, r20.y);
    r.across = reach_axis(r20.w, r36.x);
    r.beside = cross(r.ahead, r.across);
    r.sides = float2(reach_low(r44), reach_high(r44));
    r.edge_u = float2(reach_low(r20.z), reach_high(r20.z));
    r.edge_r = float2(reach_low(r36.y), reach_high(r36.y));
    r.narrow = float2(reach_low(r68), reach_high(r68));
    r.cone = float2(reach_low(r92), reach_high(r92));
    r.end = end;
    return r;
}

// An edge or a cone: false where edge.x * cosine + edge.y is nought or less by more than its last bits.
bool reach_edge(float2 edge, float cosine)
{
    return edge.x * cosine + edge.y > -(0.002f + 0.00002f * abs(edge.x));
}

// Whether the lamp may light a place, `l` from it to the lamp's middle. The planes are lamp_reach_plane's.
bool lamp_reaches(LampReach r, float3 l)
{
    float3 to = l;
    if (r.kind == 2u)
    {
        // The nearest point of the tube.
        float3 a = l - r.ahead * (r.sides.y * 0.5f);
        float3 b = r.ahead * r.sides.y;
        to = a + b * clamp(-dot(b, a) / max(dot(b, b), 1e-12f), 0.0f, 1.0f);
    }
    float d2 = dot(to, to);
    bool reached = (r.range * d2 < 1.002f) && (r.fall.x + r.fall.y * d2 > -0.002f * (abs(r.fall.x) + 0.001f));
    if (reached && ((r.kind & 1u) != 0u))
    {
        float along = dot(r.ahead, l);
        if (r.kind == 1u)
        {
            float t = clamp(max(0.0f, -along - r.cone.y) * r.cone.x, 0.0f, 1.0f);
            float wide = lerp(r.narrow.y, r.narrow.x, t * t * (3.0f - 2.0f * t));
            float3 aside = r.ahead * along - l;
            reached = (-along <= r.end + 0.01f + 0.001f * abs(r.end))
                && reach_edge(r.edge_u, clamp(-along * rsqrt(max(d2, 1e-12f)), 0.0f, 1.0f))
                && (wide * sqrt(dot(aside, aside)) < 1.02f);
        }
        else
        {
            float up = -dot(r.across, l);
            float right = -dot(r.beside, l);
            float3 e = r.across * ((0.0f <= up) ? -r.sides.x : r.sides.x) - r.beside * right - l;
            float c = dot(r.across, e) * rsqrt(max(dot(e, e), 1e-12f));
            float3 g = r.beside * ((0.0f <= right) ? -r.sides.y : r.sides.y) - r.across * up - l;
            float k = dot(r.beside, g) * rsqrt(max(dot(g, g), 1e-12f));
            reached = (along < 0.002f)
                && reach_edge(r.edge_u, (0.0f <= up) ? -c : c)
                && reach_edge(r.edge_r, (0.0f <= right) ? -k : k);
        }
    }
    return reached;
}

// Whether the place is on the lamp's side of one of its planes (record +160, 32 bytes each).
bool lamp_reach_plane(float4 plane, float3 l)
{
    return plane.w - dot(l, plane.xyz) > -0.003f * (abs(plane.x) + abs(plane.y) + abs(plane.z));
}

// Whether the lamp's marks let it light a pixel with this stencil: some light the people only, or all but them, or only
// what is not indoors (bit 3 of the stencil).
bool lamp_reach_marks(uint set, uint stencil)
{
    bool person = (stencil & 3u) == 1u;
    bool all = (set & 0x20000u) == 0u;
    bool people = all || person;
    bool others = ((set & 0x4000000u) == 0u) || (all && !person);
    bool outside = ((set & 0x200000u) == 0u) || ((stencil & 8u) == 0u);
    return people && others && outside;
}

// Whether lamp_reach_marks() has anything to ask of the stencil.
bool lamp_reach_marked(uint set)
{
    return (set & 0x4220000u) != 0u;
}
