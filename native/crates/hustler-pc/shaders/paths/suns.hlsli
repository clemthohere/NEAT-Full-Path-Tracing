// From VIPT 0.3.4 by noasden (https://github.com/noasden/VIPT), GPL-3.0-or-later.
// Changed for NEAT: this file is new and stands on its rays, its records and its sun.
// The sun that windows throw onto the street. A way that goes out from the road and meets a pane mirrors the sun one time in a hundred thousand: that
// light was never found. But where a flat pane sends it is known: a place it reaches sees the sun once more, as far behind the pane as it is before it.
// So the rays that meet large smooth panes in the sun leave these behind, and a place asks each pane that could throw the sun onto it whether it does.
//  - A pane here ("suns") is all that lies in one plane, in one box of the world of 16 metres, and is of one material: the windows of a front, so far.
//    Of it are known the way it faces, where on the plane its windows were met, how much it mirrors and how rough it is.
//  - A place takes one way to one spot of the sun's disc by one of the panes, each as often as it would give much, and asks three short questions: is a
//    window there, does the place see it, does that see the sun. What comes is what an even mirror sends, no more and no less; the only thing left to
//    chance is the disc, so patches have soft edges, the softer the farther away and the rougher the pane is.
//  - Which pane a window belongs to is a matter of itself alone ("mirrorKey"), so that no window counts for two of them.
//  - The highlight that light which bounces found on such a pane is left out for it ("gSunApart"): no light is counted twice. Mirrors keep theirs.
//  - What is new comes in slowly, and what nothing meets any more goes slowly. While nothing is known, by night or on the land, it costs nothing.
// Left out: vehicles and people, all that is small or round, and what is so far away that the rays' scene has no windows for it.
#define SUN_BOX 16.0      // metres
#define SUN_FAR 250.0     // how far a pane throws it
#define SUN_OLD 240u      // for how many frames a pane stays that nothing met,
#define SUN_LEAVES 90u    // and from when on it fades
#define SUN_GROWS 24.0    // in how many frames a new one comes
#define SUN_ROOM 48u      // how many of them a tile may ask
#define SUN_LEAST 1000.0  // no moon
#define MIRROR_ROUGH 0.22 // what is rougher shows its highlight as all else does,
#define MIRROR_LEAST 0.3  // and what is smaller: twice the size of its triangles, in square metres
#define MIRROR_CLEAR 512u // beside the number of the material: light goes through it as well

float3 panes();
float3 slanted(float3 f0, float vh);
float cloudAt(float3 p);
float paneThrough(float c);

bool sunHigh() { uint4 v = world.Load4(60); return v.x != 0u && lum(asfloat(v.yzw)) > SUN_LEAST; }
// Two ways along a pane. (Not "frame": that turns over where a wall stands upright.)
void along(float3 n, out float3 t, out float3 k) { t = normalize(abs(n.z) < 0.9 ? float3(-n.y, n.x, 0.0) : float3(0.0, -n.z, n.y)); k = cross(n, t); }
// The way a triangle faces as it stands in the world, as "intersect1" has it, and by how much it is larger than it was made (0: not known).
float3 facingOf(uint which, uint instance, uint geometry, uint prim, float3x3 m, out float stretch)
{
    stretch = 0.0;
    uint off = which ? instances1.Load(4u * instance) : instances.Load(4u * instance);
    if (off == 0xffffffffu) return 0.0;
    uint count = triangles.Load(off);
    if (geometry >= count) return 0.0;
    uint2 bounds = triangles.Load2(off + 4u * (geometry + 1u));
    if (bounds.y <= bounds.x || prim >= bounds.y - bounds.x) return 0.0;
    uint facing = triangles.Load(off + 4u * (count + 2u) + 4u * (bounds.x + prim));
    if (facing == 0x80008000u) return 0.0;
    float3 made = octDecode(float2(int2(facing << 16, facing) >> 16) * (0.5 / 32767.0) + 0.5);
    float3 n = float3(dot(cross(m[1], m[2]), made), dot(cross(m[2], m[0]), made), dot(cross(m[0], m[1]), made));
    float l = length(n);
    if (!(l > 1e-12) || !isfinite(l)) return 0.0;
    stretch = l;
    return n / l;
}
// Which pane a place on a surface belongs to (absolute; "n": the way it faces), and its box.
uint mirrorKey(float3 at, float3 n, uint what, out int3 box, out float off)
{
    // (The odd parts: walls stand along the axes and across them, and none of these is where two boxes or two ways meet.)
    box = int3(floor((at + n * 1.7) / SUN_BOX));
    off = dot(at - (float3(box) + 0.5) * SUN_BOX, n);
    uint2 e = uint2(octEncode(n) * 250.0 + 0.31);
    uint h = hash32(uint(box.x) ^ hash32(uint(box.y) ^ hash32(uint(box.z) ^ hash32(what | e.x << 10 | e.y << 18))));
    return hash32(h ^ uint(int(floor(off * 4.0 + 0.37)))) | 1u;
}
// Whether a triangle is part of a pane as far as its size goes, once "gVb", "gVs" and "gV" are its corners.
bool mirrorBig(float area) { return area >= MIRROR_LEAST; }
// Whether that is a flat thing the sun shines on, as large as a pane, right after "albedo" of it.
bool mirrorLike(Hit h)
{
    return TINTED && h.shaped && gShaped && mirrorBig(gArea) && (recordWord(h.record, 0) & 7u) == 0u && isNear(h.position) && sunHigh()
        && dot(h.normal, asfloat(world.Load3(48))) > 0.03;
}
// A ray met such a thing. "smooth": it mirrors there; of one whose picture has both the share counts. "turn": any number.
void mirrorSeen(float3 p, float3 n, uint what, bool smooth, float3 f0, float rough, uint turn)
{
    int3 box; float off;
    float3 at = p + gCam.position, t, k;
    uint key = mirrorKey(at, n, what, box, off), first = hash32(key) & (SUNS - 4u), slot = SUNS, i, old;
    [loop] for (i = 0u; i < 4u; i++) if (world.Load(sunAt(first + i)) == key) { slot = first + i; break; }
    if (slot == SUNS)
    {
        if (!smooth) return;
        [loop] for (i = 0u; i < 4u; i++)
        {
            world.InterlockedCompareExchange(sunAt(first + i), 0u, key, old);
            if (old == 0u || old == key) { slot = first + i; break; }
        }
        if (slot == SUNS) return; // (no room: when another is gone)
        world.Store(sunAt(slot) + 8u, what);
        world.Store3(sunAt(slot) + 16u, asuint(box));
    }
    // (Of many rays that meet the same one some do.)
    uint to = sunAt(slot);
    if (world.Load(to + 4u) == gTick && (turn & 15u)) return;
    world.InterlockedAdd(to + 12u, smooth ? 1u : 65536u, old);
    if (!smooth) return;
    along(n, t, k);
    float3 its = at - (float3(box) + 0.5) * SUN_BOX;
    uint2 x = min(uint2(saturate(float2(dot(its, t), dot(its, k)) / (2.0 * SUN_BOX) + 0.5) * 1024.0), 1023u);
    world.InterlockedMax(to + 32u, 1024u - x.x, old); world.InterlockedMax(to + 36u, 1024u - x.y, old);
    world.InterlockedMax(to + 40u, x.x + 1u, old); world.InterlockedMax(to + 44u, x.y + 1u, old);
    uint3 c = uint3(sqrt(saturate(f0)) * 255.0 + 0.5);
    world.Store(to + 28u, packNormal(n));
    world.Store2(to + 48u, uint2(asuint(off), c.x | c.y << 8 | c.z << 16 | uint(saturate(rough) * 255.0 + 0.5) << 24));
    world.Store(to + 4u, gTick);
}
// Whether a window of that pane is at "q": what lies there is asked, by itself, which one it belongs to.
bool mirrorIs(uint key, uint which, uint record, uint head, uint instance, uint geometry, uint prim, float3x3 m, float3 at)
{
    if ((head & 7u) != 0u) return false;
    float stretch, off; int3 box;
    float3 n = facingOf(which, instance, geometry, prim, m, stretch);
    if (!(stretch > 0.0) || mirrorKey(at, n, (head >> 22) | (isPane(head) ? MIRROR_CLEAR : 0u), box, off) != key) return false;
    return mirrorBig(stretch * madeArea(recordWord(record, 16), corners(recordWord4(record, 0), prim)));
}
bool mirrorThere(uint key, float3 q, float3 n)
{
    RayDesc w = { q + n * 0.06, 0.0, -n, 0.12 };
    QUERY(RAY_FLAG_CULL_BACK_FACING_TRIANGLES) r_;
    r_.TraceRayInline(scene1, RAY_FLAG_NONE, LIGHT_SEES, w);
    bool there = false;
    uint many = 0u;
    while (r_.Proceed())
    {
        if (++many > 32u) { r_.Abort(); break; }
        if (r_.CandidateType() != CANDIDATE_NON_OPAQUE_TRIANGLE) continue;
        uint record = ((r_.CandidateInstanceContributionToHitGroupIndex() & 0xffffffu) + r_.CandidateGeometryIndex()) * 116u, prim = r_.CandidatePrimitiveIndex();
        uint head = recordWord(record, 0);
        if (isPane(head)) there = there || mirrorIs(key, 1u, record, head, r_.CandidateInstanceIndex(), r_.CandidateGeometryIndex(), prim,
            (float3x3)r_.CandidateObjectToWorld3x4(), w.Origin + w.Direction * r_.CandidateTriangleRayT() + gCam.position);
        else if (solid(record, prim, r_.CandidateTriangleBarycentrics())) r_.CommitNonOpaqueTriangleHit();
    }
    if (there || r_.CommittedStatus() != COMMITTED_TRIANGLE_HIT) return there;
    uint record = ((r_.CommittedInstanceContributionToHitGroupIndex() & 0xffffffu) + r_.CommittedGeometryIndex()) * 116u;
    return mirrorIs(key, 1u, record, recordWord(record, 0), r_.CommittedInstanceIndex(), r_.CommittedGeometryIndex(), r_.CommittedPrimitiveIndex(),
        (float3x3)r_.CommittedObjectToWorld3x4(), w.Origin + w.Direction * r_.CommittedRayT() + gCam.position);
}

// What a pane could throw onto a place: how much (as much as the sun gives what faces it straight, times the cosine), from which spot of it, by which way.
struct Thrown { float3 light, d, q, n; uint at; };
// "s": a way to the sun; "u": which facet of what is not quite smooth. A facet as likely as there are such ones (the sine of GGX) gives, of light that comes
// from one way, F G (s.h) / (|d.n| (h.n)) of it, whose share for a place is as large as the sun's own disc is.
bool thrownBy(uint slot, float3 p, float3 n, float3 s, float2 u, out Thrown o)
{
    o = (Thrown)0;
    o.at = sunAt(slot);
    uint4 a = world.Load4(o.at + 64u);
    float3 m = asfloat(a.xyz), middle = (float3(asint(world.Load3(o.at + 16u))) + 0.5) * SUN_BOX - gCam.position, t, k;
    float high = dot(p - middle, m) - asfloat(a.w);
    if (!(high > 0.02)) return false;
    uint4 c = world.Load4(o.at + 80u);
    float rough = asfloat(c.w), alpha = max(rough * rough, 0.0015), wide = alpha * sqrt(u.x / max(1.0 - u.x, 0.002)), phi = 6.28318530718 * u.y;
    along(m, t, k);
    float3 h = normalize(m + (t * cos(phi) + k * sin(phi)) * wide);
    float sh = dot(s, h);
    o.d = s - 2.0 * sh * h; o.n = m;
    float down = -dot(o.d, m), faces = dot(n, o.d);
    if (!(sh > 0.02) || !(down > 0.02) || !(faces > 0.0) || !(high < SUN_FAR * down)) return false;
    o.q = p + o.d * (high / down);
    float3 its = o.q - middle;
    float2 x = (float2(dot(its, t), dot(its, k)) / (2.0 * SUN_BOX) + 0.5) * 1024.0;
    uint4 e = world.Load4(o.at + 32u);
    // (A hand's breadth more than was met: "mirrorThere" knows.)
    if (any(x < 1024.0 - float2(e.xy) - 4.0) || any(x > float2(e.zw) + 4.0)) return false;
    float2 of = asfloat(world.Load2(o.at + 96u)); // the share that mirrors, and how much it has faded in
    bool clear_ = (world.Load(o.at + 8u) & MIRROR_CLEAR) != 0u;
    float3 f = clear_ ? 1.0 - paneThrough(sh) : slanted(asfloat(c.xyz), sh);
    o.light = f * asfloat(world.Load3(64)) * (faces * min(sh / (down * max(dot(h, m), 0.1)), 2.0) * of.x * of.y);
    return all(isfinite(o.light)) && any(o.light > 0.0);
}
// Whether it gets there: how much of it.
float3 thrownLeft(Thrown o, float3 from, float3 facing, float3 s, bool plain)
{
    if (!mirrorThere(world.Load(o.at), o.q, o.n)) return 0.0;
    float3 to = o.q - from;
    float span = max(length(to), 1e-4);
    to /= span;
    float tmax = span - 0.05 / max(-dot(to, o.n), 0.02);
    if (!(dot(to, facing) > 0.0) || !(dot(to, o.n) < 0.0)) return 0.0;
    if (tmax > 0.01)
    {
        // (As "seesLamp" has it.)
        gSkip = plain && tmax > 2.0 * FLAT_REACH && dot(to, facing) < FLAT ? pastItself(from, to, facing, 0.004) : 0.004;
        bool gets = gSkip >= 0.0 && clear(from, to, tmax);
        gSkip = 0.0;
        if (!gets) return 0.0;
    }
    else gPane = false;
    float3 left = panes();
    return sunny(o.q + o.n * 0.02, s) ? left * panes() * cloudAt(o.q + gCam.position - asfloat(world.Load3(80))) : 0.0;
}
// The same for a place that has no list of its own, by "looks" of the "many" there are: what falls on it.
float3 thrownOn(float3 p, float3 from, float3 n, float3 g, uint many, uint looks)
{
    many = min(many, SUNS); looks = min(looks, many);
    if (!TINTED || !looks || !sunHigh()) return 0.0;
    float3 s = inSun(asfloat(world.Load3(48)));
    float2 u = rnd2();
    float total = 0.0, its = 0.0;
    Thrown best = (Thrown)0, o;
    uint first = min(uint(rnd() * float(many)), many - 1u);
    [loop] for (uint i = 0u; i < looks; i++)
    {
        if (!thrownBy(world.Load(OFF_SUNS + 16u + ((first + i) % many) * 4u) & (SUNS - 1u), p, n, s, u, o)) continue;
        float w = lum(o.light);
        total += w;
        if (rnd() * total < w) { best = o; its = w; }
    }
    if (!(its > 0.0)) return 0.0;
    return best.light * thrownLeft(best, from, g, s, true) * (total / its * float(many) / float(looks));
}
