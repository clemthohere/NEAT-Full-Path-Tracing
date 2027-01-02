// From VIPT by noasden (https://github.com/noasden/VIPT), GPL-3.0-or-later, changed for NEAT.
// Diffuse path tracing over the title's live acceleration structure, with its
// own material records, textures, tint palettes, lights, sun and sky.
#include "shared.hlsli"

// (The sampler is written out as one the driver has a place for before all others, src/render/sampler_places.rs: it compiles that place into the program.)
#define RS "RootFlags(CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED), RootConstants(num32BitConstants=9,b0), " \
    "UAV(u0), SRV(t5), SRV(t6), UAV(u3), SRV(t0), SRV(t1), SRV(t2), SRV(t7), SRV(t3), SRV(t4, flags = DATA_VOLATILE), CBV(b1), " \
    "StaticSampler(s0,filter=FILTER_MIN_MAG_MIP_LINEAR,addressU=TEXTURE_ADDRESS_WRAP,addressV=TEXTURE_ADDRESS_WRAP,addressW=TEXTURE_ADDRESS_WRAP," \
    "mipLODBias=0,maxAnisotropy=1,comparisonFunc=COMPARISON_NEVER,borderColor=STATIC_BORDER_COLOR_TRANSPARENT_BLACK,minLOD=0,maxLOD=12)"

cbuffer Settings : register(b0)
{
    uint bounces, samples;
    uint picks;   // how many lamps each place in the picture asks
    uint budget;  // how many cells of the light cache are lit anew each frame
    uint leftOut; // what of the title's own is left out: the first bits as "bare" of instead.hlsl has them
    uint second;  // whether there is a structure of what is near, and which night it is ("WINDOWS_NIGHT")
    float reach;  // how far rays go
    uint tune;
    uint tune2;   // further switches ("PARTS2" of render/paths.rs)
};
#define COMPARE (tune2 & 1u) // compare the rays' world with the picture (compare.hlsl)
#define QUICK (tune2 & 0x10000u) // Point 8: lamp-tagged cell aging, tile change detector & moving-occluder invalidation ("path_quick")
#define TWO_SCENES (second & 1u)
#define WINDOWS_NIGHT (second >> 1)  // for which rooms behind windows are lit: the evening's date, and above its 17 bits how many of a hundred
// "tune":
#define MISTY (tune & 1u)        // what is mirrored lies in the haze too
#define HALF_OF_THEM (tune & 2u) // every other pixel rests while it still knows a way
#define EARLY (tune & 4u)        // before the gather has counted the frame: glass.hlsl
#define SHOWN (tune & 8u)        // mirrors ask the last picture first ("shownThen")
#define SHOWS_LIGHT (tune & 0x8000u) // and light's ways do where it shows something matte ("shownHere")
#define OWN (tune & 16u)         // the title's own structure for rays to its lamps is there
#define AGED (tune & 32u)        // this light rested for a while just before: ticks do not say how old something is
#define JUMPED (tune & 0x4000u)  // the title's clock was just put on by ten minutes or more
// What a scene can switch off, to compare ("PARTS" of render/paths.rs):
#define SIGNS (tune & 64u)            // ways go to what glows, not only by chance (signs.hlsli)
#define GLOSSY (tune & 128u)          // metal and gloss are what they are behind the first place too
#define TRIES(n) (((samples >> 17) & (n)) != 0u) // to measure one way of doing a thing against another ("path_order", paths.rs)
#define SHADE (float((tune >> 8) & 31u) / 16.0)   // how much bounced light the shade outdoors gets, 1 as it is
#define GLINTS (tune & 0x2000u)       // each pixel has the light of all spots its tile knows in its mirror by a formula ("glints")
#define NARROW (float((tune >> 16) & 31u) / 16.0) // how much the title's own measure of narrow places counts, but on persons
#define THROUGH (tune & 0x1000000u)   // our light comes through hair and ears
#define FINE (tune & 0x2000000u)      // the haze has a finer grid of light
#define TINTED (tune & 0x4000000u)    // glass colours the light that comes through it, and bundles it
#define COVER (tune & 0x200000u)      // under cover less light comes from around, by the title's own rule ("cover")
#define AIRED (tune & 0x10000000u)    // the title's haze lies on the ways of light, too ("aired")
// (Only with THROUGH.) A lamp shines on people as on all else: the title has lamps that light nobody but people, beside whatever is there, and some
// that light all but them.
#define ALIKE ((tune & 0x9000000u) == 0x9000000u)
#define RESTS (tune & 0x800000u)      // where the sun or a lamp gives most of the light, what comes from around is asked for every other frame, or every fourth ("turnsOf")
#define WET (tune & 0x40000000u)      // of two layers that mirror each is the one the title takes it for, and has its lamps by its own normal ("filmAt")
#define GLITTER (tune & 0x20000000u)  // what the mirrors of the pixels around find counts for each ("glitter")
#define PAINTED (tune & 0x80000000u)  // for a look at what the title does with its two mirrors: the first is all red, the second all green, and there is no other light
// What was tuned once and stays as it is, for every profile.
#define PATH_TURNS 2.0        // for how many frames a way and a lamp are kept
#define SHARED 2u             // how many pixels around share theirs
#define CLAMP_MAX 100.0       // the bound on what one ray may bring, by how bright the picture is
#define NARROW_SKIN 0.55      // how much the title's own measure of narrow places counts on persons: on what they mirror ("FOLD_DEEP"), and in hair, where it only shares
                              // the light out between the strands ("skin")
#define FOLD_DEEP 0.6         // and what it leaves there where a place is so deep that rays miss it: only from there on it counts on hair as a whole and on what people mirror
#define FOLDS 0.8             // by which power of it the light on skin and clothes is laid out over the few centimetres that "skin" evens: no light is lost by that
#define DULL_LEAST 0.45       // from this roughness on one way does for light and mirror of what is varnished,
#define ONE_FROM 0.5          // and of all else
#define TWO_FROM 0.1          // but not where so many of its mirror's ways would go to what glows ("aim")
#define LAMP_LEAST 0.01       // the least size of a lamp for its shadows, as the title's rays to it have it (002e93a6cc2aa355)
#define LAMP_GAP 0.35         // how near a lamp things are its own housing,
RWByteAddressBuffer worldBytes : register(u0);
ByteAddressBuffer seenBytes : register(t4); // the same buffer, for what the program at work only reads
#include "bounds.hlsli"
#include "mist.hlsli"
#include "air.hlsli"
ByteAddressBuffer instances : register(t5);
ByteAddressBuffer triangles : register(t6);
RWByteAddressBuffer dump : register(u3);
ByteAddressBuffer instances1 : register(t7);
RaytracingAccelerationStructure scene : register(t0);  // what is far, made simply ("farFrom")
RaytracingAccelerationStructure scene1 : register(t2); // all that is near, if there is one
RaytracingAccelerationStructure ofLamps : register(t3); // what the title's own rays to its lamps go through
ByteAddressBuffer kinds : register(t1); // what each of the title's views is: "kindOf"
SamplerState wrapLinear : register(s0);

static float gLevel; // log average of the last frame's light, exposed
static uint gTick, gDiceTick, gRecordView, gRecordShift;
static uint2 gFull;
static Camera gCam;
void materialHeader(uint4 lists, uint4 looks, uint listed);
void materialFacts();
// The title's tables hold numbers of its views. In the frames after a jump of the camera a thing's number and the table
// that says what it is made of may be of different frames, and then such a number is any word: what is read by one is
// looked at first (render/views.rs, `kinds`: above 8 bits what it is, below how far behind 16 bytes a buffer's begin).
// The bytes of a picture's description taken for a buffer's address cost the card.
#define NOTHING 606782u  // a picture of nothing: noughts
#define NO_BYTES 606786u // the same as a buffer
uint viewOf(uint handle) { return min(handle & 0x7ffffffu, NOTHING); }
uint kindOf(uint slot) { return kinds.Load(slot << 2) >> 8; }
// "so": the view is what is read there. If not, and it is one, that is counted for the log, by what it was to be:
#define IS_RECORDS 0u // the records, or a list that "materials" noted
#define IS_CORNERS 1u // a thing's corners, by their order (1) and by what they are (2)
#define IS_VERTICES 2u
#define IS_NORMALS 3u
#define IS_CUT 4u     // the picture with a thing's holes
#define IS_COLOUR 5u  // a picture of its colours, or a row of colours
#define IS_ROW 6u
#define IS_LAMP 7u    // what a lamp throws, and how it looks in a mirror
#define IS_LIST 8u    // a list of a thing's own: paints, marks, colours
static uint gAmiss = 0u; // the last that was not, for "albedo": its slot; from 1 << 24 on it is no view at all ("named")
static uint gWrong = 0u; // the same for the log: slot, what it was to be << 24
static uint gReads = 16u, gAmissOf = 0u; // which of a thing's pictures is read, a bit; which were none. (Vehicles name theirs, "painted".)
bool looked(bool so, uint slot, uint as)
{
    // (The first ones are the title's own views of nothing, of each kind one: it names them where a thing has none.)
    // (Told to the log at the program's end, "tellWrong", the last one alone: told here it was written into the larger programs two hundred times.)
    bool bad = and(!so, slot >= 16u);
    gAmiss = select(bad, slot, gAmiss); gAmissOf |= select(bad, gReads, 0u);
    gWrong = select(and(bad, slot < NOTHING), slot | as << 24, gWrong);
    return so;
}
void tellWrong()
{
    [branch] if (gWrong != 0u)
    {
        uint times, at = OFF_WRONG + (gWrong >> 24) * 8u, slot = gWrong & 0xffffffu;
        world.InterlockedAdd(at, 1u, times);
        world.Store(at + 4u, slot | kindOf(slot) << 24);
    }
}
// A buffer, and the shift of its bytes.
uint2 bytesBy(uint slot, uint k, uint as) // ("k": what "kinds" has of it)
{
    bool so = looked((k >> 8) == 1u, slot, as);
    return uint2(select(so, slot, NO_BYTES), select(so, k & 255u, 0u));
}
uint2 bytesOf(uint handle, uint as) { uint slot = viewOf(handle); return bytesBy(slot, kinds.Load(slot << 2), as); }
bool flatBy(uint slot, uint k, uint as) { return looked(or(k == 4u, k == 5u), slot, as); }
bool isFlat(uint slot, uint as) { return flatBy(slot, kindOf(slot), as); }
uint flatOf(uint handle, uint as) { uint slot = viewOf(handle); return isFlat(slot, as) ? slot : NOTHING; }
bool isRound(uint slot, uint as) { uint k = kindOf(slot); return looked(k == 9u || k == 10u, slot, as); }
bool rowBy(uint slot, uint k, uint as) { return looked(and(k >= 2u, k <= 5u), slot, as); }
bool isRow(uint slot, uint as) { return rowBy(slot, kindOf(slot), as); }
// The numbers of the title's views that we note come from work of its own, which it leaves out where nothing asks for it, for as long as that lasts.
// Those of views that last are good for as long (below 606784, render/views.rs). One made for that work alone is written over some frames later: its
// number is anybody's then, and once was that of a picture that was gone. "since": the tick it was noted in.
bool stands(uint slot, uint since)
{
    uint k = kindOf(min(slot, NOTHING));
    bool good = select(slot > 606783u, gTick - since <= 2u && !AGED, or(slot > NOTHING, k == 1u));
    looked(or(good, slot > NOTHING), slot, IS_RECORDS);
    return good;
}
// The same of four, asked of the card's memory all at once ("header").
bool4 stand4(uint4 slots, uint since)
{
    uint4 at = min(slots, NOTHING) << 2;
    uint4 k = uint4(kinds.Load(at.x), kinds.Load(at.y), kinds.Load(at.z), kinds.Load(at.w)) >> 8;
    bool4 good = select(slots > 606783u, (bool4)(gTick - since <= 2u && !AGED), or(slots > NOTHING, k == 1u));
    [unroll] for (uint i = 0u; i < 4u; i++) looked(or(good[i], slots[i] > NOTHING), slots[i], IS_RECORDS);
    return good;
}

Camera seenFrom(uint a)
{
    uint4 v0 = world.Load4(a), v1 = world.Load4(a + 16), v2 = world.Load4(a + 32), v3 = world.Load4(a + 48);
    Camera c;
    c.x = asfloat(v0.xyz); c.exposure = asfloat(v0.w);
    c.y = asfloat(v1.xyz); c.z = asfloat(v2.xyz); c.position = asfloat(v3.xyz);
    return c;
}
// (The same out of the constants.)
Camera factCamera(uint a)
{
    Camera c;
    c.x = asfloat(facts.Load3(a)); c.exposure = asfloat(facts.Load(a + 12u));
    c.y = asfloat(facts.Load3(a + 16u)); c.z = asfloat(facts.Load3(a + 32u)); c.position = asfloat(facts.Load3(a + 48u));
    return c;
}
Camera camera(uint parity) { return seenFrom(OFF_CAM + (parity & 1u) * 96u); }
Camera eitherOf(bool first, Camera a, Camera b)
{
    Camera c;
    c.x = select(first, a.x, b.x); c.y = select(first, a.y, b.y); c.z = select(first, a.z, b.z);
    c.position = select(first, a.position, b.position); c.exposure = select(first, a.exposure, b.exposure);
    return c;
}
static Camera gOld; // the last frame's
static float gReach; // how far from the camera the near structure holds all there is ("isNear")
// The records that the title's sun reads in this frame, if it has noted them. (The frame's own are
// taken over later, by its probes: until then the last frame's do.)
void sunsRecords()
{
    if (facts.Load(OFF_SILH + 16u) != gTick) return;
    uint2 r = facts.Load2(776);
    gRecordView = r.x; gRecordShift = r.y;
}
// (Every program begins with this, for every pixel: with FACTS it is there, made once for all of them by "tellFacts". For what is not: the card waits for its
// memory longer than it takes to work out much, so a program asks for all it will need of a thing at once, whether it turns out to need it or not, and not for
// each word behind the last one's "if". "&&", "||" and "?" are such ifs too.)
void header()
{
#ifdef FACTS
    gTick = facts.Load(0); gFull = facts.Load2(16);
    gLevel = asfloat(facts.Load(FACT_HEAD)); gReach = asfloat(facts.Load(FACT_HEAD + 4u));
    materialFacts();
    gRecordView = facts.Load(FACT_HEAD + 48u); gRecordShift = facts.Load(FACT_HEAD + 52u);
    gCam = factCamera(FACT_CAM); gOld = factCamera(FACT_OLD);
#else
    uint4 first = facts.Load4(0);
    uint2 full = facts.Load2(16);
    uint3 r = facts.Load3(32);
    uint4 lists = facts.Load4(944), looks = facts.Load4(960);
    uint listed = facts.Load(976);
    float level = asfloat(facts.Load(124));
    Camera even_ = camera(0u), odd = camera(1u);
    gTick = first.x; gReach = asfloat(first.z);
    gFull = full;
    gLevel = select(level > 1e-6, level, 0.05);
    bool turn = (gTick & 1u) != 0u;
    gCam = eitherOf(turn, odd, even_); gOld = eitherOf(turn, even_, odd);
    uint k = kinds.Load(min(r.x, NOTHING) << 2) >> 8;
    materialHeader(lists, looks, listed);
    bool there = select(r.x > 606783u, gTick - r.z <= 2u && !AGED, or(r.x > NOTHING, k == 1u));
    looked(or(there, r.x > NOTHING), r.x, IS_RECORDS);
    gRecordView = select(there, r.x, NO_BYTES); gRecordShift = select(there, r.y, 0u);
    if (EARLY)
    {
#ifdef WATER
        gCam = seenFrom(OFF_WATER + 32u);
#else
        gCam = seenFrom(OFF_GLASS + 32u);
#endif
        // What the title's sun pass noted in this frame; at night there is none, and
        // what it noted last may be long gone: the last frame's own does then.
        if (facts.Load(40) != gTick) sunsRecords();
    }
#endif
    gDiceTick = gTick;
}
float3 viewRay(uint2 full)
{
    float2 uv = (float2(full) + 0.5) / float2(gFull);
    return gCam.x * (uv.x * 2.0 - 1.0) + gCam.y * (1.0 - 2.0 * uv.y) + gCam.z;
}

// ------------------------------------------------------------- random numbers
uint hash32(uint x) { x ^= x >> 16; x *= 0x7feb352du; x ^= x >> 15; x *= 0x846ca68bu; return x ^ (x >> 16); }
static uint gSeed;
static uint gDimension;
// 4-byte replay key for a pixel's way (Points 8 & 9): 23-bit pixel index (< PIXELS) + 9-bit frame tag (reconstructs exact tick within 511 frames).
uint packDice(uint pixel, uint tick) { return (pixel & 0x7fffffu) | ((tick & 0x1ffu) << 23); }
uint unpackDicePixel(uint packed) { return packed & 0x7fffffu; }
uint unpackDiceTick(uint packed, uint nowTick) { return nowTick - ((nowTick - (packed >> 23)) & 0x1ffu); }
float rnd(uint tick)
{
    // One low-discrepancy sequence in time per pixel and dimension.
    uint base = hash32(gSeed + gDimension * 0x9e3779b9u);
    gDimension++;
    uint v = base + (tick & 1023u) * 0x9e3779b9u;
    if (gDimension > 4u) v = hash32(base ^ hash32(tick * 0x2c1b3c6du + gDimension));
    return float(v >> 8) * (1.0 / 16777216.0);
}
float rnd() { return rnd(gDiceTick); }
float2 rnd2(uint tick)
{
    uint a = hash32(gSeed + gDimension * 0x9e3779b9u);
    uint b = hash32(a ^ 0x5bd1e995u);
    gDimension += 2u;
    uint t = tick & 4095u;
    return float2(a + t * 3242174889u, b + t * 2447445414u) * (1.0 / 4294967296.0);
}
float2 rnd2() { return rnd2(gDiceTick); }
// The first ray of each pixel: neighbours in the picture take neighbouring
// places of one even sequence, so a few pixels together see all around.
uint hilbert(uint2 p)
{
    uint i = 0;
    p &= 63u;
    [unroll] for (uint s = 32u; s > 0u; s >>= 1)
    {
        uint rx = (p.x & s) ? 1u : 0u, ry = (p.y & s) ? 1u : 0u;
        i += s * s * ((3u * rx) ^ ry);
        if (ry == 0u)
        {
            if (rx == 1u) p = 63u - p;
            p = p.yx;
        }
    }
    return i;
}
float2 evenly(uint2 p, uint t, uint2 shift = 0u)
{
    uint i = hilbert(p) + 288u * (t & 1023u);
    return float2(i * 3242174889u + shift.x, i * 2447445414u + shift.y) * (1.0 / 4294967296.0);
}
float3 cosineSample(float3 n, float2 u)
{
    float phi = 6.28318530718 * u.y, r = sqrt(u.x);
    float s = n.z >= 0.0 ? 1.0 : -1.0;
    float a = -1.0 / (s + n.z), b = n.x * n.y * a;
    float3 t = float3(1.0 + s * n.x * n.x * a, s * b, -s * n.x);
    float3 k = float3(b, s + n.y * n.y * a, -n.y);
    return normalize(t * (r * cos(phi)) + k * (r * sin(phi)) + n * sqrt(max(0.0, 1.0 - u.x)));
}

void frame(float3 n, out float3 t, out float3 k)
{
    float s = n.z >= 0.0 ? 1.0 : -1.0, a = -1.0 / (s + n.z), b = n.x * n.y * a;
    t = float3(1.0 + s * n.x * n.x * a, s * b, -s * n.x);
    k = float3(b, s + n.y * n.y * a, -n.y);
}

// ------------------------------------------------------------ title materials
uint recordWord(uint record, uint at)
{
    ByteAddressBuffer b = ResourceDescriptorHeap[gRecordView];
    return b.Load(record + at + gRecordShift);
}
uint4 recordWord4(uint record, uint at)
{
    ByteAddressBuffer b = ResourceDescriptorHeap[gRecordView];
    return b.Load4(record + at + gRecordShift);
}
// What the record of a thing says of what it looks like, all at once.
struct Thing
{
    uint4 head;  // what it is; how it casts shadows; ...; the list of its corners
    uint verts;  // what stands at its corners
    uint4 its;   // its picture, which cloth it is of, its row of colours, its material's list
    float4 xform;
    float least; // how much of its picture is there where there is no hole
};
Thing thingOf(uint record)
{
    ByteAddressBuffer b = ResourceDescriptorHeap[gRecordView];
    uint at = record + gRecordShift;
    Thing t;
    t.head = b.Load4(at); t.verts = b.Load(at + 16u); t.its = b.Load4(at + 52u); t.xform = asfloat(b.Load4(at + 68u)); t.least = asfloat(b.Load(at + 84u));
    return t;
}
// The numbers of a triangle's corners, in the order the rays know them by. ("head": the record's first
// four words. Of some things the first corner and the last change places. Most lists are packed; that of some plants is
// plain, three numbers a triangle, as the title's decals tell them apart: shaders/replace/1f1fbd86759b3da2.compute.hlsl.)
#define TEXELS 12u // a buffer's texels, among the kinds of views (render/views.rs, `Kind`)
uint3 cornersBy(uint4 head, uint prim, uint kind) // ("kind": what "kinds" has of their list)
{
    uint plain = viewOf(head.w);
    if ((kind >> 8) == TEXELS)
    {
        Buffer<uint> list = ResourceDescriptorHeap[NonUniformResourceIndex(plain)];
        uint3 w = uint3(list.Load(3u * prim), list.Load(3u * prim + 1u), list.Load(3u * prim + 2u));
        return (head.y & 64u) ? w.zyx : w;
    }
    uint2 view = bytesBy(plain, kind, IS_CORNERS);
    uint slot = view.x, s = view.y;
    ByteAddressBuffer b = ResourceDescriptorHeap[NonUniformResourceIndex(slot)];
    uint2 h = b.Load2(s);
    uint base = ((h.x << 4) & 0x1ffff0u) | 12u;
    uint t = b.Load(s + base + prim * 4u);
    uint2 m = b.Load2(s + 12u + (32752u & (t >> 17)));
    uint ib = (base + (h.y << 2)) + ((((m.x << 2) & 65536u) | (m.y & 65535u)) << 1);
    uint3 at = ib + uint3(254u & (t << 1), 254u & (t >> 6), 254u & (t >> 13));
    uint3 v;
    [unroll] for (uint k = 0; k < 3; k++)
    {
        uint w = b.Load((at[k] & 0x7ffffffcu) + s);
        v[k] = (at[k] & 2u) ? w >> 16 : w & 65535u;
    }
    return (head.y & 64u) ? v.zyx : v;
}
uint3 corners(uint4 head, uint prim) { return cornersBy(head, prim, kinds.Load(viewOf(head.w) << 2)); }
// Two numbers of each corner: "said" is how they stand there, and their scale.
uint2 formOf(uint2 view, uint which)
{
    ByteAddressBuffer buf = ResourceDescriptorHeap[NonUniformResourceIndex(view.x)];
    return uint2(buf.Load(which + view.y), buf.Load(124u + view.y));
}
void pairsBy(uint2 view, uint2 said, uint3 v, out float2 a, out float2 b, out float2 c)
{
    ByteAddressBuffer buf = ResourceDescriptorHeap[NonUniformResourceIndex(view.x)];
    uint3 at = ((said.x >> 3) & 60u) * v + ((said.x >> 7) & 0x1fffffcu) + view.y;
    uint2 x = buf.Load2(at.x), y = buf.Load2(at.y), z = buf.Load2(at.z);
    // (Two floats, or two steps of 16 bits in the first word.)
    bool floats = (said.x & 15u) == 2u;
    float scale = asfloat(said.y);
    int3 q = int3(x.x, y.x, z.x);
    a = select(floats, asfloat(x), max(float2((q.x << 16) >> 16, q.x >> 16) / 32767.0, -1.0) * scale);
    b = select(floats, asfloat(y), max(float2((q.y << 16) >> 16, q.y >> 16) / 32767.0, -1.0) * scale);
    c = select(floats, asfloat(z), max(float2((q.z << 16) >> 16, q.z >> 16) / 32767.0, -1.0) * scale);
}
// Twice the size of a triangle as it was made, by where its corners are in the
// title's own list of them: three floats each (3), or steps of 24, 24 and 16 bits
// (2) whose lengths stand at 112. 0: not known.
float madeBy(uint2 view, uint3 v)
{
    ByteAddressBuffer b = ResourceDescriptorHeap[NonUniformResourceIndex(view.x)];
    uint s = view.y, w = b.Load(s), form = w & 31u;
    float3 far_ = asfloat(b.Load3(112u + s));
    uint3 at = ((w >> 3) & 60u) * v + ((w >> 7) & 0x1fffffcu) + s;
    float3 e, f;
    if (form == 3u)
    {
        float3 p = asfloat(b.Load3(at.x));
        e = asfloat(b.Load3(at.y)) - p; f = asfloat(b.Load3(at.z)) - p;
    }
    else if (form == 2u)
    {
        uint2 p = b.Load2(at.x), q = b.Load2(at.y), r = b.Load2(at.z);
        int3 o = int3(p.x >> 8, (p.x & 255u) | ((p.y & 65535u) << 8), p.y >> 16);
        e = float3(int3(q.x >> 8, (q.x & 255u) | ((q.y & 65535u) << 8), q.y >> 16) - o) * far_;
        f = float3(int3(r.x >> 8, (r.x & 255u) | ((r.y & 65535u) << 8), r.y >> 16) - o) * far_;
    }
    else return 0.0;
    float area = length(cross(e, f));
    return isfinite(area) ? area : 0.0;
}
float madeArea(uint slot, uint3 v) { return madeBy(bytesOf(slot, IS_VERTICES), v); }
// Fences, grilles, railings: the title's rays take them for walls. Ours look
// for the holes.
bool cutOut(Thing t) { return (t.head.x & 256u) && ((t.head.x & 7u) == 0u || (t.head.x & 7u) == 2u) && t.least > 0.0; }
// Panes, water and the like: light goes through.
#define SEE_THROUGH (4096u | 2048u | 245760u | 512u)
// Of these the ones the title's own rays keep to shade them as glass (its mirrors' any-hit programs). A ray that finds one on its way notes that, and
// "panes" says what they all leave of its light (tint.hlsli).
#define PANES 245760u
bool isPane(uint head) { return TINTED && (head & PANES) && !(head & (SEE_THROUGH & ~PANES)); }
// Water: sea, rivers, pools. All ways go through it but those of mirrors, that show it as the
// title draws it ("sea", path.hlsl): what they had was the bottom of the bay, or nothing at all.
#define OF_WATER 512u
bool isWater(uint head) { return (head & SEE_THROUGH) == OF_WATER; }
static bool gSea = false;
static bool gPane = false;
struct Way { float3 o, d; float tmin, tmax; uint sees; };
static Way gWay;
// Where on its picture a place of a thing is, and which picture that is. (A ray through a tree asks this for leaf after leaf: whatever does not wait for something
// else is asked for together.)
float2 onPicture(Thing t, uint prim, float2 bary, out uint picture)
{
    uint list = viewOf(t.head.w), verts = viewOf(t.verts), cut = viewOf(t.its.x);
    uint listed = kinds.Load(list << 2), stood = kinds.Load(verts << 2), shown = kinds.Load(cut << 2) >> 8;
    picture = select(looked(or(shown == 4u, shown == 5u), cut, IS_CUT), cut, NOTHING);
    uint2 view = bytesBy(verts, stood, IS_VERTICES), said = formOf(view, 12u);
    float2 a, b, c;
    pairsBy(view, said, cornersBy(t.head, prim, listed), a, b, c);
    return a + (b - a) * bary.x + (c - a) * bary.y;
}
// Whether there is no hole. "leaf": its picture lies as the record says, and without a place on it there is nothing.
bool filled(Thing t, uint prim, float2 bary, bool leaf, float level, float least)
{
    uint picture;
    float2 uv = onPicture(t, prim, bary, picture);
    uv = select(leaf, uv * t.xform.xy + t.xform.zw, uv);
    Texture2D<float4> its = ResourceDescriptorHeap[NonUniformResourceIndex(picture)];
    return or(its.SampleLevel(wrapLinear, uv, level).w >= least, and(!leaf, !all(isfinite(uv))));
}
bool holeless(Thing t, uint prim, float2 bary) { return viewOf(t.its.x) == 0u || filled(t, prim, bary, false, 1.0, max(t.least, 0.1)); }
// The cut-out test of the title's own resolve: type 3, alpha at least 0.1.
bool solidBy(Thing t, uint prim, float2 bary)
{
    if (gSea && isWater(t.head.x)) return true;
    if (t.head.x & SEE_THROUGH) { gPane = gPane || isPane(t.head.x); return false; }
    bool leaf = (t.head.x & 7u) == 3u, none = viewOf(t.its.x) == 0u;
    if (!leaf && (none || !cutOut(t))) return true;
    // Trees far off, without a texture of their own: about half of them holes.
    if (none) return (hash32(prim * 0x9e3779b1u ^ uint(bary.x * 48.0) * 0x85ebca77u ^ uint(bary.y * 48.0) * 0xc2b2ae3du) & 255u) < 140u;
    return filled(t, prim, bary, leaf, 1.0, leaf ? 0.1 : max(t.least, 0.1));
}
bool solid(uint record, uint prim, float2 bary) { return solidBy(thingOf(record), prim, bary); }
struct Hit
{
    uint kind;      // 0 sky, 1 hit
    float t;
    float3 position, normal;
    uint record, prim, instance;
    float2 bary;
    float stretch;   // how many times larger the triangle is than it was made
    bool shaped;     // normal from real positions
};
// The structures may have opacity micromaps. (Programs before shader model 6.9 are told so beside
// them, by a flag of their pipelines.)
// Boxes of the title's own that some structures have besides triangles are nothing to ours: skipped, they take none
// of a walk's steps.
#if __SHADER_TARGET_MINOR >= 9
#define QUERY(flags) RayQuery<(flags) | RAY_FLAG_SKIP_PROCEDURAL_PRIMITIVES, RAYQUERY_FLAG_ALLOW_OPACITY_MICROMAPS>
#else
#define QUERY(flags) RayQuery<(flags) | RAY_FLAG_SKIP_PROCEDURAL_PRIMITIVES>
#endif
#define WALK(q, limit) WALKS(q, limit, solid(r, q.CandidatePrimitiveIndex(), q.CandidateTriangleBarycentrics()))
#define WALKS(q, limit, stops) \
    { uint n = 0; while (q.Proceed()) { \
        if (++n > limit) { q.Abort(); break; } \
        if (q.CandidateType() == CANDIDATE_NON_OPAQUE_TRIANGLE) { \
            uint r = ((q.CandidateInstanceContributionToHitGroupIndex() & 0xffffffu) + q.CandidateGeometryIndex()) * 116u; \
            if (stops) q.CommitNonOpaqueTriangleHit(); } } }

static float3x3 gTurned; // how the thing hit last stands in the world
// Which things a ray meets, by the bits the title gives them. Light that bounces: all but what is
// there for mirrors alone. Mirrors: what the title's own rays for them meet ("RaytraceVBuffer"),
// so the locks of people's hair and small things that hang on walls too, but not the
// blocks that only keep light out.
#define LIGHT_SEES 222u
#define MIRROR_SEES 0xD5u
static uint gSees = LIGHT_SEES;
Hit intersect1(uint which, float3 o, float3 d, float tmin, float tmax)
{
    Hit h = (Hit)0;
    RayDesc r = { o, tmin, d, tmax };
    QUERY(RAY_FLAG_CULL_BACK_FACING_TRIANGLES) q;
    if (which) q.TraceRayInline(scene1, RAY_FLAG_NONE, gSees, r);
    else q.TraceRayInline(scene, RAY_FLAG_NONE, gSees, r);
    WALK(q, 96u)
    if (q.CommittedStatus() != COMMITTED_TRIANGLE_HIT) return h;
    h.kind = 1;
    h.t = q.CommittedRayT();
    h.position = o + d * h.t;
    h.normal = -d;
    h.bary = q.CommittedTriangleBarycentrics();
    h.prim = q.CommittedPrimitiveIndex();
    h.instance = q.CommittedInstanceID();
    uint g = q.CommittedGeometryIndex();
    h.record = ((q.CommittedInstanceContributionToHitGroupIndex() & 0xffffffu) + g) * 116u;
    uint off = which ? instances1.Load(4u * q.CommittedInstanceIndex()) : instances.Load(4u * q.CommittedInstanceIndex());
    if (off == 0xffffffffu) return h;
    uint count = triangles.Load(off);
    uint2 bounds = triangles.Load2(off + 4u * (g + 1u));
    if (g >= count || bounds.y <= bounds.x || h.prim >= bounds.y - bounds.x) return h;
    // The way it faces as it was made (rays.hlsl, "positions"); an area turns with
    // the cofactors of the matrix that turns its edges, and grows by how long that gets.
    uint facing = triangles.Load(off + 4u * (count + 2u) + 4u * (bounds.x + h.prim));
    if (facing == 0x80008000u) return h;
    float3 made = octDecode(float2(int2(facing << 16, facing) >> 16) * (0.5 / 32767.0) + 0.5);
    float3x3 m = (float3x3)q.CommittedObjectToWorld3x4();
    gTurned = m;
    float3 n = float3(dot(cross(m[1], m[2]), made), dot(cross(m[2], m[0]), made), dot(cross(m[0], m[1]), made));
    float l = length(n);
    if (!(l > 1e-12) || !isfinite(l)) return h;
    n /= l;
    h.normal = dot(n, d) > 0.0 ? -n : n;
    h.stretch = l;
    h.shaped = true;
    return h;
}
// The near structure holds all there is around the camera up to a distance the title says. The far
// one holds the same places as well, but as simply as they look from afar: a sheet of ground
// without kerbs, walls without windows, a little beside the real ones. It counts from where a way
// leaves what is near, as for the title's own rays.
float nearReach() { return gReach; }
bool isNear(float3 o) { float r = nearReach(); return TWO_SCENES && (!(r > 0.0) || dot(o, o) <= r * r); }
float farFrom(float3 o, float3 d, float tmin)
{
    float r = nearReach(), along = dot(o, d), left = r * r - dot(o, o);
    return TWO_SCENES && r > 0.0 && left > 0.0 ? max(tmin, sqrt(along * along + left) - along) : tmin;
}
Hit intersect(float3 o, float3 d, float tmin, float tmax)
{
    Hit h = (Hit)0;
    if (isNear(o)) h = intersect1(1u, o, d, tmin, tmax);
    float from = farFrom(o, d, tmin), to = h.kind ? h.t : tmax;
    if (from < to)
    {
        Hit g = intersect1(0u, o, d, from, to);
        if (g.kind) return g;
    }
    return h;
}
// The rays' models are coarse: what a mirror shows of them is as round as their
// maker meant it, by the normals of their corners, read as the title reads them.
// Right after the ray that found it.
float3 cornerNormal(uint w, uint rule)
{
    if (rule == 0u) return float3(w & 1023u, (w >> 10) & 1023u, (w >> 20) & 1023u) * (2.0 / 1023.0) - 1.0;
    if (rule == 1u || int(w) < 0) return octDecode(float2(w & 1023u, (w >> 10) & 1023u) * (2.0 / 1023.0) - 1.0);
    return octDecode(float2(w & 255u, (w >> 8) & 255u) * (2.0 / 255.0) - 1.0);
}
// A thing is round where the normals of a triangle's corners are not far from how it lies: 36 degrees leave out less than what has six sides around. The boxes that stand
// for walls, houses and mouldings in the rays' scene have one normal for each of their eight corners, 55 degrees from all three sides that meet there, and are not round.
#define ROUND_MOST 0.8
static float gRoundWas = 1.0; // how far it would have leaned without that (for the log)
float3 rounded(Hit h, float3 d)
{
    uint4 place = recordWord4(h.record, 28), head = recordWord4(h.record, 0); // first corner, step; where, step
    uint2 form = recordWord4(h.record, 44).xy;
    uint apart = recordWord(h.record, 20) & 0x7ffffffu, slot = viewOf(recordWord(h.record, 16));
    bool own = form.y == 0u && apart != 0u;
    if (!h.shaped || (own ? place.y : place.w) == 0u || (!own && form.y == 0u && form.x == 1u)) return h.normal;
    uint rule = form.y != 0u ? 0u : (own ? (form.x == 2u ? 2u : 1u) : (form.x == 0u ? 0u : 2u));
    uint from = own ? viewOf(apart) : slot, stood = kinds.Load(from << 2), listed = kinds.Load(viewOf(head.w) << 2);
    uint3 v = cornersBy(head, h.prim, listed), w;
    if (own)
    {
        if (!looked((stood >> 8) == 12u, from, IS_NORMALS)) return h.normal;
        Buffer<uint> b = ResourceDescriptorHeap[NonUniformResourceIndex(apart)];
        w = uint3(b[(place.x + v.x) * place.y], b[(place.x + v.y) * place.y], b[(place.x + v.z) * place.y]);
    }
    else
    {
        uint2 view = bytesBy(from, stood, IS_VERTICES);
        ByteAddressBuffer b = ResourceDescriptorHeap[NonUniformResourceIndex(view.x)];
        uint3 at = place.z + v * place.w + view.y;
        w = uint3(b.Load(at.x), b.Load(at.y), b.Load(at.z));
    }
    float3 a = mul(gTurned, cornerNormal(w.x, rule)), b_ = mul(gTurned, cornerNormal(w.y, rule)), c = mul(gTurned, cornerNormal(w.z, rule));
    float3 n = a * (1.0 - h.bary.x - h.bary.y) + b_ * h.bary.x + c * h.bary.y;
    float l = dot(n, n);
    if (!(l > 1e-8) || !isfinite(l)) return h.normal;
    n *= rsqrt(l);
    if (dot(n, h.normal) < 0.0) n = -n;
    // Too far from how the triangle lies: read wrongly, or not to be seen so.
    if (!(dot(n, h.normal) > 0.5 && dot(n, d) < -0.01)) return h.normal;
    gRoundWas = dot(n, h.normal);
    float3 off = abs(float3(dot(a, h.normal), dot(b_, h.normal), dot(c, h.normal))), long_ = float3(length(a), length(b_), length(c));
    return all(off >= ROUND_MOST * long_) ? n : h.normal;
}
// The same, through the holes of what the scene holds as one solid sheet.
Hit beyond(float3 o, float3 d, float tmin, float tmax)
{
    Hit h;
    gPane = false;
    gWay.o = o; gWay.d = d; gWay.tmin = tmin; gWay.sees = gSees;
    [loop] for (uint i = 0; i < 4u; i++)
    {
        h = intersect(o, d, tmin, tmax);
        if (!h.kind || i == 3u) break;
        Thing t = thingOf(h.record);
        if (!cutOut(t) || holeless(t, h.prim, h.bary)) break;
        tmin = h.t + 0.002;
    }
    gWay.tmax = h.kind ? h.t : tmax;
    return h;
}
// How far a ray to the sun or to a lamp goes before anything counts. Nothing, from a place whose rays start a finger's breadth before it: with 4 mm all of a wall that is
// less than that below its ceiling was in the sun, through the ceiling, and a cell that begins there had it as a whole. ("seesLamp" has other starts.)
static float gSkip = 0.0;
// What is wound around a thing, a string of lights on a trunk, is a closed shell
// for the rays, a little off it. From the trunk they all run into its inside: that
// does not count. (Not of people, vehicles nor leaves.) Nor does the ground from
// below (4) within SHELL: where it is soft, mud or gravel, the picture has it some
// centimetres under the rays' own, and it was black there in the sun.
#define SHELL 0.4
bool fromBehind(bool front, float t, uint record)
{
    uint sort = recordWord(record, 0) & 7u;
    return !front && (sort == 0u || (sort == 4u && t < SHELL));
}
bool inShell(bool front, float t, uint record) { return t < SHELL && fromBehind(front, t, record); }
// A simplified tree is there twice: solid, for the light that bounces, and as a card with its picture
// as the sun sees it, for the sun's rays alone.
// (What the title's own rays to the sun and to its lamps meet, and no more: only its probes' structure has the
// blocks that stand in windows and doors, 0x08, which keep what bounces out of rooms, and its water, 0x10.
// The masks of the title's near rays, 0xD5 and 0xE5, have 0x01 and 0x04 too: solid shells of people's hair around
// their heads, and small things. But its near structure for shadows holds none of the first, and of the second
// hardly any: 0 of 80 within 100 m, at another place 6 of 66. In ours they would throw shadows that
// the title's picture has not.)
#define SUN_SEES 0xA0u
#define LAMP_SEES 0xC4u
float silhouette(uint instance, float3 p);
bool pictures() { uint4 v = facts.Load4(OFF_SILH); uint when = facts.Load(OFF_SILH + 16u); return v.x != 0u && v.z != 0u && gTick - when <= 2u && !AGED; }
bool stops(uint record, uint prim, float2 bary, uint instance, float3 p)
{
    Thing t = thingOf(record);
    if (!(t.head.y & 32u)) return solidBy(t, prim, bary);
    float s = silhouette(instance, p);
    return s >= 0.0 && s >= t.least;
}
#define WALK_CLEAR(q) WALKS(q, 48u, stops(r, q.CandidatePrimitiveIndex(), q.CandidateTriangleBarycentrics(), q.CandidateInstanceID(), o + d * q.CandidateTriangleRayT()))
#define BLOCKER(q) (((q.CommittedInstanceContributionToHitGroupIndex() & 0xffffffu) + q.CommittedGeometryIndex()) * 116u)
bool clear1(uint which, uint sees, float3 o, float3 d, float tmin, float tmax)
{
    RayDesc w = { o, tmin, d, tmax };
    QUERY(RAY_FLAG_ACCEPT_FIRST_HIT_AND_END_SEARCH) q;
    // The ground of the rays' scene is rougher than the picture's and here and
    // there above it: from below it does not count, as for the sun.
    if (which) q.TraceRayInline(scene1, RAY_FLAG_NONE, sees, w);
    else q.TraceRayInline(scene, RAY_FLAG_CULL_BACK_FACING_TRIANGLES, sees, w);
    WALK_CLEAR(q)
    if (q.CommittedStatus() == COMMITTED_NOTHING) return true;
    // Plain things do not count from behind, however far: a pane is one sheet that looks out, and rooms got
    // none of the street lamps' light through their doors. (The title's own rays to the lamps, and ours for
    // light that bounces, meet nothing from behind; what has two sides is marked so in the scene.)
    if (!which || !fromBehind(q.CommittedTriangleFrontFace(), q.CommittedRayT(), BLOCKER(q))) return false;
    q.TraceRayInline(scene1, RAY_FLAG_CULL_BACK_FACING_TRIANGLES, sees, w);
    WALK_CLEAR(q)
    return q.CommittedStatus() == COMMITTED_NOTHING;
}
// The title's own rays to its lamps meet another structure than its probes do, and so do ours besides: it has all that is
// drawn near the camera, down to skirting boards and thresholds, and what stops light there does from both sides.
// Panes are not in it. Without it a lamp outside shone in between wall and floor, where the inner face of the wall ends
// and the outer one is met from behind, onto the carpet along it. The title starts its rays up to 5 cm off what is
// seen: things in there are not made as finely as they are drawn, and from inside of one all would be dark.
#define OWN_REACH 30.0
#define OWN_FROM 0.03
bool clearOfOwn(float3 o, float3 d, float tmin, float tmax, uint which = RAY_FLAG_NONE)
{
    float along = dot(o, d), left = OWN_REACH * OWN_REACH - dot(o, o);
    RayDesc w = { o, tmin, d, min(tmax, sqrt(along * along + max(left, 0.0)) - along) };
    if (!OWN || !(left > 0.0) || !(w.TMin < w.TMax)) return true;
    QUERY(RAY_FLAG_ACCEPT_FIRST_HIT_AND_END_SEARCH) q;
    q.TraceRayInline(ofLamps, which, LAMP_SEES, w);
    // (What belongs to a lamp is marked above the 14 bits of its record: it does not count for that one.)
    WALKS(q, 48u, !(q.CandidateInstanceContributionToHitGroupIndex() & 0xFFC000u)
        && stops(r, q.CandidatePrimitiveIndex(), q.CandidateTriangleBarycentrics(), q.CandidateInstanceID(), o + d * q.CandidateTriangleRayT()))
    return q.CommittedStatus() == COMMITTED_NOTHING;
}
bool clear(float3 o, float3 d, float tmax, uint sees = LAMP_SEES)
{
    float tmin = min(gSkip, 0.5 * tmax), from = farFrom(o, d, tmin);
    gPane = false;
    gWay.o = o; gWay.d = d; gWay.tmin = tmin; gWay.tmax = tmax; gWay.sees = sees;
    return (!isNear(o) || clear1(1u, sees, o, d, tmin, tmax)) && (from >= tmax || clear1(0u, sees == (SUN_SEES | 0x04u) ? (sees & ~0x04u) : sees, o, d, from, tmax));
}
// The way to a lamp.
bool clearToLamp(float3 o, float3 d, float tmax) { return clearOfOwn(o, d, OWN_FROM, tmax) && clear(o, d, tmax); }
// The rays' models are coarse: light that comes in flat along a surface ran into the next facet of that same surface, and
// the side of a mattress was full of long dark spots. Right before a surface what lies nearly as it does counts as
// itself; what stands on it does not. From where on all counts (below 0: something is in the way before that).
#define FLAT 0.4        // light no steeper than this over the surface (a cosine)
#define FLAT_REACH 0.06 // metres
#define SAME_FACE 0.7   // how alike two faces lie
float pastItself(float3 o, float3 d, float3 n, float from)
{
    if (!isNear(o)) return from;
    uint sees = gSees;
    gSees = LAMP_SEES;
    [loop] for (uint i = 0u; i < 4u && from < FLAT_REACH; i++)
    {
        Hit h = intersect1(1u, o, d, from, FLAT_REACH);
        if (!h.kind) break;
        if (!(h.shaped && dot(h.normal, n) > SAME_FACE)) { from = -1.0; break; }
        from = h.t + 0.001;
    }
    gSees = sees;
    return from;
}
// The way to a lamp from what is seen, which lies as "n". "plain": it is no person, and what lies nearly as it
// does right before it counts as itself. The title's own structure has no such things to leave out: along the foot of a wall
// all within OWN_FROM of it would be lit through it when the light comes in flat. What stands there is met from a little
// higher up as well, where nothing that lies as the place does is in the way, and from its front.
#define OWN_ABOVE 0.02
bool seesLamp(float3 o, float3 d, float3 n, float tmax, float skip, bool plain)
{
    bool grazing = plain && skip < FLAT_REACH && tmax > 2.0 * FLAT_REACH && dot(d, n) < FLAT;
    if (!clearOfOwn(o, d, max(skip, OWN_FROM), tmax)) return false;
    if (plain && skip < OWN_FROM && tmax > OWN_FROM && !clearOfOwn(o + n * (grazing ? OWN_ABOVE : 0.005), d, 0.0, min(OWN_FROM + 0.01, tmax), RAY_FLAG_CULL_BACK_FACING_TRIANGLES)) return false;
    gSkip = grazing ? pastItself(o, d, n, skip) : skip;
    bool sees = gSkip >= 0.0 && clear(o, d, tmax);
    gSkip = 0.0;
    return sees;
}
// Whether the sun shines there. (Where the trees' pictures are not known their solid ones cast the shade.)
bool sunny(float3 o, float3 d) { return clear(o, d, reach, pictures() ? (SUN_SEES | 0x04u) : LAMP_SEES); }
// The sun is a disc: a way to some place of it. What is seen itself or in a mirror has
// shadows that get softer the farther away what casts them is.
#define SUN_DISC 0.0047
// Behind clouds its light comes from all around it, the more so the less they let through: thin things
// cast no shadow then. How wide it gets is the title's ("sunRecords").
float sunDisc(float through)
{
    float2 wide = asfloat(facts.Load2(928));
    float cloud = saturate(1.0 - through);
    float overcast = 0.07 * smoothstep(0.15, 1.0, cloud);
    return sqrt(SUN_DISC * SUN_DISC + max(max(wide.y - wide.x, 0.0) * cloud, overcast * overcast));
}
float3 inSun(float3 s, float through)
{
    float3 side = normalize(cross(abs(s.z) < 0.9 ? float3(0.0, 0.0, 1.0) : float3(1.0, 0.0, 0.0), s)), up = cross(s, side);
    float2 u = rnd2();
    float r = sunDisc(through) * sqrt(u.x), a = 6.2831853 * u.y;
    return normalize(s + side * (r * cos(a)) + up * (r * sin(a)));
}
float3 inSun(float3 s) { return inSun(s, asfloat(facts.Load(380))); }
static bool gMirrored = false; // whether the place is seen in a mirror
#include "colour.hlsli"
#ifndef LIGHT_ONES
#include "rooms.hlsli"
#endif
#include "suns.hlsli"
#include "tint.hlsli"
// The title's generic GI colour: diffuse texture times the tint palette row
// picked by the vertex colour. Filtered at the footprint of a diffuse ray.
bool family0(uint head) { uint f = head & 7u; return f == 0u || f == 3u || f == 4u; }
static float3 gOwn; // its own colour, for what shines through it ("lookIn")
static bool gCut; // whether it is a sheet with holes: leaves, or a fence
// Has the title keep what a thing looks like that the camera does not see (OFF_WANTED): what a mirror shows, by its own rule for that, and what shines,
// for its light comes from behind the camera too.
void wanted(Hit h, bool mirrored, bool sharp)
{
#ifdef LIGHT_ONES
    if (!mirrored) return; // (none of these shines: "heavy")
#endif
    uint2 head = recordWord4(h.record, 0).xy;
    if ((head.y & 272u) || !((mirrored && (sharp || (head.y & 512u))) || glowing(head.x >> 22))) return;
    uint at = OFF_WANTED + ((head.x & 1u ? 0u : THINGS) + ((h.instance >> 10) & (THINGS - 1u))) * 4u;
    if (world.Load(at) != gTick) world.Store(at, gTick);
}
#ifdef HEAVY
// For the log: what stands in the record of a thing that has no list of pictures ("person").
void bare(uint4 head, Hit h, float3 colour)
{
    uint number = head.x >> 22, row = (head.x & 7u) == 1u ? number & 3u : (glowing(number) ? 4u : 5u), at = OFF_BARE + row * 64u, times;
    if (hash32(gSeed ^ (gTick * 0x9e3779b9u) ^ (h.prim * 0xc2b2ae35u)) & 31u) return;
    world.InterlockedAdd(at, 1u, times);
    if (times != 0u) return;
    uint said = ((h.instance >> 10) & 8191u) * 68u, picture = recordWord(h.record, 52), palette = recordWord(h.record, 60), who = rawWord(gLists.zw, said + 52u);
    uint2 worn = noted(OFF_WORN);
    uint mine = (((who >> 13) & 8191u) + ((recordWord(h.record, 92) >> 8) & 255u)) * 48u;
    uint3 its = uint3(round(saturate(colour) * 255.0));
    world.Store3(at + 4u, uint3(head.x, picture, palette));
    world.Store4(at + 16u, uint4(recordWord(h.record, 56), recordWord(h.record, 92), recordWord(h.record, 96), recordWord(h.record, 108)));
    world.Store4(at + 32u, uint4(recordWord(h.record, 112), h.instance, who, worn.x ? rawWord(worn, mine + 4u) : 0xfffffffeu));
    if (row > 3u)
    {
        // (How strongly such a thing glows must be in there somewhere: all that is not known yet, and how its picture lies.)
        world.Store4(at + 16u, uint4(recordWord(h.record, 4), recordWord(h.record, 24), recordWord(h.record, 88), recordWord(h.record, 100)));
        world.Store4(at + 32u, recordWord4(h.record, 68));
        world.Store3(at + 48u, uint3(recordWord(h.record, 104), recordWord(h.record, 56), kindOf(viewOf(picture)) | kindOf(viewOf(palette)) << 8));
        world.Store(at + 60u, its.x | its.y << 8 | its.z << 16);
        return;
    }
    if (ruleOf(number & 511u) == 0u)
    {
        // (Nobody knows how these find their colour: where on its picture that is and what the picture has there, what its corners say, and its own rows.)
        ByteAddressBuffer corner = ResourceDescriptorHeap[NonUniformResourceIndex(gVb)];
        Uv its = coordinates(12u);
        uint4 there = uint4(round(saturate(tap(picture, its, 0.0)) * 255.0));
        world.Store4(at + 16u, uint4(f32tof16(its.at.x) | f32tof16(its.at.y) << 16, worn.x ? rawWord(worn, mine + 52u) : 0xfffffffeu, corner.Load(vertexAt(4u).x), corner.Load(vertexAt(48u).x)));
        world.Store(at + 32u, there.x | there.y << 8 | there.z << 16 | there.w << 24);
        world.Store4(at + 48u, uint4(rawWord(gLists.zw, said + 56u), worn.x ? rawWord(worn, mine) : 0u, kindOf(viewOf(picture)) | kindOf(viewOf(palette)) << 8 | 65536u, 0u));
        return;
    }
    // (Of people's cloths, which the record itself says: the picture of which is where, and which parts go by it.)
    uint2 cloths = noted(OFF_WORN + 8u);
    uint cloth = recordWord(h.record, 56);
    bool wears = cloths.x != 0u && (head.x & 7u) == 1u && cloth % 3840u == 0u;
    world.Store4(at + 48u, uint4(wears ? rawWord(cloths, cloth) : 0u, wears ? rawWord(cloths, cloth + 3600u) : 0u, kindOf(viewOf(picture)) | kindOf(viewOf(palette)) << 8, its.x | its.y << 8 | its.z << 16));
}
#endif
float3 hairColour(float3 p); // path.hlsl
static uint gHead; // its record's first word, for "glow" right after "albedo"
float3 albedo(Hit h, float footprint, out uint what)
{
    what = 0; gVarnish = false; gFinished = false; gOwn = 0.3;
    Thing its_ = thingOf(h.record);
    uint4 head = its_.head;
    gHead = head.x;
    gCut = cutOut(its_) || (head.x & 7u) == 3u;
    bool generic = ((head.x >> 16) & 1u) || family0(head.x);
    uint family = head.x & 7u;
    // (for "glow" too, that comes right after)
    uint stood = kinds.Load(viewOf(its_.verts) << 2), listed = kinds.Load(viewOf(head.w) << 2);
    uint2 vb = bytesBy(viewOf(its_.verts), stood, IS_VERTICES);
    gVb = vb.x; gVs = vb.y;
    gV = cornersBy(head, h.prim, listed);
    gW3 = float3(1.0 - h.bary.x - h.bary.y, h.bary);
    // A thing with a picture whose corners are nowhere, for the log: it has one colour all over. (Simplified trees have neither.)
    uint list = listed >> 8;
    if (list != 1u && list != TEXELS && its_.its.x != 0u) world.Store2(OFF_WRONG + 72u, uint2(head.x, h.prim));
    gArea = h.stretch * madeBy(vb, gV); gFoot = footprint; gShaped = h.shaped && gArea > 0.0;
    if (gKnown)
    {
        float3 own = 0.0;
        float u = float(hash32(gSeed ^ (gTick * 0x9e3779b9u) ^ (h.prim * 0x85ebca6bu)) >> 8) * (1.0 / 16777216.0);
        gAmiss = 0u; gAmissOf = 0u; gReads = 16u;
        bool ruled = false;
        [branch] if (its_.its.w != 0u || !byList(head.x >> 22) || carPart(head.x >> 22)) ruled = titleColour(head, h.record, h.instance, u, own);
#ifdef HEAVY
        [branch] if (its_.its.w == 0u) bare(head, h, ruled ? own : 0.0);
#endif
        if (gAmiss != 0u)
        {
            // One of its pictures is none, and white or grey stood in for it. The title's own rays know a thing by one picture and one row of colours, which
            // stand in its record itself: that is what it looks like, if they are there. (Not vehicles and people: there these are masks.)
            uint at = OFF_AMISS + (head.x >> 22) % AMISS_N * 16u, times;
            world.InterlockedAdd(at, 1u, times);
            world.Store2(at + 4u, uint2(head.x, gAmiss | (gAmiss >> 24 ? 0u : kindOf(min(gAmiss, NOTHING)) << 24)));
            world.InterlockedOr(at + 12u, gAmissOf | (its_.its.w ? 0u : 32u), times);
            uint plain = kindOf(viewOf(its_.its.x));
            if (family0(head.x) && !carPart(head.x >> 22) && (plain == 4u || plain == 5u)) { ruled = false; gFinished = false; gVarnish = false; }
        }
        if (ruled)
        {
            what = 2;
            if (gAsks && !gFinished) unshone(head.x >> 22);
            if (all(isfinite(own))) return gOwn = clamp(own, 0.01, 0.9);
            what = 3;
            return 0.32;
        }
    }
    if (family == 2u) { what = 1; return 0.28; } // vehicles: a paint mask, not a colour
    if (head.x >> 22 == 84u) { what = 1; return hairColour(h.position); }
    if (its_.its.x == 0u)                        // far trees: impostors
    {
        if (family == 3u) { what = 1; return float3(0.09, 0.12, 0.04); }
        return 0.32;
    }
    float2 a, b, c;
    pairsBy(vb, formOf(vb, 12u), gV, a, b, c);
    float2 uv = a + (b - a) * h.bary.x + (c - a) * h.bary.y;
    if ((head.x & 7u) == 3u)
    {
        uv = uv * its_.xform.xy + its_.xform.zw;
    }
    if (!all(isfinite(uv))) return 0.32;
    Texture2D<float4> t = ResourceDescriptorHeap[NonUniformResourceIndex(flatOf(its_.its.x, IS_COLOUR))];
    float2 size; float mips;
    t.GetDimensions(0, size.x, size.y, mips);
    if (size.x < 1.0) return 0.32;
    float2 e = (b - a) * size, f = (c - a) * size;
    float density = gShaped ? sqrt(abs(e.x * f.y - e.y * f.x) / max(gArea, 1e-6)) : 0.0;
    float3 colour = t.SampleLevel(wrapLinear, uv, levelOf(density, footprint, mips)).rgb;
    if (family == 1u) colour = lerp(clamp(lum(colour), 0.08, 0.45), colour, 0.25); // people: tint masks
    what = 1;
    uint palette = its_.its.z & 0x7ffffffu;
    if (generic && palette != 0u && isRow(viewOf(palette), IS_ROW))
    {
        Texture1D<float4> p = ResourceDescriptorHeap[NonUniformResourceIndex(palette)];
        uint w; p.GetDimensions(w);
        uint k = w & 7u, rows = w >> (8u - k);
        ByteAddressBuffer buf = ResourceDescriptorHeap[NonUniformResourceIndex(gVb)];
        uint format = buf.Load(4u + gVs);
        uint3 at = ((format >> 3) & 60u) * gV + ((format >> 7) & 0x1fffffcu) + gVs;
        float picked = max(f16tof32(recordWord(h.record, 112) & 65535u), 0.0);
        if (rows > 0u)
        {
            uint row = min(uint(picked), rows - 1u) * (256u >> k);
            float3 tint = p.Load(int2(row + ((buf.Load(at.x) >> 16) & 255u), 0)).rgb
                        + p.Load(int2(row + ((buf.Load(at.y) >> 16) & 255u), 0)).rgb
                        + p.Load(int2(row + ((buf.Load(at.z) >> 16) & 255u), 0)).rgb;
            colour *= tint / 3.0;
            what = 2;
        }
    }
    if (!all(isfinite(colour))) { what = 3; return 0.32; }
    return clamp(colour, 0.02, 0.9);
}

// What a surface gives off by itself, before the exposure. Right after "albedo" of the same hit.
static bool gRoom = false; // it is a window with a room behind it: large and faint, so no way has to be sent there ("spotSeen")
float3 glow(Hit h, float3 d)
{
#ifdef LIGHT_ONES
    return 0.0; // left to "shadeHeavy"
#else
    uint number = gHead >> 22;
    int row = gKnown ? glowRow(number) : -1;
    gRoom = gKnown && roomy(number);
    [branch] if (gRoom) return lookIn(number, row, h.record, h.instance, h.position, h.normal, d, gOwn);
    if (SIGNS && gKnown && shinyPaint(number)) return all(isfinite(gShines)) ? clamp(gShines, 0.0, 4.0) : 0.0;
    // (No coarser than its triangle is large. Most of what glows is a small part of a sheet of pictures, and a wide way had the mean of that sheet for it.)
    if (gShaped) gFoot = min(gFoot, 0.5 * sqrt(gArea));
    return row < 0 ? 0.0 : titleGlow(uint(row), h.record, h.instance, saturate(-dot(d, h.normal)));
#endif
}

// ------------------------------------------------------------- title lights
// Read from their list, not held by each group of pixels: 14 kB each of them kept
// most of the card waiting for room.
static uint gCount, gFarN; // how many; those whose light bounces
static float3 gLampMove;
uint readyAt(uint i) { return OFF_READY + i * 64u; }
float4 lampA(uint i) { return asfloat(world.Load4(readyAt(i))) + float4(gLampMove, 0.0); } // position now, 1/radius^2
float4 lampB(uint i) { return asfloat(world.Load4(readyAt(i) + 16u)); } // direction, brightness * size^2
uint2 lampC(uint i) { return world.Load2(readyAt(i) + 32u); } // cone, type
float2 lampR(uint i) { return asfloat(world.Load2(readyAt(i) + 40u)); } // size; strength of its gleam, below 0 if the title keeps it
uint lampClip(uint i) { return world.Load(readyAt(i) + 48u); } // where it may shine, OFF_CLIP
uint notFor(bool person) { return person && !ALIKE ? 512u : 1024u; } // of its bits the one that says it is not for them, or for them alone (as light falls on all alike, the latter shine on nobody)
uint lampMore(uint i) { return world.Load(readyAt(i) + 52u); } // its size for highlights, roughening, start of its cone
uint lampHaze(uint i) { return world.Load(readyAt(i) + 56u); } // how it shines in the haze
// How near it things are its own housing, seen on the way "l" to it: LAMP_GAP, or as the title has it for this one if that is more; or all that
// lies before the lit pane it stands behind ("lent"). (Its bits from 16 on: whether and how it throws shadows there, "lampsCopy".)
#define LENT_FAR 2.5
uint lampHeld(uint i) { return world.Load(readyAt(i) + 60u); }
// One of them as a whole: "lampOf" what "ready" has of it, "lampWhole" with what only its light itself takes.
struct Lamp
{
    uint i, type, cone, clip, more, haze, held;
    float3 at, axis;
    float reach, bright, size, gleam; // 1/radius^2; brightness * size^2; its size; strength of its gleam, below 0 if the title keeps it
    float3 rgb, side;
    float r2;
    uint4 e, g, beam, looks;
    uint2 beam1;
};
Lamp lampOf(uint i)
{
    uint4 a = world.Load4(readyAt(i)), b = world.Load4(readyAt(i) + 16u), c = world.Load4(readyAt(i) + 32u), d = world.Load4(readyAt(i) + 48u);
    Lamp o = (Lamp)0;
    o.i = i; o.at = asfloat(a.xyz) + gLampMove; o.reach = asfloat(a.w); o.axis = asfloat(b.xyz); o.bright = asfloat(b.w);
    o.cone = c.x; o.type = c.y; o.size = asfloat(c.z); o.gleam = asfloat(c.w); o.clip = d.x; o.more = d.y; o.haze = d.z; o.held = d.w;
    return o;
}
Lamp lampWhole(uint i)
{
    uint at = OFF_LAMP + i * LAMP_SIZE;
    uint3 rgb = world.Load3(at + 16u), side = world.Load3(at + 80u);
    uint r2 = world.Load(at + 44u);
    uint4 e = world.Load4(at + 48u), g = world.Load4(at + 64u);
#ifndef SORTED // (those load what the beam takes where it is asked for: "beam", "doors")
    uint4 beam = world.Load4(OFF_BEAM + i * 32u), looks = world.Load4(OFF_CLIP + i * 256u + 192u);
    uint2 beam1 = world.Load2(OFF_BEAM + i * 32u + 16u);
#endif
    Lamp o = lampOf(i);
    o.rgb = asfloat(rgb); o.side = asfloat(side); o.r2 = asfloat(r2); o.e = e; o.g = g;
#ifndef SORTED
    o.beam = beam; o.looks = looks; o.beam1 = beam1;
#endif
    return o;
}
float gapOf(Lamp o, float3 l)
{
    float gap = max(LAMP_GAP, float(o.held & 65535u) * 0.001);
    if ((o.haze & 0x800000u) != 0u) gap = max(gap, 1.2);
    return o.held >> 21 ? max(gap, min(float(o.held >> 21) * 0.001 / max(-dot(l, o.axis), 0.2), LENT_FAR)) : gap;
}
float gapOf(uint i, float3 l) { return gapOf(lampOf(i), l); }
// The lamp in place "j" of those near a place, whose words "low" and "high" are ("grid").
uint lampHere(uint4 low, uint4 high, uint j)
{
    uint k = j + 1u;
    uint4 v = select((k & 16u) != 0u, high, low);
    uint2 w = select((k & 8u) != 0u, v.zw, v.xy);
    return (select((k & 4u) != 0u, w.y, w.x) >> ((k & 3u) * 8u)) & 255u;
}
uint lampFar(uint j) { return world.Load(OFF_READY + 16400u + j * 4u); }
void loadLamps()
{
#ifdef FACTS
    gCount = facts.Load(FACT_LAMPS); gFarN = facts.Load(FACT_LAMPS + 4u);
    gLampMove = asfloat(facts.Load3(FACT_LAMPS + 16u));
#else
    uint2 v = world.Load2(OFF_READY + 16384u);
    gCount = v.x; gFarN = v.y;
    gLampMove = asfloat(facts.Load3(80)) - gCam.position;
#endif
}
// A lit poster, a shop's window ("lent"): the title has them shine by a lamp that stands up to a metre behind them, and has it throw no shadow at all. To ours the poster
// and its box were in its way, and who waits beside it stood in the dark. How far before a lamp the farthest such pane is, along its axis: what glows itself and turns its back
// to it, where at least a third of its light goes. 0: none. (Walls, tables and what else does not glow keep its light in: the title lets it through those too.)
#define LENT_REACH 2.0
#define LENT_WAYS 12u
float lentBy(uint i, float3 o, float3 axis, uint type, uint cone)
{
    // (Of a wide one the middle.)
    float low = type == 1u ? max(-f16tof32(cone >> 16) / max(f16tof32(cone & 65535u), 1e-4), 0.8) : 0.8;
    float3 t, k;
    frame(axis, t, k);
    float up = lerp(1.0, min(low, 1.0), (float(i) + 0.5) / float(LENT_WAYS)), side = sqrt(max(1.0 - up * up, 0.0)), phi = 2.39996323 * float(i), found = 0.0;
    RayDesc w = { o, 0.0, axis * up + (t * cos(phi) + k * sin(phi)) * side, LENT_REACH };
    [loop] for (uint met = 0u; met < 8u; met++)
    {
        QUERY(RAY_FLAG_NONE) q;
        if (isNear(o)) q.TraceRayInline(scene1, RAY_FLAG_NONE, LAMP_SEES, w);
        else q.TraceRayInline(scene, RAY_FLAG_NONE, LAMP_SEES, w);
        WALKS(q, 48u, solid(r, q.CandidatePrimitiveIndex(), q.CandidateTriangleBarycentrics()))
        if (q.CommittedStatus() != COMMITTED_TRIANGLE_HIT) break;
        if (!q.CommittedTriangleFrontFace() && glowing(recordWord(BLOCKER(q), 0) >> 22)) found = q.CommittedRayT() * up;
        w.TMin = q.CommittedRayT() + 0.002;
    }
    return found;
}
groupshared uint gsFarSoFar;
// Which of ours a lamp of the last frame is now. The title makes its list anew for each frame: one that comes on somewhere, or goes, moves the others along in it, and what a tile
// knew of one ("seenNeed") was taken for another's then. A police car's blue light had the record of a street lamp that a tile has in full view, or behind a wall: one square was all blue,
// and in others one pixel in thirty asked for it and stood for the rest, a round blue spot each.
groupshared uint4 gsIs[256], gsWas[256]; // place in the world, mark
groupshared uint gsMine[256];            // of a lamp of now, which one it was
// How far apart two of them are, if they may be one: by the mark, or in the very same place whatever its colour is now.
float asLamp(uint4 a, uint4 b)
{
    float away = distance(asfloat(a.xyz), asfloat(b.xyz));
    return a.w == b.w ? (away < SAME_LAMP ? away : 1e9) : away < 0.1 ? 1.0 + away : 1e9;
}
// (From its own place in the list on, to both sides: it is seldom far from there.)
#define LIKEST(which, me, others, many) \
    { float best_ = 1e8; which = 0xffffffffu; \
      [loop] for (uint n_ = 0u; n_ < 512u && best_ > 0.02; n_++) \
      { uint j_ = i + ((n_ & 1u) ? 0u - ((n_ + 1u) >> 1) : n_ >> 1); if (j_ >= many) continue; float f_ = asLamp(me, others[j_]); if (f_ < best_) { best_ = f_; which = j_; } } }
groupshared uint gsQuickLamps;
[RootSignature(RS)]
[numthreads(64, 1, 1)]
void ready(uint lane : SV_GroupIndex)
{
    if (lane == 0u) { gsFarSoFar = 0u; gsQuickLamps = 0u; }
    uint4 one = world.Load4(OFF_LIST_OF), two = world.Load4(OFF_LIST_OF + 16u);
    uint list_ = world.Load(OFF_GRID_OF), tick = facts.Load(0), now_ = min(facts.Load(76), 256u);
    // (Glass and water may ask before the title has its list of this frame: then it is still that of the last.)
    uint to_ = one.x == list_ ? 0u : two.x == list_ ? 1u : one.x > two.x ? 1u : 0u;
    uint4 its_ = to_ ? two : one, before = to_ ? one : two;
    bool same_ = its_.x == list_ && its_.y != tick;
    uint had_ = min(before.z, 256u), m, i;
    float3 cam_ = asfloat(facts.Load3(80));
    [unroll] for (m = 0u; m < 4u; m++)
    {
        i = lane + 64u * m;
        uint4 v = uint4(world.Load3(OFF_LAMP + i * LAMP_SIZE), world.Load(OFF_LAMP + i * LAMP_SIZE + 76u) & ~3u);
        gsIs[i] = uint4(asuint(asfloat(v.xyz) + cam_), v.w); gsWas[i] = world.Load4(listAt(to_ ^ 1u, i));
    }
    AllMemoryBarrierWithGroupSync();
    [unroll] for (m = 0u; m < 4u; m++)
    {
        i = lane + 64u * m;
        gsMine[i] = 0xffffffffu;
        if (i < now_ && !same_) { uint was_; LIKEST(was_, gsIs[i], gsWas, had_) gsMine[i] = was_; world.Store4(listAt(to_, i), gsIs[i]); }
    }
    if (lane == 0u && !same_) world.Store3(OFF_LIST_OF + to_ * 16u, uint3(list_, tick, now_));
    AllMemoryBarrierWithGroupSync();
    // Point 8 step 2 (PHOTOREALISM_PLAN.md §8): lamps tell their cells.
    // Run once per new tick so repeated glass/water/light ready() calls in the same frame keep this frame's events intact.
    uint prevLampTick = world.Load(OFF_QUICK_META + 8u);
    bool doQuickLamps = QUICK && !EARLY && prevLampTick != tick;
    bool hadPrevLamps = prevLampTick != 0u && tick - prevLampTick <= 2u;
    uint prevHalf = same_ ? to_ : (to_ ^ 1u);
    uint oldCount = same_ ? min(world.Load(OFF_QUICK_META + 12u), 256u) : had_;
    [unroll] for (m = 0u; m < 4u; m++)
    {
        // (Each of the other: no two of them are one, or its light would be there twice.)
        i = lane + 64u * m;
        uint is_ = same_ && i < now_ ? i : 0xffffffffu;
        if (i < had_ && !same_) { LIKEST(is_, gsWas[i], gsIs, now_) if (is_ < 256u && gsMine[is_] != i) is_ = 0xffffffffu; }
        world.Store(OFF_SLOT + i * 4u, is_);
        if (doQuickLamps && hadPrevLamps && i < oldCount && is_ == 0xffffffffu)
        {
            // A lamp from the previous frame vanished (e.g. switched off and dropped from the active list).
            uint4 oldPrev = world.Load4(lampPrevAt(prevHalf, i));
            float3 oldRgb = asfloat(oldPrev.xyz);
            if (lum(oldRgb) > 1e-6)
            {
                float reachOld = clamp(rsqrt(max(asfloat(oldPrev.w), 1e-6)), 0.5, 64.0);
                float3 oldPos = same_ ? asfloat(world.Load3(listAt(to_, i))) : asfloat(gsWas[i].xyz);
                uint slot_;
                InterlockedAdd(gsQuickLamps, 1u, slot_);
                if (slot_ < QUICK_LAMPS_MAX) world.Store4(OFF_QUICK_LAMPS + slot_ * 16u, asuint(float4(oldPos, reachOld)));
            }
        }
    }
    if (doQuickLamps)
    {
        [unroll] for (m = 0u; m < 4u; m++)
        {
            i = lane + 64u * m;
            if (i >= now_) continue;
            uint a = OFF_LAMP + i * LAMP_SIZE;
            float3 rgbNow = max(asfloat(world.Load3(a + 16u)), 0.0);
            float invR2 = asfloat(world.Load(a + 12u));
            float reachNow = clamp(rsqrt(max(invR2, 1e-6)), 0.5, 64.0);
            uint was_ = same_ ? (i < oldCount ? i : 0xffffffffu) : gsMine[i];
            bool changed = false;
            if (hadPrevLamps)
            {
                if (was_ == 0xffffffffu)
                {
                    changed = lum(rgbNow) > 1e-6;
                }
                else
                {
                    uint4 oldPrev = world.Load4(lampPrevAt(prevHalf, was_));
                    float3 rgbOld = asfloat(oldPrev.xyz);
                    float lumNow = lum(rgbNow), lumOld = lum(rgbOld), lumMax = max(lumNow, lumOld);
                    float diff = lum(abs(rgbNow - rgbOld));
                    float reachOld = clamp(rsqrt(max(asfloat(oldPrev.w), 1e-6)), 0.5, 64.0);
                    float moved = same_ ? 0.0 : distance(asfloat(gsIs[i].xyz), asfloat(gsWas[was_].xyz));
                    changed = (lumMax > 1e-6 && diff > 0.10 * lumMax) || moved > 0.25 || abs(reachNow - reachOld) > 0.15 * max(reachNow, reachOld);
                }
            }
            if (same_) world.Store4(listAt(to_, i), gsIs[i]);
            if (changed)
            {
                uint slot_;
                InterlockedAdd(gsQuickLamps, 1u, slot_);
                if (slot_ < QUICK_LAMPS_MAX) world.Store4(OFF_QUICK_LAMPS + slot_ * 16u, asuint(float4(asfloat(gsIs[i].xyz), reachNow)));
                world.InterlockedOr(OFF_QUICK_MASK + (i >> 5) * 4u, 1u << (i & 31u));
            }
        }
        AllMemoryBarrierWithGroupSync();
        // Write this frame's RGB + invR2 after all lanes have read prevHalf (safe when same_ == true).
        [unroll] for (m = 0u; m < 4u; m++)
        {
            i = lane + 64u * m;
            if (i < now_)
            {
                uint a = OFF_LAMP + i * LAMP_SIZE;
                world.Store4(lampPrevAt(to_, i), uint4(asuint(max(asfloat(world.Load3(a + 16u)), 0.0)), world.Load(a + 12u)));
            }
        }
        if (lane == 0u)
        {
            world.Store(OFF_QUICK_META + 0u, min(gsQuickLamps, QUICK_LAMPS_MAX));
            world.Store(OFF_QUICK_META + 8u, tick);
            world.Store(OFF_QUICK_META + 12u, now_);
        }
    }
    // (What is made ready for glass and water, and then for the light of the same frame, is one copy of the title's lamps: "lent" does for both.)
    uint known = min(facts.Load(76), 256u), copy = world.Load(OFF_GRID_OF);
    bool had = world.Load(OFF_READY + 16392u) == copy;
    [loop] for (uint k = 0; k < 4; k++)
    {
        i = lane + 64u * k;
        uint a = OFF_LAMP + i * LAMP_SIZE, to = readyAt(i);
        if (i >= known) break;
        uint4 p = world.Load4(a), c = world.Load4(a + 16), d = world.Load4(a + 32), e = world.Load4(a + 64); // half, -, number, flags
        float3 rgb = asfloat(c.xyz);
        uint type = c.w, half_ = e.x, flags = e.w;
        uint4 own = world.Load4(OFF_CLIP + i * 256u);
        float gleam = (flags & 3u) ? -1.0 : max(asfloat(own.y), 0.0);
        world.Store4(to, p);
        world.Store4(to + 16u, uint4(d.xyz, asuint(asfloat(world.Load(a + 92)) * felt(rgb) / max(lum(rgb), 1e-12))));
        world.Store4(to + 32u, uint4(type == 2u ? half_ : world.Load(a + 56), type, asuint(f16tof32(half_)), asuint(gleam)));
        uint held = (world.Load(OFF_CLIP + i * 256u + 208u) & 0x1fffffu) | (had ? lampHeld(i) & 0xffe00000u : 0u);
        world.Store4(to + 48u, uint4(own.x, own.z, own.w, held));
        if (!(own.x >> 16)) continue;
        uint at;
        InterlockedAdd(gsFarSoFar, 1u, at);
        world.Store(OFF_READY + 16400u + at * 4u, i);
    }
    GroupMemoryBarrierWithGroupSync();
    if (lane == 0u) world.Store4(OFF_READY + 16384u, uint4(known, gsFarSoFar, copy, had ? 1u : 0u));
}
#ifndef FACTS
// Distant lamps captured from the title's tiled picture lists ("farLamps", instead.hlsl) are aged
// and deduplicated here, then top-ranked ones appended into free slots behind live RT lamps before "ready".
[RootSignature(RS)]
[numthreads(64, 1, 1)]
void farAge(uint e : SV_DispatchThreadID)
{
    if (e >= FAR_N) return;
    uint ours = min(world.Load(OFF_FAR + 4u), 256u);
    if (e == 0u) world.Store(76, ours);
    uint at = OFF_FAR_HEAD + e * 32u;
    uint4 a = world.Load4(at), b = world.Load4(at + 16u);
    if (a.x == 0u) return;
    uint now = world.Load(0);
    Camera cam = camera(now & 1u);
    uint old = now - a.y;
    float3 p = asfloat(b.xyz) - cam.position;
    bool gone = AGED || JUMPED || (old > 2u && a.z < 8u) || old > 1800u || dot(p, p) > 1e6;
    uint2 full = world.Load2(16);
    if (!gone && !EARLY && old > 2u && full.x * full.y <= PIXELS)
    {
        float3 yz = cross(cam.y, cam.z), zx = cross(cam.z, cam.x), xy = cross(cam.x, cam.y);
        float det = 1.0 / dot(cam.x, yz);
        float c = dot(p, xy * det);
        float2 uv = float2(dot(p, yz * det), -dot(p, zx * det)) / max(c, 0.1) * 0.5 + 0.5;
        if (c > 0.1 && all(uv > 0.0) && all(uv < 1.0))
        {
            int2 q = int2(uv * float2(full));
            float there = any(q < 0) || any(q >= int2(full)) ? 0.0 : asfloat(world.Load(OFF_FG + (uint(q.y) * full.x + uint(q.x)) * 16u));
            gone = c < there * 1.01 + 0.1;
        }
    }
    // The same one twice, where it lies between two of the steps it is known by.
    [loop] for (uint j = 0; j < FAR_N && !gone; j++)
    {
        uint4 f = world.Load4(OFF_FAR_HEAD + j * 32u + 16u);
        if (j == e || f.w != b.w || distance(asfloat(f.xyz), asfloat(b.xyz)) > 0.05) continue;
        uint2 g = world.Load2(OFF_FAR_HEAD + j * 32u);
        gone = g.x != 0u && (now - g.y < old || (now - g.y == old && j < e));
    }
    if (gone) { world.Store(at, 0u); return; }
    // The title's rays know it now: it is there already.
    uint body = OFF_FAR_BODY + e * FAR_SIZE;
    uint3 own = uint3(world.Load(body + 12u), world.Load(body + 28u), world.Load(body + 56u));
    float3 there = asfloat(b.xyz) - asfloat(world.Load3(80));
    bool known = false;
    [loop] for (uint k = 0; k < ours && !known; k++)
    {
        uint l = OFF_LAMP + k * LAMP_SIZE;
        known = distance(asfloat(world.Load3(l)), there) < 0.05 && all(uint3(world.Load(l + 12u), world.Load(l + 28u), world.Load(l + 56u)) == own);
    }
    world.Store(at + 12u, known ? 0u : asuint(asfloat(world.Load(body + 92u)) / (dot(p, p) + 100.0)));
}
[RootSignature(RS)]
[numthreads(64, 1, 1)]
void farAdd(uint e : SV_DispatchThreadID)
{
    if (e >= FAR_N) return;
    uint at = OFF_FAR_HEAD + e * 32u;
    float counts = world.Load(at) ? asfloat(world.Load(at + 12u)) : 0.0;
    if (!(counts > 0.0)) return;
    uint slot = min(world.Load(OFF_FAR + 4u), 256u);
    [loop] for (uint j = 0; j < FAR_N; j++)
    {
        uint4 a = world.Load4(OFF_FAR_HEAD + j * 32u);
        float other = a.x ? asfloat(a.w) : 0.0;
        if (other > counts || (other == counts && j < e)) slot++;
    }
    if (slot >= 255u) return;
    uint body = OFF_FAR_BODY + e * FAR_SIZE, to = OFF_LAMP + slot * LAMP_SIZE, k, prev;
    world.InterlockedMax(76, slot + 1u, prev);
    [unroll] for (k = 0u; k < 6u; k++) world.Store4(to + k * 16u, world.Load4(body + k * 16u));
    world.Store3(to, asuint(asfloat(world.Load3(at + 16u)) - asfloat(world.Load3(80))));
    [unroll] for (k = 0u; k < 2u; k++) world.Store4(OFF_BEAM + slot * 32u + k * 16u, world.Load4(body + LAMP_SIZE + k * 16u));
    [loop] for (k = 0u; k < 16u; k++) world.Store4(OFF_CLIP + slot * 256u + k * 16u, world.Load4(body + 128u + k * 16u));
}
// Behind "settings" and "ready": what is the same for all pixels of the frame, for all programs that come ("facts.hlsli"). "dump" is that buffer here.
void factsOf(uint to, uint from, uint rows) { [unroll] for (uint i = 0u; i < rows; i++) dump.Store4(to + i * 16u, world.Load4(from + i * 16u)); }
void factsFrom(uint to, Camera c)
{
    float3 yz = cross(c.y, c.z), zx = cross(c.z, c.x), xy = cross(c.x, c.y);
    float det = 1.0 / dot(c.x, yz);
    dump.Store4(to, asuint(float4(c.x, c.exposure))); dump.Store4(to + 16u, asuint(float4(c.y, 0.0)));
    dump.Store4(to + 32u, asuint(float4(c.z, 0.0))); dump.Store4(to + 48u, asuint(float4(c.position, 0.0)));
    dump.Store4(to + 64u, asuint(float4(yz * det, 0.0))); dump.Store4(to + 80u, asuint(float4(zx * det, 0.0))); dump.Store4(to + 96u, asuint(float4(xy * det, 0.0)));
}
_Static_assert(FACT_ROWS * 16u <= 17408u, "FACTS of src/render/paths/passes.rs");
[RootSignature(RS)]
[numthreads(64, 1, 1)]
void tellFacts(uint lane : SV_GroupIndex)
{
    [loop] for (uint i = lane * 16u; i < FACT_SAME / 16u; i += 64u * 16u) factsOf(i * 16u, i * 16u, 16u);
    DeviceMemoryBarrierWithGroupSync();
    if (lane != 0u) return;
    header(); loadLamps();
    // (Lists that the title may have thrown away since are none: "noted".)
    static const uint lists[] = { OFF_WORN, OFF_WORN + 8u, OFF_WORN + 16u, OFF_WORN + 32u, OFF_WORN + 40u, OFF_PATH + 484u, OFF_PATH + 568u, OFF_STATES, OFF_SHARED };
    [unroll] for (uint l = 0u; l < 9u; l++) dump.Store2(lists[l], noted(lists[l]));
    factsOf(FACT_THEIRS, OFF_THEIRS, 6u); factsOf(FACT_SHOWN, OFF_SHOWN, 6u); factsOf(FACT_AIR, OFF_AIR, 1u); factsOf(FACT_SUNS, OFF_SUNS, 1u);
    factsOf(FACT_SPOTS, OFF_SPOTS, 1u); factsOf(FACT_MIST, OFF_MIST, 1u); factsOf(FACT_LEAVES, OFF_LEAVES, 1u); factsOf(FACT_PURE, OFF_PURE + 192u, 1u);
    dump.Store4(FACT_HEAD, uint4(asuint(gLevel), asuint(gReach), gKnown ? 1u : 0u, 0u));
    dump.Store4(FACT_HEAD + 16u, gLists); dump.Store4(FACT_HEAD + 32u, gLooks);
    dump.Store4(FACT_HEAD + 48u, uint4(gRecordView, gRecordShift, gListed, 0u));
    factsFrom(FACT_CAM, gCam); factsFrom(FACT_OLD, gOld);
    dump.Store4(FACT_LAMPS, uint4(gCount, gFarN, 0u, 0u)); dump.Store4(FACT_LAMPS + 16u, asuint(float4(gLampMove, 0.0)));
    tellWrong();
}
#endif
// How far before each of the lamps the pane it is lent to is: the ways of one lamp beside each other, five lamps a group. (One after another, in "ready",
// they took four tenths of a millisecond in a street with a few such lamps, and that twice a frame: hundreds of rays, each waiting for the last.)
groupshared uint gsLent[5], gsPane[5];
[RootSignature(RS)]
[numthreads(60, 1, 1)]
void lent(uint3 group : SV_GroupID, uint lane : SV_GroupIndex)
{
    uint which = lane / LENT_WAYS, i = group.x * 5u + which, a = OFF_LAMP + i * LAMP_SIZE;
    if (lane < 5u) { gsLent[lane] = 0u; gsPane[lane] = 0u; }
    GroupMemoryBarrierWithGroupSync();
    uint2 has = world.Load2(OFF_READY + 16392u);
    // (Those alone that the title marks as throwing no shadow.)
    [branch] if (!has.y && i < min(facts.Load(76), 256u) && (lampHeld(i) & 0x20000u) && (world.Load(a + 28u) & 1u))
    {
        header();
        float3 from = asfloat(world.Load3(a)) + asfloat(facts.Load3(80)) - gCam.position;
        float found = lentBy(lane % LENT_WAYS, from, asfloat(world.Load3(a + 32u)), world.Load(a + 28u), world.Load(a + 56u));
        if (found > 0.0) { InterlockedAdd(gsLent[which], 1u); InterlockedMax(gsPane[which], uint((found + 0.02) * 1000.0)); }
    }
    GroupMemoryBarrierWithGroupSync();
    if (lane < 5u && gsLent[lane] * 3u >= LENT_WAYS) world.InterlockedOr(readyAt(group.x * 5u + lane) + 60u, min(gsPane[lane], 2047u) << 21);
    tellWrong();
}
// How large the place is that a way stands for, squared: what is lit from nearer than that is lit evenly there ("direct").
static float gNear = 0.0;
// As if the lamp hung that much higher over it: a wall gets as much light from a lamp as before, only not all of it in a spot that one way in thousands meets and is a
// white dot then. (The lamp was taken to be farther away, no more. The wall kept how little it faces a lamp right before it, and lost nearly all: of a lamp 2 cm before
// a wall, to a way that knows 20 cm, six sevenths. Rooms with their lamps at the wall were too dark by what those walls send on.)
float3 lifted(float3 v, float3 n)
{
    float h = dot(v, n);
    return gNear > 0.0 && h > 0.0 ? v + n * (sqrt(h * h + gNear) - h) : v;
}
// How near a lamp counts as not nearer, squared, for who asks for a lamp's light alone.
static float gClose = 0.01;

float window(float d2, float inv)
{
    float x = d2 * inv, w = saturate(1.0 - x * x);
    return w * w;
}
// How much of the lamp its bounds let through at p.
float clipped(Lamp o, float3 p)
{
    uint c = o.clip, many = min(c & 255u, 11u);
    if ((c & 511u) == 0u) return 1.0;
    float3 v = p - o.at;
    float open = 1.0;
#ifdef SORTED
    // (Two planes at once: these programs hold more than the card has room for anyway, and here they held the most.)
    [loop] for (uint k = 0; k < many; k += 2u)
    {
        uint at = OFF_CLIP + o.i * 256u + 16u + k * 16u;
        float4 a = asfloat(world.Load4(at)), b = asfloat(world.Load4(at + 16u));
        float2 x = saturate(float2(dot(v, a.xyz) + a.w, dot(v, b.xyz) + b.w));
        x = select(k + uint2(0u, 1u) < many, x, 1.0);
        x *= x;
        open *= x.x * x.y;
    }
#else
    // (Four planes at once.)
    [loop] for (uint k = 0; k < many; k += 4u)
    {
        uint at = OFF_CLIP + o.i * 256u + 16u + k * 16u;
        float4 a = asfloat(world.Load4(at)), b = asfloat(world.Load4(at + 16u)), e = asfloat(world.Load4(at + 32u)), f = asfloat(world.Load4(at + 48u));
        float4 x = saturate(float4(dot(v, a.xyz), dot(v, b.xyz), dot(v, e.xyz), dot(v, f.xyz)) + float4(a.w, b.w, e.w, f.w));
        x = select(k + uint4(0u, 1u, 2u, 3u) < many, x, 1.0);
        x *= x;
        open *= x.x * x.y * (x.z * x.w);
    }
#endif
    return (c & 256u) ? 1.0 - open : open;
}
// A flat lamp's four doors: from its edges the light opens by their angle.
float doors(float3 side, uint half_, uint w28, uint w40, float3 v, float3 axis)
{
    float3 up = cross(axis, side);
    float x = -dot(v, side), y = -dot(v, up), sx = x >= 0.0 ? 1.0 : -1.0, sy = y >= 0.0 ? 1.0 : -1.0;
    float3 e = -v - up * y - side * (sx * f16tof32(half_)), k = -v - side * x - up * (sy * f16tof32(half_ >> 16));
    float p = saturate(-sx * dot(side, e) * rsqrt(max(dot(e, e), 1e-12)) * f16tof32(w28) + f16tof32(w28 >> 16));
    float q = saturate(-sy * dot(up, k) * rsqrt(max(dot(k, k), 1e-12)) * f16tof32(w40) + f16tof32(w40 >> 16));
    return p * p * (3.0 - 2.0 * p) * q * q * (3.0 - 2.0 * q);
}
float doors(uint i, float3 v, float3 axis)
{
    uint a = OFF_LAMP + i * LAMP_SIZE;
    return doors(asfloat(world.Load3(a + 80u)), world.Load(a + 64u), world.Load(a + 56u), world.Load(OFF_BEAM + i * 32u + 16u), v, axis);
}
// (Of "lampWhole".)
#ifdef SORTED
float doors(Lamp o, float3 v) { return doors(o.side, o.g.x, o.e.z, world.Load(OFF_BEAM + o.i * 32u + 16u), v, o.axis); }
#else
float doors(Lamp o, float3 v) { return doors(o.side, o.g.x, o.e.z, o.beam1.x, v, o.axis); }
#endif
float share(Lamp o) { return f16tof32(o.clip >> 16); }
float share(uint i) { return f16tof32(lampClip(i) >> 16); }
// Cheap bound used only to choose; the chosen light is evaluated in full.
// "leans": how much the surface faces a tube, which is not in the value; 1 for the others.
float guessed(Lamp o, float3 p, float3 n, out float leans)
{
    leans = 1.0;
    float3 v = o.at - p;
    if (o.type == 2u) { float len = 0.5 * f16tof32(o.cone >> 16); v += o.axis * clamp(-dot(v, o.axis), -len, len); }
    float d2 = dot(v, v), w = window(d2, o.reach);
    if (w <= 0.0) return 0.0;
    v = lifted(v, n); d2 = dot(v, v);
    float3 l = v * rsqrt(max(d2, 1e-8));
    float side = saturate(dot(n, l));
    if (o.type == 2u) { leans = saturate(dot(n, l) + 0.3); side = 1.0; }
    float value = o.bright * w * side / (d2 + gClose);
    if (o.type == 1u)
    {
        float c = saturate(-dot(l, o.axis) * f16tof32(o.cone & 65535u) + f16tof32(o.cone >> 16));
        value *= c * c;
    }
    else if (o.type == 3u) { value *= saturate(-dot(l, o.axis)); if (value > 0.0) value *= doors(o.i, v, o.axis); }
    return value > 0.0 ? value * clipped(o, p) : 0.0;
}
float guess(Lamp o, float3 p, float3 n) { float leans, value = guessed(o, p, n, leans); return value * leans; }
float guess(uint i, float3 p, float3 n) { return guess(lampOf(i), p, n); }
// The same for three surfaces at one place that face different ways, each for itself. (Of a tube the two that mirror have it whole: "shine" says how they face it.)
float3 guesses(Lamp o, float3 p, float3 n, float3 m, float3 c)
{
    float3 v = o.at - p;
    if (o.type == 2u) { float len = 0.5 * f16tof32(o.cone >> 16); v += o.axis * clamp(-dot(v, o.axis), -len, len); }
    float d2 = dot(v, v), w = window(d2, o.reach);
    if (w <= 0.0) return 0.0;
    float3 l = v * rsqrt(max(d2, 1e-8)), side = o.type == 2u ? float3(saturate(dot(n, l) + 0.3), 1.0, 1.0) : saturate(float3(dot(n, l), dot(m, l), dot(c, l)));
    if (!any(side > 0.0)) return 0.0;
    float value = o.bright * w / (d2 + gClose);
    if (o.type == 1u)
    {
        float k = saturate(-dot(l, o.axis) * f16tof32(o.cone & 65535u) + f16tof32(o.cone >> 16));
        value *= k * k;
    }
    else if (o.type == 3u) { value *= saturate(-dot(l, o.axis)); if (value > 0.0) value *= doors(o.i, v, o.axis); }
    return value > 0.0 ? side * (value * clipped(o, p)) : 0.0;
}
// The beam as its maker measured it: a picture all around the lamp, or across
// a spot's cone, and a colour that turns with the distance.
float3 beam(Lamp o, float3 v, float3 l, float d2)
{
    uint type = o.type;
#ifdef SORTED
    uint4 b = world.Load4(OFF_BEAM + o.i * 32u);
#else
    uint4 b = o.beam;
#endif
    if (b.x == 0u || type == 3u) return 1.0;
    float3 axis = o.axis, side = o.side, across = cross(axis, side), t;
    uint slot = min(b.x, NOTHING);
    if (!(type == 1u ? isFlat(slot, IS_LAMP) : isRound(slot, IS_LAMP))) return 1.0;
    if (type == 1u)
    {
#ifdef SORTED
        uint2 w = world.Load2(OFF_BEAM + o.i * 32u + 16u);
#else
        uint2 w = o.beam1;
#endif
        float along = dot(axis, v), scale = 0.5 * f16tof32(w.x & 65535u) / max(f16tof32(w.x >> 16), 1e-6);
        if (!(along < -1e-5)) return 0.0;
        float2 uv = scale * float2(f16tof32(w.y & 65535u) * dot(across, v), -f16tof32(w.y >> 16) * dot(side, v)) / along + 0.5;
        Texture2D<float4> flat_ = ResourceDescriptorHeap[NonUniformResourceIndex(slot)];
        t = flat_.SampleLevel(wrapLinear, saturate(uv), 0.0).rgb;
    }
    else
    {
        TextureCube<float4> round_ = ResourceDescriptorHeap[NonUniformResourceIndex(slot)];
        t = round_.SampleLevel(wrapLinear, float3(dot(across, l), -dot(side, l), dot(axis, l)), 0.0).rgb;
    }
    if (!all(isfinite(t))) return 1.0;
    if (b.w & 0xffffffu) t = saturate(float3(b.w & 255u, (b.w >> 8) & 255u, (b.w >> 16) & 255u) / 255.0 + 1.0 - t.y) * t.x;
    return lerp(t, 1.0, saturate(f16tof32(b.y & 65535u) * d2 + asfloat(b.z)));
}
// "least": from there on it is worked out for surfaces that face it less, or not
// at all, as if they did that much; "cosine" is how much they do.
float3 lampLight(Lamp o, float3 p, float3 n, float least, out float3 l, out float distance, out float cosine)
{
    float3 centre = o.at, axis = o.axis, rgb = o.rgb;
    float r2 = o.r2;
    uint4 e = o.e, g = o.g;
    uint type = o.type;
    float3 v = centre - p;
    if (type == 2u)
    {
        float len = f16tof32(g.x >> 16);
        float s = clamp(dot(p - centre, axis), -0.5 * len, 0.5 * len);
        v += axis * s;
    }
    float d2 = dot(v, v);
    distance = sqrt(d2);
    l = v / max(distance, 1e-4);
    float fade = saturate(d2 * asfloat(e.y) + asfloat(e.x)) * window(d2, o.reach);
    // (The way to it stays what it is: a ray may ask along that.)
    float3 to = l;
    [branch] if (gNear > 0.0) { v = lifted(v, n); d2 = dot(v, v); to = v * rsqrt(max(d2, 1e-8)); }
    cosine = saturate(dot(n, to));
    float faces = max(cosine, least), near = gClose, value = fade * faces * r2 / (d2 + near);
    if (type == 1u)
    {
        float3 to_ = v + axis * (float(o.more >> 24) / 255.0);
        value = fade * faces * r2 / (dot(to_, to_) + r2 + near);
        float c = saturate(-dot(to, axis) * f16tof32(e.z & 65535u) + f16tof32(e.z >> 16));
        float c2 = c * c;
        value *= c * (c2 * c2 * (3.0 - 2.0 * c2) + c - c2);
        float along = -dot(v, axis);
        float t = saturate(max(0.0, along - f16tof32(e.w >> 16)) * f16tof32(e.w & 65535u));
        float width = lerp(f16tof32(g.y >> 16), f16tof32(g.y & 65535u), t * t * (3.0 - 2.0 * t));
        float x = saturate(width * length(v + axis * along));
        value *= 1.0 - x * x * (3.0 - 2.0 * x);
    }
    else if (type == 3u)
    {
        // Solid angle of the rectangle, kept below a hemisphere.
        float facing = saturate(-dot(to, axis));
        value = fade * faces * min(r2 * facing / (d2 + 0.25 * r2 + near), 6.2831853) * INV_PI;
        value *= doors(o, v);
    }
    if (!(value > 0.0)) return 0.0;
    value *= clipped(o, p);
    // In pools: only from below, and through the water.
    if (o.clip & 2048u) { float b = max(-l.z, 0.0); rgb *= b * b * b * exp(-float3(0.35, 0.07, 0.04) * distance); }
    return rgb * value * max(beam(o, v, to, d2), 0.0);
}
float3 lampLight(uint i, float3 p, float3 n, float least, out float3 l, out float distance, out float cosine) { return lampLight(lampWhole(i), p, n, least, l, distance, cosine); }
// The place on the lamp nearest to a point.
float3 lampNear(Lamp o, float3 p)
{
    float len = o.type == 2u ? 0.5 * f16tof32(o.cone >> 16) : 0.0;
    return o.at + o.axis * clamp(dot(p - o.at, o.axis), -len, len);
}
float3 lampNear(uint i, float3 p) { return lampNear(lampOf(i), p); }
float3 lampLight(Lamp o, float3 p, float3 n, out float3 l, out float distance) { float cosine; return lampLight(o, p, n, 0.0, l, distance, cosine); }
float3 lampLight(uint i, float3 p, float3 n, out float3 l, out float distance) { float cosine; return lampLight(lampWhole(i), p, n, 0.0, l, distance, cosine); }
// How much of the sun the clouds let through at p, as the title's own passes
// have it; p from the camera the lamps were copied with.
float cloudAt(float3 p)
{
    uint3 k = facts.Load3(368);
    float4 x = asfloat(facts.Load4(320)), y = asfloat(facts.Load4(336)), w = asfloat(facts.Load4(352)), q = float4(p, 1.0);
    if (k.z == 0u) return 1.0;
    float2 uv = float2(dot(x, q), dot(y, q));
    float cz = dot(w, q), edge = 1.0;
    float3 s = 0;
    float2 side = abs(uv * 2.0 - 1.0);
    if (all(side <= 1.0))
    {
        float2 at = uv * float(CLOUD_N) - 0.5, f = frac(at);
        int2 base = int2(floor(at));
        [unroll] for (uint i = 0; i < 4; i++)
        {
            uint2 c = uint2(clamp(base + int2(i & 1u, i >> 1), 0, int(CLOUD_N) - 1));
            uint2 v = world.Load2(OFF_CLOUD + (c.y * CLOUD_N + c.x) * 8u);
            s += float3(f16tof32(v.x), f16tof32(v.x >> 16), f16tof32(v.y)) * (((i & 1u) ? f.x : 1.0 - f.x) * ((i >> 1) ? f.y : 1.0 - f.y));
        }
        edge = saturate(10.0 * (max(side.x, side.y) - 0.9));
    }
    float depth = min(s.z, max(0.0, s.y * cz - s.x));
    float through = lerp(saturate(exp2(-1.442695 * depth) + asfloat(k.y)), asfloat(k.x), edge);
    return isfinite(through) ? saturate(through) : 1.0;
}
static uint gLit;
// Whether the lamp can shine anywhere in the block around c.
bool reaches(uint i, float3 c)
{
    const float r = 0.8661 * GRID_M;
    float3 v = c - lampA(i).xyz, axis = lampB(i).xyz;
    uint type = lampC(i).y;
    if (type == 2u) { float len = 0.5 * f16tof32(lampC(i).x >> 16); v -= axis * clamp(dot(v, axis), -len, len); }
    float d2 = dot(v, v), d = max(sqrt(d2) - r, 0.0), along = dot(v, axis);
    if (d * d * lampA(i).w >= 1.0) return false;
    if (type == 1u)
    {
        float a = f16tof32(lampC(i).x & 65535u), cut = a > 0.0 ? -f16tof32(lampC(i).x >> 16) / a : 0.0;
        if (cut > 0.0 && cut < 1.0 && sqrt(max(d2 - along * along, 0.0)) * cut - along * sqrt(1.0 - cut * cut) > r) return false;
    }
    else if (type == 3u && along < -r) return false;
    return true;
}
// Of more lamps than a block has room for, the GRID_SURE that can give the most
// there are always held; the others take turns in what is left. All by turns, a
// whole mirror went dark each time the lamp that lights what it shows was out.
#define GRID_HELD 31u
#define GRID_SURE 24u
float promise(uint i, float3 c)
{
    float3 v = c - lampA(i).xyz, axis = lampB(i).xyz;
    if (lampC(i).y == 2u) { float len = 0.5 * f16tof32(lampC(i).x >> 16); v -= axis * clamp(dot(v, axis), -len, len); }
    float d = max(length(v) - 0.8661 * GRID_M, 0.0);
    return lampB(i).w * share(i) * window(d * d, lampA(i).w) / (d * d + 0.25);
}
void hold(inout uint held[8], uint at, uint i)
{
    uint k = at + 1u, bit = (k & 3u) * 8u;
    held[k >> 2] = (held[k >> 2] & ~(255u << bit)) | (i << bit);
}
// Point 8 (PHOTOREALISM_PLAN.md §8; Schied et al. 2018): per-tile change factor and O(1) lamp/door dirty grid queries.
float tileChangeOf(uint2 tile)
{
    if (!QUICK || gFull.x == 0u || gFull.y == 0u) return 0.0;
    uint2 lim = (gFull + 7u) >> 3;
    if (any(tile >= lim)) return 0.0;
    float c = f16tof32(world.Load(tileChangeAt(tile, gFull.x, gTick & 1u)) & 65535u);
    return isfinite(c) ? saturate(c) : 0.0;
}
bool gridLampDirty(float3 pRel)
{
    if (!QUICK) return false;
    uint idx = gridIndexOf(pRel);
    if (idx == 0xffffffffu) return false;
    uint stamped = world.Load(OFF_GRID_LAMP + idx * 4u);
    return stamped != 0u && gTick - stamped <= 2u;
}
bool gridDoorDirty(float3 pRel)
{
    if (!QUICK) return false;
    uint idx = gridIndexOf(pRel);
    if (idx == 0xffffffffu) return false;
    uint word = world.Load(OFF_GRID_DOOR + (gTick & 1u) * GRID_BITS_BYTES + (idx >> 5) * 4u);
    return (word & (1u << (idx & 31u))) != 0u;
}
// Step 2: checks O(1) lamp-dirty grid voxel; when this frame has changed-lamp spheres, verifies exact lamp reach.
bool cellLampChanged(float3 pWorld)
{
    if (!QUICK) return false;
    if (!gridLampDirty(pWorld - gCam.position)) return false;
    uint n = min(world.Load(OFF_QUICK_META + 0u), QUICK_LAMPS_MAX);
    uint t = world.Load(OFF_QUICK_META + 8u);
    if (n == 0u || t != gTick) return true;
    [loop] for (uint e = 0u; e < n; e++)
    {
        float4 ev = asfloat(world.Load4(OFF_QUICK_LAMPS + e * 16u));
        float3 d = pWorld - ev.xyz;
        if (dot(d, d) <= ev.w * ev.w) return true;
    }
    return false;
}
// Step 5: checks O(1) door-dirty grid bitmask, then exact 2 m radius around where a moving occluder was and is.
bool cellNearMoved(float3 pWorld)
{
    if (!QUICK) return false;
    if (!gridDoorDirty(pWorld - gCam.position)) return false;
    uint n = min(world.Load(OFF_QUICK_META + 4u), QUICK_MOVED_MAX);
    [loop] for (uint e = 0u; e < n; e++)
    {
        float4 a = asfloat(world.Load4(OFF_QUICK_MOVED + e * 32u));
        float4 b = asfloat(world.Load4(OFF_QUICK_MOVED + e * 32u + 16u));
        float r2 = a.w * a.w;
        float3 d0 = pWorld - a.xyz, d1 = pWorld - b.xyz;
        if (dot(d0, d0) <= r2 || dot(d1, d1) <= r2) return true;
    }
    return false;
}
// For which copy of the title's lamps, seen from where, "grid" is to be made: once for what
// glass and water mirror, it does for the light of the same frame.
uint4 gridFor() { return uint4(world.Load(OFF_GRID_OF), asuint(gCam.position)); }
// Behind it, by one that nothing runs beside.
void gridMade() { world.Store4(OFF_GRID_OF + 16u, gridFor()); }
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void grid(uint3 id : SV_DispatchThreadID, uint lane : SV_GroupIndex)
{
    header();
    if (id.x >= uint(GRID_N.x) || id.y >= uint(GRID_N.y * GRID_N.z)) return;
    uint3 c = uint3(id.x, id.y % uint(GRID_N.y), id.y / uint(GRID_N.y));
    float3 middle = (float3(int3(c) - GRID_N / 2) + 0.5) * GRID_M;
    uint index = id.y * uint(GRID_N.x) + id.x;
    if (QUICK && !EARLY)
    {
        // Clear next frame's moving-occluder bitmask while tileChange marks this frame's half.
        if (index < (GRID_BITS_BYTES >> 2))
            world.Store(OFF_GRID_DOOR + ((gTick & 1u) ^ 1u) * GRID_BITS_BYTES + index * 4u, 0u);
        uint lampN = min(world.Load(OFF_QUICK_META + 0u), QUICK_LAMPS_MAX);
        if (lampN > 0u && world.Load(OFF_QUICK_META + 8u) == gTick)
        {
            float3 voxelWorld = middle + gCam.position;
            [loop] for (uint e = 0u; e < lampN; e++)
            {
                float4 ev = asfloat(world.Load4(OFF_QUICK_LAMPS + e * 16u));
                float r = ev.w + 0.8661 * GRID_M;
                float3 d = voxelWorld - ev.xyz;
                if (dot(d, d) <= r * r) { world.Store(OFF_GRID_LAMP + index * 4u, gTick); break; }
            }
        }
    }
    if (all(world.Load4(OFF_GRID_OF + 16u) == gridFor())) return;
    loadLamps();
    uint seed = hash32(index ^ hash32(gTick)), n = 0u;
    uint held[8] = { 0u, 0u, 0u, 0u, 0u, 0u, 0u, 0u };
    [loop] for (uint i = 0; i < gCount; i++)
    {
        if (!(lampClip(i) >> 16) || !reaches(i, middle)) continue;
        if (n < GRID_HELD) hold(held, n, i);
        n++;
    }
    if (n > GRID_HELD)
    {
        float most[GRID_SURE];
        uint who[GRID_SURE], have = 0u, least_ = 0u, rest = 0u, j;
        [unroll] for (j = 0u; j < GRID_SURE; j++) { most[j] = 0.0; who[j] = 0u; }
        [loop] for (uint i = 0; i < gCount; i++)
        {
            if (!(lampClip(i) >> 16) || !reaches(i, middle)) continue;
            float gives = promise(i, middle);
            uint other = i;
            bool full = have == GRID_SURE;
            if (!full || gives > most[least_])
            {
                uint to = full ? least_ : have;
                other = who[to];
                who[to] = i; most[to] = gives;
                if (!full) have++;
                least_ = 0u;
                [loop] for (j = 1u; j < GRID_SURE; j++) if (most[j] < most[least_]) least_ = j;
            }
            if (!full) continue;
            uint at = rest;
            if (rest >= GRID_HELD - GRID_SURE) { seed = hash32(seed); at = seed % (rest + 1u); }
            rest++;
            if (at < GRID_HELD - GRID_SURE) hold(held, GRID_SURE + at, other);
        }
        [loop] for (j = 0u; j < GRID_SURE; j++) hold(held, j, who[j]);
    }
    held[0] |= min(n, 255u);
    world.Store4(OFF_GRID + index * 32u, uint4(held[0], held[1], held[2], held[3]));
    world.Store4(OFF_GRID + index * 32u + 16u, uint4(held[4], held[5], held[6], held[7]));
}
// What the light asked for counts for in the picture, for lamps too weak to be
// seen: a ray is sent to them now and then, for all the times it was not. 0:
// always. WORTH_LEAST of the picture's usual light is far below one step of it.
static float gWorth = 0.0;
#define WORTH_LEAST 0.004
// Metal and gloss send the sun and the lamps on as highlights as well. For who asks (gShine: how rough, squared, above 0),
// "direct" makes them of its own rays, beside the light that is spread: as GGX has it, with Smith's shadowing of both ways and
// Schlick's Fresnel. "wide": the light's own size, taken for more roughness (Karis 2013). No light may count more than
// GLINT_MOST times what comes: a path that finds the sun in chrome would be a white dot.
#define GLINT_MOST 3.0
static float gShine = 0.0;
static float3 gShineTo, gShineF0, gGlints;
static bool gSunApart = false; // the sun in it is asked for by itself (suns.hlsli)
// What a mirror is at a slant: white. (Whatever mirrors less than 2 % is dark for being hidden, and stays so.)
float3 slanted(float3 f0, float vh) { return f0 + (max(saturate(50.0 * max(f0.x, max(f0.y, f0.z))), f0) - f0) * pow(1.0 - vh, 5.0); }
float3 glint(float3 n, float3 l, float wide)
{
    float3 h = normalize(l + gShineTo);
    float a = min(max(gShine, 0.06) + wide, 1.0), a2 = a * a, nh = saturate(dot(n, h)), nl = saturate(dot(n, l)), nv = max(dot(n, gShineTo), 1e-3), e = nh * nh * (a2 - 1.0) + 1.0;
    float both = nl * sqrt(a2 + (1.0 - a2) * nv * nv) + nv * sqrt(a2 + (1.0 - a2) * nl * nl);
    float3 v = slanted(gShineF0, saturate(dot(l, h))) * min(a2 * INV_PI / max(e * e, 1e-12) * 0.5 / max(both, 1e-4), GLINT_MOST);
    return all(isfinite(v)) ? v : 0.0;
}
// (The title makes the highlight of each lamp as strong as if it shone with a strength of 1, and leaves the rest to what its rays find of the lamp, its glass and what
// holds it. So what a dull mirror's way finds of a lamp counts as for any other thing. Left out as the same light once more, a wet road under street lamps had a quarter
// of its sheen.)
#define LENS_NEAR 0.35
// The glass of a lamp and its shade let its light through, and hide none of it from the room: a ray to a lamp ends before what holds it ("gapOf"). So the room has that
// light from the lamp, and what comes through its glass, a finger away from it, is the same once more: the ground below the lamps of an arcade had 1.15 of its light.
// ("dist": how far the lamp is from the back of the glass, "l": which way.)
bool ownGlass(Lamp o, float dist, float3 l) { return dist <= gapOf(o, l); }
static bool gOtherSide = false; // of something thin: it has cells of its own (cache.hlsli), for a wall as thin as a cell has the light of the next room there; "cellsAim" looks for where that is
// MOST: no more lamps than so many are asked for ("turns"). "near": how large the place is that this is to stand for, squared ("lifted"); no less than 10 cm, for
// ways that may end anywhere. (What the eye sees itself, or in a smooth mirror, takes 1 cm: with 10 the wall beside a strip of light had a quarter of the title's
// light, and the strip looked out.)
template<uint MOST> float3 direct(float3 p, float3 n, uint turns, float near)
{
    float close = gClose;
    gClose = 1e-4; gNear = near + (gMirrored ? 1e-4 : 0.01);
    // Of many lamps some, each time others.
    uint count = min(gFarN, 256u), cell = gridAt(p);
    uint4 low = world.Load4(cell), high = world.Load4(cell + 16u), sun = facts.Load4(48); // (outside of the blocks that is no lamp's, and not asked)
    float many = 1.0;
    if (cell)
    {
        uint n = low.x & 255u;
        count = min(n, GRID_HELD);
        if (n > GRID_HELD) many = float(n - GRID_SURE) / float(GRID_HELD - GRID_SURE);
    }
    float3 e = 0;
    float3 o = p + n * 0.012;
    float3 s = asfloat(sun.xyz);
    float c = dot(n, s);
    if (sun.w && c > 0.0)
    {
        float through = cloudAt(p + gCam.position - asfloat(facts.Load3(80)));
        if (sunny(o, inSun(s, through)))
        {
            float3 v = asfloat(facts.Load3(64)) * (c * through) * panes();
            e += v;
            if (gShine > 0.0 && !gSunApart) gGlints += v * glint(n, s, 0.0);
            gLit |= 1u;
        }
    }
    // All that are asked for are picked in one walk over the lamps.
    float total = 0.0, u[MOST], chosen[MOST], stands[MOST];
    uint pick[MOST], t;
    [unroll] for (t = 0u; t < MOST; t++) { pick[t] = 0xffffffffu; chosen[t] = 0.0; stands[t] = 1.0; u[t] = t < turns ? min((float(t) + rnd()) / float(turns), 0.99999994) : 1.0; }
    // (Two at a time: the wait for what they are is one then.)
    for (uint j = 0u; j < count; j += 2u)
    {
        uint2 those = uint2(lampHere(low, high, j), lampHere(low, high, j + 1u));
        [branch] if (!cell) those = uint2(lampFar(j), lampFar(j + 1u));
        Lamp two[2] = { lampOf(min(those.x, 255u)), lampOf(min(those.y, 255u)) };
        [unroll] for (uint half_ = 0u; half_ < 2u; half_++)
        {
            if (j + half_ >= count) continue;
            float for_ = j + half_ >= GRID_SURE ? many : 1.0, w = guess(two[half_], p, n) * share(two[half_]) * for_; // how many it stands for
            if (w <= 0.0) continue;
            total += w;
            float q = w / total;
            [unroll] for (t = 0u; t < MOST; t++)
            {
                if (u[t] < q) { pick[t] = two[half_].i; chosen[t] = w; stands[t] = for_; u[t] = u[t] / q; }
                else u[t] = (u[t] - q) / max(1.0 - q, 1e-6);
                u[t] = min(u[t], 0.99999994);
            }
        }
    }
    [loop] for (t = 0u; t < min(turns, MOST); t++)
    {
        if (pick[t] == 0xffffffffu) continue;
        float3 l; float dist;
        Lamp lamp = lampWhole(pick[t]);
        float3 v = lampLight(lamp, p, n, l, dist) * (share(lamp) * total * stands[t] / (chosen[t] * float(turns)));
        gLit |= 4u;
        if (!any(v > 0.0) || !all(isfinite(v))) continue;
        if (gOtherSide && ownGlass(lamp, dist, l)) continue;
        float often = gWorth > 0.0 ? min(lum(v) * gWorth / WORTH_LEAST, 1.0) : 1.0;
        if (often < 1.0 && rnd() >= often) continue;
        if (clearToLamp(o, l, max(dist - gapOf(lamp, l), 0.01)))
        {
            v *= panes();
            e += v / often; gLit |= 2u;
            if (gShine > 0.0) gGlints += v / often * glint(n, l, lamp.size / (3.0 * max(dist, 0.05)));
        }
    }
    gNear = 0.0; gClose = close;
    return e;
}
#ifdef LENSES
// The glass of a lamp, as a mirror shows it: the lamp is right behind it, and its light comes through. (Where the light goes from there is not counted by
// this: the lamps are asked for by themselves.) Ceiling lamps were dark in windows, for their glass has no glow of its own.
#define LENS_THROUGH 2.0 // what the title's shading makes of light through something thin at most is 2.9 ("throughOf")
float3 lens(Hit h, float3 a)
{
    uint cell = gridAt(h.position);
    if (!cell) return 0.0;
    uint4 low = world.Load4(cell), high = world.Load4(cell + 16u);
    uint count = min(low.x & 255u, GRID_SURE);
    float3 light = 0.0;
    float close = gClose;
    [loop] for (uint j = 0u; j < count; j++)
    {
        uint i = lampHere(low, high, j);
        Lamp lamp = lampOf(i);
        float3 to = lampNear(lamp, h.position) - h.position, l;
        float d2 = dot(to, to), away;
        if (!(d2 < LENS_NEAR * LENS_NEAR) || !(dot(to, h.normal) < -0.3 * sqrt(d2))) continue;
        gClose = max(0.04, 0.25 * lamp.size * lamp.size);
        float3 v = lampLight(i, h.position, -h.normal, l, away);
        gClose = close;
        // A floor with a lamp under it has a ceiling between.
        if (!any(v > 0.0) || !all(isfinite(v)) || (away > 0.12 && !clear(h.position - h.normal * 0.03, l, away - 0.1))) continue;
        light += v;
    }
    light *= a * (LENS_THROUGH * INV_PI);
    float top = CLAMP_MAX * gLevel / max(gCam.exposure, 1e-20), level = lum(light);
    if (!isfinite(level) || !all(light >= 0.0)) return 0.0;
    return level > top ? light * (top / level) : light;
}
#endif
float3 skyLight(float3 d)
{
    float2 at = octEncode(normalize(float3(d.xy, max(d.z, 0.012)))) * float(SKY_N) + rnd2() - 1.0;
    uint2 q = (uint2)clamp(int2(floor(at + 0.5)), 0, int(SKY_N) - 1);
    float3 v = unpackHalf4(world.Load2(OFF_SKY + (q.y * SKY_N + q.x) * 8u)).rgb;
    return d.z >= 0.0 ? v : v * 0.35;
}
// How much of its sky the title takes at a place near the camera.
float skyNear(float3 o)
{
    uint2 said = facts.Load2(OFF_THEIRS);
    float2 near_ = asfloat(facts.Load2(OFF_THEIRS + 64u));
    if (!AIRED || said.y != 1u || gTick - said.x > 8u || !(near_.y > 0.0)) return 1.0;
    return lerp(near_.x, 1.0, saturate(length(o) / near_.y));
}
// What haze the title lays on a way of light of "away" metres from o (from the camera), or to the sky ("up"), by its own rule ("theirHaze", theirs.hlsl): what is
// left of the light from its end, and what the haze sends on of its own. In fog most of the sun's light comes from there, from a wide glow around it, and in rain walls get
// little from low down, where the sky's picture, which has no haze in it, is several times as light as what is seen. "open": how much the place is outdoors: its haze is
// that of the open air, and for a way within a room there is none.
void airOn(float3 o, float3 d, float away, bool up, float open, out float3 left, out float3 own)
{
    left = 1.0; own = 0.0;
    if (!AIRED || !airThere(gTick)) return;
    float4 counts_ = asfloat(facts.Load4(OFF_THEIRS + 48u));
    float much = saturate((up ? asfloat(facts.Load(OFF_THEIRS + 40u)) : away) * counts_.x + counts_.y) * saturate(length(o) * counts_.z + counts_.w);
    if (!up) much *= max(open, smoothstep(40.0, 120.0, away));
    if (!(much > 0.0)) return;
    airWay(o + gCam.position, d, away, up, left, own);
    left = lerp(1.0, left, much); own *= much;
}
// The light at a place that looks along such a way. "away": 5000 is nothing at all, more the sky.
float3 aired(float3 o, float3 d, float away, float3 light, float open)
{
    if (away == 5000.0) return light;
    float3 left, own;
    airOn(o, d, away, away > 5000.0, open, left, own);
    if (away > 5000.0) light *= skyNear(o);
    return light * left + own;
}
// What the title leaves of the light from around at a pixel's place ("noteCover", gather.hlsl): its last gather takes it off all of that, but not off what is mirrored
// nor off its lamps. ("at": in the world. The numbers are of the frame the tick had just before this one.)
float3 cover(uint2 id, float3 at, float z)
{
    uint4 its = facts.Load4(OFF_COVER);
    uint high = viewOf(its.y), mask = viewOf(its.z), marks = viewOf(its.w);
    if (!COVER || gTick - its.x > 2u || !(flatBy(high, kindOf(high), IS_ROW) && flatBy(mask, kindOf(mask), IS_ROW) && flatBy(marks, kindOf(marks), IS_ROW))) return 1.0;
    Texture2D<float4> heights = ResourceDescriptorHeap[high], covered = ResourceDescriptorHeap[mask];
    Texture2D<uint2> marked = ResourceDescriptorHeap[marks];
    float4 rule = asfloat(facts.Load4(OFF_COVER + 16u)), far_ = asfloat(facts.Load4(OFF_COVER + 32u)), to = asfloat(facts.Load4(OFF_COVER + 64u));
    float3 near_ = asfloat(facts.Load3(OFF_COVER + 48u));
    float2 uv = saturate(at.xy * to.xy + to.zw), ground = asfloat(facts.Load2(OFF_COVER + 80u));
    float there = covered.SampleLevel(wrapLinear, uv, 0.0).x, above = at.z - lerp(ground.x, ground.y, heights.SampleLevel(wrapLinear, uv, 0.0).x) - far_.w;
    float open_ = saturate(above / rule.z - there), strong = saturate(there * rule.w);
    float near = saturate(1.0 - float((marked.Load(int3(id, 0)).y >> 3) & 1u) - saturate(z * rule.x + rule.y));
    float3 left = 1.0 - (1.0 - lerp(far_.xyz, near_, near)) * ((1.0 - open_) * strong);
    return all(isfinite(left)) ? clamp(left, 0.0, 4.0) : 1.0;
}

// ------------------------------------------------------------ once per frame
// Whether the finer grid of the haze's light stays where it is in this frame ("mist"): half a cell is what it may be off, for what lies some metres away.
void mistKept()
{
    uint4 had = facts.Load4(OFF_MIST);
    uint side = had.y & 1u, how = MIST_STAYS;
    MistCamera is = mistPictures(gTick), was = mistFrom(mistCameraAt(side));
    float turned = max(length(is.x - was.x) / length(is.x), max(length(is.y - was.y) / length(is.y), length(is.z - was.z) / length(is.z)));
    if (had.x + 1u != gTick || AGED || !(was.exposure > 0.0) || !(turned < 0.5) || !(distance(is.position, was.position) < 5.0)) how = MIST_ANEW;
    else [loop] for (uint i = 0u; i < 18u && how == MIST_STAYS; i++)
    {
        float2 uv = float2(i % 3u, (i / 3u) % 3u) * 0.5;
        float deep = i < 9u ? 6.0 : 60.0;
        float3 off = mistPlace(was, mistWay(is, uv) * deep + (is.position - was.position)) - float3(uv * float2(MIST_X, MIST_Y), mistSlice(deep));
        if (!all(abs(off) < 0.5)) how = MIST_MOVED;
    }
    if (how != MIST_STAYS)
    {
        side ^= 1u;
        uint from = OFF_CAM + (gTick & 1u) * 96u, to = mistCameraAt(side);
        [unroll] for (uint k = 0u; k < 4u; k++) world.Store4(to + k * 16u, world.Load4(from + k * 16u));
    }
    world.Store4(OFF_MIST, uint4(gTick, side, had.z, how));
}
[RootSignature(RS)]
[numthreads(1, 1, 1)]
void settings()
{
    header();
    if (FINE) mistKept();
    world.Store(380, asuint(cloudAt(0.0)));
    world.Store(OFF_PATH + 392u, 15u | (ALIKE ? 16u : 0u) | (WET ? 32u : 0u) | (COMPARE ? 64u : 0u) | (QUICK ? 0x10000u : 0u));
    if (QUICK)
    {
        world.Store2(OFF_CACHE + 20u, 0u);
        world.Store2(OFF_QUICK_META + 0u, 0u);
        world.Store4(OFF_QUICK_MASK, 0u);
        world.Store4(OFF_QUICK_MASK + 16u, 0u);
    }
    world.Store4(OFF_PATH + 464u, world.Load4(OFF_PATH + 440u));
    world.Store(OFF_PATH + 480u, world.Load(OFF_PATH + 456u));
    world.Store4(OFF_PATH + 440u, 0);
    world.Store(OFF_PATH + 456u, 0);
    uint2 sum = world.Load2(704);
    float level = sum.y > 16u ? exp2(float(sum.x) / (256.0 * float(sum.y)) - 24.0) : 0.05;
    world.Store(112, leftOut);
    // The hints count in steps of how bright the picture was ("gLevel"). By how much such a step is another
    // now: else what they give back on a wall went up and down with whatever else came into the picture.
    float step_ = gLevel * gCam.exposure / max(level * camera(gTick ^ 1u).exposure, 1e-20);
    world.Store2(120, uint2(asuint(step_ > 0.01 && step_ < 100.0 ? step_ : 1.0), asuint(level)));
    world.Store2(720, sum);
    world.Store2(704, 0);
    [unroll] for (uint i = 0; i < 4; i++) world.Store4(OFF_CNT + 16u * i, 0);
    world.Store(OFF_CNT + 24u, world.Load(OFF_SPOTS) | world.Load(OFF_SPOTS + 4u) << 16); // (for the log)
    world.Store4(OFF_SPOTS, uint4(0u, 0u, world.Load2(OFF_SPOTS)));
    world.Store2(OFF_SUNS, uint2(0u, world.Load(OFF_SUNS)));
    world.Store(OFF_CNT + 40u, facts.Load(OFF_SUNS + 4u)); // (for the log)
    world.Store(OFF_SHOWN + 92u, 0u); // ("shownOf")
    // How much of the light around changed since the last frame, lamps that
    // blink or a sun that jumps, decides how long light may be remembered.
    uint2 lamps = world.Load2(984);
    float change = lamps.y > 0u ? float(lamps.x) / float(lamps.y) : 0.0, before = asfloat(facts.Load(992));
    // One near lamp that never stops flickering is no reason to forget all the
    // light there is, frame after frame: what counts is more change than usual.
    // Around the lamp itself each cell sees for itself that its light changed.
    float usual = asfloat(world.Load(OFF_CACHE + 64u));
    if (!(usual >= 0.0) || usual > 1.0) usual = 0.0;
    world.Store(OFF_CACHE + 64u, asuint(lerp(usual, change, 1.0 / 24.0)));
    change = max(change - 1.5 * usual, 0.0);
    uint4 sun = facts.Load4(48), old = world.Load4(OFF_CACHE + 32u);
    float3 rgb = sun.w ? asfloat(facts.Load3(64)) : 0.0, was = old.w ? asfloat(world.Load3(OFF_CACHE + 48u)) : 0.0;
    float most = lum(max(rgb, was)), jump = most > 0.0 ? lum(abs(rgb - was)) / most : 0.0;
    if (sun.w && old.w) jump = max(jump, 8.0 * distance(asfloat(sun.xyz), asfloat(old.xyz)));
    if (jump > 0.05) change = max(change, saturate(jump));
    if (JUMPED) change = 1.0;
    world.Store4(OFF_CACHE + 32u, sun);
    world.Store3(OFF_CACHE + 48u, asuint(rgb));
    if (!(before >= 0.0) || before > 4.0) before = 0.0;
    change = max(change, before * 0.85);
    world.Store(992, asuint(change));
    world.Store2(984, 0);
    world.Store4(OFF_CACHE, uint4(0u, 0u, world.Load2(OFF_CACHE)));
    world.Store2(OFF_RAYS, uint2(0u, world.Load(OFF_RAYS)));
    Camera c = camera(gTick), k = camera(gTick ^ 1u);
    float moved = max(length(c.x - k.x) / length(c.x), max(length(c.y - k.y) / length(c.y), length(c.z - k.z) / length(c.z)));
    // How many rays the last frame asked for says nothing of another picture: 0,
    // not known ("waysOf").
    bool other = !(moved < 0.5) || !(distance(c.position, k.position) < 5.0);
    world.Store4(OFF_RAYS + 16u, uint4(0u, 0u, 0u, other ? 0u : world.Load(OFF_RAYS + 24u)));
}

// --------------------------------------------------------------- what is in the way
// How much of a simplified tree is in the way at a place: the title holds its
// picture as the sun sees it. Below 0: not known.
float silhouette(uint instance, float3 p)
{
    uint4 v = facts.Load4(OFF_SILH);
    if (!pictures() || !all(stand4(v.xzxz, gTick))) return -1.0;
    ByteAddressBuffer sorts = ResourceDescriptorHeap[v.x], rows = ResourceDescriptorHeap[v.z];
    uint sort = ((instance >> 10) & 8191u) * 68u + v.y;
    uint row = ((sorts.Load(sort + 60u) >> 16) + (instance & 1023u)) * 32u + v.w, picture = sorts.Load(sort + 48u);
    float4 x = asfloat(rows.Load4(row)), y = asfloat(rows.Load4(row + 16u));
    picture = flatOf(picture, IS_CUT);
    float2 uv = float2(dot(x, float4(p, 1.0)), dot(y, float4(p, 1.0)));
    if (!all(isfinite(uv))) return -1.0;
    Texture2D<float4> t = ResourceDescriptorHeap[NonUniformResourceIndex(picture)];
    return t.SampleLevel(wrapLinear, uv, 0.0).y;
}
// The title's own test of shadow casters: only cut-outs let light through.
bool solidShadow(uint record, uint prim, float2 bary, uint instance, float3 p)
{
    Thing t = thingOf(record);
    if (t.head.y & 32u) { float s = silhouette(instance, p); return s >= 0.0 && s >= t.least; }
    if (t.head.x & SEE_THROUGH) return false;
    bool leaf = (t.head.x & 7u) == 3u, none = viewOf(t.its.x) == 0u;
    if (!leaf && (none || !cutOut(t))) return true;
    // Trees far off as the eye sees them: the ones above cast their shade.
    if (none) return false;
    return filled(t, prim, bary, leaf, leaf ? 0.0 : 1.0, max(t.least, leaf ? 0.05 : 0.1));
}
// What stops the sun's own rays is what stops the title's (its near trace of the sun, with the test of
// sun_leaf_alpha.hlsli): of things that are not solid each casts the shade of its picture, leaves without
// one that is tested all of theirs, and anything else without one none.
static bool gSunRays; // these are asked for
bool stopsSun(uint record, uint prim, float2 bary, bool front, uint instance, float3 p)
{
    Thing t = thingOf(record);
    if (t.head.y & 32u) { float s = silhouette(instance, p); return s >= 0.0 && s >= t.least; }
    bool leaf = (t.head.x & 7u) == 3u;
    uint slot = viewOf(t.its.x);
    if (slot == 0u) return false;
    if ((t.head.x & 245760u) || !(t.least > 0.0)) return leaf && isFlat(slot, IS_CUT);
    // (A sheet with one side only is there for those who look at it.)
    if (!leaf && ((t.head.x & SEE_THROUGH) || !(front || (t.head.x & 256u)))) return false;
    return filled(t, prim, bary, true, 0.0, t.least); // (a picture that is none has nothing anywhere: that is less)
}
// Distance to the first thing on the way, or a negative number.
static uint gBlocker; // its material record
static bool gBlockerFront; // whether it was met from its front
float block(uint which, uint mask, float3 o, float3 d, float tmin, float tmax)
{
    RayDesc r = { o, tmin, d, tmax };
    QUERY(RAY_FLAG_NONE) q;
    if (which) q.TraceRayInline(scene1, RAY_FLAG_NONE, mask, r);
    else q.TraceRayInline(scene, RAY_FLAG_CULL_BACK_FACING_TRIANGLES, mask, r);
    uint n = 0;
    while (q.Proceed())
    {
        if (++n > 64u) { q.Abort(); break; }
        if (q.CandidateType() == CANDIDATE_NON_OPAQUE_TRIANGLE)
        {
            uint record = ((q.CandidateInstanceContributionToHitGroupIndex() & 0xffffffu) + q.CandidateGeometryIndex()) * 116u;
            float3 at = o + d * q.CandidateTriangleRayT();
            if (gSunRays ? stopsSun(record, q.CandidatePrimitiveIndex(), q.CandidateTriangleBarycentrics(), q.CandidateTriangleFrontFace(), q.CandidateInstanceID(), at)
                         : solidShadow(record, q.CandidatePrimitiveIndex(), q.CandidateTriangleBarycentrics(), q.CandidateInstanceID(), at)) q.CommitNonOpaqueTriangleHit();
        }
    }
    if (q.CommittedStatus() != COMMITTED_TRIANGLE_HIT) return -1.0;
    gBlocker = ((q.CommittedInstanceContributionToHitGroupIndex() & 0xffffffu) + q.CommittedGeometryIndex()) * 116u;
    gBlockerFront = q.CommittedTriangleFrontFace();
    return q.CommittedRayT();
}
bool isPerson() { return (recordWord(gBlocker, 0) & 7u) == 1u; }
// How far behind something thin a ray to a lamp there begins. The title's leave 10 cm behind what is seen: right behind a
// curtain its own folds are in the way, and it stayed dark with the lamps of the street behind it. But here what else lies
// on that stretch counts, a wall or a window: it begins right before that. (Other leaves are as thin as this one.)
#define THIN_DEEP 0.1
float behindThin(float3 p, float3 n, float from, bool plant)
{
    if (!isNear(p) || !(from < THIN_DEEP)) return from;
    uint own = !plant && block(1u, LAMP_SEES, p + n * 0.04, -n, 0.0, 0.04 + from) >= 0.0 ? gBlocker : ~0u;
    float at = from;
    [loop] for (uint i = 0u; i < 6u; i++)
    {
        float t = block(1u, LAMP_SEES, p, -n, at, THIN_DEEP + 0.02);
        if (t < 0.0) return THIN_DEEP;
        if (gBlocker != own && (recordWord(gBlocker, 0) & 7u) != 3u) return clamp(t - 0.01, from, THIN_DEEP);
        at = t + 0.002;
    }
    return min(at, THIN_DEEP);
}
// (Never past the lamp itself: a shade hangs right around its bulb.)
float3 startBehind(float3 p, float3 n, float from, float deep, float3 lamp) { return p - n * clamp(0.5 * dot(p - lamp, n), from, deep); }
// Things in the rays' scene are simpler than in the picture: they stand a
// little before or behind it. How far before the pixel its rays must start to
// be outside ("before" towards the eye, "off" straight out), whether it belongs
// to somebody, and whether the rays' scene has this surface at all: they start
// right on it then, and what touches the ground is dark where it does.
struct Outer { float before, off; bool person, found; };
#define OUT_EYE 0.2
#define OUT_UP 0.08
#define OUT_THROUGH 0.95 // as far as "packOuter" can say
// How far on it is out of a plain thing (0: not in one): its face is met from behind.
float leftBehind(float3 o, float3 d, float most)
{
    float t = block(1u, LIGHT_SEES & 0x73u, o, d, 0.0, most);
    return t >= 0.0 && !(recordWord(gBlocker, 0) & 256u) && fromBehind(gBlockerFront, t, gBlocker) ? t + 0.002 : 0.0;
}
Outer outside(float3 p, float3 n, float3 back, float z)
{
    Outer o = (Outer)0;
    if (!isNear(p)) return o;
    float r = 0.1 + 0.001 * z, eye = min(OUT_EYE + 0.001 * z, 0.9 * z), t = block(1u, LIGHT_SEES & ~0x08u, p + back * eye, -back, 0.0, eye + r);
    if (t >= 0.0)
    {
        float before = eye - t;
        o.person = isPerson() && before < r;
        o.found = o.person || abs(before) < 0.03 + 0.0015 * z;
        if (o.found)
        {
            o.before = max(before, 0.0);
            return o;
        }
    }
    // Not where the picture has it. If the rays' walls stand farther into the room than those that are seen, this place
    // is in them, and rays from it ran up inside the wall and brought in the sky and the lamps next door: ceilings were
    // mottled, ledges shone at night. It is seen, so the way to the eye is free and leads out, however long it is in
    // there: a floor is, as far as such a wall stands before the one that is seen. What is seen at a flat angle is
    // sooner left straight out.
    [loop] for (uint i = 0; i < 3u; i++)
    {
        float3 at = p + back * o.before + n * o.off;
        float on = o.before < OUT_THROUGH ? leftBehind(at, back, min(OUT_THROUGH - o.before, 0.8 * z)) : 0.0;
        o.before += on;
        if (on > 0.0) continue;
        on = o.off < OUT_UP ? leftBehind(at, n, OUT_UP - o.off) : 0.0;
        o.off += on;
        if (!(on > 0.0)) break;
    }
    o.found = o.before + o.off > 0.0;
    return o;
}
// Whether a way that starts right behind a surface lies inside of something
// solid: marble and the like let light through as leaves do, but behind a wall
// or a floor it is dark. It leaves such a thing through a face that looks away.
#define SHEET 0.15
// Where a way leaves something solid it is in, through a face that looks away
// (below 0: nowhere, or that thing lets light through anyhow).
float leaves_(float3 o, float3 d, float tmin, float tmax)
{
    RayDesc r = { o, tmin, d, tmax };
    QUERY(RAY_FLAG_CULL_FRONT_FACING_TRIANGLES | RAY_FLAG_CULL_NON_OPAQUE) q;
    // (Not of people and vehicles: 0x80.)
    if (isNear(o)) q.TraceRayInline(scene1, RAY_FLAG_NONE, LIGHT_SEES & 0x7Fu, r);
    else q.TraceRayInline(scene, RAY_FLAG_NONE, LIGHT_SEES & 0x7Fu, r);
    q.Proceed();
    if (q.CommittedStatus() != COMMITTED_TRIANGLE_HIT) return -1.0;
    uint record = ((q.CommittedInstanceContributionToHitGroupIndex() & 0xffffffu) + q.CommittedGeometryIndex()) * 116u;
    uint2 head = recordWord4(record, 0).xy;
    return (head.x & 7u) != 3u && !(head.x & SEE_THROUGH) && !(head.y & 32u) ? q.CommittedRayT() : -1.0;
}
// Where a way enters something solid ahead of it, through a face that looks toward it
// (tmax: nowhere, or that thing lets light through anyhow).
float enters_(float3 o, float3 d, float tmin, float tmax)
{
    RayDesc r = { o, tmin, d, tmax };
    QUERY(RAY_FLAG_CULL_BACK_FACING_TRIANGLES | RAY_FLAG_CULL_NON_OPAQUE) q;
    // (Not of people and vehicles: 0x80.)
    if (isNear(o)) q.TraceRayInline(scene1, RAY_FLAG_NONE, LIGHT_SEES & 0x7Fu, r);
    else q.TraceRayInline(scene, RAY_FLAG_NONE, LIGHT_SEES & 0x7Fu, r);
    q.Proceed();
    if (q.CommittedStatus() != COMMITTED_TRIANGLE_HIT) return tmax;
    uint record = ((q.CommittedInstanceContributionToHitGroupIndex() & 0xffffffu) + q.CommittedGeometryIndex()) * 116u;
    uint2 head = recordWord4(record, 0).xy;
    return (head.x & 7u) != 3u && !(head.x & SEE_THROUGH) && !(head.y & 32u) ? q.CommittedRayT() : tmax;
}
// "met": where the way meets the next thing, if it does before "tmax".
bool buried(float3 o, float3 d, float tmin, float tmax, bool met)
{
    float t = leaves_(o, d, tmin, tmax);
    if (t < 0.0) return false;
    // A curtain with a front and a back is no wall: a sheet that is soon left,
    // with air behind it. A slab that lies on something, or in it, stays dark.
    if (t > SHEET || (met && tmax - t < 0.03)) return true;
    return leaves_(o, d, t + 0.003, tmax) >= 0.0;
}
// How far up the floor is, for a way that starts under it (0: it does not). What stands on the
// ground has its foot a little deep in that of the rays' scene, and a way down from there left
// the world from below: the sky came into rooms, a bright rim around all that stands on a floor.
// The first face on the way up has to be a back: under a plate it is its front.
float underFloor(float3 o, float sole)
{
    RayDesc r = { o, 0.0, float3(0.0, 0.0, 1.0), sole };
    QUERY(RAY_FLAG_CULL_NON_OPAQUE) q;
    // (Not people and vehicles: 0x80.)
    if (isNear(o)) q.TraceRayInline(scene1, RAY_FLAG_NONE, LIGHT_SEES & 0x7Fu, r);
    else q.TraceRayInline(scene, RAY_FLAG_NONE, LIGHT_SEES & 0x7Fu, r);
    q.Proceed();
    if (q.CommittedStatus() != COMMITTED_TRIANGLE_HIT || q.CommittedTriangleFrontFace()) return 0.0;
    uint2 head = recordWord4(((q.CommittedInstanceContributionToHitGroupIndex() & 0xffffffu) + q.CommittedGeometryIndex()) * 116u, 0).xy;
    return (head.x & 7u) != 3u && !(head.x & SEE_THROUGH) && !(head.y & 32u) ? max(q.CommittedRayT(), 1e-4) : 0.0;
}
// "beyond", for a way down that may start under a floor, no more than "sole" of it: if it met
// nothing, or a room below, once more from above the floor. "face": which way the place faces.
// The floor is looked for a little before it: there it lies free, and before a curtain, whose
// folds are none, or what hangs from a ceiling, there is air. "lift": centimetres "o" went up.
#define SOLE 0.145
Hit fromFloor(inout float3 o, float3 d, float3 face, float tmin, float tmax, float sole, out uint lift)
{
    Hit h;
    lift = 0u;
    // (Two turns of one call: the program would hold all of "beyond" twice.)
    [loop] for (uint k = 0u; k < 2u; k++)
    {
        h = beyond(o, d, tmin, tmax);
        if (k || sole <= 0.0 || d.z >= 0.0 || (h.kind && h.t * d.z > -2.0)) break;
        float up = underFloor(o + face * 0.05, sole);
        if (up <= 0.0) break;
        lift = min(uint(ceil((up + 0.004) * 100.0)), 15u); // (as much as "loadHit" has room for)
        o.z += float(lift) * 0.01;
    }
    return h;
}
// Whether what shows at "p" hangs in the air: a sheet, or two not far from each other, and no wall behind.
bool alone(float3 p, float3 n)
{
    float t = leaves_(p, -n, 0.002, 0.5);
    if (t < 0.0) return true;
    if (t >= 0.08) return false;
    float wall2 = enters_(p, -n, t + 0.003, 0.5);
    float lim2 = wall2 - t >= 0.015 ? wall2 : 0.5;
    return leaves_(p, -n, t + 0.003, lim2) < 0.0;
}
float3 startOf(Outer o, float3 p, float3 n, float3 back, float z)
{
    // (Normal maps lean: a little more than the way straight out.)
    if (!o.found || o.person) return p + n * (0.008 + 0.0014 * z) + back * (o.before + 0.006 + 0.0012 * z);
    // Straight out from a table, right under the rounded foot of a can, a start lay within the can: its rays met nothing but backs, which do not count, and a bright
    // line ran between it and its shade. Only the way to the eye is known to be free, by the ray that found the surface ("outside"): the start goes up along it, and
    // straight out for no more than that way lacks where it is flat. Close by it goes less high, as the title's own (a four hundredth of the distance), but by as much
    // more as the rays' surface lies off the one drawn: rough plaster needs that.
    float leans = saturate(dot(n, back)), high = min(0.003 + 0.0006 * z + (0.002 + 0.0004 * z) * leans, max(0.0015, 0.0025 * z) + o.before);
    float along = min(high / max(leans, 0.001), 3.0 * high);
    return p + n * (o.off + high - along * leans) + back * (o.before + along);
}
// Light that bounces starts right off people, not a finger's breadth before them: what touches somebody, a collar the neck, a chin the throat, is in its way from there
// on. The rays' body may lie up to a centimetre beside the picture's: "before" has the ways begin outside of it. (Not for lamps: their shadows have hard edges, and the
// facets of that body would show in them.)
// Hair is not in the rays' scene and has starts of its own.
#define CLOSE_FROM 0.001
bool isClose(Outer o, uint stuff) { return o.person && !isHair(stuff, gTick); }
float3 closeStart(Outer o, float3 p, float3 n, float3 back, float z) { return p + n * (0.002 + 0.001 * z) + back * (o.before + 0.001 + 0.0006 * z); }
// Whether a building is in the way: any will do.
float building(float3 o, float3 d, float tmin, float tmax)
{
    RayDesc r = { o, tmin, d, tmax };
    QUERY(RAY_FLAG_ACCEPT_FIRST_HIT_AND_END_SEARCH | RAY_FLAG_CULL_BACK_FACING_TRIANGLES) q;
    q.TraceRayInline(scene, RAY_FLAG_NONE, 0xA0u, r);
    uint n = 0;
    while (q.Proceed())
    {
        if (++n > 64u) { q.Abort(); break; }
        if (q.CandidateType() == CANDIDATE_NON_OPAQUE_TRIANGLE)
        {
            uint record = ((q.CandidateInstanceContributionToHitGroupIndex() & 0xffffffu) + q.CandidateGeometryIndex()) * 116u;
            if (stopsSun(record, q.CandidatePrimitiveIndex(), q.CandidateTriangleBarycentrics(), q.CandidateTriangleFrontFace(), q.CandidateInstanceID(), o + d * q.CandidateTriangleRayT())) q.CommitNonOpaqueTriangleHit();
        }
    }
    if (q.CommittedStatus() != COMMITTED_TRIANGLE_HIT) return -1.0;
    gBlocker = ((q.CommittedInstanceContributionToHitGroupIndex() & 0xffffffu) + q.CommittedGeometryIndex()) * 116u;
    return q.CommittedRayT();
}
// What "outside" found is kept beside the sun, for the passes after it. (One more bit is "aim"'s: this rough pixel has a way of its own for its mirror.)
#define OUT_TWO 0x10000000u
uint packOuter(Outer o)
{
    return 0x80000000u | (o.person ? 0x40000000u : 0u) | (o.found ? 0x20000000u : 0u) | min(uint(ceil(o.before * 4096.0)), 4095u) << 16 | min(uint(ceil(o.off * 2048.0)), 255u) << 8;
}
bool unpackOuter(uint v, out Outer o)
{
    o.before = float((v >> 16) & 4095u) / 4096.0; o.found = (v & 0x20000000u) != 0u; o.person = (v & 0x40000000u) != 0u;
    o.off = float((v >> 8) & 255u) / 2048.0;
    return (v & 0x80000000u) != 0u;
}
// How much of the sun each place has, by the title's own shadow of it with the clouds in: kept for what grows there
// ("plantLight"). (The shadow is the title's alone: its rays go through the same things as ours, and are more to a pixel.)
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void sunKept(uint3 id : SV_DispatchThreadID)
{
    uint2 size = facts.Load2(800);
    if (any(id.xy >= size) || size.x * size.y > PIXELS) return;
    if (all(id.xy == 0u)) MARK(2u)
    RWTexture2D<float4> shade = ResourceDescriptorHeap[facts.Load(872)];
    world.Store(OFF_SUN + (id.y * size.x + id.x) * 4u, uint(round(saturate(shade[id.xy].x) * 255.0)));
}

// ------------------------------------------------------------ for the log
[RootSignature(RS)]
[numthreads(1, 1, 1)]
void notes()
{
    [loop] for (uint i = 0; i < 64u; i++) dump.Store4(i * 16u, world.Load4(i * 16u));
    [loop] for (uint j = 0; j < 72u; j++) dump.Store4(1024u + j * 16u, world.Load4(OFF_PATH + j * 16u));
    dump.Store4(2176u, world.Load4(OFF_CACHE));
    // What the air takes on a level way over 128 m and 1024 m, and how light the haze itself is.
    dump.Store4(2192u, uint4(facts.Load(OFF_AIR), world.Load2(airAt(1u, 8u)), facts.Load(OFF_AIR + 4u)));
    // (With it, so many metres before the camera the title has rays of its own for the light in the haze: "oursInHaze".)
    float2 theirs = asfloat(world.Load2(OFF_FOG + 16u));
    dump.Store4(2208u, uint4(world.Load2(airAt(1u, 14u)), facts.Load(OFF_AIR + 12u), asuint(all(theirs > 0.0) ? (exp2(0.95 / theirs.x) - 1.0) / theirs.y : 0.0)));
    // The numbers of the title's views it goes by, those of its own words among them.
    dump.Store4(2224u, uint4(facts.Load(OFF_MOVES), facts.Load(OFF_MOVES + 8u), facts.Load(OFF_MOVES + 20u), facts.Load(OFF_SILH + 16u)));
    dump.Store4(2240u, uint4(facts.Load(OFF_WORN), facts.Load(OFF_WORN + 8u), facts.Load(OFF_WORN + 16u), facts.Load(OFF_WORN + 32u)));
    dump.Store4(2256u, uint4(facts.Load(OFF_WORN + 40u), facts.Load(OFF_WORN + 48u), facts.Load(OFF_SILH), facts.Load(OFF_SILH + 8u)));
    // What did not turn out to be what it was read as ("looked").
    [loop] for (uint w = 0; w < 5u; w++) dump.Store4(2368u + w * 16u, world.Load4(OFF_WRONG + w * 16u));
    // What lets light through, of those that are known (24 of them): the material and how much.
    uint sheets = 0u;
    [loop] for (uint h = 0; h < SHEETS && sheets < 24u; h++)
    {
        uint2 v = world.Load2(OFF_SHEETS + h * 8u);
        if (v.x) dump.Store(2448u + sheets++ * 4u, (v.y & 1023u) << 16 | ((v.y >> 16) & 255u) << 8 | (v.x & 255u) | 0x80000000u);
    }
    [loop] for (; sheets < 24u; sheets++) dump.Store(2448u + sheets * 4u, 0u);
    dump.Store(2544u, world.Load(OFF_SHOWN + 92u)); // (how many of light's ways the last picture answered)
    [loop] for (uint m = 0; m < AMISS_N; m++) { dump.Store4(2560u + m * 16u, world.Load4(OFF_AMISS + m * 16u)); world.Store4(OFF_AMISS + m * 16u, 0u); }
    [loop] for (uint b = 0; b < BARE_N * 4u; b++) { dump.Store4(3648u + b * 16u, world.Load4(OFF_BARE + b * 16u)); world.Store4(OFF_BARE + b * 16u, 0u); }
    [loop] for (uint p = 0; p < 13u; p++) { dump.Store4(3328u + p * 16u, world.Load4(OFF_PURE + p * 16u)); world.Store4(OFF_PURE + p * 16u, 0u); }
    world.Store(OFF_PURE + 204u, max(facts.Load(0), 1u));
    [loop] for (uint l = 0; l < 4u; l++) { dump.Store4(2304u + l * 16u, world.Load4(OFF_SHINES + l * 16u)); world.Store4(OFF_SHINES + l * 16u, 0u); }
    [loop] for (uint g = 0; g < 4u; g++) { dump.Store4(3584u + g * 16u, world.Load4(OFF_GLOSS + 16u + g * 16u)); world.Store4(OFF_GLOSS + 16u + g * 16u, 0u); }
    [loop] for (uint t = 0; t < 2u * SAID_N + 14u; t++) { dump.Store4(5120u + PARTS * PART_SIZE + 2u * GLOWN_N * 16u + t * 16u, world.Load4(OFF_SAID + t * 16u)); world.Store4(OFF_SAID + t * 16u, 0u); }
    [loop] for (uint n = 0; n < 2u * GLOWN_N; n++) { dump.Store4(5120u + PARTS * PART_SIZE + n * 16u, world.Load4(OFF_GLOWN + n * 16u)); world.Store4(OFF_GLOWN + n * 16u, 0u); }
    uint haze = 5120u + PARTS * PART_SIZE + (2u * GLOWN_N + 2u * SAID_N + 14u) * 16u;
    [loop] for (uint z = 0; z < 12u; z++) dump.Store4(haze + z * 16u, world.Load4(OFF_THEIRS + z * 16u));
    header();
    [loop] for (uint y = 0; y < 4u; y++)
    {
        float3 o = float3(0.0, y < 2u ? 10.0 : 60.0, 0.0), way = (y & 1u) ? float3(0.0, 0.0, 1.0) : normalize(float3(0.0, 1.0, 0.05)), left, own;
        airOn(o, way, 10000.0, true, 1.0, left, own);
        dump.Store4(haze + (12u + y) * 16u, asuint(float4(lum(left), lum(own), lum(skyLight(way)), skyNear(o))));
    }
    // Told once: the next ones may be of another place.
    [loop] for (uint k = 0; k < 64u; k++) dump.Store4(4096u + k * 16u, world.Load4(OFF_MET + k * 16u));
    [loop] for (uint q = 0; q < PARTS * PART_SIZE / 4u; q += 4u) { dump.Store4(5120u + q * 4u, world.Load4(OFF_PARTS + q * 4u)); world.Store4(OFF_PARTS + q * 4u, 0u); }
    [loop] for (uint c = 0; c < 16u; c++) world.Store(OFF_MET + c * 64u, 0u);
}
