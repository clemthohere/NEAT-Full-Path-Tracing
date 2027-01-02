// From VIPT by noasden (https://github.com/noasden/VIPT), GPL-3.0-or-later, changed for NEAT.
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

#define SKIN_FAR 14.0 // an ear is less than a pixel from there on
#define OF_PEOPLE 0x80u

// Skin, faces and eyes, by the title's materials: of what people have on them those whose picture is the colour itself ("person" of colour.hlsli).
bool isSkin(uint record)
{
    uint number = recordWord(record, 0) >> 22;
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
// What a hair sends on of a lamp's light from behind: through itself, and white by its outer face, at a slant, where the title has no mirror's light any more.
float3 hairBehind(Pixel s, float3 l, float3 own, float wide)
{
    Strand h = strand(l, s.back, s.runs);
    float3 goes = hairThrough(h, s.sure, s.rough, own, wide);
    if (dot(l, s.n) > 0.0) return goes;
    float white;
    hairFront(h, s.sure, s.rough, own, wide, white);
    return goes + white * hairFresnel(h.d * sqrt(saturate(0.5 + 0.5 * h.azimuth)));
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
    float3 colour = hairOwn(s.dye);
    gClose = 1e-4;
    [loop] for (uint j = 0u; j < count; j++)
    {
        uint i = lampHere(low, high, j);
        [branch] if (!cell) i = min(lampFar(j), 255u);
        Lamp o = lampOf(i);
        if (i >= gCount || o.gleam < 0.0 || (o.clip & notFor(true))) continue;
        float3 l = normalize(o.at - p);
        float w = guess(o, p, s.hair ? l : n);
        if (w > 0.0 && s.hair) w *= lum(hairBehind(s, l, colour, 0.3)) + 1e-3;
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
    if (s.hair) e *= hairBehind(s, l, colour, saturate(lamp.size / max(dist, 0.05))) / max(faces, 0.2);
    float till = 0.0;
    [branch] if (s.hair && !SHELLS_ALONE) e *= hairLeaves(colour, hairSeen(own, s.p, l, dist, till));
    // Too little to be seen: now and then a ray for all the times there was none.
    float often = min(lum(e) * gCam.exposure / max(0.01 * gLevel, 1e-20), 1.0);
    if (often < 1.0 && rnd() >= often) return 0.0;
    float held;
    float3 to = onThisLamp(pick, p, spot, held) - from;
    float span = max(length(to), 1e-4);
    to /= span;
    if (!s.hair && !(dot(to, n) > 0.0)) return 0.0;
    gSkip = 0.004;
    bool gets = clearToLamp(from, to, max(span - max(gapOf(lamp, to), held), 0.01));
    gSkip = 0.0;
    if (!gets) return 0.0;
    e *= panes();
    if (s.hair) e *= hairLeaves(colour, hairOn(s.p, to, till, min(span, HEAD_WIDE)));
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
    // (Its light through what the title calls thin is in the title's own already, unless OWN_SUN owns direct sun.)
    if (sun.w && (OWN_SUN || !theirs) && faces > 0.0 && sunny(from, inSun(way)))
        e = (OWN_SUN ? directSunRgb() : asfloat(facts.Load3(64))) * (faces * cloudAt(p + gCam.position - asfloat(facts.Load3(80)))) * panes();
    e += oneLamp(0u, s, p, n, from, fit);
    float away;
    gClose = 0.01;
    float3 face, came = follow(from, cosineSample(n, rnd2()), 0.0, 0.12, away, face);
    return lets * (e * INV_PI + bounded(came, top));
}
// (Four ways are looked at, by what the hair that the picture shows leaves on each. One goes, chosen by that, and counts for all: Talbot and others 2005, "Importance Resampling for Global
// Illumination". A look costs little and a ray much.)
#define HAIR_WAYS 4u
#define HAIR_MOST 0.01 // by "CLAMP_MAX": what one way ahead may bring at the most, as it is seen, for few of them meet a sunlit spot behind the hair. With the lamp four times that ("flesh")
float3 throughHair(uint own, Pixel s, uint2 fit, float top)
{
    float3 left = hairGoes(s.dye), colour = hairOwn(s.dye);
    float3 light = oneLamp(own, s, s.p, s.n, s.from, fit), d = 0.0, lets = 0.0;
    [branch] if (OWN_SUN && facts.Load(60) != 0u)
    {
        float3 l = asfloat(facts.Load3(48));
        float through = cloudAt(s.p + gCam.position - asfloat(facts.Load3(80)));
        float3 eSun = directSunRgb() * through;
        float3 backSun = eSun * hairBehind(s, l, colour, saturate(sunDisc(through)));
        float tillSun = 0.0;
        [branch] if (!SHELLS_ALONE) backSun *= hairLeaves(colour, hairSeen(own, s.p, l, HEAD_WIDE, tillSun));
        if (any(backSun > 0.0) && block(1u, OF_PEOPLE, s.from, l, 0.0, HEAD_WIDE) < 0.0 && sunny(s.from, inSun(l, through)))
            light += backSun * panes() * hairLeaves(colour, hairOn(s.p, l, tillSun, HEAD_WIDE));
    }
    float till = 0.0, all_ = 0.0, its = 0.0;
    uint ways = SHELLS_ALONE ? 1u : HAIR_WAYS;
    [loop] for (uint i = 0u; i < ways; i++)
    {
        float3 way = hairAhead(s.back, s.runs, s.sure, s.rough, float4(rnd2(), rnd2()));
        Strand h = strand(way, s.back, s.runs);
        float known = 0.0;
        float3 one = hairLets(colour, h.d, h.azimuth);
        [branch] if (!SHELLS_ALONE) one *= hairLeaves(colour, hairSeen(own, s.p, way, HEAD_WIDE, known));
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
    lets *= hairLeaves(colour, hairOn(s.p, d, till, HEAD_WIDE)) * (all_ / (its * often));
    often = min(8.0 * lum(lets), 1.0);
    if (often < 0.02 || rnd() >= often) return light * left;
    float away;
    float3 face;
    gClose = 0.01;
    float3 came = follow(s.from, d, 0.0, 0.12, away, face) * (lets / often);
    return light * left + bounded(came * left * s.dye, HAIR_MOST * top) / s.dye;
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
    if (hair) light = bounded(throughHair(index, o.s, fit, top) * o.s.dye, 4.0 * HAIR_MOST * top) / o.s.dye;
    else light = throughSkin(o.s, outer.before, stuff, fit, top);
    if (all(isfinite(light))) world.Store(otherAt(index), pack9(bounded(light, 8.0 * top) * gCam.exposure));
    tellWrong();
}
