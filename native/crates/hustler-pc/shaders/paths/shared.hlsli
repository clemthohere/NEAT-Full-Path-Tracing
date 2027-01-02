// From VIPT by noasden (https://github.com/noasden/VIPT), GPL-3.0-or-later, changed for NEAT.
// Shared layout of the private "world" buffer of the path tracer.
//    0 tick            4 magic          8 how far the near structure goes   16 full w,h
//   28 exposure      32 record view,shift,tick,-
//   48 sun dir, ok    64 sun rgb, lamp count
//   80 lamp camera (absolute), lamp tick
//   96 sky tick       112 what of the title's own is left out      124 how bright the picture is
//  120 by how much what counts in steps of that is more in those of this frame
//  128 two cameras of 96 bytes (parity of tick)
//  384 counters (32 dwords)
//  512 lamp mask (8 dwords)
//  320 cloud shadow: three rows, 368 two constants, valid; 380 at the camera
//  800 the size of the picture of the title's shadows, 868 its normals, 872 its
//  shadow of the sun; 928 how wide the sun's disc is, clear and behind clouds
//  (squares of sines); 984.. how much the light changes;
//  1008 the title's own constants
// 1024 sky, 32x32 octahedral, rgb half
// 16384 lamps, 256 x 96 bytes
// 65536 pixels
#define MAGIC 0x50543237u
// How many pixels the picture may have; the larger card's build keeps more
// (-DBIG; render/paths.rs, Size).
#ifdef BIG
#define PIXELS 4980736u
#else
#define PIXELS 2097152u
#endif
#define OFF_CAM 128u
#define OFF_CNT 384u
#define OFF_MASK 512u
#define OFF_SKY 1024u
#define OFF_LAMP 16384u
#define LAMP_SIZE 96u
#define LAMP_PLAIN 4096u // in the first word of its OFF_CLIP: it throws no shadow in the title
// What each of the title's lamps was in the last frame, 248 x 32 bytes.
#define OFF_OLD 40960u
// The beam of each of our lamps, 256 x 32 bytes: the picture of it, how its
// colour turns with distance, the colour it turns from; the width of a spot's.
#define OFF_BEAM 49152u
// Our lamps of this frame's list and of the one before, each 256 x 16 bytes: its place in the world, its mark. Before them, 16 bytes each: which copy of the title's
// list that was, the tick it was first made ready at, how many lamps ("ready").
#define OFF_LIST_OF 48896u
#define OFF_LISTS 57344u
uint listAt(uint half_, uint i) { return OFF_LISTS + half_ * 4096u + i * 16u; }
// Each pixel's surface, 16 bytes: depth, normal; roughness as bound (8 bits)
// and the second layer's normal as the title packs it (24); the title's cone
// (8 bits each), then the second layer's roughness (7) and whether there is one
// (car paint under its varnish).
#define OFF_FG 65536u
// 8 bytes: the light on the pixel, 1 on people; read again in the next frame, by "aim".
#define OFF_LIGHT (OFF_FG + PIXELS * 16u)
// 8 bytes: what it mirrors, how far that is.
#define OFF_GLOW (OFF_LIGHT + PIXELS * 8u)
// What lies under a varnish, water or the sheen of cloth mirrors, 4 bytes packed; on people the
// lamps' light. 0xffffffff where the title's stays. (While a frame is made: where a pixel's rays are and how many,
// "aim" for "settle"; then its signs' light, "glitterGive" for "mix".)
#define OFF_THRU (OFF_GLOW + PIXELS * 8u)
// The sun: how much of it gets there, as the title keeps it (the root, 8 bits); above, how
// far before the pixel its rays start to be outside of the simpler bodies of
// the rays' scene (12 bits, 1/4096 m), 0x2000 if that scene has the surface, 0x4000 on
// somebody, 0x8000 known.
#define OFF_SUN (OFF_THRU + PIXELS * 4u)
// The lamps taken out of the title's own lighting this frame: place, mark.
#define OFF_GONE (OFF_SUN + PIXELS * 4u)
// The title's cloud shadow, 256 x 256 x 8 bytes.
#define OFF_CLOUD (OFF_GONE + 4096u)
#define CLOUD_N 256u
#define OFF_FINE (OFF_CLOUD + 524288u) // sky for mirrors, 256 x 256 x 8 bytes
#define FINE_N 256u
// What a lamp is known by from one of the title's lists to the other and from
// frame to frame; its place, from the camera, moves with that.
uint lampMark(uint w12, uint w16, uint w24, uint w28, uint w44)
{
    return ((w16 & 511u) * 0x9e3779b1u ^ w12 * 0x85ebca77u ^ w28 * 0xc2b2ae3du ^ w44 * 0x27d4eb2fu ^ (w24 >> 30) * 0x165667b1u) & ~3u;
}
#define SAME_LAMP 6.0
// More of each of our lamps, 256 x 256 bytes. 0: how many planes bound it, 256
// for outside of them only, 512 for all but people, 1024 for people only, 2048
// under water, its share in bounced light (half) above; 4: what makes its
// highlight of its light; 8: how large it is for that (half), how much it
// roughens (8 bits), how far its cone starts behind it (8 bits); 12: how it shines
// in the haze (half), how much more evenly than the haze has it (7 bits), 0x800000 for
// those of vehicles, how much its own shadow in the title's haze takes (8, 0: it has none); from 16 the
// planes, from the lamp's place.
#define OFF_CLIP (OFF_FINE + FINE_N * FINE_N * 8u)
// The light in the haze: a header of 64 bytes (the tick each half was made at;
// at 16 the title's rule for how far its own reaches, two numbers and
// the tick they were seen at), then twice FOG_X x FOG_Y x FOG_Z cells of 8 bytes, seen from the
// camera, in steps of distance that grow: light all around, its age.
#define OFF_FOG (OFF_CLIP + 65536u)
#define FOG_X 64u
#define FOG_Y 36u
#define FOG_Z 24u
#define FOG_CELLS (FOG_X * FOG_Y * FOG_Z)
#define FOG_NEAR 0.7
#define FOG_FAR 140.0
uint fogCell(uint3 c, uint side) { return OFF_FOG + 64u + (side * FOG_CELLS + (c.z * FOG_Y + c.y) * FOG_X + c.x) * 8u; }
// How much of what walls and streets send into the haze is left to us so far away. The title
// traces rays for that itself, from 32 x 16 x 64 places before the camera and with path tracing
// too; only behind those its haze has the sky's light alone. Its own rule for where that begins.
// (Ours stood there a second time: fog by day was a fifth to a third too light.)
float oursInHaze(float z, float2 rule)
{
    float at = rule.x * log2(rule.y * z + 1.0);
    return at < 1.0 ? saturate(20.0 * (at - 0.95)) : 1.0;
}
// Which of our lamps reach each block of the air around the camera, 32 bytes a
// block: how many, then up to 31 of them. Bounced light asks only those.
#define OFF_GRID (OFF_FOG + 64u + FOG_CELLS * 16u)
#define GRID_M 4.0
static const int3 GRID_N = int3(48, 48, 12);
uint gridIndexOf(float3 p)
{
    int3 c = int3(floor(p / GRID_M)) + GRID_N / 2;
    if (any(c < 0) || any(c >= GRID_N)) return 0xffffffffu;
    return uint((c.z * GRID_N.y + c.y) * GRID_N.x + c.x);
}
uint gridAt(float3 p)
{
    uint idx = gridIndexOf(p);
    return idx == 0xffffffffu ? 0u : OFF_GRID + idx * 32u;
}
// By which of ours a lamp was in the last frame, which it is in this one (0xffffffff: gone, "ready");
// from 1024 the two ticks OFF_HELD was written at, from 1032 those of OFF_PATHS.
#define OFF_SLOT (OFF_GRID + 884736u)
// The way each pixel found light along (a ReSTIR reservoir), this frame's and
// the last's, 16 bytes each: the way; what light comes from there, exposed; how
// far that is and for how much it stands (halves); depth (half), normal (2 x 5
// bits), for how many tries it counts (6; 0: none is kept, the light itself
// lies in the first 8 bytes; for people the slope of theirs and the hair near them, "leansAt"). Beside it, 4 bytes: which way the place it ends
// at faces (2 x 8 bits), 0x10000 if it is of this very frame.
#define OFF_PATHS (OFF_SLOT + 1088u)
uint pathAt(uint index, uint side) { return OFF_PATHS + (side * PIXELS + index) * 16u; }
#define OFF_ENDS (OFF_PATHS + PIXELS * 32u)
uint endAt(uint index, uint side) { return OFF_ENDS + (side * PIXELS + index) * 4u; }
// The lamp each pixel was lit by, this frame and the last, 8 bytes each: its
// number, the place on it (2 x 8 bits), how much of all the lamps' light gets
// there (8); depth (half), normal (2 x 5 bits), how many frames that took (6).
#define OFF_HELD (OFF_ENDS + PIXELS * 8u)
uint heldAt(uint index, uint side) { return OFF_HELD + (side * PIXELS + index) * 8u; }
// The light cache: what falls on the surfaces of the world, in cells that grow
// with their distance (cache.hlsli). A header of 256 bytes, then for each cell
// its key, the tick it was last asked for, a place in it with its normal (16
// bytes), the light on it and what of it bounced (2 x 16); a list of those to
// light anew in this frame.
#define OFF_CACHE (OFF_HELD + PIXELS * 16u)
#define CELLS 524288u
#define OFF_KEY (OFF_CACHE + 256u)
#define OFF_ASKED (OFF_KEY + CELLS * 4u)
#define OFF_PLACE (OFF_ASKED + CELLS * 4u)
#define OFF_LIT (OFF_PLACE + CELLS * 16u)
#define OFF_TODO (OFF_LIT + CELLS * 32u)
#define TODO_MAX 131072u
// The rays of the frame, all in one row for the small programs that follow each
// other (stages.hlsl), those of the light cache's cells first: a header of 64 bytes
// (how many of the picture; from 16 how many
// leaves ask for the sun, how many ways go on, how many rays all pixels asked
// for with every way they should have, the same of the last frame), then 8 bytes each: pixel (23
// bits), kind (2), which of its kind (3), 1 << 28 if its light is known; the
// way (2 x 16). Then as many times 8 bytes, what they found: light, exposed;
// how far (half), which way it faces (2 x 8 bits). (Until their colour is known, where
// on a triangle they ended and of which instance; the rest of it: "hitAt", stages.hlsl.)
#define OFF_RAYS (OFF_TODO + TODO_MAX * 4u)
#define RAYS (PIXELS * 2u)
uint rayAt(uint i) { return OFF_RAYS + 64u + i * 8u; }
uint foundAt(uint i) { return OFF_RAYS + 64u + (RAYS + i) * 8u; }
// Of woven, brushed and velvety surfaces ("matter"), 4 bytes a pixel: which way
// the threads run (2 x 8 bits), how much rougher they are along than across (6,
// 32: as much), whether light glances off like velvet, the tick of the frame (3).
// Of velvet that is not woven too, the colour it glances off with, 5:6:5, instead
// of the threads' way.
#define OFF_STUFF (OFF_RAYS + 64u + RAYS * 16u)
// Cloth of the kind 19 is both, and light comes through by a rule of its own: STUFF_CLOTH beside STUFF_VELVET, the lowest bit of
// how much rougher, and in place of how thin it is how thick (5 bits) and which of the two sorts (OFF_CLOTH).
// Leaves and grass have neither, and STUFF_PLANT in place of the threads' way.
#define STUFF_VELVET 0x400000u
#define STUFF_CLOTH 0x10000u
#define STUFF_PLANT 0xffffu
uint stuffAt(uint index) { return OFF_STUFF + index * 4u; }
// Somebody's hair: the way it runs in place of the threads', and a mark nothing else has. Its colour is in OFF_DYE.
#define STUFF_HAIR 0x4000000u
bool isHair(uint stuff, uint tick) { return (stuff & 0xfc7f0000u) == STUFF_HAIR && ((stuff >> 23) & 7u) == (tick & 7u); }
// From where light comes, place by place (hints.hlsli): 16 bytes each (its key,
// the tick it was last taught at, how much it knows, how open it is to the sky:
// 8 bits, below them how many rays of this frame got there); for each of its 64 ways 8
// bytes (what is thought of it; the mean of what came, 16, and of how many, 16),
// then 8 more for what this frame finds there (sum, count); then for each pixel
// 4 bytes: the hint it took (14 bits) and what all its ways weigh there (18).
#define HINTS 16384u
#define OFF_HINT (OFF_STUFF + PIXELS * 4u)
#define OFF_HINT_WAY (OFF_HINT + HINTS * 16u)
#define HINT_BYTES 1024u // 64 ways, and four of them again in 16 parts each, of 8 bytes
#define OFF_HINT_NEW (OFF_HINT_WAY + HINTS * HINT_BYTES)
#define OFF_HINTED (OFF_HINT_NEW + HINTS * HINT_BYTES)
// What the bound on rare bright finds takes away there, for all pixels around: 84 bytes a hint. This frame's sum of the light and count; by which
// ways it came, each for as much as it brought (3 signed), and how much of it falls on the pixels ("cutFalls"); then the means: of the light and of how many,
// of the ways (3), of how much falls there; and of how much one has to face there at least, the sum and the mean. Behind them
// which ways of the hint's table are known more finely ("fineOf"), and what the bound left of the light, the mean and this frame's sum.
#define OFF_HINT_CUT (OFF_HINTED + PIXELS * 4u)
#define CUT_BYTES 84u
// Which lamps are seen from each tile of 8 x 8, this frame's and the last's: 2 x 16
// bytes (tick, size of the picture), at 256 for each tile twice SEEN_N x 8 bytes.
// A lamp's number (8 bits), how much of it is seen (12), at least so much around
// too (12); from how many rays (8), how much light it could bring (half, above).
#define SEEN_N 16u
#define OFF_SEEN (OFF_HINT_CUT + HINTS * CUT_BYTES)
uint seenAt(uint2 tile, uint width, uint side) { return OFF_SEEN + 256u + ((tile.y * ((width + 7u) >> 3) + tile.x) * 2u + side) * SEEN_N * 8u; }
// The bounced light of each tile of 8 x 8 as a whole, 48 bytes: this frame's and the
// last's (light and for how many frames, halves; depth; which way it faces), then
// by how much this frame's pixels are to be evened ("even"; how sure that is), then
// this frame's and the last's: by how much it strays, how far apart its pixels are (halves).
#define OFF_EVEN (OFF_SEEN + 256u + PIXELS / 4u * SEEN_N + 16384u * SEEN_N)
uint evenAt(uint2 tile, uint width, uint part) { return OFF_EVEN + ((tile.y * ((width + 7u) >> 3) + tile.x) * 3u + part) * 16u; }
uint evenStray(uint2 tile, uint width, uint side) { return evenAt(tile, width, 2u) + 8u + side * 4u; }
// The lamps, close together for whoever looks through them ("ready"): 64 bytes
// each, the last 8 of them what OFF_CLIP has at 12, and nothing), then how many, how many bounce, and those that bounce. At OFF_GRID_OF how
// often the lamps were copied, and 16 bytes behind it for which copy and which place
// of the camera OFF_GRID was made.
#define OFF_READY (OFF_EVEN + PIXELS / 4u * 3u + 49152u)
#define OFF_GRID_OF (OFF_READY + 17424u)
// For the log, and only while that is written (at 204 the tick it was read at last, "notes"): the strongest light of nearly nothing but blue since then,
// each with how strong it was at 0 ("purest"). (Red and green alone are what every traffic light has.)
//   0 of the lamps: the tick, its word at 24, its number; its light, how large it is (squared); where, how much bounces
//  48 of the light cache: the tick, how sure and how far away what the brightest way met is (halves), that thing's material (none: 1023); what comes there
//     straight, how much that counts in the picture; the rest, which way that was; where, 0 again
// 112 of the haze, against its bound: how often it was above half of that, the tick, what the last way met (1 what glows, 2 the cache, 3 the sun or a
//     lamp; the material's number << 8); what the cell has, its age; what the way brought, the usual light; where the cell is, the exposure; where the way
//     ended, 0 again; what the cache had there straight, and else, and how far from the camera that was
#define OFF_PURE (OFF_READY + 17456u)
// Where water lies around the camera, whatever the picture shows of it now: 128 x 128
// places a metre wide, 8 bytes each (which stretch of the world, the frame it was
// last seen in, how much sun gets there, how often seen, a byte each; how high it
// is), then 16 x 16 of 16 metres ("tide", glass.hlsl; "putWaves", instead.hlsl).
#define OFF_SHORE (OFF_READY + 17664u)
#define SHORE_N 128
#define OFF_SHORE_WIDE (OFF_SHORE + 131072u)
#define SHORE_WIDE 16.0
uint shoreAt(int2 c) { return OFF_SHORE + uint((c.y & 127) * SHORE_N + (c.x & 127)) * 8u; }
uint shoreTag(int2 c) { return uint((c.x >> 7) & 15) | uint((c.y >> 7) & 15) << 4; }
uint wideAt(int2 c) { return OFF_SHORE_WIDE + uint((c.y & 15) * 16 + (c.x & 15)) * 8u; }
uint wideTag(int2 c) { return uint((c.x >> 4) & 15) | uint((c.y >> 4) & 15) << 4; }
// Glass in front of the picture (pane.hlsl, glass.hlsl): 256 bytes about the
// title's picture of it (0 frames counted; 16 its size; 32 and 96 the camera of
// this frame and the last; 160 for its depth; 176 how many pixels; 192 how far
// the camera went, valid; 184 in which frame), a row of those pixels, then for each
// pixel 8 bytes of what the title has there and 8 of what this frame found.
#define OFF_GLASS (OFF_SHORE + 133120u)
// Which lamps each 8 x 8 tile leaves to the title, 8 bytes: up to eight of ours by
// their place in our list, 255 for none. A bulb's own glass is lit from inside, by
// the lamp in it, and only the title's shading does that ("choose", "lampsTaken").
#define OFF_FIT (OFF_GLASS + 256u + PIXELS * 20u)
uint fitAt(uint2 tile, uint width) { return OFF_FIT + (tile.y * ((width + 7u) >> 3) + tile.x) * 8u; }
// Which of ours each lamp of the title's own list is, 1024 x 4 bytes.
#define OFF_NAME (OFF_FIT + PIXELS / 8u + 8192u)
// Where our light comes from, for each tile of 8 x 8, twice 8 bytes: what the lamps
// send, then all that bounces; before them 16 bytes, the first four how bright the
// sun is, as OFF_LIGHT has it.
#define OFF_RISE (OFF_NAME + 4096u)
// Water in front of the picture (pane.hlsl, glass.hlsl with -DWATER): 256 bytes as
// for the glass, then twice 8 bytes a pixel that are kept.
// This frame's half holds the title's surface until "waterMix" is done with it.
#define OFF_WATER (OFF_RISE + 16u + PIXELS / 4u + 16384u)
// For each cell that gets light in this frame: the place its rays start from (what
// they meet moves the cells' own), 16 bytes, and the hint they went by, 4.
#define OFF_FROM (OFF_WATER + 256u + PIXELS * 16u)
#define OFF_WENT (OFF_FROM + TODO_MAX * 16u)
// How much the air takes of light on its way ("airKnown", instead.hlsl; "hazed", path.hlsl): 16
// bytes (the tick, how light the haze itself is, the tick when that was seen last, how much more
// light it sends on than to the sides, "forward"), then for
// AIR_UP ways that rise, a tenth from one to the next, and for AIR_FAR distances, half as long
// again from two to two, 8 bytes: what a kilometre takes (halves, red, green and blue), 1 if known.
#define OFF_AIR (OFF_WENT + TODO_MAX * 4u)
#define AIR_UP 8u
#define AIR_FAR 16u
#define AIR_NEAR 8.0
uint airAt(uint up, uint far) { return OFF_AIR + 16u + (up * AIR_FAR + far) * 8u; }
#define AIR_KEPT 120u // frames for which the light of the haze is still taken for what it was
// What the last picture showed, as the denoiser was given it ("remember", rr_decode.hlsl), or as it made it (shaders/shown.hlsl): 96 bytes (its
// camera, as OFF_CAM has them; at 64 the width and height of OFF_SHARP, in which frame that was made, and how far the picture's middle lies beside that camera's,
// both ways of -1 to 1; at 80 its size and in which frame it was made, and how many of this frame's ways of light it answered), then for each pixel 8
// bytes: the light, exposed; how far away its surface is, 0 the sky, its last bit: it is matte there.
#define OFF_SHOWN (OFF_AIR + 16u + AIR_UP * AIR_FAR * 8u)
// What glows ("signs", signs.hlsli). First how many spots there are, at 16 which they are (4 bytes each: the number, whose turn it is there above
// its 12 bits). Then the spots, 256 bytes each: a key, the tick it was last met at, the key of one that comes in its place, whose turn it is; at 16 its
// middle and how bright it is, squared, at 32 and 48 its ellipsoid, with which way it faces (16 bits), how much all of it does (8), and whose turn it
// is once more; at 64 for how many finds that stands, their mean, at 80 and 96 their squares, all in its box, at 92 and 108 its colour ("spotHue"),
// of many finds and of the last few, with how far finds stray from that and how many there were; at 112 its box; at 128 what
// this frame finds on it, 16 x 8 bytes. Then for each hint NEAR_BYTES: a place there, how much of what is promised comes there; at 16 a spot
// that a way found by chance, how the place mirrors (which way it faces, how rough it is), how much comes of what is promised to its mirror, and a spot that a
// mirror's way found; at 32 those that give the most there (4 each), then those that stand out the most in its mirror, and how much of each of these the best of
// the pixels there had lately; behind them for each what this frame's ways to it found (the sum of the squares, how many).
// What only the last picture knows to be bright, a lamp's glass above all, are spots for mirrors alone: how many is at 4, which they are goes from the end back.
// Until "signs" has counted them in a frame both numbers are 0, and those of the last one lie at 8.
#define SPOTS 4096u
#define NEAR_SPOTS 24u
#define NEAR_SHOWN 16u
#define NEAR_ALL (NEAR_SPOTS + NEAR_SHOWN)
#define NEAR_BYTES (32u + NEAR_ALL * 12u + NEAR_SHOWN * 4u)
#define OFF_SPOTS (OFF_SHOWN + 96u + PIXELS * 8u)
#define OFF_NEAR (OFF_SPOTS + 16u + SPOTS * 260u)
uint spotAt(uint i) { return OFF_SPOTS + 16u + SPOTS * 4u + i * 256u; }
uint nearAt(uint hint) { return OFF_NEAR + hint * NEAR_BYTES; }
// The colour of somebody's hair, 4 bytes: the roots of red, green and blue, and how rough it is ("matter"). Of all else what mirrors there beside
// what the title's own picture has, where water is about ("secondLayer", matter.hlsl); which counts where "paint" says so: bit 7 of the third word of OFF_FG.
#define OFF_DYE (OFF_NEAR + HINTS * NEAR_BYTES)
#define FILM_ALONE 1u // no such word: water on the thing itself
// Panes that throw the sun about (suns.hlsli). First how many there are, and in the last frame; at 16 which they are, 4 bytes each. Then the panes,
// 128 bytes each: a key, the tick it was last met at, the material (9 bits; 512: light goes through it), how often it was met in this frame, smooth and
// dull (2 x 16); at 16 its box, and what was found last: which way it faces; at 32 its bounds on its plane (4 numbers that only grow); at 48 how far that
// is from the middle of the box, what it mirrors and how rough it is (4 x 8), how often it was asked for the sun and how often that came;
// at 64 the means of these: the way, how far, at 80 what it mirrors, how rough; at 96 the share of it that is smooth, how much it counts yet, how often
// the sun came, for how many frames it is known. Then for each pixel what they give, 4 bytes, exposed.
#define SUNS 512u
#define OFF_SUNS (OFF_DYE + PIXELS * 4u)
uint sunAt(uint i) { return OFF_SUNS + 16u + SUNS * 4u + i * 128u; }
#define OFF_SUNLIT (OFF_SUNS + 16u + SUNS * 132u)
// The light in the haze once more, finer (mist.hlsli; "mist", mist.hlsl; "mistSums", "fogLight", "mistLamps", instead.hlsl). A header of 256 bytes: its tick,
// which half is the newest, the tick the sums were made at, what became of the cells in this frame; at 16 the tick at which what the title's picture of the
// haze had was kept, its width and height; at 64 the camera of each half, as OFF_CAM has them, at 192 the one the title went through its haze with. Then
// twice MIST_CELLS cells of 12 bytes, a column's one behind the other: what glows around, exposed as that camera is; the light of the title's lamps as the title has it there, exposed; how much of that
// really gets there (3 x 8 bits, MIST_LEFT), how often it was looked at (8: 0 never, 1 only for the lamps).
// Then the sums from the eye to the far end of each cell, by how much the haze takes on its way, 12 bytes: the light the title lacks, that of its lamps, and
// what of that is there.
#ifdef BIG
#define MIST_X 240u
#define MIST_Y 108u
#else
#define MIST_X 160u
#define MIST_Y 90u
#endif
#define MIST_Z 64u
#define MIST_NEAR 0.5
#define MIST_CELLS (MIST_X * MIST_Y * MIST_Z)
#define OFF_MIST (OFF_SUNLIT + PIXELS * 4u)
#define OFF_MIST_SUM (OFF_MIST + 256u + MIST_CELLS * 24u)
// For each column the MIST_SPOTS spots (OFF_SPOTS) that shine the most into it, 4 bytes each: one more than its number and whose turn it is there, 0 for none.
#define MIST_SPOTS 16u
#define OFF_MIST_COLUMN (OFF_MIST_SUM + MIST_CELLS * 12u)
// What the title had before its lamps, for each pixel of its picture of the haze (half as wide and high as the picture) 8 bytes, all of the way and that before
// the nearest clear thing; then of its volume the first MIST_DEEP slices, 4 bytes each: behind them is nothing of ours.
#define OFF_MIST_HAD (OFF_MIST_COLUMN + MIST_X * MIST_Y * 64u)
#define MIST_HAD (PIXELS / 4u + 4096u)
#define MIST_DEEP 32u
#define OFF_MIST_AIR (OFF_MIST_HAD + MIST_HAD * 8u)
#define MIST_AIR ((PIXELS / 256u + 512u) * MIST_DEEP)
uint mistColumn(uint2 c) { return OFF_MIST_COLUMN + (c.y * MIST_X + c.x) * 64u; }
uint mistCell(uint3 c, uint side) { return OFF_MIST + 256u + (side * MIST_CELLS + (c.y * MIST_X + c.x) * MIST_Z + c.z) * 12u; }
uint mistSum(uint3 c) { return OFF_MIST_SUM + ((c.y * MIST_X + c.x) * MIST_Z + c.z) * 12u; }
// Which things of the title's list a mirror showed lately, or shine and were met, 2 x THINGS x 4 bytes: the tick of that ("wanted", trace.hlsl). The title has
// the pictures, the glow and the colours at hand only of what the camera sees and of what its own rays for its mirrors write down, and those are left out.
// The second half is for those of which only the title's list of what stands where says whether they are written down.
#define THINGS 8192u
#define WANTED_FOR 32u // frames
#define OFF_WANTED (OFF_MIST_AIR + MIST_AIR * 4u)
// For each pixel the spot that its mirror's way met last (OFF_SPOTS; "tileShown", signs.hlsli): the number and whose turn it is there, 16 bits; the tick of that.
#define OFF_OWN (OFF_WANTED + THINGS * 8u)
// For each tile of 8 x 8 which spots its ways go by in this frame ("tileChosen", signs.hlsli), twice 16 bytes: one more than the hint's number; eight for light,
// 8 bits each, one more than their place at the hint, 0 for none. Behind them the eight that stand in its mirrors, 4 bytes each ("tileShown").
#define OFF_NEARBY (OFF_OWN + PIXELS * 4u)
// What the way of each pixel's dull mirror found in this frame, for the pixels around as well ("glitter"), 16 bytes: which way it went (2 x 12 bits), above that how
// rough the mirror is; the light, exposed (9 bits each and what they have in common); how far that was (half), and how likely it was to go right there if it went for
// the spot it met (the binary logarithm, 16 bits); which way the mirror faces (16 bits), from bit 16 on which spot that is, GLITTER_SPOT: it may have been sent there,
// GLITTER_MET: that is what it met, GLITTER_TURN: it is one of those that take turns ("turnsAt", path.hlsl), GLITTER_IS: there is a way.
#define OFF_GLITTER (OFF_NEARBY + (PIXELS / 64u + 1024u) * 64u)
#define GLITTER_SPOT 0x10000000u
#define GLITTER_MET 0x20000000u
#define GLITTER_TURN 0x40000000u
#define GLITTER_IS 0x80000000u
// How bright each spot that stands in a tile's mirrors is seen from the ground there ("glints", stages.hlsl), of this frame and the last, eight for each tile, 8 bytes
// each: which spot (12 bits) and whose turn it is there (3), from how many ways that is known (8, "fluxWays"), one more than the tick (9, of its last 8 bits); the light, exposed.
#define OFF_FLUX (OFF_GLITTER + PIXELS * 16u)
#define FLUX_TILES (PIXELS / 64u + 1024u)
// For the log, while there is a reference ("truth", truth.hlsl): of each of 8 x 6 parts of the picture so many pixels, and their light as we have it and as the
// reference has it, then what they mirror, the same two; what our mirrors' rays brought, and what the bound left of it; what of ours is lamps' highlights.
// Then what each step of ours makes of the light that bounces: 8 what the rays find, 9 of it the sky, 10 what the bound leaves, 11 what is there after the ways
// were shared, 12 what is given back, 13 the lamps, 14 what the title's measure of narrow places leaves of 11 and 12. And of the reference: 15 the sky by the
// first way, 16 the lamps, 17 what the light cache says of the places its first ways meet, 18 what it finds there itself.
// 19 is ours again: what is mirrored once the pixels around have shared what their ways found ("glitter"). Exposed, in 32nds, of all frames since the last time (80 bytes).
// How much light curtains, lampshades and awnings let through ("sheetSeen"), 8 bytes each: 24 bits of what it is, 7 of how much, 1 for the title's cloth; its material's number,
// from bit 16 on how often it hangs in the air (8 bits), and from bit 24 on cloth thickness (7 bits) and slot (1 bit).
// Which way the surface of each pixel faces as it is drawn, 2 x 11 bits, and how rough it is, 10 bits, as "starts" finds them for all that come after it ("planeAt").
#define OFF_PLANE (OFF_FLUX + FLUX_TILES * 128u)
#define OFF_SHEETS (OFF_PLANE + PIXELS * 4u)
#define SHEETS 1024u
// For the log: what glows by its rule, or is as bright as a lamp without one, beside what the last picture shows there ("glowTold"), 16 bytes for each material (its
// number modulo GLOWN_N; those farther than GLOWN_FAR metres apart, behind the others): the number and one more, how many rays, the light of the rule and that of the
// picture, exposed, in 16ths.
#define OFF_GLOWN (OFF_SHEETS + SHEETS * 8u)
#define GLOWN_N 64u
#define GLOWN_FAR 60.0
#define OFF_PARTS (OFF_GLOWN + 2u * GLOWN_N * 16u)
#define PARTS 48u
#define PART_SIZE 80u
// And the last two by what is met there, for some of the ways, 32 bytes for each material (its number modulo SAID_N): the number and one more, how many ways; what the
// cache says is sent on there of what comes straight, the sun and lamps, and of all else; the same two as the reference finds them itself. Exposed, in 256ths.
#define OFF_SAID (OFF_PARTS + PARTS * PART_SIZE)
#define SAID_N 64u
// Behind them the place where what comes straight is most above what is found, 96 bytes ("saidWorst", truth.hlsl): by how much; the material's number and one more; where
// it is and which way it faces (16); where its cell got its light and which way that faces (16); what the cell has, straight and around; whether the sun gets to where
// that is; what comes straight to there now, and what of that windows and mirrors throw; how sure the cell is; how far the first thing towards the sun is from there, and the first straight up (2, below 0: none), and which material's,
// met from its front (bit 16) or from behind (2); how much room is before the cell's place and before the end, up to 12 mm; how the end faces the sun, as shaded and as it lies.
#define OFF_WORST (OFF_SAID + SAID_N * 32u)
// And why the cache says something else than is found, of the same ways, 64 bytes for those whose cell is lit at a place of other ways' and for those of the picture's
// ("whyTold", truth.hlsl): how many; what comes straight as the cell has it, as it is at its place now (and what of that is thrown), as the same rule has it where the
// way ends (and thrown), and as the reference finds it (and thrown); what comes from around as the cell has it and as it is found; how many of the cells' places and of
// the ways' ends the sun gets to; how far the ends lean as they are shaded without "ROUND_MOST" and with it, cosines.
#define OFF_WHY (OFF_WORST + 96u)
// The title's own haze on the ways of light ("theirHaze", theirs.hlsl; "aired", trace.hlsl): the tick and whether it is known; at 16 the rule's numbers, 16 bytes each,
// as they are listed there; at 256 for the first 200 m of a way and for all behind that what the air takes and sends on at 64 heights, denser near the ground, 48 bytes
// each: what a metre takes and how much more is sent on than to the sides, what shines in it of the sun, what of all else.
#define OFF_THEIRS (OFF_WHY + 128u)
#define THEIR_HEIGHTS 64u
// The last picture as large as it was made, 4 bytes a pixel in rows ("SHARP" of render/paths.rs, shaders/shown.hlsl), for mirrors.
#define OFF_SHARP (OFF_THEIRS + 8192u)
// Which lamps a pixel looks at in this frame and for how much each stands ("packLamp", stages.hlsl), "slots" words for each of its sides.
#define OFF_ASKS (OFF_SHARP + 33554432u)
#define ASKS_SIZE 20u
// For each spot (OFF_SPOTS) what all tiles together found of it, 16 bytes: how much of its light a way there brings on the mean, for how many ways that stands;
// then this frame's sums of both, in 4096ths ("fluxTold" adds to them, "signs" takes them in).
#define OFF_POOL (OFF_ASKS + PIXELS * ASKS_SIZE)
// For each pixel how many times as much of what is worked out by formula its own stone mirrors as ground without grain would, and what that would mirror, as OFF_GLOW has it: the
// light of both, 9 bits each and what they have in common; twice 0: nothing ("sparked", path.hlsl; read by rr_decode.hlsl).
#define OFF_SPARKS (OFF_POOL + SPOTS * 16u)
// What dull mirrors have of all that glows and stands on no list of a tile ("rest", stages.hlsl), for each tile of this frame and the last, 32 bytes: what the ways of its pixels
// found of that in this frame, in parts of what the picture has on the mean ("REST_FINE"), and how much of such light they mirror, in 1048576ths; then the light known by then, for
// how much that stands, and when that was.
#define OFF_REST (OFF_SPARKS + PIXELS * 8u)
#define REST_SIZE 32u
#define REST_BRIGHT 4e6 // one find of it is no brighter, against the picture's usual ("restTold"),
#define REST_FINE 32.0  // and is counted in such parts
// How open each hint is to the sky (counted over at least HINT_OPEN rays) and to the zenith (HINT_UP_LEAST upward rays).
#define OFF_HINT_SKY (OFF_REST + FLUX_TILES * 2u * REST_SIZE)
#define HINT_OPEN 64u
#define HINT_OPENED 0x80000000u
#define OFF_HINT_UP (OFF_HINT_SKY + HINTS * 4u)
#define HINT_UP_LEAST 16u
#define HINT_UP_KNOWN 0x10000u
// Distant lamps from the title's tiled picture lists that its rays do not know ("farLamps"), kept for a while when looking away:
// 4: how many of ours its rays know, 8: bounce multiplier, 12: tick of the 128-byte active tiled lamp mask (16..143).
// Then FAR_N heads of 32 bytes (key, last tick, seen count, score; world pos, what) and bodies of FAR_SIZE bytes ("lampKeep").
#define FAR_N 512u
#define OFF_FAR (OFF_HINT_UP + HINTS * 8u)
#define OFF_FAR_HEAD (OFF_FAR + 144u)
#define OFF_FAR_BODY (OFF_FAR_HEAD + FAR_N * 32u)
#define FAR_SIZE 384u
// Point 8 (Light changes, PHOTOREALISM_PLAN.md §8; Schied et al. 2018):
//  - OFF_TILE_CHANGE: ping-pong per-8x8-tile change factor (2 * FLUX_TILES * 4 B: f16 smoothed, f16 raw).
//  - OFF_TILE_PROBE:  per-8x8-tile representative ray record for same-dice re-trace (FLUX_TILES * 16 B).
//  - OFF_GRID_LAMP:   per-lamp-grid-voxel (48 x 48 x 12) tick of last >10% lamp change reaching it (27648 * 4 B).
//  - OFF_GRID_DOOR:   ping-pong bitmask of lamp-grid voxels touched by a moving occluder (2 * 3456 B).
//  - OFF_LAMP_PREV:   lamp RGB + invRange2 matching both halves of OFF_LISTS (2 * 256 * 16 B).
//  - OFF_QUICK_META:  16 B header (lampCount, movedCount, lampTick, movedTick), 64 changed-lamp spheres (16 B each),
//                     64 moved-occluder pairs (32 B each: old_pos+rad, new_pos+tick), 32 B changed-lamp mask, 80 B stats.
// Total delta: 939,904 B (0.90 MiB) at Usual / 2,021,248 B (1.93 MiB) at Large (strictly <= 2 MiB, isolated from rays.ib_cache).
#define GRID_CELLS 27648u
#define GRID_BITS_BYTES 3456u
#define QUICK_LAMPS_MAX 64u
#define QUICK_MOVED_MAX 64u
#define OFF_TILE_CHANGE (OFF_FAR_BODY + FAR_N * FAR_SIZE)
#define OFF_TILE_PROBE (OFF_TILE_CHANGE + FLUX_TILES * 8u)
#define OFF_GRID_LAMP (OFF_TILE_PROBE + FLUX_TILES * 16u)
#define OFF_GRID_DOOR (OFF_GRID_LAMP + GRID_CELLS * 4u)
#define OFF_LAMP_PREV (OFF_GRID_DOOR + GRID_BITS_BYTES * 2u)
#define OFF_QUICK_META (OFF_LAMP_PREV + 8192u)
#define OFF_QUICK_LAMPS (OFF_QUICK_META + 16u)
#define OFF_QUICK_MOVED (OFF_QUICK_LAMPS + QUICK_LAMPS_MAX * 16u)
#define OFF_QUICK_MASK (OFF_QUICK_MOVED + QUICK_MOVED_MAX * 32u)
#define QUICK_META_SIZE 3200u
#define OFF_END (OFF_QUICK_META + QUICK_META_SIZE)
uint tileChangeAt(uint2 tile, uint width, uint side) { return OFF_TILE_CHANGE + (side * FLUX_TILES + min(tile.y * ((width + 7u) >> 3) + tile.x, FLUX_TILES - 1u)) * 4u; }
uint tileProbeAt(uint2 tile, uint width, uint side) { return OFF_TILE_PROBE + (side * FLUX_TILES + min(tile.y * ((width + 7u) >> 3) + tile.x, FLUX_TILES - 1u)) * 8u; }
uint lampPrevAt(uint half_, uint i) { return OFF_LAMP_PREV + (half_ * 256u + i) * 16u; }
float fogDepth(float k) { return FOG_NEAR * pow(FOG_FAR / FOG_NEAR, k / float(FOG_Z)); }
float mistDepth(float k) { return MIST_NEAR * pow(FOG_FAR / MIST_NEAR, k / float(MIST_Z)); }
float mistSlice(float z) { return float(MIST_Z) * log2(max(z, MIST_NEAR) / MIST_NEAR) / log2(FOG_FAR / MIST_NEAR); }
float fogSlice(float z) { return float(FOG_Z) * log2(max(z, FOG_NEAR) / FOG_NEAR) / log2(FOG_FAR / FOG_NEAR); }
// 9216: 32 dwords, the title's lamps taken over; 9344 count and 64 marks of the
// passes run; 9608 whether this way is on; 9612 lamps matched, 9616 tick of the
// light, 9620.. checks.
#define OFF_PATH 9216u
// Of the plants in the picture: how thin all are together (in 63rds), their number, and the mean over some frames, which rays go by ("leafThin").
#define OFF_LEAVES (OFF_PATH + 576u)
// Shade of the simplified trees: the view and shift of the title's list of
// kinds, then of the rows that place each in its picture as the sun sees it;
// the tick they were seen at (16).
#define OFF_SILH 9792u
#define MARK(k) { uint at_; world.InterlockedAdd(OFF_PATH + 128u, 1u, at_); world.Store(OFF_PATH + 132u + (at_ & 63u) * 4u, (world.Load(0) << 8) | (k)); }
// What the lamps are like, for the log: 2 counts, and at 16 the near ones by why they throw no shadow (32).
#define OFF_LOOK 9856u
// For the log: the light of the haze in one of 64 of its pixels ("fogLight"): what the title's lamps give, how much of that is taken away, what ours adds, all three exposed
// and in 4096ths, of how many pixels; behind these four the same of the last frame.
#define OFF_HAZY 10000u
// How dark it is under cover by the title's own rule ("noteCover", gather.hlsl; "cover", trace.hlsl), 112 bytes: the tick; the numbers of its picture of the ground's
// height, of the mask of what is covered and of the picture's marks; how far away the rule turns to its second colour (a factor, what is added), how high it reaches,
// how strong it is; that colour, how far above the ground it begins; the colour near by; a place's uv in both pictures (factor, what is added); the ground's least
// and greatest height; at 88, for the log, how much the pixels of this frame keep, one in 256 of them (in 4096ths, and how many).
#define OFF_COVER 10032u
// How light the sky makes a white place that looks up, by all of it and by the middles of its 32 x 32 parts, and at 16 walls that look +x, -x, +y and -y ("sky", lamps.hlsl).
#define OFF_SIDES 10144u
// For the log: how good the reference is by now ("truth", truth.hlsl), twice 32 bytes, for this frame and the last or next one: the sum of how far the light of
// each pixel may still be off, in 256ths of it; of how many pixels; how many stretches of ways went out; how many frames are in it; the tick; ways a frame.
#define OFF_TRUTH 10240u
// One bit for each number of a material met that no rule is known for (16 x 32).
#define OFF_UNKNOWN 10304u
// Tables of the title's ("materials"): what people wear, of which cloths, and
// weapons (24); the paints and the marks of vehicles that have none of their
// own (8); coats of paint (8); marks (8); the map of waves (12); the colours of
// people far away (4). Nothing else may be kept here: when
// a counter shared the place of the coats, cars came out in any colour.
#define OFF_WORN 10368u
// For the log: what light meets on its way to 16 places ("ask"), 16 x 64 bytes.
#define OFF_MET 12480u
// One bit for each number of a material that shone in the last picture where a mirror asked it (16 x 32), for
// the log: one that "GLOWS" (colour.hlsli) lacks is dark in a mirror where the picture does not have it.
#define OFF_SHINES 13504u
// How pictures move over their surfaces: the matrices (8), the things that stand in
// series (8, "series"), the seconds (4), the tick of the series (4).
#define OFF_MOVES 13904u
// The table of the title's that says how dirty and worn each vehicle is ("materials", 8).
#define OFF_STATES 13928u
// The colours that lights of a kind share, so that the title can change them all at once ("materials", 8).
#define OFF_SHARED 13936u
// For the log: how often a number of the title's led to a view of another kind than it is read as, and to which last ("looked": 9 x 8 bytes),
// then the head and the triangle of a thing without a list of corners.
#define OFF_WRONG 13952u
// How light gets through cloth of the title's kind 19 ("cloth", gather.hlsl): for each of the two sorts there can be at a time
// 32 bytes, the colour that is left and how thickness counts.
#define OFF_CLOTH 14032u
// For the log: the first thing met since the last time that has no list of pictures now ("bare", trace.hlsl), 64 bytes: how many there were (one ray in 32 counts),
// then words of its record and of what is said of it. The first four rows are for people (their material's number modulo 4), then what glows, and all else.
#define OFF_BARE 14112u
#define BARE_N 6u
// What the title's shading adds to all roughness, and from which to which lightness of its colour a thing begins to mirror (12, "materials");
// at 16 one bit for each number of a material met of which is not known how it shines, for the log (16 x 32).
#define OFF_GLOSS 15360u
// For the log: things a picture of which was none ("amiss", trace.hlsl), each at its material's number modulo AMISS_N, 16 bytes: how many rays came to it
// since the last time, the first word of its record, what the last one read (slot, kind << 24), and which of its pictures were none ("gAmissOf"; 32: it had no list).
#define OFF_AMISS 15488u
#define AMISS_N 48u
#define SKY_N 32u
#define FAR_FADE 20000.0 // no light of ours farther away
static const float PI = 3.14159265;
static const float INV_PI = 0.318309886;

float lum(float3 c) { return dot(c, float3(0.2126, 0.7152, 0.0722)); }
float most(float3 c) { return max(c.x, max(c.y, c.z)); }
// How strong a light of nearly nothing but blue is; 0: it is another.
float pureOf(float3 c) { return max(c.x, c.y) < 0.1 * c.z && isfinite(c.z) ? c.z : 0.0; }
// How much a coloured light counts when some are chosen: the eye sees the noise of
// a blue or a red one well, however dark it is.
float felt(float3 c) { return sqrt(dot(c * c, float3(0.3, 0.5, 0.2))); }
uint2 packHalf4(float3 rgb, float a)
{
    rgb = clamp(rgb, 0.0, 65000.0);
    a = clamp(a, 0.0, 65000.0);
    return uint2(f32tof16(rgb.x) | (f32tof16(rgb.y) << 16), f32tof16(rgb.z) | (f32tof16(a) << 16));
}
float4 unpackHalf4(uint2 v)
{
    return float4(f16tof32(v.x), f16tof32(v.x >> 16), f16tof32(v.y), f16tof32(v.y >> 16));
}
uint packNormal(float3 n)
{
    n /= abs(n.x) + abs(n.y) + abs(n.z);
    float2 e = n.xy;
    if (n.z < 0.0) e = (1.0 - abs(n.yx)) * float2(n.x >= 0.0 ? 1.0 : -1.0, n.y >= 0.0 ? 1.0 : -1.0);
    uint2 q = (uint2)round(saturate(e * 0.5 + 0.5) * 65535.0);
    return q.x | (q.y << 16);
}
float3 unpackNormal(uint v)
{
    float2 e = float2(v & 65535u, v >> 16) / 32767.5 - 1.0;
    float3 n = float3(e, 1.0 - abs(e.x) - abs(e.y));
    float t = saturate(-n.z);
    n.xy += float2(n.x >= 0.0 ? -t : t, n.y >= 0.0 ? -t : t);
    return normalize(n);
}
// A normal as the title keeps it: 12 bits each way.
float3 oct24(uint v)
{
    float2 e = 0.000488400517 * float2(v & 4095u, (v >> 12) & 4095u) - 1.0;
    float z = 1.0 - abs(e.x) - abs(e.y), f = saturate(-z);
    return normalize(float3(e + float2(e.x >= 0.0 ? -f : f, e.y >= 0.0 ? -f : f), z));
}
// Full-sphere octahedral map used for the private sky copy.
float2 octEncode(float3 d)
{
    d /= abs(d.x) + abs(d.y) + abs(d.z);
    float2 e = d.xy;
    if (d.z < 0.0) e = (1.0 - abs(d.yx)) * float2(d.x >= 0.0 ? 1.0 : -1.0, d.y >= 0.0 ? 1.0 : -1.0);
    return e * 0.5 + 0.5;
}
float3 octDecode(float2 uv)
{
    float2 e = uv * 2.0 - 1.0;
    float3 n = float3(e, 1.0 - abs(e.x) - abs(e.y));
    float t = saturate(-n.z);
    n.xy += float2(n.x >= 0.0 ? -t : t, n.y >= 0.0 ? -t : t);
    return normalize(n);
}
struct Camera
{
    float3 x, y, z;   // view ray = x*ndc.x + y*ndc.y + z, times linear depth
    float3 position;  // absolute
    float exposure;
};
