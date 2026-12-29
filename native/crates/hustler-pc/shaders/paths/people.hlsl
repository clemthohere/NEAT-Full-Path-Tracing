// From VIPT 0.3.4 by noasden (https://github.com/noasden/VIPT), GPL-3.0-or-later.
// Changed for NEAT: made of its paths, rays and lamps, for something it does not have.
// What light comes through people from behind. Everything else of ours stops at the side of a surface that is seen: ears before a window were as dark as
// wood, and hair before a lamp was a black hat.
//  - Skin: a short ray straight in, through the body the rays' scene has of somebody. Where it comes out again soon, and out of skin, that is a thin place.
//    What falls on its other side, from the sun, from a lamp and from all around, comes through by how thick it is (people.hlsli), and the title gives it
//    the colour of the skin that is seen and smooths it with the rest.
//  - Hair: a lamp behind it, and what comes from all around there, go on through each hair towards the eye. A head in the way stops them, and so does more
//    hair: the picture knows it for the first centimetres ("hairSeen"), and from there on the rays' scene, which has a closed shell of it around the heads, for mirrors.
// The sun on hair is the title's own, and it knows of the side that is turned away; so is the sun through skin that it calls thin itself.
// It lies where "settle" has nothing for people ("otherAt"); "together" adds it to what comes from around, and "skin" takes the noise off.
#include "stages.hlsl"

#define SKIN_FAR 14.0  // an ear is less than a pixel from there on,
#define HAIR_FAR 40.0  // and nobody's body is known
#define OF_PEOPLE 0x80u
#define OF_SHELLS 0x01u
#define HEAD_WIDE 0.35 // what is behind hair as near as this is whose hair it is

// Skin, faces and eyes, by the title's materials: of what people have on them those whose picture is the colour itself ("person" of colour.hlsli).
bool isSkin(uint record)
{
    uint number = recordWord(record, 0) >> 22;
    if (!gKnown && number == 159u) return true;
    if (!gKnown || number >= 512u) return false;
    uint rule = ruleOf(number), how = rule >> 3;
    return (rule & 7u) == 6u && how >= 8u && how < 32u;
}
// How far it is out of the body that "o" is in, through a face that looks away; below 0: farther than "most". "record": what is there.
float outOf(float3 o, float3 d, float most, out uint record)
{
    RayDesc r = { o, 0.0, d, most };
    QUERY(RAY_FLAG_CULL_FRONT_FACING_TRIANGLES | RAY_FLAG_CULL_NON_OPAQUE) q;
    q.TraceRayInline(scene1, RAY_FLAG_NONE, OF_PEOPLE, r);
    q.Proceed();
    record = 0u;
    if (q.CommittedStatus() != COMMITTED_TRIANGLE_HIT) return -1.0;
    record = BLOCKER(q);
    return q.CommittedRayT();
}
// How much hair there is on a way from "at" on, in metres: what lies in the shells.
float hairOn(float3 o, float3 d, float at, float most)
{
    float since = at, deep = 0.0;
    [loop] for (uint i = 0u; i < 4u && at < most; i++)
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
// The same for the way's beginning, by the picture itself. The shells are simpler than the hair that is drawn, and smaller here and there: a strand that stands outside of them had nothing
// behind it, and a band of a head's whole outline was pale before all that is brighter than the hair. The picture knows each lock, and where this frame's strands let something else be
// seen, the way is free there, as often as it should be. What is seen counts as a layer so and so deep; a pixel says nothing of what is behind its own strand. "till": so far the picture
// knows, for a way may leave it. ("axes" of this frame.)
#define HAIR_SEEN 0.04
#define HAIR_LAYER 0.03
#define HAIR_LOOKS 6u
float hairSeen(uint own, float3 o, float3 d, float most, out float till)
{
    uint which[HAIR_LOOKS], i;
    float far_[HAIR_LOOKS], long_[HAIR_LOOKS], to_[HAIR_LOOKS], from = 0.0, deep = 0.0, u = rnd();
    float2 by = rnd2();
    bool in_ = true, hides = false;
    till = 0.0;
    // (Each for a longer piece than the one before, and up to a pixel beside the way. All are asked for at once.)
    [unroll] for (i = 0u; i < HAIR_LOOKS; i++)
    {
        float k = float(i + 1u) / float(HAIR_LOOKS), to = k * k * min(most, HAIR_SEEN);
        float3 p = o + d * lerp(from, to, u);
        float c = dot(p, gZ);
        float2 at = (float2(dot(p, gX), -dot(p, gY)) / max(c, 0.05) * 0.5 + 0.5) * float2(gFull) + by * 2.0 - 1.0;
        in_ = and(and(in_, c > 0.05), and(all(at >= 0.0), all(at < float2(gFull))));
        uint2 q = min(uint2(max(at, 0.0)), gFull - 1u);
        which[i] = q.y * gFull.x + q.x; far_[i] = select(in_, c, 0.0); long_[i] = to - from;
        to_[i] = select(in_, to, 0.0);
        from = to; u = frac(u + 0.61803399); by = frac(by + float2(0.75487767, 0.56984029));
    }
    [unroll] for (i = 0u; i < HAIR_LOOKS; i++)
    {
        float had = asfloat(world.Load(OFF_FG + which[i] * 16u)), under = far_[i] - had;
        bool before = and(had > 0.0, under > 0.0), layer = and(and(before, under < HAIR_LAYER), isHair(world.Load(stuffAt(which[i])), gTick));
        // (Behind an ear, a collar or another lock nobody sees whether there is hair: from there on the shells say it.)
        hides = or(hides, and(before, !layer));
        till = select(hides, till, max(till, to_[i]));
        deep += select(and(and(layer, !hides), which[i] != own), long_[i], 0.0);
    }
    return deep;
}
// One of the lamps around, by how much of it comes through; what it brings for all of them. For hair ("s.hair") through the threads and in their colour,
// for skin what falls on "p", which faces "n"; "own" the pixel that hair is seen in. Not those the title keeps ("choose"), as for the front.
float3 oneLamp(uint own, Pixel s, float3 p, float3 n, float3 from, uint2 fit)
{
    uint cell = gridAt(p), count = min(gFarN, 256u), pick = 0xffffffffu;
    float many = 1.0, total = 0.0, its = 0.0, for_ = 1.0, u = rnd();
    if (cell)
    {
        uint held = world.Load(cell) & 255u;
        count = min(held, GRID_HELD);
        if (held > GRID_HELD) many = float(held - GRID_SURE) / float(GRID_HELD - GRID_SURE);
    }
    uint4 low = world.Load4(cell), high = world.Load4(cell + 16u);
    float2 spot = rnd2();
    gClose = 1e-4;
    [loop] for (uint j = 0u; j < count; j++)
    {
        uint i = lampHere(low, high, j);
        [branch] if (!cell) i = min(lampFar(j), 255u);
        Lamp o = lampOf(i);
        if (i >= gCount || o.gleam < 0.0 || (o.clip & notFor(true))) continue;
        float3 l = normalize(o.at - p);
        float w = guess(o, p, s.hair ? l : n);
        if (w > 0.0 && s.hair) w *= lum(hairThrough(strand(l, s.back, s.runs), s.sure, s.rough, s.dye, 0.3)) + 1e-3;
        if (!(w > 0.0)) continue;
        float stands = cell && j >= GRID_SURE ? many : 1.0;
        w *= stands;
        total += w;
        float q = w / total;
        if (u < q) { pick = i; its = w; for_ = stands; u /= q; }
        else u = (u - q) / max(1.0 - q, 1e-6);
        u = min(u, 0.99999994);
    }
    // (A lamp whose bulb this tile shows is the title's here.)
    if (pick == 0xffffffffu) return 0.0;
    [unroll] for (uint f = 0u; f < 8u; f++) if (any(fit != 0xffffffffu) && ((fit[f >> 2] >> ((f & 3u) * 8u)) & 255u) == pick && pick < 255u) return 0.0;
    float dist, faces;
    float3 l;
    // Straight across its way for hair, which has no side that it faces with.
    Lamp lamp = lampWhole(pick);
    float3 e = lampLight(lamp, p, s.hair ? normalize(lamp.at - p) : n, 0.0, l, dist, faces);
    if (!any(e > 0.0) || !all(isfinite(e))) return 0.0;
    float3 soft, sharp = inside(lamp, s, 2.0 * s.nv * s.n - s.back, l, soft);
    e *= soft * (for_ * total / its);
    if (s.hair) e *= hairThrough(strand(l, s.back, s.runs), s.sure, s.rough, s.dye, saturate(lamp.size / max(dist, 0.05))) / max(faces, 0.2);
    float till = 0.0;
    [branch] if (s.hair && !SHELLS_ALONE) e *= hairLeaves(s.dye, hairSeen(own, s.p, l, dist, till));
    // Too little to be seen: now and then a ray for all the times there was none.
    float often = min(lum(e) * gCam.exposure / max(0.01 * gLevel, 1e-20), 1.0);
    if (often < 1.0 && rnd() >= often) return 0.0;
    float3 to = onThisLamp(pick, p, spot) - from;
    float span = max(length(to), 1e-4);
    to /= span;
    if (!s.hair && !(dot(to, n) > 0.0)) return 0.0;
    gSkip = 0.004;
    bool gets = clearToLamp(from, to, max(span - gapOf(lamp, to), 0.01));
    gSkip = 0.0;
    if (!gets) return 0.0;
    e *= panes();
    if (s.hair) e *= hairLeaves(s.dye, hairOn(s.p, to, till, min(span, HEAD_WIDE)));
    return e / max(often, 1e-6);
}
float3 throughSkin(Pixel s, float before, uint stuff, uint2 fit, float top)
{
    bool fresh = ((stuff >> 23) & 7u) == (gTick & 7u), theirs = fresh && (stuff >> 26) != 0u;
    if (fresh && (stuff >> 16) != 0u && ((stuff >> 16) & 63u) != 32u) return 0.0; // woven
    uint record;
    float t = outOf(s.p, -s.g, SKIN_MOST, record);
    if (t < 0.0 || !isSkin(record)) return 0.0;
    // (The body of the rays' scene is simpler than the one that is seen: this may lie some millimetres in it.)
    float3 lets = fleshLets(t + before * saturate(dot(s.back, s.g))) * (1.0 - smoothstep(0.6 * SKIN_FAR, SKIN_FAR, s.z));
    if (!(lets.r > 0.01)) return 0.0;
    float3 n = -s.g, p = s.p + n * t, from = p + n * 0.003, e = 0.0;
    uint4 sun = facts.Load4(48);
    float3 way = asfloat(sun.xyz);
    float faces = dot(n, way);
    // (Its light through what the title calls thin is in the title's own already.)
    if (sun.w && !theirs && faces > 0.0 && sunny(from, inSun(way))) e = asfloat(facts.Load3(64)) * (faces * cloudAt(p + gCam.position - asfloat(facts.Load3(80)))) * panes();
    e += oneLamp(0u, s, p, n, from, fit);
    float away;
    gClose = 0.01;
    float3 face, came = follow(from, cosineSample(n, rnd2()), 0.0, 0.12, away, face);
    return lets * (e * INV_PI + bounded(came, top));
}
// (Four ways are looked at, by what the hair that the picture shows leaves on each. One goes, chosen by that, and counts for all: Talbot and others 2005, "Importance Resampling for Global
// Illumination". A look costs little and a ray much.)
#define HAIR_WAYS 4u
float3 throughHair(uint own, Pixel s, uint2 fit, float top)
{
    // The title gives all of it the hair's colour once more: that is taken out. And its matte light on hair stands for what goes to and fro between the
    // threads: that sends the colour's share back, and only what is left can go straight through. White hair would give more than it gets else.
    float3 left = (1.0 - s.dye) / s.dye;
    float3 light = oneLamp(own, s, s.p, s.n, s.from, fit), d = 0.0, lets = 0.0;
    float till = 0.0, all_ = 0.0, its = 0.0;
    uint ways = SHELLS_ALONE ? 1u : HAIR_WAYS;
    [loop] for (uint i = 0u; i < ways; i++)
    {
        float3 way = hairAhead(s.back, s.runs, s.sure, s.rough, float4(rnd2(), rnd2()));
        Strand h = strand(way, s.back, s.runs);
        float known = 0.0;
        float3 one = hairLets(s.dye, h.d, h.azimuth);
        [branch] if (!SHELLS_ALONE) one *= hairLeaves(s.dye, hairSeen(own, s.p, way, HEAD_WIDE, known));
        float w = lum(one);
        all_ += w;
        if (rnd() * all_ < w) { d = way; lets = one; till = known; its = w; }
    }
    all_ /= float(ways);
    // Mostly more hair is there, and then few of the rays have to go.
    float often = min(8.0 * all_, 1.0);
    if (often < 0.02 || !(its > 0.0) || rnd() >= often) return light * left;
    // Or the head. (What is on it has its light from the front, through all the hair before it.)
    if (block(1u, OF_PEOPLE, s.from, d, 0.0, HEAD_WIDE) >= 0.0) return light * left;
    lets *= hairLeaves(s.dye, hairOn(s.p, d, till, HEAD_WIDE)) * (all_ / (its * often));
    often = min(8.0 * lum(lets), 1.0);
    if (often < 0.02 || rnd() >= often) return light * left;
    float away;
    float3 face;
    gClose = 0.01;
    return (light + bounded(follow(s.from, d, 0.0, 0.12, away, face), top) * (lets / often)) * left;
}
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void flesh(uint3 id : SV_DispatchThreadID)
{
    header();
    if (!THROUGH || any(id.xy >= gFull) || gFull.x * gFull.y > PIXELS) return;
    uint index = id.y * gFull.x + id.x, stuff = world.Load(stuffAt(index));
    Outer outer;
    bool known = unpackOuter(world.Load(OFF_SUN + index * 4u), outer), hair = isHair(stuff, gTick);
#ifdef LAB_HAIR
    if (hair != (LAB_HAIR != 0)) return;
#endif
    uint4 g = world.Load4(OFF_FG + index * 16u);
    float z = asfloat(g.x);
    if (!known || !(hair || outer.person) || !(z > 0.0 && z < (hair ? HAIR_FAR : SKIN_FAR))) return;
    Place o = place(id.xy, index, g, z);
    if (!isNear(o.s.p)) return;
    loadLamps();
    axes();
    gSeed = hash32(index + 0x1f83d9abu) ^ hash32(gTick >> 10u);
    gDimension = 0u;
    float top = CLAMP_MAX * gLevel / max(gCam.exposure, 1e-20);
    uint2 fit = world.Load2(fitAt(id.xy >> 3, gFull.x));
    float3 light;
    if (hair) light = throughHair(index, o.s, fit, top);
    else light = throughSkin(o.s, outer.before, stuff, fit, top);
    if (all(isfinite(light))) world.Store(otherAt(index), pack9(bounded(light, 8.0 * top) * gCam.exposure));
    tellWrong();
}
