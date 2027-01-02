// From VIPT by noasden (https://github.com/noasden/VIPT), GPL-3.0-or-later, changed for NEAT.
// "paths" in small programs that follow each other. A graphics card keeps the
// more rays going at once the less each has to remember: one long program that
// aims, traces, colours and goes on took three times as long for the same rays.
//  - starts: how far before each pixel's surface its rays start;
//  - aim: which ways every pixel looks, all of them in one row (OFF_RAYS);
//  - shoot: what each of them meets, nothing else;
//  - shade: its colour and glow, the light the cache has there; of the materials
//    that take long ("heavy") in a second program of its own, "shadeHeavy";
//  - leafSun: the sun behind the leaves that were met;
//  - goOn: the few ways that end on nothing known, the old way ("lead"): it runs twice, for those that "shade" left to it beside
//    "shadeHeavy", then for those that one left;
//  - settle: what was found, with what was known, for each pixel.
// "tally" says in between how much there is to do. What was met, and the lists of
// what is left to do, lie where nothing is read any more until "settle" and "mix"
// write it: this frame's half of the ways kept, and the light of the last one.
#include "path.hlsl"
#include "hints.hlsli"
#define TILE_SPOTS
#include "signs.hlsli"

#define KNOWN 0x10000000u
#define OF_CELL 0x20000000u                    // not of a pixel: of a cell of the light cache, by its place in OFF_TODO
#define CELL_RAYS 4u                           // for each cell of the light cache that gets light
// What ray i of the row met: how far (0: nothing), which way it faces, the record and
// the triangle with the stretch above them; where on the triangle and of which instance
// lies at "foundAt" meanwhile. Once it is coloured, in place of the record and the
// triangle: what a leaf there gets if the sun is behind it, and what is left of the way.
uint hitAt(uint i) { return i < PIXELS ? pathAt(i, gTick & 1u) : OFF_LIGHT + (i - PIXELS) * 16u; }
// The lists of "shade": which rays lie on a leaf before the sun, PIXELS at most; which go on
// (GOES), and from the end of the same room those that are left to "shadeHeavy". Where nothing is
// known yet nearly all go on: what has no room beside the heavy ones lies behind the leaves,
// from the end on. (Should they meet there, one of two rays does without, for that frame.)
#define GOES 0x80000000u
#define APART 0x20000000u   // of one of these: "gSunApart"
#define LEAFY 0x10000000u   // of one of these: it is at a leaf ("gLeaf"); with non-zero FRONT_AT bits: moving vehicle ("gVehicle")
#define FRONT_AT 24u        // from this bit on, 4 of them: how much less comes back from the front of what lets light through ("gSheet")
#define FRONT_STEPS 25.0
#define GLOSSED 0x40000000u // of one that goes on: it is at something that shines, and "hitAt" has how in place of the sun behind a leaf ("packGloss")
uint heavies() { return min(world.Load(OFF_RAYS + 32u), RAYS); }
uint goings() { return min(world.Load(OFF_RAYS + 20u), RAYS - heavies() + PIXELS); }
// How many of these had their turn once "goOn" is through this time, and how many had it before: "shadeHeavy" may add to the list meanwhile.
#define HEAVY_ALONE 0x10000u // (of "samples": passes.rs)
uint2 theseGo() { return world.Load2(OFF_RAYS + 36u); }
uint leafAt(uint k) { return endAt(k, gTick & 1u); }
uint heavyAt(uint k) { return heldAt(0u, gTick & 1u) + (RAYS - 1u - k) * 4u; }
uint goingAt(uint k)
{
    uint room = RAYS - heavies();
    return k < room ? heldAt(0u, gTick & 1u) + k * 4u : leafAt(PIXELS - 1u - min(k - room, PIXELS - 1u));
}
#define CELL_SHARE 0.5
#define PACK 256u                              // how many rays "shade" puts in order
uint rowOf(uint3 group, uint lane) { return (group.y * 256u + group.x) * 64u + lane; }
uint3 groupsFor(uint n) { uint g = (n + 63u) / 64u; return uint3(min(g, 256u), (g + 255u) / 256u, 1u); }
uint3 packsFor(uint n) { uint g = (n + PACK - 1u) / PACK; return uint3(min(g, 256u), (g + 255u) / 256u, 1u); }
// The cells' rays are the first in the row, then come the picture's.
uint cellRays() { return CELL_RAYS * min(world.Load(OFF_CACHE), TODO_MAX); }
uint inRow() { return min(cellRays() + world.Load(OFF_RAYS), RAYS); }
void seedFor(uint2 ray, uint stage, uint tick)
{
    uint own = ray.x & ~KNOWN;
    if (own & OF_CELL) own = (own & 0x3f800000u) | world.Load(OFF_TODO + (own & 0x7fffffu) * 4u); // the same from frame to frame
    gSeed = hash32(own * 0x9e3779b1u + stage) ^ hash32(tick >> 10u);
    gDiceTick = tick;
    gDimension = 0u;
}
void seedFor(uint2 ray, uint stage) { seedFor(ray, stage, gTick); }
void seedWay(uint index, uint sample, uint tick)
{
    gSeed = hash32(index + sample * 0x51ed270bu) ^ hash32(tick >> 10u);
    gDiceTick = tick;
    gDimension = 0u;
}
struct Start { uint kind; float3 from, way, face; float begin, spread; }; // ("face": which way its place faces)
#define CELL_OUT 0.012 // how far before its place a cell's rays start
// Where a ray starts, from its pixel: as "place" has it.
// "origin": whether where it starts is asked for.
Start startOfRay(uint2 ray, bool origin = true)
{
    Start o = (Start)0;
    uint index = ray.x & 0x7fffffu;
    if (!origin && ((ray.x & OF_CELL) || !(ray.x & 0x800000u)))
    {
        // (Only what a mirror shows is as wide as its surface says.)
        o.kind = (ray.x & OF_CELL) ? 0u : (ray.x >> 23) & 3u; o.way = unpackNormal(ray.y); o.spread = (ray.x & OF_CELL) ? 0.15 : 0.12;
        return o;
    }
    if (ray.x & OF_CELL)
    {
        uint4 at = world.Load4(OFF_FROM + index * 16u);
        o.kind = 0u; o.way = unpackNormal(ray.y); o.begin = 0.0; o.spread = 0.15;
        o.face = unpackNormal(at.w); o.from = asfloat(at.xyz) - gCam.position + o.face * CELL_OUT;
        return o;
    }
    uint2 id = uint2(index % gFull.x, index / gFull.x);
    uint4 g = world.Load4(OFF_FG + index * 16u);
    float z = asfloat(g.x);
    float own;
    uint outside_ = world.Load(OFF_SUN + index * 4u), stuff = world.Load(stuffAt(index)), other = world.Load(OFF_DYE + index * 4u);
    float3 p = viewRay(id) * z, n = planeAt(index, own);
    Outer outer;
    unpackOuter(outside_, outer);
    o.kind = (ray.x >> 23) & 3u;
    o.way = unpackNormal(ray.y); o.face = n;
    bool close = o.kind == 0u && isClose(outer, stuff);
    o.begin = o.kind == 2u ? 0.01 : close ? CLOSE_FROM : outer.person ? 0.03 : 0.0;
    o.from = o.kind == 2u ? p - n * (0.02 + 0.0014 * z) : close ? closeStart(outer, p, n, -normalize(p), z) : startOf(outer, p, n, -normalize(p), z);
    o.spread = 0.12;
    if (o.kind & 1u)
    {
        bool coat = (g.w >> 31) != 0u && !outer.person;
        uint film = filmBy(g, stuff, other);
        bool velvet = !isHair(stuff, gTick) && ((stuff >> 23) & 7u) == (gTick & 7u) && (stuff & STUFF_VELVET) != 0u && !film;
        bool personTop = outer.person && !isHair(stuff, gTick) && (g.w >> 31) != 0u && !velvet;
        float rough = o.kind == 3u ? topRough(g, film) : (personTop || (film && outer.person)) ? topRough(g, 0u) : film >> 30 == 3u ? filmRough(g, film)
            : coat ? float(g.z & 127u) / 127.0 : own;
        o.spread = MIRROR_PIXEL + 0.5 * mirrorSpread(rough);
        if (o.kind == 1u && outer.person && rough >= 0.15)
            o.begin = lerp(0.03, 0.005, smoothstep(0.15, 0.35, rough));
    }
    return o;
}
#define OF_PICTURE 0x8000u // with what was found: the last picture showed it (the sign of how far it is)
// What glass left of the light on ray i's way ("panes") is known in "shoot" and counts for all that the ray finds later: it lies beside which way
// the thing faces that was met, which has 11 bits each way then. The sign of how far that is says so; where nothing was met the lowest bit.
static float3 gGlaze = 1.0; // of the ray "loadHit" was asked for last
uint packGlaze(float3 left, uint dice) { uint3 q = uint3(saturate(left) * float3(7.0, 15.0, 7.0) + float(dice >> 8) * 0x1p-24); return q.x << 22 | q.y << 25 | q.z << 29; }
float3 unpackGlaze(uint v) { return float3((v >> 22) & 7u, (v >> 25) & 15u, v >> 29) / float3(7.0, 15.0, 7.0); }
uint fewer(uint n) { return ((n & 65535u) * 2047u + 32767u) / 65535u | (((n >> 16) * 2047u + 32767u) / 65535u) << 11; }
uint wider(uint n) { return ((n & 2047u) * 65535u + 1023u) / 2047u | ((((n >> 11) & 2047u) * 65535u + 1023u) / 2047u) << 16; }
// From where a ray asks the light cache: by the hint its place goes by.
uint innerOf(uint2 ray)
{
    uint hinted = world.Load(ray.x & OF_CELL ? OFF_WENT + (ray.x & 0x7fffffu) * 4u : OFF_HINTED + (ray.x & 0x7fffffu) * 4u);
    return hinted ? innerBy(hinted >> 18) : 0u;
}
uint2 packFound(float3 light, float far, float3 face) { return uint2(pack9(light * gCam.exposure), f32tof16(min(far, 65000.0)) | (packEnd(face) << 16)); }

// How many threads the sorted kinds of "shade", "shadeHeavy" and "goOn" start: the last words of the three
// descriptions of rays in the same buffer (`paths/sorted.rs` writes the rest of them).
#define SORTED_SHADE (128u + 88u)
#define SORTED_HEAVY (256u + 88u)
#define SORTED_ON (384u + 88u)
// How many groups each of the next programs needs: "shoot" and "shade".
[RootSignature(RS)]
[numthreads(1, 1, 1)]
void tally()
{
    header();
    uint n = inRow();
    dump.Store3(0, groupsFor(n));
    dump.Store3(48, packsFor(n));
    dump.Store3(SORTED_SHADE, uint3(n, 1u, 1u));
    world.Store2(OFF_RAYS + 16u, 0u);
    world.Store2(OFF_RAYS + 32u, 0u);
    gridMade();
}
// Behind "shade" and once more behind "shadeHeavy", that adds to the lists: "shadeHeavy", "leafSun", and "goOn" for those that are new.
[RootSignature(RS)]
[numthreads(1, 1, 1)]
void tallyMore()
{
    dump.Store3(64, packsFor(heavies()));
    dump.Store3(SORTED_HEAVY, uint3(heavies(), 1u, 1u));
    if (samples & HEAVY_ALONE) return; // ("goOn" has one turn alone, and that is the next)
    dump.Store3(16, groupsFor(min(world.Load(OFF_RAYS + 16u), PIXELS)));
    uint had = theseGo().x, all_ = goings();
    world.Store2(OFF_RAYS + 36u, uint2(all_, had));
    dump.Store3(32, groupsFor(all_ - had));
    dump.Store3(SORTED_ON, uint3(all_ - had, 1u, 1u));
}

// ----------------------------------------------------------- the light cache
// The cells that get new light in this frame (cache.hlsli, "cellsFind"): their
// rays go in one row with those of the picture. What they find is on the cells for
// the next frame: a run of rays of their own before the picture's cost four times
// as much, and what a new cell takes over from the one before it hides the wait.
#define NOWHERE 0x7fc00000u // in place of where one is: nothing gets there
struct Cell { float count; uint cell; // "count": for how many turns these rays stand
    float3 p, n; float size, sure; uint4 was, was1; };
bool cellAsked(uint at, bool aimed, out Cell c)
{
    c = (Cell)0;
    if (at >= min(world.Load(OFF_CACHE), TODO_MAX)) return false;
    c.cell = world.Load(OFF_TODO + at * 4u);
    uint4 where = world.Load4(aimed ? OFF_FROM + at * 16u : OFF_PLACE + c.cell * 16u);
    if (!aimed) world.Store4(OFF_FROM + at * 16u, where);
    else if (where.x == NOWHERE) return false;
    c.was = world.Load4(OFF_LIT + c.cell * 32u); c.was1 = world.Load4(OFF_LIT + c.cell * 32u + 16u);
    c.p = asfloat(where.xyz) - gCam.position; c.n = unpackNormal(where.w);
    uint level;
    c.size = cellSize(length(c.p), level);
    c.sure = f16tof32(c.was.w);
    if (!all(isfinite(asfloat(c.was.xyz))) || !all(isfinite(asfloat(c.was1.xyz)))) c.sure = 0.0;
    // One that was not lit for long has forgotten most of it.
    if (((gTick - (c.was.w >> 16)) & 65535u) > 90u) c.sure = min(c.sure, 2.0);
    // All rays of a time count as one turn: less noise, not later.
    c.count = c.sure < CELL_SURE ? 4.0 : 1.0;
    return all(isfinite(c.p));
}
[RootSignature(RS)]
[numthreads(64, 1, 1)]
void cellsAim(uint3 group : SV_GroupID, uint lane : SV_GroupIndex)
{
    header();
    uint at = (group.y * 64u + group.x) * 64u + lane;
    if (at - lane >= min(world.Load(OFF_CACHE), TODO_MAX)) return;
    if (at >= min(world.Load(OFF_CACHE), TODO_MAX)) return;
    Cell c;
    if (!cellAsked(at, false, c))
    {
        // (Its place in the row stays empty: nothing traces what is known.)
        [unroll] for (uint e = 0; e < CELL_RAYS; e++) world.Store2(rayAt(at * CELL_RAYS + e), uint2(at | OF_CELL | KNOWN, 0u));
        return;
    }
    // Its rays start a little out from it, but not beyond what is right before it: from the underside of
    // what stands on a floor they began below that floor, and floors mirrored a bin that glowed with the sky.
    // (On the other side of something thin they start behind its folds, as "look" has it for lamps. If it lies on a wall nothing comes through.)
    [branch] if (world.Load(OFF_FROM + at * 16u) & 1u)
    {
        float deep = behindThin(c.p, -c.n, CELL_OUT, false);
        if (buried(c.p, c.n, deep, 0.5, false))
        {
            world.Store(OFF_FROM + at * 16u, NOWHERE);
            [unroll] for (uint e = 0; e < CELL_RAYS; e++) world.Store2(rayAt(at * CELL_RAYS + e), uint2(at | OF_CELL | KNOWN, 0u));
            return;
        }
        world.Store3(OFF_FROM + at * 16u, asuint(c.p + gCam.position + c.n * (deep - CELL_OUT)));
    }
    else if (isNear(c.p))
    {
        float gap = block(1u, LIGHT_SEES & 0x7Fu, c.p + c.n * 0.001, c.n, 0.0, 2.0 * CELL_OUT);
        if (gap >= 0.0) world.Store3(OFF_FROM + at * 16u, asuint(asfloat(world.Load3(OFF_FROM + at * 16u)) - c.n * (CELL_OUT - 0.5 * gap)));
    }
    gSeed = hash32(c.cell * 0x9e3779b1u + 0x3c6ef372u) ^ hash32(gTick >> 10u);
    gDimension = 0u;
    uint hint = hintAt(asfloat(world.Load3(OFF_FROM + at * 16u)), c.n, hintSide(c.n, hash32(c.cell) + gTick), length(c.p), false);
    if (hint != NO_HINT && !(hintKnows(world.Load(OFF_HINT + hint * 16u + 8u)) >= HINT_LEAST)) hint = NO_HINT;
    // Which way is taken: as in "aim", the row of eight first, then the one in it.
    float rows[8] = { 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0 }, sum_ = 0.0;
    uint table = OFF_HINT_WAY + hint * HINT_BYTES, hinted = 0u, fines = 0u;
    if (hint != NO_HINT)
    {
        [unroll] for (uint r = 0; r < 8u; r++)
        {
            [loop] for (uint b = r * 8u; b < r * 8u + 8u; b += 2u)
            {
                uint4 v = world.Load4(table + b * 8u);
                rows[r] += asfloat(v.x) * hintFaces(hintWay(b, 0.5), c.n) + asfloat(v.z) * hintFaces(hintWay(b + 1u, 0.5), c.n);
            }
            sum_ += rows[r];
        }
        if (sum_ > 1e-12 && isfinite(sum_)) { hinted = hint << 18 | asuint(sum_) >> 13; sum_ = hintTotal(hinted); }
        fines = finesOf(hint);
    }
    world.Store(OFF_WENT + at * 4u, hinted);
    Spots spots = (Spots)0;
    float3 from = asfloat(world.Load3(OFF_FROM + at * 16u)) - gCam.position + c.n * CELL_OUT;
    if (SIGNS && hinted) spots = spotsFor(false, hint, from, c.n);
    [loop] for (uint i = 0; i < CELL_RAYS; i++)
    {
        float2 u = rnd2();
        // (The third and the fourth of a row of numbers go hand in hand from frame to frame: which sort of way it is
        // said which one of that sort.)
        if (SIGNS) gDimension = max(gDimension, 4u);
        float3 d;
        if (hinted && rnd() < CELL_SHARE)
        {
            float left = rnd() * sum_;
            uint b = 0u, end;
            [unroll] for (uint r = 0; r < 7u; r++) if (b == r * 8u && left >= rows[r]) { left -= rows[r]; b += 8u; }
            float its = 0.0, over_ = left;
            [loop] for (end = b + 8u; b < end; b++)
            {
                its = asfloat(world.Load(table + b * 8u)) * hintFaces(hintWay(b, 0.5), c.n);
                if (left < its || b + 1u == end) break;
                left -= its;
            }
            uint fine = fineOf(fines, b);
            if (fine < FINER)
            {
                // (How far into it that was says which of its parts.)
                float into = min(left / max(its, 1e-20), 0.9999999) * 16.0 * asfloat(world.Load(table + b * 8u));
                uint part = 0u;
                [loop] for (; part < 15u; part++) { float v = asfloat(world.Load(table + 512u + (fine * 16u + part) * 8u)); if (into < v) break; into -= v; }
                u = finePart(part, u);
            }
            d = hintWay(b, u);
        }
        else d = cosineSample(c.n, u);
        if (spots.share > 0.0)
        {
            float pick = rnd();
            u = rnd2();
            if (pick < spots.share) spotTaken(false, hint, spots, from, pick / spots.share, u, d);
        }
        world.Store2(rayAt(at * CELL_RAYS + i), uint2(at | i << 25 | OF_CELL, packNormal(d)));
    }
}
[RootSignature(RS)]
[numthreads(64, 1, 1)]
void cellsSettle(uint3 group : SV_GroupID, uint lane : SV_GroupIndex)
{
    header();
    uint at = (group.y * 64u + group.x) * 64u + lane;
    if (at - lane >= min(world.Load(OFF_CACHE), TODO_MAX)) return;
    loadLamps();
    Cell c;
    if (!cellAsked(at, true, c)) return;
    gSeed = hash32(c.cell * 0x9e3779b1u + 0x1b873593u) ^ hash32(gTick >> 10u);
    gDimension = 0u;
    float3 before = asfloat(c.was.xyz), before1 = asfloat(c.was1.xyz), sun = 0.0, rest = 0.0;
    float sure = c.sure, turns = float(CELL_RAYS);
    // Only what no light is gets cut: beside a lamp close to its wall rays often find a
    // thousand times what is usual, and all places that wall lights went without it.
    float top = 32.0 * CLAMP_MAX * gLevel / max(gCam.exposure, 1e-20);
    uint first = at * CELL_RAYS, hinted = world.Load(OFF_WENT + at * 4u);
    SpotsMet met = (SpotsMet)0;
    if (SIGNS && hinted) met = spotsMet(false, hinted >> 18, c.p + c.n * CELL_OUT, c.n, rayAt(first), CELL_RAYS);
    float spare = spotSpare(met), wider = 1.0 / (1.0 - met.share), bright = 0.0;
    uint brightest = 0u; // (for the log)
    gWorth = 0.5 * INV_PI * gCam.exposure / gLevel;
    uint2 whose = world.Load2(OFF_PLACE + c.cell * 16u);
    gInner = whose.y & 1u; gOtherSide = (whose.x & 1u) != 0u;
    sun = direct<4>(c.p, c.n, CELL_RAYS, min(0.09 * c.size * c.size, 1.0));
    // (The panes the last frame knew: those of this one are put in order later.)
    sun += thrownOn(c.p, c.p + c.n * CELL_OUT, c.n, c.n, facts.Load(OFF_SUNS + 4u), 32u);
    [loop] for (uint i = 0; i < CELL_RAYS; i++)
    {
        uint2 found = world.Load2(foundAt(first + i));
        float3 d = unpackNormal(world.Load(rayAt(first + i) + 4u)), came = aired(c.p + c.n * CELL_OUT, d, f16tof32(found.y & 32767u), unpack9(found.x) / max(gCam.exposure, 1e-20), 0.0);
        float room = 0.0;
        if (hinted)
        {
            float even = max(dot(d, c.n), 0.0) * INV_PI;
            float chance = lerp(even, hintChance(hinted, d, c.n), CELL_SHARE);
            if (met.share > 0.0)
            {
                if (gChance[i] > 0.0) spotTold(hinted >> 18, gWhich[i], came, hash32(gSeed + i));
                room = (1.0 - spotLeft(met, i, chance)) * spare;
                chance = spotMixed(met, i, chance);
            }
            room += 4.0 * hintFrom(hinted >> 18, d);
            came *= even / max(chance, 1e-20);
        }
        if (most(came) > bright) { bright = most(came); brightest = i; }
        rest += bounded(came, (top + 8.0 * INV_PI * lum(before1)) * wider + room) * PI;
    }
    rest /= turns;
    // What bounces is much the same on the cells beside: they share what they
    // know, so that each stands for many rays and still follows at once. Far
    // brighter or darker ones lie behind a wall.
    if (sure > 0.0)
    {
        float3 t, k, all_ = before1; float parts = 1.0;
        uint level; cellSize(length(c.p), level);
        frame(c.n, t, k);
        float3 mid = c.p + gCam.position;
        t *= c.size; k *= c.size;
        Lit4 near = cellsLight(mid - t, mid + t, mid - k, mid + k, c.n, c.size, level);
        [unroll] for (uint j = 0u; j < 4u; j++)
        {
            Lit q = near.of[j];
            if (!q.known) continue;
            float its = lum(q.rest), own = lum(before1), w = saturate(4.0 - max(its, own) / max(min(its, own), 1e-20));
            all_ += q.rest * w; parts += w;
        }
        before1 = all_ / parts;
    }
    if (!all(isfinite(sun + rest))) return;
    float pure = pureOf(sun + rest);
    [branch] if (pureAsked() && purest(48u, pure))
    {
        uint way = world.Load(rayAt(first + brightest) + 4u);
        Hit h = beyond(c.p + c.n * CELL_OUT, unpackNormal(way), 0.003, reach);
        world.Store3(OFF_PURE + 52u, uint3(gTick, f32tof16(sure) | f32tof16(h.kind ? h.t : 0.0) << 16, h.kind ? recordWord(h.record, 0) >> 22 : 1023u));
        world.Store4(OFF_PURE + 64u, asuint(float4(sun, gCam.exposure / gLevel)));
        world.Store4(OFF_PURE + 80u, uint4(asuint(rest), way));
        world.Store4(OFF_PURE + 96u, asuint(float4(c.p + gCam.position, pure)));
    }
    // Lately other than for long, by more than chance: a lamp or a door. Less
    // of what was before counts then. What is found now has no say in it yet:
    // a rare bright find would count for more than it stands for.
    float long_ = lum(before) + lum(before1), value = lum(sun) + lum(rest), quick = f16tof32(c.was1.w) * 16.0, strays = f16tof32(c.was1.w >> 16) * 16.0;
    if (sure < CELL_SURE) { quick = value; strays = value; }
    else
    {
        if (abs(quick - long_) > 1.5 * strays + 0.05 * long_) sure = min(sure, 5.0);
        strays = lerp(strays, abs(value - quick), 1.0 / 8.0);
        quick = lerp(quick, value, 1.0 / 6.0);
    }
    // What comes straight has less noise: it follows sooner.
    turns = c.count;
    float next = min(sure + turns, clamp(0.5 / max(asfloat(facts.Load(992)), 1e-3), 2.0, CELL_OLD)), part = saturate(turns / next);
    world.Store4(OFF_LIT + c.cell * 32u, uint4(asuint(lerp(sure > 0.0 ? before : 0.0, sun, saturate(turns / min(next, 12.0)))), f32tof16(max(next, CELL_SURE)) | gTick << 16));
    world.Store4(OFF_LIT + c.cell * 32u + 16u, uint4(asuint(lerp(sure > 0.0 ? before1 : 0.0, rest, part)), f32tof16(min(quick / 16.0, 60000.0)) | f32tof16(min(strays / 16.0, 60000.0)) << 16));
    tellWrong();
}

// How many ways a pixel looks for each kind of light.
#define HINT_SHARE 0.7
#define HINT_BOUND 4.0
#define BEHIND_BOUND 16.0 // how much more one way through a curtain may bring than those of the pixels around do
// Whether the sun shines, 0 to 1: the moon is a hundred thousand times weaker.
float daylight() { return facts.Load(60) ? smoothstep(100.0, 5000.0, lum(asfloat(facts.Load3(64)))) : 0.0; }
float hintedChance(uint hinted, float3 d, float3 n, float else_) { return hinted ? lerp(else_, hintChance(hinted, d, n), HINT_SHARE) : else_; }
// Fewer if there was no room for all of them in the last frame: a face that
// fills the picture, or more ways than this card's build has room for. What does
// not come out even is shared between the pixels, others in each frame: rounded
// down, a profile that asks for two or four ways had one everywhere. "aim" and
// "settle" ask for the same pixel in the same frame and get the same answer.
// None: with less room than one way for each, some do without in this frame, others in
// the next, and not always those whose turn comes last.
uint waysAsked(Pixel s) { return min((samples & 255u) * (s.person && s.z < 14.0 ? 2u : 1u), 4u); }
// How many rays all the picture gets: what there is room for. The larger build has
// room for more, but no pixel gets more there than the most thorough profile has
// at 1712 x 960, where that room is its bound (2.6): a finer picture needs fewer
// for each, not more.
#ifdef BIG
uint rayShare() { return min(clamp(gFull.x * gFull.y / 8u * 21u, 4194304u, RAYS), RAYS - cellRays()); }
#else
uint rayShare() { return RAYS - cellRays(); }
#endif
uint waysOf(Pixel s, uint2 at)
{
    uint n = waysAsked(s), all_ = world.Load(OFF_RAYS + 28u), room = rayShare();
    if (all_ == 0u) return 1u;
    if (all_ <= room / 32u * 31u) return n;
    float turn = frac(52.9829189 * frac(dot(float2(at), float2(0.06711056, 0.00583715))) + float(gTick & 1023u) * 0.61803399);
    return clamp(uint(float(n) * 0.92 * float(room) / float(all_) + turn), 0u, n);
}
#define NO_ROOM 0xff000000u // in place of where a pixel's rays are and how many
#define ROW_RESTS 0x40000000u // beside how many (4 bits): its light has no new way in this frame, it keeps the one it has
// Of how many frames a place's light has a new way in one: 1, 2 or 4. Where the sun or a lamp gives most of the light, what comes from around is a small part of
// what is seen, and its noise a smaller one: the way it has does for that. The last picture says how much it is, there where the pixel is now: where that was
// something else a way is kept or not kept for a frame, and both are right.
// (How far apart the tile's pixels are in it says how much of its noise would be seen. Fewer new ways make that no stronger but slower, and Ray Reconstruction takes
// away what changes from frame to frame and leaves what crawls: a street at night in the light of its signs, 0.1 of all from around, had 0.3 more of that.)
#define REST_HALF 0.7  // so much of the light from around, and it has a new one every other frame
#define REST_MOST 0.35 // and here every fourth
#define REST_CALM 0.12 // if its pixels are no farther apart than this, against all the light there is; for every fourth half of that
uint turnsOf(uint2 id, uint index, float3 n)
{
    uint2 v = world.Load2(evenAt(id >> 3, gFull.x, (gTick & 1u) ^ 1u));
    if (!(v.y >> 16)) return 1u;
    float around = lum(float3(f16tof32(v.x & 65535u), f16tof32(v.x >> 16), f16tof32(v.y & 65535u))), all_ = lum(max(unpackHalf4(world.Load2(OFF_LIGHT + index * 8u)).rgb, 0.0));
    uint4 sun = facts.Load4(48);
    if (sun.w)
    {
        float had = float(world.Load(OFF_SUN + index * 4u) & 255u) / 255.0;
        all_ += lum(asfloat(facts.Load3(64))) * max(dot(n, asfloat(sun.xyz)), 0.0) * INV_PI * had * had * gOld.exposure;
    }
    float apart = f16tof32(world.Load(evenStray(id >> 3, gFull.x, (gTick & 1u) ^ 1u)) >> 16);
    if (apart > REST_CALM * all_) return 1u;
    return around < REST_MOST * all_ && apart < 0.5 * REST_CALM * all_ ? 4u : around < REST_HALF * all_ ? 2u : 1u;
}
bool restsNow(uint2 id, uint turns) { return turns > 1u && (((id.x ^ id.y ^ gTick) & 1u) || (turns > 2u && ((id.y ^ (gTick >> 1)) & 1u))); }
// Where a wall of the rays' scene ends below its ceiling the picture has a moulding, and what is seen there lies in that gap: all ways up from it found the sky, and a
// bright line ran along the ceiling. The rays' scene has nothing right behind such a place, nor for as far as "GAP_FAR" (from its front, as a way meets it).
// Its rays start so far before it. (What the rays' scene has not, a wire or a blade, looks the same and loses nothing by it.)
#define GAP_OUT 0.12
#define GAP_FAR 3.0
#define GAP_Z 15.0
bool inGap(float3 p, float3 back, float z)
{
    float eye = min(OUT_EYE, 0.9 * z);
    RayDesc w = { p + back * eye, 0.0, -back, eye + GAP_FAR };
    QUERY(RAY_FLAG_CULL_BACK_FACING_TRIANGLES | RAY_FLAG_ACCEPT_FIRST_HIT_AND_END_SEARCH | RAY_FLAG_FORCE_OPAQUE) q;
    q.TraceRayInline(scene1, RAY_FLAG_NONE, LIGHT_SEES, w);
    q.Proceed();
    return q.CommittedStatus() != COMMITTED_TRIANGLE_HIT;
}
// Between a wall and the ceiling over it, or what hides that and the ceiling, there may be a hair's breadth left, and through it the picture shows the ceiling beyond
// the wall. The day lies right there: a bright line, thin and broken, along a dark room. The wall stands between such a place and the eye, a little lower than what
// is seen, and it gets the light that the ceiling has before that wall. (Below 0: it is no such place.)
#define SLIT_LOW 0.06  // so much lower
#define SLIT_FAR 0.4   // so far to the eye
#define SLIT_OUT 0.03  // so far before that wall: it goes on from the ceiling right beside it (from farther out it was a lighter line)
float inSlit(float3 p, float3 n, float3 back, float z)
{
    float far_ = min(SLIT_FAR, 0.8 * z);
    float t = block(1u, LIGHT_SEES, p + back * far_ + n * SLIT_LOW, -back, 0.0, far_);
    return t < 0.0 ? 0.0 : far_ - t + SLIT_OUT;
}
// How far before each surface its rays start: on its own, so that no program after it has to be one that traces too.
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void starts(uint3 id : SV_DispatchThreadID)
{
    header();
    if (any(id.xy >= gFull) || gFull.x * gFull.y > PIXELS) return;
    uint index = id.y * gFull.x + id.x;
    uint3 g = world.Load3(OFF_FG + index * 16u);
    float z = asfloat(g.x);
    if (!(z > 0.0 && z < FAR_FADE)) return;
    float3 p = viewRay(id.xy) * z, n = plane(int2(id.xy), p, z, unpackNormal(g.y));
    world.Store(OFF_PLANE + index * 4u, packPlane(n, roughnessAt(id.xy, float(g.z & 127u) / 127.0)));
    uint stuff = world.Load(stuffAt(index));
    Outer outer = outside(p, n, -normalize(p), z);
    [branch] if (TWO_SCENES && !outer.found && z < GAP_Z && !isPlant(stuff) && !isHair(stuff, gTick) && inGap(p, -normalize(p), z)) { outer.before = GAP_OUT; outer.found = true; }
    [branch] if (TWO_SCENES && !outer.person && z < GAP_Z && n.z < -0.7) outer.before = max(outer.before, inSlit(p, n, -normalize(p), z));
    world.Store(OFF_SUN + index * 4u, (world.Load(OFF_SUN + index * 4u) & 255u) | packOuter(outer));
    // Now and then what lets light through here is looked up, for the rays that meet it ("sheetOf").
    uint dice = hash32(index ^ hash32(gTick * 0x9e3779b9u));
    float thin = (dice & 63u) || outer.person || isPlant(stuff) || isHair(stuff, gTick) ? 0.0 : thinAt(index);
    [branch] if (thinEnough(thin) && isNear(p) && block(1u, LAMP_SEES, p + n * 0.04, -n, 0.0, 0.06) >= 0.0)
    {
        uint its = gBlocker;
        sheetSeen(its, stuff, thin, alone(p, n), float(dice >> 8) * 0x1p-24);
    }
    tellWrong();
}
// The pixels of a tile in the order of what they need ("key", below 8), so that those of a kind run side by side. A card has 32 of them take each step together, and
// where one needs a step the others wait for it: a tile half of whose pixels rest took as long as one of which none does. Which pixel this one takes.
groupshared uint gsWho[64], gsOf[16];
uint inTurn(uint lane, uint key)
{
    if (lane < 16u) gsOf[lane] = 0u;
    GroupMemoryBarrierWithGroupSync();
    InterlockedOr(gsOf[key * 2u + (lane >> 5)], 1u << (lane & 31u));
    GroupMemoryBarrierWithGroupSync();
    uint before = countbits(gsOf[key * 2u + (lane >> 5)] & ((1u << (lane & 31u)) - 1u));
    [unroll] for (uint k = 0u; k < 16u; k++) if (k < key * 2u + (lane >> 5)) before += countbits(gsOf[k]);
    gsWho[before] = lane;
    GroupMemoryBarrierWithGroupSync();
    return gsWho[lane];
}
groupshared uint gsWant, gsFrom, gsAsked;
groupshared uint gsHintPick[2], gsHint[2], gsLeansPick;
groupshared float3 gsHintAt[2], gsHintNormal[2], gsHintPlane;
groupshared float4 gsHintMirror[2]; // which way what mirrors there faces, and how rough it is
groupshared float gsHintWay[128]; // what each way is worth (which way it is: "hintWay", a number the compiler knows where the loop is written out)
groupshared float gsHintFine[128]; // the same of the parts of those four that are known more finely
groupshared uint gsHintFines[2];
bool sameFace(uint which, float3 p, float3 n, float z) { return dot(n, gsHintNormal[which]) > 0.5 && abs(dot(p - gsHintAt[which], gsHintNormal[which])) < 0.02 * z + 0.1; }
bool hintFits(uint which, float3 p, float3 n, float z) { return gsHint[which] != NO_HINT && sameFace(which, p, n, z); }
// Whether a mirror finds together with the pixels around ("glitter").
bool grainy(Place o)
{
    if (!GLITTER || !(o.coatRay || (!o.one && !o.s.person))) return false;
    return mirrorSpread(select(o.coatRay, o.c.rough, o.m.rough)) > GLITTER_LEAST && select(o.coatRay, o.c.much, o.m.much) == 0.0;
}
// Glossy isotropic surfaces eligible for Point 9a symmetric pairwise spatial reconnection (Lin et al. 2022/2026; native/docs/restir_pt_note.md).
bool pairable(Place o)
{
    if (!(o.coatRay || (!o.one && !o.s.person))) return false;
    Pixel by = o.m;
    if (o.coatRay) by = o.c;
    return dull_(by) && by.much == 0.0;
}
// Bit in "samples" selecting the second pairwise reconnection round at high/ultra (passes.rs).
#define PAIR_SECOND 0x100u
// Transient 8-byte/px handoff from "glitterGive" to "pairs" (x: exposed restHere RGB9E5, y: glints lit mask [0..7] | PAIR_AUX_GRAIN).
// Aliases the dead tail of OFF_RAYS after SettleGleam/Settle finish (above choiceAt [0..16) and cellRays foundAt [16..18), below OFF_STUFF at 32): 0 bytes extra VRAM.
#define PAIR_AUX_GRAIN 256u
uint pairAuxAt(uint index) { return OFF_RAYS + 64u + PIXELS * 24u + index * 8u; }
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void aim(uint3 id : SV_DispatchThreadID, uint lane : SV_GroupIndex, uint3 group : SV_GroupID)
{
    header();
    if (any(group.xy * 8u >= gFull) || gFull.x * gFull.y > PIXELS) return;
    if (lane == 0u) { gsWant = 0u; gsAsked = 0u; gsHintPick[0] = gsHintPick[1] = gsLeansPick = 0xffffffffu; gsHint[0] = gsHint[1] = NO_HINT; }
    if (lane < 2u * TILE_EACH) gsSpotRow[lane] = 0u;
    if (lane < 8u) gsSpotTile[lane] = 0u;
    GroupMemoryBarrierWithGroupSync();
    uint index = id.y * gFull.x + id.x, n = 0u, at = 0u;
    uint4 g = all(id.xy < gFull) ? world.Load4(OFF_FG + index * 16u) : 0u;
    float z = asfloat(g.x);
    bool known = z > 0.0 && z < FAR_FADE;
    // The hint for these 64 pixels: that of one of them, each time another, or
    // one beside it, so that no edge of a box shows. A second for those of them
    // that lie on something else; where all lie on the same, for every other
    // one: 64 that all share one table are as noisy as each other, and show as
    // a square.
    uint turn = hash32(group.y * 4099u + group.x + gTick * 0x9e3779b9u);
    float3 its = known ? viewRay(id.xy) * z : 0.0, itsNormal = unpackNormal(g.y);
    uint best_ = ((lane + turn) & 63u) << 8 | lane;
    if (known) InterlockedMin(gsHintPick[0], best_);
    GroupMemoryBarrierWithGroupSync();
    float rough;
    float3 itsPlane = known ? planeAt(index, rough) : 0.0;
    if (gsHintPick[0] == best_) { gsHintAt[0] = its; gsHintNormal[0] = itsNormal; gsHintPlane = itsPlane; }
    GroupMemoryBarrierWithGroupSync();
    if (known && !sameFace(0u, its, itsNormal, z)) InterlockedMin(gsHintPick[1], best_);
    // (And one that mirrors something else, though it lies on the same: a stud in the road leans to the lamps another way. When the one pixel that a tile went by was on it,
    // the road around had none of its lamps in that frame.)
    if (known && dot(itsPlane, gsHintPlane) < TILE_LEANS) InterlockedMin(gsLeansPick, best_);
    GroupMemoryBarrierWithGroupSync();
    if (gsHintPick[0] == best_ || gsHintPick[1] == best_ || (gsHintPick[1] == 0xffffffffu && gsLeansPick == best_))
    {
        uint w = gsHintPick[0] == best_ ? 0u : 1u, film = filmAt(g, index);
        bool coat = (g.w >> 31) != 0u;
        if (gsHintPick[1] == best_) { gsHintAt[1] = its; gsHintNormal[1] = itsNormal; }
        gsHintMirror[w] = float4(coat ? oct24(filmIsSecond(film) ? film & 0xffffffu : g.z >> 8) : itsNormal, coat ? topRough(g, film) : rough);
    }
    GroupMemoryBarrierWithGroupSync();
    // (The two of them side by side. Where all lie on the same, both are asked for from there.)
    if (lane < 2u && gsHintPick[0] != 0xffffffffu)
    {
        uint w = lane && gsHintPick[1] != 0xffffffffu ? 1u : 0u;
        gsHint[lane] = hintNear(gsHintAt[w], gsHintNormal[w], length(gsHintAt[w]), hash32(turn + (lane ? 7u : 0u)));
    }
    GroupMemoryBarrierWithGroupSync();
    if (lane == 0u && gsHintPick[1] == 0xffffffffu) { gsHintAt[1] = gsHintAt[0]; gsHintNormal[1] = gsHintNormal[0]; if (gsLeansPick == 0xffffffffu) gsHintMirror[1] = gsHintMirror[0]; }
    GroupMemoryBarrierWithGroupSync();
    [unroll] for (uint v = 0; v < 2u; v++)
    {
        uint table = OFF_HINT_WAY + gsHint[v] * HINT_BYTES + lane * 8u;
        gsHintWay[v * 64u + lane] = gsHint[v] == NO_HINT ? 0.0 : asfloat(world.Load(table));
        gsHintFine[v * 64u + lane] = gsHint[v] == NO_HINT ? 0.0 : asfloat(world.Load(table + 512u));
        if (lane == 0u) gsHintFines[v] = gsHint[v] == NO_HINT ? 0u : finesOf(gsHint[v]);
    }
    if (lane < 2u) { gsSpotHint[lane] = SIGNS ? gsHint[lane] : NO_HINT; gsSpotTile[lane * 4u] = gsSpotHint[lane] + 1u; }
    GroupMemoryBarrierWithGroupSync();
    tileChosen(lane, gsHintAt[0], gsHintAt[1], gsHintNormal[0], gsHintNormal[1], turn);
    // (Every other tile goes on with those of the frame before: half the work, and they are the same ones as a rule.)
    if (TRIES(16u) && ((group.x + group.y + gTick) & 1u)) tileKept(lane, group.xy);
    else tileShown(lane, group.xy, uint2(gsHintPick[0], min(gsHintPick[1], gsLeansPick)) != 0xffffffffu, gsHintAt[0], gsHintAt[1], gsHintMirror[0], gsHintMirror[1], turn);
    if (lane < 2u) world.Store4(nearbyAt(group.xy) + lane * 16u, uint4(gsSpotTile[lane * 4u], gsSpotTile[lane * 4u + 1u], gsSpotTile[lane * 4u + 2u], gsSpotTile[lane * 4u + 3u]));
    // Those that send a way for their light come first, those whose light rests behind them, and the sky last.
    // (Every other pixel may rest while it still knows a way, and more of them where that is not most of the light.)
    bool rest = known && restsNow(id.xy, max(HALF_OF_THEM ? 2u : 1u, RESTS ? turnsOf(id.xy, index, itsNormal) : 1u));
    uint who = inTurn(lane, !known ? 2u : rest ? 1u : 0u);
    id.xy = group.xy * 8u + uint2(who & 7u, who >> 3);
    index = id.y * gFull.x + id.x;
    g = all(id.xy < gFull) ? world.Load4(OFF_FG + index * 16u) : 0u;
    z = asfloat(g.x); known = z > 0.0 && z < FAR_FADE;
    rest = known && lane >= countbits(gsOf[0]) + countbits(gsOf[1]);
    its = known ? viewRay(id.xy) * z : 0.0; itsNormal = unpackNormal(g.y);
    uint2 mine[9];
    uint2 done = 0u; // what plants of the picture alone gave, for the last ray that met some
    uint2 dones[4] = { done, done, done, done };
    bool without = false, rests = false;
    if (known)
    {
        Place o = place(id.xy, index, g, z);
        Pixel s = o.s, c = o.c;
        float2 facetAt;
        axes();
        rest = rest && o.keep;
        if (rest)
        {
            float3 way, had, face;
            float far, stands, age;
            gSeed = hash32(index + 0x2f6b2c1du) ^ hash32(gTick >> 10u); gDimension = 0u;
            rest = recallPath(s, way, far, face, had, stands, age);
        }
        rests = rest;
        uint given = waysOf(s, id.xy), ways = max(given, 1u), count = 2u * ways, hinted = 0u;
        float all_ = 0.0, rows[8] = { 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0 };
        uint which = hash32(index ^ gTick * 0x9e3779b9u) >> 31;
        if (!hintFits(which, its, itsNormal, z)) which = hintFits(which ^ 1u, its, itsNormal, z) ? which ^ 1u : 2u;
        if (which < 2u)
        {
            [unroll] for (uint r = 0; r < 8u; r++)
            {
                [unroll] for (uint b = 0; b < 8u; b++) rows[r] += gsHintWay[which * 64u + r * 8u + b] * hintFaces(hintWay(r * 8u + b, 0.5), s.n);
                all_ += rows[r];
            }
            if (all_ > 1e-12 && isfinite(all_)) { hinted = gsHint[which] << 18 | asuint(all_) >> 13; all_ = hintTotal(hinted); }
        }
        world.Store(OFF_HINTED + index * 4u, hinted);
        Spots spots = (Spots)0; // (what each weighs: "gWeighs")
        if (SIGNS && hinted && !rest) spots = spotsFor(true, hinted >> 18, o.around, s.n);
        // A rough thing has one way for its light and its mirror, and what the hints know of is the light. The headlights of a car far down a wet road give next to
        // no light there, and yet that is where the road glitters: no way went to them, and what one brought by chance was cut. So there the mirror has its own.
        float shown = shownShare();
        if (shown > TWO_FROM && o.one && !o.coat && !s.person && shownIn(gsSpotHint[0], s.from, lobeOf(o.m)) > TWO_FROM)
        {
            o.one = false; o.waits = GLINTS && GLITTER && !turnsAt(id.xy);
            world.Store(OFF_SUN + index * 4u, world.Load(OFF_SUN + index * 4u) | OUT_TWO);
        }
        // (And the film on wet ground, that sends a way in each frame: those of the pixels around do for it in every other one.)
        else if (shown > 0.0 && o.coatRay && grainy(o))
        {
            o.waits = GLINTS && GLITTER && !turnsAt(id.xy);
            world.Store(OFF_SUN + index * 4u, world.Load(OFF_SUN + index * 4u) | OUT_TWO);
        }
        bool plants = !s.person && z < 150.0;
        [loop] for (uint k = 0; k < count + (o.thin > 0.0 || o.coatRay ? 1u : 0u); k++)
        {
            uint kind = k == count ? (o.coatRay ? 3u : 2u) : k & 1u;
            if (((o.one || (o.waits && !o.coat)) && kind == 1u) || (kind == 0u && rest) || (kind == 3u && o.waits)) continue;
            float3 d;
            bool go;
            uint seen = 0u;
            if (kind < 2u) { gSeed = hash32(index + (k >> 1) * 0x51ed270bu) ^ hash32(gTick >> 10u); gDimension = 0u; }
            float2 u = rnd2();
            facetAt = rnd2();
            // Its light's way goes all around, by how much each counts, or as the thing mirrors. 1 and 3 are its mirrors', and 2 is for what comes through, from behind.
            bool top = kind == 3u, mirrors = (kind & 1u) != 0u;
            if (mirrors || (kind == 0u && o.one && rnd() < 0.5))
            {
                Pixel by = o.m;
                if (top) by = c;
                d = mirrorWay(by, facetAt);
                if (mirrors && shown > 0.0 && (top || !s.person) && dull_(by))
                {
                    float pick = rnd();
                    u = rnd2();
                    shownTaken(s.from, pick, u, d);
                }
            }
            else d = cosineSample(kind == 2u ? -s.n : s.n, u);
            if (kind == 0u)
            {
                if (hinted && rnd() < HINT_SHARE)
                {
                    float left = rnd() * all_;
                    // The row of eight first, then the one in it.
                    uint b = 0u, end;
                    [unroll] for (uint r = 0; r < 7u; r++) if (b == r * 8u && left >= rows[r]) { left -= rows[r]; b += 8u; }
                    float its = 0.0, worth_ = 0.0;
                    [loop] for (end = b + 8u; b < end; b++)
                    {
                        worth_ = gsHintWay[which * 64u + b];
                        its = worth_ * hintFaces(hintWay(b, 0.5), s.n);
                        if (left < its || b + 1u == end) break;
                        left -= its;
                    }
                    uint fine = fineOf(gsHintFines[which], b);
                    if (fine < FINER)
                    {
                        // (How far into it that was says which of its parts.)
                        float into = min(left / max(its, 1e-20), 0.9999999) * 16.0 * worth_;
                        uint part = 0u;
                        [loop] for (; part < 15u; part++) { float v = gsHintFine[which * 64u + fine * 16u + part]; if (into < v) break; into -= v; }
                        u = finePart(part, u);
                    }
                    d = hintWay(b, u);
                }
                // Or to what glows ("signs.hlsli").
                if (spots.share > 0.0)
                {
                    float pick = rnd();
                    u = rnd2();
                    if (pick < spots.share) spotTaken(true, hinted >> 18, spots, o.around, pick / spots.share, u, d);
                }
                uint met_;
                float hitT;
                go = dot(d, s.n) > 0.0 && dot(d, s.g) > 0.0;
                if (go && plants && among(s, s.from, d, rnd(), met_, hitT))
                {
                    seen = KNOWN;
                    dones[k >> 1] = packFound(plantLight(met_), hitT, -d);
                }
            }
            else if (kind == 2u) go = dot(d, s.g) < 0.0;
            else
            {
                float low = dot(d, s.g);
                go = dot(d, top ? c.n : o.apart ? o.m.n : s.n) > 0.0;
                // Never into the thing itself: that would be a black dot.
                // (Relief leans some of the mirrors into their own surface: along it then, as for what is on top. Without a ray they were black dots, others in each frame.)
                if (low < 0.01) { d = normalize(d + s.g * (0.01 - low)); go = go && (top || o.apart || dot(d, s.n) > 0.0); }
            }
            if (go) mine[n++] = uint2(index | kind << 23 | (k >> 1) << 25 | seen, packNormal(d));
        }
        InterlockedAdd(gsAsked, (2u * n * waysAsked(s) + ways) / (2u * ways));
        without = !given;
        if (without) n = 0u;
        if (n) InterlockedAdd(gsWant, n, at);
    }
    GroupMemoryBarrierWithGroupSync();
    if (lane == 0u) { uint from = 0u; if (gsWant) world.InterlockedAdd(OFF_RAYS, gsWant, from); gsFrom = cellRays() + from; if (gsAsked) world.InterlockedAdd(OFF_RAYS + 24u, gsAsked, from); }
    GroupMemoryBarrierWithGroupSync();
    // No room for more: this pixel does without in this frame. "settle" has to know
    // it from one whose rays found nothing, or it learns that it is dark there. What is
    // left at the end of the row is marked as done: the last frame's "ways" wrote over
    // it, and that, taken for rays, leads to places far outside of the buffer.
    if (gsFrom + gsWant > RAYS)
    {
        [loop] for (uint e = gsFrom + lane; e < RAYS; e += 64u) world.Store2(rayAt(e), uint2(KNOWN, 0u));
        if (known) world.Store(OFF_THRU + index * 4u, NO_ROOM);
        return;
    }
    if (!known) return;
    at += gsFrom;
    world.Store(OFF_THRU + index * 4u, without ? NO_ROOM : at | n << 24 | (rests ? ROW_RESTS : 0u));
    [loop] for (uint i = 0; i < n; i++)
    {
        world.Store2(rayAt(at + i), mine[i]);
        if (mine[i].x & KNOWN) world.Store2(foundAt(at + i), dones[(mine[i].x >> 25) & 3u]);
    }
}

[RootSignature(RS)]
[numthreads(64, 1, 1)]
void shoot(uint3 group : SV_GroupID, uint lane : SV_GroupIndex)
{
    header();
    uint i = rowOf(group, lane);
    if (i >= inRow()) return;
    uint2 ray = world.Load2(rayAt(i));
    if (ray.x & KNOWN) return;
    Start s = startOfRay(ray);
    gSees = s.spread < 0.1 ? MIRROR_SEES : LIGHT_SEES;
    gLearns = true;
    uint lift;
    gSea = (s.kind & 1u) != 0u && !(ray.x & OF_CELL); // (what a floor or a car mirrors)
    Hit h = fromFloor(s.from, s.way, float3(s.face.xy, 0.0), s.begin, reach, s.kind != 2u && !(ray.x & OF_CELL) ? SOLE : 0.0, lift);
    gSees = LIGHT_SEES; gSea = false;
    bool glazed = gPane;
    float3 left = panes();
    glazed = glazed && any(left < 1.0);
    // Behind a surface: nothing shines inside of a wall, nor under the ground,
    // where the rays' scene has nothing at all and the sky would come in.
    // A cell of the cache lies a centimetre off a wall, or in the next one where two meet:
    // sky seen from there came in as light in rooms. That it finds nothing below is no proof
    // for it, though, high over the sea: only with something just around it.
    bool cell = (ray.x & OF_CELL) != 0u, below = !h.kind && s.way.z < 0.0;
    if ((s.kind == 2u || cell) && ((below && (!cell || !clear(s.from + float3(0.0, 0.0, 0.125), s.way, 1.5)))
        || buried(s.from, s.way, s.begin, h.kind ? min(h.t, 0.5) : 0.5, h.kind && h.t < 0.5))) { h = (Hit)0; h.prim = 1u; }
    else if (h.kind && s.spread < 0.1) h.normal = rounded(h, s.way);
    uint area = f32tof16(clamp(h.stretch, 0.0, 65000.0));
    uint2 there = h.kind ? uint2((asuint(max(h.t, 1e-6)) & ~15u) | lift, packNormal(h.normal)) : 0u;
    if (glazed && (h.kind || !h.prim)) there = uint2(h.kind ? there.x | 0x80000000u : 0u, (h.kind ? fewer(there.y) : 1u) | packGlaze(left, hash32(i ^ gTick * 0x9e3779b9u)));
    world.Store4(hitAt(i), uint4(there, ((h.record / 116u) & 0xffffffu) | (area << 24), (h.prim & 0xffffffu) | ((area >> 8) << 24)));
    world.Store2(foundAt(i), uint2(uint(h.bary.x * 65535.0 + 0.5) | uint(h.bary.y * 65535.0 + 0.5) << 16, (h.instance & 0xffffffu) | (h.shaped ? 1u << 24 : 0u)));
    uint many = WaveActiveCountBits(glazed), unused;
    if (many && WaveIsFirstLane()) world.InterlockedAdd(OFF_CNT + 32u, many, unused);
    tellWrong();
}
Hit loadHit(uint i, Start s, bool whole_, uint4 a)
{
    Hit h = (Hit)0;
    bool glazed = a.x ? (a.x >> 31) != 0u : a.y != 0u;
    gGlaze = glazed ? unpackGlaze(a.y) : 1.0;
    h.t = asfloat(a.x & 0x7ffffff0u);
    h.kind = a.x ? 1u : 0u;
    h.normal = unpackNormal(glazed ? wider(a.y) : a.y);
    h.position = s.from + s.way * h.t;
    h.position.z += float(a.x & 15u) * 0.01; // ("fromFloor")
    if (!whole_) return h;
    h.prim = a.w & 0xffffffu;
    if (!a.x) return h;
    uint2 b = world.Load2(foundAt(i));
    h.record = (a.z & 0xffffffu) * 116u; h.instance = b.y & 0xffffffu;
    h.stretch = f16tof32((a.z >> 24) | ((a.w >> 24) << 8));
    h.shaped = (b.y >> 24) != 0u;
    h.bary = float2(b.x & 65535u, b.x >> 16) / 65535.0;
    return h;
}
Hit loadHit(uint i, Start s, bool whole_) { return loadHit(i, s, whole_, world.Load4(hitAt(i))); }
uint listed(uint counter, bool mine)
{
    uint n = WaveActiveCountBits(mine), at = 0u, before = WavePrefixCountBits(mine);
    if (n && WaveIsFirstLane()) world.InterlockedAdd(counter, n, at);
    return WaveReadLaneFirst(at) + before;
}
// What ray i met: its colour, and what is still to do for it.
void colour(uint i, out bool leaf, out bool goes, out bool missed)
{
    leaf = false; goes = false; missed = false;
    uint2 ray = world.Load2(rayAt(i));
    uint4 a = world.Load4(hitAt(i));
#ifdef HEAVY
    Start s = startOfRay(ray);
#else
    Start s = startOfRay(ray, a.x != 0u); // (the sky looks the same from anywhere: a good part of all rays by day)
#endif
    Hit h = loadHit(i, s, true, a);
    seedFor(ray, 0x5ade0000u);
    gInner = innerOf(ray);
    float3 light = 0.0, through = 1.0, behind = 0.0, face = -s.way;
    float far = 10000.0;
    gCoarse = (ray.x & OF_CELL) != 0u;
    gFromPlace = !gCoarse && s.kind == 0u; gFlat = 0u; gSunApart = false; gLeaf = false; gVehicle = false; gSheet = noSheet();
#ifdef HEAVY
    [branch] if (!h.kind || ((s.kind & 1u) && ofWater(h.record)))
    {
        light = sea(h.kind ? h.position : s.from + s.way * reach, s.way, h.t, h.kind != 0u, gLook);
        far = SEA_FAR;
        if (h.kind) { far = h.t; face = h.normal; }
    }
    else
#else
    if (!h.kind && h.prim) far = 5000.0;
    else if (!h.kind)
    {
        // (What is mirrored, however rough, is the sky as it is seen, through the haze: "skySeen", lamps.hlsl.)
        light = s.spread < 0.1 || (s.kind & 1u) ? skyFine(s.way) : skyLight(s.way); missed = true;
    }
    else
#endif
    {
        wanted(h, s.kind & 1u, s.spread < 0.1);
        goes = !meet(h, s.way, 0u, s.spread, through, light, behind);
#ifndef LIGHT_ONES
        uint dice = hash32(i ^ gTick * 0x9e3779b9u);
        if (!gRoom) spotSeen(h.position, h.normal, gGlows, false, dice);
        [branch] if (!(dice & 7u) && !gRoom && (!(dice & 56u) || glowing(recordWord(h.record, 0) >> 22))) glowTold(h, gGlows);
#endif
        if (gFlat) mirrorSeen(h.position, h.normal, recordWord(h.record, 0) >> 22, gFlat == 2u, gGloss.f0, gGloss.rough, hash32(i ^ gTick * 0x85ebca6bu));
        leaf = any(behind > 0.0);
        far = h.t; face = h.normal;
        if (leaf || goes) world.Store2(hitAt(i) + 8u, uint2(gGloss.on ? packGloss() : pack9(behind * gCam.exposure), pack9(through)));
    }
#ifdef HEAVY
    [branch] if (gLook.on) light += lookOn(gLook);
#endif
    world.Store2(foundAt(i), packFound(light * gGlaze, far, face));
}
void toDo(uint i, bool leaf, bool goes, bool missed)
{
    // (One that goes on asks for the sun on its leaf there.)
    leaf = leaf && !goes;
    uint a = listed(OFF_RAYS + 16u, leaf), b = listed(OFF_RAYS + 20u, goes), sky = WaveActiveCountBits(missed), unused;
    if (leaf && a < PIXELS) world.Store(leafAt(a), i);
    uint frontCode = min(uint(saturate(1.0 - gSheet.front) * FRONT_STEPS + 0.5), 15u);
    uint kindBits = !goes ? 0u
        : gVehicle ? (LEAFY | ((gLeaf ? 15u : min(frontCode, 13u) + 1u) << FRONT_AT))
        : (gLeaf ? LEAFY : (frontCode << FRONT_AT));
    uint entry = i | GOES | kindBits | (goes && gGloss.on ? GLOSSED | (gSunApart ? APART : 0u) : 0u);
#ifdef HEAVY
    if (goes) world.Store(goingAt(b), entry);
#else
    if (goes) world.Store(heldAt(0u, gTick & 1u) + b * 4u, entry); // (none of these is heavy: there is room)
#endif
    if (sky && WaveIsFirstLane()) world.InterlockedAdd(OFF_CNT + 4u, sky, unused);
    // How many go on, and why, for the log: it is near, it is a mirror's, the day is beside it, no cell knows the place, it mirrors itself; those of cells.
    if (goes && gCoarse) gWhy = 5u;
    [unroll] for (uint w = 0u; w < 6u; w++)
    {
        uint n = WaveActiveCountBits(goes && gWhy == w);
        if (n && WaveIsFirstLane()) world.InterlockedAdd(OFF_CNT + (w ? 40u + w * 4u : 12u), n);
    }
}
uint headOf(uint record) { return recordWord((record & 0xffffffu) * 116u, 0); }
// Whether a ray is left to "shadeHeavy", by what it met: what is heavy, and the sea in a mirror, or where a mirror's way down met nothing at all. What water shows has
// to be coloured too, whatever it is, behind rays of its own: here all that glows would be black in it, and each of the other rays would pay for them.
bool forLater(uint2 ray, uint4 met, uint head)
{
    bool mirrors = !(ray.x & OF_CELL) && ((ray.x >> 23) & 1u);
    return met.x ? heavy(head) || (mirrors && isWater(head)) : mirrors && !(met.w & 0xffffffu) && unpackNormal(ray.y).z < 0.0;
}
// What touches somebody is finer in the picture than in the rays' scene: lips, lids, the seam of a collar, a lock of hair on the brow. So the first CLOSE metres of a way
// from people are looked for in the picture's own depth as well. Whichever of both finds something, it counts once: each way brings the light of one place. "at": the
// pixel that shows it; "far": how far that is. ("axes" of this frame. What is seen has a front only: a way that goes in behind it, from beside, is the rays' to know.)
// Six looks went past most of what a way meets at a flat slant: from under the nose the lip below, and what goes past that has the sky instead of the light of sunlit skin. So
// there are twelve, and each says as well whether the way goes through the face that the picture has there between this look and the ones beside, though neither lies below it.
// "shade": it is only asked whether something keeps a lamp's light off them, "most" metres far. Then it is all the same from which side the way goes in, and hair is no wall:
// "far" is how much of it there is on the way.
#define CLOSE 0.05
#define CLOSE_LOOKS 12u // six at a time
#define CLOSE_THICK 0.02
#define LOCK_THICK 0.01 // a lock of hair: by what a throat beside one gets, with six looks for it
bool intoThem(float3 p, float3 d, float u, float most, const bool shade, out uint at, out float far)
{
    float pixel = 2.0 * length(gCam.y) / float(gFull.y) * dot(p, gZ);
    at = 0u; far = 0.0;
    if (3.0 * pixel > CLOSE * (0.7 + 0.6 * u)) return false; // (not all people at once from some distance on)
    uint which[6], turn = uint(u * 4096.0) & 1u;
    float along[6], under[6], z[6], step_[6];
    float3 it[6], face[6];
    bool hair[6];
    bool in_ = true, found = false;
    [loop] for (uint first = 0u; first < CLOSE_LOOKS && !found; first += 6u)
    {
        uint i;
        [unroll] for (i = 0u; i < 6u; i++)
        {
            float k = (float(first + i) + u) / float(CLOSE_LOOKS), own;
            along[i] = 1.5 * pixel + most * k * k; step_[i] = most * (2.0 * float(first + i) + 1.0) / float(CLOSE_LOOKS * CLOSE_LOOKS);
            float3 to = p + d * along[i];
            float c = dot(to, gZ);
            float2 uv = float2(dot(to, gX), -dot(to, gY)) / max(c, 0.05) * 0.5 + 0.5;
            in_ = and(and(in_, c > 0.05), and(all(uv >= 0.0), all(uv < 1.0)));
            uint2 q = min(uint2(saturate(uv) * float2(gFull)), gFull - 1u);
            which[i] = q.y * gFull.x + q.x;
            z[i] = asfloat(world.Load(OFF_FG + which[i] * 16u));
            face[i] = planeAt(which[i], own); it[i] = viewRay(q) * z[i];
            under[i] = select(in_, c - z[i], -1.0); // (outside of the picture nothing is before it)
            hair[i] = isHair(world.Load(stuffAt(which[i])), gTick);
        }
        [unroll] for (i = 6u; i-- > 0u;)
        {
            // It has gone below that surface, from a place that lies above it. (A hair has no front: behind it is the rest of its lock, whichever way it is seen from.)
            float off = dot(it[i] - p, face[i]), sinks = dot(d, face[i]), thick = select(hair[i], LOCK_THICK, CLOSE_THICK + (shade ? 0.0 : along[i]));
            bool above = and(under[i] > 0.0, and(off - sinks * along[i] > 0.0002 + 0.3 * pixel, or(shade, off < 0.02 * along[i] + 0.5 * pixel)));
            // Or it goes through it right beside: as near to this look as half the way to the next.
            float meets = off / min(sinks, -1e-6);
            float3 beside = it[i] - p - d * meets;
            bool through = and(and(off < 0.0, sinks < 0.0), and(and(abs(meets - along[i]) < 0.25 * step_[i], meets > 0.3 * pixel), dot(beside, beside) < 0.25 * step_[i] * step_[i]));
            // (Hair by every other look alone: a lock is as thick as it is for six.)
            bool here = and(and(z[i] > 0.0, and(in_, abs(under[i]) < thick)), select(hair[i], and(under[i] > 0.0, or(shade, (i & 1u) == turn)), or(above, through)));
            if (shade) { far += select(and(here, hair[i]), step_[i], 0.0); here = and(here, !hair[i]); }
            else far = select(here, along[i], far);
            at = select(here, which[i], at);
            found = or(found, here);
        }
    }
    return found;
}
#define OF_SHELLS 0x01u
#define HEAD_WIDE 0.35 // what is behind hair as near as this is whose hair it is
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
// What people and their hair leave of a lamp's light on its way to "p" on one of them: "d", and "most" metres far at the most. The rays to the lamps begin a finger's breadth before people,
// and their hair is not in what those rays meet. So no nose, no chin and no lock threw a shade by lamplight: a lip under a nose had four to seven times its light, an ear under hair all that a lamp
// can give. Rays that begin at the skin went past a nose as well, for the body that they meet is coarse, and its facets would show in the shades' hard edges. The picture knows all this as finely
// as it is drawn: it is asked for the first SHADE_REACH metres, and from CLOSE on the shell of hair around their heads too, by how much of it there is on the way. (The edge of a shade is as soft as the
// lamp is large, for each look goes to another spot on it.) Hair is asked as for the light that comes through it ("oneLamp", people.hlsl); "own" is its pixel.
#define SHADE_REACH 0.1
#define SHADE_LEAST 0.02 // what is less is none
#define LOCK_DYE 0.067 // the hair before somebody's skin: whose it is nobody knows, and it is taken for brown
#define HAIR_FAR 40.0 // nobody's body is known from there on
float3 pastThem(uint own, float3 p, float3 d, float most, bool hair, float3 dye)
{
    float till = 0.0, deep = 0.0;
    uint at;
    [branch] if (!hair)
    {
        if (intoThem(p, d, rnd(), min(SHADE_REACH, most), true, at, deep)) return 0.0;
        till = CLOSE; dye = LOCK_DYE;
    }
    else if (!SHELLS_ALONE) deep = hairSeen(own, p, d, most, till);
    dye = hairOwn(dye);
    float3 left = hairLeaves(dye, deep);
    if (any(left > SHADE_LEAST)) left = hairLeaves(dye, deep + hairOn(p, d, till, min(most, HEAD_WIDE)));
    return any(left > SHADE_LEAST) ? left : 0.0;
}
#ifndef HEAVY
// And the light from there, as the last picture has it. Who goes along with the camera, on foot or in a vehicle, is where they were in the picture and not in the world: the
// same pixel is asked then. (If that did not see it either the way is left to the rays: no other light of last frame's is to be had here, for that lies where rays keep what
// they met, "hitAt". Nor is a lamp's work or a glint taken from there: "shownHere". But what the sun lights is no lamp's work, as bright as it may make something white: in a
// dark street sunlit skin is far brighter than all around, and is what lights the shade beside it.)
bool fromThem(uint at, out float3 light)
{
    float own, z = asfloat(world.Load(OFF_FG + at * 16u));
    float3 face = planeAt(at, own);
    [branch] if (!shownThen(viewRay(uint2(at % gFull.x, at / gFull.x)) * z, face, true, light))
    {
        uint3 of = facts.Load3(OFF_SHOWN + 80u);
        uint2 had = world.Load2(OFF_SHOWN + 96u + at * 8u);
        if (!SHOWN || any(of.xy != gFull) || gTick - of.z > 2u || !(abs(asfloat(had.y) - z) < 0.03 + 0.01 * z)) return false;
        light = unpack9(had.x) / max(factCamera(OFF_SHOWN).exposure, 1e-20);
    }
    float3 light_ = light;
    float had_ = float(world.Load(OFF_SUN + at * 4u) & 255u) / 255.0; // (the root of how much sun is there)
    if (facts.Load(60)) light_ -= asfloat(facts.Load3(64)) * (INV_PI * had_ * had_ * saturate(dot(face, asfloat(facts.Load3(48)))));
    return !(spotBright(max(light_, 0.0)) > SPOT_SHOWN);
}
bool closeHere(uint i, uint2 ray)
{
    uint kind = (ray.x >> 23) & 3u;
    if (!SHOWN || (ray.x & (KNOWN | OF_CELL)) || kind > 1u) return false;
    uint index = ray.x & 0x7fffffu, stuff = world.Load(stuffAt(index)), at;
    Outer outer;
    unpackOuter(world.Load(OFF_SUN + index * 4u), outer);
    if (!isClose(outer, stuff)) return false;
    if (kind == 1u)
    {
        uint4 g = world.Load4(OFF_FG + index * 16u);
        uint film = filmBy(g, stuff, world.Load(OFF_DYE + index * 4u));
        bool velvet = !isHair(stuff, gTick) && ((stuff >> 23) & 7u) == (gTick & 7u) && (stuff & STUFF_VELVET) != 0u && !film;
        bool personTop = !isHair(stuff, gTick) && (g.w >> 31) != 0u && !velvet;
        float own;
        planeAt(index, own);
        if (((personTop || film) ? topRough(g, 0u) : own) < 0.20) return false;
    }
    axes();
    seedFor(ray, 0x5ee80000u);
    float far, met = asfloat(world.Load(hitAt(i)) & 0x7fffffffu);
    float3 p = viewRay(uint2(index % gFull.x, index / gFull.x)) * asfloat(world.Load(OFF_FG + index * 16u)), light;
    if (!intoThem(p, unpackNormal(ray.y), rnd(), CLOSE, false, at, far) || (met > 0.0 && met < far) || !fromThem(at, light)) return false;
    // (Marked as the picture's: the hints are for all of a tile, and learn nothing from it.)
    world.Store2(foundAt(i), packFound(light, far, unpackNormal(world.Load(OFF_FG + at * 16u + 4u))) | uint2(0u, OF_PICTURE));
    return true;
}
// Whether the last picture shows what a mirror's ray met: its colour is known then, and
// nothing is left to do for it.
// A way of light that ends at something matte that the picture shows is done as well: from there it looks as it does from the camera, with all the light that it
// has, as fine as the picture and as clean ("remember_matte", rr_decode.hlsl). The light cache knows the same place by one number for a hand's breadth. Not what
// glows, which has ways of its own, nor what is as bright as a lamp. The ways of the cache's own cells as well: what bounces twice and more is clean then too, and so
// many less of them have to be worked out. One in four of them goes on as ever: the cache only keeps what is asked for, and has to know
// the place when the camera has turned away.
bool shownHere(uint i, uint2 ray, inout bool asks)
{
    uint dice = hash32(i ^ gTick * 0x9e3779b9u);
    bool mirror = ((ray.x >> 23) & 1u) != 0u; // (never one of a cell's)
    if (closeHere(i, ray)) return true;
    if (!SHOWN || (ray.x & KNOWN) || (!mirror && !(SHOWS_LIGHT && (dice & 3u)))) return false;
    if ((ray.x & OF_CELL) != 0u && innerOf(ray) == 1u) return false;
    Start s = startOfRay(ray);
    Hit h = loadHit(i, s, false);
    mirror = mirror && s.spread < 0.1;
    if (!h.kind || (!mirror && !(SHOWS_LIGHT && (dice & (innerOf(ray) == 1u ? 1u : 3u))))) return false;
    seedFor(ray, 0x5ee70000u);
    float3 light;
    uint head = headOf(world.Load(hitAt(i) + 8u));
    if (isWater(head)) return false; // (what the picture has on it is what the camera's own way there mirrors: "sea")
    [branch] if (!mirror)
    {
        if (glowing(head >> 22) || !shownThen(h.position, h.normal, true, light) || !gMatte || spotBright(light) > SPOT_SHOWN) return false;
        world.Store2(foundAt(i), packFound(light * gGlaze, h.t, h.normal));
        return true;
    }
    asks = true;
    if (!shownThen(h.position, h.normal, false, light)) return false;
    if (SIGNS && spotBright(light) > SPOT_ALONE)
    {
        // Bright things that only the picture knows, lamps above all: dull mirrors send some of their ways there from now on.
        uint number = head >> 22;
        spotSeen(h.position, h.normal, light, !glowing(number) || roomy(number), hash32(i ^ gTick * 0x9e3779b9u));
    }
    light *= gGlaze;
    world.Store2(foundAt(i), packFound(light, h.t, h.normal) | uint2(0u, OF_PICTURE));
    if (lum(light) * gCam.exposure > 4.0)
    {
        uint number = head >> 22, at = OFF_SHINES + ((number >> 5) & 15u) * 4u, bit = 1u << (number & 31u), old_;
        if (!(world.Load(at) & bit)) world.InterlockedOr(at, bit, old_);
    }
    return true;
}
// How many mirrors asked it, how many of them it had an answer for, and how many of light's ways.
void shownOf(bool asks, bool had)
{
    uint3 n = uint3(WaveActiveCountBits(asks), WaveActiveCountBits(asks && had), WaveActiveCountBits(!asks && had));
    if (!any(n) || !WaveIsFirstLane()) return;
    world.InterlockedAdd(OFF_CNT + 16u, n.x);
    world.InterlockedAdd(OFF_CNT + 20u, n.y);
    world.InterlockedAdd(OFF_SHOWN + 92u, n.z);
}
#endif
#ifdef SORTED
// The same on cards that put threads in order by themselves, over many more rays at once than a
// group has. Nothing of a ray is worked out before its thread has its place, so that none of it
// has to be carried there.
[shader("raygeneration")]
void shadeSorted()
{
    header();
    uint i = DispatchRaysIndex().x;
#ifdef HEAVY
    i = world.Load(heavyAt(i));
    if (i >= RAYS) return;
    dx::MaybeReorderThread(headOf(world.Load(hitAt(i) + 8u)) >> 22, 10u);
#else
    // By material, the sky apart. What is heavy goes to the list of the next pass.
    uint2 ray = world.Load2(rayAt(i));
    bool asks = false, had = shownHere(i, ray, asks), there = !(ray.x & KNOWN) && !had;
    shownOf(asks, had);
    uint4 met = there ? world.Load4(hitAt(i)) : 0u;
    uint head = met.x ? headOf(met.z) : 0u;
    bool later = there && forLater(ray, met, head);
    uint c = listed(OFF_RAYS + 32u, later);
    if (later) world.Store(heavyAt(c), i);
    if (later || !there) return;
    dx::MaybeReorderThread(met.x ? head >> 22 : 0x400u, 11u);
#endif
    header();
    bool leaf, goes, missed;
    colour(i, leaf, goes, missed);
    toDo(i, leaf, goes, missed);
    tellWrong();
}
#else
// A pack of the row in the order of a key below 64, so that what is alike runs side
// by side: each material finds its colour its own way, and a card that has to take
// them all by turns is slow. "gsOrder" says which of the pack each lane takes; the
// last key is for those that are not there.
#define NOT_HERE 63u
groupshared uint gsMany[64], gsStart[64], gsOrder[PACK];
void inOrder(uint lane, uint key)
{
    uint unused, to;
    if (lane < 64u) gsMany[lane] = 0u;
    GroupMemoryBarrierWithGroupSync();
    InterlockedAdd(gsMany[key], 1u, unused);
    GroupMemoryBarrierWithGroupSync();
    // One wave adds up for all, as many keys at a time as it has lanes, however many those are.
    if (WaveActiveAnyTrue(lane == 0u))
    {
        uint lanes = WaveActiveCountBits(true), own = WavePrefixCountBits(true), before = 0u;
        [loop] for (uint from = 0u; from < 64u; from += lanes)
        {
            uint k = from + own, many = k < 64u ? gsMany[k] : 0u, start = before + WavePrefixSum(many);
            before += WaveActiveSum(many);
            if (k < 64u) gsStart[k] = start;
        }
    }
    GroupMemoryBarrierWithGroupSync();
    InterlockedAdd(gsStart[key], 1u, to);
    gsOrder[to] = lane | (key == NOT_HERE ? 0x80000000u : 0u);
    GroupMemoryBarrierWithGroupSync();
}
[RootSignature(RS)]
[numthreads(PACK, 1, 1)]
#ifdef HEAVY
void shadeHeavy(uint3 group : SV_GroupID, uint lane : SV_GroupIndex)
#else
void shade(uint3 group : SV_GroupID, uint lane : SV_GroupIndex)
#endif
{
    header();
    uint first = (group.y * 256u + group.x) * PACK, i = first + lane, key = NOT_HERE;
    // By material; those that met nothing come after them all.
#ifdef HEAVY
    if (i < heavies())
    {
        uint4 met = world.Load4(hitAt(min(world.Load(heavyAt(i)), RAYS - 1u)));
        key = met.x ? (headOf(met.z) >> 22) % 62u : 62u;
    }
#else
    bool later = false, asks = false, had = false;
    uint2 ray = i < inRow() ? world.Load2(rayAt(i)) : KNOWN;
    if (!(ray.x & KNOWN)) had = shownHere(i, ray, asks);
    shownOf(asks, had);
    if (!(ray.x & KNOWN) && !had)
    {
        uint4 met = world.Load4(hitAt(i));
        uint head = met.x ? headOf(met.z) : 0u;
        later = forLater(ray, met, head);
        key = later ? NOT_HERE : met.x ? (head >> 22) % 62u : 62u;
    }
    uint c = listed(OFF_RAYS + 32u, later);
    if (later) world.Store(heavyAt(c), i);
#endif
    inOrder(lane, key);
    i = first + (gsOrder[lane] & 0xffffu);
    bool here = !(gsOrder[lane] >> 31), leaf = false, goes = false, missed = false;
#ifdef HEAVY
    if (here) i = world.Load(heavyAt(i));
    here = here && i < RAYS;
#endif
    if (here) colour(i, leaf, goes, missed);
    toDo(i, leaf, goes, missed);
    tellWrong();
}
#endif
void addTo(uint i, float3 light)
{
    uint at = foundAt(i);
    world.Store(at, pack9(unpack9(world.Load(at)) + light));
}
[RootSignature(RS)]
[numthreads(64, 1, 1)]
void leafSun(uint3 group : SV_GroupID, uint lane : SV_GroupIndex)
{
    header();
    uint k = rowOf(group, lane);
    if (k >= min(world.Load(OFF_RAYS + 16u), PIXELS)) return;
    uint i = world.Load(leafAt(k));
    if (i >= RAYS) return;
    Hit h = loadHit(i, startOfRay(world.Load2(rayAt(i))), false);
    if (sunny(h.position - h.normal * 0.012, asfloat(facts.Load3(48)))) addTo(i, unpack9(world.Load(hitAt(i) + 8u)) * gGlaze * panes());
    tellWrong();
}
// (The sorted one is put in order where each of its rays has met something: "lead". Few of them go on from there, and what
// they meet is of all materials there are.)
#ifdef SORTED
[shader("raygeneration")]
void goOnSorted()
{
    header();
    uint2 go = theseGo();
    uint k = go.y + DispatchRaysIndex().x, many = go.x;
#else
[RootSignature(RS)]
[numthreads(64, 1, 1)]
void goOn(uint3 group : SV_GroupID, uint lane : SV_GroupIndex)
{
    header();
    uint2 go = theseGo();
    uint k = go.y + rowOf(group, lane), many = go.x;
    if (go.y + rowOf(group, 0u) >= many) return;
#endif
    loadLamps();
    uint entry = k < many ? world.Load(goingAt(k)) : 0u, i = (entry & ~(GLOSSED | APART | LEAFY | 15u << FRONT_AT)) ^ GOES;
    if (i < RAYS)
    {
        uint2 ray = world.Load2(rayAt(i)), left = world.Load2(hitAt(i) + 8u);
        Start s = startOfRay(ray);
        Hit h = loadHit(i, s, false);
        axes();
        gSoft = SOFT_MIRROR;
        seedFor(ray, 0x60e50000u);
        gInner = innerOf(ray);
        if (entry & GLOSSED) { unpackGloss(left.x, -s.way); left.x = 0u; }
        gSunApart = (entry & APART) != 0u;
        uint frontBits = (entry >> FRONT_AT) & 15u;
        bool firstVehicle = (entry & LEAFY) != 0u && frontBits != 0u;
        gLeaf = (entry & LEAFY) != 0u && (!firstVehicle || frontBits == 15u);
        gSheet = noSheet();
        if (gLeaf) gSheet = sheetAs(leafThin()); else gSheet.front = 1.0 - float(firstVehicle ? frontBits - 1u : frontBits) / FRONT_STEPS;
        float away; float3 face;
        float3 more = lead(h, true, unpack9(left.y), unpack9(left.x) / max(gCam.exposure, 1e-20), h.position, s.way, 0.0, s.spread, away, face, firstVehicle) * gGlaze;
        if (all(isfinite(more))) addTo(i, more * gCam.exposure);
    }
    uint rays = WaveActiveSum(gRays), unused;
    if (rays && WaveIsFirstLane()) world.InterlockedAdd(OFF_CNT, rays, unused);
    tellWrong();
}

// For the log, while there is a reference: where the sums of this part of the picture are (0: there is none, and nobody counts).
uint partOf(uint2 pixel)
{
    if (world.Load(OFF_TRUTH + ((gTick ^ 1u) & 1u) * 32u + 16u) + 1u != gTick) return 0u;
    uint2 part = min(((pixel & ~7u) + 4u) * uint2(8u, 6u) / gFull, uint2(7u, 5u));
    return OFF_PARTS + (part.y * 8u + part.x) * PART_SIZE;
}
// (All of a wave together: most pixels of a dark place have less than one of these.)
float toldOf(float3 light) { return clamp(lum(light) * gCam.exposure, 0.0, 1e5); }
uint4 told32(float4 light) { return uint4(WaveActiveSum(light) * 32.0 + 0.5); }
// What the rays of a pixel found is taken in by two programs side by side, "settle" for its light and "settleGleam" for its mirrors: each has less to keep for a pixel than both
// together had, and a card has room for more pixels at a time.
struct Settled
{
    Place o;
    uint index, first, count, many, hinted; // where its rays are, how many; how many ways for its light that was to be; the hint those went by
    bool known, rest, without; // ("without": there was no room for its rays; then it rests, too)
    uint here;        // the hint that knows the place
    float z, sky, top, limit;
};
// What both begin with; "mirrors": for which of the two.
// (Those with rays for it come first, those that rest behind them, the sky last: "inTurn".)
Settled settled(inout uint3 id, uint lane, bool mirrors)
{
    Settled a = (Settled)0;
    uint index = id.y * gFull.x + id.x;
    float z = all(id.xy < gFull) ? asfloat(world.Load(OFF_FG + index * 16u)) : 0.0;
    bool known = z > 0.0 && z < FAR_FADE;
    // What the rays of these 64 went by: the spots "aim" chose of their two hints.
    tileSpots(id.xy >> 3, lane);
    uint row = known ? world.Load(OFF_THRU + index * 4u) : 0u, sent = row == NO_ROOM ? 0u : (row >> 24) & 15u;
    bool light = row != NO_ROOM && !(row & ROW_RESTS);
    uint who = inTurn(lane, !known ? 3u : mirrors ? (sent > (light ? 1u : 0u) ? 0u : 1u) : light ? 0u : sent ? 1u : 2u);
    id.xy = (id.xy & ~7u) + uint2(who & 7u, who >> 3);
    index = a.index = id.y * gFull.x + id.x;
    if (any(id.xy >= gFull)) return a;
    uint4 g = world.Load4(OFF_FG + index * 16u);
    z = a.z = asfloat(g.x); a.known = z > 0.0 && z < FAR_FADE;
    if (!a.known) return a;
    a.hinted = world.Load(OFF_HINTED + index * 4u); row = world.Load(OFF_THRU + index * 4u);
    a.o = place(id.xy, index, g, z);
    a.many = max(waysOf(a.o.s, id.xy), 1u); a.first = row & 0xffffffu; a.count = row == NO_ROOM ? 0u : (row >> 24) & 15u; a.without = row == NO_ROOM; a.rest = a.without || (row & ROW_RESTS);
    // What is known of the place: each pixel asks for itself, here or right
    // beside. The hint its rays went by is that of all its tile, and would
    // show as a square ("mix" asks the same).
    a.here = hintNear(a.o.s.p, unpackNormal(g.y), length(a.o.s.p), hash32(index ^ gTick * 0x9e3779b9u));
    a.sky = a.here != NO_HINT ? openThere(a.here) : 0.0;
    // A place that is known has a bound of its own on what one ray may bring:
    // a few times what usually comes. What that cuts is given back in "mix".
    // Until it is known how much that is nothing is cut, only counted.
    // (On people a dot shows most, where no other frames help: less is let through. With THROUGH no longer: it left their faces darker than what is
    // around them, and "skin" takes the dots off.)
    // (What a mirror's way finds has no such thing given back. It may bring as much as is known to come from where it goes, "hintFrom": a room by day had its window
    // in no dull mirror, by a few times what usually comes all was cut, and the wall across from it was half as light as it is and brown.)
    a.top = a.limit = CLAMP_MAX * gLevel / max(gCam.exposure, 1e-20);
    if (a.here != NO_HINT)
    {
        float3 unused_; float unused1_, unused2_;
        uint hv = world.Load(OFF_HINT + a.here * 16u + 8u);
        if (hintKnows(hv) >= HINT_LEAST)
        {
            a.limit = min(16.0 * a.top, HINT_BOUND * hintUsual(hv) * gLevel / max(gCam.exposure, 1e-20));
            if ((!mirrors && cutKnown(a.here, unused_, unused1_, unused2_)) || a.limit > a.top) a.top = a.limit;
        }
    }
    return a;
}
// Whether the tile's ways teach a hint in this frame. (All of a tile or none of it, or those that do not would wait for the others all the same.)
bool teaches(uint2 at) { return (hash32(((at.y >> 3) << 16 | (at.x >> 3)) ^ hash32(gTick * 0x9e3779b9u)) & 1u) != 0u; }
uint taughtBy(Settled a) { float3 its = unpackNormal(world.Load(OFF_FG + a.index * 16u + 4u)); return hintAt(a.o.s.p + gCam.position, its, hintSide(its, a.index * 0x85ebca77u + gTick), hintFar(length(a.o.s.p), a.index * 0x85ebca77u + gTick), true); }
// How often a mirror's own rays meet this spot (matching lobeWeight's met) and how much it gives.
float spotHitRate(uint which, float3 from, Lobe b, out float gives)
{
    gives = 0.0;
    Spot sp = spotFrom(which, from);
    if (!sp.there) return 0.0;
    float3 v = ballOf(sp, sp.to);
    float v2 = dot(v, v), d2 = dot(sp.to, sp.to);
    if (!(d2 > 1e-8) || !isfinite(v2)) return 0.0;
    if (!(v2 > SPOT_OUT)) { gives = sqrt(sp.worth); return 1.0; }
    float k2 = v2 / d2, wide = min(6.28318530718 * ballCone(v2) * k2 * sqrt(k2) / (sp.i.x * sp.i.y * sp.i.z), 6.28318530718);
    float3 l = sp.to * rsqrt(d2), off = b.r - l * dot(b.r, l);
    float away = length(off), near_ = dot(b.r, l) > 0.0 && away <= sqrt(wide * INV_PI) ? 1.0 : sqrt(wide * INV_PI) / max(away, 1e-6);
    float rate = wide * lobeChance(b, near_ >= 1.0 ? b.r : normalize(l + off * near_));
    gives = sqrt(sp.worth) * min(rate, 1.0) * saturate((1.0 - length(sp.face) - dot(sp.face, l)) * 8.0 + 0.2);
    if (!isfinite(gives)) gives = 0.0;
    return isfinite(rate) ? rate : 0.0;
}
// Its mirrors' part: what those of its ways found that went where it mirrors.
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void settleGleam(uint3 id : SV_DispatchThreadID, uint lane : SV_GroupIndex)
{
    header();
    if (gFull.x * gFull.y > PIXELS) return;
    Settled a = settled(id, lane, true);
    if (any(id.xy >= gFull)) return;
    world.Store(glitterAt(a.index) + 12u, 0u);
    // (Where one way does for both and nothing lies on top there is none.)
    if (!a.known || (a.o.one && !a.o.coatRay)) return;
    Pixel s = a.o.s, by = a.o.m;
    if (a.o.coatRay) by = a.o.c;
    axes();
    // What its mirror finds is for the pixels around too, and for them it counts as well that a way found nothing.
    float shown = shownShare(), outdoors = smoothstep(0.15, 0.4, a.sky), top = a.top, away = 0.0, ends = 0.0, alone = 0.0, coatAway = 0.0;
    bool isGrain = shown > 0.0 && grainy(a.o);
    uint4 shared_ = 0u;
    if (PAIRS)
    {
        if (!a.without && pairable(a.o))
            shared_ = uint4(uint(saturate(by.rough) * 255.0 + 0.5) << 24, 0u, 0u, (a.o.waits ? 0u : GLITTER_IS) | (a.o.turns ? GLITTER_TURN : 0u));
    }
    else if (!a.without && isGrain)
        shared_ = uint4(uint(saturate(by.rough) * 255.0 + 0.5) << 24, 0u, 0u, packEnd(by.n) | (a.o.waits ? 0u : GLITTER_IS) | (a.o.turns ? GLITTER_TURN : 0u));
    float3 gleam = 0.0; uint other = 0u;
    float2 brought = 0.0; // for the log: what they bring, and what the bound leaves of it ("OFF_PARTS")
    uint toSpots = 0u, part_ = partOf(id.xy), taught = !a.rest && teaches(id.xy) ? taughtBy(a) : NO_HINT;
    float rest = 0.0; // how much this pixel mirrors of what glows and stands on no list ("rest")
    [loop] for (uint k = 0; k < a.count; k++)
    {
        uint2 ray = world.Load2(rayAt(a.first + k)), found = world.Load2(foundAt(a.first + k));
        uint kind = (ray.x >> 23) & 3u, luck = hash32((a.index ^ gTick * 0x9e3779b9u) + k * 0x51ed270bu);
        if (!(kind & 1u)) { if (kind == 0u) alone = f16tof32(found.y & 32767u); continue; }
        Pixel m = a.o.m;
        if (kind == 3u) m = a.o.c;
        float3 d = unpackNormal(ray.y), came = unpack9(found.x) / max(gCam.exposure, 1e-20); // (what is mirrored has its own haze: "hazed")
        float dist = f16tof32(found.y & 32767u), left = 1.0, room = 0.0;
        // How much of it is left for the hints to learn: what glows has ways of its own ("metOne").
        MetOne met = (MetOne)0;
        if (SIGNS && a.hinted) met = metOne(true, a.hinted >> 18, s.from, s.n, d);
        if (met.share > 0.0)
        {
            float lobe_, even_ = max(dot(d, s.n), 0.0) * INV_PI;
            if (a.o.one) { counts(s, d, true, lobe_); even_ = 0.5 * (even_ + lobe_); }
            left = spotLeft(met, hintedChance(a.hinted, d, s.n, even_));
            room = (1.0 - left) * spotSpare(met);
        }
        // Some of a mirror's went to what glows too.
        float3 crowd = 0.0;
        float its_ = 1.0, own = 1.0, spare_ = a.here != NO_HINT ? 2.0 * hintFrom(a.here, d) : 0.0, there = 0.0;
        uint which = TILE_SHOWN, its = NO_SPOT;
        bool isDull = false;
        Lobe lobe_ = (Lobe)0;
        if (SIGNS && (kind == 3u || !s.person))
        {
            // (Next to each other all ways of a smooth one find the lamp that stands in it: it is as bright there as it is.)
            if (!dull_(m)) { if (found.y & OF_PICTURE) spare_ = max(spare_, min(lum(came), (kind == 3u ? 8.0 : 32.0) * top)); }
            else
            {
                isDull = true;
                lobe_ = lobeOf(m);
                [branch] if (shown > 0.0)
                {
                    there = shownMet(s.from, d, which);
                    float mirrors_ = (1.0 - shown) * lobeChance(lobe_, d), all1 = mirrors_ + there;
                    if (all1 > 0.0) { own = saturate(mirrors_ / all1); its_ = own / (1.0 - shown); }
                    [branch] if (which < TILE_SHOWN)
                    {
                        toSpots++;
                        spare_ = max(spare_, shownSpare(which, s.from, lobe_, own));
                        uint spotIdx = gsShown[which] >> 26;
                        if (taught != NO_HINT && spotIdx < SHOWN_OWN) spotTold(gsSpotHint[spotIdx / NEAR_SHOWN], NEAR_SPOTS + spotIdx % NEAR_SHOWN, came, luck);
                    }
                }
                else which = TILE_SHOWN;
                its = dist < 5000.0 ? spotMet((found.y & OF_PICTURE) != 0u, s.from + d * dist, endFace(found.y >> 16), came) : NO_SPOT;
                if (its != NO_SPOT)
                {
                    world.Store(ownAt(a.index), (its & SHOWN_NONE) | gTick << 16);
                    if (taught != NO_HINT && a.hinted && (which == TILE_SHOWN || (gsShown[which] >> 26) == SHOWN_OWN)) spotMissed(a.hinted >> 18, true, its);
                }
                [branch] if (!(found.y & OF_PICTURE) && dist < 5000.0 && lum(came) * its_ > 4.0 * (top + room + spare_)) spare_ = max(spare_, lobeFound(s.from + d * dist, endFace(found.y >> 16), s.from, lobe_));
            }
        }
        if (shared_.w && (isDull || (PAIRS && dull_(m))) && kind == (a.o.coatRay ? 3u : 1u) && (kind == 3u || !((ray.x >> 25) & 3u)))
        {
            // (It counts for one of five in glitter, or full 4x HDR headroom in Point 9a pairs unless redirected to OFF_REST.)
            float3 light_ = hazed(d, dist, came, outdoors), all2 = light_;
            bool toCrowd = false;
            if (SIGNS && isDull && (!PAIRS || isGrain))
            {
                // (A sign that has just come nearer or gone farther away has another name, and until that is on the list, what the ways to the old one find is the old one's: as
                // somebody else's it was there twice, by formula and as found.)
                if (GLINTS && its != NO_SPOT && which < TILE_SHOWN && shownPlace(its) == TILE_SHOWN && world.Load(spotAt(shownWhich(gsShown[which])) + 4u) != gTick) its = shownWhich(gsShown[which]);
                if (GLINTS)
                {
                    if (its == NO_SPOT) toCrowd = which == TILE_SHOWN && !(spotBright(came) > SPOT_LEAST);
                    else if (shownPlace(its) == TILE_SHOWN)
                    {
                        float spotGives = 0.0;
                        if (spotHitRate(its, s.from, lobe_, spotGives) < 0.05) toCrowd = !comesIn(its, s.from, wideLobe(s.from, m.n, m.rough));
                        else if (isfinite(spotGives)) spare_ = max(spare_, SPOT_BOUND * spotGives * gLevel / max(gCam.exposure, 1e-20));
                    }
                }
            }
            float recBound = (!PAIRS || toCrowd) ? GLITTER_BOUND : 4.0;
            light_ *= min(1.0, recBound * (top + room + spare_) / max(lum(light_) * its_, 1e-20));
            // (What glows and is on no list goes to all of the tile, and so does what the bound takes. Not of what is on the list: that light is there whole, by formula.
            // Nor of what is about to be on it: the tile has that in a frame or two, and what a sign gave until then stayed for seconds, twice as bright a road.)
            if (toCrowd)
            {
                if (its != NO_SPOT && which == TILE_SHOWN) light_ = 0.0;
                crowd = (all2 - light_) * its_;
            }
            if (SIGNS && isDull && (!PAIRS || isGrain))
            {
                rest = lobe_.alpha * lobe_.alpha * lobe_.seen;
                [branch] if (any(crowd > 0.0))
                {
                    float3 all4 = crowd * (shadowing(m, d) * gCam.exposure / gLevel);
                    uint at = restAt(id.xy >> 3, gFull.x, gTick & 1u);
                    // (A headlight that comes towards one is 160,000 times as bright as the road and more. At 65,536 at the most, the near road before a car had half of its light.)
                    if (all(isfinite(all4))) { uint3 v = min(uint3(clamp(all4, 0.0, REST_BRIGHT) * REST_FINE + float(luck >> 8) * 5.9604645e-8), 67108863u); world.InterlockedAdd(at, v.x); world.InterlockedAdd(at + 4u, v.y); world.InterlockedAdd(at + 8u, v.z); }
                }
            }
            uint way_ = packNormal(d);
            shared_.x |= ((way_ >> 4) & 4095u) | (way_ >> 20) << 12;
            shared_.y = all(isfinite(light_)) ? pack9(light_ * gCam.exposure) : 0u;
            // It is known by the spot that it met, if the tile asks for that, and else by the one that ways there were for the most likely. (Always by the latter,
            // what stands before each other changed its name as often as the tile asked for the one more than for the other: "glints" kept the light of a name for
            // the frames in which the ways brought it as nobody's. The red hand of a signal, whose face and sides are three spots, was twice as bright in wet ground.)
            uint of_ = its == NO_SPOT ? TILE_SHOWN : shownPlace(its);
            bool met_ = of_ < TILE_SHOWN || (toCrowd && its != NO_SPOT && which == TILE_SHOWN);
            if (of_ == TILE_SHOWN) of_ = which;
            shared_.z = f32tof16(min(dist, 60000.0));
            if (PAIRS) shared_.w |= (found.y >> 16) & 65535u;
            if (SIGNS && isDull && there > 0.0 && of_ < TILE_SHOWN)
            {
                shared_.z |= uint(clamp((log2(there / shownChance(gsShown[of_])) + 4.0) * 1900.0, 0.0, 65535.0)) << 16;
                shared_.w |= shownWhich(gsShown[of_]) << 16 | GLITTER_SPOT;
            }
            if (SIGNS && isDull && met_) shared_.w |= shownWhich(its) << 16 | GLITTER_MET;
        }
        if (taught != NO_HINT && kind == 1u)
        {
            if (!(found.y & OF_PICTURE))
            {
                if (SIGNS && a.hinted && met.chance == 0.0 && dist < 5000.0) spotMissed(a.hinted >> 18, false, spotMet(false, s.from + d * dist, endFace(found.y >> 16), came));
                teach(taught, d, came * min(left, own), luck);
            }
            if (dist > 5000.0)
            {
                uint old_;
                world.InterlockedAdd(OFF_HINT + taught * 16u + 12u, 1u, old_);
                if (goesUp(hintBin(d))) world.InterlockedAdd(OFF_HINT_UP + taught * 8u, 1u, old_);
            }
        }
        float3 all1 = hazed(d, dist, came, outdoors) * (shadowing(m, d) * its_), shone = bounded(all1 - crowd * shadowing(m, d), 4.0 * (top + room + spare_));
        if (kind == 1u) { gleam += shone; away += 1.0 / max(dist, 1e-3); ends += 1.0; }
        else { other = pack9(shone * gCam.exposure); coatAway = dist; }
        if (part_) brought += float2(toldOf(all1), toldOf(shone));
    }
    if (shared_.w) world.Store4(glitterAt(a.index), shared_);
    rest = WaveActiveSum(isfinite(rest) ? rest * 1048576.0 : 0.0);
    if (rest > 0.0 && WaveIsFirstLane()) world.InterlockedAdd(restAt(id.xy >> 3, gFull.x, gTick & 1u) + 12u, uint(rest));
    toSpots = WaveActiveSum(toSpots);
    if (toSpots && WaveIsFirstLane()) world.InterlockedAdd(OFF_CNT + 28u, toSpots);
    if (part_)
    {
        uint4 all4 = told32(float4(brought, 0.0, 0.0) / float(a.many));
        if (WaveIsFirstLane()) { world.InterlockedAdd(part_ + 20u, all4.x); world.InterlockedAdd(part_ + 24u, all4.y); }
    }
    // How near, not how far, is what may be averaged: of two ways one of which ends in the sky, half
    // of ten kilometres was made, and what is mirrored two metres away was taken for the sky.
    // (Where its mirror sent no ray, having gone into the surface, that of its light has to do.)
    away = away > 0.0 ? ends / away : alone;
    // Without a ray: about what comes to the place, as for its light, not black.
    if (a.without)
    {
        uint level_; float size_ = cellSize(length(s.p), level_);
        Lit q = cellLight(cellSeen(s.p + gCam.position, s.n, size_, level_));
        if (q.known)
        {
            gleam = q.rest * (INV_PI * float(a.many) * whole(a.o.m.rough, a.o.m.nv));
            if (a.o.coatRay) other = pack9(q.rest * (INV_PI * gCam.exposure * whole(a.o.c.rough, a.o.c.nv)));
        }
    }
    if (!a.o.one) world.Store2(OFF_GLOW + a.index * 8u, packHalf4(gleam * (gCam.exposure / float(a.many)), a.o.farOfTop ? coatAway : away));
    if (a.o.coatRay) world.Store(otherAt(a.index), other);
}
// Its light's part, with what one way did for both, and what comes through from behind.
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void settle(uint3 id : SV_DispatchThreadID, uint lane : SV_GroupIndex)
{
    header();
    if (gFull.x * gFull.y > PIXELS) return;
    Settled a = settled(id, lane, false);
    if (all(id.xy == 0u))
    {
        MARK(3u)
        world.Store(OFF_PATH + 400u, gTick);
        world.Store(OFF_SLOT + 1032u + 4u * (gTick & 1u), gTick);
        uint unused;
        world.InterlockedAdd(OFF_CNT, inRow(), unused);
    }
    if (any(id.xy >= gFull)) return;
    uint side = gTick & 1u, index = a.index, here = a.here, many = a.many, hinted = a.hinted;
    if (!a.known) { world.Store(pathAt(index, side) + 12u, 0u); return; }
    Place o = a.o;
    Pixel s = o.s;
    float z = a.z, top = a.top, away = 0.0, ends = 0.0, coatAway = 0.0;
    float3 light = 0, gleam = 0, other = 0, leans = 0; // ("leans": which way people's light comes from, for "skin")
    axes();
    float outdoors = smoothstep(0.15, 0.4, a.sky);
    float3 shaded = lerp(1.0, SHADE, smoothstep(0.03, 0.12, a.sky) * daylight()), covered = cover(id.xy, s.p + gCam.position, z);
    shaded *= covered;
    if (all((id.xy & 15u) == 7u)) { uint unused; world.InterlockedAdd(OFF_COVER + 88u, uint(lum(covered) * 4096.0 + 0.5), unused); world.InterlockedAdd(OFF_COVER + 92u, 1u, unused); }
    gSeed = hash32(index + 0x2f6b2c1du) ^ hash32(gTick >> 10u); gDimension = 16u;
    float tried = 0.0, sentFar = 0.0;
    float3 cut = 0.0, lean = 0.0; float stays = 0.0; // ("teachCut")
    // (What is kept of them as it will lie in memory: this holds as much at once as the card has room for.)
    float3 sentWay = s.n; uint sentLight = 0u, sentFace = packEnd(-s.n);
    uint taught = !a.rest && teaches(id.xy) ? taughtBy(a) : NO_HINT;
    if (taught != NO_HINT && world.Load(OFF_HINT + taught * 16u + 4u) != gTick)
    {
        world.Store(OFF_HINT + taught * 16u + 4u, gTick);
        if (SIGNS)
        {
            // (For "signsNear", and by how the place mirrors which it keeps for that.)
            world.Store3(nearAt(taught), asuint(s.p + gCam.position));
            if (o.coatRay) world.Store(nearAt(taught) + 20u, packEnd(o.c.n) | f32tof16(o.c.rough) << 16);
            else if (!s.person && !(o.one && o.coat)) world.Store(nearAt(taught) + 20u, packEnd(o.m.n) | f32tof16(o.m.rough) << 16);
        }
    }
    // (On people a dot shows most, where no other frames help: less is let through. With THROUGH no longer: it left their faces darker than what is
    // around them, and "skin" takes the dots off.)
    float least = s.person && !THROUGH ? 0.4 : 1.0, spare = 0.0, wider = 1.0;
    uint toSpots = 0u, part_ = partOf(id.xy);
    bool behind = false; // whether "other" is what comes through from behind
    float2 brought = 0.0; float4 steps = 0.0; // for the log: what one way for both brings its mirror, and what the bound leaves of it; what comes for the light ("OFF_PARTS", 8 to 10)
    MetOne met = (MetOne)0;
    // (One that rests has sent none, but the bound on the way it keeps goes by what glows there all the same: the first round is for all.)
    [loop] for (uint k = 0; k < max(a.count, 1u); k++)
    {
        uint2 ray = 0u;
        if (k < a.count) ray = world.Load2(rayAt(a.first + k));
        uint kind = (ray.x >> 23) & 3u;
        float3 d = unpackNormal(ray.y);
        // Some of the ways went to what glows: how likely that was for each of them, whether it did or not. The hints
        // learn only what is left of the light then, or both would send their ways to the same.
        if (SIGNS && hinted && (k == 0u || kind == 0u))
        {
            met = metOne(true, hinted >> 18, o.around, s.n, d);
            spare = spotSpare(met); wider = 1.0 / (1.0 - met.share); // (the others are fewer then, each for more)
        }
        if (k >= a.count) break;
        uint2 found = world.Load2(foundAt(a.first + k));
        float dist = f16tof32(found.y & 32767u);
        if (kind & 1u) { if (kind == 3u) coatAway = dist; continue; }
        float3 came = aired(s.from, d, dist, unpack9(found.x) / max(gCam.exposure, 1e-20), outdoors);
        // Under low plants it is dark: the bare ground there is not. (Its bound comes below: what usually comes from before says nothing of that.)
        if (kind == 2u)
        {
            other = came * covered * (o.plant && z < 150.0 ? saturate(dist / 0.6) : 1.0); behind = all(isfinite(other)) && all(other >= 0.0);
            if (!behind) other = 0.0;
            continue;
        }
        // (Not from the picture: a lamp's own glass is in that, and the ways of light that
        // the hints are for have it from the lamp.)
        float lobe, left = 1.0, room = 0.0, even = max(dot(d, s.n), 0.0) * INV_PI;
        float2 part = counts(s, d, o.one, lobe);
        float chance = hintedChance(hinted, d, s.n, o.one ? 0.5 * (even + lobe) : even);
        uint luck = hash32((index ^ gTick * 0x9e3779b9u) + k * 0x51ed270bu);
        if (met.share > 0.0)
        {
            left = spotLeft(met, chance); room = (1.0 - left) * spare; chance = spotMixed(met, chance);
            if (met.chance > 0.0)
            {
                toSpots++;
                if (taught != NO_HINT) spotTold(hinted >> 18, met.which, came, luck);
                // (As many of them as the others would have sent there.)
                if (float(luck >> 16) >= left * 65536.0) left = -1.0;
            }
        }
        if (taught != NO_HINT)
        {
            if (SIGNS && hinted && !(found.y & OF_PICTURE) && met.chance == 0.0 && dist < 5000.0)
            {
                uint its = spotMet(false, o.around + d * dist, endFace(found.y >> 16), came);
                spotMissed(hinted >> 18, false, its);
                if (o.one && !o.coat && !s.person) spotMissed(hinted >> 18, true, its); // (half of them are its mirror's: see "TWO_FROM")
            }
            if (left >= 0.0 && !(found.y & OF_PICTURE)) teach(taught, d, came * min(left, 1.0), luck);
            if (left >= 0.0 && dist > 5000.0)
            {
                uint old_;
                world.InterlockedAdd(OFF_HINT + taught * 16u + 12u, 1u, old_);
                if (goesUp(hintBin(d))) world.InterlockedAdd(OFF_HINT_UP + taught * 8u, 1u, old_);
            }
        }
        // All that the shade outdoors gets can count for less than it is, and what is under cover does.
        came *= shaded;
        float weight = part.x / max(chance, 1e-20), shiny = part.y / max(chance, 1e-20);
        if (!(part.x > 0.0)) continue;
        float3 seen = bounded(came * weight, least * top * wider + room);
        if (all(isfinite(came * weight)))
        {
            float3 off = max(came * weight - bounded(came * weight, least * a.limit * wider + room), 0.0);
            cut += off; lean += d * lum(off); stays += lum(off) * saturate(1.0 - lum(off) / max(lum(came * weight), 1e-20));
        }
        float value = lum(came) > 0.0 && weight > 0.0 ? lum(seen) / lum(came * weight) : 0.0; // what the bound left of it
        light += seen;
        if (s.person) leans += d * (lum(came) * value / max(PI * chance, 0.1));
        if (part_) steps += float4(toldOf(came * weight), dist > 5000.0 ? toldOf(came * weight) : 0.0, toldOf(seen), 0.0);
        if (o.one)
        {
            float spare_ = here != NO_HINT ? 2.0 * hintFrom(here, d) : 0.0;
            float keepTop = max(CLAMP_MAX * gLevel / max(gCam.exposure, 1e-20), top);
            float3 shone = bounded(came * shiny * value, 4.0 * (keepTop * wider + room + spare_ * shiny));
            gleam += shone; away += 1.0 / max(dist, 1e-3); ends += 1.0; // ("mix" gives back what is cut for both)
            if (part_) brought += float2(toldOf(came * shiny), toldOf(shone));
        }
        if (o.keep && value > 0.0)
        {
            float3 whole_ = came * value;
            float its = worth(whole_, part) / chance;
            tried += its;
            if (rnd() * tried < its)
            {
                sentWay = d; sentFar = dist; sentLight = pack9(whole_ * gCam.exposure); sentFace = found.y >> 16;
                // Its end as seen from the surface itself, not from where the ray began.
                if (dist < 5000.0) { float3 to = s.from + d * dist - s.p; sentFar = max(length(to), 1e-3); sentWay = to / sentFar; }
            }
        }
    }
    if (taught != NO_HINT && here != NO_HINT) teachCut(here, cut, lum(light), lean, stays, s.n, many, hash32(index ^ gTick * 0x85ebca77u));
    toSpots = WaveActiveSum(toSpots);
    if (toSpots && WaveIsFirstLane()) world.InterlockedAdd(OFF_CNT + 28u, toSpots);
    if (part_)
    {
        uint4 all4 = told32(float4(brought, 0.0, 0.0) / float(many)), its4 = told32(steps / float(many));
        if (WaveIsFirstLane())
        {
            world.InterlockedAdd(part_ + 20u, all4.x); world.InterlockedAdd(part_ + 24u, all4.y);
            world.InterlockedAdd(part_ + 32u, its4.x); world.InterlockedAdd(part_ + 36u, its4.y); world.InterlockedAdd(part_ + 40u, its4.z);
        }
    }
    // What comes through from behind may be as much as comes there to the pixels around: a curtain in a dark room has the day behind it, thousands of times the light
    // of the room. By the bound of the picture alone, a hundred times as bright as that is, the curtain had half of its light, the parts with the most lost the most,
    // and nothing was left of the window's bars in it. (A single one that found something stays a dot, and goes by that bound.)
    float its_ = behind ? lum(other) : 0.0, beside_ = WaveActiveSum(its_) - its_, others_ = float(WaveActiveCountBits(behind)) - 1.0;
    if (behind) other = bounded(other, max(CLAMP_MAX * gLevel / max(gCam.exposure, 1e-20), others_ > 0.0 ? BEHIND_BOUND * beside_ / others_ : 0.0));
    light /= float(many); gleam /= float(many); away = away > 0.0 ? ends / away : 0.0; // (as in "settleGleam")
    // The way it had in the last frame, where that still counts.
    float3 way = s.n, had = 0.0, face = -s.n;
    float far = 0.0, stands = 0.0, age = 0.0;
    gDimension = 0u; // (as "aim" had it)
    bool past = o.keep && recallPath(s, way, far, face, had, stands, age), rest = a.rest;
    // Without a ray nor a past: what the cells there know, not black.
    bool lost = a.without && !past;
    if (lost)
    {
        uint level; float size = cellSize(length(s.p), level);
        Lit q = cellLight(cellSeen(s.p + gCam.position, s.n, size, level));
        if (q.known) { light = q.rest * INV_PI * shaded; if (o.one) gleam = q.rest * (INV_PI * whole(s.rough, s.nv)); }
    }
    if (rest && o.one) away = far;
    if (o.keep)
    {
        float lobe, parts = rest ? 0.0 : float(many);
        bool fresh = true;
        if (past)
        {
            age = min(age, PATH_TURNS);
            float2 part = counts(s, way, o.one, lobe);
            float had_ = 0.0;
            if (stands > 0.0 && dot(way, s.g) > 0.0 && part.x > 0.0)
            {
                float keepTop = max(CLAMP_MAX * gLevel / max(gCam.exposure, 1e-20), top);
                stands = min(stands, 2.0 * (keepTop * wider + spare) / max(worth(had, part), 1e-20));
                had_ = age * stands * worth(had, part);
            }
            parts += age;
            tried += had_;
            if (had_ > 0.0 && rnd() * tried < had_) { sentWay = way; sentFar = far; sentLight = pack9(had * gCam.exposure); sentFace = packEnd(face); fresh = false; }
        }
        float aim_ = worth(unpack9(sentLight) / max(gCam.exposure, 1e-20), counts(s, sentWay, o.one, lobe)), stand = aim_ > 0.0 && parts > 0.0 ? tried / (parts * aim_) : 0.0;
        if (!isfinite(stand)) stand = 0.0;
        uint n = packNormal(s.n);
        world.Store4(pathAt(index, side), uint4(packNormal(sentWay), sentLight, f32tof16(sentFar) | (f32tof16(min(stand, 60000.0)) << 16),
            f32tof16(z) | (((n >> 11) & 31u) << 16) | (((n >> 27) & 31u) << 21) | (clamp(uint(parts + 0.5), 1u, 63u) << 26)));
        world.Store(endAt(index, side), sentFace | (fresh ? 0x10000u : 0u) | (here + 1u) << 17);
        // (Nothing was looked for: no way is kept, not one that found it dark.)
        if (lost) world.Store(pathAt(index, side) + 12u, 0u);
        if (rest && o.one && !lost) gleam = 0.0;
    }
    else
    {
        // People keep no way, but in its place how much more of this light comes to what faces it than to the place as it lies: across its normal, as "skin" wants it.
        // (Hair knows no such slope.) And how much hair lies near, for "skin" as well.
        leans = (leans - s.n * dot(leans, s.n)) * (gCam.exposure / float(many));
        uint3 h = s.hair || !all(isfinite(leans)) ? 0u : f32tof16(clamp(leans, -60000.0, 60000.0)); // (both signs: not packHalf4)
        world.Store4(pathAt(index, side), uint4(h.x | h.y << 16, h.z | f32tof16(s.hair ? 1.0 : hairNear(id.xy, z)) << 16, 0u, 0u));
        world.Store(endAt(index, side), (here + 1u) << 17);
    }
    // What was found just now, should the way chosen be blocked, and for "evenFind": its last part says whether anything was.
    world.Store2(heldAt(index, side), packHalf4(light * gCam.exposure, rest || s.person || !all(isfinite(light)) ? 0.0 : 1.0));
    if (o.one) world.Store2(OFF_GLOW + index * 8u, packHalf4(gleam * gCam.exposure, o.farOfTop ? coatAway : away));
    if (!o.coatRay) world.Store(otherAt(index), pack9(other * gCam.exposure));
}

// ------------------------------------------------------- "light" in four steps
//  - choose: of the lamps a few for each pixel;
//  - look: whether anything stands before them, nothing else;
//  - ways: of the ways kept around a pixel one, and whether it sees where that ends;
//  - mix: what they give, and all the light put together.
// The first two need nothing of what the frame's rays find, so they run beside those: the card has little to do while the last of the long ways are gone. What they
// know lies at OFF_ASKS. "ways" has the place of the rays, which are done with by then: for each pixel the way; how far it goes; its light times what it stands for;
// CHOICE_ bits.
#define CHOICE_WAY 1u        // there is one
#define CHOICE_LOOK 2u       // it had to be looked at again
#define CHOICE_LOST 4u       // it is this pixel's own
#define CHOICE_OPEN 8u       // and nothing stands before it
uint choiceAt(uint index) { return OFF_RAYS + 64u + index * 16u; }
uint slots()
{
    // As many as there is room for. (written so: other ways cost 0.3 ms)
    uint n = clamp(picks, 2u, 4u), all_ = 8u * (gFull.x * gFull.y);
    return n * all_ > PIXELS * ASKS_SIZE ? (n == 4u && 3u * all_ <= PIXELS * ASKS_SIZE ? 3u : 2u) : n;
}
uint lampsAt(uint index) { return OFF_ASKS + index * 8u * slots(); }
// Which lamp it is (8 bits), LAMP_HIDDEN if "look" found something before it, and above that for how much it stands: a float above 0, without its last 9 bits.
// 0: none is asked.
#define LAMP_HIDDEN 0x100u
uint packLamp(uint i, float w) { return i | (asuint(clamp(w, 1e-30, 1e30)) & 0x7ffffe00u); }
// It is seen through glass: "look" writes its word anew, bit 31, what the glass leaves of its red, green and blue (4 bits each), and for how much it stands from 1/4 on,
// 5 bits of the exponent and 6 more.
#define LAMP_GLAZED 0x80000000u
uint packGlazed(uint v, uint3 left)
{
    return LAMP_GLAZED | left.z << 27 | left.y << 23 | left.x << 19 | (clamp(((v & 0x7ffffe00u) + 0x10000u) >> 17, 0x1f40u, 0x273fu) - 0x1f40u) << 8 | (v & 255u);
}
float lampWeight(uint v) { return asfloat(v & LAMP_GLAZED ? (((v >> 8) & 2047u) + 0x1f40u) << 17 : v & 0x7ffffe00u); }
bool lampHidden(uint v) { return (v & (LAMP_GLAZED | LAMP_HIDDEN)) == LAMP_HIDDEN; }
float3 lampLeft(uint v) { return v & LAMP_GLAZED ? float3((v >> 19) & 15u, (v >> 23) & 15u, (v >> 27) & 15u) / 15.0 : 1.0; }
uint evenPart(uint index) { return choiceAt(index); } // of a pixel's light what has bounced ("mix"): the choices are done with
// The spot on a lamp that a pixel looks at, for its shadow's edge.
float2 spotFor(uint index, uint slot)
{
    gSeed = hash32(index * 0x9e3779b1u + slot * 0x3c6ef372u + 0x51075107u) ^ hash32(gTick >> 10u);
    gDimension = 0u;
    return rnd2();
}
uint lampTurns(Pixel s)
{
    return s.person && s.z < 14.0 ? min(picks * 2u, 4u) : min(picks, slots());
}
// Where the i-th pixel is whose way this one may take. The same step for all of a tile: they read what lies together, and none
// of the ways beside is taken by many of them at once.
int2 besideOf(uint2 id, uint i)
{
    uint h_ = hash32(((id.y >> 3) << 16 | (id.x >> 3)) ^ hash32(gTick * 0x9e3779b9u + i * 0x632be5abu)), h2_ = hash32(h_);
    float a = 6.28318530718 * (float(h_ >> 8) * 0x1p-24), r = lerp(2.5, 30.0, float(h2_ >> 8) * 0x1p-24) * float(gFull.y) / 1080.0;
    return int2(id) + int2(round(float2(cos(a), sin(a)) * r));
}
// The way kept for this pixel, or one of a few around it, as the light and the
// mirror of the surface. Each stands for as much as it would be found from all
// the places it could have come from. Whether the end of the way is seen from the others among those is not known here:
// "others" says how much of it counts on each of them (8 bits each), and "ways" takes out what does not see it.
uint chooseWay(uint2 id, uint index, Place o, float top, out float3 way, out float far, out float3 light, out uint others)
{
    others = 0u;
    Pixel s = o.s;
    uint side = gTick & 1u;
    uint4 v = world.Load4(pathAt(index, side));
    uint end = world.Load(endAt(index, side)), here = (end >> 17) - 1u;
    if (here < HINTS) { uint hv = world.Load(OFF_HINT + here * 16u + 8u); if (hintKnows(hv) >= HINT_LEAST) top = max(top, min(16.0 * top, HINT_BOUND * hintUsual(hv) * gLevel / max(gCam.exposure, 1e-20))); }
    light = 0.0;
    way = unpackNormal(v.x);
    float3 had = unpack9(v.y) / max(gCam.exposure, 1e-20);
    float stands = f16tof32(v.z >> 16), own = float(v.w >> 26), lobe;
    far = f16tof32(v.z & 65535u);
    float2 part = counts(s, way, o.one, lobe);
    float sum = own * stands * worth(had, part);
    if (!(sum > 0.0) || !isfinite(sum)) sum = 0.0;
    bool sure = (end & 0x10000u) != 0u;
    int from = -1;
    float3 at[SHARED], n[SHARED];
    float many[SHARED];
    uint i;
    [unroll] for (i = 0; i < SHARED; i++) { at[i] = 0.0; n[i] = 0.0; many[i] = 0.0; }
    float minDot = o.one && s.rough < 0.6 ? 0.96 : 0.5;
    [loop] for (i = 0; i < SHARED; i++)
    {
        int2 q = besideOf(id, i);
        if (any(q < 0) || any(q >= int2(gFull))) continue;
        uint j = uint(q.y) * gFull.x + uint(q.x);
        uint4 w = world.Load4(pathAt(j, side));
        uint tries = w.w >> 26;
        if (tries == 0u) continue;
        uint2 f = world.Load2(OFF_FG + j * 16u);
        float3 p = viewRay(uint2(q)) * asfloat(f.x), m = unpackNormal(f.y);
        float rough_;
        // Only surfaces that lie on the same geometric plane and face about the same.
        if (dot(planeAt(j, rough_), s.g) < 0.88 || dot(m, s.n) < minDot || abs(dot(p - s.p, s.g)) > 0.01 + 0.006 * s.z) continue;
        at[i] = p; n[i] = m; many[i] = float(tries);
        float stand = f16tof32(w.z >> 16), length_ = f16tof32(w.z & 65535u);
        if (!(stand > 0.0)) continue;
        float3 d = unpackNormal(w.x), light_ = unpack9(w.y) / max(gCam.exposure, 1e-20);
        if (length_ < 5000.0)
        {
            // (many: 0 where it can't be seen as from there: it had no part in this)
            float3 to = p + d * length_ - s.p;
            float r2 = dot(to, to);
            stand *= bent(d, length_, to, r2, endFace(world.Load(endAt(j, side))));
            if (!(stand > 0.0)) { many[i] = 0.0; continue; }
            d = to * rsqrt(max(r2, 1e-10)); length_ = sqrt(r2);
        }
        float2 c = counts(s, d, o.one, lobe);
        if (!(dot(d, s.g) > 0.0)) continue;
        stand = min(stand, 2.0 * top / max(worth(light_, c), 1e-20));
        float value = many[i] * stand * worth(light_, c);
        if (!(value > 0.0) || !isfinite(value)) continue;
        sum += value;
        if (rnd() * sum < value) { way = d; far = length_; had = light_; part = c; from = int(i); }
    }
    float aim_ = worth(had, part);
    if (!(sum > 0.0) || !(aim_ > 0.0)) return 0u;
    // How likely each of them is to have found it.
    bool sky = far > 5000.0;
    float3 end_ = s.p + way * far;
    float mine = max(dot(way, s.n), 0.0), whole_ = own * mine, its = mine;
    float theirs[SHARED];
    [loop] for (i = 0; i < SHARED; i++)
    {
        theirs[i] = 0.0;
        if (!(many[i] > 0.0)) continue;
        float3 to = sky ? way : normalize(end_ - at[i]);
        float c = max(dot(to, n[i]), 0.0);
        whole_ += many[i] * c;
        if (int(i) == from) its = c; else theirs[i] = many[i] * c;
    }
    float stand = sum / aim_ * its / max(whole_, 1e-6);
    if (!(stand > 0.0) || !isfinite(stand)) return 0u;
    light = had * stand;
    [unroll] for (i = 0; i < SHARED; i++) others |= uint(saturate(theirs[i] / max(whole_, 1e-6)) * 255.0 + 0.5) << (8u * i);
    // (Its own way that was open when it was looked at is taken for open in the next frame: a picture later nobody can say what came between.)
    bool rests = TRIES(256u) && from < 0 && ((id.x + id.y + gTick) & 1u);
    return CHOICE_WAY | (from >= 0 || (!sure && !rests) ? CHOICE_LOOK : 0u) | (from < 0 ? CHOICE_LOST : 0u);
}
// Lamps whose own bulb this tile shows: the title goes on lighting it with those.
groupshared uint gsNear[8], gsNearN, gsFit;
bool fitted(uint i)
{
    uint n = min(gsNearN, 8u);
    [unroll] for (uint k = 0; k < 8u; k++) if (k < n && gsNear[k] == i && ((gsFit >> k) & 1u)) return true;
    return false;
}
// Where on the lamp it comes nearest to the eye's way "d" (a metre deep each).
float3 lampBy(Lamp o, float3 d)
{
    float3 c = o.at, a = o.axis;
    if (o.type != 2u) return c;
    float len = 0.5 * f16tof32(o.cone >> 16), dd = dot(d, d), ad = dot(a, d), x = dd - ad * ad;
    return c + a * clamp((ad * dot(c, d) - dd * dot(c, a)) / max(x, 1e-4 * dd), -len, len);
}
// How deep the glass in front of this pixel is, 0 if there is none, and which way it faces.
float glassIn(uint index, out float3 m)
{
    uint2 t = world.Load2(OFF_GLASS + 256u + PIXELS * 4u + index * 8u);
    float2 near = asfloat(world.Load2(OFF_GLASS + 160u));
    float g = near.x / ((near.y + 1.0) - asfloat(t.y));
    m = oct24(t.x & 0xffffffu);
    return (t.x & 0xffffffu) && asfloat(t.y) > 0.0 && g > 0.0 && isfinite(g) ? g : 0.0;
}
// Whether the bulb of lamp i shows at this pixel: what is around the lamp and
// turned away from it, solid or glass. Not the wall it hangs on, that it lights.
// "lets": light from behind is asked for here.
bool bulb(uint i, float3 d, float z, float3 n, uint index, bool lets)
{
    Lamp o = lampOf(i);
    float3 l = lampBy(o, d);
    float deep = dot(l, gZ);
    if (deep < 0.1 || deep > 80.0) return false;
    bool tube = o.type == 2u && 0.5 * f16tof32(o.cone >> 16) > 0.3;
    // (What lets light through is ours however near it is: a blind, a curtain or a plant that goes on past that was cut in steps of 8 pixels. With 0.4.2 of it beside a
    // tube too: its rays find it there now, "onThisLamp" and "builtIn".)
    if (z > 0.0 && !lets)
    {
        float3 in_ = lampNear(o, d * z) - d * z;
        float far2 = dot(in_, in_), behind = -dot(in_, n);
        // Right around it. (What is farther from it and lets light through, a shade or an awning, is ours, "inShade": left to the title, its light
        // ended with the tile.)
        if (behind > 0.0 && far2 < 0.0625 && behind * behind > 0.36 * far2) return true;
    }
    if (any(world.Load2(OFF_GLASS + 16u) != gFull)) return false;
    float3 m;
    float g = glassIn(index, m);
    if (!(g > 0.0)) return false;
    float3 to = l - d * g;
    float off = dot(to, m);
    if (!(dot(to, to) < 0.25) || !(off < 0.0)) return false;
    if (tube && !(dot(to, to) < 0.09)) return false;
    // It may be a lantern, but not a window that a lamp stands behind: that goes on
    // well past the lamp, and what shows through it is lit as everything else.
    float3 foot = l - m * off, a, b;
    frame(m, a, b);
    // (A tube's own glass goes on along it: asked is what lies aside.)
    if (tube) b = normalize(cross(m, o.axis) + 1e-4 * b);
    [loop] for (uint k = tube ? 2u : 0u; k < 4u; k++)
    {
        float3 p = foot + (k < 2u ? a : b) * (k & 1u ? 0.7 : -0.7), on;
        float at = dot(p, gZ);
        if (at < 0.05) continue;
        float2 uv = float2(dot(p, gX), -dot(p, gY)) / at * 0.5 + 0.5;
        if (any(uv < 0.0) || any(uv >= 1.0)) continue;
        uint2 q = min(uint2(uv * float2(gFull)), gFull - 1u);
        float far = glassIn(q.y * gFull.x + q.x, on);
        if (far > 0.0 && dot(on, m) > 0.98 && abs(dot(viewRay(q) * far - foot, m)) < 0.05 + 0.01 * at) return false;
    }
    return true;
}
groupshared uint2 gsPast[4u * SEEN_N];
groupshared uint gsLow[256]; // by its number: the least that is seen of it around
groupshared uint gsIn[8];
groupshared float gsNeed[256];
groupshared uint gsSettled[8]; // of which there was nothing new for long
// People throw shade on themselves, finer than a tile, and what a tile knows of a lamp would no longer hold for the wall behind them: around their outline that got half as much noise again. So
// where a tile has both, what is nobody tells and goes by what it knows, and people ask for each lamp that they choose ("apart").
groupshared uint gsNobody;
bool apartFrom(Pixel s) { return s.person && gsNobody; }
// But where one of these people is in the shade of a lamp that the wall is sure of, all of them in the tile go by their own rays alone: what the wall takes for granted and their rays take back
// is right on the mean, but no light is less than none, and somebody in the shade before a lit wall had a pale seam of whole tiles by it.
groupshared uint gsOwnShade;
bool shadedOf(uint at, uint count)
{
    uint4 those = world.Load4(at);
    bool any_ = false;
    [unroll] for (uint t = 0u; t < 4u; t++)
    {
        uint v = those[t], k = v != 0u && t < count ? recordOf(v & 255u) : SEEN_N;
        if (k < SEEN_N && (lampHidden(v) || lum(lampLeft(v)) < 0.5)) any_ = any_ || seenSure(gsRec[k]) > 0.0;
    }
    return any_;
}
// ("front": what is known of a lamp is taken for granted there, "lampsLit"; on the other side of a leaf only the rays say it.)
void chooseLamps(Pixel s, uint fresh, Mirrors v, uint at, bool front)
{
    float u[4], chosen[4], total = 0.0;
    uint pick[4];
    uint many = min(gsListed, 256u);
    bool apart = apartFrom(s);
    gClose = 1e-4;
    [unroll] for (uint z = 0; z < 4u; z++) { pick[z] = 0xffffffffu; chosen[z] = 0.0; u[z] = 0.0; }
    if (many == 0u) return;
    [unroll] for (uint j = 0; j < 4u; j++) if (j < fresh) u[j] = min((float(j) + rnd()) / float(fresh), 0.99999994);
    for (uint k = 0; k < many; k++)
    {
        uint i = gsList[k];
        float w = weigh(lampOf(i), s, v) * (apart ? 1.0 : gsNeed[i]);
        if (w <= 0.0) continue;
        total += w;
        float q = w / total;
        [unroll] for (uint t = 0; t < 4u; t++)
        {
            if (u[t] < q) { pick[t] = i; chosen[t] = w; u[t] = u[t] / q; }
            else u[t] = (u[t] - q) / max(1.0 - q, 1e-6);
            u[t] = min(u[t], 0.99999994);
        }
    }
    if (total <= 0.0) return;
    [unroll] for (uint m = 0; m < 4u; m++)
        if (m < fresh)
        {
            uint i = pick[m];
            float often = front && !apart && i != 0xffffffffu && ((gsSettled[(i >> 5) & 7u] >> (i & 31u)) & 1u) ? SETTLED_ASKS : 1.0;
            world.Store(at + m * 4u, i == 0xffffffffu || (often < 1.0 && rnd() >= often) ? 0u : packLamp(i, total / (chosen[m] * float(fresh) * often)));
        }
}
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void choose(uint3 id : SV_DispatchThreadID, uint lane : SV_GroupIndex, uint3 group : SV_GroupID)
{
    header();
    if (any(group.xy * 8u >= gFull) || gFull.x * gFull.y > PIXELS) return;
    loadLamps();
    if (lane == 0u) { gsZlo = 0x7f7fffffu; gsZhi = 0u; gsNobody = 0u; gsListed = 0u; gsNearN = 0u; gsFit = 0u; }
    if (lane < 8u) { gsIn[lane] = 0u; gsSettled[lane] = 0u; }
    GroupMemoryBarrierWithGroupSync();
    uint index = id.y * gFull.x + id.x;
    uint4 g = all(id.xy < gFull) ? world.Load4(OFF_FG + index * 16u) : 0u;
    float z = asfloat(g.x);
    bool known = z > 0.0 && z < FAR_FADE;
    if (known)
    {
        Outer outer;
        unpackOuter(world.Load(OFF_SUN + index * 4u), outer);
        InterlockedMin(gsZlo, asuint(z)); InterlockedMax(gsZhi, asuint(z));
        if (!outer.person && !(THROUGH && isHair(world.Load(stuffAt(index)), gTick))) InterlockedOr(gsNobody, 1u);
    }
    axes();
    // Lamps the eye passes close by in this tile, then whether their bulbs show.
    float3 middle = 0.5 * (viewRay(group.xy * 8u + 3u) + viewRay(group.xy * 8u + 4u));
    float broad = length(viewRay(group.xy * 8u) - middle);
    Lamp own[4] = { lampOf(lane), lampOf(lane + 64u), lampOf(lane + 128u), lampOf(lane + 192u) };
    [unroll] for (uint m = 0; m < 4u; m++)
    {
        uint i = lane + 64u * m;
        if (i >= gCount || i >= 255u || own[m].gleam < 0.0) continue;
        float3 l = lampBy(own[m], middle), off = l - middle * (dot(l, middle) / dot(middle, middle));
        float deep = dot(l, gZ), wide = 0.8 + broad * deep;
        if (deep < 0.1 || deep > 80.0 || dot(off, off) > wide * wide) continue;
        uint to;
        InterlockedAdd(gsNearN, 1u, to);
        if (to < 8u) gsNear[to] = i;
    }
    GroupMemoryBarrierWithGroupSync();
    // What the last frame knew of the lamps where this tile was then, there and in
    // the three tiles next to it.
    uint side_ = gTick & 1u, closest = 0u;
    int2 first_ = 0;
    bool knew = false;
    if (gsZhi != 0u && all(world.Load3(OFF_SEEN + (side_ ^ 1u) * 16u) == uint3(gTick - 1u, gFull)))
    {
        Camera old = gOld;
        float3 p = middle * asfloat(gsZlo) + gCam.position - old.position;
        axes(FACT_OLD);
        float deep = dot(p, gZ);
        float2 was = (float2(dot(p, gX), -dot(p, gY)) / max(deep, 1e-4) * 0.5 + 0.5) * float2(gFull) / 8.0 - 0.5;
        axes();
        knew = deep > 0.05 && all(was > -1.0) && all(was < float2(gFull) / 8.0);
        first_ = int2(floor(was));
        closest = (was.x - floor(was.x) >= 0.5 ? 1u : 0u) + (was.y - floor(was.y) >= 0.5 ? 2u : 0u);
    }
    if (lane < 4u * SEEN_N)
    {
        int2 t = first_ + int2((lane / SEEN_N) & 1u, lane / (2u * SEEN_N));
        uint2 e = knew && all(t >= 0) && all(t < int2((gFull + 7u) >> 3)) ? world.Load2(seenAt(uint2(t), gFull.x, side_ ^ 1u) + (lane % SEEN_N) * 8u) : uint2(NO_LAMP, 0u);
        gsPast[lane] = e;
        gsLow[e.x & 255u] = 4095u;
    }
    if (gsNearN && all(id.xy < gFull))
    {
        uint shows = 0u, nears = min(gsNearN, 8u);
        float3 d = viewRay(id.xy);
        // (As in "place" and "look": nothing comes through people, nor through what is wet or varnished.)
        Outer outer;
        unpackOuter(world.Load(OFF_SUN + index * 4u), outer);
        uint stuff = world.Load(stuffAt(index)), film = filmBy(g, stuff, world.Load(OFF_DYE + index * 4u));
        bool sharp_ = (g.w >> 31) != 0u && topRough(g, film) < TOP_DULL && (!(stuff & STUFF_VELVET) || film);
        bool lets = known && !outer.person && !isHair(stuff, gTick) && !sharp_ && thinEnough(thinBy(stuff));
        [loop] for (uint k = 0; k < nears; k++) if (bulb(gsNear[k], d, known ? z : 0.0, known ? unpackNormal(g.y) : 0.0, index, lets)) shows |= 1u << k;
        if (shows) InterlockedOr(gsFit, shows);
    }
    GroupMemoryBarrierWithGroupSync();
    if (lane == 0u)
    {
        uint2 fit = 0xffffffffu;
        [unroll] for (uint k = 0; k < 8u; k++) if ((gsFit >> k) & 1u) fit[k >> 2] ^= (255u ^ gsNear[k]) << ((k & 3u) * 8u);
        world.Store2(fitAt(group.xy, gFull.x), fit);
        uint unused_, many = countbits(gsFit);
        if (many) world.InterlockedAdd(OFF_PATH + 636u, 1u, unused_);
    }
    if (gsZhi != 0u)
    {
        // The lamps that reach the box this tile's surfaces are in.
        float3 lo = 3e38, hi = -3e38;
        [unroll] for (uint c = 0; c < 8u; c++)
        {
            float3 p = viewRay(group.xy * 8u + uint2((c & 1u) * 7u, ((c >> 1) & 1u) * 7u)) * asfloat((c & 4u) ? gsZhi : gsZlo);
            lo = min(lo, p); hi = max(hi, p);
        }
        Lamp own[4] = { lampOf(lane), lampOf(lane + 64u), lampOf(lane + 128u), lampOf(lane + 192u) };
        [unroll] for (uint k = 0; k < 4u; k++)
        {
            uint i = lane + 64u * k;
            if (i >= gCount || own[k].gleam < 0.0 || fitted(i)) continue;
            float3 v = own[k].at - clamp(own[k].at, lo, hi);
            float d = max(length(v) - 0.05 - (own[k].type == 2u ? 0.5 * f16tof32(own[k].cone >> 16) : 0.0), 0.0);
            if (d * d * own[k].reach >= 1.0) continue;
            uint at;
            InterlockedAdd(gsListed, 1u, at);
            gsList[at] = i;
            gsNeed[i] = 1.0;
            InterlockedOr(gsIn[i >> 5], 1u << (i & 31u));
        }
    }
    if ((gsPast[lane].y & 255u) >= 12u) InterlockedMin(gsLow[gsPast[lane].x & 255u], (gsPast[lane].x >> 8) & 4095u);
    GroupMemoryBarrierWithGroupSync();
    if (lane < SEEN_N)
    {
        uint2 e = gsPast[closest * SEEN_N + lane];
        uint number = e.x & 255u, i = number != NO_LAMP ? world.Load(OFF_SLOT + number * 4u) : NO_LAMP; // (which it was, and is now)
        if (number == NO_LAMP || i >= gCount || !(gsIn[i >> 5] & (1u << (i & 31u)))) e = uint2(NO_LAMP, 0u);
        else
        {
            bool flatTile = asfloat(gsZhi) <= asfloat(gsZlo) * 1.05 + 0.05;
            e.x = (e.x & 0xfff00u) | i | ((flatTile ? min(gsLow[number], (e.x >> 8) & 4095u) : 0u) << 20);
            gsNeed[i] = seenNeed(e);
            if (seenSettled(e)) InterlockedOr(gsSettled[(i >> 5) & 7u], 1u << (i & 31u));
        }
        world.Store2(seenAt(group.xy, gFull.x, side_) + lane * 8u, e);
    }
    GroupMemoryBarrierWithGroupSync();
    if (!known) return;
    Place o = place(id.xy, index, g, z);
    gSeed = hash32(index + 0x1b56c4e9u) ^ hash32(gTick >> 10u);
    gDimension = 0u;
    uint at = lampsAt(index), n = slots();
    [unroll] for (uint k = 0; k < 4u; k++) if (k < n) world.Store2(at + k * 8u, 0u);
    [loop] for (uint side = 0; side < (o.thin > 0.0 ? 2u : 1u); side++)
    {
        Pixel s = o.s;
        if (side == 1u) { s.n = -s.n; s.g = -s.g; }
        chooseLamps(s, lampTurns(s), mirrorsOf(o, s, side == 1u), at + side * n * 4u, side == 0u);
    }
}

// Whether a pixel beside sees the end of a way: "far" from "p" on, or the sky that way.
bool seenBeside(int2 q, float3 p, float3 way, float far)
{
    uint index = uint(q.y) * gFull.x + uint(q.x);
    float z = asfloat(world.Load(OFF_FG + index * 16u)), unused_;
    float3 at = viewRay(uint2(q)) * z, n = planeAt(index, unused_);
    Outer outer;
    unpackOuter(world.Load(OFF_SUN + index * 4u), outer);
    float3 o = startOf(outer, at, n, -normalize(at), z), to = far > 5000.0 ? way * reach : p + way * far - o;
    float span = max(length(to), 1e-4);
    to /= span;
    return dot(to, n) > 0.0 && clear(o, to, far > 5000.0 ? reach : max(0.995 * span - 0.008, 0.002), LIGHT_SEES);
}
// How large a lamp is for its shadows: the title's own word for it ("lampKeep").
uint shadowSize(uint i)
{
    uint g = world.Load(OFF_BEAM + i * 32u + 24u), whole_ = world.Load(OFF_LAMP + i * LAMP_SIZE + 64u);
    float2 size = float2(f16tof32(g & 65535u), f16tof32(g >> 16)), all_ = float2(f16tof32(whole_ & 65535u), f16tof32(whole_ >> 16));
    // (None given: the other one. A tube without its length would lose its ends.)
    size = max(select(and(isfinite(size), size > 0.0), size, all_), LAMP_LEAST);
    return f32tof16(size.x) | f32tof16(size.y) << 16;
}
// Somewhere on a lamp, without all the others at hand. "own": how much of the way there, before its end, is the housing of a tube, that a ray is not to ask for.
#define TUBE_WIDE min(0.15, LAMP_GAP) // from the middle of a tube to the edge of its fitting
float3 onThisLamp(uint i, float3 p, float2 u, out float own)
{
    own = 0.0;
    uint a = OFF_LAMP + i * LAMP_SIZE;
    float3 c = asfloat(world.Load3(a)) + asfloat(facts.Load3(80)) - gCam.position, axis = asfloat(world.Load3(a + 32));
    uint type = world.Load(a + 28), g = shadowSize(i);
    if (type == 3u)
    {
        float3 side = asfloat(world.Load3(a + 80)), up = cross(axis, side);
        return c + side * ((2.0 * u.x - 1.0) * f16tof32(g & 65535u)) + up * ((2.0 * u.y - 1.0) * f16tof32(g >> 16));
    }
    if (type == 2u)
    {
        // Each stretch of a tube by what it gives this place, which is as much for the same step of the sine of the angle from the tube's nearest point. Evenly
        // along it, the wall beside the end of a tube was asked for the far end most of the time, that gives it next to nothing: whatever stood on that way, the
        // shelf or the fitting, laid its shade where the light is brightest.
        float3 to = c - p;
        float half_ = 0.5 * f16tof32(g >> 16), dd = dot(to, to), mid = dot(to, axis), first = mid - half_, last = mid + half_;
        float off2 = max(dd - mid * mid, 1e-4 * dd + 1e-6);
        float s = lerp(first * rsqrt(first * first + off2), last * rsqrt(last * last + off2), u.x);
        float x = clamp(s * sqrt(off2 / max(1.0 - s * s, 1e-6)), first, last), way = sqrt(off2 + x * x), past = max(max(first, -last), 0.0);
        // Its fitting goes all along it, not only around the spot looked at. (From beyond one of its ends: as far as the tube goes, and as much again as that is wide.)
        own = min(TUBE_WIDE * way * rsqrt(off2), way * (1.0 - past / max(abs(x), 1e-4)) + TUBE_WIDE);
        c += axis * (x - mid);
    }
    float3 v = c - p;
    float d = length(v);
    float3 t, k; frame(v / max(d, 1e-4), t, k);
    float r = min(max(f16tof32(g), LAMP_LEAST), 0.4 * d) * sqrt(type == 2u ? frac(u.x * 97.0) : u.x), phi = 6.28318530718 * u.y;
    return c + t * (r * cos(phi)) + k * (r * sin(phi));
}
// Whether light from there comes through something thin whatever else is in its way: a shade, an awning right before a tube. What holds the lamp is no more
// than its own housing then, but larger than LAMP_GAP, and on an awning lit from below there was no light but right at the lamp. The title asks no ray for it.
// "u": from 0 to 1, by dice, for the edge of it.
bool inShade(float3 to, float u) { return u >= smoothstep(0.6, 1.0, length(to)); }
// Whether p is right around a tube that throws no shadow in the title: it is made to shine through what it is built in, a shelf with bottles or the frame of a wall lamp,
// where our rays stop. From 30 cm to 60 cm off, less and less of them do without a ray ("u", by dice).
bool builtIn(uint i, float3 p, float u)
{
    Lamp o = lampOf(i);
    return (o.clip & LAMP_PLAIN) && o.type == 2u && length(lampNear(o, p) - p) < 0.6 - 0.3 * u;
}
#define ROUND_FACE 0.12 // how large such a face is thought to be
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void look(uint3 id : SV_DispatchThreadID)
{
    header();
    if (any(id.xy >= gFull) || gFull.x * gFull.y > PIXELS) return;
    uint index = id.y * gFull.x + id.x, at = lampsAt(index), n = slots();
    uint4 g = world.Load4(OFF_FG + index * 16u), a1 = world.Load4(at), a2 = world.Load4(at + 16u);
    float z = asfloat(g.x);
    if (!(z > 0.0 && z < FAR_FADE)) return;
    uint4 has = select(uint4(0u, 1u, 2u, 3u) < n, 0xffffffffu, 0u); // (what stands behind a pixel's last slot is the next one's)
    a1 &= has.xxyy; a2 &= has.zzww;
    uint a[8] = { a1.x, a1.y, a1.z, a1.w, a2.x, a2.y, a2.z, a2.w }, todo = 0u, rays = 0u;
    [unroll] for (uint m = 0; m < 8u; m++) todo |= select(a[m], 1u << m, 0u);
    if (todo == 0u) return;
    float own;
    uint outside_ = world.Load(OFF_SUN + index * 4u), stuff = world.Load(stuffAt(index)), other = world.Load(OFF_DYE + index * 4u);
    float3 p = viewRay(id.xy) * z, back = -normalize(p), facing_ = planeAt(index, own);
    Outer outer;
    unpackOuter(outside_, outer);
    float3 from = startOf(outer, p, facing_, back, z);
    float under = 0.02 + 0.0014 * z, deep = -1.0;
    bool hair = THROUGH && isHair(stuff, gTick), person = outer.person || hair, coat = (g.w >> 31) != 0u && !person;
    // As in "place": what lets light through is asked for its lamps behind too.
    uint film = filmBy(g, stuff, other);
    bool two = !person && !(coat && topRough(g, film) < TOP_DULL && (!(stuff & STUFF_VELVET) || film)) && thinEnough(thinBy(stuff));
    axes();
    [loop] while (todo)
    {
        uint slot = firstbitlow(todo), v = a[slot], its = v;
        todo &= todo - 1u;
        float held;
        float3 o = from, gn = facing_, to = onThisLamp(v & 255u, p, spotFor(index, slot), held), left = 1.0, way = to - p;
        float dice = float(hash32((index * 8u + slot) * 0x9e3779b1u ^ hash32(gTick)) >> 8) * 0x1p-24;
        bool behind = two && slot >= n, shade = false;
        if (!behind && builtIn(v & 255u, p, dice)) continue;
        if (behind)
        {
            if (deep < 0.0) deep = behindThin(p, facing_, under, isPlant(stuff));
            o = startBehind(p, facing_, under, deep, to); gn = -facing_;
            shade = inShade(way, dice);
        }
        to -= o;
        float span = max(length(to), 1e-4);
        float3 d = to / span;
        float far = max(span - max(gapOf(v & 255u, d), held), 0.01);
        // Round things are made of flat faces, and shaded as if they were round. One
        // that is just turned away from the lamp would be black among lit ones: from
        // a little above it, the ray tells whether something is in the way.
        float lean = dot(shade ? way : d, gn);
        bool round_ = !behind && lean <= 0.0 && lean > -0.3 && dot(d, unpackNormal(g.y)) > 0.0;
        if (round_) o += gn * (0.003 - ROUND_FACE * lean);
        if (!round_ && !(lean > 0.0)) its = v | LAMP_HIDDEN;
        else if (!shade)
        {
            // (Half the way at the most: what holds the lamp is no shade.)
            [branch] if (person && z < HAIR_FAR) { float long_ = max(length(way), 1e-4); left = pastThem(index, p, way / long_, 0.5 * long_, hair, hair ? dyeOf(other) : 0.0); }
            bool open = any(left > 0.0);
            rays += open ? 1u : 0u;
            gSkip = person ? 0.004 : (outer.found ? 0.0 : 0.003); // (none, from where the start is known to lie free: "startOf")
            open = open && !(!person && dot(gn, facing_) > 0.0 && intoSeen(p, d, gn, far)) && seesLamp(o, d, gn, far, gSkip, !person);
            gSkip = 0.0;
            if (!open) its = v | LAMP_HIDDEN;
            else if (gPane || any(left < 1.0))
            {
                uint3 q = uint3(saturate(gPane ? left * panes() : left) * 15.0 + float(hash32(index * 8u + slot ^ hash32(gTick)) >> 8) * 0x1p-24);
                if (any(q != 15u)) its = packGlazed(v, q);
            }
        }
        if (its != v) world.Store(at + slot * 4u, its);
    }
    uint sum = WaveActiveSum(rays), unused;
    if (WaveIsFirstLane()) world.InterlockedAdd(OFF_CNT + 8u, sum, unused);
    tellWrong();
}
#define ASK_FIRST 4u // one pixel out of so many
groupshared uint gsBlocked; // which of these four met something
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void ways(uint3 id : SV_DispatchThreadID, uint lane : SV_GroupIndex)
{
    header();
    if (lane == 0u) gsBlocked = 0u;
    if (gFull.x * gFull.y > PIXELS) return;
    uint index = id.y * gFull.x + id.x, others = 0u, what = 0u, rays = 0u;
    uint4 g = all(id.xy < gFull) ? world.Load4(OFF_FG + index * 16u) : 0u;
    float z = asfloat(g.x), far = 0.0;
    float3 p = 0.0, way = 0.0, light = 0.0;
    bool known = z > 0.0 && z < FAR_FADE, asks = false;
    axes();
    if (known)
    {
        Place o = place(id.xy, index, g, z);
        gSeed = hash32(index + 0x7a3d5e91u) ^ hash32(gTick >> 10u);
        gDimension = 0u;
        if (o.keep) what = chooseWay(id.xy, index, o, CLAMP_MAX * gLevel / max(gCam.exposure, 1e-20), way, far, light, others);
        else known = false;
        p = o.s.p;
        bool open = true;
        [branch] if (what & CHOICE_LOOK)
        {
            float3 from = o.s.from, to = far > 5000.0 ? way * reach : p + way * far - from;
            float span = max(length(to), 1e-4);
            to /= span;
            open = dot(to, o.s.g) > 0.0;
            if (open) { rays++; open = clear(from, to, far > 5000.0 ? reach : max(0.995 * span - 0.008, 0.002), LIGHT_SEES); }
            if (open) what |= CHOICE_OPEN;
        }
        asks = open && (others & 0xfcfcu) != 0u;
    }
    GroupMemoryBarrierWithGroupSync();
    // A way counts for less the more of the pixels around could have found it as well ("chooseWay"). One that does not see its end could not, and light that
    // comes in by a narrow gap, which each of them sees another way, lost up to half of itself to that: a room by day was too dark, and red.
    // Nearly everywhere all of them do see it, and these rays were half of all that are sent here. So of the 64 pixels of a tile some ask first, others in each
    // frame, and the rest only if one of those met something. Then all have asked, so it is known how often that would have come about: by so much more it counts, and
    // on the mean that is the same as if all had asked in each frame.
    uint own_ = (id.x & 1u) | (id.y & 1u) << 1;
    bool first = own_ == (hash32(((id.y >> 3) << 16 | (id.x >> 3)) ^ hash32(gTick * 0x9e3779b9u)) & (ASK_FIRST - 1u));
    float less = 0.0;
    [loop] for (uint turn = 0u; turn < 2u; turn++)
    {
        [branch] if (asks && first == (turn == 0u) && (turn == 0u || gsBlocked > 0u))
        {
            [loop] for (uint i = 0u; i < SHARED; i++)
            {
                uint its = (others >> (8u * i)) & 255u;
                if (its < 4u) continue;
                rays++;
                if (!seenBeside(besideOf(id.xy, i), p, way, far)) less += float(its) / 255.0;
            }
            if (less > 0.0) InterlockedOr(gsBlocked, 1u << own_);
        }
        GroupMemoryBarrierWithGroupSync();
    }
    if (less > 0.0) light *= 1.0 + (1.0 / max(1.0 - less, 0.05) - 1.0) * (float(ASK_FIRST) / float(countbits(gsBlocked)));
    if (known) world.Store4(choiceAt(index), uint4(packNormal(way), f32tof16(far), pack9(light * gCam.exposure), what));
    uint sum = WaveActiveSum(rays), unused;
    if (WaveIsFirstLane()) world.InterlockedAdd(OFF_CNT + 8u, sum, unused);
    tellWrong();
}
// ------------------------------------------------------- the sun in the windows
// What the frame's rays found of panes (suns.hlsli), put in order: once a frame, when all of them are through.
[RootSignature(RS)]
[numthreads(64, 1, 1)]
void suns(uint slot : SV_DispatchThreadID)
{
    header();
    if (slot >= SUNS) return;
    uint at = sunAt(slot), i;
    uint4 head = world.Load4(at);
    if (!head.x) return;
    uint ago = gTick - head.y;
    uint4 now = world.Load4(at + 48u), known = world.Load4(at + 96u);
    float frames = asfloat(known.w), grown = asfloat(known.y), share_ = asfloat(known.x), came = asfloat(known.z);
    if (ago > SUN_OLD || !sunHigh() || !(frames >= 0.0) || frames > 1e6 || (frames == 0.0 && ago > 2u))
    {
        [unroll] for (i = 0u; i < 8u; i++) world.Store4(at + i * 16u, 0u);
        return;
    }
    if (ago == 0u)
    {
        float part = 1.0 / min(frames + 1.0, 32.0);
        float3 n = unpackNormal(world.Load(at + 28u)), c = float3(now.y & 255u, (now.y >> 8) & 255u, (now.y >> 16) & 255u) / 255.0;
        float4 one = float4(n, asfloat(now.x)), two = float4(c * c, float(now.y >> 24) / 255.0);
        if (frames > 0.0) { one = lerp(asfloat(world.Load4(at + 64u)), one, part); two = lerp(asfloat(world.Load4(at + 80u)), two, part); }
        one.xyz = normalize(one.xyz);
        if (!all(isfinite(one)) || !all(isfinite(two))) { world.Store(at + 4u, gTick - SUN_OLD - 1u); return; }
        world.Store4(at + 64u, asuint(one)); world.Store4(at + 80u, asuint(two));
        frames = min(frames + 1.0, 1000.0);
    }
    float smooth_ = float(head.w & 65535u), all_ = smooth_ + float(head.w >> 16);
    if (all_ > 0.0) share_ = lerp(share_, smooth_ / all_, frames <= 1.0 ? 1.0 : all_ / (all_ + 64.0));
    if (now.z) came = lerp(came, float(now.w) / float(now.z), float(now.z) / (float(now.z) + 256.0));
    else if (frames <= 1.0) came = 1.0;
    grown = saturate(grown + (ago > SUN_LEAVES ? -1.0 / float(SUN_OLD - SUN_LEAVES) : 1.0 / SUN_GROWS));
    world.Store(at + 12u, 0u); world.Store2(at + 56u, 0u);
    world.Store4(at + 96u, asuint(float4(share_, grown, came, frames)));
    if (frames == 0.0 || !(grown > 0.0) || !(share_ > 0.02) || !(dot(asfloat(world.Load3(at + 64u)), asfloat(facts.Load3(48))) > 0.02)) return;
    uint row;
    world.InterlockedAdd(OFF_SUNS, 1u, row);
    world.Store(OFF_SUNS + 16u + row * 4u, slot);
}
// Which of them can throw the sun onto each tile, and whether they do onto each of its pixels. (Beside the last rays, before "suns": of those that were in order
// at the end of the last frame.)
// (Tiles of 16: of some hundred panes a few count for any place, and nearly all of the time went into finding out which.)
#define SUN_TILE 16u
groupshared uint gsSuns[SUN_ROOM], gsSunN;
[RootSignature(RS)]
[numthreads(SUN_TILE, SUN_TILE, 1)]
void sunsLook(uint3 id : SV_DispatchThreadID, uint lane : SV_GroupIndex, uint3 group : SV_GroupID)
{
    uint many = min(facts.Load(OFF_SUNS + 4u), SUNS);
    if (!many) return;
    header();
    if (any(group.xy * SUN_TILE >= gFull) || gFull.x * gFull.y > PIXELS) return;
    if (lane == 0u) { gsZlo = 0x7f7fffffu; gsZhi = 0u; gsSunN = 0u; }
    GroupMemoryBarrierWithGroupSync();
    uint index = id.y * gFull.x + id.x;
    uint4 g = all(id.xy < gFull) ? world.Load4(OFF_FG + index * 16u) : 0u;
    float z = asfloat(g.x);
    bool known = z > 0.0 && z < FAR_FADE;
    if (known) { InterlockedMin(gsZlo, asuint(z)); InterlockedMax(gsZhi, asuint(z)); }
    GroupMemoryBarrierWithGroupSync();
    float3 sun = asfloat(facts.Load3(48));
    if (gsZhi != 0u)
    {
        float3 lo = 3e38, hi = -3e38;
        [unroll] for (uint c = 0; c < 8u; c++)
        {
            float3 p = viewRay(group.xy * SUN_TILE + uint2(c & 1u, (c >> 1) & 1u) * (SUN_TILE - 1u)) * asfloat((c & 4u) ? gsZhi : gsZlo);
            lo = min(lo, p); hi = max(hi, p);
        }
        float3 middle = 0.5 * (lo + hi);
        float round_ = 0.5 * length(hi - lo) + 0.02, disc = sunDisc(asfloat(facts.Load(380)));
        [loop] for (uint k = lane; k < many; k += SUN_TILE * SUN_TILE)
        {
            uint slot = world.Load(OFF_SUNS + 16u + k * 4u) & (SUNS - 1u), at = sunAt(slot);
            float4 plane_ = asfloat(world.Load4(at + 64u));
            float3 m = plane_.xyz, box = (float3(asint(world.Load3(at + 16u))) + 0.5) * SUN_BOX - gCam.position, t, b;
            float high = dot(middle - box, m) - plane_.w, down = dot(sun, m);
            if (!(down > 0.02) || !(high > -round_) || high - round_ > SUN_FAR * down) continue;
            // Where it would have to be mirrored for the middle of the tile, and how far around for all of it.
            float away = max(high, 0.0) / down, rough = asfloat(world.Load(at + 92u));
            float3 its = middle + (sun - 2.0 * down * m) * away - box;
            along(m, t, b);
            float room = round_ * (1.0 + 1.0 / down) + (disc + 12.0 * max(rough * rough, 0.0015)) * (away + round_) / down;
            float2 x = float2(dot(its, t), dot(its, b)), from = (1024.0 - float2(world.Load2(at + 32u))) / 1024.0, to = float2(world.Load2(at + 40u)) / 1024.0;
            from = (from - 0.5) * (2.0 * SUN_BOX) - room; to = (to - 0.5) * (2.0 * SUN_BOX) + room;
            if (any(x < from - 0.15) || any(x > to + 0.15)) continue;
            uint n;
            InterlockedAdd(gsSunN, 1u, n);
            if (n < SUN_ROOM) gsSuns[n] = slot;
        }
    }
    GroupMemoryBarrierWithGroupSync();
    if (!all(id.xy < gFull)) return;
    float3 light = 0.0;
    uint asked = 0u;
    if (known && gsSunN)
    {
        gSeed = hash32(index * 0x9e3779b1u + 0x6a09e667u) ^ hash32(gTick >> 10u); gDimension = 0u;
        float3 p = viewRay(id.xy) * z, n = unpackNormal(g.y), s_ = inSun(sun);
        float2 u = rnd2();
        float total = 0.0, its = 0.0;
        Thrown best = (Thrown)0, one;
        [loop] for (uint i = 0u; i < min(gsSunN, SUN_ROOM); i++)
        {
            if (!thrownBy(gsSuns[i], p, n, s_, u, one)) continue;
            float w = lum(one.light);
            total += w;
            if (rnd() * total < w) { best = one; its = w; }
        }
        // (A pane that lies in the shade is asked less often, for more.)
        float often = its > 0.0 ? clamp(4.0 * asfloat(world.Load(best.at + 104u)), 0.15, 1.0) : 0.0;
        [branch] if (often > 0.0 && rnd() < often)
        {
            asked = 1u;
            axes();
            Place o = place(id.xy, index, g, z);
            Pixel s = o.s;
            float3 left = dot(best.d, s.g) > 0.0 && (s.person || !intoSeen(p, best.d, s.g, SEEN_REACH)) ? thrownLeft(best, s.from, s.g, s_, !s.person) : 0.0;
            if (((hash32(index) ^ gTick) & 15u) == 0u)
            {
                uint old;
                world.InterlockedAdd(best.at + 56u, 1u, old);
                if (any(left > 0.0)) world.InterlockedAdd(best.at + 60u, 1u, old);
            }
            light = best.light * left * (total / (its * often) * INV_PI * spread(s, saturate(dot(s.n, best.d)), saturate(dot(normalize(best.d + s.back), s.back))));
            if (!all(isfinite(light))) light = 0.0;
        }
    }
    world.Store(OFF_SUNLIT + index * 4u, pack9(light * gCam.exposure));
    asked = WaveActiveSum(asked);
    uint unused;
    if (asked && WaveIsFirstLane()) world.InterlockedAdd(OFF_CNT + 36u, asked, unused);
    tellWrong();
}
// For the log ("told.rs", LARP_PATH_ASK): what light has on its way to 16 places in the picture, four by two in each of
// two parts of it. By day that from the sun, as "sunTrace" asks for it; that from the lamp that lights the place the most,
// or would if nothing were in its way; and the light that bounces, all around or where the place mirrors: the brightest
// of its ways, and all the faces on that, from behind too. One of these in each frame. With them how much light ours
// is there, how much of that has bounced or how much it mirrors, and what the last picture had there.
[RootSignature(RS)]
[numthreads(8, 1, 1)]
void ask(uint3 id : SV_DispatchThreadID, uint lane : SV_GroupIndex, uint3 group : SV_GroupID)
{
    header();
    loadLamps();
    // (The words are others here: from where to where each part goes.)
    uint2 part = group.x == 0u ? uint2(bounces, samples & 255u) : uint2(budget, leftOut);
    uint row = OFF_MET + id.x * 64u;
    float2 from = float2(part.x & 65535u, part.x >> 16) / 65535.0, to = float2(part.y & 65535u, part.y >> 16) / 65535.0;
    uint2 at = min(uint2(lerp(from, to, (float2(lane & 3u, lane >> 2) + 0.5) / float2(4.0, 2.0)) * float2(gFull)), gFull - 1u);
    // Every other time the brightest of some around there: what shines where nothing should is often small.
    if (TWO_SCENES && (hash32(gTick) >> 2) & 1u)
    {
        float bright = -1.0;
        gSeed = hash32(gTick ^ (id.x + 1u) * 0x9e3779b1u); gDimension = 0u;
        [loop] for (uint k = 0; k < 24u; k++)
        {
            uint2 a = min(uint2(lerp(from, to, (float2(lane & 3u, lane >> 2) + rnd2()) / float2(4.0, 2.0)) * float2(gFull)), gFull - 1u);
            float much = lum(unpack9(world.Load(OFF_SHOWN + 96u + (a.y * gFull.x + a.x) * 8u)));
            if (much > bright) { bright = much; at = a; }
        }
    }
    uint index = at.y * gFull.x + at.x, w[16];
    [unroll] for (uint c = 0; c < 16u; c++) w[c] = 0u;
    uint4 g = world.Load4(OFF_FG + index * 16u);
    float z = asfloat(g.x);
    w[1] = at.x | at.y << 16;
    if (TWO_SCENES && z > 0.0 && z < FAR_FADE && gFull.x * gFull.y <= PIXELS)
    {
        float3 way = viewRay(at), p = way * z, n = unpackNormal(g.y), back = -normalize(p), s = asfloat(facts.Load3(48));
        bool sun = facts.Load(60) != 0u;
        axes();
        Outer outer;
        unpackOuter(world.Load(OFF_SUN + index * 4u), outer);
        float own;
        float3 around = planeAt(index, own), o = startOf(outer, p, around, back, z), d = s;
        float far = reach, skip = sun ? (outer.found && !outer.person ? 0.002 : 0.012 + 0.001 * z) : 0.004;
        uint lamp = NO_LAMP, turn = hash32(gTick) & 3u, all_ = turn == 3u ? 0u : turn;
        bool shines = false, under = false;
        if (turn == 3u) sun = false;
        if (all_)
        {
            float most = -1.0, sum = 0.0, away;
            uint ways = all_ == 1u ? 32u : 8u, none = 0u;
            gSees = all_ == 1u ? LIGHT_SEES : MIRROR_SEES;
            [loop] for (uint k = 0; k < ways; k++)
            {
                gSeed = hash32(index * 0x9e3779b1u + k) ^ hash32(gTick >> 10u); gDimension = 0u;
                float3 to = all_ == 1u ? cosineSample(around, rnd2()) : normalize(reflect(way, n) + 0.05 * (float3(rnd2(), rnd()) - 0.5)), face;
                if (!(dot(to, around) > 0.0)) continue;
                float3 came = follow(o, to, 0.0, all_ == 1u ? 0.12 : 0.0, away, face);
                float much = lum(all_ == 1u ? came : hazed(to, away, came)) * gCam.exposure;
                gSees = all_ == 1u ? LIGHT_SEES : MIRROR_SEES;
                sum += much; none += away > 5000.0 ? 1u : 0u;
                if (much > most) { most = much; d = to; far = away; }
            }
            w[2] = asuint(sum / float(ways));
            w[5] = f32tof16(max(most, 0.0) / max(sum, 1e-20)) | none << 16;
            gSees = LIGHT_SEES;
        }
        else if (!sun)
        {
            float most = 0.0, best = 0.0;
            float3 spot = 0.0;
            uint first = NO_LAMP;
            // (What is thin has those behind it as well.)
            float back_ = 0.02 + 0.0014 * z, deep = back_;
            float3 front = o;
            uint sides = !outer.person && thinEnough(thinAt(index)) ? 2u : 1u;
            if (sides > 1u) deep = behindThin(p, around, back_, isPlant(world.Load(stuffAt(index))));
            [loop] for (uint i = 0; i < gCount * sides; i++)
            {
                uint m = i / sides;
                bool other = i % sides != 0u;
                float3 l, facing_ = other ? -around : around, begin = front; float away;
                float much = lum(lampLight(m, p, other ? -n : n, l, away));
                if (much > best) { best = much; first = m | (other ? 256u : 0u); }
                if (!(much > most)) continue;
                // Its middle, then places all over it, as "look" takes them: often only a part of a lamp gets there.
                [loop] for (uint k = 0u; k < 9u; k++)
                {
                    float held = 0.0;
                    float3 there = lampNear(m, p);
                    if (k) there = onThisLamp(m, p, (float2(uint2(k - 1u, (k - 1u) * 3u) & 7u) + 0.5) / 8.0, held);
                    if (other) begin = startBehind(p, around, back_, deep, there);
                    there -= begin;
                    float span = max(length(there), 1e-4);
                    if (!(dot(there, facing_) > 0.0) && other) continue;
                    float askSkip = outer.person ? 0.004 : (outer.found ? 0.0 : 0.003);
                    if ((outer.person || other || !intoSeen(p, there / span, around, span - max(gapOf(m, there / span), held))) && seesLamp(begin, there / span, facing_, max(span - max(gapOf(m, there / span), held), 0.01), askSkip, !outer.person)) { most = much; lamp = m; spot = there; under = other; o = begin; break; }
                }
            }
            shines = lamp != NO_LAMP;
            if (!shines) { most = best; lamp = first == NO_LAMP ? first : first & 255u; }
            if (lamp != NO_LAMP)
            {
                float3 there = shines ? spot : lampNear(lamp, p) - o;
                d = normalize(there); far = max(length(there) - gapOf(lamp, d), 0.01);
                w[2] = asuint(most * gCam.exposure);
                w[5] = f32tof16(best * gCam.exposure) | first << 16; // what would give the most if nothing were in its way
            }
        }
        if (all_ || shines)
        {
            float along = 0.0;
            [loop] for (uint i = 7u; i < 13u && along < far; i++)
            {
                RayDesc b = { o, along, d, min(far + 0.01, reach) };
                QUERY(RAY_FLAG_NONE) q;
                q.TraceRayInline(scene1, RAY_FLAG_NONE, 0xFFu, b);
                WALKS(q, 64u, solid(r, q.CandidatePrimitiveIndex(), q.CandidateTriangleBarycentrics()))
                if (q.CommittedStatus() != COMMITTED_TRIANGLE_HIT) break;
                along = q.CommittedRayT();
                w[i] = f32tof16(along) | (recordWord(BLOCKER(q), 0) >> 22) << 16 | (q.CommittedTriangleFrontFace() ? 1u << 29 : 0u) | 1u << 30;
                // For whom it is there: mirrors, light that bounces, and lamps.
                b.TMin = max(along - 0.0015, 0.0); b.TMax = along + 0.0015;
                [unroll] for (uint m = 0; m < 3u; m++)
                {
                    QUERY(RAY_FLAG_FORCE_OPAQUE | RAY_FLAG_ACCEPT_FIRST_HIT_AND_END_SEARCH) of;
                    of.TraceRayInline(scene1, RAY_FLAG_NONE, m == 0u ? MIRROR_SEES : m == 1u ? LIGHT_SEES : LAMP_SEES, b);
                    of.Proceed();
                    if (of.CommittedStatus() == COMMITTED_TRIANGLE_HIT) w[i] |= 1u << (26u + m);
                }
                along += 0.002;
            }
            w[4] = f32tof16(outer.before) | f32tof16(outer.off) << 16;
            // What there is of it: light, what is mirrored or (of the light) has bounced, the last picture.
            w[13] = pack9(unpackHalf4(world.Load2(OFF_LIGHT + index * 8u)).rgb);
            w[14] = all_ == 2u ? pack9(unpackHalf4(world.Load2(OFF_GLOW + index * 8u)).rgb) : world.Load(evenPart(index));
            w[15] = world.Load(OFF_SHOWN + 96u + index * 8u);
        }
        w[0] = 1u | (sun ? 2u : 0u) | (outer.found ? 4u : 0u) | (outer.person ? 8u : 0u) | (lamp != NO_LAMP ? (lampC(lamp).y & 15u) << 4 : 0u) | lamp << 8 | (under ? 1u << 16 : 0u) | (lamp != NO_LAMP ? min(uint(gapOf(lamp, d) * 100.0), 127u) << 17 | ((lampHeld(lamp) >> 16) & 15u) << 24 : 0u) | (shines ? 3u : all_) << 28;
        w[3] = f32tof16(z) | f32tof16(min(far, 60000.0)) << 16;
        w[6] = packNormal(d);
        // The glass before it, and what the rays' scene has there.
        if (!all_ && !shines)
        {
        uint2 t = world.Load2(OFF_GLASS + 256u + PIXELS * 4u + index * 8u);
        float2 near = asfloat(world.Load2(OFF_GLASS + 160u));
        float glass = near.x / ((near.y + 1.0) - asfloat(t.y));
        if (all(world.Load2(OFF_GLASS + 16u) == gFull) && (t.x & 0xffffffu) && asfloat(t.y) > 0.0 && glass > 0.0) w[4] = f32tof16(min(glass, 60000.0));
        RayDesc e = { float3(0.0, 0.0, 0.0), 0.1, way, max(z - 0.05, 0.11) };
        QUERY(RAY_FLAG_NONE) eye;
        eye.TraceRayInline(scene1, RAY_FLAG_NONE, LAMP_SEES, e);
        WALKS(eye, 64u, solid(r, eye.CandidatePrimitiveIndex(), eye.CandidateTriangleBarycentrics()))
        if (eye.CommittedStatus() == COMMITTED_TRIANGLE_HIT) { w[4] |= f32tof16(eye.CommittedRayT()) << 16; w[5] = BLOCKER(eye) / 116u; }
        }
        if (!all_ && !shines && (sun || lamp != NO_LAMP))
        {
            uint many = 0u;
            float along = skip;
            gSunRays = true;
            if (sun)
            {
                float t0 = building(o, d, skip + 0.2 / max(abs(dot(n, d)), 0.1) + 8.5, far);
                if (t0 >= 0.0) { w[7] = asuint(t0); w[8] = gBlocker / 116u | 0x40000000u; w[9] = recordWord(gBlocker, 0); many = 1u; }
            }
            [loop] for (; many < 3u && along < far; many++)
            {
                RayDesc b = { o, along, d, far };
                QUERY(RAY_FLAG_NONE) q;
                q.TraceRayInline(scene1, RAY_FLAG_NONE, sun ? 0xE5u : LAMP_SEES, b);
                WALKS(q, 64u, sun ? stopsSun(r, q.CandidatePrimitiveIndex(), q.CandidateTriangleBarycentrics(), q.CandidateTriangleFrontFace(), q.CandidateInstanceID(), o + d * q.CandidateTriangleRayT())
                                  : stops(r, q.CandidatePrimitiveIndex(), q.CandidateTriangleBarycentrics(), q.CandidateInstanceID(), o + d * q.CandidateTriangleRayT()))
                if (q.CommittedStatus() != COMMITTED_TRIANGLE_HIT) break;
                w[7u + 3u * many] = asuint(q.CommittedRayT());
                w[8u + 3u * many] = BLOCKER(q) / 116u | (q.CommittedTriangleFrontFace() ? 0x80000000u : 0u);
                w[9u + 3u * many] = recordWord(BLOCKER(q), 0);
                along = q.CommittedRayT() + 0.003;
            }
        }
    }
    [unroll] for (uint k = 0; k < 4u; k++) world.Store4(row + k * 16u, uint4(w[4u * k], w[4u * k + 1u], w[4u * k + 2u], w[4u * k + 3u]));
}
// What the lamps chosen give, those that are seen.
// Where this pixel's light comes from: each part by how much it would bring to
// what faces it. That of the lamps by itself ("raised"), and asked of a pixel in
// four only ("gTells"), those too that lean away from the lamp.
#define LAMP_FACES 0.05
static float3 gFrom;
static bool gTells;
void cameFrom(float3 way, float3 n, float3 light) { gFrom += way * (lum(light) / max(dot(way, n), 0.15)); }
groupshared float3 gsCameFrom[16];
groupshared uint gsTally[256], gsNew[4]; // rays to each lamp, those that got there above
// The grain of ground. Each stone of asphalt leans another way, and in a wet street at night one pixel in ten has the light of ten, another one with each picture's shift. The
// denoiser takes that for noise, whatever is done to it: it left the road half of the lights it mirrors, and no glitter. (Two pictures of a reference have the same dots at the
// same stones.) So it is given what ground of the same kind without any grain would mirror, which is smooth and stays, and beside that how many times as much this very stone
// has: when it has made its picture, that comes back into it as fine as the finished picture is ("sparks.hlsl", render/sparks.rs). All of it is worked out by formula, the
// signs' light ("glints") and the lamps': both, "own" and "plain".
#define SPARKS (samples & 0x8000u) // somebody puts them back (paths.rs)
static Pixel gStone, gPlain;     // its own stone, and ground there without any
static float3 gOwnSigns, gPlainSigns;
groupshared float gsLean[64];    // how much each pixel's stone leans, the square of its tangent; below 0: it is none
Pixel stoneOf(Pixel m, float3 n)
{
    float nv = dot(n, m.back);
    if (nv < 0.02) { n = normalize(n + m.back * (0.02 - nv)); nv = max(dot(n, m.back), 0.02); }
    m.n = n; m.nv = nv; m.slant = sqrt(m.alpha * m.alpha * (1.0 - nv * nv) + nv * nv);
    return m;
}
// Without grain it is as much rougher as the stones around lean.
float plainAlpha(uint lane, float alpha)
{
    float2 sum = float2(0.0, 1e-6);
    int2 at = int2(lane & 7u, lane >> 3);
    [loop] for (uint k = 0u; k < 25u; k++)
    {
        int2 q = at + int2(k % 5u, k / 5u) - 2;
        float lean = all(q >= 0) && all(q < 8) ? gsLean[q.y * 8 + q.x] : -1.0;
        if (lean >= 0.0) sum += float2(lean, 1.0);
    }
    return sqrt(clamp(sum.x / sum.y + alpha * alpha, 1e-3, 1.0));
}
void grained(uint lane, Pixel m, float3 g)
{
    gStone = m;
    m.alpha = plainAlpha(lane, m.alpha); m.rough = sqrt(m.alpha);
    gPlain = stoneOf(m, g);
}
// What of a pixel mirrors its lamps, each part the way it faces: the surface itself, what else mirrors beside it, what lies on top, and ground there without its grain. For each lamp they
// are fetched one after the other: all of them at hand for each pixel, beside a lamp's own words, leave a card room for few pixels at a time.
#define LAYER_SELF 0u  // (it is at hand: here are the threads of what is woven, "much" beside them)
#define LAYER_OTHER 1u // which way it faces, how rough it is
#define LAYER_TOP 2u
#define LAYER_PLAIN 3u
groupshared float4 gsLayers[64u * 4u]; // (of hair 2 and 3 are the way it runs, how surely, its colour)
float4 layerWord(Pixel m) { return float4(m.n, m.rough); }
Pixel layerOf(uint k, uint lane, Pixel s)
{
    float4 v = gsLayers[lane + 64u * k];
    Pixel m = (Pixel)0;
    m.p = s.p; m.back = s.back;
    if (k == LAYER_SELF) { m.n = s.n; m.rough = s.rough; m.t = v.xyz; m.much = v.w; } else { m.n = v.xyz; m.rough = v.w; }
    m.alpha = max(m.rough * m.rough, 0.0025); m.nv = max(dot(m.n, m.back), 0.02);
    m.slant = stretch(m, m.alpha, m.back);
    return m;
}
// Keeps them, and says which there are, a bit for each. (That without its grain is worked out behind, "plainAlpha".)
uint layersOf(uint lane, Place o)
{
    gsLayers[lane + 64u * LAYER_SELF] = float4(o.s.t, o.s.much);
    gsLayers[lane + 64u * LAYER_OTHER] = layerWord(o.m);
    gsLayers[lane + 64u * LAYER_TOP] = o.s.hair ? float4(o.s.runs, o.s.sure) : layerWord(o.c);
    gsLayers[lane + 64u * LAYER_PLAIN] = float4(o.s.dye, 0.0);
    return (o.apart ? 1u << LAYER_OTHER : o.s.hair ? 0u : 1u << LAYER_SELF) | (o.coat ? 1u << LAYER_TOP : 0u);
}
// What a pixel's lamps give, all together: the light, that from behind something thin; the highlights, those of what lies on top, those of ground without its grain; from where.
struct Given { float3 light, back, gleam, over, plain, from; };
// "layers": which of them there are; "grain": which one has the grain (4: none); "ahead" ("aheadOf"): of light from behind, else below 0.
void lampGives(Lamp i, float3 much, Pixel s, uint lane, uint layers, uint grain, float ahead, inout Given o)
{
    float3 l, soft; float away, cosine;
    float3 bare = lampLight(i, s.p, s.n, LAMP_FACES, l, away, cosine) * much;
    if (!any(bare != 0.0) || !all(isfinite(bare))) return;
    bare /= max(cosine, LAMP_FACES);
    if (ahead >= 0.0) { bare *= sendsThrough(i.i); if (ahead > 0.0) bare *= straightOn(ahead, dot(l, s.back)); }
    float3 sharp = inside(i, s, 2.0 * s.nv * s.n - s.back, l, soft), fell = bare * soft * INV_PI;
    if (gTells && ahead < 0.0) o.from += l * lum(fell);
    fell *= cosine * spread(s, saturate(dot(s.n, l)), saturate(dot(normalize(l + s.back), s.back)));
    if (ahead >= 0.0) { o.back += fell; return; }
    o.light += fell;
    [branch] if (s.hair && cosine > 0.0)
    {
        // Threads, no smooth skin: each has two bands of light, a white one and one of its own colour. The title gives what is called light here the
        // hair's colour: that is taken out of the second. (The light that goes straight through: "flesh", people.hlsl.)
        float band;
        float4 runs = gsLayers[lane + 128u];
        float3 all_ = bare * min(cosine * 50.0, 1.0), dye = gsLayers[lane + 192u].xyz, own = hairFront(strand(l, s.back, runs.xyz), runs.w, s.rough, dye, saturate(i.size / max(away, 0.05)), band);
        o.light += all_ * soft * own / dye;
        o.gleam += all_ * sharp * band;
    }
    // What each layer mirrors goes by how that layer faces the lamp: a drop stands in the light of one that the paint under it turns away from.
    // (A tube's highlight has a place of its own on it, which "shine" goes by. So any of it may be above the surface.)
    bool tube = i.type == 2u, above = dot(s.g, l) > 0.0 || (tube && dot(s.g, i.at - s.p) + abs(dot(s.g, i.axis)) * 0.5 * f16tof32(i.cone >> 16) > 0.0);
    [loop] while (layers)
    {
        uint k = firstbitlow(layers);
        layers &= layers - 1u;
        if (k == LAYER_SELF && grain != LAYER_SELF && !tube ? !(cosine > 0.0) : !above) continue;
        Pixel m = layerOf(k, lane, s);
        float faces = tube ? 1.0 : saturate(dot(m.n, l));
        if (!(faces > 0.0)) continue;
        float3 r = 2.0 * m.nv * m.n - m.back, unused;
        if (k != LAYER_SELF) sharp = inside(i, m, r, l, unused);
        float3 its = bare * sharp * (faces * shine(i, m, r));
        if (k == LAYER_PLAIN) o.plain += its; else if (k == LAYER_TOP) o.over += its; else o.gleam += its;
    }
}
// What the lamps chosen give, those that are seen ("at"), and with "front" what is known of them too (OFF_SEEN).
void lampsLit(Pixel s, uint at, uint count, bool front, uint lane, uint layers, uint grain, float ahead, inout Given o)
{
    gClose = 1e-4; // (1 cm: with 10 the wall beside a light tube had little more than half of its light)
    bool apart = apartFrom(s);
    if (apart && gsOwnShade) front = false;
    uint4 those = world.Load4(at);
    // (One list of both: all that a lamp gives is worked out in one place, for all pixels of the group side by side.)
    uint todo = 0u;
    if (front) [unroll] for (uint r = 0u; r < SEEN_N; r++) todo |= gsRecAt[r] < gCount && seenSure(gsRec[r]) > 0.0 ? 1u << r : 0u;
    todo |= ((1u << min(count, 4u)) - 1u) << SEEN_N;
    [loop] while (todo)
    {
        uint n = firstbitlow(todo), i = NO_LAMP;
        todo &= todo - 1u;
        float3 much = 0.0;
        bool known = n < SEEN_N;
        if (known) { i = gsRecAt[n]; much = seenSure(gsRec[n]); }
        else
        {
            uint t = n - SEEN_N, v = select(t & 2u, select(t & 1u, those.w, those.z), select(t & 1u, those.y, those.x));
            if (v == 0u) continue;
            i = v & 255u;
            bool seen = !lampHidden(v);
            much = seen ? lampLeft(v) : 0.0;
            // (Next time its light is expected to be as much less as the glass takes: it is told as seen by so many of the rays.)
            if (v & LAMP_GLAZED) seen = rnd() < lum(much);
            if (front)
            {
                if (!apart) InterlockedAdd(gsTally[i], seen ? 65537u : 1u);
                uint k = recordOf(i);
                // (One that was in nobody's view for long, and asked for by one ray in thirty: this one says that it is now, and does not stand for all the others.)
                if (k < SEEN_N) much = (much - seenSure(gsRec[k])) * (seen && !apart && seenShut(gsRec[k]) ? SETTLED_ASKS : 1.0);
            }
            much *= lampWeight(v);
        }
        if (!any(much != 0.0)) continue;
        Lamp lamp = lampWhole(i);
        if (!(known && (lamp.clip & notFor(s.person)))) lampGives(lamp, much, s, lane, layers, grain, ahead, o);
    }
}
// What this frame's rays say of the lamps, for the next one: every record by a
// pixel of its own.
void seenTell(uint k)
{
    uint2 e = gsRec[k];
    uint i = gsRecAt[k];
    if (i >= gCount) { gsRec[k] = uint2(NO_LAMP, 0u); return; }
    uint tally = gsTally[i];
    float rays = float(tally & 65535u), got = float(tally >> 16), mean = seenMean(e), many = float(e.y & 255u), could = f16tof32(e.y >> 16);
    could = lerp(could, rays / (seenNeed(e) * (seenSettled(e) ? SETTLED_ASKS : 1.0)), 0.2);
    // Something came between, or went away.
    if ((rays >= 3.0 && abs(got / rays - mean) > 0.4) || (got > 0.0 && seenShut(e)) || (got < rays && seenSettled(e) && mean > 0.5)) many = min(many, 6.0);
    if (rays > 0.0) mean = (mean * many + got) / (many + rays);
    many = min(many + rays, 160.0);
    gsRec[k] = uint2((e.x & 255u) | uint(saturate(mean) * 4095.0 + 0.5) << 8, uint(many) | f32tof16(could) << 16);
}
float seenWorth(uint k) { return (gsRec[k].x & 255u) == NO_LAMP ? -1.0 : f16tof32(gsRec[k].y >> 16); }
// Then each lamp without one takes the least of four.
void seenKeep(uint k, uint at)
{
    uint2 e = gsRec[k];
    uint new_ = gsNew[k & 3u];
    if (new_ != 0u)
    {
        uint i = new_ & 255u, tally = gsTally[i], to = k & 3u;
        float rays = float(tally & 65535u), least = seenWorth(to);
        [unroll] for (uint n = 1u; n < 4u; n++) { float worth = seenWorth((k & 3u) + 4u * n); if (worth < least) { least = worth; to = (k & 3u) + 4u * n; } }
        if (to == k && rays * 0.7 > least)
            e = uint2(i | uint(float(tally >> 16) / rays * 4095.0 + 0.5) << 8, min(uint(rays), 160u) | f32tof16(rays) << 16);
    }
    world.Store2(at + k * 8u, e);
}
// ---------------------------------------------------- the light of whole tiles
// What bounces is found by few rays: from one frame to the next all of a tile of
// 8 x 8 pixels is a little too bright or too dark, and Ray Reconstruction, that
// takes away what differs from pixel to pixel, lets such squares through. How much
// falls on a tile is known better from the last frames: the pixels keep what makes
// them different from one another, and all together give that much.
#define EVEN_LONG 14.0
#define STRAY_LONG 8.0
bool evenFlat(float3 p, float3 at, float3 facing_) { return abs(dot(p - at, facing_)) < 0.01 + 0.004 * length(at); }
bool evenLike(float3 p, float3 n, float3 at, float3 facing_) { return dot(n, facing_) > 0.94 && evenFlat(p, at, facing_); }
groupshared float4 gsFound[64]; // what the rays of this frame found; how many
groupshared float4 gsGiven[64]; // what the pixels give; the square of the first
groupshared float3 gsAt, gsFacing;
groupshared float gsDeep, gsApart[64]; // ; the square of what a pixel gives
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void evenFind(uint3 id : SV_DispatchThreadID, uint lane : SV_GroupIndex, uint3 group : SV_GroupID)
{
    header();
    if (any(group.xy * 8u >= gFull) || gFull.x * gFull.y > PIXELS) return;
    uint2 mid = min(group.xy * 8u + 3u, gFull - 1u);
    uint side = gTick & 1u, i;
    if (lane == 0u)
    {
        uint2 g = world.Load2(OFF_FG + (mid.y * gFull.x + mid.x) * 16u);
        float z = asfloat(g.x);
        gsDeep = z > 0.0 && z < FAR_FADE ? z : 0.0; gsAt = 0.0; gsFacing = 0.0;
        float own;
        if (gsDeep > 0.0) { gsAt = viewRay(mid) * z; gsFacing = planeAt(mid.y * gFull.x + mid.x, own); }
    }
    gsFound[lane] = 0.0; gsGiven[lane] = 0.0; gsApart[lane] = 0.0;
    GroupMemoryBarrierWithGroupSync();
    if (gsDeep > 0.0 && all(id.xy < gFull))
    {
        uint index = id.y * gFull.x + id.x, given = world.Load(evenPart(index));
        float4 own = unpackHalf4(world.Load2(heldAt(index, side))); // (its last part: whether anything was found, "settle")
        float z = asfloat(world.Load(OFF_FG + index * 16u)), unused_;
        if (own.w > 0.5 && given && z > 0.0 && z < FAR_FADE && evenLike(viewRay(id.xy) * z, planeAt(index, unused_), gsAt, gsFacing))
        {
            float3 x = own.rgb;
            gsFound[lane] = float4(x, 1.0); gsGiven[lane] = float4(unpack9(given), lum(x) * lum(x)); gsApart[lane] = lum(gsGiven[lane].rgb) * lum(gsGiven[lane].rgb);
        }
    }
    GroupMemoryBarrierWithGroupSync();
    if (lane < 8u) [unroll] for (i = 1u; i < 8u; i++) { gsFound[lane] += gsFound[lane + 8u * i]; gsGiven[lane] += gsGiven[lane + 8u * i]; gsApart[lane] += gsApart[lane + 8u * i]; }
    GroupMemoryBarrierWithGroupSync();
    if (lane != 0u) return;
    float4 found = gsFound[0], given_ = gsGiven[0];
    float apart = gsApart[0];
    [unroll] for (i = 1u; i < 8u; i++) { found += gsFound[i]; given_ += gsGiven[i]; apart += gsApart[i]; }
    uint to = evenAt(group.xy, gFull.x, side), by_ = evenAt(group.xy, gFull.x, 2u);
    float n = found.w;
    if (n < 12.0 || !all(isfinite(found)) || !all(isfinite(given_))) { world.Store4(to, 0u); world.Store2(by_, 0u); return; }
    float3 now = found.rgb / n, have = given_.rgb / n;
    float l = lum(now), chance = sqrt(max(given_.w / n - l * l, 0.0) / n);
    // The same place in the last frame.
    Camera old = gOld;
    axes(FACT_OLD);
    float3 moved = gCam.position - old.position, p = gsAt + moved, before = 0.0;
    float deep = dot(p, gZ), all_ = 0.0, frames = 0.0, strays = 0.0;
    float2 was = (float2(dot(p, gX), -dot(p, gY)) / max(deep, 1e-4) * 0.5 + 0.5) * float2(gFull) / 8.0 - 0.5, f = frac(was);
    int2 first = int2(floor(was));
    if (deep > 0.05)
        [unroll] for (i = 0u; i < 4u; i++)
        {
            int2 q = first + int2(i & 1u, i >> 1);
            if (any(q < 0) || any(q >= int2((gFull + 7u) >> 3))) continue;
            uint4 v = world.Load4(evenAt(uint2(q), gFull.x, side ^ 1u));
            float many = f16tof32(v.y >> 16), z = asfloat(v.z);
            if (!(many > 0.0) || !(z > 0.0)) continue;
            float2 ndc = (float2(min(uint2(q) * 8u + 3u, gFull - 1u)) + 0.5) / float2(gFull) * 2.0 - 1.0;
            float3 there = (old.z + old.x * ndc.x - old.y * ndc.y) * z - moved;
            if (!evenLike(gsAt, gsFacing, there, unpackNormal(v.w))) continue;
            float w = ((i & 1u) ? f.x : 1.0 - f.x) * ((i >> 1) ? f.y : 1.0 - f.y) + 1e-3;
            before += float3(f16tof32(v.x & 65535u), f16tof32(v.x >> 16), f16tof32(v.y & 65535u)) * w; frames += many * w; all_ += w;
            strays += f16tof32(world.Load(evenStray(uint2(q), gFull.x, side ^ 1u))) * w;
        }
    if (all_ > 0.0)
    {
        float as_ = gCam.exposure / (all_ * max(old.exposure, 1e-20));
        before *= as_; strays *= as_; frames /= all_;
        // More than chance makes: the light changed. A light that few rays find is not
        // in most frames, and those 64 pixels alike look sure of it: by how much this
        // tile strays from one frame to the next has to be remembered. A real change
        // adds no more to that than what was allowed, and is still followed at once.
        float off = abs(lum(before) - l), free = 3.0 * max(chance, strays) + 0.08 * l;
        if (off > free) frames = min(frames, 2.0);
        strays = lerp(strays, min(off, free), 1.0 / STRAY_LONG);
        now = lerp(before, now, 1.0 / (frames + 1.0));
        frames = min(frames + 1.0, EVEN_LONG);
    }
    else frames = 1.0;
    uint3 h = f32tof16(min(now, 65000.0));
    world.Store4(to, uint4(h.x | h.y << 16, h.z | f32tof16(frames) << 16, asuint(gsDeep), packNormal(gsFacing)));
    // (And how far apart the pixels are, "turnsOf".)
    apart = sqrt(max(apart / n - lum(have) * lum(have), 0.0));
    world.Store(evenStray(group.xy, gFull.x, side), f32tof16(min(strays, 60000.0)) | f32tof16(apart < 60000.0 ? apart : 60000.0) << 16);
    // By how much the pixels have to change to give that.
    float3 least = 0.02 * (lum(now) + lum(have)) + 1e-9, by = clamp((now + least) / (have + least), 0.4, 2.5);
    float calm = 1.0 - smoothstep(0.35, 0.85, apart / max(lum(have), 1e-6));
    h = f32tof16(lerp(1.0, by, saturate((frames - 1.0) / 4.0) * calm));
    world.Store2(by_, uint2(h.x | h.y << 16, h.z | (frames > 1.0 ? 0x3c000000u : 0u)));
}
// From one tile to the next without a step.
groupshared float4 gsBy[9]; // by how much; whether it is known
groupshared float3 gsTile[9]; // where it is, seen from here
groupshared float3 gsTurned[9];
groupshared float gsTileLum[9];
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void even(uint3 id : SV_DispatchThreadID, uint lane : SV_GroupIndex, uint3 group : SV_GroupID)
{
    header();
    if (any(group.xy * 8u >= gFull) || gFull.x * gFull.y > PIXELS) return;
    if (lane < 9u)
    {
        int2 q = int2(group.xy) + int2(lane % 3u, lane / 3u) - 1;
        gsBy[lane] = 0.0; gsTile[lane] = 0.0; gsTurned[lane] = 0.0; gsTileLum[lane] = 0.0;
        if (all(q >= 0) && all(q < int2((gFull + 7u) >> 3)))
        {
            uint2 by = world.Load2(evenAt(uint2(q), gFull.x, 2u));
            if (by.y >> 16)
            {
                uint4 v = world.Load4(evenAt(uint2(q), gFull.x, gTick & 1u));
                gsBy[lane] = float4(f16tof32(by.x & 65535u), f16tof32(by.x >> 16), f16tof32(by.y & 65535u), 1.0);
                gsTile[lane] = viewRay(min(uint2(q) * 8u + 3u, gFull - 1u)) * asfloat(v.z); gsTurned[lane] = unpackNormal(v.w);
                gsTileLum[lane] = lum(float3(f16tof32(v.x & 65535u), f16tof32(v.x >> 16), f16tof32(v.y & 65535u)));
            }
        }
    }
    GroupMemoryBarrierWithGroupSync();
    if (any(id.xy >= gFull) || gsBy[4].w == 0.0) return;
    uint index = id.y * gFull.x + id.x;
    uint3 given = world.Load3(evenPart(index));
    float unused_;
    if (!given.x || !evenLike(viewRay(id.xy) * depthAt(int2(id.xy)), planeAt(index, unused_), gsTile[4], gsTurned[4])) return;
    float3 part = unpack9(given.z) * asfloat(given.y);
    float2 at = (float2(id.xy & 7u) - 3.0) / 8.0;
    int2 step_ = int2(at.x < 0.0 ? -1 : 1, at.y < 0.0 ? -1 : 1);
    at = abs(at);
    float3 by = 0.0; float all_ = 0.0;
    [unroll] for (uint j = 0; j < 4u; j++)
    {
        uint t = uint(4 + ((j & 1u) ? step_.x : 0) + ((j >> 1) ? 3 * step_.y : 0));
        if (gsBy[t].w == 0.0 || (t != 4u && !evenLike(gsTile[t], gsTurned[t], gsTile[4], gsTurned[4]))) continue;
        float lw = t == 4u ? 1.0 : saturate(2.5 - max(gsTileLum[t], gsTileLum[4]) / max(min(gsTileLum[t], gsTileLum[4]), 1e-6));
        float w = ((j & 1u) ? at.x : 1.0 - at.x) * ((j >> 1) ? at.y : 1.0 - at.y) * lw;
        by += gsBy[t].rgb * w; all_ += w;
    }
    float4 light = unpackHalf4(world.Load2(OFF_LIGHT + index * 8u));
    if (light.w > 0.5 || !(all_ > 0.0)) return;
    light.rgb = max(light.rgb + part * (by / all_ - 1.0), 0.0);
    if (all(isfinite(light.rgb))) world.Store2(OFF_LIGHT + index * 8u, packHalf4(light.rgb, light.w));
}
// What the mirror's ways of the pixels around found, for this one's too. In asphalt wet at night a lamp stands as a long streak of glitter, and one way in
// tens finds it, a hundred times as bright as the streak is then: what takes the noise off the picture took that for a stray dot, and the street had a third
// of its light. What a way found lies at its end, for all who see that: it is asked how much of it this place mirrors to the eye, by how likely its own pixel
// and this one were to go there (Veach's rule for each of the others and this one, an equal part of each pair's light: with one sum for all of them every one
// is asked about every end, for hardly less noise). It gives the same light on the mean as its own way alone.
#define GLITTER_N 4u      // so many around (eight cost twice as much for a quarter less noise at most)
#define GLITTER_FAR 10.0  // how far around, in pixels of a picture 720 high
#define GLITTER_APART 4.0 // an end has to be so many times as far as that: closer by, what hides it from one need not hide it from the other
// Which spots a pixel's tile asks, and how often: what is left are its mirror's own.
// ("lowLit", "highLit": of which of them "glints" has the light.)
struct Asks { uint4 low, high; float4 one, two; float left; bool4 lowLit, highLit; };
Asks asksOf(uint2 pixel)
{
    Asks a;
    uint at = nearbyAt(pixel >> 3) + 32u;
    a.low = world.Load4(at); a.high = world.Load4(at + 16u);
    a.one = float4((a.low >> 12) & 16383u) / 32768.0; a.two = float4((a.high >> 12) & 16383u) / 32768.0;
    a.left = 1.0 - dot(a.one, 1.0) - dot(a.two, 1.0);
    a.lowLit = false; a.highLit = false;
    return a;
}
// Whether what the way "v" met is a spot whose light "glints" has.
bool isLit(Asks a, uint4 v)
{
    uint spot = (v.w >> 16) & (SPOTS - 1u);
    return (v.w & GLITTER_MET) && (any(and(a.lowLit, (a.low & (SPOTS - 1u)) == spot)) || any(and(a.highLit, (a.high & (SPOTS - 1u)) == spot)));
}
// Whether that is one the tile has not on its list: all of its tile know its light together ("rest").
bool isCrowd(Asks a, uint4 v)
{
    uint spot = (v.w >> 16) & (SPOTS - 1u);
    return GLINTS && (v.w & GLITTER_MET) && !any(and(a.one > 0.0, (a.low & (SPOTS - 1u)) == spot)) && !any(and(a.two > 0.0, (a.high & (SPOTS - 1u)) == spot));
}
// How likely one of them goes where the way "v" ended, as seen from where that began: if that is a spot.
float asked(Asks a, uint4 v)
{
    if (!(v.w & GLITTER_SPOT)) return 0.0;
    uint spot = (v.w >> 16) & (SPOTS - 1u);
    return (dot(a.one, float4((a.low & (SPOTS - 1u)) == spot)) + dot(a.two, float4((a.high & (SPOTS - 1u)) == spot))) * exp2(float(v.z >> 16) / 1900.0 - 4.0);
}
float3 glitterWay(uint4 v) { return unpackNormal((v.x & 4095u) << 4 | 8u | ((v.x >> 12) & 4095u) << 20 | 0x80000u); }
int2 glitterBeside(uint2 at, uint i, float turned, float off)
{
    float2 way;
    sincos(6.28318530718 * turned + 2.39996323 * float(i + 1u), way.y, way.x);
    return int2(at) + int2(round(way * (off * sqrt((float(i) + 0.5) / float(GLITTER_N)))));
}
// (Those that take turns ask the ones that have a way in this frame, and who has none the one right beside it first.)
int2 glitterFrom(uint2 at, uint i, float turned, float off, uint own)
{
    int2 q = glitterBeside(at, i, turned, off);
    if (!(own & GLITTER_TURN)) return q;
    if (i == 0u && !(own & GLITTER_IS)) q = int2(at);
    return turnsAt(uint2(q)) ? q : int2(q.x ^ 1, q.y);
}
void glitter(uint2 at, uint index, Asks mine, uint4 own, float chance, Lobe lobe, Pixel s, Pixel by, inout float3 light)
{
    float sent = own.w & GLITTER_IS ? 1.0 : 0.0; // (whether it has a way of its own at all: only then does it count how likely that was)
    float turned = float(hash32(index ^ 0x3c6ef372u) >> 8) * 0x1p-24 + float(gTick & 1023u) * 0.6180339887, off = GLITTER_FAR * float(gFull.y) / 720.0;
    uint good = 0u, i, has[GLITTER_N];
    float deep[GLITTER_N];
    [unroll] for (i = 0u; i < GLITTER_N; i++)
    {
        int2 q = glitterFrom(at, i, turned, off, own.w);
        uint which = uint(q.y) * gFull.x + uint(q.x);
        deep[i] = asfloat(world.Load(OFF_FG + which * 16u)); has[i] = select(or(any(q < 0), any(q >= int2(gFull))), 0u, world.Load(glitterAt(which) + 12u));
    }
    [unroll] for (i = 0u; i < GLITTER_N; i++)
    {
        int2 q = glitterFrom(at, i, turned, off, own.w);
        good |= and(and(deep[i] > 0.0, abs(dot(viewRay(uint2(q)) * deep[i] - s.p, s.g)) <= 0.02 + 0.01 * s.z), (has[i] & GLITTER_IS) != 0u) ? 1u << i : 0u;
    }
    float many = float(countbits(good));
    // Its own way: where that ends (at the sky: which way that is), how far off squared (0: at the sky), and what it brings, before it is known how much of it counts.
    float dist = f16tof32(own.z & 65535u), far = 0.0, counted = 0.0;
    float3 end = glitterWay(own), sum = 0.0, brings = 0.0;
    if (isLit(mine, own)) chance = 0.0;
    if (chance > 0.0)
    {
        brings = unpack9(own.y) * (shadowing(by, end) * lobeChance(lobe, end));
        if (dist <= 5000.0) { end = s.p + end * dist; far = dist * dist; }
        if (!good) sum = brings / chance;
    }
    [loop] while (good)
    {
        i = firstbitlow(good);
        good &= good - 1u;
        int2 q = glitterFrom(at, i, turned, off, own.w);
        float3 from = viewRay(uint2(q)) * depthOf(q), apart = from - s.p;
        uint4 v = world.Load4(glitterAt(uint(q.y) * gFull.x + uint(q.x)));
        Asks its = asksOf(uint2(q));
        float3 n = endFace(v.w & 65535u), back = -normalize(from);
        float alpha = max(mirrorSpread(float(v.x >> 24) / 255.0), LOBE_LEAST), a2 = alpha * alpha, nv = max(dot(n, back), 0.02), near_ = GLITTER_APART * GLITTER_APART * dot(apart, apart);
        its.left *= INV_PI * a2 * 0.5 / (nv + sqrt(a2 * (1.0 - nv * nv) + nv * nv));
        // How likely it was to go where this one's way ended.
        if (chance > 0.0)
        {
            float theirs = 0.0;
            if ((!(far > 0.0) || near_ < far) && !isCrowd(its, own))
            {
                float3 d = end;
                float turn = 1.0;
                if (far > 0.0) { d -= from; float d2 = max(dot(d, d), 1e-8); d *= rsqrt(d2); turn = far / d2; }
                if (dot(d, n) > 0.0)
                {
                    float c = dot(n, normalize(d + back)), e = c * c * (a2 - 1.0) + 1.0;
                    theirs = asked(its, own) + its.left * turn / max(e * e, 1e-12);
                }
            }
            counted += 1.0 / (many * theirs + chance);
        }
        // And what its own found, for this one.
        float long_ = f16tof32(v.z & 65535u);
        if (!v.y || !(long_ > 0.0) || isLit(mine, v) || isCrowd(mine, v)) continue;
        float3 to = glitterWay(v), d = to;
        if (!(dot(to, n) > 0.0)) continue;
        float turn = 1.0;
        if (long_ <= 5000.0)
        {
            d = from + to * long_ - s.p;
            float d2 = max(dot(d, d), 1e-8);
            if (near_ >= d2 && sent > 0.0) continue; // (who has none of its own takes that too, or what stands right on the ground would be lost)
            d *= rsqrt(d2); turn = d2 / (long_ * long_);
        }
        if (!(dot(d, by.n) > 0.0)) continue;
        float c = dot(n, normalize(to + back)), e = c * c * (a2 - 1.0) + 1.0, here = lobeChance(lobe, d);
        // (One without a way of its own takes what is there of theirs. Where it faces a way that they hardly do, one of theirs would stand for very much: no more than for ten.)
        float all1 = many * (asked(its, v) + its.left / max(e * e, 1e-12)) * turn;
        if (sent > 0.0) all1 += asked(mine, v) * turn + mine.left * here; else all1 = max(all1, 0.1 * mine.left * here);
        if (all1 > 0.0) sum += unpack9(v.y) * (shadowing(by, d) * here / all1);
    }
    if (many > 0.0) sum += brings * (counted / many);
    if (all(isfinite(sum))) light = sum / max(gCam.exposure, 1e-20);
}
// What glows in dull mirrors, without chance. The grain of wet asphalt mirrors a sign as glitter, and each glint of it is there in every frame. Ray Reconstruction keeps
// what stays and takes for noise what comes and goes: ways that go to one of eight spots by chance and to one more by the mirror found all of that light on the mean,
// and on the screen there was two thirds of it. But all that is known by chance is how much light of a spot gets to the ground there, and that is much the same for
// all of a tile: the grain is in which way each pixel faces, and that is known. So the ways of a tile tell together how much comes from each of its spots, the tile
// remembers that for some frames ("OFF_FLUX"), and each pixel has the light of all eight of them in its mirror, by how much of light from there that sends to the eye.
// Then only what is no such spot is for the ways of the mirror itself ("glitter"). (Light by a formula, and what hides it by rays: Heitz, Hill and McGuire 2018,
// "Combining analytic direct illumination and stochastic shadows". In the same sums on a processor, a street's signs in asphalt of roughness 0.2 to 0.5, each pixel
// strays by a tenth from one frame to the next and not by one and a half times its light, and a mean of logarithms keeps 0.97 of that and not 0.28. The formula itself
// is within 0.02.)
// How much a tile knows of a spot is how many ways it has sent there, and not for how many frames it asks. By frames, a tile that sent one way in ten thousand to a
// far neon tube counted for as much as one that sent every fifth: and when that lone way met it, it stood for all the others that never went, a thousand times the
// light, for seconds. A drive at night had magenta patches as wide as a lane from a tube three pixels wide. By ways, each brings no more than the tube has where
// it is seen, and both sums stay without bias, for how many go there is settled before they do.
// And what it knows is how bright the spot is on the mean, all over the ellipsoid it is seen as, and not how much light of it there is on the ground: down a street a
// tile is ten metres long, its near end lies right below a sign and the far end is where that is mirrored, with a tenth of the light. The mean of the two made each
// sign up to twice as bright in the road as it is.
// Few ways say little: a tile sends one in a hundred to a signal that gives it a hundredth of its light, and the lone pixel whose way met it had a hundred times that,
// a green dot which Ray Reconstruction made a patch of when the camera moved fast. But all tiles together send it hundreds in each frame, and what these bring on
// the mean ("OFF_POOL") is what one tile may expect. It goes by that at first, and by what it found itself the more it finds: a car that stands between is noticed.
#define FLUX_SURE 12.0 // from so many ways on what they found is believed where nobody can say what to expect: less is left to the mirror's own ("glitter")
#define FLUX_FINDS 6.0 // and with that this many finds count for as much as what is expected
#define FLUX_LONG 12.0 // and half of this frame's count for as much as so many frames before
#define FLUX_LEAST 0.5 // how much wider a mirror blurs than the spot is, squared: one that shows what is on the sign, a puddle, finds that itself
#define REST_LONG 96.0  // what stands on no list is known for so many frames,
#define REST_TURNS 1.0  // and for as much less as the eye goes on, in parts of how far away the ground is
#define FLUX_SPREAD 0.3 // how much of the kernel that takes over the last frame's is one tile wider: the ways of the tiles around count too
groupshared float4 gsFlux[9u * TILE_SHOWN]; // of nine tiles of the last frame, for each spot of this one: how bright it is, from how many ways that is known
groupshared float2 gsFluxFrom;              // where the middle of this tile was, in tiles from the middle of the first of those nine; below 0: nowhere
groupshared int2 gsFluxFirst;
groupshared float gsFluxAs;                 // by how much more light is exposed now
groupshared float gsRestKeeps;              // how much of what is known of the lights on no list still counts, by how far the eye has gone
groupshared uint gsFluxMet[TILE_SHOWN];     // when a ray met the spot last
groupshared uint2 gsFluxIs[TILE_SHOWN];     // the name it has, and the one it had when it was nearer or farther away (NO_SPOT: none, 0x80000000: nor)
groupshared float4 gsFluxTurn[TILE_SHOWN];  // its colour, if it has just changed ("signs"), by how much brighter it is now; w: whether
groupshared float3 gsGave[64];              // how bright each pixel's way found
groupshared uint gsGaveFrom[64];            // from which spot (one more than its place, 0: none), and from bit 16 on 1 for each spot above the pixel's ground
groupshared float4 gsFluxGuess[TILE_SHOWN]; // how bright it should be by what all know, for how many ways that stands (0: nobody knows)
groupshared float gsFluxAll[TILE_SHOWN];    // how bright it is where it glows, 0: not known
// (The number of ways in 8 bits, up to a thousand, rounded up or down by chance: always the same way it would stand still far from where it belongs.)
float fluxWays(uint v) { return v ? exp2((float(v) - 96.0) / 16.0) : 0.0; }
uint fluxCode(float ways, float chance) { return ways > 0.0 ? uint(clamp(log2(ways) * 16.0 + 96.0 + chance, 1.0, 255.0)) : 0u; }
uint fluxId(uint i) { return shownWhich(gsShown[i]) | ((gsShownIs[i].w >> 24) & 7u) << 12; }
// Before the first wait of all: what the tile asked for, and where it was.
void fluxFirst(uint2 tile, uint lane)
{
    gsFlux[lane] = 0.0; gsGave[lane] = 0.0; gsGaveFrom[lane] = 0u;
    if (lane >= TILE_SHOWN) return;
    gsFlux[64u + lane] = 0.0;
    uint v = world.Load(nearbyAt(tile) + 32u + lane * 4u);
    shownLoad(lane, v);
    uint4 head = world.Load4(spotAt(shownWhich(v)));
    gsFluxMet[lane] = head.y; gsFluxTurn[lane] = 0.0;
    // A sign that comes nearer than 20 m is another spot from that frame on ("spotSize"), and for as long as tiles remembered the one it had been the road had it twice.
    // So of two that are the same only the one is there that a ray met last, and it has what was known of the other ("fluxLast").
    uint born = world.Load(spotAt(shownWhich(v)) + 60u);
    gsFluxIs[lane] = shownChance(v) > 0.0 ? uint2(fluxId(lane), born >> 15 ? born & 0x7fffu : 0x80000000u) : NO_SPOT;
    [branch] if (head.w & 8u)
    {
        float3 hue = spotHue(world.Load(spotAt(shownWhich(v)) + 92u));
        hue.z = saturate(1.0 - hue.x - hue.y);
        gsFluxTurn[lane] = float4(hue * (f16tof32(head.w >> 16) / max(felt(hue), 1e-3)), 1.0);
    }
    gsFluxGuess[lane] = 0.0; gsFluxAll[lane] = 0.0;
    [branch] if (gsFluxIs[lane].x != NO_SPOT)
    {
        float3 hue = spotHue(world.Load(spotAt(shownWhich(v)) + 92u));
        float2 all_ = asfloat(world.Load2(OFF_POOL + shownWhich(v) * 16u));
        gsFluxAll[lane] = hue.z * gLevel;
        hue.z = saturate(1.0 - hue.x - hue.y);
        // (What no ray meets is out.)
        if (gTick - head.y <= 4u && all_.y >= FLUX_SURE) gsFluxGuess[lane] = float4(hue * (all_.x * gsFluxAll[lane] / max(felt(hue), 1e-3)), clamp(FLUX_FINDS / max(all_.x, 1e-3), FLUX_SURE, 10.0 * FLUX_SURE));
    }
    if (lane != 0u) return;
    uint2 mid = min(tile * 8u + 4u, gFull - 1u);
    float z = depthOf(int2(mid)), deep;
    Camera old;
    float3 moved;
    float2 at;
    gsFluxFrom = -1.0; gsFluxFirst = 0; gsFluxAs = 0.0; gsRestKeeps = 0.0;
    if (!(z > 0.0) || z >= FAR_FADE || !wasAt(viewRay(mid) * z, old, moved, at, deep)) return;
    // (The middle of a tile is four pixels from its edge, and so is that of the pixel here from its own.)
    float2 was = float2(tile) + (at * float2(gFull) - (float2(mid) + 0.5)) / 8.0;
    gsFluxFirst = int2(floor(was - 0.4375));
    gsFluxFrom = was - float2(gsFluxFirst); gsFluxAs = gCam.exposure / old.exposure;
    // (Seen from elsewhere the ground there mirrors something else, and other lights are on its list: what was true a second ago made it half as bright again.)
    gsRestKeeps = max((1.0 - 1.0 / REST_LONG) * (1.0 - REST_TURNS * length(moved) / z), 0.5);
}
// Whether a tile knew it by that name in the last frame.
bool fluxHas(uint at, uint is)
{
    bool has = false;
    [loop] for (uint i = 0u; i < TILE_SHOWN; i++) { uint v = world.Load(at + i * 8u); has = has || (v && (v & 0x7fffu) == is && (v >> 23) == ((gTick - 1u) & 255u) + 1u); }
    return has;
}
// Before the second: what nine tiles of the last frame knew of those spots.
void fluxLast(uint lane)
{
    if (lane >= 36u || !(shownShare() > 0.0)) return;
    // Which are the same as another one, and whether that is the one that is met now.
    uint also[TILE_SHOWN], j;
    [loop] for (uint a = 0u; a < TILE_SHOWN; a++)
    {
        also[a] = gsFluxIs[a].y;
        [loop] for (j = 0u; j < TILE_SHOWN; j++)
        {
            if (j == a || !(gsFluxIs[j].x == gsFluxIs[a].y || gsFluxIs[j].y == gsFluxIs[a].x)) continue;
            also[a] = gsFluxMet[j] > gsFluxMet[a] ? NO_SPOT : gsFluxIs[j].x;
            if (also[a] == NO_SPOT) break;
        }
    }
    if (lane < TILE_SHOWN && also[lane] == NO_SPOT) { gsFluxGuess[lane] = 0.0; gsFluxAll[lane] = 0.0; }
    if (!(gsFluxFrom.x >= 0.0)) return;
    [unroll] for (uint two = 0u; two < 2u; two++)
    {
        uint k = lane * 2u + two, t = k / TILE_SHOWN;
        int2 q = gsFluxFirst + int2(t % 3u, t / 3u);
        if (any(q < 0) || any(q >= int2((gFull + 7u) >> 3))) continue;
        uint row = fluxAt(uint2(q), gFull.x, (gTick & 1u) ^ 1u);
        uint2 v = world.Load2(row + (k % TILE_SHOWN) * 8u);
        if (!v.x || (v.x >> 23) != ((gTick - 1u) & 255u) + 1u) continue;
        [loop] for (uint i = 0u; i < TILE_SHOWN; i++)
            // (By the name it had only where nobody knew it by its own yet. Both stay on the list for a while, and the nothing that is found of the old one took the place of
            // what was known of the new one in every frame: a sign that had just come nearer or gone farther away was half as bright again in the road, and noisy.)
            if (also[i] != NO_SPOT && (gsFluxIs[i].x == (v.x & 0x7fffu) || (also[i] == (v.x & 0x7fffu) && !fluxHas(row, gsFluxIs[i].x))))
            {
                // (Of one that has another colour now what is known is how much of it comes here. That stays, and is little enough for what is found from now on.)
                float4 its = float4(unpack9(v.y) * gsFluxAs, fluxWays((v.x >> 15) & 255u)), turn = gsFluxTurn[i];
                gsFlux[t * TILE_SHOWN + i] = turn.w > 0.0 ? float4(turn.rgb * felt(its.rgb), min(its.w, 1.5 * FLUX_SURE)) : its;
            }
    }
}
// What was known of one of them at a place, "x" and "y" how much each of three rows of tiles counts for: the light, from how many ways.
float4 fluxThere(uint i, float3 x, float3 y)
{
    float4 sum = 0.0;
    float turns = 0.0;
    [unroll] for (uint t = 0u; t < 9u; t++)
    {
        float4 v = gsFlux[t * TILE_SHOWN + i];
        float w = x[t % 3u] * y[t / 3u];
        turns += w * v.w; sum += float4(v.rgb, 1.0) * (w * v.w);
    }
    return sum.w > 0.0 ? float4(sum.rgb / sum.w, turns) : 0.0;
}
float3 fluxBeside(float x) { return max(1.0 - abs(float3(0.0, 1.0, 2.0) - x), 0.0); }
// How much each of three rows of tiles counts for what this one takes over.
void fluxRows(out float3 x, out float3 y)
{
    float2 d = gsFluxFrom - 1.0;
    x = lerp(fluxBeside(gsFluxFrom.x), max(float3(0.5 * sq(0.5 - d.x), 0.75 - d.x * d.x, 0.5 * sq(0.5 + d.x)), 0.0), FLUX_SPREAD);
    y = lerp(fluxBeside(gsFluxFrom.y), max(float3(0.5 * sq(0.5 - d.y), 0.75 - d.y * d.y, 0.5 * sq(0.5 + d.y)), 0.0), FLUX_SPREAD);
}
// The same for a pixel, by the four tiles around it.
float4 fluxHere(uint i, float2 at)
{
    uint2 b = uint2(at);
    float2 f = at - float2(b);
    uint k = (b.y * 3u + b.x) * TILE_SHOWN + i;
    float4 v0 = gsFlux[k], v1 = gsFlux[k + TILE_SHOWN], v2 = gsFlux[k + 3u * TILE_SHOWN], v3 = gsFlux[k + 4u * TILE_SHOWN];
    float4 w = float4((1.0 - f.x) * (1.0 - f.y), f.x * (1.0 - f.y), (1.0 - f.x) * f.y, f.x * f.y) * float4(v0.w, v1.w, v2.w, v3.w);
    float all_ = dot(w, 1.0);
    return all_ > 0.0 ? float4((v0.rgb * w.x + v1.rgb * w.y + v2.rgb * w.z + v3.rgb * w.w) / all_, all_) : 0.0;
}
// How much of light from "l", "wide" as it is seen, a stone sends to the eye, taken for as much rougher as that is wide.
float sends(Pixel m, float a2, float3 l, float wide)
{
    float nl = dot(l, m.n);
    if (!(nl > 0.0)) return 0.0;
    float wider = a2 + 0.125 * min(wide * INV_PI, 1.0), c = dot(m.n, normalize(l + m.back)), e = c * c * (wider - 1.0) + 1.0, o2 = m.alpha * m.alpha;
    float gives = INV_PI * wider / max(e * e, 1e-12) * 0.5 / (m.nv + sqrt(wider + (1.0 - wider) * m.nv * m.nv));
    nl = max(nl, 1e-4);
    return min(gives * wide, 1.0) * smithLeft(nl, sqrt(o2 * (1.0 - nl * nl) + nl * nl), m.nv, m.slant);
}
// The light of those that are known, in the mirror of a pixel, "in_" of its tile. ("mine": which those are. "own", "chance": what its own way found, and how likely that
// one was to go there, for the tile.)
void glints(uint2 in_, uint lane, Lobe lobe, float3 p, float3 g, uint4 own, float chance, inout Asks mine)
{
    float2 at = gsFluxFrom + (float2(in_) - 3.5) / 8.0;
    float3 brought = unpack9(own.y);
    float a2 = lobe.alpha * lobe.alpha;
    float met_ = 1.0;
    uint above = 0u, from = 0u, lit = 0u, met = own.w & GLITTER_MET ? (own.w >> 16) & (SPOTS - 1u) : 0xffffffffu;
    [loop] for (uint i = 0u; i < TILE_SHOWN; i++)
    {
        float asks = shownChance(gsShown[i]);
        if (!(asks > 0.0)) continue;
        Spot s = shownSpot(i, p);
        float3 v = ballOf(s, s.to);
        float v2 = dot(v, v), d2 = dot(s.to, s.to), k2 = v2 / d2;
        if (!(v2 > SPOT_OUT) || !isfinite(v2) || !(dot(s.to, g) > 0.0)) continue;
        // How large it is seen. (A way that met it past the edge of its ellipsoid counts as if a quarter as many went there: no more dots.)
        float wide = min(6.28318530718 * ballCone(v2) * k2 * sqrt(k2) / (s.i.x * s.i.y * s.i.z), 6.28318530718);
        above |= 1u << i;
        if (shownWhich(gsShown[i]) == met) { from = i + 1u; chance = max(chance, 0.25 * asks / wide); met_ = wide; }
        if (a2 < FLUX_LEAST * INV_PI * wide) continue;
        float4 flux = gsFluxFrom.x >= 0.0 ? fluxHere(i, at) : 0.0, guess = gsFluxGuess[i];
        if (guess.w > 0.0) flux.rgb = lerp(flux.rgb, guess.rgb, 1.0 / (1.0 + sq(flux.w / guess.w)));
        else if (!(flux.w >= FLUX_SURE)) continue;
        lit |= 1u << i;
        float3 l = s.to * rsqrt(d2);
        gOwnSigns += flux.rgb * sends(gStone, a2, l, wide);
        gPlainSigns += flux.rgb * sends(gPlain, gPlain.alpha * gPlain.alpha, l, wide);
    }
    gsGave[lane] = from && chance > 0.0 ? brought / (chance * met_) : 0.0;
    gsGaveFrom[lane] = own.w & GLITTER_IS ? above << 16 | from : 0u; // (who had no way tells nothing)
    mine.lowLit = (lit & uint4(1u, 2u, 4u, 8u)) != 0u; mine.highLit = (lit & uint4(16u, 32u, 64u, 128u)) != 0u;
    gOwnSigns = all(isfinite(gOwnSigns)) ? gOwnSigns / max(gCam.exposure, 1e-20) : 0.0; gPlainSigns = all(isfinite(gPlainSigns)) ? gPlainSigns / max(gCam.exposure, 1e-20) : 0.0;
}
// After the last wait: what this frame's ways found joins what is known.
void fluxTold(uint2 tile, uint i)
{
    float3 gave = 0.0;
    float ways = 0.0;
    [loop] for (uint k = 0u; k < 64u; k++)
    {
        if (gsGaveFrom[k] & 0x10000u << i) ways += 1.0;
        if ((gsGaveFrom[k] & 0xffffu) == i + 1u) gave += gsGave[k];
    }
    float3 x, y;
    fluxRows(x, y);
    float4 had = gsFluxFrom.x >= 0.0 ? fluxThere(i, x, y) : 0.0;
    // (Less where lights around come and go. One that no ray meets any more is out, and what comes from it is new when it is lit again: a hand that blinks.)
    float asks = shownChance(gsShown[i]), new_ = ways * asks, turns = had.w * (1.0 - 0.5 / clamp(0.5 / max(asfloat(facts.Load(992)), 1e-3), 2.0, FLUX_LONG));
    if (gTick - gsFluxMet[i] > 4u || (gTick != gsFluxMet[i] && new_ > 4.0 && !any(gave > 0.0))) turns = min(turns, new_);
    [branch] if (new_ > 0.0 && gsFluxAll[i] > 0.0)
    {
        uint dice = hash32((tile.x << 16 | tile.y) ^ hash32(gTick * 16u + i)), old;
        float2 its = min(float2(felt(gave) / gsFluxAll[i], ways) * asks, 64.0) * 4096.0 + float2(dice & 65535u, dice >> 16) / 65536.0;
        world.InterlockedAdd(OFF_POOL + shownWhich(gsShown[i]) * 16u + 8u, uint(its.x), old);
        world.InterlockedAdd(OFF_POOL + shownWhich(gsShown[i]) * 16u + 12u, uint(its.y), old);
    }
    float3 now = (had.rgb * turns + gave * asks) / max(turns + new_, 1e-9);
    turns += new_;
    bool good = asks > 0.0 && turns > 0.0 && all(isfinite(now));
    world.Store2(fluxAt(tile, gFull.x, gTick & 1u) + i * 8u, good ? uint2(fluxId(i) | fluxCode(turns, float(hash32((tile.x << 16 | tile.y) ^ hash32(gTick * 8u + i)) >> 8) * 0x1p-24) << 15 | ((gTick & 255u) + 1u) << 23, pack9(now)) : 0u);
}
// What glows and stands on no list of a tile. An avenue at night has a hundred lamps down the road, and each of them is mirrored all over the wet ground before one, faintly, by
// the few facets that lean so far; a tile knows eight. The others were for the ways of the mirror itself: one in two thousand meets such a lamp and is a dot of ten thousand
// times the light around. The bound took most of that, what it left Ray Reconstruction took for noise, and a third of the light of the road was gone. But together they are a
// glow that is much the same all over the ground there: so many small lights, each far off the way that it mirrors, that no stone shows any of them. So all that is
// found of them, whole, is put together over the pixels of 7 x 7 tiles and over some seconds, and each pixel has its part of the mean. (How much one mirrors of light far off its
// way: by the tail of its facets, that is the square of how wide it mirrors, "Lobe".) No light is lost and none made, and there are no dots.
#define REST_FIRST 6.0  // and until there are so many less than is known of it is shown
#define REST_WIDE 7u    // tiles each way
groupshared float4 gsRest[REST_WIDE * REST_WIDE], gsRestRow[REST_WIDE], gsRestHad[9];
void restFirst(uint2 tile, uint lane)
{
    uint side = gTick & 1u;
    if (lane < REST_WIDE * REST_WIDE)
    {
        int2 off = int2(lane % REST_WIDE, lane / REST_WIDE) - int(REST_WIDE / 2u), q = int2(tile) + off;
        float2 w = float(REST_WIDE / 2u + 1u) - abs(float2(off));
        bool in_ = all(q >= 0) && all(q < int2((gFull + 7u) >> 3));
        gsRest[lane] = in_ ? float4(world.Load4(restAt(uint2(q), gFull.x, side))) * float4((gLevel / REST_FINE).xxx, 1.0 / 1048576.0) * (w.x * w.y / 256.0) : 0.0;
    }
    // (Of the last frame nobody asks any more: it is where the next one adds.)
    if (lane == 63u) world.Store4(restAt(tile, gFull.x, side ^ 1u), 0u);
}
void restLast(uint lane)
{
    if (lane >= 9u)
    {
        // (The sum by rows, each by another one: the one that puts them together, "restTold", keeps the rest of the tile waiting.)
        uint row = lane - 9u;
        if (row < REST_WIDE) { float4 v = 0.0; [unroll] for (uint k = 0u; k < REST_WIDE; k++) v += gsRest[row * REST_WIDE + k]; gsRestRow[row] = v; }
        return;
    }
    gsRestHad[lane] = 0.0;
    int2 q = gsFluxFirst + int2(lane % 3u, lane / 3u);
    if (!(gsFluxFrom.x >= 0.0) || any(q < 0) || any(q >= int2((gFull + 7u) >> 3))) return;
    uint4 v = world.Load4(restAt(uint2(q), gFull.x, (gTick & 1u) ^ 1u) + 16u);
    if (v.w == gTick - 1u) gsRestHad[lane] = float4(unpackHalf4(v.xy).rgb * gsFluxAs, asfloat(v.z));
}
// What a pixel has of it, "in_" of its tile, that mirrors so much of such light: as it was known in the last frame, by the four tiles around.
float3 restHere(uint2 in_, float much)
{
    if (!(gsFluxFrom.x >= 0.0)) return 0.0;
    float2 at = gsFluxFrom + (float2(in_) - 3.5) / 8.0, f = frac(at);
    uint2 b = uint2(at);
    uint k = b.y * 3u + b.x;
    float4 v0 = gsRestHad[k], v1 = gsRestHad[k + 1u], v2 = gsRestHad[k + 3u], v3 = gsRestHad[k + 4u];
    float4 w = float4((1.0 - f.x) * (1.0 - f.y), f.x * (1.0 - f.y), (1.0 - f.x) * f.y, f.x * f.y) * float4(v0.w, v1.w, v2.w, v3.w);
    float all_ = dot(w, 1.0) + REST_FIRST * 32.0 * much;
    float3 its = (v0.rgb * w.x + v1.rgb * w.y + v2.rgb * w.z + v3.rgb * w.w) * (much / max(all_, 1e-12));
    return all(isfinite(its)) ? its : 0.0;
}
// After the last wait: one of the tile's pixels puts this frame's to what was known.
void restTold(uint2 tile)
{
    float4 new_ = 0.0, had = 0.0;
    uint k;
    [unroll] for (k = 0u; k < REST_WIDE; k++) new_ += gsRestRow[k];
    float3 x, y;
    fluxRows(x, y);
    [loop] for (k = 0u; k < 9u; k++) { float4 v = gsRestHad[k]; had += float4(v.rgb, 1.0) * (v.w * x[k % 3u] * y[k / 3u]); }
    had = gsFluxFrom.x >= 0.0 ? had * gsRestKeeps : 0.0;
    float all_ = had.w + new_.w;
    float3 now = (had.rgb + new_.rgb) / max(all_, 1e-12);
    bool good = all_ > 0.0 && all(isfinite(now));
    world.Store4(restAt(tile, gFull.x, gTick & 1u) + 16u, good ? uint4(packHalf4(now, 0.0), asuint(all_), gTick) : 0u);
}
// Where the light of a tile comes from, for the engine's own passes: that of the lamps, or what bounces (OFF_RISE). It is a mean, and kept.
void tileFrom(uint2 tile_, uint two)
{
    uint tile = OFF_RISE + 16u + (tile_.y * ((gFull.x + 7u) >> 3) + tile_.x) * 16u + two * 8u;
    float3 now = 0.0;
    [unroll] for (uint k = 0; k < 16u; k++) now += gsCameFrom[k] / 16.0;
    float4 was = unpackHalf4(world.Load2(tile));
    if (was.w == 1.0 && all(isfinite(was.rgb))) now = lerp(was.rgb, now, 0.15);
    uint3 h = f32tof16(now); // (both signs: not packHalf4)
    world.Store2(tile, uint2(h.x | h.y << 16, h.z | 0x3c000000u));
}
// What the lamps give each pixel, for "mix": those "choose" took, as "look" saw them, and those the tile knows of. A program of its own, for with a lamp's own words and planes on
// top of all that "mix" holds there were 270 values to keep for each pixel, and a card has room for few such pixels at a time. And it runs beside the last rays then. What it finds lies
// where its lamps were written ("lampsAt"), nobody needs those any more: the light, the highlights, those of the layer on top, what comes through from behind; and at "sparksAt" what
// they were without its grain. ("glitterGive" puts the signs' beside that.)
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void lampsGive(uint3 id : SV_DispatchThreadID, uint lane : SV_GroupIndex, uint3 group : SV_GroupID)
{
    header();
    if (any(group.xy * 8u >= gFull) || gFull.x * gFull.y > PIXELS) return;
    loadLamps();
    gTells = ((id.x + 2u * id.y + gTick) & 3u) == 0u;
    if (lane < 4u) gsNew[lane] = 0u;
    if (lane == 0u) { gsNobody = 0u; gsOwnShade = 0u; }
    if (lane < SEEN_N)
    {
        gsRec[lane] = world.Load2(seenAt(group.xy, gFull.x, gTick & 1u) + lane * 8u);
        uint number = gsRec[lane].x & 255u;
        gsRecAt[lane] = number != NO_LAMP ? number : 0xffffu;
    }
    [unroll] for (uint blank = 0; blank < 4u; blank++) gsTally[lane + 64u * blank] = 0u;
    uint index = id.y * gFull.x + id.x, layers = 0u, grain = 4u;
    bool there_ = all(id.xy < gFull), known = false;
    float lean = -1.0, thin = 0.0, ahead = 0.0;
    Pixel s = (Pixel)0;
    if (there_)
    {
        uint4 g = world.Load4(OFF_FG + index * 16u);
        float z = asfloat(g.x);
        known = z > 0.0 && z < FAR_FADE;
        if (known)
        {
            Place o = place(id.xy, index, g, z);
            s = o.s; thin = o.thin; ahead = o.ahead;
            layers = layersOf(lane, o);
            if (grainy(o))
            {
                Pixel by = o.m;
                if (o.coatRay) by = o.c;
                layers |= 1u << LAYER_PLAIN; grain = o.coatRay ? LAYER_TOP : o.apart ? LAYER_OTHER : LAYER_SELF;
                gsLayers[lane + 64u * LAYER_PLAIN] = layerWord(by);
                lean = max(dot(by.n, s.g), 0.4); lean = 1.0 / (lean * lean) - 1.0;
            }
        }
    }
    gsLean[lane] = lean;
    GroupMemoryBarrierWithGroupSync();
    if (known && !s.person) InterlockedOr(gsNobody, 1u);
    GroupMemoryBarrierWithGroupSync();
    if (known && apartFrom(s) && shadedOf(lampsAt(index), min(2u * slots(), 4u))) InterlockedOr(gsOwnShade, 1u);
    GroupMemoryBarrierWithGroupSync();
    if (all(group.xy == 0u) && lane == 0u) world.Store3(OFF_SEEN + 16u * (gTick & 1u), uint3(gTick, gFull));
    Given o = (Given)0;
    if (known)
    {
        uint n = slots(), at = lampsAt(index);
        gSeed = hash32(index + 0x35b1c0e7u) ^ hash32(gTick >> 10u);
        gDimension = 0u;
        if (grain < 4u)
        {
            Pixel plain = layerOf(LAYER_PLAIN, lane, s);
            plain.rough = sqrt(plainAlpha(lane, plain.alpha));
            gsLayers[lane + 64u * LAYER_PLAIN] = layerWord(stoneOf(plain, s.g));
        }
        [loop] for (uint k = 0u; k < (thin > 0.0 ? 2u : 1u); k++)
        {
            // What comes from behind lights the other side.
            if (k == 1u) s.n = -s.n;
            lampsLit(s, at + k * n * 4u, thin > 0.0 ? n : min(2u * n, 4u), k == 0u, lane, k ? 0u : layers, grain, k ? ahead : -1.0, o);
        }
        // (Rays that are given back what others found may take more from a lamp than it gives: "lampsLit".)
        float top = CLAMP_MAX * gLevel;
        o.light = bounded(max(o.light * gCam.exposure, 0.0), 8.0 * top); o.back = bounded(max(o.back * gCam.exposure, 0.0), 8.0 * top);
        o.gleam = bounded(max(o.gleam * gCam.exposure, 0.0), 32.0 * top); o.over = bounded(max(o.over * gCam.exposure, 0.0), 32.0 * top);
        o.plain = bounded(max(o.plain * gCam.exposure, 0.0), 32.0 * top);
    }
    if (there_) { world.Store4(lampsAt(index), uint4(pack9(o.light), pack9(o.gleam), pack9(o.over), pack9(o.back))); world.Store(sparksAt(index), pack9(o.plain)); }
    // One pixel of four a frame tells where their light comes from.
    if (gTells) gsCameFrom[lane >> 2] = clamp(o.from * (gCam.exposure / gLevel), -4096.0, 4096.0);
    GroupMemoryBarrierWithGroupSync(); // (all of the tile's rays are counted)
    [unroll] for (uint m = 0; m < 4u; m++)
    {
        uint i = lane + 64u * m;
        if (i < gCount && (gsTally[i] & 65535u) && recordOf(i) == SEEN_N) InterlockedMax(gsNew[i & 3u], (gsTally[i] & 65535u) << 8 | i);
    }
    GroupMemoryBarrierWithGroupSync();
    if (lane < SEEN_N) seenTell(lane);
    if (lane == 0u) tileFrom(group.xy, 0u);
    GroupMemoryBarrierWithGroupSync();
    if (lane < SEEN_N) seenKeep(lane, seenAt(group.xy, gFull.x, gTick & 1u));
}
// Whether the picture is given what ground without its grain would mirror. (Of two layers the sparks are of the one on top: the finished picture knows of no other.)
bool sparksOn(Place o) { return SPARKS && !o.s.person && o.coat == o.coatRay && !o.swapped && !(o.thin > 0.0); }
// What glows, in the grain of the ground: what the ways of the pixels around found ("glitter"), and the light of the signs by formula ("glints"). For "mix", and by itself for the same
// reason as "lampsGive". The first joins what the mirror's own way found; the second lies in OFF_THRU with grain, and beside what the lamps give without.
// When PAIRS (Point 9a) is enabled, "glitter" is retired in favour of the symmetric pairwise reconnection pass "pairs", while "glints" and "restHere" remain intact and hand off via pairAuxAt.
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void glitterGive(uint3 id : SV_DispatchThreadID, uint lane : SV_GroupIndex, uint3 group : SV_GroupID)
{
    header();
    if (any(group.xy * 8u >= gFull) || gFull.x * gFull.y > PIXELS) return;
    fluxFirst(group.xy, lane);
    restFirst(group.xy, lane);
    uint index = id.y * gFull.x + id.x;
    bool inBounds = all(id.xy < gFull);
    bool grain = inBounds;
    uint4 own = 0u, g = 0u;
    Place o = (Place)0;
    if (grain) own = world.Load4(glitterAt(index));
    grain = grain && (own.w & (GLITTER_IS | GLITTER_TURN)) != 0u;
    if (PAIRS && grain)
    {
        if (!(shownShare() > 0.0)) grain = false;
        else
        {
            g = world.Load4(OFF_FG + index * 16u);
            float z = asfloat(g.x);
            grain = z > 0.0 && z < FAR_FADE;
            if (grain) { o = place(id.xy, index, g, z); grain = grainy(o); }
        }
    }
    gsLean[lane] = -1.0;
    if (grain)
    {
        float drawn;
        float3 grainN = PAIRS ? (o.coatRay ? o.c.n : o.m.n) : endFace(own.w & 65535u);
        float lean = max(dot(grainN, planeAt(index, drawn)), 0.4);
        gsLean[lane] = 1.0 / (lean * lean) - 1.0;
    }
    GroupMemoryBarrierWithGroupSync();
    if (GLINTS) { fluxLast(lane); restLast(lane); }
    GroupMemoryBarrierWithGroupSync();
    [branch] if (grain)
    {
        if (!PAIRS)
        {
            g = world.Load4(OFF_FG + index * 16u);
            o = place(id.xy, index, g, asfloat(g.x));
        }
        Pixel by = o.m;
        if (o.coatRay) by = o.c;
        by.t = 0.0; by.much = 0.0; // (what is woven has no such grain)
        Lobe lobe = lobeOf(by);
        Asks mine = asksOf(id.xy);
        float3 end = glitterWay(own);
        float chance = own.y && (own.z & 65535u) && dot(end, by.n) > 0.0 ? asked(mine, own) + mine.left * lobeChance(lobe, end) : 0.0;
        gOwnSigns = 0.0; gPlainSigns = 0.0;
        if (GLINTS && mine.left < 1.0)
        {
            grained(lane, by, o.s.g);
            glints(id.xy & 7u, lane, lobe, o.s.p, o.s.g, own, chance, mine);
            if (sparksOn(o)) world.Store(lampsAt(index) + 12u, pack9(gPlainSigns * gCam.exposure));
        }
        world.Store(OFF_THRU + index * 4u, pack9(gOwnSigns * gCam.exposure));
        if (PAIRS)
        {
            float3 restLight = 0.0;
            if (GLINTS)
            {
                float restAlpha = min(lobe.alpha, 0.35);
                restLight = restHere(id.xy & 7u, restAlpha * restAlpha * lobe.seen) * smoothstep(GLITTER_LEAST, 3.0 * GLITTER_LEAST, mirrorSpread(by.rough));
            }
            uint litMask = (mine.lowLit.x ? 1u : 0u) | (mine.lowLit.y ? 2u : 0u) | (mine.lowLit.z ? 4u : 0u) | (mine.lowLit.w ? 8u : 0u)
                         | (mine.highLit.x ? 16u : 0u) | (mine.highLit.y ? 32u : 0u) | (mine.highLit.z ? 64u : 0u) | (mine.highLit.w ? 128u : 0u);
            world.Store2(pairAuxAt(index), uint2(all(isfinite(restLight)) ? pack9(max(restLight, 0.0)) : 0u, litMask | PAIR_AUX_GRAIN));
        }
        else
        {
            float4 mirror = unpackHalf4(world.Load2(OFF_GLOW + index * 8u));
            float3 light = o.coatRay ? unpack9(world.Load(otherAt(index))) : mirror.rgb;
            light /= max(gCam.exposure, 1e-20);
            glitter(id.xy, index, mine, own, chance, lobe, o.s, by, light);
            light *= gCam.exposure;
            if (GLINTS)
            {
                float restAlpha = min(lobe.alpha, 0.35);
                light += restHere(id.xy & 7u, restAlpha * restAlpha * lobe.seen) * smoothstep(GLITTER_LEAST, 3.0 * GLITTER_LEAST, mirrorSpread(by.rough));
            }
            // (How far away what it mirrors is, for the denoiser, the one beside it knows then.)
            if (o.waits) mirror.w = f16tof32(world.Load(OFF_GLOW + (id.y * gFull.x + min(id.x ^ 1u, gFull.x - 1u)) * 8u + 4u) >> 16);
            if (o.coatRay) world.Store(otherAt(index), pack9(light)); else mirror.rgb = light;
            if (o.waits || !o.coatRay) world.Store2(OFF_GLOW + index * 8u, packHalf4(mirror.rgb, mirror.w));
        }
    }
    else if (PAIRS && inBounds)
    {
        world.Store2(pairAuxAt(index), uint2(0u, 0u));
    }
    GroupMemoryBarrierWithGroupSync();
    if (GLINTS && lane < TILE_SHOWN) fluxTold(group.xy, lane);
    if (GLINTS && lane == TILE_SHOWN) restTold(group.xy);
}
// ------------------------------------------------------- Point 9a: symmetric pairwise spatial reconnection
// Implements symmetric pairwise spatial path reuse for glossy mirrors from first principles:
//   - Lin et al. 2022, "Generalized Resampled Importance Sampling: Foundations of ReSTIR", ACM TOG / SIGGRAPH 2022
//   - Lin et al. 2026, "ReSTIR PT Enhanced" (symmetric pairwise spatial reuse)
//   - Design note: native/docs/restir_pt_note.md
// Zero temporal history buffer (0 MiB extra VRAM, 0 temporal RR crawling risk); retires glitter() when PAIRS is active.
static const uint2 PAIR_MASKS[16] = {
    uint2(3, 0), uint2(0, 3), uint2(2, 1), uint2(1, 2),
    uint2(5, 0), uint2(0, 5), uint2(4, 1), uint2(1, 4),
    uint2(3, 2), uint2(2, 3), uint2(7, 0), uint2(0, 7),
    uint2(6, 1), uint2(1, 6), uint2(9, 0), uint2(0, 9)
};
struct PairPixel
{
    uint index;
    uint2 pos;
    uint4 own;
    Place o;
    Pixel by;
    Lobe lobe;
    Asks asks;
    float3 dir, ny, rad, raw, rawInGlow, restLight;
    float dist, lobeOwn, pdfOwn;
    bool sent, ownExcluded;
};
Asks pairAsks(uint2 pos, uint litMask, bool hasShown)
{
    Asks a = (Asks)0;
    if (hasShown)
    {
        a = asksOf(pos);
        a.lowLit = (litMask & uint4(1u, 2u, 4u, 8u)) != 0u;
        a.highLit = (litMask & uint4(16u, 32u, 64u, 128u)) != 0u;
    }
    else a.left = 1.0;
    return a;
}
PairPixel loadPairPixel(uint2 pos, uint index, uint4 own, bool hasShown)
{
    PairPixel p = (PairPixel)0;
    p.index = index;
    p.pos = pos;
    p.own = own;
    uint4 g = world.Load4(OFF_FG + index * 16u);
    float z = asfloat(g.x);
    p.o = place(pos, index, g, z);
    p.by = p.o.m;
    if (p.o.coatRay) p.by = p.o.c;
    p.by.t = 0.0; p.by.much = 0.0;
    p.lobe = lobeOf(p.by);
    uint2 aux = world.Load2(pairAuxAt(index));
    p.restLight = unpack9(aux.x);
    p.asks = pairAsks(pos, aux.y & 255u, hasShown);
    p.sent = (own.w & GLITTER_IS) != 0u;
    p.dist = f16tof32(own.z & 65535u);
    p.dir = glitterWay(own);
    p.ny = endFace(own.w & 65535u);
    p.rad = unpack9(own.y) / max(gCam.exposure, 1e-20);
    p.lobeOwn = lobeChance(p.lobe, p.dir);
    p.pdfOwn = (p.sent && p.dist > 0.0 && dot(p.dir, p.by.n) > 0.0)
        ? (hasShown ? asked(p.asks, own) : 0.0) + p.asks.left * p.lobeOwn : 0.0;
    p.ownExcluded = hasShown && (isLit(p.asks, own) || isCrowd(p.asks, own));
    p.rawInGlow = (p.pdfOwn > 0.0 && own.y != 0u) ? p.rad * (shadowing(p.by, p.dir) * p.lobeOwn / p.pdfOwn) : 0.0;
    p.raw = p.ownExcluded ? 0.0 : p.rawInGlow;
    return p;
}
// Symmetric surface compatibility check (Lin et al. 2022/2026): strictly invariant under swapping A and B.
bool pairsCompatible(PairPixel a, PairPixel b)
{
    if (a.o.coatRay != b.o.coatRay) return false;
    float zAvg = 0.5 * (a.o.s.z + b.o.s.z);
    float planeDiff = max(abs(dot(b.o.s.p - a.o.s.p, a.o.s.g)), abs(dot(a.o.s.p - b.o.s.p, b.o.s.g)));
    float minAlpha = min(a.lobe.alpha, b.lobe.alpha);
    float maxAlpha = max(a.lobe.alpha, b.lobe.alpha);
    return dot(a.o.s.g, b.o.s.g) > 0.90
        && planeDiff <= 0.02 + 0.01 * zAvg
        && dot(a.by.n, b.by.n) > 0.75
        && abs(a.by.rough - b.by.rough) <= 0.15
        && maxAlpha <= 3.0 * max(minAlpha, LOBE_LEAST);
}
// Evaluate one half of a symmetric pair shift (src -> dst): traces at most one visibility ray from dst to src's hit,
// and uses the exact same visibility result for both src's self-MIS weight and dst's reconnected sample (Lin et al. 2026).
void pairShiftHalf(PairPixel src, PairPixel dst, float minReconnectDist, bool hasShown, inout uint rays,
                   out float3 srcSelf, out float3 dstFromSrc, out float dstDist)
{
    srcSelf = src.raw;
    dstFromSrc = 0.0;
    dstDist = 0.0;
    if (!src.sent || !(src.dist > 0.0) || !(src.pdfOwn > 0.0) || src.own.y == 0u) return;
    bool dstExcluded = hasShown && (isLit(dst.asks, src.own) || isCrowd(dst.asks, src.own));
    if (src.ownExcluded && dstExcluded) return;
    if (hasShown && isCrowd(dst.asks, src.own)) return;
    bool isSky = src.dist > 5000.0;
    float3 wDst = src.dir;
    float rDst = src.dist;
    float jac = 1.0;
    bool geomOk = dot(src.dir, src.by.n) > 0.0 && dot(src.dir, src.o.s.g) > 0.0;
    if (!isSky)
    {
        float3 hitPos = src.o.s.from + src.dir * src.dist;
        float3 toHit = hitPos - dst.o.s.from;
        float r2 = dot(toHit, toHit);
        rDst = sqrt(max(r2, 1e-10));
        wDst = toHit / rDst;
        float cSrc = dot(src.dir, src.ny), cDst = dot(wDst, src.ny);
        bool sameSide = cSrc * cDst > 0.0 && abs(cSrc) > 0.02 && abs(cDst) > 0.02;
        jac = sameSide ? (src.dist * src.dist / max(r2, 1e-10)) * (abs(cDst) / abs(cSrc)) : 0.0;
        geomOk = geomOk && (min(src.dist, rDst) > minReconnectDist) && (jac > 0.3333333 && jac < 3.0);
    }
    geomOk = geomOk && dot(wDst, dst.by.n) > 0.0 && dot(wDst, dst.o.s.g) > 0.0;
    if (!geomOk) return;
    rays++;
    bool open = clear(dst.o.s.from, wDst, isSky ? reach : max(0.995 * rDst - 0.008, 0.002), LIGHT_SEES);
    if (!open) return;
    float lobeDst = lobeChance(dst.lobe, wDst);
    if (!(lobeDst > 0.0)) return;
    float spotDst = hasShown ? asked(dst.asks, src.own) : 0.0;
    float qDstAtSrc = spotDst + dst.asks.left * lobeDst * jac;
    if (!src.ownExcluded && dst.sent)
    {
        float denomSrc = src.pdfOwn + qDstAtSrc;
        if (denomSrc > 0.0) srcSelf = src.rad * (shadowing(src.by, src.dir) * src.lobeOwn / denomSrc);
    }
    if (!dstExcluded)
    {
        float pDstAtDst = spotDst / jac + dst.asks.left * lobeDst;
        float qSrcAtDst = src.pdfOwn / jac;
        float denomDst = dst.sent ? (pDstAtDst + qSrcAtDst) : max(qSrcAtDst, 0.1 * dst.asks.left * lobeDst);
        if (denomDst > 0.0)
        {
            dstFromSrc = src.rad * (shadowing(dst.by, wDst) * lobeDst / denomDst);
            dstDist = rDst;
        }
    }
}
// Write reconnected glossy radiance + luminance-weighted harmonic virtual hit distance (DLSS-RR contract).
void pairStore(PairPixel p, float3 selfLight, float3 otherLight, float otherDist, bool twoRounds, bool finalRound)
{
    float3 combined = selfLight + otherLight;
    if (!all(isfinite(combined))) combined = p.raw;
    combined = max(combined, 0.0);
    float wSelf = p.sent && p.dist > 0.0 ? max(lum(selfLight), 1e-6) : 0.0;
    float wOther = otherDist > 0.0 ? max(lum(otherLight), 1e-6) : 0.0;
    float pairAway = (wSelf + wOther > 0.0)
        ? (wSelf + wOther) / (wSelf / max(p.dist, 1e-3) + wOther / max(otherDist, 1e-3))
        : p.dist;
    float4 mirror = unpackHalf4(world.Load2(OFF_GLOW + p.index * 8u));
    if (p.o.waits && !(pairAway > 0.0))
        pairAway = f16tof32(world.Load(OFF_GLOW + (p.pos.y * gFull.x + min(p.pos.x ^ 1u, gFull.x - 1u)) * 8u + 4u) >> 16);
    uint many = (p.o.coatRay || !p.sent) ? 1u : max(waysOf(p.o.s, p.pos), 1u);
    float3 outExposed;
    if (!twoRounds && many == 1u)
    {
        outExposed = combined * gCam.exposure + p.restLight;
    }
    else
    {
        float3 curExposed = p.o.coatRay ? unpack9(world.Load(otherAt(p.index))) : mirror.rgb;
        float weight = twoRounds ? 0.5 : 1.0;
        float3 delta = (combined - p.rawInGlow) * (weight * gCam.exposure / float(many));
        outExposed = max(curExposed + delta, 0.0) + (finalRound ? p.restLight : 0.0);
    }
    if (!all(isfinite(outExposed))) outExposed = max(p.raw * gCam.exposure, 0.0) + (finalRound ? p.restLight : 0.0);
    bool ownsAway = p.o.farOfTop ? p.o.coatRay : !p.o.coatRay;
    if (ownsAway && pairAway > 0.0 && isfinite(pairAway))
    {
        if (twoRounds && finalRound && mirror.w > 0.0) mirror.w = 2.0 / (1.0 / max(mirror.w, 1e-3) + 1.0 / max(pairAway, 1e-3));
        else mirror.w = pairAway;
    }
    if (p.o.coatRay) world.Store(otherAt(p.index), pack9(outExposed)); else mirror.rgb = outExposed;
    if (!p.o.coatRay || ownsAway || p.o.waits) world.Store2(OFF_GLOW + p.index * 8u, packHalf4(mirror.rgb, mirror.w));
}
// Fallback for checkerboard waiting pixels (o.waits) whose main partner crossed a surface discontinuity:
// reconnect from the immediate opposite-parity neighbour (x ^ 1, y).
void pairWaitFallback(PairPixel waitPx, float pairRnd, bool hasShown, inout uint rays, out float3 fromNb, out float nbDist)
{
    fromNb = 0.0;
    nbDist = 0.0;
    if (waitPx.sent) return;
    int2 q = int2(waitPx.pos.x ^ 1u, waitPx.pos.y);
    if (q.x >= int(gFull.x)) return;
    uint qIdx = uint(q.y) * gFull.x + uint(q.x);
    uint4 qOwn = world.Load4(glitterAt(qIdx));
    if (!(qOwn.w & GLITTER_IS)) return;
    PairPixel nb = loadPairPixel(uint2(q), qIdx, qOwn, hasShown);
    if (!pairsCompatible(nb, waitPx)) return;
    float sep = length(waitPx.o.s.from - nb.o.s.from);
    float minDist = sep / max(min(nb.lobe.alpha, waitPx.lobe.alpha) * 2.5, 0.08) * lerp(0.85, 1.15, pairRnd);
    float3 unusedSelf;
    pairShiftHalf(nb, waitPx, minDist, hasShown, rays, unusedSelf, fromNb, nbDist);
}
[RootSignature(RS)]
[numthreads(128, 1, 1)]
void pairs(uint3 group : SV_GroupID, uint lane : SV_GroupIndex)
{
    header();
    if (gFull.x * gFull.y > PIXELS || !PAIRS) return;
    axes();
    bool secondRound = (samples & PAIR_SECOND) != 0u;
    bool twoRounds = (samples & 255u) >= 2u;
    bool finalRound = !twoRounds || secondRound;
    uint round = secondRound ? 1u : 0u;
    // Per-frame even origin shift (preserves checkerboard parity) + per-tile odd-parity XOR involution (Lin et al. 2026).
    uint frameHash = hash32(packDice(round + 1u, gTick) ^ (gTick * 0x9e3779b9u));
    int2 originShift = int2((frameHash & 7u) * 2u, ((frameHash >> 3) & 7u) * 2u);
    uint tileKey = packDice(((group.y & 0x7ffu) << 11) | (group.x & 0x7ffu), gTick);
    uint m0 = hash32(tileKey) & 15u;
    uint mIdx = secondRound ? (hash32(tileKey ^ 0x85ebca77u) & 15u) : m0;
    if (secondRound && mIdx == m0) mIdx = (m0 + 5u) & 15u;
    uint2 mask2 = PAIR_MASKS[mIdx];
    uint mask = (mask2.y << 4) | mask2.x;
    uint topBit = firstbithigh(mask);
    uint lowMask = (1u << topBit) - 1u;
    uint localA = ((lane & ~lowMask) << 1) | (lane & lowMask);
    uint localB = localA ^ mask;
    int2 tileBase = int2(group.xy * 16u) - originShift;
    int2 pA = tileBase + int2(localA & 15u, localA >> 4);
    int2 pB = tileBase + int2(localB & 15u, localB >> 4);
    bool inA = all(pA >= 0) && all(pA < int2(gFull));
    bool inB = all(pB >= 0) && all(pB < int2(gFull));
    if (!inA && !inB) return;
    uint idxA = inA ? uint(pA.y) * gFull.x + uint(pA.x) : 0u;
    uint idxB = inB ? uint(pB.y) * gFull.x + uint(pB.x) : 0u;
    uint4 ownA = inA ? world.Load4(glitterAt(idxA)) : 0u;
    uint4 ownB = inB ? world.Load4(glitterAt(idxB)) : 0u;
    bool actA = inA && (ownA.w & (GLITTER_IS | GLITTER_TURN)) != 0u;
    bool actB = inB && (ownB.w & (GLITTER_IS | GLITTER_TURN)) != 0u;
    if (!actA && !actB) return;
    bool hasShown = shownShare() > 0.0;
    uint rays = 0u;
    PairPixel a = (PairPixel)0, b = (PairPixel)0;
    if (actA) a = loadPairPixel(uint2(pA), idxA, ownA, hasShown);
    if (actB) b = loadPairPixel(uint2(pB), idxB, ownB, hasShown);
    float pairRnd = float(hash32(packDice(actA && actB ? min(idxA, idxB) : (actA ? idxA : idxB), gTick) ^ (round * 0x51ed270bu)) >> 8) * 0x1p-24;
    if (actA && actB && pairsCompatible(a, b))
    {
        float sep = length(b.o.s.from - a.o.s.from);
        float minReconnectDist = sep / max(min(a.lobe.alpha, b.lobe.alpha) * 2.5, 0.08) * lerp(0.85, 1.15, pairRnd);
        float3 aSelf, bFromA, bSelf, aFromB;
        float distBfromA, distAfromB;
        pairShiftHalf(a, b, minReconnectDist, hasShown, rays, aSelf, bFromA, distBfromA);
        pairShiftHalf(b, a, minReconnectDist, hasShown, rays, bSelf, aFromB, distAfromB);
        pairStore(a, aSelf, aFromB, distAfromB, twoRounds, finalRound);
        pairStore(b, bSelf, bFromA, distBfromA, twoRounds, finalRound);
    }
    else
    {
        if (actA)
        {
            float3 fromNb; float nbDist;
            pairWaitFallback(a, pairRnd, hasShown, rays, fromNb, nbDist);
            pairStore(a, a.raw, fromNb, nbDist, twoRounds, finalRound);
        }
        if (actB)
        {
            float3 fromNb; float nbDist;
            pairWaitFallback(b, pairRnd, hasShown, rays, fromNb, nbDist);
            pairStore(b, b.raw, fromNb, nbDist, twoRounds, finalRound);
        }
    }
    uint sum = WaveActiveSum(rays), unused;
    if (sum > 0u && WaveIsFirstLane()) world.InterlockedAdd(OFF_CNT + 8u, sum, unused);
    tellWrong();
}
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void mix(uint3 id : SV_DispatchThreadID, uint lane : SV_GroupIndex, uint3 group : SV_GroupID)
{
    header();
    if (any(group.xy * 8u >= gFull) || gFull.x * gFull.y > PIXELS) return;
    if (lane < 4u) gsSum[lane] = 0u;
    gFrom = 0.0; gTells = ((id.x + 2u * id.y + gTick) & 3u) == 0u;
    if (lane == 0u) { gsMirrored = 0u; gsPeople = 0u; }
    uint index = id.y * gFull.x + id.x, side = gTick & 1u, own = select(all(id.xy < gFull), index, 0u), glitters = world.Load(glitterAt(own) + 12u);
    GroupMemoryBarrierWithGroupSync();
    // (All of the pixel's own at once.)
    uint at = choiceAt(own);
    uint4 g = world.Load4(OFF_FG + own * 16u), c = world.Load4(at);
    uint2 glow_ = world.Load2(OFF_GLOW + own * 8u), held_ = world.Load2(heldAt(own, side));
    uint thru_ = world.Load(otherAt(own)), sunlit_ = world.Load(OFF_SUNLIT + own * 4u), suns_ = facts.Load(OFF_SUNS + 4u);
    float z = select(all(id.xy < gFull), asfloat(g.x), 0.0), away = 0.0;
    bool known = z > 0.0 && z < FAR_FADE;
    Place o = (Place)0;
    float3 lit = 0, gleam = 0, coat_ = 0, lampLit = 0, lampSpots = 0, lampBack = 0, coatSpots = 0, open = 0, given = 0;
    uint bounced = 0u, all_ = 0u;
    // (Of what glows and of the lamps: what its own stone mirrors, and what ground without grain does.)
    float3 signs2_[2] = { (float3)0.0, (float3)0.0 }, lamps2_[2] = { (float3)0.0, (float3)0.0 };
    bool sparked = false;
    float shade_ = 1.0, wide = 1.0, top = CLAMP_MAX * gLevel / max(gCam.exposure, 1e-20);
    if (known)
    {
        o = place(id.xy, index, g, z);
        Pixel s = o.s;
        float4 mirror = unpackHalf4(glow_);
        away = mirror.w;
        // Of this place or the next, each pixel by itself, as in "settle".
        uint here = (world.Load(endAt(index, side)) >> 17) - 1u;
        float reTop = top;
        if (here < HINTS) { uint hv = world.Load(OFF_HINT + here * 16u + 8u); if (hintKnows(hv) >= HINT_LEAST) reTop = max(top, min(16.0 * top, HINT_BOUND * hintUsual(hv) * gLevel / max(gCam.exposure, 1e-20))); }
        if (o.keep)
        {
            if ((c.w & (CHOICE_LOOK | CHOICE_OPEN)) == CHOICE_LOOK)
            {
                // What came between since makes its own way worth nothing: from the
                // next frame on it looks anew. For now the one just found does.
                // (One of a pixel beside that does not end here brings nothing: what others see is counted where they see it, "ways".)
                if (c.w & CHOICE_LOST)
                {
                    world.Store(pathAt(index, side) + 12u, 0u);
                    lit = unpackHalf4(held_).rgb / max(gCam.exposure, 1e-20);
                    gleam = mirror.rgb / max(gCam.exposure, 1e-20);
                    cameFrom(s.n, s.n, lit);
                }
            }
            else if (c.w & CHOICE_WAY)
            {
                float lobe;
                float2 part = counts(s, unpackNormal(c.x), o.one, lobe);
                float3 had = unpack9(c.z) / max(gCam.exposure, 1e-20);
                lit = bounded(had * part.x, 4.0 * reTop);
                cameFrom(unpackNormal(c.x), s.n, lit);
                gleam = bounded(had * part.y, 4.0 * reTop);
                // (How far away it is goes with it: what "settle" kept is of the ray it sent itself.)
                if (o.one && !o.farOfTop) away = f16tof32(c.y & 65535u);
            }
            else
            {
                // (Without any way too: "settle" had no room for its rays, and has put there about what comes.)
                lit = unpackHalf4(held_).rgb / max(gCam.exposure, 1e-20);
                gleam = mirror.rgb / max(gCam.exposure, 1e-20);
                cameFrom(s.n, s.n, lit);
            }
        }
        else
        {
            lit = unpackHalf4(held_).rgb / max(gCam.exposure, 1e-20);
            cameFrom(s.n, s.n, lit);
            [branch] if (gTells) gFrom += leansAt(index).xyz / max(gCam.exposure, 1e-20);
        }
        if (!o.keep || !o.one) gleam = mirror.rgb / max(gCam.exposure, 1e-20);
        coat_ = unpack9(thru_) / max(gCam.exposure, 1e-20);
        // "even": all but people. (What is given back is no part of what it goes by: "settle" has it found without.)
        if (!s.person && all(isfinite(lit))) all_ = bounced = max(pack9(lit * gCam.exposure), 1u);
        float3 back; float face, left_;
        bool cut_ = here != NO_HINT && cutKnown(here, back, face, left_);
        float after = 0.0; // how much of that is not given back by what is left
        [branch] if (cut_)
        {
            // Of what is cut there each gets back as much as it has of what is left: the bright side of a wall loses the most, and the shade beside it has no part
            // in that. (Shared evenly it made the shade in a bath up to twice as light as it is, the darker the more.)
            float all1 = lum(back), its = left_ > 0.0 ? min(1.0, left_ / max(all1, 1e-20)) : 0.0;
            float3 for_ = left_ > 0.0 ? back * (its / left_) : 0.0;
            given = for_ * lum(lit); lit += given; after = 1.0 - its;
            if (o.one) gleam += for_ * lum(gleam);
            if (bounced && all(isfinite(lit))) all_ = pack9(lit * gCam.exposure);
        }
        [branch] if (cut_ && after > 0.001)
        {
            // Where more is cut than left hardly any way finds the light. The rest goes to all, by the way it came: given back evenly it left the folds of a bed by a
            // window without their light and their dark side.
            Cut c = cutOf(here);
            float falls = cutFalls(c, s.n), one_ = length(c.lean), lobe;
            back *= after;
            float3 on = back * min(falls / face, 5.0), from_ = one_ > 0.02 ? c.lean / one_ : s.n;
            lit += on; given += on; cameFrom(dot(from_, s.n) > 0.05 ? from_ : s.n, s.n, on);
            // One way did for both: its highlight, if it came by nearly one.
            if (o.one) gleam += lerp(on * whole(s.rough, s.nv), back * (PI * min(falls / cutFaces(c, s.n), 1.0) / max(face, 0.1) * counts(s, from_, true, lobe).y), smoothstep(0.85, 0.97, one_));
        }
        float rawShade = opened(int2(id.xy), s.n, s.person ? 0.0 : z, wide, open);
        // Zenith-aware outdoor openness: sunlit rooms beside big windows
        // see lateral sky without zenith sky and remain indoor (indoorFade -> 0).
        float indoorFade = here < HINTS ? outThere(here) : 1.0;
        float broadPow = NARROW * indoorFade;
        float contactPow = !s.person && !s.hair ? lerp(lerp(0.45, 0.75, indoorFade), broadPow, smoothstep(lerp(0.06, 0.10, indoorFade), lerp(0.28, 0.45, indoorFade), wide)) : NARROW_SKIN;
        shade_ = pow(max(rawShade, 0.02), contactPow);
        // The lamps' ("lampsGive"), what glows ("glitterGive"), and what windows throw here beside them.
        uint4 lamps = world.Load4(lampsAt(index));
        float back_ = 1.0 / max(gCam.exposure, 1e-20);
        lampLit = unpack9(lamps.x) * back_; lampSpots = unpack9(lamps.y) * back_; coatSpots = unpack9(lamps.z) * back_; lampBack = unpack9(lamps.w) * back_;
        if (TINTED && suns_) lampLit = bounded(lampLit + unpack9(sunlit_) * back_, 8.0 * top);
        bool glitterSign = GLITTER && (glitters & (GLITTER_IS | GLITTER_TURN)) != 0u && (!PAIRS || (shownShare() > 0.0 && grainy(o)));
        [branch] if (glitterSign)
        {
            signs2_[0] = unpack9(world.Load(OFF_THRU + index * 4u)) * back_;
            lamps2_[0] = o.coatRay ? coatSpots : lampSpots;
            sparked = sparksOn(o);
            if (sparked) { signs2_[1] = lampBack; lamps2_[1] = unpack9(world.Load(sparksAt(index))) * back_; lampBack = 0.0; }
            float3 signs_ = sparked ? signs2_[1] : signs2_[0], lamps_ = sparked ? lamps2_[1] : lamps2_[0];
            if (o.coatRay) { coat_ += signs_; coatSpots = lamps_; } else { gleam += signs_; lampSpots = lamps_; }
        }
        uint part_ = partOf(id.xy);
        if (part_)
        {
            uint shared_ = told32((toldOf(o.coatRay ? coat_ : o.one || s.person ? 0.0 : gleam)).xxxx).x;
            if (WaveIsFirstLane()) world.InterlockedAdd(part_ + 76u, shared_);
            float all1 = toldOf(lit), back1 = toldOf(given);
            uint4 shone = told32(float4(toldOf(lampSpots + (o.coatRay ? coatSpots : 0.0)), all1 - back1, back1, toldOf(lampLit)));
            uint left = told32((all1 * (s.person ? 1.0 : shade_)).xxxx).x;
            if (WaveIsFirstLane())
            {
                world.InterlockedAdd(part_ + 28u, shone.x); world.InterlockedAdd(part_ + 44u, shone.y); world.InterlockedAdd(part_ + 48u, shone.z);
                world.InterlockedAdd(part_ + 52u, shone.w); world.InterlockedAdd(part_ + 56u, left);
            }
        }
        if (o.s.person)
        {
            InterlockedAdd(gsMirrored, uint(min(lum(gleam) * gCam.exposure / gLevel, 1000.0) * 256.0));
            InterlockedAdd(gsPeople, 1u);
        }
    }
    GroupMemoryBarrierWithGroupSync();
    // One pixel of four a frame tells where its light comes from.
    if (gTells) gsCameFrom[lane >> 2] = clamp(gFrom * (gCam.exposure / gLevel), -64.0, 64.0);
    float crevice = known && !o.s.hair ? 1.0 - smoothstep(0.12, 0.42, wide) : 0.0;
    if (all(id.xy < gFull)) together(index, o, known, lit, gleam, coat_, away, lampLit, lampSpots, lampBack, coatSpots, shade_, top, sparked, signs2_, lamps2_, crevice);
    // How much of its light "even" may change: by what was found, and with it what came back for that.
    if (all(id.xy < gFull)) { world.Store3(evenPart(index), uint3(bounced, asuint(shade_), all_)); world.Store2(sparksAt(index), gSparks); }
    GroupMemoryBarrierWithGroupSync();
    if (lane == 0u)
    {
        weighLevel();
        if (all(group.xy == 0u)) world.Store(OFF_RISE, asuint(facts.Load(60) ? lum(asfloat(facts.Load3(64))) * gCam.exposure * INV_PI : 0.0));
        tileFrom(group.xy, 1u);
    }
}
