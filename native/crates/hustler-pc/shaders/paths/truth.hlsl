// From VIPT by noasden (https://github.com/noasden/VIPT), GPL-3.0-or-later. Changed for NEAT: what stands here is ours, built on its materials, lamps,
// sky and rays.
// The reference ("set path_reference on" in a scene, never for a player): the light on each pixel worked out the long way, frame after frame, while the camera
// and the world stand still, so that pictures of the normal way can be measured against it. It runs behind all of the normal way and writes over what that found.
//
// It has no light cache, no hints, no ways taken over from other frames or pixels, no bound on what one ray may bring, no evening out, none of the title's
// measure of narrow places, and mirrors as rough as they are. What it asks:
//  - of each pixel in each frame a way all around, one that mirrors, one more off a varnish or water, one through what is thin; two lamps in front, two behind;
//  - of each way up to 12 places ("bounces"), chance ends some from the third on, and those that go on count for as much more. At every place: a ray to the
//    disc of the sun, one to a lamp of all there are, what glows there, and on from there by what the surface is.
// The sun that windows throw about is asked for as well, by all panes there are ("suns.hlsli"), at each place whose way on is spread light: chance would find it once
// in a hundred thousand ways. The highlight of the sun on such a pane counts for mirrors alone then.
// Each light is counted once: the sun and the lamps are no things that rays meet, so they are only asked for, never found by chance; the sky and all that glows
// are only found by chance, never asked for. The sun on the pixel itself, and its gleam there, are the title's, as they are the normal way's.
//
// What it still has in common with the normal way, and so can't show a fault of (docs/PC_RENDER.md, "The reference", has the same list):
//  - the rays' scene: simpler than the picture, without grass (but "among"), hair and most of what is small; what is far away simpler still. Rays start a little
//    before the surface ("startOf"), those behind the first at most 12 mm before it. What leans under its own surface by its normal map brings nothing.
//  - what a surface is behind the first place: its colour by "albedo", its metal and gloss by "finished" or, where it is painted, by the numbers of "varnish". What
//    neither knows is matte.
//    Leaves let the sun through by the rule of "meet", and nothing else. Panes with a room behind them are solid from outside, and not there from inside.
//  - what glass leaves of the light that goes through it ("panes", tint.hlsli), straight on, and which panes throw the sun and how much ("suns.hlsli": those the
//    normal way's rays have met, with what they learned of them).
//  - how a lamp shines: the title's formulas for its middle ("lampLight", "shine", "inside"), what share of it bounces ("share"), and that nothing within 35 cm
//    of it is in its way. A lamp's own glass, where it glows, is met besides.
//  - the sky's two pictures without the sun's disc; the title's own haze on the ways of light ("aired"), and on the first stretch of a mirror what is seen of it ("hazed").
//  - what mirrors show that the last picture had ("shownThen": that picture has this light in it by then). "set mirrors_ask_picture off" leaves it out here too.
//  - on people's skin and clothes where ways of light start ("closeStart"), and what the picture's depth shows within 5 cm of them, with the last picture's light ("intoThem", "fromThem").
//  - how the title puts light, mirror and layers together, with the share its own table gives a mirror ("whole": within 0.03), and which layer it has for which
//    of its two mirrors ("secondLayer", matter.hlsl).
//  - glass and water before the picture and the light in the haze stay the normal way's.
// And it has no light through people's skin and hair ("flesh"): there the normal way is lighter, and right to be.
// The mean settles for a picture that trembles by parts of a pixel, as DLSS wants it: see "fits".
#include "stages.hlsl"

// In place of "dump": 256 bytes (twice 128, for this frame and the last: the tick, since which tick, the size of the picture; the camera, 4 x 16, and how light
// the sun is; the way to it; as they were in the first of these frames), then for each pixel 72: the mean of its light, unexposed, of how many frames (16 bits)
// and in how many its way met the sky (16); of what it mirrors, since which tick; of what lies under a varnish; how far the light of the frames was from their
// mean (the sum of the squares); how far the surface is (half) and which layers it has; which way it faces; four parts of its light ("told").
#define SUMS 256u
#define SUM_SIZE 72u
#define SUM_MOST 65535u
#define STILL 0.002 // metres the camera may move
struct Sum { float3 light, gleam, under; uint many, sky; float stray, z; float3 n; uint layers; float4 told; }; // ("layers": of "Place"; "told", for the log: OFF_PARTS, 15 to 18)
uint sumAt(uint index) { return SUMS + min(index, PIXELS - 1u) * SUM_SIZE; }
// False: there is nothing yet, or it is of another view.
bool sumOf(uint index, uint since, out Sum m)
{
    uint a = sumAt(index);
    uint4 u = dump.Load4(a), v = dump.Load4(a + 16u), w = dump.Load4(a + 32u);
    uint2 x = dump.Load2(a + 48u);
    m.told = asfloat(dump.Load4(a + 56u));
    m.light = asfloat(u.xyz); m.gleam = asfloat(v.xyz); m.under = asfloat(w.xyz);
    m.many = u.w & 65535u; m.sky = u.w >> 16;
    m.stray = asfloat(w.w); m.z = f16tof32(x.x & 65535u); m.n = unpackNormal(x.y); m.layers = x.x >> 16;
    return v.w == since && m.many > 0u;
}
void keep(uint index, uint since, Sum m)
{
    uint a = sumAt(index);
    dump.Store4(a, uint4(asuint(m.light), m.many | m.sky << 16));
    dump.Store4(a + 16u, uint4(asuint(m.gleam), since));
    dump.Store4(a + 32u, uint4(asuint(m.under), asuint(m.stray)));
    dump.Store2(a + 48u, uint2(f32tof16(m.z) | m.layers << 16, packNormal(m.n)));
    dump.Store4(a + 56u, asuint(m.told));
}
// Since which frame the sums hold: from this one on if there was none right before it, or if the camera or the sun moved since then. It is the first of these
// frames that all others are held against, or a slow turn would never count. (The picture trembles by up to half a pixel each way, so the middle of the view may
// be off by a whole one each way.)
uint sinceWhen()
{
    uint a = ((gTick ^ 1u) & 1u) * 128u;
    uint4 head = dump.Load4(a);
    if (head.x + 1u != gTick || any(head.zw != gFull)) return gTick;
    float4 x = asfloat(dump.Load4(a + 16u)), y = asfloat(dump.Load4(a + 32u)), z = asfloat(dump.Load4(a + 48u)), at = asfloat(dump.Load4(a + 64u)), sun = asfloat(dump.Load4(a + 80u));
    uint4 now = facts.Load4(48);
    bool same = distance(x.xyz, gCam.x) < 5e-4 * length(gCam.x) && distance(y.xyz, gCam.y) < 5e-4 * length(gCam.y)
        && distance(z.xyz, gCam.z) < 3.0 * length(gCam.y) / float(gFull.y) && distance(at.xyz, gCam.position) < STILL;
    float3 rgb = now.w ? asfloat(facts.Load3(64)) : 0.0, was = float3(x.w, y.w, z.w);
    same = same && lum(abs(rgb - was)) <= 0.02 * lum(was) && (!now.w || distance(sun.xyz, asfloat(now.xyz)) < 1e-3);
    return same ? head.y : gTick;
}
// For the next frame. (Nobody reads this half in this one.)
void keepSince(uint since)
{
    uint to = (gTick & 1u) * 128u, from = (to ^ 128u);
    dump.Store4(to, uint4(gTick, since, gFull));
    if (since != gTick)
    {
        [unroll] for (uint i = 1u; i < 6u; i++) dump.Store4(to + i * 16u, dump.Load4(from + i * 16u));
        return;
    }
    uint4 sun = facts.Load4(48);
    uint3 rgb = sun.w ? facts.Load3(64) : 0u;
    dump.Store4(to + 16u, uint4(asuint(gCam.x), rgb.x));
    dump.Store4(to + 32u, uint4(asuint(gCam.y), rgb.y));
    dump.Store4(to + 48u, uint4(asuint(gCam.z), rgb.z));
    dump.Store4(to + 64u, uint4(asuint(gCam.position), 0u));
    dump.Store4(to + 80u, uint4(sun.xyz, 0u));
}
// Whether what the pixel shows in this frame is the surface its sums are of. The picture trembles by parts of a pixel: along an edge a pixel is one thing now
// and another in the next frame, and the mean of both would lie on both as a seam.
bool fits(Sum m, Place o, float3 way) { return m.layers == o.layers && abs((m.z - o.s.z) * dot(way, o.s.g)) < 0.01 + 0.005 * o.s.z && dot(m.n, o.s.n) > 0.8; }

// ------------------------------------------------------------- random numbers
// "rnd2" goes through one and the same sequence for each thing a way asks, each from a start of its own that lasts a thousand frames: what two of them have
// to do with one another stays as it is for so long. For a few rays that hardly matters, but a mean of thousands would settle beside the truth. Here each
// frame has new starts for all.
void dice(uint index, uint of) { gSeed = hash32(index * 0x9e3779b1u + of) ^ hash32(gTick * 0x85ebca6bu + of * 0x632be5abu); gDimension = 0u; }
// But the first step of a way goes through one even sequence in time, for each pixel and kind another: however many frames there are, they look all around
// as evenly as so many can (Roberts' sequence, as in "evenly").
float2 inTurn(uint index, uint kind, uint time)
{
    uint a = hash32(index * 8u + kind + 0x5bd1e995u), b = hash32(a ^ 0x2545f491u);
    uint2 v = uint2(a + time * 3242174889u, b + time * 2447445414u);
    return float2(v >> 8) * (1.0 / 16777216.0);
}

// ------------------------------------------------------------------- mirrors
// Where a rough mirror sends a way, by its share of the facets that are seen, as rough as it is ("mirrorSpread" makes smooth ones flawless).
float3 trueWay(Pixel s, float2 u)
{
    float3 t = s.t, b = cross(s.t, s.n);
    if (s.much == 0.0) frame(s.n, t, b);
    float3 h = facet(float3(dot(s.back, t), dot(s.back, b), s.nv), eachWay(s, s.alpha), u);
    return reflect(-s.back, t * h.x + b * h.y + s.n * h.z);
}

// ---------------------------------------------------------------------- ways
// What the place a way has met sends on: evenly all around, and what is painted off its varnish or metal too, by the numbers "varnish" goes by.
struct Made { float3 dull, f0; float alpha; float3 more; bool shines; }; // "more": what rough metal loses between its facets ("glossWhole")
float slope(float alpha, float c) { return sqrt(alpha * alpha * (1.0 - c * c) + c * c); }
float3 fresnel(float3 f0, float c) { float x = 1.0 - saturate(c), x2 = x * x; return f0 + (1.0 - f0) * (x2 * x2 * x); }
// Of light from "l" towards "v", without the cosine.
float3 sends(Made m, float3 n, float3 v, float3 l)
{
    float3 f = m.dull * INV_PI;
    float nl = dot(n, l), nv = max(dot(n, v), 1e-3);
    if (!m.shines || !(nl > 0.0)) return f;
    float3 h = normalize(l + v);
    float nh = saturate(dot(n, h)), a2 = m.alpha * m.alpha, e = nh * nh * (a2 - 1.0) + 1.0;
    return f + fresnel(m.f0, dot(v, h)) * m.more * (a2 * INV_PI / max(e * e, 1e-12) * 0.5 / max(nl * slope(m.alpha, nv) + nv * slope(m.alpha, nl), 1e-6));
}
// How far before a place the rays from there start: 12 mm, but no farther than half way to what is right before it ("cellsAim" has why).
float clearOf(float3 p, float3 g)
{
    float gap = isNear(p) ? block(1u, LIGHT_SEES & 0x7Fu, p + g * 0.001, g, 0.0, 2.0 * CELL_OUT) : -1.0;
    return gap >= 0.0 ? 0.5 * gap : CELL_OUT;
}
// The light of all lamps on a place that a way has met, by one of them: each has its turn as often as "guess" says it may count there. The title has them shine by
// their middle; how much of the lamp the place sees, a ray to any spot on it says.
float3 lampThere(Made m, float3 p, float3 from, float3 n, float3 g, float3 v, bool through = false) // ("through": of what lies behind something thin)
{
    float total = 0.0, chosen = 0.0, u = rnd();
    uint pick = ~0u;
    gClose = 1e-4;
    [loop] for (uint j = 0u; j < min(gFarN, 256u); j++)
    {
        uint i = lampFar(j);
        float w = guess(i, p, n) * share(i);
        if (!(w > 0.0)) continue;
        total += w;
        float q = w / total;
        if (u < q) { pick = i; chosen = w; u /= q; }
        else u = (u - q) / max(1.0 - q, 1e-6);
        u = min(u, 0.99999994);
    }
    if (pick == ~0u) return 0.0;
    float3 l; float away;
    float3 e = lampLight(pick, p, n, l, away) * (share(pick) * total / chosen);
    if (!any(e > 0.0) || !all(isfinite(e))) return 0.0;
    float held;
    float3 to = onThisLamp(pick, p, rnd2(), held) - from;
    float span = max(length(to), 1e-4);
    to /= span;
    if (!(dot(to, g) > 0.0) || (through && ownGlass(lampOf(pick), away, l))) return 0.0;
    return clearToLamp(from, to, max(span - max(gapOf(pick, to), held), 0.01)) ? e * panes() * sends(m, n, v, to) : 0.0;
}
// For the log: of a way all around, what the light cache says of the light that its first place sends on, and what the way finds there itself; the sky, if there
// is no such place.
static float3 gSaid, gThere, gStraight;
static uint gCellOf;           // the cell that says it
static float3 gCellAt, gCellN; // of which place, and which way that faces
static float3 gCellRound; // which way the end faces as it is shaded
static float gCellWas;    // and how far from how it lies it would without "ROUND_MOST" (a cosine)
// The place where the cache is most above what is found there straight, with all that says why (OFF_WORST).
void saidWorst(uint number, float by)
{
    uint had;
    if (!(by > 0.01) || gCellOf == NO_CELL) return;
    world.InterlockedMax(OFF_WORST, asuint(by), had);
    if (had >= asuint(by)) return;
    uint4 from = world.Load4(OFF_PLACE + gCellOf * 16u), lit = world.Load4(OFF_LIT + gCellOf * 32u);
    float3 rest = asfloat(world.Load3(OFF_LIT + gCellOf * 32u + 16u)), p = asfloat(from.xyz) - gCam.position, n = unpackNormal(from.w), s = asfloat(facts.Load3(48));
    float power = gCam.exposure;
    bool sun = facts.Load(60) != 0u && dot(n, s) > 0.0 && sunny(p + n * CELL_OUT, s);
    float now = lum(direct<4>(p, n, 4u, 0.0016)), thrown = lum(thrownOn(p, p + n * CELL_OUT, n, n, world.Load(OFF_SUNS), SUNS));
    world.Store4(OFF_WORST + 4u, uint4(number + 1u, asuint(gCellAt + gCam.position)));
    world.Store4(OFF_WORST + 20u, uint4(packNormal(gCellN), from.xyz));
    world.Store4(OFF_WORST + 36u, uint4(from.w, asuint(float2(lum(asfloat(lit.xyz)), lum(rest)) * power), sun ? 1u : 0u));
    world.Store3(OFF_WORST + 52u, uint3(asuint(float2(now, thrown) * power), lit.w));
    // What stands between it and the sun from either side, what is over it, and how much room there is before both places.
    float3 o = p + n * clearOf(p, n);
    uint2 what = 0u;
    float2 far = -1.0;
    [unroll] for (uint i = 0u; i < 2u; i++)
    {
        far[i] = block(1u, 0xffu, o, i ? float3(0.0, 0.0, 1.0) : s, 0.0, 200.0);
        if (far[i] >= 0.0) what[i] = recordWord(gBlocker, 0) >> 22 | (gBlockerFront ? 0x10000u : 0u);
    }
    world.Store4(OFF_WORST + 64u, uint4(asuint(far), what));
    world.Store4(OFF_WORST + 80u, asuint(float4(clearOf(p, n), clearOf(gCellAt, gCellN), dot(gCellRound, s), dot(gCellN, s))));
}
bool toldOf() { return !(hash32(gSeed + 0x5851f42du) & 63u); } // (of a few ways)
static float gWhyOf[8]; // straight: as the cell has it, at its place now, thrown there, here by the same rule, thrown here; around as the cell has it; the sun there, here
static float3 gThrown;  // what the reference finds thrown there
static bool gWhy_;
// What the cell of a way's end has, asked again: "part" is what the end sends on of what comes to it. ("size": the cell's.)
void whyOf(float3 p, float3 n, float3 part, Lit l, float size)
{
    uint4 whose = world.Load4(OFF_PLACE + gCellOf * 16u);
    float3 s = asfloat(facts.Load3(48)), at[2] = { asfloat(whose.xyz) - gCam.position, p }, way[2] = { unpackNormal(whose.w), n };
    gWhyOf[0] = lum(part * max(l.all - l.rest, 0.0)); gWhyOf[5] = lum(part * l.rest);
    [loop] for (uint i = 0u; i < 2u; i++)
    {
        // (As "cellsAim" and "cellsSettle" have it.)
        float3 q = at[i] - way[i] * (CELL_OUT - clearOf(at[i], way[i]));
        float3 straight = direct<4>(q, way[i], 4u, min(0.09 * size * size, 1.0)), thrown = thrownOn(q, q + way[i] * CELL_OUT, way[i], way[i], world.Load(OFF_SUNS), SUNS);
        gWhyOf[1u + 2u * i] = lum(part * (straight + thrown)); gWhyOf[2u + 2u * i] = lum(part * thrown);
        gWhyOf[6u + i] = facts.Load(60) != 0u && dot(way[i], s) > 0.0 && sunny(q + way[i] * CELL_OUT, s) ? 1.0 : 0.0;
    }
}
void whyTold(float3 found, float3 around)
{
    uint at = OFF_WHY + (placeOfPicture(world.Load(OFF_PLACE + gCellOf * 16u + 8u)) ? 64u : 0u), i;
    float v[11] = { gWhyOf[0], gWhyOf[1], gWhyOf[2], gWhyOf[3], gWhyOf[4], lum(found), lum(gThrown), gWhyOf[5], lum(around), gWhyOf[6], gWhyOf[7] };
    [unroll] for (i = 0u; i < 9u; i++) { v[i] *= gCam.exposure; if (!isfinite(v[i])) return; }
    world.InterlockedAdd(at, 1u);
    [unroll] for (i = 0u; i < 11u; i++) world.InterlockedAdd(at + 4u + i * 4u, uint(clamp(v[i] * (i < 9u ? 256.0 : 1.0), 0.0, 12800.0) + 0.5));
    world.InterlockedAdd(at + 48u, uint(saturate(gCellWas) * 256.0 + 0.5)); world.InterlockedAdd(at + 52u, uint(saturate(dot(gCellRound, gCellN)) * 256.0 + 0.5));
}
void saidTold(uint number, float3 said, float3 saidRest, float3 found, float3 foundRest)
{
    if (!toldOf()) return;
    uint at = OFF_SAID + (number % SAID_N) * 32u, had;
    float4 all_ = float4(lum(said), lum(saidRest), lum(found), lum(foundRest)) * gCam.exposure * 256.0;
    if (!all(isfinite(all_))) return;
    world.InterlockedCompareExchange(at, 0u, number + 1u, had);
    if (had && had != number + 1u) return;
    uint4 v = uint4(clamp(all_, 0.0, 12800.0) + 0.5);
    world.InterlockedAdd(at + 4u, 1u); world.InterlockedAdd(at + 8u, v.x); world.InterlockedAdd(at + 12u, v.y); world.InterlockedAdd(at + 16u, v.z); world.InterlockedAdd(at + 20u, v.w);
    [branch] if (all_.z < 0.25 * all_.x) saidWorst(number, (all_.x - all_.z) / 256.0);
}
// The light that comes to "o" from "d", all of it. "wide": how much the way spreads in a metre ("Start"). "behind": it goes into what is thin. "away": how far
// it is to the first thing, 10000 to the sky.
float3 truly(float3 o, float3 d, float start, float wide, bool behind, float3 face, out float away)
{
    float3 light = 0.0, through = 1.0, before = 0.0, straight_ = 0.0, saidRest = 0.0;
    uint number = 0u;
    bool sharp = wide < 0.1, told = false, asked = gFromPlace; // whether the place a way comes from has asked the panes for the sun
    away = 10000.0;
    gSaid = 0.0; gThere = 0.0; gStraight = 0.0; gThrown = 0.0; gWhy_ = false;
    [loop] for (uint b = 0u; b < bounces; b++)
    {
        gRays++;
        gSees = b == 0u && sharp ? MIRROR_SEES : LIGHT_SEES;
        uint lift;
        bool mirrors = b == 0u && !(gFromPlace || behind);
        gSea = mirrors; // (as "shoot" has it)
        Hit h = fromFloor(o, d, float3(face.xy, 0.0), start, reach, b == 0u && !behind ? SOLE : 0.0, lift);
        gSees = LIGHT_SEES; gSea = false;
        // (As "shoot" has it: behind a surface that is no sheet it is dark, and so is what is under the ground.)
        if (b == 0u && behind && ((!h.kind && d.z < 0.0) || buried(o, d, start, h.kind ? min(h.t, 0.5) : 0.5, h.kind && h.t < 0.5))) { away = 5000.0; return 0.0; }
        through *= panes();
        if (mirrors && (h.kind ? ofWater(h.record) : d.z < 0.0))
        {
            Look k;
            away = h.kind ? h.t : SEA_FAR;
            float3 light = sea(h.kind ? h.position : o + d * reach, d, h.t, h.kind != 0u, k);
            return through * (light + lookOn(k));
        }
        // (As "shoot" has it. The haze on the first stretch is for who asks.)
        if (!h.kind)
        {
            light += through * (b == 0u ? (sharp || !(gFromPlace || behind) ? skyFine(d) : skyLight(d)) : aired(o, d, 10000.0, skyLight(d), 0.0));
            if (b == 0u) gStraight = light;
            break;
        }
        if (b > 0u)
        {
            float3 left, own;
            airOn(o, d, h.t, false, 0.0, left, own);
            light += through * own; through *= left;
        }
        float3 g = h.normal;
        gRoundWas = 1.0;
        if (b == 0u) away = h.t;
        if (b == 0u && sharp)
        {
            h.normal = rounded(h, d);
            float3 seen;
            if (shownThen(h.position, h.normal, false, seen)) return seen * through;
        }
        wanted(h, b == 0u && sharp, true);
        // (Pictures nearly as fine as they are: it is the many ways that even them out. For a sharp mirror as wide as its pixel.)
        uint what;
        gAsks = true;
        float3 a = albedo(h, b == 0u && sharp ? 0.0015 + wide * h.t : 0.004 + 0.01 * h.t, what), v = -d;
        bool leaf = gCut && a.g > 1.2 * a.b && a.g > 0.75 * a.r;
        gAsks = false;
        // (What lets light through: a leaf, or a curtain. If that lies on a wall nothing comes through.)
        Sheet sheet = noSheet();
        if (leaf) sheet = sheetAs(leafThin()); else if (!gVarnish) sheet = sheetOf(h.record);
        float deep = CELL_OUT;
        [branch] if (!leaf && any(sheet.through > 0.01))
        {
            deep = behindThin(h.position, g, CELL_OUT, false);
            if (buried(h.position, -g, deep, 0.5, false)) sheet = noSheet();
        }
        float front = sheet.front;
        float3 passes = AROUND_THROUGH * sheet.through;
        float p_pass = lum(passes);
        bool made = gFinished && !gVarnish && !leaf;
        light += through * glow(h, d);
        float3 even = 0.0;
        Made m = { a, float3(0.0, 0.0, 0.0), 1.0, float3(1.0, 1.0, 1.0), gVarnish || made };
        if (m.shines)
        {
            float metal = saturate(gFinish.x), rough = saturate(gFinish.y);
            if (!(b == 0u && sharp)) h.normal = rounded(h, d);
            m.dull = a * (1.0 - metal);
            if (made)
            {
                // (Seen from the side as much goes into the mirror as "meet" takes off.)
                m.f0 = glossOf(a, metal); m.alpha = max(rough * rough, 0.004);
                even = glossWhole(m.f0, sqrt(m.alpha), max(dot(h.normal, v), 0.02), m.more);
                m.dull *= 1.0 - max(even.x, max(even.y, even.z));
            }
            else { m.f0 = lerp(0.04, a, metal); m.alpha = max(rough * rough, 0.02); }
        }
        [branch] if (b == 0u && gFromPlace)
        {
            uint level;
            float size = cellSize(length(h.position), level);
            float3 t, k;
            frame(g, t, k);
            float2 u = float2(rnd(), rnd()) - 0.5;
            gCellOf = cellSeen(h.position + gCam.position + (t * u.x + k * u.y) * size, g, size, level);
            gCellAt = h.position; gCellN = g; gCellRound = h.normal; gCellWas = gRoundWas;
            Lit l = cellLight(gCellOf);
            told = l.known; before = light;
            gWhy_ = told && !leaf && !any(sheet.through > 0.01) && toldOf();
            [branch] if (gWhy_) whyOf(h.position, g, through * INV_PI * m.dull, l, size);
            number = recordWord(h.record, 0) >> 22;
            if (told)
            {
                saidRest = through * INV_PI * (m.dull * (leaf ? 1.0 + passes : 1.0.xxx) + (made ? even : m.shines ? m.f0 : 0.0)) * l.rest;
                gSaid = saidRest + through * INV_PI * m.dull * max(l.all - l.rest, 0.0) * front;
            }
            [branch] if (told && !leaf && any(sheet.through > 0.01))
            {
                gOtherSide = true;
                Lit o_ = cellLight(cellSeen(h.position + gCam.position, -g, size, level));
                gOtherSide = false;
                if (o_.known) gSaid += through * INV_PI * m.dull * (max(o_.all - o_.rest, 0.0) * sheet.through + o_.rest * passes);
            }
        }
        Made s_ = m;
        s_.dull *= front;
        if (asked && made && mirrorLike(h) && saturate(gFinish.y) < MIRROR_ROUGH) s_.shines = false;
        float3 n = h.normal, p = h.position, from = p + g * clearOf(p, g);
        // The sun, by any place of its disc; on the other side of a leaf through it.
        uint4 sun = facts.Load4(48);
        if (sun.w)
        {
            float3 l = inSun(asfloat(sun.xyz)), e = asfloat(facts.Load3(64)) * cloudAt(p + gCam.position - asfloat(facts.Load3(80)));
            float nl = dot(n, l);
            if (nl > 0.0) { if (dot(g, l) > 0.0 && sunny(from, l)) light += through * e * panes() * (sends(s_, n, v, l) * nl); }
            else if (any(sheet.through > 0.01) && sunny(p - g * deep, l))
                light += through * e * panes() * (leaf ? a * float3(0.9, 1.0, 0.5) : m.dull) * (-nl * INV_PI * sheet.through * straightOn(sheet.ahead, dot(l, v)));
        }
        Made f_ = m;
        f_.dull *= front;
        float3 thrown = through * f_.dull * INV_PI * thrownOn(p, from, n, g, world.Load(OFF_SUNS), SUNS);
        if (b == 0u) gThrown = thrown;
        light += through * lampThere(f_, p, from, n, g, v) + thrown;
        [branch] if (!leaf && any(sheet.through > 0.01))
        {
            Made o_ = { m.dull * sheet.through, float3(0.0, 0.0, 0.0), 1.0, float3(1.0, 1.0, 1.0), false };
            light += through * lampThere(o_, p, p - g * deep, -n, -g, v, true);
        }
        if (b == 0u) straight_ = light - before;
        // On from there: evenly, or off the varnish, each as often as it will count for much, and for as much more.
        float nv = max(dot(n, v), 1e-3), gloss = 0.0;
        if (m.shines)
        {
            float f = lum(fresnel(m.f0, nv) * m.more), dull = lum(m.dull);
            gloss = dull > 1e-4 ? clamp(f / (f + dull), 0.1, 0.9) : 1.0;
        }
        asked = !(gloss > 0.0 && rnd() < gloss);
        if (!asked)
        {
            float3 t, k;
            frame(n, t, k);
            float3 f = facet(normalize(float3(dot(v, t), dot(v, k), nv)), m.alpha.xx, rnd2()), face = t * f.x + k * f.y + n * f.z;
            d = reflect(-v, face);
            float nl = dot(d, n), low = dot(d, g);
            if (!(nl > 0.0)) break;
            through *= fresnel(m.f0, dot(v, face)) * m.more * (smithLeft(nl, slope(m.alpha, nl), nv, slope(m.alpha, nv)) / gloss);
            if (low < 0.01) d = normalize(d + g * (0.01 - low)); // (never into the thing itself, as in "aim")
        }
        else
        {
            // (What comes from around behind a leaf or a curtain goes through it.)
            bool over = p_pass > 1e-4 && rnd() * (1.0 + p_pass) < p_pass;
            float side = over ? -1.0 : 1.0;
            d = cosineSample(n * side, rnd2());
            if (!(dot(d, n) * side > 0.0) || !(dot(d, g) * side > 0.0)) break;
            through *= m.dull * ((1.0 + p_pass) / (1.0 - gloss)) * (over ? passes / max(p_pass, 1e-4) : 1.0.xxx);
            if (over) { from = p - g * deep; asked = false; }
        }
        // (No bound, no guess at what is left: what goes on stands for what does not.)
        float most = max(through.x, max(through.y, through.z));
        if (b >= 2u)
        {
            float goes = clamp(most, 0.05, 1.0);
            if (rnd() >= goes) break;
            through /= goes;
        }
        if (!(most > 0.0)) break;
        o = from; start = 0.0;
    }
    if (told) { gThere = light - before; saidTold(number, gSaid - saidRest, saidRest, straight_, gThere - straight_); }
    if (gWhy_) whyTold(straight_, gThere - straight_);
    return light;
}

// --------------------------------------------------------------------- lamps
// The lamps on the pixel itself, before it or behind what is thin: two of all that count there, by what "chooseLamps" chooses by, but of all of them, not of
// those of a tile, and without what the last frames know of them. "left": those whose own bulb the tile shows; the title lights it with these ("fitAt").
#define LAMPS_EACH 2u
bool leftOnes(uint2 left, uint i) { uint2 x = left ^ (i * 0x01010101u); return i < 255u && any(((x - 0x01010101u) & ~x & 0x80808080u) != 0u); }
void lampsOn(Place o, uint index, uint lane, bool behind, uint2 left, inout float3 light, inout float3 gleam, inout float3 over)
{
    Pixel s = o.s;
    if (behind) s.n = -s.n;
    Mirrors v = mirrorsOf(o, s, behind);
    float3 out_ = behind ? -s.g : s.g;
    uint layers = behind ? 0u : layersOf(lane, o);
    Given given = (Given)0;
    float total = 0.0, u[LAMPS_EACH], chosen[LAMPS_EACH];
    uint pick[LAMPS_EACH], t;
    gClose = 1e-4;
    [unroll] for (t = 0u; t < LAMPS_EACH; t++) { pick[t] = ~0u; chosen[t] = 0.0; u[t] = min((float(t) + rnd()) / float(LAMPS_EACH), 0.99999994); }
    [loop] for (uint i = 0u; i < min(gCount, 256u); i++)
    {
        if (lampR(i).y < 0.0 || leftOnes(left, i)) continue;
        float w = weigh(lampOf(i), s, v);
        if (!(w > 0.0)) continue;
        total += w;
        float q = w / total;
        [unroll] for (t = 0u; t < LAMPS_EACH; t++)
        {
            if (u[t] < q) { pick[t] = i; chosen[t] = w; u[t] = u[t] / q; }
            else u[t] = (u[t] - q) / max(1.0 - q, 1e-6);
            u[t] = min(u[t], 0.99999994);
        }
    }
    if (!(total > 0.0)) return;
    // (The rays are "look"'s.)
    float under = 0.02 + 0.0014 * s.z, deep = behind ? behindThin(s.p, s.g, under, o.plant) : 0.0;
    [loop] for (t = 0u; t < LAMPS_EACH; t++)
    {
        float held;
        float3 to = onThisLamp(pick[t], s.p, rnd2(), held), from = behind ? startBehind(s.p, s.g, under, deep, to) : s.from, way = to - s.p, past = 1.0;
        to -= from;
        float span = max(length(to), 1e-4);
        to /= span;
        float far = max(span - max(gapOf(pick[t], to), held), 0.01), dice = rnd();
        bool shade = behind && inShade(way, dice), free_ = !behind && builtIn(pick[t], s.p, dice);
        if (!free_ && (!(dot(shade ? way : to, out_) > 0.0) || (!shade && ((!s.person && !behind && intoSeen(s.p, to, out_, far)) || !seesLamp(from, to, out_, far, s.person ? 0.004 : 0.0, !s.person))))) continue;
        if (!free_ && s.person && !behind && s.z < HAIR_FAR) { float long_ = max(length(way), 1e-4); past = pastThem(index, s.p, way / long_, 0.5 * long_, s.hair, s.dye); }
        if (any(past > 0.0)) lampGives(lampWhole(pick[t]), total / (chosen[t] * float(LAMPS_EACH)) * panes() * past, s, lane, layers, 4u, behind ? o.ahead : -1.0, given);
    }
    light += behind ? given.back : given.light; gleam += given.gleam; over += given.over;
}
// Direct sun on the pixel itself when OWN_SUN is active (reuses sunSpecLayer from stages.hlsl so truth matches sunGives without bloating WARP step count).
void sunOn(Place o, inout float3 light, inout float3 gleam, inout float3 over, inout float3 back)
{
    float3 eDirect = directSunRgb();
    if (!any(eDirect > 0.0) || !all(isfinite(eDirect))) return;
    Pixel s = o.s;
    float3 sunDir = asfloat(facts.Load3(48));
    float through = cloudAt(s.p + gCam.position - asfloat(facts.Load3(80)));
    float discR = sunDisc(through);
    float r2 = discR * discR;
    float oneMinusCos = r2 / (1.0 + r2 + sqrt(1.0 + r2));
    float3 vis = 0.0;
    if (dot(s.g, sunDir) > 0.0 || s.hair)
    {
        if (!(!s.person && intoSeen(s.p, sunDir, s.g, 0.5)) && sunny(s.from, inSun(sunDir, through)))
            vis = through * panes();
    }
    else if (o.thin > 0.0)
    {
        float3 fromBack = s.p - s.g * (0.02 + 0.0014 * s.z);
        if (sunny(fromBack, inSun(sunDir, through))) vis = through * panes();
    }
    float3 e = eDirect * vis;
    if (!any(e > 0.0) || !all(isfinite(e))) return;
    float nl = dot(s.n, sunDir);
    if (nl > 0.0)
    {
        float3 hv = sunDir + s.back;
        float vh = saturate(dot(dot(hv, hv) > 1e-8 ? normalize(hv) : s.n, s.back));
        light += e * (nl * INV_PI * spread(s, nl, vh));
    }
    if (o.thin > 0.0 && nl < 0.0)
    {
        float nlB = saturate(-nl);
        float3 hbv = sunDir + s.back;
        float vhb = saturate(dot(dot(hbv, hbv) > 1e-8 ? normalize(hbv) : -s.n, s.back));
        float3 backE = e * (nlB * INV_PI * spread(s, nlB, vhb));
        if (o.ahead > 0.0) backE *= straightOn(o.ahead, dot(sunDir, s.back));
        back += backE;
    }
    [branch] if (s.hair && nl > 0.0)
    {
        float band;
        float3 allH = e * min(nl * 50.0, 1.0);
        float3 ownH = hairFront(strand(sunDir, s.back, s.runs), s.sure, s.rough, s.dye, saturate(discR), band);
        light += allH * ownH / s.dye;
        gleam += allH * band;
    }
    if (dot(s.g, sunDir) > -discR)
    {
        if ((o.apart || !s.hair) && !(o.velvet && !o.coat))
        {
            Pixel prim = s;
            if (o.apart) prim = o.m;
            gleam += sunSpecLayer(prim, sunDir, oneMinusCos, e);
        }
        if (o.coat && !o.velvet)
            over += sunSpecLayer(o.c, sunDir, oneMinusCos, e);
    }
}

// ------------------------------------------------------------------- pixels
// What the title's shading takes, as "together" leaves it: people's light all in one place, for nothing smooths it here.
static uint gPart = 0u; // where the sums of this part of the picture are, for the log (OFF_PARTS)
void show(uint index, Sum m)
{
    // (Ours with the sparks that go back into the finished picture. The reference has its own.)
    uint2 sparks = world.Load2(sparksAt(index));
    float3 mirrored = unpackHalf4(world.Load2(OFF_GLOW + index * 8u)).rgb + unpack9(sparks.y) * (unpack9(sparks.x) - 1.0);
    world.Store2(sparksAt(index), 0u);
    float4 both = float4(lum(unpackHalf4(world.Load2(OFF_LIGHT + index * 8u)).rgb), lum(m.light) * gCam.exposure, lum(mirrored), lum(m.gleam) * gCam.exposure);
    uint4 told = uint4(WaveActiveSum(min(max(both, 0.0), 50.0)) * 32.0 + 0.5), more = uint4(WaveActiveSum(min(max(m.told, 0.0) * gCam.exposure, 50.0)) * 32.0 + 0.5);
    uint many = WaveActiveCountBits(true), part = gPart;
    if (WaveIsFirstLane())
    {
        world.InterlockedAdd(part, many);
        world.InterlockedAdd(part + 4u, told.x); world.InterlockedAdd(part + 8u, told.y);
        world.InterlockedAdd(part + 12u, told.z); world.InterlockedAdd(part + 16u, told.w);
        world.InterlockedAdd(part + 60u, more.x); world.InterlockedAdd(part + 64u, more.y); world.InterlockedAdd(part + 68u, more.z); world.InterlockedAdd(part + 72u, more.w);
    }
    uint far = world.Load(OFF_GLOW + index * 8u + 4u) & 0xffff0000u; // (how far away what is mirrored is stays the normal way's: the denoiser goes by it)
    world.Store2(OFF_LIGHT + index * 8u, packHalf4(m.light * gCam.exposure, 0.0));
    world.Store2(OFF_GLOW + index * 8u, packHalf4(m.gleam * gCam.exposure, 0.0) | uint2(0u, far));
    world.Store(OFF_THRU + index * 4u, (m.layers & 7u) ? pack9(m.under * gCam.exposure) : 0xffffffffu);
}
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void truth(uint3 id : SV_DispatchThreadID, uint lane : SV_GroupIndex, uint3 group : SV_GroupID)
{
    header();
    if (any(id.xy >= gFull) || gFull.x * gFull.y > PIXELS) return;
    loadLamps();
    axes();
    uint2 part = min((group.xy * 8u + 4u) * uint2(8u, 6u) / gFull, uint2(7u, 5u));
    gPart = OFF_PARTS + (part.y * 8u + part.x) * PART_SIZE;
    uint index = id.y * gFull.x + id.x, since = sinceWhen(), ways = clamp(samples & 255u, 1u, 4u), mine = OFF_TRUTH + (gTick & 1u) * 32u, k;
    if (all(id.xy == 0u))
    {
        keepSince(since);
        // (The other half is done with: the next frame begins with nothing there.)
        world.Store3(OFF_TRUTH + 32u - (gTick & 1u) * 32u, 0u);
        world.Store3(mine + 12u, uint3(gTick - since + 1u, gTick, ways));
    }
    uint4 g = world.Load4(OFF_FG + index * 16u);
    float z = asfloat(g.x);
    if (!(z > 0.0 && z < FAR_FADE)) return;
    Place o = place(id.xy, index, g, z);
    Pixel s = o.s, c = o.c, b = o.m;
    float3 way = viewRay(id.xy);
    Sum m;
    bool had = sumOf(index, since, m);
    if (had && !fits(m, o, way))
    {
        // Another surface in this frame: a pixel beside may know it. If none does, as among leaves, it is the mean of all that this one shows.
        [loop] for (k = 0u; k < 9u; k++)
        {
            int2 q = int2(id.xy) + int2(k % 3u, k / 3u) - 1;
            if (k == 4u || any(q < 0) || any(q >= int2(gFull))) continue;
            Sum beside;
            // (One frame old at least: this one's are being written.)
            if (sumOf(uint(q.y) * gFull.x + uint(q.x), since, beside) && beside.many > 1u && fits(beside, o, way)) { show(index, beside); return; }
        }
        if (m.layers != o.layers) { show(index, m); return; }
    }
    if (had && m.many >= SUM_MOST) { show(index, m); return; }
    if (!had) { m = (Sum)0; m.z = z; m.n = s.n; m.layers = o.layers; }
    gInner = innerBy(hintNear(s.p, unpackNormal(g.y), length(s.p), hash32(index ^ gTick * 0x9e3779b9u))); // (for the log: what the light cache says to this place)
    float3 around = 0.0, mirrored = 0.0, over = 0.0, beyond_ = 0.0;
    float4 parts = 0.0;
    float outdoors = m.many ? smoothstep(0.15, 0.4, float(m.sky) / float(m.many)) : 0.0; // (what "openThere" says, by this pixel's own ways)
    float3 covered = cover(id.xy, s.p + gCam.position, z);
    Outer outer;
    unpackOuter(world.Load(OFF_SUN + index * 4u), outer);
    bool closely = isClose(outer, world.Load(stuffAt(index)));
    bool sky = false;
    [loop] for (uint turn = 0u; turn < ways * 4u; turn++)
    {
        // As in "aim": 0 all around, 1 the way it mirrors, 2 what comes through from behind, 3 off what is on top. (One call for all of them: the program would be
        // three times as long.)
        uint kind = turn & 3u, at;
        if ((kind == 2u && !(o.thin > 0.0)) || (kind == 3u && (!o.coat || o.velvet))) continue;
        float2 u = inTurn(index, kind, gTick * ways + (turn >> 2));
        dice(index, turn);
        float3 d, from = s.from, came;
        float begin = s.person ? 0.03 : 0.0, wide = 0.12, away = 0.2, weight = 1.0;
        bool goes, grown = false;
        uint beside_ = 0u;
        float near_ = 0.0;
        bool close = false;
        if (kind == 0u)
        {
            // (On people as "startOfRay" and "closeHere" have it.)
            if (closely) { from = closeStart(outer, s.p, s.g, s.back, z); begin = CLOSE_FROM; }
            d = cosineSample(s.n, u);
            goes = dot(d, s.n) > 0.0 && dot(d, s.g) > 0.0;
            weight = spread(s, dot(d, s.n), saturate(dot(normalize(d + s.back), s.back)));
            grown = goes && !s.person && z < 150.0 && among(s, s.from, d, rnd(), at);
        }
        else if (kind == 1u)
        {
            d = trueWay(b, u); wide = MIRROR_PIXEL + 0.5 * mirrorSpread(b.rough);
            goes = dot(d, b.n) > 0.0;
            float low = dot(d, s.g);
            if (low < 0.01) { d = normalize(d + s.g * (0.01 - low)); goes = goes && (o.apart || dot(d, b.n) > 0.0); }
            weight = shadowing(b, d);
            if (outer.person && b.rough >= 0.15) begin = lerp(0.03, 0.005, smoothstep(0.15, 0.35, b.rough));
        }
        else if (kind == 2u)
        {
            d = cosineSample(-s.n, u); from = s.p - s.g * (0.02 + 0.0014 * z); begin = 0.01;
            goes = dot(d, s.g) < 0.0;
        }
        else
        {
            d = trueWay(c, u); wide = MIRROR_PIXEL + 0.5 * mirrorSpread(c.rough);
            goes = dot(d, c.n) > 0.0;
            weight = shadowing(c, d);
            float low = dot(d, s.g);
            if (low < 0.01) d = normalize(d + s.g * (0.01 - low));
        }
        if (!goes) continue;
        gFromPlace = kind == 0u;
        if ((kind == 0u || (kind == 1u && b.rough >= 0.20)) && closely) close = SHOWN && intoThem(s.p, d, rnd(), CLOSE, false, beside_, near_);
        if (close && block(1u, LIGHT_SEES, from, d, begin, max(near_, begin + 0.0005)) < 0.0 && fromThem(beside_, came)) { away = near_; gStraight = came; gSaid = gThere = 0.0; }
        else if (grown)
        {
            // Grass is in no ray's scene. What it sends on is what falls on it: by these sums, not by the normal way's light, as soon as they know.
            Sum grass;
            came = sumOf(at, since, grass) && grass.many > 1u ? plantLight(at, grass.light) : plantLight(at);
        }
        else came = truly(from, d, begin, wide, kind == 2u, s.g, away);
        if (!(kind & 1u)) came = (grown ? came : aired(from, d, away, came, outdoors)) * covered;
        if (kind == 0u && turn == 0u) around += thrownOn(s.p, s.from, s.n, s.g, world.Load(OFF_SUNS), SUNS) * (INV_PI * float(ways));
        if (kind == 0u) { around += came * weight; parts += float4(lum(gStraight), 0.0, lum(gSaid), lum(gThere)) * (grown ? 0.0 : weight); if (turn == 0u) sky = away > 5000.0; }
        else if (kind == 2u) beyond_ += came * (o.plant && z < 150.0 ? saturate(away / 0.6) : 1.0); // (the ground under low plants, as in "settle")
        else
        {
            came = hazed(d, away, came, outdoors) * weight;
            if (kind == 1u) mirrored += came; else over += came;
        }
    }
    float each = 1.0 / float(ways);
    around *= each; mirrored *= each; over *= each; beyond_ *= each; parts *= each;
    float3 lit = 0.0, spots = 0.0, coatSpots = 0.0, back = 0.0;
    uint2 left = world.Load2(fitAt(group.xy, gFull.x));
    dice(index, 64u);
    [loop] for (k = 0u; k < (o.thin > 0.0 ? 2u : 1u); k++)
    {
        float3 lights = 0.0, shines = 0.0;
        lampsOn(o, index, lane, k == 1u, left, lights, shines, coatSpots);
        if (k == 0u) { lit = lights; spots = shines; } else back = lights;
    }
    [branch] if (OWN_SUN && facts.Load(60) != 0u) sunOn(o, lit, spots, coatSpots, back);
    if (s.hair && !o.apart) mirrored *= hairWhite(s.dye);
    // All of it as "together" has it, but for what only that needs: bounds, and the title's own measure of narrow places.
    float3 light = around + lit * o.front + (o.thin > 0.0 ? (beyond_ * AROUND_THROUGH + back) * o.through : 0.0), gleam = (mirrored + spots) / whole(b.rough, b.nv), under = 0.0;
    if (o.swapped) under = (over + coatSpots) / whole(c.rough, c.nv); // (water on vehicles: the title's second mirror)
    else if (o.coat)
    {
        under = gleam;
        gleam = o.velvet ? around + lit + coatSpots : (over + coatSpots) / whole(c.rough, c.nv);
    }
    else if (o.velvet) gleam = around + lit;
    if (all(isfinite(light + gleam + under)))
    {
        // A running mean: what each frame adds is a small part of it, so nothing is lost in long sums, as it would be with these numbers of 24 bits.
        m.many++;
        float part = 1.0 / float(m.many), off = lum(light) - lum(m.light);
        m.light += (light - m.light) * part;
        m.gleam += (gleam - m.gleam) * part;
        m.under += (under - m.under) * part;
        parts.y = lum(lit * o.front);
        if (all(isfinite(parts))) m.told += (parts - m.told) * part;
        m.stray += off * (lum(light) - lum(m.light));
        if (sky) m.sky++;
        keep(index, since, m);
    }
    show(index, m);
    // How far the mean may still be off, for the log (by chance alone; the even sequence makes it less than this says).
    float n = float(m.many), error = m.many > 1u ? sqrt(max(m.stray, 0.0) / (n * (n - 1.0))) / max(lum(m.light), 0.01 * gLevel / max(gCam.exposure, 1e-20)) : 1.0;
    uint unused;
    uint3 told = uint3(uint(WaveActiveSum(min(error, 1.0)) * 256.0 + 0.5), WaveActiveCountBits(true), WaveActiveSum(gRays));
    if (WaveIsFirstLane()) { world.InterlockedAdd(mine, told.x, unused); world.InterlockedAdd(mine + 4u, told.y, unused); world.InterlockedAdd(mine + 8u, told.z, unused); }
}
