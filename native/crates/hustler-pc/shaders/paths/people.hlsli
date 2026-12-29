// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
// How light goes through people: through skin where it is thin, and along the threads of hair. Written from what is published, nothing is copied:
//  - skin: Christensen and Burley 2015 ("Approximate Reflectance Profiles for Efficient Subsurface Scattering"), with what Jensen and others 2001
//    ("A Practical Model for Subsurface Light Transport", table of measured media, "skin1") measured on an arm;
//  - hair: the lobes of Marschner and others 2003 ("Light Scattering from Human Hair Fibers") as Karis 2016 fitted them to d'Eon and others 2011
//    ("Physically Based Hair Shading in Unreal", SIGGRAPH course "Physically Based Shading in Theory and Practice");
//  - many hairs behind each other: the forward part of Zinke and others 2008 ("Dual Scattering Approximation for Fast Multiple Scattering in Hair");
//  - what the colour of hair says of a single one: Chiang and others 2016 ("A Practical and Controllable Hair and Fur Model for Production Path Tracing").

// ---------------------------------------------------------------------- skin
// Light that falls on one side of skin so and so thick (metres), and how much of it leaves on the other: the profile of what leaves around the place
// where it came in, added up from there on where it has gone that far. Jensen's skin lets light go 3.67, 1.37 and 0.68 mm on the average (1 / sqrt(3 a
// (a + s)), a what is taken and s what is scattered in a millimetre); by its colour (0.44, 0.22, 0.13) that is these lengths of the profile. Red goes
// farthest: 3 mm of an ear let 30, 6 and 0.4 hundredths through, 1 cm of a finger 3, 0 and 0.
// The title multiplies it with the colour of the skin that is seen: nothing of that is in here.
#define SKIN_LENGTH float3(0.00104, 0.00039, 0.000186)
#define SKIN_LEAST 0.001 // nobody is thinner than this
#define SKIN_MOST 0.016  // behind so much nothing is left that would be seen
float3 fleshLets(float thick)
{
    float3 e = exp(-max(thick, SKIN_LEAST) / (3.0 * SKIN_LENGTH));
    return 0.25 * e * (e * e + 3.0);
}

// ---------------------------------------------------------------------- hair
#define HAIR_MIRRORS 0.0465 // what the face of a hair mirrors straight on, which bends light by 1.55: the title has the same number
#define HAIR_TILT 0.035  // the scales of a hair stand off from it, open towards its tip (radians)
#define SHELLS_ONLY TRIES(8192u) // "path_order 8192": how much hair is on a way by the shells of the rays' scene alone, to compare
#define OLD_HAIR TRIES(2048u) // "path_order 2048": hair as it was before version 18, to compare
// How many hairs light passes on a metre through combed hair: a hundred thousand of 0.07 mm and 20 cm over a head make some ten in a centimetre, but in locks, with gaps between
// them that most of the light goes by. So many are right where "hairSeen" says how much hair is there, by heads of strands whose light was worked out way by way: where dark hair glows
// too far in from its outline, more; where hair before a window stays black, less.
#define HAIR_DENSE (SHELLS_ONLY ? 200.0 : 150.0)
#define HAIR_AHEAD 0.85 // and how much of what goes through single hairs by those heads is given: all would be 1
float hairFresnel(float c)
{
    float a = 1.0 - saturate(c), b = a * a;
    return HAIR_MIRRORS + (1.0 - HAIR_MIRRORS) * b * b * a;
}
float bell(float wide, float x) { return 0.398942280 / wide * exp(-0.5 * x * x / (wide * wide)); }
// The colour of hair, as "dye", without noughts. It is that of a dense mass of it, light going to and fro between its threads and all.
float3 hairDye(float3 colour) { return clamp(colour, 0.004, 0.95); }
// What a single hair of it lets through straight across, which is far more: hair of a colour of 0.05 a third. (Chiang's formula 9, with a roughness of 0.3 around the hair.)
float3 hairOnce(float3 dye) { float3 l = log(dye); return OLD_HAIR ? dye : exp(-0.1154 * l * l); }
// How much of what falls on hair comes back in its colour: all of it says that colour, but a part of light hair's goes on through it ("hairGoes"), and white hair would give more than it gets.
// (Fitted to the same heads of strands. Dark ones send back up to 1.3 there: not taken.)
float3 hairMatte(float3 dye) { return OLD_HAIR ? 1.0 : min(0.45 - 0.235 * log(dye), 1.0); }
// What a hair sends on of light straight ahead, through itself: not what goes around it. "d": the cosine of half the angle between the ways along the
// hair, "azimuth" the cosine of that around it (-1: straight ahead).
float3 hairLets(float3 dye, float d, float azimuth)
{
    float bends = 1.19 / d + 0.36 * d, a = 1.0 / bends;
    float h = saturate((1.0 + a * (0.6 - 0.8 * azimuth)) * sqrt(saturate(0.5 + 0.5 * azimuth))), left = 1.0 - hairFresnel(d * sqrt(1.0 - h * h));
    return left * left * pow(dye, sqrt(max(1.0 - h * h * a * a, 0.0)) / (2.0 * d));
}
// How light goes past a hair that runs along "t": the sines of both ways along it, the cosine of half the angle between those, and that around it.
struct Strand { float si, sr, d, azimuth; };
Strand strand(float3 l, float3 v, float3 t)
{
    Strand o;
    o.si = clamp(dot(t, l), -0.9995, 0.9995); o.sr = clamp(dot(t, v), -0.9995, 0.9995);
    float ci = sqrt(1.0 - o.si * o.si), cr = sqrt(1.0 - o.sr * o.sr);
    o.d = max(sqrt(saturate(0.5 * (1.0 + ci * cr + o.si * o.sr))), 0.05);
    o.azimuth = clamp((dot(l, v) - o.si * o.sr) / (ci * cr), -1.0, 1.0);
    return o;
}
// What a hair sends to the eye for each steradian, of light that comes with a strength of 1 across its way (no cosine of any surface). Around the whole
// hair each lobe has as much as goes into it: all together, a white hair gives back what it gets, within some hundredths. "sure": how surely "t" runs
// towards its tip; "wide": the lamp's size, as a sine.
//  - to the front: "mirror", by its outer face, as if that mirrored all, for the title multiplies this with how much it does; and what went in and comes
//    back from its inner side, in its colour;
//  - "hairThrough": straight through it, seen when the light stands behind.
float hairWide(float rough) { return clamp(rough * rough, 0.01, 1.0); }
float3 hairFront(Strand h, float sure, float rough, float3 dye, float wide, out float mirror)
{
    float w = hairWide(rough), w2 = 0.25 * wide * wide, sum = h.si + h.sr, tilt = HAIR_TILT * sure, inner = hairFresnel(0.5 * h.d), once = 1.0 - inner;
    mirror = bell(sqrt(w * w + w2), sum + 2.0 * tilt) * 0.25 * sqrt(saturate(0.5 + 0.5 * h.azimuth));
    return bell(sqrt(4.0 * w * w + w2), sum - 4.0 * tilt) * exp(17.0 * h.azimuth - 16.78) * once * once * inner * pow(dye, 0.8 / h.d);
}
float3 hairThrough(Strand h, float sure, float rough, float3 dye, float wide)
{
    float w = hairWide(rough);
    return bell(sqrt(0.25 * w * w + 0.25 * wide * wide), h.si + h.sr - HAIR_TILT * sure) * exp(-3.65 * h.azimuth - 3.98) * hairLets(dye, h.d, h.azimuth);
}
// What so much hair (metres) on the way leaves of light that goes on ahead through one hair after the other ("once": what one lets through).
float hairsOn(float deep) { return min(0.3 + deep * HAIR_DENSE, 60.0); }
float3 hairLeaves(float3 once, float deep) { return OLD_HAIR ? pow(0.83 * pow(once, 0.6), min(deep * 400.0, 60.0)) : pow(0.85 * pow(once, 0.46), hairsOn(deep)); }
// All that goes ahead against what does so in single file, by the same heads: dark hair loses less on the way around its hairs, light hair has a part of it in "hairMatte".
// The title gives all of it the hair's colour once more: that is taken out.
float3 hairGoes(float3 dye, float3 once) { return (OLD_HAIR ? 1.0 - dye : HAIR_AHEAD * (1.45 - 0.85 * once)) / dye; }
// A way ahead through a hair, by its share: from where light comes that it sends to "v". (The bell around the hair is as wide as the lobe above.)
float3 hairAhead(float3 v, float3 t, float sure, float rough, float4 u)
{
    float sr = clamp(dot(t, v), -0.98, 0.98);
    float2 r = sqrt(-2.0 * log(max(u.xz, 1e-6)));
    float si = clamp(-sr + HAIR_TILT * sure + 0.5 * hairWide(rough) * r.x * cos(6.28318530718 * u.y), -0.98, 0.98), turn = clamp(0.57 * r.y * cos(6.28318530718 * u.w), -PI, PI);
    float3 across = normalize(v - t * sr), beside = cross(t, across);
    return normalize(t * si + sqrt(1.0 - si * si) * (beside * sin(turn) - across * cos(turn)));
}
// The way turns a little with each hair it goes on through.
float3 hairTurned(float3 d, float3 t, float rough, float deep, float4 u)
{
    float2 r = sqrt(-2.0 * log(max(u.xz, 1e-6))) * sqrt(min(hairsOn(deep), 8.0));
    float along = dot(d, t), si = clamp(along + 0.5 * hairWide(rough) * r.x * cos(6.28318530718 * u.y), -0.98, 0.98), turn = clamp(0.57 * r.y * cos(6.28318530718 * u.w), -PI, PI);
    float3 a = normalize(d - t * along);
    return normalize(t * si + sqrt(max(1.0 - si * si, 0.0)) * (a * cos(turn) + cross(t, a) * sin(turn)));
}

// ------------------------------------------------------------ what is behind
#define OF_PEOPLE 0x80u
#define OF_SHELLS 0x01u
#define HEAD_WIDE 0.35 // what is behind hair as near as this is whose hair it is
// How much hair there is on the beginning of a way, in metres, by the picture itself. The shells are simpler than the hair that is drawn, and smaller here and there: a strand that
// stands outside of them had nothing behind it, and a band of a head's whole outline glowed before something bright. The picture knows each lock, and where this frame's strands let something
// else be seen, the way is free there, as often as it should be. What is seen counts as a layer so and so deep, and a pixel says nothing of what is behind its own strand.
// By heads of strands again: 0.9 to 1.0 of the light that comes through them, across all the outline, whether a shell fits them or is 8 mm smaller; by the shells alone 0.5 to 0.7, or 1.5.
// "till": so far the picture knows, for a way may leave it. ("axes" of this frame.)
#define HAIR_SEEN 0.04
#define HAIR_LAYER 0.03
#define HAIR_LOOKS 6u
float hairSeen(uint own, float3 o, float3 d, float most, out float till)
{
    uint which[HAIR_LOOKS], i;
    float far_[HAIR_LOOKS], long_[HAIR_LOOKS], from = 0.0, deep = 0.0, u = rnd();
    float2 by = rnd2();
    bool in_ = true;
    till = 0.0;
    [unroll] for (i = 0u; i < HAIR_LOOKS; i++)
    {
        float k = float(i + 1u) / float(HAIR_LOOKS), to = k * k * min(most, HAIR_SEEN);
        float3 p = o + d * lerp(from, to, u);
        float c = dot(p, gZ);
        float2 at = (float2(dot(p, gX), -dot(p, gY)) / max(c, 0.05) * 0.5 + 0.5) * float2(gFull) + by * 2.0 - 1.0;
        in_ = and(and(in_, c > 0.05), and(all(at >= 0.0), all(at < float2(gFull))));
        uint2 q = min(uint2(max(at, 0.0)), gFull - 1u);
        which[i] = q.y * gFull.x + q.x; far_[i] = select(in_, c, 0.0); long_[i] = to - from;
        till = select(in_, to, till);
        from = to; u = frac(u + 0.61803399); by = frac(by + float2(0.75487767, 0.56984029));
    }
    [unroll] for (i = 0u; i < HAIR_LOOKS; i++)
    {
        float had = asfloat(world.Load(OFF_FG + which[i] * 16u)), under = far_[i] - had;
        bool hair = isHair(world.Load(stuffAt(which[i])), gTick);
        deep += select(and(and(hair, which[i] != own), and(had > 0.0, and(under > 0.0, under < HAIR_LAYER))), long_[i], 0.0);
    }
    return deep;
}
// The same from "at" on: what lies in the shells.
float hairOn(float3 o, float3 d, float at, float most)
{
    float since = at, deep = 0.0;
    [loop] for (uint i = 0u; i < 4u; i++)
    {
        RayDesc r = { o, at, d, most };
        QUERY(RAY_FLAG_FORCE_OPAQUE) q;
        q.TraceRayInline(scene1, RAY_FLAG_NONE, OF_SHELLS, r);
        q.Proceed();
        if (q.CommittedStatus() != COMMITTED_TRIANGLE_HIT) break;
        float t = q.CommittedRayT();
        if (!q.CommittedTriangleFrontFace()) deep += t - since;
        since = t;
        at = t + 0.001;
    }
    return deep;
}
// A way on ahead through the hair at "p" and all that is behind it, and what is left on it of the light from there. Nothing, where the head is behind: what is on that has its light from the
// front, through all the hair before it. "own": the pixel it is seen in.
#define HAIR_WAYS 4u
bool aheadThrough(uint own, float3 p, float3 from, float3 v, float3 t, float sure, float rough, float3 dye, out float3 d, out float3 lets)
{
    float3 once = hairOnce(dye), one = 0.0;
    float till = 0.0, deep = 0.0, all_ = 0.0, its = 0.0;
    d = -v; lets = 0.0;
    // One of four goes, by what the hair that the picture shows leaves on each, and counts for all (Talbot and others 2005, "Importance Resampling for Global Illumination"): a look costs little and a ray much.
    bool looks = !OLD_HAIR && !SHELLS_ONLY;
    uint ways = looks ? HAIR_WAYS : 1u;
    [loop] for (uint i = 0u; i < ways; i++)
    {
        float3 a = hairAhead(v, t, sure, rough, float4(rnd2(), rnd2()));
        Strand h = strand(a, v, t);
        float known = 0.0, hair = 0.0;
        [branch] if (looks) hair = hairSeen(own, p, a, HEAD_WIDE, known);
        float3 l = hairLets(once, h.d, h.azimuth);
        float w = lum(l * hairLeaves(once, hair));
        all_ += w;
        if (rnd() * all_ < w) { d = a; one = l; deep = hair; till = known; its = w; }
    }
    all_ /= float(ways);
    float often = looks ? min(8.0 * all_, 1.0) : 1.0;
    if (often < 0.02 || !(its > 0.0) || rnd() >= often) return false;
    deep += hairOn(p, d, till, HEAD_WIDE);
    lets = one * hairLeaves(once, deep) * (all_ / (its * often));
    if (!(lum(lets) > 0.002)) return false;
    if (!OLD_HAIR) d = hairTurned(d, t, rough, deep, float4(rnd2(), rnd2()));
    return block(1u, OF_PEOPLE, from, d, 0.0, HEAD_WIDE) < 0.0;
}
