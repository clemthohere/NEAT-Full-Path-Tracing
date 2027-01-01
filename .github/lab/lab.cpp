// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
//
// The path traced light in a small made-up scene, on Microsoft's software card: the programs of shaders/paths as they are, in the order of render/paths/passes.rs
// ("Run::light"), with what the engine would have given them made up here. It says how far our light is from the reference's and how much it trembles.
//   lab.exe PROGRAMS SCENE OUT [key=value ...]       (keys: see "main")
#include <windows.h>
#include <d3d12.h>
#include <dxgi1_6.h>
#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <functional>
#include <initializer_list>
#include <atomic>
#include <map>
#include <mutex>
#include <thread>
#include <string>
#include <vector>
#include "layout.h"
#ifdef AGILITY
extern "C" { __declspec(dllexport) extern const UINT D3D12SDKVersion = AGILITY; }
extern "C" { __declspec(dllexport) extern const char* D3D12SDKPath = ".\\D3D12\\"; }
#endif
using std::string; using std::vector;
typedef uint32_t u32; typedef uint64_t u64;
static void must(HRESULT hr, const char* what) { if (FAILED(hr)) { printf("FAILED %s: %08lx\n", what, (unsigned long)hr); fflush(stdout); ExitProcess(2); } }
#define MUST(x) must(x, #x)
static const char* doing = "start";

// ------------------------------------------------------------- numbers
struct V { float x, y, z; };
static V operator+(V a, V b) { return {a.x + b.x, a.y + b.y, a.z + b.z}; }
static V operator-(V a, V b) { return {a.x - b.x, a.y - b.y, a.z - b.z}; }
static V operator*(V a, float s) { return {a.x * s, a.y * s, a.z * s}; }
static V operator*(V a, V b) { return {a.x * b.x, a.y * b.y, a.z * b.z}; }
static float dot(V a, V b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
static V cross(V a, V b) { return {a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x}; }
static V norm(V a) { return a * (1.0f / sqrtf(dot(a, a))); }
static float lum(V a) { return dot(a, {0.2126f, 0.7152f, 0.0722f}); }
static u32 bits(float f) { u32 u; memcpy(&u, &f, 4); return u; }
static float real(u32 u) { float f; memcpy(&f, &u, 4); return f; }
static u32 half(float f)
{
    u32 b = bits(f), s = (b >> 16) & 0x8000; int e = int((b >> 23) & 255) - 112; u32 m = b & 0x7fffff;
    if (e <= 0) { if (e < -10) return s; m |= 0x800000; return s | (m >> (14 - e)); }
    if (e >= 31) return s | 0x7bff;
    return s | (e << 10) | (m >> 13);
}
static float unhalf(u32 h)
{
    u32 s = (h & 0x8000) << 16, e = (h >> 10) & 31, m = h & 1023;
    if (e == 0) { float f = float(m) / 16777216.0f; return s ? -f : f; }
    return real(s | ((e + 112) << 23) | (m << 13));
}
static float sat(float v) { return std::min(std::max(v, 0.0f), 1.0f); }
static void oct(V n, float& x, float& y)
{
    n = n * (1.0f / (fabsf(n.x) + fabsf(n.y) + fabsf(n.z)));
    x = n.x; y = n.y;
    if (n.z < 0) { x = (1 - fabsf(n.y)) * (n.x >= 0 ? 1.f : -1.f); y = (1 - fabsf(n.x)) * (n.y >= 0 ? 1.f : -1.f); }
}
static V unoct(float u, float v)
{
    float x = u * 2 - 1, y = v * 2 - 1, z = 1 - fabsf(x) - fabsf(y), t = sat(-z);
    x += x >= 0 ? -t : t; y += y >= 0 ? -t : t;
    return norm({x, y, z});
}
static u32 packNormal(V n) { float x, y; oct(n, x, y); return u32(roundf(sat(x * .5f + .5f) * 65535)) | u32(roundf(sat(y * .5f + .5f) * 65535)) << 16; }
static u32 pack9(V c)
{
    c = {std::min(std::max(c.x, 0.f), 65000.f), std::min(std::max(c.y, 0.f), 65000.f), std::min(std::max(c.z, 0.f), 65000.f)};
    float m = std::max(1.52587891e-05f, std::max(c.x, std::max(c.y, c.z)));
    u32 e = (bits(m) + 125845504u) & 2139095040u; float b = real(e);
    return ((e << 4) + 268435456u) | (bits(b + c.z) << 18) | ((bits(b + c.y) & 511u) << 9) | (bits(b + c.x) & 511u);
}

// ------------------------------------------------------------- the scene
enum { SEEN = 1, MET = 2, WATER = 4 }; // in the picture, in the rays' scene; what lets rays through as water does
struct Box { V lo, hi, colour; float rough, mirror; int where; V glow = {0, 0, 0}; };
struct Light { V at, rgb; float size, radius; float shadow = 0, len = 0; V axis = {0, 0, -1}; }; // "shadow": how large it is for that, 0: as it is; "len": of a tube
struct Scene
{
    vector<Box> boxes; vector<Light> lights;
    V eye, look; float fov = 65;
    V sun = {0, 0, 1}, sunny = {0, 0, 0}, high = {0, 0, 0}, low = {0, 0, 0};
    float exposure = 1;
};
static void wallWithHole(Scene& s, float x0, float x1, float y0, float y1, float z0, float z1, float hy0, float hy1, float hz0, float hz1, V c)
{
    s.boxes.push_back({{x0, y0, z0}, {x1, hy0, z1}, c, .8f, 0, 3}); s.boxes.push_back({{x0, hy1, z0}, {x1, y1, z1}, c, .8f, 0, 3});
    s.boxes.push_back({{x0, hy0, z0}, {x1, hy1, hz0}, c, .8f, 0, 3}); s.boxes.push_back({{x0, hy0, hz1}, {x1, hy1, z1}, c, .8f, 0, 3});
}
static Scene sceneOf(const string& name)
{
    Scene s;
    V white = {.62f, .6f, .56f}, red = {.5f, .12f, .08f}, wood = {.3f, .18f, .1f}, green = {.15f, .32f, .14f}, blue = {.1f, .16f, .4f};
    if (name == "room" || name == "evening" || name == "gap" || name == "slit")
    {
        // A room with a window, the sun through it; a glossy floor, a mirror, a bed, a cupboard; a lamp in the evening.
        float t = .2f, lift = name == "gap" ? .012f : name == "slit" ? .04f : 0, wide = name == "slit" ? .02f : t;
        s.boxes.push_back({{-t, -t, -t}, {5 + t, 4 + t, 0}, wood, .22f, .04f, 3});
        s.boxes.push_back({{-t, -t, 2.6f + lift}, {5 + t, 4 + t, 2.6f + t}, white, .9f, 0, name == "gap" ? 2 : 3});
        if (name == "gap") s.boxes.push_back({{-t, -t, 2.6f}, {5 + t, 4 + t, 2.6f + t}, white, .9f, 0, 1});
        s.boxes.push_back({{-t, 0, 0}, {0, 4, 2.6f}, white, .8f, 0, 3});
        s.boxes.push_back({{-t, -t, 0}, {5 + t, 0, 2.6f}, red, .5f, .04f, 3});
        s.boxes.push_back({{-t, 4, 0}, {5 + t, 4 + t, 2.6f}, white, .8f, 0, 3});
        wallWithHole(s, 5, 5 + wide, 0, 4, 0, 2.6f, 1.3f, 2.7f, .95f, 2.1f, white);
        s.boxes.push_back({{2.6f, 2.5f, 0}, {4.4f, 4, .55f}, green, .9f, 0, 3});                  // bed
        s.boxes.push_back({{2.6f, 3.6f, .55f}, {4.3f, 3.95f, .72f}, {.75f, .75f, .72f}, .9f, 0, 3}); // pillow
        s.boxes.push_back({{0, .4f, 0}, {.6f, 1.5f, 2.0f}, wood, .35f, .04f, 3});                 // cupboard
        s.boxes.push_back({{1.6f, 0, .9f}, {2.6f, .03f, 2.0f}, {.02f, .02f, .02f}, .02f, .9f, 3}); // mirror
        s.boxes.push_back({{3.0f, .1f, 0}, {3.5f, .6f, .6f}, blue, .6f, .04f, 3});                // small table
        s.boxes.push_back({{3.18f, .28f, .6f}, {3.3f, .4f, .62f}, {.8f, .7f, .5f}, .3f, .04f, 3});
        s.boxes.push_back({{-60, -60, -.6f}, {80, 60, -.35f}, {.3f, .29f, .27f}, .8f, 0, 3});     // ground
        s.boxes.push_back({{14, -12, -.35f}, {22, 16, 6}, {.55f, .42f, .33f}, .8f, 0, 3});       // the house opposite
        s.eye = {.75f, 3.3f, 1.55f}; s.look = {3.7f, 1.3f, 1.05f}; s.fov = 78;
        s.sun = norm({.62f, .12f, .52f}); s.sunny = {9, 8.2f, 7}; s.high = {.35f, .55f, 1.0f}; s.low = {.8f, .85f, .95f}; s.exposure = .8f;
        if (name == "slit")
        {
            // Under the ceiling the walls leave 4 cm open; what hides that from the room is in the picture alone, and leaves a hair's breadth of it.
            s.boxes.push_back({{4.99f, 0, 2.5f}, {5, 4, 2.615f}, wood, .8f, 0, 1}); s.boxes.push_back({{0, 0, 2.5f}, {5, .01f, 2.615f}, wood, .8f, 0, 1});
            s.eye = {2.2f, 2.6f, 1.5f}; s.look = {5, 1.2f, 2.55f}; s.fov = 34;
        }
        if (name == "evening")
        {
            s.sunny = {0, 0, 0}; s.high = {.004f, .005f, .009f}; s.low = {.01f, .008f, .009f}; s.exposure = 6;
            s.lights.push_back({{3.24f, .34f, .92f}, {60, 38, 18}, .04f, 12});
            s.lights.push_back({{9.0f, 3.0f, 4.2f}, {240, 170, 90}, .08f, 30});
        }
    }
    else if (name == "bath" || name == "bathday" || name == "bathlamp")
    {
        // A bath without a window: its light comes through an open door from the bed room, where the sun falls in. A tub stands behind a curtain, so what is in there
        // has light that came round two or three corners alone, a twentieth to a fiftieth of what the tiles by the door have. ("bathday": the door shows the window.)
        V tile = {.72f, .7f, .66f}, cloth = {.62f, .56f, .48f}, tub = {.8f, .79f, .77f}; float t = .2f, w0 = name == "bathday" ? .1f : 1.6f, w1 = w0 + 1.7f;
        s.boxes.push_back({{-t, -5.4f, -t}, {4.2f, 3 + t, 0}, {.42f, .4f, .37f}, .35f, .04f, 3});     // 0 floor
        s.boxes.push_back({{-t, -5.4f, 2.4f}, {4.2f, 3 + t, 2.6f}, white, .9f, 0, 3});                  // 1 ceiling
        s.boxes.push_back({{-t, 3, 0}, {4.2f, 3 + t, 2.4f}, tile, .25f, .04f, 3});                       // 2 the wall behind the tub
        s.boxes.push_back({{-t, -5.4f, 0}, {0, 3, 2.4f}, tile, .3f, .04f, 3});                           // 3 the wall on the left
        s.boxes.push_back({{2.6f, 0, 0}, {2.8f, 3, 2.4f}, tile, .3f, .04f, 3});                          // 4 the wall on the right
        s.boxes.push_back({{1.0f, -t, 0}, {4.2f, 0, 2.4f}, white, .8f, 0, 3});                           // 5 the wall with the door
        s.boxes.push_back({{0, -t, 0}, {.15f, 0, 2.4f}, white, .8f, 0, 3}); s.boxes.push_back({{.15f, -t, 2.05f}, {1.0f, 0, 2.4f}, white, .8f, 0, 3}); // 6 7
        s.boxes.push_back({{0, 2.2f, 0}, {2.6f, 2.28f, .55f}, tub, .2f, .04f, 3});                       // 8 the tub's front with its rim
        s.boxes.push_back({{0, 2.94f, 0}, {2.6f, 3, .55f}, tub, .2f, .04f, 3});                          // 9 its back
        s.boxes.push_back({{0, 2.28f, 0}, {.06f, 2.94f, .55f}, tub, .2f, .04f, 3}); s.boxes.push_back({{2.5f, 2.28f, 0}, {2.6f, 2.94f, .55f}, tub, .2f, .04f, 3}); // 10 11
        s.boxes.push_back({{.06f, 2.28f, 0}, {2.5f, 2.94f, .12f}, tub, .2f, .04f, 3});                    // 12 its floor
        s.boxes.push_back({{.8f, 2.16f, .3f}, {2.58f, 2.18f, 2.05f}, cloth, .9f, 0, 3});                  // 13 the curtain
        s.boxes.push_back({{0, 2.5f, .75f}, {.16f, 2.56f, .81f}, {.03f, .03f, .03f}, .15f, .9f, 3});      // 14 the spout
        s.boxes.push_back({{2.05f, .5f, 0}, {2.6f, 1.2f, .8f}, white, .3f, .04f, 3});                    // 15 the basin
        s.boxes.push_back({{4.0f, -5.4f, 0}, {4.2f, 0, 2.4f}, white, .8f, 0, 3});                        // 16 the bed room's right wall
        s.boxes.push_back({{0, -5.4f, 0}, {w0, -5.2f, 2.4f}, white, .8f, 0, 3}); s.boxes.push_back({{w1, -5.4f, 0}, {4.0f, -5.2f, 2.4f}, white, .8f, 0, 3}); // 17 18
        s.boxes.push_back({{w0, -5.4f, 0}, {w1, -5.2f, .9f}, white, .8f, 0, 3}); s.boxes.push_back({{w0, -5.4f, 2.1f}, {w1, -5.2f, 2.4f}, white, .8f, 0, 3}); // 19 20
        s.boxes.push_back({{2.2f, -2.4f, 0}, {4.0f, -.5f, .55f}, red, .9f, 0, 3});                        // 21 the bed
        s.boxes.push_back({{-60, -60, -.6f}, {60, 60, -.35f}, {.3f, .29f, .27f}, .8f, 0, 3});            // 22 ground
        s.boxes.push_back({{-14, -26, -.35f}, {18, -18, 7}, {.55f, .42f, .33f}, .8f, 0, 3});              // 23 the house opposite
        s.eye = {.32f, .12f, 1.62f}; s.look = {1.2f, 2.7f, .78f}; s.fov = 74;
        s.sun = norm({.18f, -.72f, .6f}); s.sunny = {9, 8.2f, 7}; s.high = {.35f, .55f, 1.0f}; s.low = {.8f, .85f, .95f}; s.exposure = 6;
        if (name == "bathlamp")
        {
            // By night, with a lamp over the basin.
            s.sunny = {0, 0, 0}; s.high = {.002f, .003f, .006f}; s.low = {.006f, .005f, .006f}; s.exposure = 3;
            s.lights.push_back({{2.3f, .85f, 2.0f}, {40, 30, 20}, .05f, 12});
        }
    }
    else if (name == "neon")
    {
        // A wet street at night, half a kilometre of it: a thin neon frame high on a tower far away, signals, and small signs on both sides that all want ways.
        V dark = {.2f, .2f, .2f};
        s.boxes.push_back({{-60, -40, -.3f}, {760, 40, 0}, {.12f, .12f, .12f}, .34f, .04f, 3});
        s.boxes.push_back({{-60, 9, 0}, {330, 30, 14}, dark, .8f, 0, 3}); s.boxes.push_back({{-60, -30, 0}, {330, -9, 11}, dark, .8f, 0, 3});
        s.boxes.push_back({{560, -30, 0}, {590, -2, 160}, dark, .8f, 0, 3});
        auto lit = [&](V lo, V hi, V glow) { s.boxes.push_back({lo, hi, {.1f, .1f, .1f}, .8f, 0, 3, glow}); };
        V neon = {320, 20, 380}, hand = {90, 4, 2}, green = {4, 70, 30};
        lit({559.9f, -9.0f, 88}, {559.95f, -8.95f, 95}, neon); lit({559.9f, -5.0f, 89}, {559.95f, -4.95f, 95}, neon);
        lit({559.9f, -9.0f, 95}, {559.95f, -4.95f, 95.05f}, neon); lit({559.9f, -9.0f, 88}, {559.95f, -4.95f, 88.05f}, neon);
        lit({58, 6.0f, 2.6f}, {58.1f, 6.25f, 2.85f}, hand); lit({58, -6.4f, 2.6f}, {58.1f, -6.15f, 2.85f}, hand); lit({66, -1.0f, 5.2f}, {66.1f, -.75f, 5.45f}, green);
        for (int i = 0; i < 24; i++)
        {
            float x = 12 + i * 12.5f, z = 3 + (i * 7 % 5) * .9f, side = i & 1 ? 8.97f : -8.99f; V c = i % 3 == 0 ? V{9, 5, 2} : i % 3 == 1 ? V{2, 6, 9} : V{8, 2, 5};
            lit({x, side, z}, {x + 1.2f, side + .02f, z + .5f}, c);
        }
        s.eye = {6, -1.5f, 2.6f}; s.look = {80, -1.5f, 3.2f}; s.fov = 62; s.high = {1e-5f, 1e-5f, 1e-5f}; s.low = {1e-5f, 1e-5f, 1e-5f}; s.exposure = 2;
    }
    else if (name.rfind("cars", 0) == 0)
    {
        // Two cars that come down a wet road at night, and nothing else: "cars1" as bright as in "avenue", "cars100" a hundred times.
        const float by = std::stof(name.substr(4)); V dark = {.2f, .2f, .2f};
        s.boxes.push_back({{-60, -60, -.3f}, {900, 60, 0}, {.12f, .12f, .12f}, .34f, .04f, 3});
        s.boxes.push_back({{-60, 16, 0}, {900, 40, 14}, dark, .8f, 0, 3}); s.boxes.push_back({{-60, -40, 0}, {900, -16, 11}, dark, .8f, 0, 3});
        auto lit = [&](V lo, V hi, V glow) { s.boxes.push_back({lo, hi, {.1f, .1f, .1f}, .8f, 0, 3, glow}); };
        for (int i = 0; i < 2; i++) { float x = 26 + i * 4.f, y = -1.f + i * 5.2f, g = i ? .4f * by : by; for (int j = 0; j < 2; j++) lit({x, y + j * 1.3f, .62f}, {x + .05f, y + j * 1.3f + .16f, .74f}, {150 * g, 145 * g, 130 * g}); }
        for (int i = 0; i < 6; i++) { float x = 24 + i * 15.f, y = i & 1 ? 11.f : -11.2f; lit({x, y, 8}, {x + .5f, y + .22f, 8.08f}, {120, 108, 90}); }
        s.eye = {6, -1.5f, 1.6f}; s.look = {80, -1.5f, -2.5f}; s.fov = 62; s.high = {1e-5f, 1e-5f, 1e-5f}; s.low = {1e-5f, 1e-5f, 1e-5f}; s.exposure = .3f;
    }
    else if (name == "avenue")
    {
        // A wet avenue at night as a town has them: a hundred small bright lamps down the road, far more than a tile of the picture keeps by name.
        V dark = {.2f, .2f, .2f};
        s.boxes.push_back({{-60, -60, -.3f}, {900, 60, 0}, {.12f, .12f, .12f}, .34f, .04f, 3});
        s.boxes.push_back({{-60, 16, 0}, {900, 40, 14}, dark, .8f, 0, 3}); s.boxes.push_back({{-60, -40, 0}, {900, -16, 11}, dark, .8f, 0, 3});
        auto lit = [&](V lo, V hi, V glow) { s.boxes.push_back({lo, hi, {.1f, .1f, .1f}, .8f, 0, 3, glow}); };
        V white = {120, 108, 90}, red = {138, 6, 3}, green = {5, 120, 60}, amber = {130, 80, 10};
        for (int i = 0; i < 32; i++) { float x = 24 + (i / 2) * 30.f + (i & 1) * 9, y = i & 1 ? 11.f : -11.2f; lit({x, y, 8}, {x + .5f, y + .22f, 8.08f}, white); }
        for (int j = 0; j < 4; j++) for (int i = 0; i < 6; i++)
        {
            float x = 46 + j * 95.f + (i & 1) * .3f, y = -8.f + i * 3.1f, z = i % 3 == 1 ? 5.6f : 3.1f;
            lit({x, y, z}, {x + .06f, y + .2f, z + .2f}, j == 0 ? (i == 2 || i == 3 ? green : red) : (i + j) % 3 == 0 ? red : (i + j) % 3 == 1 ? green : amber);
        }
        for (int i = 0; i < 6; i++) { float x = 70 + i * 28.f, y = -3.f - (i & 1) * 3.2f; lit({x, y, .62f}, {x + .05f, y + .16f, .74f}, {150, 145, 130}); lit({x, y + 1.3f, .62f}, {x + .05f, y + 1.46f, .74f}, {150, 145, 130}); }
        for (int i = 0; i < 24; i++) { float x = 12 + i * 12.5f, z = 3 + (i * 7 % 5) * .9f, side = i & 1 ? 15.97f : -15.99f; V c = i % 3 == 0 ? V{9, 5, 2} : i % 3 == 1 ? V{2, 6, 9} : V{8, 2, 5}; lit({x, side, z}, {x + 1.2f, side + .02f, z + .5f}, c); }
        s.eye = {6, -1.5f, 3.9f}; s.look = {80, -1.5f, -.4f}; s.fov = 62; s.high = {1e-5f, 1e-5f, 1e-5f}; s.low = {1e-5f, 1e-5f, 1e-5f}; s.exposure = .3f;
    }
    else if (name == "shelf")
    {
        // A kitchen by night: a tube under a shelf, steel behind it, small things on a table; and a lamp under the ceiling that is large for its brightness and small for its shadows.
        const V wall = {.6f, .57f, .52f};
        s.boxes.push_back({{-3, -3, -.1f}, {3, 3, 0}, {.4f, .3f, .2f}, .7f, 0, 3});
        s.boxes.push_back({{-3, -3, 2.6f}, {3, 3, 2.7f}, wall, .9f, 0, 3});
        s.boxes.push_back({{-3, 3, 0}, {3, 3.1f, 2.6f}, wall, .9f, 0, 3}); s.boxes.push_back({{-3, -3.1f, 0}, {3, -3, 2.6f}, wall, .9f, 0, 3});
        s.boxes.push_back({{-3.1f, -3, 0}, {-3, 3, 2.6f}, wall, .9f, 0, 3}); s.boxes.push_back({{3, -3, 0}, {3.1f, 3, 2.6f}, wall, .9f, 0, 3});
        s.boxes.push_back({{-1.2f, 1.6f, .72f}, {1.2f, 2.6f, .76f}, {.55f, .5f, .45f}, .6f, 0, 3});
        for (float x : {-1.15f, 1.1f}) for (float y : {1.65f, 2.5f}) s.boxes.push_back({{x, y, 0}, {x + .05f, y + .05f, .72f}, {.2f, .2f, .2f}, .5f, 0, 3});
        s.boxes.push_back({{-.62f, 1.95f, .76f}, {-.53f, 2.04f, .87f}, {.7f, .2f, .15f}, .4f, 0, 3}); // a cup, a tool, a tin
        s.boxes.push_back({{-.15f, 1.9f, .76f}, {.25f, 1.935f, .782f}, {.15f, .25f, .5f}, .4f, 0, 3});
        s.boxes.push_back({{.6f, 2.05f, .76f}, {.78f, 2.2f, .96f}, {.3f, .45f, .25f}, .5f, 0, 3});
        s.boxes.push_back({{-1.2f, 2.97f, .95f}, {1.2f, 3, 1.5f}, {.7f, .7f, .72f}, .3f, 1, 3}); // steel
        s.boxes.push_back({{-1, 2.6f, 1.78f}, {1, 3, 1.82f}, {.5f, .4f, .3f}, .7f, 0, 3});
        s.eye = {.1f, .2f, 1.55f}; s.look = {0, 2.6f, 1.0f}; s.fov = 62;
        s.sunny = {0, 0, 0}; s.high = {.002f, .003f, .006f}; s.low = {.006f, .005f, .006f}; s.exposure = 2;
        s.lights.push_back({{0, 2.85f, 1.7f}, {3, 3.2f, 3.6f}, .02f, 10, .02f, 1.6f, {1, 0, 0}});
        s.lights.push_back({{-.9f, .9f, 2.3f}, {60, 45, 30}, .4f, 15, .02f});
    }
    else if (name == "bay")
    {
        // A quay by day, and a wall that mirrors the water before it. (The picture sees the wall alone.)
        s.boxes.push_back({{-20, -60, -12}, {3, 60, 0}, {.35f, .34f, .32f}, .85f, 0, 3});
        s.boxes.push_back({{-4.3f, -5, 0}, {-4, 5, 4}, {.02f, .02f, .02f}, .03f, .9f, 3});
        s.boxes.push_back({{3, -60, -12}, {260, 60, -9}, {.3f, .22f, .12f}, .8f, 0, 3});
        s.boxes.push_back({{3, -400, -1.2f}, {900, 400, -1}, {.5f, .5f, .5f}, .8f, 0, MET | WATER});
        s.boxes.push_back({{50, -14, -9}, {60, 4, 18}, {.55f, .3f, .2f}, .8f, 0, 3});
        s.eye = {1.5f, .4f, 1.7f}; s.look = {-4, .1f, 1.3f}; s.fov = 70;
        s.sun = norm({-.35f, .5f, .55f}); s.sunny = {9, 8.4f, 7.4f}; s.high = {.3f, .5f, .95f}; s.low = {.75f, .85f, 1.0f}; s.exposure = .3f;
    }
    else // "street": outside by day, or by night with wet ground
    {
        bool night = name == "night" || name == "police";
        s.boxes.push_back({{-80, -80, -.3f}, {80, 80, 0}, {.12f, .12f, .12f}, night ? .16f : .85f, night ? .04f : 0.f, 3});
        s.boxes.push_back({{-80, 4, 0}, {80, 7, .14f}, {.35f, .34f, .32f}, night ? .3f : .85f, night ? .04f : 0.f, 3});
        s.boxes.push_back({{-20, 7, 0}, {2, 18, 7}, {.55f, .4f, .3f}, .8f, 0, 3});
        s.boxes.push_back({{5, 7, 0}, {24, 18, 5}, {.6f, .58f, .52f}, .8f, 0, 3});
        s.boxes.push_back({{-20, -16, 0}, {24, -8, 6}, {.4f, .18f, .13f}, .8f, 0, 3});
        s.boxes.push_back({{-2.5f, 6.2f, 2.6f}, {1.5f, 7, 2.72f}, green, .8f, 0, 3});            // awning
        s.boxes.push_back({{6, 1.4f, .3f}, {10.2f, 3.2f, 1.0f}, blue, .2f, .05f, 3});            // a car
        s.boxes.push_back({{7, 1.5f, 1.0f}, {9.2f, 3.1f, 1.5f}, {.05f, .05f, .05f}, .1f, .05f, 3});
        for (float x : {6.3f, 9.2f}) for (float y : {1.42f, 3.0f}) s.boxes.push_back({{x, y, 0}, {x + .65f, y + .18f, .65f}, {.03f, .03f, .03f}, .8f, 0, 3});
        s.boxes.push_back({{3.4f, 4.4f, .14f}, {3.55f, 4.55f, 4.2f}, {.2f, .2f, .2f}, .5f, .04f, 3}); // lamp post
        s.boxes.push_back({{1.5f, 6.0f, .14f}, {2.1f, 6.6f, 1.2f}, {.2f, .3f, .25f}, .6f, .04f, 3});  // bin
        s.eye = {-3.5f, -1.5f, 1.65f}; s.look = {5, 4.2f, 1.3f}; s.fov = 70;
        s.sun = norm({-.45f, -.55f, .62f}); s.sunny = {9, 8.4f, 7.4f}; s.high = {.3f, .5f, .95f}; s.low = {.75f, .85f, 1.0f}; s.exposure = .3f;
        if (night)
        {
            s.sunny = {0, 0, 0}; s.high = {.002f, .003f, .006f}; s.low = {.006f, .005f, .006f}; s.exposure = 5;
            s.lights.push_back({{3.48f, 3.9f, 4.1f}, {900, 520, 200}, .1f, 40});
            s.lights.push_back({{-.5f, 6.6f, 2.4f}, {120, 130, 150}, .05f, 15});
            s.lights.push_back({{16, 6.0f, 3.6f}, {500, 460, 400}, .1f, 40});
            s.lights.push_back({{6.0f, 2.3f, .7f}, {300, 280, 240}, .06f, 25});
            if (name == "police") s.lights.push_back({{3.6f, 13.f, 1.4f}, {60, 120, 4000}, .06f, 60}); // in the lane between two houses
        }
    }
    return s;
}
struct Seen { int box = -1; float t = 1e30f; V n = {0, 0, 0}; };
static Seen cast(const Scene& s, V o, V d, int whom, float from = 0)
{
    Seen best;
    for (size_t i = 0; i < s.boxes.size(); i++)
    {
        const Box& b = s.boxes[i];
        if (!(b.where & whom)) continue;
        float t0 = -1e30f, t1 = 1e30f; int axis = 0;
        const float *lo = &b.lo.x, *hi = &b.hi.x, *p = &o.x, *w = &d.x; bool out = false;
        for (int k = 0; k < 3; k++)
        {
            if (fabsf(w[k]) < 1e-12f) { if (p[k] < lo[k] || p[k] > hi[k]) out = true; continue; }
            float a = (lo[k] - p[k]) / w[k], c = (hi[k] - p[k]) / w[k]; if (a > c) std::swap(a, c);
            if (a > t0) { t0 = a; axis = k; } t1 = std::min(t1, c);
        }
        if (out || t0 > t1 || t0 <= from || t0 >= best.t) continue;
        best.box = int(i); best.t = t0; float n[3] = {0, 0, 0}; n[axis] = w[axis] > 0 ? -1.f : 1.f; best.n = {n[0], n[1], n[2]};
    }
    return best;
}

// ------------------------------------------------------------- the card
static ID3D12Device5* dev; static ID3D12CommandQueue* queue; static ID3D12CommandAllocator* pool_; static ID3D12GraphicsCommandList4* list; static ID3D12Fence* fence; static u64 fenced;
static ID3D12Resource* buffer(u64 bytes, D3D12_HEAP_TYPE heap, D3D12_RESOURCE_FLAGS flags = D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATES state = D3D12_RESOURCE_STATE_COMMON)
{
    D3D12_HEAP_PROPERTIES h = {}; h.Type = heap;
    D3D12_RESOURCE_DESC d = {}; d.Dimension = D3D12_RESOURCE_DIMENSION_BUFFER; d.Width = bytes; d.Height = 1; d.DepthOrArraySize = 1; d.MipLevels = 1; d.SampleDesc.Count = 1; d.Layout = D3D12_TEXTURE_LAYOUT_ROW_MAJOR; d.Flags = flags;
    if (heap == D3D12_HEAP_TYPE_UPLOAD) state = D3D12_RESOURCE_STATE_GENERIC_READ;
    if (heap == D3D12_HEAP_TYPE_READBACK) state = D3D12_RESOURCE_STATE_COPY_DEST;
    ID3D12Resource* r = nullptr; MUST(dev->CreateCommittedResource(&h, D3D12_HEAP_FLAG_NONE, &d, state, nullptr, IID_PPV_ARGS(&r))); return r;
}
static ID3D12Resource* own(u64 bytes) { return buffer(bytes, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS); }
static ID3D12Resource* filled(const void* p, u64 bytes) { ID3D12Resource* r = buffer(std::max<u64>(bytes, 256), D3D12_HEAP_TYPE_UPLOAD); void* m; MUST(r->Map(0, nullptr, &m)); memcpy(m, p, bytes); r->Unmap(0, nullptr); return r; }
static void begin() { MUST(pool_->Reset()); MUST(list->Reset(pool_, nullptr)); }
static void run()
{
    MUST(list->Close()); ID3D12CommandList* l = list; queue->ExecuteCommandLists(1, &l); MUST(queue->Signal(fence, ++fenced));
    HANDLE e = CreateEventA(nullptr, FALSE, FALSE, nullptr); fence->SetEventOnCompletion(fenced, e); WaitForSingleObject(e, INFINITE); CloseHandle(e);
    must(dev->GetDeviceRemovedReason(), "the card is there");
}
static void done() { D3D12_RESOURCE_BARRIER b = {}; b.Type = D3D12_RESOURCE_BARRIER_TYPE_UAV; list->ResourceBarrier(1, &b); }
static void turn(ID3D12Resource* r, D3D12_RESOURCE_STATES from, D3D12_RESOURCE_STATES to) { D3D12_RESOURCE_BARRIER b = {}; b.Type = D3D12_RESOURCE_BARRIER_TYPE_TRANSITION; b.Transition = {r, D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES, from, to}; list->ResourceBarrier(1, &b); }
static vector<char> file(const string& path) { FILE* f = fopen(path.c_str(), "rb"); if (!f) { printf("FAILED no %s\n", path.c_str()); ExitProcess(2); } vector<char> v; char b[65536]; size_t n; while ((n = fread(b, 1, sizeof b, f)) > 0) v.insert(v.end(), b, b + n); fclose(f); return v; }

static ID3D12Resource* structure(const D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS& in)
{
    D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO info = {}; dev->GetRaytracingAccelerationStructurePrebuildInfo(&in, &info);
    ID3D12Resource* to = buffer(info.ResultDataMaxSizeInBytes, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_RAYTRACING_ACCELERATION_STRUCTURE);
    ID3D12Resource* scratch = own(std::max<u64>(info.ScratchDataSizeInBytes, 256));
    D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC d = {}; d.Inputs = in; d.DestAccelerationStructureData = to->GetGPUVirtualAddress(); d.ScratchAccelerationStructureData = scratch->GetGPUVirtualAddress();
    begin(); list->BuildRaytracingAccelerationStructure(&d, 0, nullptr); done(); run(); scratch->Release();
    return to;
}

int main(int argc, char** argv)
{
    setvbuf(stdout, nullptr, _IONBF, 0);
    SetUnhandledExceptionFilter([](EXCEPTION_POINTERS* e) -> LONG {
        HMODULE m = nullptr; char n[MAX_PATH] = ""; GetModuleHandleExA(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, (LPCSTR)e->ExceptionRecord->ExceptionAddress, &m); GetModuleFileNameA(m, n, MAX_PATH);
        printf("CRASH %08lx at %s+%llx, during %s\n", (unsigned long)e->ExceptionRecord->ExceptionCode, n, (unsigned long long)((char*)e->ExceptionRecord->ExceptionAddress - (char*)m), doing); ExitProcess(3); });
    if (argc < 4) return 1;
    string programs = argv[1], which = argv[2], out = argv[3];
    std::map<string, string> keys = {{"w", "320"}, {"h", "180"}, {"warm", "40"}, {"frames", "48"}, {"truth", "128"}, {"off", ""}, {"on", ""}, {"picture", "clean"}, {"bounces", "6"}, {"samples", "1"}, {"picks", "1"}, {"cells", "48"}, {"jitter", "0"}, {"flies", "0"}, {"from", "-20,0,0"}};
    for (int i = 4; i < argc; i++) { string a = argv[i]; size_t e = a.find('='); if (e != string::npos) keys[a.substr(0, e)] = a.substr(e + 1); }
    auto num = [&](const char* k) { return u32(atoi(keys[k].c_str())); };
    const u32 W = num("w"), H = num("h"), N = W * H;
    const std::map<string, u32> parts = {{"misty", 1}, {"half", 2}, {"shown", 8}, {"signs", 64}, {"glossy", 128}, {"glints", 1u << 13}, {"light", 1u << 15}, {"cover", 1u << 21}, {"through", 1u << 24}, {"alike", 1u << 27}, {"glitter", 1u << 29}, {"wet", 1u << 30}, {"rests", 1u << 23}};
    u32 tune = 1 | 8 | 64 | 128 | 16u << 8 | 1u << 13 | 1u << 15 | 1u << 27 | 1u << 29 | 1u << 30 | 1u << 23;
    for (auto& p : parts) { if (("," + keys["off"] + ",").find("," + p.first + ",") != string::npos) tune &= ~p.second; if (("," + keys["on"] + ",").find("," + p.first + ",") != string::npos) tune |= p.second; }

    IDXGIFactory4* factory; MUST(CreateDXGIFactory2(0, IID_PPV_ARGS(&factory)));
    IDXGIAdapter1* card; MUST(factory->EnumWarpAdapter(IID_PPV_ARGS(&card)));
    if (keys.count("debug")) { ID3D12Debug* g; if (SUCCEEDED(D3D12GetDebugInterface(IID_PPV_ARGS(&g)))) g->EnableDebugLayer(); }
    MUST(D3D12CreateDevice(card, D3D_FEATURE_LEVEL_12_1, IID_PPV_ARGS(&dev)));
    D3D12_COMMAND_QUEUE_DESC qd = {}; qd.Flags = D3D12_COMMAND_QUEUE_FLAG_DISABLE_GPU_TIMEOUT; MUST(dev->CreateCommandQueue(&qd, IID_PPV_ARGS(&queue)));
    MUST(dev->CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT, IID_PPV_ARGS(&pool_))); MUST(dev->CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, pool_, nullptr, IID_PPV_ARGS(&list))); MUST(list->Close());
    MUST(dev->CreateFence(0, D3D12_FENCE_FLAG_NONE, IID_PPV_ARGS(&fence)));

    // The programs.
    vector<char> first = file(programs + "/settings.dxil");
    ID3D12RootSignature* root; MUST(dev->CreateRootSignature(0, first.data(), first.size(), IID_PPV_ARGS(&root)));
    std::map<string, ID3D12PipelineState*> states;
    u64 t0 = GetTickCount64();
    // (A log that is only there when all is over has to say what it hangs at.)
    if (keys.count("limit")) std::thread([&]() { Sleep(num("limit") * 1000); printf("\nLIMIT, during %s\n", doing); ExitProcess(4); }).detach();
    std::mutex mine;
    auto program = [&](const char* n) {
        vector<char> code = file(programs + "/" + n + ".dxil"), had; string kept = programs + "/" + n + ".made";
        D3D12_COMPUTE_PIPELINE_STATE_DESC d = {}; d.pRootSignature = root; d.CS = {code.data(), code.size()};
        if (FILE* f = fopen(kept.c_str(), "rb")) { fclose(f); had = file(kept); d.CachedPSO = {had.data(), had.size()}; }
        doing = n; u64 b = GetTickCount64(); ID3D12PipelineState* made = nullptr;
        HRESULT hr = dev->CreateComputePipelineState(&d, IID_PPV_ARGS(&made));
        if (FAILED(hr) && had.size()) { printf("%s: what was kept does not do, %08lx\n", n, (unsigned long)hr); d.CachedPSO = {}; hr = dev->CreateComputePipelineState(&d, IID_PPV_ARGS(&made)); had.clear(); }
        must(hr, n);
        ID3DBlob* blob = nullptr; if (had.empty() && SUCCEEDED(made->GetCachedBlob(&blob)) && blob) { FILE* f = fopen(kept.c_str(), "wb"); fwrite(blob->GetBufferPointer(), 1, blob->GetBufferSize(), f); fclose(f); }
        std::lock_guard<std::mutex> l(mine); states[n] = made;
        if (GetTickCount64() - b > 2000) printf("%s took %.1f s, %zu bytes kept\n", n, (GetTickCount64() - b) / 1000.0, blob ? blob->GetBufferSize() : 0);
    };
    auto there = [&](const string& programs, const char* n) { FILE* f = fopen((programs + "/" + n + ".dxil").c_str(), "rb"); if (f) fclose(f); else printf("no %s\n", n); return f != nullptr; };
    {
        // (The long ones first, four at a time.)
        static const char* names[] = {"truth", "goOn", "shadeHeavy", "shade", "mix", "settle", "aim", "leafSun", "look", "ways", "shoot", "choose", "signsNear", "starts", "signs", "cellsSettle", "cellsAim", "hints", "cellsFind", "grid", "lent", "evenFind", "even", "settings", "ready", "tally", "tallyMore", "lampsGive", "glitterGive", "settleGleam", "tellFacts"};
        std::atomic<size_t> next_ = keys.count("only") ? 0 : 1; vector<std::thread> crew;
        for (int k = 0; k < 4; k++) crew.emplace_back([&]() { for (size_t i; (i = next_++) < sizeof(names) / sizeof(names[0]);) if (there(programs, names[i])) program(names[i]); });
        for (auto& c : crew) c.join();
    }
    if (keys.count("only")) { printf("all programs %.1f s\n", (GetTickCount64() - t0) / 1000.0); ExitProcess(0); }
    printf("programs: %.1f s\n", (GetTickCount64() - t0) / 1000.0);
    D3D12_INDIRECT_ARGUMENT_DESC arg = {}; arg.Type = D3D12_INDIRECT_ARGUMENT_TYPE_DISPATCH; D3D12_COMMAND_SIGNATURE_DESC sd = {}; sd.ByteStride = 12; sd.NumArgumentDescs = 1; sd.pArgumentDescs = &arg;
    ID3D12CommandSignature* indirect; MUST(dev->CreateCommandSignature(&sd, nullptr, IID_PPV_ARGS(&indirect)));

    doing = "scene";
    // The scene: a structure for each box, in the camera's place.
    Scene s = sceneOf(which); float lift = keys.count("lift") ? float(atof(keys["lift"].c_str())) : 0.f; // (so much higher the floor lies in the rays' scene, but for the reference)
    if (keys.count("low")) for (Box& b : s.boxes) if (b.lo.x < -50) { b.lo.z -= num("low"); b.hi.z -= num("low"); } // (the ground outside so much lower)
    if (keys.count("rough")) s.boxes[0].rough = float(atof(keys["rough"].c_str()));
    // (All black but what glows: the ground mirrors that alone then, which is what is worked out for it.)
    if (keys.count("dark")) for (Box& b : s.boxes) if (!(lum(b.glow) > 0)) b.colour = {0, 0, 0};
    V fwd = norm(s.look - s.eye), right = norm(cross(fwd, {0, 0, 1})), up = cross(right, fwd);
    float tanx = tanf(s.fov * .5f * 3.14159265f / 180), tany = tanx * float(H) / float(W);
    vector<D3D12_RAYTRACING_INSTANCE_DESC> things; vector<u32> pool, offsets, records;
    vector<ID3D12Resource*> kept;
    for (size_t i = 0; i < s.boxes.size(); i++)
    {
        const Box& b = s.boxes[i];
        vector<V> at; vector<u32> facing;
        for (int k = 0; k < 3; k++) for (int side = 0; side < 2; side++)
        {
            const float *lo = &b.lo.x, *hi = &b.hi.x; float c[4][3], n[3] = {0, 0, 0}; n[k] = side ? 1.f : -1.f;
            int u = (k + 1) % 3, v = (k + 2) % 3;
            for (int q = 0; q < 4; q++) { c[q][k] = side ? hi[k] : lo[k]; c[q][u] = (q & 1) ? hi[u] : lo[u]; c[q][v] = (q & 2) ? hi[v] : lo[v]; }
            V p[4]; for (int q = 0; q < 4; q++) p[q] = {c[q][0], c[q][1], c[q][2]};
            V m = {n[0], n[1], n[2]};
            for (auto tri : {std::initializer_list<int>{0, 1, 2}, std::initializer_list<int>{1, 3, 2}})
            {
                const int* j = tri.begin(); V x = p[j[0]], y = p[j[1]], z = p[j[2]];
                if (dot(cross(y - x, z - x), m) < 0) std::swap(y, z);
                at.push_back(x); at.push_back(y); at.push_back(z);
                float ox, oy; oct(m, ox, oy); facing.push_back(u32(uint16_t(int16_t(roundf(ox * 32767)))) | u32(uint16_t(int16_t(roundf(oy * 32767)))) << 16);
            }
        }
        if (b.where & MET)
        {
            ID3D12Resource* corners = filled(at.data(), at.size() * 12);
            D3D12_RAYTRACING_GEOMETRY_DESC g = {}; g.Type = D3D12_RAYTRACING_GEOMETRY_TYPE_TRIANGLES; g.Flags = b.where & WATER ? D3D12_RAYTRACING_GEOMETRY_FLAG_NONE : D3D12_RAYTRACING_GEOMETRY_FLAG_OPAQUE;
            g.Triangles.VertexFormat = DXGI_FORMAT_R32G32B32_FLOAT; g.Triangles.VertexCount = UINT(at.size()); g.Triangles.VertexBuffer = {corners->GetGPUVirtualAddress(), 12};
            D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS in = {}; in.Type = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_BOTTOM_LEVEL; in.Flags = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_PREFER_FAST_TRACE; in.NumDescs = 1; in.DescsLayout = D3D12_ELEMENTS_LAYOUT_ARRAY; in.pGeometryDescs = &g;
            ID3D12Resource* body = structure(in); kept.push_back(body);
            D3D12_RAYTRACING_INSTANCE_DESC t = {}; t.Transform[0][0] = t.Transform[1][1] = t.Transform[2][2] = 1; t.Transform[0][3] = -s.eye.x; t.Transform[1][3] = -s.eye.y; t.Transform[2][3] = -s.eye.z + (i ? 0 : lift);
            t.InstanceID = UINT(i << 10); t.InstanceMask = 255; t.InstanceContributionToHitGroupIndex = UINT(i); t.AccelerationStructure = body->GetGPUVirtualAddress();
            things.push_back(t); offsets.push_back(u32(pool.size() * 4));
        }
        pool.push_back(1); pool.push_back(0); pool.push_back(u32(facing.size())); pool.insert(pool.end(), facing.begin(), facing.end());
        // Its record: a plain thing (family 0) of one colour, a picture of one pixel.
        u32 r[29] = {}; r[0] = (lum(b.glow) > 0 ? 158u : keys.count("cloth") && i == num("cloth") ? 157u : 5u) << 22 | (b.where & WATER ? 512u : 0u); // ("cloth": the number of the thing that lets light through)
        r[7] = bits(b.glow.x); r[8] = bits(b.glow.y); r[9] = bits(b.glow.z); r[13] = 200 + u32(i); r[17] = bits(1); r[18] = bits(1); records.insert(records.end(), r, r + 29);
    }
    records.resize(records.size() + 29 * 32); // (some programs look at the first few whatever there is)
    ID3D12Resource* named = filled(things.data(), things.size() * sizeof(D3D12_RAYTRACING_INSTANCE_DESC));
    D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS tin = {}; tin.Type = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_TOP_LEVEL; tin.Flags = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_PREFER_FAST_TRACE; tin.NumDescs = UINT(things.size()); tin.DescsLayout = D3D12_ELEMENTS_LAYOUT_ARRAY; tin.InstanceDescs = named->GetGPUVirtualAddress();
    ID3D12Resource* scene = structure(tin);
    // (The camera moves on: everything stands somewhere else for it.)
    ID3D12Resource* again = nullptr;
    auto placed = [&]() {
        if (!again) { D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO info = {}; dev->GetRaytracingAccelerationStructurePrebuildInfo(&tin, &info); again = own(std::max<u64>(info.ScratchDataSizeInBytes, 256)); }
        for (auto& t : things) { t.Transform[0][3] = -s.eye.x; t.Transform[1][3] = -s.eye.y; t.Transform[2][3] = -s.eye.z + (t.InstanceID >> 10 ? 0 : lift); }
        void* m; MUST(named->Map(0, nullptr, &m)); memcpy(m, things.data(), things.size() * sizeof(D3D12_RAYTRACING_INSTANCE_DESC)); named->Unmap(0, nullptr);
        D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC d = {}; d.Inputs = tin; d.DestAccelerationStructureData = scene->GetGPUVirtualAddress(); d.ScratchAccelerationStructureData = again->GetGPUVirtualAddress();
        begin(); list->BuildRaytracingAccelerationStructure(&d, 0, nullptr); done(); run();
    };
    auto given = [&](const void* p, u64 bytes) { ID3D12Resource *from = filled(p, bytes), *to = own(std::max<u64>(bytes, 256)); begin(); list->CopyBufferRegion(to, 0, from, 0, bytes); run(); from->Release(); return to; };
    ID3D12Resource *poolBuf = given(pool.data(), pool.size() * 4), *offsetBuf = given(offsets.data(), offsets.size() * 4), *recordBuf = given(records.data(), records.size() * 4);

    doing = "views";
    // The views, and what each of them is.
    const u32 SLOTS = 1000000; vector<u32> kinds(SLOTS, 0);
    D3D12_DESCRIPTOR_HEAP_DESC hd = {}; hd.Type = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV; hd.NumDescriptors = SLOTS; hd.Flags = D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE;
    ID3D12DescriptorHeap* heap; MUST(dev->CreateDescriptorHeap(&hd, IID_PPV_ARGS(&heap)));
    u32 step = dev->GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
    auto slot = [&](u32 i) { D3D12_CPU_DESCRIPTOR_HANDLE h = heap->GetCPUDescriptorHandleForHeapStart(); h.ptr += SIZE_T(i) * step; return h; };
    auto raw = [&](u32 i, ID3D12Resource* r, u64 bytes) { D3D12_SHADER_RESOURCE_VIEW_DESC v = {}; v.Format = DXGI_FORMAT_R32_TYPELESS; v.ViewDimension = D3D12_SRV_DIMENSION_BUFFER; v.Shader4ComponentMapping = D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING; v.Buffer.NumElements = UINT(bytes / 4); v.Buffer.Flags = D3D12_BUFFER_SRV_FLAG_RAW; dev->CreateShaderResourceView(r, &v, slot(i)); };
    D3D12_SHADER_RESOURCE_VIEW_DESC none = {}; none.Format = DXGI_FORMAT_R8G8B8A8_UNORM; none.ViewDimension = D3D12_SRV_DIMENSION_TEXTURE2D; none.Shader4ComponentMapping = D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING; none.Texture2D.MipLevels = 1;
    for (u32 i = 0; i < 1024; i++) dev->CreateShaderResourceView(nullptr, &none, slot(i));
    for (u32 i = 606780; i < 606783; i++) dev->CreateShaderResourceView(nullptr, &none, slot(i));
    for (u32 i = 606783; i < 606800; i++) raw(i, nullptr, 256);
    const u32 RECORDS = 100; raw(RECORDS, recordBuf, records.size() * 4); kinds[RECORDS] = 1u << 8;
    for (size_t i = 0; i < s.boxes.size(); i++)
    {
        D3D12_HEAP_PROPERTIES h = {}; h.Type = D3D12_HEAP_TYPE_DEFAULT; D3D12_RESOURCE_DESC d = {}; d.Dimension = D3D12_RESOURCE_DIMENSION_TEXTURE2D; d.Width = d.Height = 1; d.DepthOrArraySize = 1; d.MipLevels = 1; d.Format = DXGI_FORMAT_R32G32B32A32_FLOAT; d.SampleDesc.Count = 1;
        ID3D12Resource* t; MUST(dev->CreateCommittedResource(&h, D3D12_HEAP_FLAG_NONE, &d, D3D12_RESOURCE_STATE_COPY_DEST, nullptr, IID_PPV_ARGS(&t)));
        float px[4] = {s.boxes[i].colour.x, s.boxes[i].colour.y, s.boxes[i].colour.z, 1}; ID3D12Resource* from = filled(px, 16);
        D3D12_TEXTURE_COPY_LOCATION a = {}, b = {}; a.pResource = t; a.Type = D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX; b.pResource = from; b.Type = D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT; b.PlacedFootprint.Footprint = {DXGI_FORMAT_R32G32B32A32_FLOAT, 1, 1, 1, 256};
        begin(); list->CopyTextureRegion(&a, 0, 0, 0, &b, nullptr); turn(t, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE); run();
        D3D12_SHADER_RESOURCE_VIEW_DESC v = none; v.Format = DXGI_FORMAT_R32G32B32A32_FLOAT; dev->CreateShaderResourceView(t, &v, slot(200 + u32(i))); kinds[200 + i] = 4u << 8;
    }
    ID3D12Resource* kindBuf = given(kinds.data(), kinds.size() * 4);

    ID3D12Resource *world = own(u64(OFF_END)), *orders = own(65536), *factsBuf = own(65536), *sums = own(256 + u64(PIXELS) * 72);
    ID3D12Resource *upload = buffer(16u << 20, D3D12_HEAP_TYPE_UPLOAD), *back = buffer(16u << 20, D3D12_HEAP_TYPE_READBACK);
    char* up_; MUST(upload->Map(0, nullptr, (void**)&up_)); u64 used = 0;
    auto put = [&](u64 at, const void* p, u64 bytes) { memcpy(up_ + used, p, bytes); list->CopyBufferRegion(world, at, upload, used, bytes); used += (bytes + 15) & ~15ull; };
    auto words = [&](u64 at, std::initializer_list<u32> w) { put(at, w.begin(), w.size() * 4); };

    // What the picture shows: its surfaces, and the sun on them.
    vector<u32> face(N * 4, 0); vector<int> what(N, -1); vector<float> deep(N, 0); vector<V> sunny(N, V{0, 0, 0});
    float jx = 0, jy = 0; V zaxis = fwd;
    // "grain": the road is no mirror's plane: stones a few pixels large each lean another way, less so where a pixel has many of them.
    const float grain_ = keys.count("grain") ? float(atof(keys["grain"].c_str())) : 0.f; vector<V> leans(N, V{0, 0, 1});
    auto stones = [&](float x, float y, u32 which) { auto at = [&](int i, int j) { u32 h = u32(i) * 0x9e3779b1u ^ u32(j) * 0x85ebca77u ^ which * 0xc2b2ae3du; h ^= h >> 15; h *= 0x2c1b3c6du; h ^= h >> 12; h *= 0x297a2d39u; h ^= h >> 15; return float(h >> 8) / 8388608.f - 1.f; };
        int i = int(floorf(x)), j = int(floorf(y)); float u = x - i, v = y - j; u = u * u * (3 - 2 * u); v = v * v * (3 - 2 * v); return (at(i, j) * (1 - u) + at(i + 1, j) * u) * (1 - v) + (at(i, j + 1) * (1 - u) + at(i + 1, j + 1) * u) * v; };
    auto leaning = [&](V p, V n, float deep_) { if (!(grain_ > 0)) return n; float wide = deep_ * 2 * tanx / W, sx = 0, sy = 0; for (float cell : {.06f, .2f}) { float a = grain_ * 1.5f / sqrtf(1 + wide * wide / (cell * cell)); sx += a * stones(p.x / cell, p.y / cell, 1); sy += a * stones(p.x / cell, p.y / cell, 2); } return norm(V{sx, sy, 1}); };
    const bool film_ = keys.count("film") != 0;
    // "studs": small round caps on the road, as reflectors are, a foot wide or less and as steep as a roof at their rims, one on every metre and a half.
    const float studs_ = keys.count("studs") ? float(atof(keys["studs"].c_str())) : 0.f;
    vector<char> studded(N, 0); double studs[2][2][4] = {}; // (standing or on the way; tiles without and with one: how many, of what they have, how much, how many have less than half)
    auto stud = [&](V p, float& high) { V lean{0, 0, 0}; high = 0; if (!(studs_ > 0)) return lean; float x = p.x - 1.5f * roundf(p.x / 1.5f), y = p.y - 1.5f * roundf(p.y / 1.5f), q = (x * x + y * y) / (studs_ * studs_); if (q >= 1) return lean; high = .3f * studs_ * (1 - q); return V{.6f * x / studs_, .6f * y / studs_, 0}; };
    auto look = [&]() {
        zaxis = fwd + right * (jx * 2 / W * tanx) + up * (jy * 2 / H * tany);
        for (u32 y = 0; y < H; y++) for (u32 x = 0; x < W; x++)
        {
            float nx = (x + .5f) / W * 2 - 1, ny = 1 - (y + .5f) / H * 2; u32 i = y * W + x;
            V d = right * (nx * tanx) + up * (ny * tany) + zaxis; Seen h = cast(s, s.eye, d, SEEN);
            what[i] = h.box; deep[i] = h.box < 0 ? 0 : h.t; sunny[i] = {0, 0, 0};
            face[i * 4] = face[i * 4 + 1] = face[i * 4 + 2] = face[i * 4 + 3] = 0;
            if (h.box < 0) continue;
            if (h.box == 0 && grain_ > 0) h.n = leans[i] = leaning(s.eye + d * h.t, h.n, h.t);
            if (h.box == 0 && studs_ > 0)
            {
                float high; V lean = stud(s.eye + d * h.t, high); studded[i] = high > 0; if (keys.count("ghost")) { high = 0; lean = {0, 0, 0}; } // (as many pixels left out, and none there) h.n = leans[i] = lean.x != 0 || lean.y != 0 ? norm(V{0, 0, 1} + lean) : h.n;
                if (high > 0) { h.t += high / d.z; deep[i] = h.t; }
            }
            face[i * 4] = bits(h.t); face[i * 4 + 1] = packNormal(h.n); face[i * 4 + 2] = u32(s.boxes[h.box].rough * 127 + .5f); face[i * 4 + 3] = 0xffffff;
            // "film": the ground is dull and flat, and what mirrors lies on it, as water does.
            if (h.box == 0 && film_)
            {
                float ox, oy; oct(h.n, ox, oy); u32 faces = u32(roundf(sat(ox * .5f + .5f) * 4095)) | u32(roundf(sat(oy * .5f + .5f) * 4095)) << 12;
                face[i * 4 + 1] = packNormal({0, 0, 1}); face[i * 4 + 2] = u32(.85f * 127 + .5f) | 128u | faces << 8; face[i * 4 + 3] = 0x80ffffffu | u32(s.boxes[0].rough * 127 + .5f) << 24;
            }
            float nl = dot(h.n, s.sun);
            if (nl > 0 && lum(s.sunny) > 0 && cast(s, s.eye + d * h.t + h.n * 1e-3f, s.sun, MET).box < 0) sunny[i] = s.sunny * (nl / 3.14159265f);
        }
    };
    look();
    // The sky, twice.
    auto sky = [&](V d) { float t = sqrtf(sat(d.z)); return s.low * (1 - t) + s.high * t; };
    {
        begin(); used = 0;
        for (u32 side : {32u, 256u})
        {
            vector<u32> v(side * side * 2);
            for (u32 y = 0; y < side; y++) for (u32 x = 0; x < side; x++) { V d = unoct((x + .5f) / side, (y + .5f) / side); d.z = std::max(d.z, .004f); V c = sky(norm(d)); v[(y * side + x) * 2] = half(c.x) | half(c.y) << 16; v[(y * side + x) * 2 + 1] = half(c.z); }
            put(side == 32 ? OFF_SKY : OFF_FINE, v.data(), v.size() * 4);
        }
        run();
    }
    // (With "blinks" the last lamp is on in every other stretch of so many frames, and stands first in the list then: the others move up by one, as in the title's.)
    auto lampsNow = [&](u32 tick) { vector<Light> v = s.lights; if (num("blinks") && !v.empty()) { Light last = v.back(); v.pop_back(); if (tick / num("blinks") & 1) v.insert(v.begin(), last); } return v; };
    auto lamps = [&](u32 tick) {
        const vector<Light> lit_ = lampsNow(tick);
        for (u32 i = 0; i < lit_.size(); i++)
        {
            const Light& l = lit_[i]; V at = l.at - s.eye; float r2 = l.size * l.size;
            // (Its light where it is is "rgb" times its size squared over the distance's: "rgb" here is what falls a metre away.)
            V rgb = l.rgb * (1 / r2 / 20);
            words(OFF_LAMP + i * LAMP_SIZE, {bits(at.x), bits(at.y), bits(at.z), bits(1 / (l.radius * l.radius)), bits(rgb.x), bits(rgb.y), bits(rgb.z), l.len > 0 ? 2u : 0u, bits(l.axis.x), bits(l.axis.y), bits(l.axis.z), bits(r2), bits(1), 0, 0, 0, half(l.size) | (l.len > 0 ? half(l.len) << 16 : 0u), 0, i, (0x1234567u * u32(1 + int(l.at.x * 10) + int(l.at.y * 1000))) & ~3u, bits(1), 0, 0, bits(lum(rgb) * r2)});
            words(OFF_CLIP + i * 256u, {half(1) << 16, bits(1 / (lum(rgb) * r2)), half(l.size), 0});
            words(OFF_CLIP + i * 256u + 208u, {30u});
            words(49152u + i * 32u + 24u, {half(l.shadow > 0 ? l.shadow : l.size) | (l.len > 0 ? half(l.len) << 16 : 0u), 255u});
        }
    };
    auto frame = [&](u32 tick, bool faces) {
        begin(); used = 0; lamps(tick);
        words(0, {tick, MAGIC, bits(1000), 0, W, H, 0, bits(s.exposure), RECORDS, 0, tick, 0});
        bool sun = lum(s.sunny) > 0;
        words(48, {bits(s.sun.x), bits(s.sun.y), bits(s.sun.z), sun ? 1u : 0u, bits(s.sunny.x), bits(s.sunny.y), bits(s.sunny.z), u32(lampsNow(tick).size()), bits(s.eye.x), bits(s.eye.y), bits(s.eye.z), tick, tick, 0, 0, 0});
        V x = right * tanx, y = up * tany;
        words(OFF_CAM + (tick & 1) * 96, {bits(x.x), bits(x.y), bits(x.z), bits(s.exposure), bits(y.x), bits(y.y), bits(y.z), 0, bits(zaxis.x), bits(zaxis.y), bits(zaxis.z), 0, bits(s.eye.x), bits(s.eye.y), bits(s.eye.z), 0});
        words(984, {0, 0}); words(OFF_GRID_OF, {tick});
        if (faces) { put(OFF_FG, face.data(), face.size() * 4); vector<u32> had_(N); for (u32 i = 0; i < N; i++) had_[i] = lum(sunny[i]) > 0 ? 255u : 0u; put(OFF_SUN, had_.data(), N * 4); }
        run();
    };
    bool factsSet = false; // (what is the same for a frame is there as constants)
    auto bind = [&](const u32* w) {
        ID3D12DescriptorHeap* h = heap; list->SetDescriptorHeaps(1, &h); list->SetComputeRootSignature(root); list->SetComputeRoot32BitConstants(0, 8, w, 0);
        u64 as = scene->GetGPUVirtualAddress(), off = offsetBuf->GetGPUVirtualAddress();
        list->SetComputeRootUnorderedAccessView(1, world->GetGPUVirtualAddress()); list->SetComputeRootShaderResourceView(2, off); list->SetComputeRootShaderResourceView(3, poolBuf->GetGPUVirtualAddress()); list->SetComputeRootUnorderedAccessView(4, orders->GetGPUVirtualAddress());
        list->SetComputeRootShaderResourceView(5, as); list->SetComputeRootShaderResourceView(6, kindBuf->GetGPUVirtualAddress()); list->SetComputeRootShaderResourceView(7, as); list->SetComputeRootShaderResourceView(8, off); list->SetComputeRootShaderResourceView(9, as); list->SetComputeRootShaderResourceView(10, world->GetGPUVirtualAddress());
        if (factsSet) list->SetComputeRootConstantBufferView(11, factsBuf->GetGPUVirtualAddress());
    };
    std::map<string, double> times;
    auto go = [&](const char* name, u32 x, u32 y, u32 z) { list->SetPipelineState(states[name]); list->Dispatch(x, y, z); done(); };
    auto facts = [&]() {
        if (!states.count("tellFacts")) return;
        list->SetComputeRootUnorderedAccessView(4, factsBuf->GetGPUVirtualAddress()); go("tellFacts", 1, 1, 1);
        turn(factsBuf, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_VERTEX_AND_CONSTANT_BUFFER);
        list->SetComputeRootUnorderedAccessView(4, orders->GetGPUVirtualAddress()); list->SetComputeRootConstantBufferView(11, factsBuf->GetGPUVirtualAddress()); factsSet = true;
    };
    // (Each alone on the card if they are timed.)
    const u32 mode[8] = {num("bounces"), num("samples"), num("picks"), num("cells") * 1024, 0, 1, bits(2000), tune};
    bool timed = false;
    auto light = [&]() {
        LARGE_INTEGER f, a, b; QueryPerformanceFrequency(&f); QueryPerformanceCounter(&a); const char* last = nullptr;
        auto next = [&](const char* name) { if (!timed) return; run(); if (keys.count("each")) printf("[%s] ", name); doing = name; QueryPerformanceCounter(&b); if (last) times[last] += double(b.QuadPart - a.QuadPart) / f.QuadPart; last = name; QueryPerformanceCounter(&a); begin(); bind(mode); };
        auto one = [&](const char* name, u32 x, u32 y, u32 z) { next(name); go(name, x, y, z); };
        auto counted = [&](const char* name, u32 at) { next(name); turn(orders, D3D12_RESOURCE_STATE_COMMON, D3D12_RESOURCE_STATE_INDIRECT_ARGUMENT); list->SetPipelineState(states[name]); list->ExecuteIndirect(indirect, 1, orders, at, nullptr, 0); turn(orders, D3D12_RESOURCE_STATE_INDIRECT_ARGUMENT, D3D12_RESOURCE_STATE_COMMON); done(); };
        u32 gx = (W + 7) / 8, gy = (H + 7) / 8;
        factsSet = false; begin(); bind(mode);
        one("settings", 1, 1, 1); one("ready", 1, 1, 1); facts(); one("lent", 52, 1, 1); one("hints", 256, HINTS / 256, 1); one("grid", 6, 72, 1); one("cellsFind", CELLS / 64, 1, 1); one("starts", gx, gy, 1);
        one("cellsAim", 64, TODO_MAX / 64 / 64, 1); one("aim", gx, gy, 1);
        // ("choose" and "look" beside the rays, if "ways" is a program of its own.)
        const bool apart = states.count("ways") != 0;
        one("tally", 1, 1, 1); counted("shoot", 0); if (apart) one("choose", gx, gy, 1);
        counted("shade", 48); one("tallyMore", 1, 1, 1); counted("goOn", 32); counted("shadeHeavy", 64); if (apart) one("look", gx, gy, 1);
        one("tallyMore", 1, 1, 1); counted("goOn", 32); counted("leafSun", 16);
        // (The lamps' light and the glitter by themselves, then "signs" behind both.)
        const bool parted = states.count("lampsGive") != 0;
        if (parted) one("lampsGive", gx, gy, 1);
        one("cellsSettle", 64, TODO_MAX / 64 / 64, 1); if (states.count("settleGleam")) one("settleGleam", gx, gy, 1); one("settle", gx, gy, 1);
        const bool early = !parted || keys.count("early"); // ("signs" before the glitter, as it was)
        if (tune & 64 && early) one("signs", SPOTS / 64, 1, 1);
        if (parted) one("glitterGive", gx, gy, 1);
        one(apart ? "ways" : "choose", gx, gy, 1);
        if (tune & 64 && !early) one("signs", SPOTS / 64, 1, 1);
        if (tune & 64) one("signsNear", HINTS / 64, 1, 1);
        if (!apart) one("look", gx, gy, 1);
        one("mix", gx, gy, 1); one("evenFind", gx, gy, 1); one("even", gx, gy, 1);
        next("end"); run();
    };
    char* had; MUST(back->Map(0, nullptr, (void**)&had));
    vector<V> plainG, timesG, shareG; // what the denoiser is given of a mirror, how many times as much the pixel's own stone has, and of how much of it
    auto fetch = [&](vector<V>& lit, vector<V>& gleam) {
        begin(); list->CopyBufferRegion(back, 0, world, OFF_LIGHT, N * 8); list->CopyBufferRegion(back, N * 8, world, OFF_GLOW, N * 8); list->CopyBufferRegion(back, N * 16, world, OFF_SHOWN + 92u, 4); list->CopyBufferRegion(back, N * 16 + 16, world, OFF_RAYS, 64); list->CopyBufferRegion(back, N * 16 + 96, world, OFF_WRONG, 128); list->CopyBufferRegion(back, N * 16 + 256, world, OFF_SPARKS, N * 8); list->CopyBufferRegion(back, N * 16 + 224, world, OFF_CACHE, 16); run();
        const u32* u = (const u32*)had; lit.resize(N); gleam.resize(N);
        for (u32 i = 0; i < N; i++) { lit[i] = {unhalf(u[i * 2] & 65535), unhalf(u[i * 2] >> 16), unhalf(u[i * 2 + 1] & 65535)}; gleam[i] = {unhalf(u[(N + i) * 2] & 65535), unhalf(u[(N + i) * 2] >> 16), unhalf(u[(N + i) * 2 + 1] & 65535)}; }
        // (The grain of the ground, which goes back into the finished picture there: "sparks=1" has it in this one.)
        if (keys.count("sparks")) for (u32 i = 0; i < N; i++)
        {
            const u32* g = u + N * 4 + 64 + i * 2; auto un = [](u32 v) { float e = exp2f(float(v >> 27) - 24); return V{(v & 511) * e, ((v >> 9) & 511) * e, ((v >> 18) & 511) * e}; };
            if (keys.count("putback")) { if (plainG.empty()) { plainG.assign(N, V{0, 0, 0}); timesG = shareG = plainG; } plainG[i] = gleam[i]; timesG[i] = {1, 1, 1}; shareG[i] = {0, 0, 0}; }
            if (!g[1]) continue; V r = un(g[0]), s_ = un(g[1]);
            if (keys.count("putback")) { timesG[i] = r; shareG[i] = s_; }
            gleam[i] = gleam[i] + V{s_.x * (r.x - 1), s_.y * (r.y - 1), s_.z * (r.z - 1)};
        }
        return u + N * 4;
    };
    // (What glows by how much of each pixel it covers, as a picture made of many frames has it: a tube thinner than a pixel is no row of dots there.)
    auto shines = [&]() {
        vector<V> p(N, V{0, 0, 0}); float one = 4 * tanx * tany / N; V shift = zaxis - fwd;
        for (const Box& b : s.boxes)
        {
            if (!(lum(b.glow) > 0)) continue;
            V mid = (b.lo + b.hi) * .5f - s.eye; float far_ = std::max(dot(mid, fwd), .1f), px = far_ * 2 * tanx / W;
            for (int k = 0; k < 3; k++)
            {
                const float *lo = &b.lo.x, *hi = &b.hi.x, *o = &s.eye.x; int side = o[k] < lo[k] ? 0 : o[k] > hi[k] ? 1 : 2; if (side == 2) continue;
                int u = (k + 1) % 3, v = (k + 2) % 3, nu = std::min(200, 2 + int(3 * (hi[u] - lo[u]) / px)), nv = std::min(200, 2 + int(3 * (hi[v] - lo[v]) / px)); float area = (hi[u] - lo[u]) * (hi[v] - lo[v]) / nu / nv;
                for (int q = 0; q < nu * nv; q++)
                {
                    float c[3]; c[k] = side ? hi[k] : lo[k]; c[u] = lo[u] + (hi[u] - lo[u]) * ((q % nu) + .5f) / nu; c[v] = lo[v] + (hi[v] - lo[v]) * ((q / nu) + .5f) / nv;
                    V to = V{c[0], c[1], c[2]} - s.eye; float z = dot(to, fwd); if (z < .05f) continue;
                    V at = to * (1 / z) - shift; float x = (dot(at, right) / tanx * .5f + .5f) * W, y = (.5f - dot(at, up) / tany * .5f) * H;
                    if (x < 0 || y < 0 || x >= W || y >= H) continue;
                    const float* w = &to.x; if (cast(s, s.eye, to * .9999f, SEEN).t < 1) continue;
                    p[u32(y) * W + u32(x)] = p[u32(y) * W + u32(x)] + b.glow * (area * fabsf(w[k]) / (z * z * z) / one);
                }
            }
        }
        for (V& c : p) c = c * s.exposure; return p;
    };
    auto pictureOf = [&](const vector<V>& lit, const vector<V>& gleam) {
        vector<V> p = shines();
        for (u32 i = 0; i < N; i++)
        {
            if (what[i] < 0) { u32 x = i % W, y = i / W; V d = right * (((x + .5f) / W * 2 - 1) * tanx) + up * ((1 - (y + .5f) / H * 2) * tany) + zaxis; p[i] = p[i] + sky(norm(d)) * s.exposure; continue; }
            const Box& b = s.boxes[what[i]]; p[i] = p[i] + b.colour * (lit[i] + sunny[i] * s.exposure) + gleam[i] * b.mirror;
        }
        return p;
    };
    auto save = [&](const string& name, const vector<V>& p, float gain) {
        FILE* f = fopen((out + "/" + name + ".ppm").c_str(), "wb"); fprintf(f, "P6 %u %u 255\n", W, H);
        for (V c : p) for (float v : {c.x, c.y, c.z}) { v = std::max(v * gain, 0.f); v = v / (1 + .4f * v); fputc(int(sat(powf(v, 1 / 2.2f)) * 255 + .5f), f); }
        fclose(f);
        f = fopen((out + "/" + name + ".bin").c_str(), "wb"); fwrite(p.data(), 12, p.size(), f); fclose(f);
    };
    // The last picture, for mirrors and light: as clean as if a denoiser had made it (a running mean), or as it is.
    vector<V> cleanLit, cleanGleam, logLit, logGleam; bool flying = false;
    // ("picture=logs": the mean of logarithms, of 3 x 3 pixels of the same thing and over the frames, which is about what Ray Reconstruction leaves of light that few find.)
    auto byLogs = [&](const vector<V>& from, vector<V>& had, vector<V>& to) {
        double usual = 0; u32 n = 0; for (u32 i = 0; i < N; i++) if (what[i] >= 0) { usual += lum(from[i]); n++; } const float least = float(usual / std::max(n, 1u)) * .002f + 1e-9f;
        const bool first = had.empty() || flying; if (first) had.assign(N, V{0, 0, 0}); to.resize(N);
        for (u32 y = 0; y < H; y++) for (u32 x = 0; x < W; x++)
        {
            u32 i = y * W + x; V a = {0, 0, 0}; float m = 0;
            for (int j = -1; j <= 1; j++) for (int k = -1; k <= 1; k++) { int q = int(x) + k, r = int(y) + j; if (q < 0 || r < 0 || q >= int(W) || r >= int(H)) continue; u32 o = u32(r) * W + u32(q); if (what[o] != what[i]) continue; a = a + from[o]; m++; }
            a = a * (1 / std::max(m, 1.f)); V l = {logf(a.x + least), logf(a.y + least), logf(a.z + least)};
            had[i] = first ? l : had[i] + (l - had[i]) * .12f; to[i] = {std::max(expf(had[i].x) - least, 0.f), std::max(expf(had[i].y) - least, 0.f), std::max(expf(had[i].z) - least, 0.f)};
        }
    };
    auto showed = [&](u32 tick, const vector<V>& lit, const vector<V>& gleam) {
        if (cleanLit.empty() || flying || keys["picture"] == "raw") { cleanLit = lit; cleanGleam = gleam; }
        for (u32 i = 0; i < N; i++) { cleanLit[i] = cleanLit[i] + (lit[i] - cleanLit[i]) * .12f; cleanGleam[i] = cleanGleam[i] + (gleam[i] - cleanGleam[i]) * .12f; }
        if (keys["picture"] == "logs") { byLogs(lit, logLit, cleanLit); byLogs(gleam, logGleam, cleanGleam); }
        vector<V> p = pictureOf(cleanLit, cleanGleam); vector<u32> v(N * 2);
        for (u32 i = 0; i < N; i++) { bool matte = what[i] >= 0 && s.boxes[what[i]].rough > .5f; v[i * 2] = pack9(p[i]); v[i * 2 + 1] = (bits(deep[i]) & ~1u) | (matte ? 1u : 0u); }
        V x = right * tanx, y = up * tany;
        begin(); used = 0;
        words(OFF_SHOWN, {bits(x.x), bits(x.y), bits(x.z), bits(s.exposure), bits(y.x), bits(y.y), bits(y.z), 0, bits(zaxis.x), bits(zaxis.y), bits(zaxis.z), 0, bits(s.eye.x), bits(s.eye.y), bits(s.eye.z), 0, 0, tick, 0, 0, W, H, tick});
        put(OFF_SHOWN + 96u, v.data(), v.size() * 4); run();
    };
    auto finite = [](V v) { return std::isfinite(v.x + v.y + v.z); };

    // What glows in the wet ground, worked out: for each pixel the light of all that glows, by how much of it that sends to the eye, and by what stands between.
    auto mirrored = [&]() {
        vector<V> to(N, V{0, 0, 0}); vector<std::thread> crew; std::atomic<u32> next_{0};
        for (int k = 0; k < 4; k++) crew.emplace_back([&]() { for (u32 y; (y = next_++) < H;) for (u32 x = 0; x < W; x++)
        {
            u32 i = y * W + x; if (what[i] != 0) continue;
            V d = norm(right * (((x + .5f) / W * 2 - 1) * tanx) + up * ((1 - (y + .5f) / H * 2) * tany) + zaxis), p = s.eye + (right * (((x + .5f) / W * 2 - 1) * tanx) + up * ((1 - (y + .5f) / H * 2) * tany) + zaxis) * deep[i], n = leans[i], back = d * -1;
            float rough = roundf(s.boxes[0].rough * 127) / 127, h_ = sat((rough - .12f) / .18f), alpha = rough * rough * (rough + (1 - rough) * h_ * h_ * (3 - 2 * h_)), a2 = alpha * alpha, nv = std::max(dot(n, back), .02f);
            auto wide = [&](float c) { return sqrtf(a2 * (1 - c * c) + c * c); };
            for (const Box& b : s.boxes)
            {
                if (!(lum(b.glow) > 0)) continue;
                for (int k = 0; k < 3; k++)
                {
                    const float *lo = &b.lo.x, *hi = &b.hi.x, *o = &p.x; int side = o[k] < lo[k] ? 0 : o[k] > hi[k] ? 1 : 2; if (side == 2) continue;
                    int u = (k + 1) % 3, v = (k + 2) % 3; float area = (hi[u] - lo[u]) * (hi[v] - lo[v]) / 4;
                    for (int q = 0; q < 4; q++)
                    {
                        float c[3]; c[k] = side ? hi[k] : lo[k]; c[u] = lo[u] + (hi[u] - lo[u]) * ((q & 1) * .5f + .25f); c[v] = lo[v] + (hi[v] - lo[v]) * ((q >> 1) * .5f + .25f);
                        V to_ = V{c[0], c[1], c[2]} - p; float d2 = dot(to_, to_); V l = to_ * (1 / sqrtf(d2)); const float* w = &l.x;
                        if (l.z <= 0 || dot(n, l) <= 0) continue;
                        V hv = norm(l + back); float ch = dot(n, hv), e = ch * ch * (a2 - 1) + 1, nl = std::max(dot(n, l), 1e-4f);
                        float sends = a2 / 3.14159265f / (e * e) * .5f / (nv + wide(nv)) * nl * (nv + wide(nv)) / std::max(nl * wide(nv) + nv * wide(nl), 1e-6f), gets = sends * area * fabsf(w[k]) / d2;
                        if (gets * lum(b.glow) < 1e-9f) continue;
                        if (cast(s, p + n * 1e-3f, to_ * .9999f, MET).t < 1) continue;
                        to[i] = to[i] + b.glow * (gets * s.exposure);
                    }
                }
            }
        } });
        for (auto& c : crew) c.join(); return to;
    };
    vector<V> worstOurs, worstTrue; double worstOf = -1;
    // How far that is from it: all in all, and of tiles of 8 x 8 the ones that are much too bright. (In a denoiser's mean lone dots are gone, and patches stay.)
    // (And the ones that have hardly any of it: what the tile asked for, and what it knew of that.)
    u32 told_ = 0, tick = 16;
    auto hole = [&](u32 k, u32 at, double has, double wants) {
        u32 x = at & 65535, y = at >> 16, tile = (y / 8) * ((W + 7) / 8) + x / 8;
        begin(); list->CopyBufferRegion(back, 0, world, OFF_NEARBY + tile * 64u + 32u, 32); for (u32 side = 0; side < 2; side++) list->CopyBufferRegion(back, 64 + side * 64, world, OFF_FLUX + (side * FLUX_TILES + tile) * 64u, 64); list->CopyBufferRegion(back, 256, world, OFF_GLITTER + (y * W + x) * 16u, 128); run();
        const u32* u = (const u32*)had; printf("hole in %u at %u %u: %.2e of %.2e; asks", k, x, y, has, wants);
        for (u32 i = 0; i < 8; i++) if (u[i]) printf(" %u:%.4f", u[i] & 4095, ((u[i] >> 12) & 16383) / 32768.0);
        for (u32 side = 0; side < 2; side++) { const u32* f = u + 16 + ((tick ^ side) & 1) * 16; printf(side ? "; before" : "; knows"); for (u32 i = 0; i < 8; i++) if (f[i * 2]) { u32 v = f[i * 2 + 1], c = (f[i * 2] >> 15) & 255; float e = exp2f(float(v >> 27) - 24); printf(" %u(t%u):%.1f=(%.2g %.2g %.2g)", f[i * 2] & 4095, f[i * 2] >> 23, c ? exp2f((c - 96.f) / 16) : 0, (v & 511) * e, ((v >> 9) & 511) * e, ((v >> 18) & 511) * e); } }
        printf("; ways"); for (u32 i = 0; i < 8; i++) { const u32* g = u + 64 + i * 4; printf(" %x/%x/%u", g[3] >> 28, g[1], (g[3] >> 16) & 4095); } printf("\n");
    };
    // What a tile has on its list, what it knows of each, what that gives there by the formula, and what each lamp gives there by the exact one.
    auto tells = [&](u32 k, u32 x, u32 y, const vector<V>& gleam) {
        u32 tile = (y / 8) * ((W + 7) / 8) + x / 8, SPOTAT = OFF_SPOTS + 16u + SPOTS * 4u; u32 asks[8], flux[32], spot[8][32], pool[8][4];
        begin(); list->CopyBufferRegion(back, 0, world, OFF_NEARBY + tile * 64u + 32u, 32); for (u32 side = 0; side < 2; side++) list->CopyBufferRegion(back, 64 + side * 64, world, OFF_FLUX + (side * FLUX_TILES + tile) * 64u, 64); run();
        memcpy(asks, had, 32); memcpy(flux, (const char*)had + 64, 128);
        begin(); for (u32 i = 0; i < 8; i++) { list->CopyBufferRegion(back, i * 128, world, SPOTAT + (asks[i] & (SPOTS - 1u)) * 256u, 128); list->CopyBufferRegion(back, 1024 + i * 16, world, OFF_POOL + (asks[i] & (SPOTS - 1u)) * 16u, 16); } run();
        memcpy(spot, had, 1024); memcpy(pool, (const char*)had + 1024, 128);
        vector<double> of(s.boxes.size(), 0.0); double by[8] = {}, wides[8] = {}, all1 = 0, true1 = 0; u32 n1 = 0;
        const u32* f = flux + (tick & 1) * 16;
        for (u32 j = 0; j < 64; j++)
        {
            u32 px = (x / 8) * 8 + j % 8, py = (y / 8) * 8 + j / 8, i = py * W + px; if (px >= W || py >= H || what[i] != 0) continue; n1++; all1 += lum(gleam[i]);
            V d = norm(right * (((px + .5f) / W * 2 - 1) * tanx) + up * ((1 - (py + .5f) / H * 2) * tany) + zaxis), p = s.eye + (right * (((px + .5f) / W * 2 - 1) * tanx) + up * ((1 - (py + .5f) / H * 2) * tany) + zaxis) * deep[i], n = leans[i], back_ = d * -1;
            float rough = roundf(s.boxes[0].rough * 127) / 127, h_ = sat((rough - .12f) / .18f), alpha = rough * rough * (rough + (1 - rough) * h_ * h_ * (3 - 2 * h_)), a2 = alpha * alpha, nv = std::max(dot(n, back_), .02f);
            auto sends = [&](V l, float wide) { if (dot(n, l) <= 0) return 0.f; float w2 = a2 + .125f * std::min(wide / 3.14159265f, 1.f); auto wi = [&](float c) { return sqrtf(a2 * (1 - c * c) + c * c); }; V hv = norm(l + back_); float ch = dot(n, hv), e = ch * ch * (w2 - 1) + 1, nl = std::max(dot(n, l), 1e-4f); return w2 / 3.14159265f / (e * e) * .5f / (nv + wi(nv)) * nl * (nv + wi(nv)) / std::max(nl * wi(nv) + nv * wi(nl), 1e-6f); };
            for (size_t b = 0; b < s.boxes.size(); b++) { const Box& q = s.boxes[b]; if (!(lum(q.glow) > 0)) continue; V c = (q.lo + q.hi) * .5f, to = c - p; float d2 = dot(to, to); V l = to * (1 / sqrtf(d2)), e = q.hi - q.lo; float area = e.y * e.z * fabsf(l.x) + e.x * e.z * fabsf(l.y) + e.x * e.y * fabsf(l.z); if (l.z <= 0 || cast(s, p + n * 1e-3f, (c - p) * .995f, MET).t < .97f) continue; double g = lum(q.glow) * s.exposure * area / d2 * sends(l, area / d2); of[b] += g; true1 += g; }
            for (u32 m = 0; m < 8; m++) { if (!((asks[m] >> 12) & 16383)) continue; const float* z = (const float*)spot[m]; V to = V{z[4], z[5], z[6]} - p; float ix = z[8], iy = z[9], iz = z[10], lx = z[12], ly = z[13], lz = z[14];
                float bx = to.x * ix, bY = (to.y - lx * bx) * iy, bz = (to.z - ly * bx - lz * bY) * iz, v2 = bx * bx + bY * bY + bz * bz, d2 = dot(to, to); if (v2 <= 1.2f) continue; float s2 = 1 / v2, cone = s2 / (1 + sqrtf(std::max(1 - s2, 0.f))), k2 = v2 / d2, wide = std::min(6.2831853f * cone * k2 * sqrtf(k2) / (ix * iy * iz), 6.2831853f);
                wides[m] += wide; const u32 fv = f[m * 2 + 1]; float e = exp2f(float(fv >> 27) - 24); V c = V{(fv & 511) * e, ((fv >> 9) & 511) * e, ((fv >> 18) & 511) * e}; by[m] += lum(c) * sends(to * (1 / sqrtf(d2)), wide); }
        }
        if (!n1) return; printf("tile at %u %u in %u: has %.3f, exact by lamps %.3f\n", x, y, k, all1 / n1, true1 / n1);
        for (u32 m = 0; m < 8; m++) { if (!asks[m]) continue; const float* z = (const float*)spot[m]; const u32* sp = spot[m]; u32 c = (f[m * 2] >> 15) & 255, fv = f[m * 2 + 1]; float e = exp2f(float(fv >> 27) - 24);
            printf("  spot %u asks %.4f met %d ago level %u at %.2f %.2f %.2f size %.3f %.3f %.3f lean %.2f %.2f %.2f finds %.0f worth %.1f born %x; knows t%u %.1f ways (%.3g %.3g %.3g), wide %.2e, pool %.2f of %.0f; gives %.4f\n", asks[m] & 4095, ((asks[m] >> 12) & 16383) / 32768., int(tick - sp[1]), sp[31], z[4], z[5], z[6], 1 / z[8], 1 / z[9], 1 / z[10], z[12], z[13], z[14], z[16], sqrtf(z[7]), sp[15], f[m * 2] >> 23, c ? exp2f((c - 96.f) / 16) : 0, (fv & 511) * e, ((fv >> 9) & 511) * e, ((fv >> 18) & 511) * e, wides[m] / n1, ((const float*)pool[m])[0], ((const float*)pool[m])[1], by[m] / n1 * wides[m] / n1); }
        for (u32 m = 0; m < 8; m++) if (asks[m]) { u32 h = spot[m][23]; printf(" %u: hue %.2f %.2f %.0f;", asks[m] & 4095, (h & 255) / 254., ((h >> 8) & 255) / 254., exp2f(((h >> 16) & 1023) / 60.f - 1)); } printf("\n");
        for (u32 r = 0; r < 6; r++) { size_t best = std::max_element(of.begin(), of.end()) - of.begin(); if (!(of[best] > 0)) break; const Box& q = s.boxes[best]; printf("  lamp %zu at %.2f %.2f %.2f to %.2f %.2f %.2f of %.0f %.0f %.0f: %.4f\n", best, q.lo.x, q.lo.y, q.lo.z, q.hi.x, q.hi.y, q.hi.z, q.glow.x, q.glow.y, q.glow.z, of[best] / n1); of[best] = 0; }
    };
    double partOurs[48] = {}, partTrue[48] = {}; u32 warm_ = num("warm");
    auto patches = [&](u32 k, const vector<V>& gleam) {
        if (studs_ > 0)
        {
            vector<V> t = mirrored(); double mean = 0; u32 many = 0; for (u32 i = 0; i < N; i++) if (what[i] == 0) { mean += lum(t[i]); many++; } mean /= std::max(many, 1u);
            for (u32 y = 0; y + 8 <= H; y += 8) for (u32 x = 0; x + 8 <= W; x += 8)
            {
                double a = 0, b = 0; u32 its = 0, road = 0; for (u32 j = 0; j < 64; j++) { u32 i = (y + j / 8) * W + x + j % 8; if (what[i] != 0) { road = its = 0; break; } if (studded[i]) its++; else { road++; a += lum(gleam[i]); b += lum(t[i]); } }
                if (road < 12 || (its && its < 4) || b / road < .3 * mean) continue;
                double* q = studs[k <= num("flies")][its != 0]; q[0]++; q[1] += b; q[2] += a; q[3] += a < .5 * b;
            }
            if (k == num("flies") || k + 2 >= num("warm") + num("frames")) for (int f = 0; f < 2; f++) { double* o = studs[k == num("flies")][f]; if (o[0] > 0) printf("STUDS at %u, %s: %.0f tiles %s, %.3f of the light, %.2f %% have less than half\n", k, k == num("flies") ? "on the way" : "standing", o[0], f ? "with a stud" : "without", o[2] / o[1], 100 * o[3] / o[0]); }
        }
        vector<V> t = mirrored(); if (k >= warm_) for (u32 i = 0; i < N; i++) if (what[i] == 0) { u32 c = (i / W) * 6 / H * 8 + (i % W) * 8 / W; partOurs[c] += lum(gleam[i]); partTrue[c] += lum(t[i]); } double a = 0, b = 0, m = 0; V ca = {0, 0, 0}, cb = {0, 0, 0}; u32 n = 0, many = 0, all = 0, holes = 0; vector<double> ta, tb; vector<u32> where_;
        for (u32 y = 0; y + 8 <= H; y += 8) for (u32 x = 0; x + 8 <= W; x += 8) { double q = 0, w = 0; bool in = true; for (u32 j = 0; j < 64; j++) { u32 i = (y + j / 8) * W + x + j % 8; if (what[i] != 0) in = false; else { ca = ca + gleam[i]; cb = cb + t[i]; } q += lum(gleam[i]); w += lum(t[i]); } if (in) { where_.push_back(y << 16 | x); ta.push_back(q / 64); tb.push_back(w / 64); a += q; b += w; n++; } }
        double mean = b / 64 / std::max(n, 1u), over = 0; for (u32 j = 0; j < n; j++) { all++; double off = ta[j] - tb[j]; if (off > 1.5 * tb[j] + .5 * mean) { many++; over += off; } if (tb[j] > .5 * mean && ta[j] < .3 * tb[j]) { holes++; if (told_++ < 12) hole(k, where_[j], ta[j], tb[j]); } m = std::max(m, off / mean); }
        printf("k %u at %.1f: ratio %.3f (%.2f %.2f %.2f), patches %u of %u with %.3f of the light, worst %.1f, holes %u\n", k, s.eye.x, a / std::max(b, 1e-12), ca.x / std::max(cb.x, 1e-9f), ca.y / std::max(cb.y, 1e-9f), ca.z / std::max(cb.z, 1e-9f), many, all, over / std::max(mean * n, 1e-12), m, holes);
        if (over > worstOf) { worstOf = over; worstOurs = gleam; worstTrue = t; }
        // How much the road steps where one tile ends and the next begins, against how much it does in the middle of them: 1 where nothing shows of the tiles.
        double step[2] = {0, 0}, light_ = 0; auto half_ = [&](u32 x, u32 y) { double q = 0; for (u32 j = 0; j < 32; j++) { u32 i = (y + j / 4) * W + x + j % 4; if (what[i] != 0) return -1.; q += std::min(double(lum(gleam[i])), 8 * (lum(t[i]) + mean)) - lum(t[i]); } return q / 32 + 1e6; };
        for (u32 y = 0; y + 8 <= H; y += 8) for (u32 x = 0; x + 8 <= W; x += 4) { double q = half_(x, y), w = half_(x + 4, y); if (q < 0 || w < 0) continue; step[(x / 4) & 1] += fabs(q - w); light_ += mean; }
        printf("steps at %u: %.3f between tiles, %.3f in them, %.3f\n", k, 2 * step[1] / std::max(light_, 1e-12), 2 * step[0] / std::max(light_, 1e-12), step[1] / std::max(step[0], 1e-12));
        // Lone dots: pixels eight times as bright as they are and as the road is on the mean, and how much of all light that is.
        double much = 0; u32 dots = 0, big = 0; for (u32 i = 0; i < N; i++) if (what[i] == 0) { double q = lum(gleam[i]), w = lum(t[i]); if (q > 8 * (w + mean)) { dots++; much += q - w; if (q > 64 * (w + mean)) big++; } }
        printf("dots at %u: %u and %u in a million, %.3f of the light\n", k, u32(dots * 1e6 / (64.0 * std::max(n, 1u))), u32(big * 1e6 / (64.0 * std::max(n, 1u))), much / std::max(b, 1e-12));
    };

    // Tiles that flash: far brighter than the tiles around them of the same thing, in this frame alone (mirrored light, then the rest).
    vector<double> logs; double usual_ = 0;
    vector<float> tilesOf[2][3]; u32 flashes = 0, shownFlashes = 0; double flashed = 0, flashedOf = 0;
    auto flash = [&](u32 k, const vector<V>& lit, const vector<V>& gleam) {
        u32 w = W / 8, h = H / 8;
        for (int g = 0; g < 2; g++)
        {
            std::swap(tilesOf[g][0], tilesOf[g][1]); std::swap(tilesOf[g][1], tilesOf[g][2]); auto& now = tilesOf[g][2]; now.assign(w * h, -1.f); double mean = 0; u32 n = 0;
            for (u32 y = 0; y < h; y++) for (u32 x = 0; x < w; x++) { double q = 0; bool in = true; int first_ = what[y * 8 * W + x * 8]; for (u32 j = 0; j < 64; j++) { u32 i = (y * 8 + j / 8) * W + x * 8 + j % 8; if (what[i] < 0 || what[i] != first_) in = false; q += lum((g ? gleam : lit)[i]) / 64; } if (in) { now[y * w + x] = float(q); mean += q; n++; } }
            mean /= std::max(n, 1u); if (g) flashedOf += mean * n;
            for (u32 y = 0; y < h; y++) for (u32 x = 0; x < w; x++)
            {
                float m = now[y * w + x]; if (m < 0) continue; int me = what[y * 8 * W + x * 8]; vector<float> ring;
                for (int j = -1; j <= 1; j++) for (int i = -1; i <= 1; i++) { int a = int(x) + i, b = int(y) + j; if ((!i && !j) || a < 0 || b < 0 || a >= int(w) || b >= int(h) || what[b * 8 * W + a * 8] != me || now[b * w + a] < 0) continue; ring.push_back(now[b * w + a]); }
                if (ring.size() < 3) continue; std::sort(ring.begin(), ring.end()); float mid = ring[ring.size() / 2], had = tilesOf[g][1].empty() ? 0 : tilesOf[g][1][y * w + x];
                if (m > 4 * mid + mean && m > 4 * std::max(had, 0.f) + mean) { flashes++; if (g) flashed += m - mid; if (shownFlashes++ < 24) { u32 best = 0; float most = 0; for (u32 j = 0; j < 64; j++) { u32 i = (y * 8 + j / 8) * W + x * 8 + j % 8; float q = lum((g ? gleam : lit)[i]); if (q > most) { most = q; best = i; } } const V& c = (g ? gleam : lit)[best]; printf("flash in %u of %s at %u %u on %d: %.3g, around %.3g, before %.3g, of all %.3g; its brightest pixel %.3g (%.2g %.2g %.2g) at %u %u\n", k, g ? "mirror" : "light", x * 8, y * 8, me, m, mid, had, mean, most, c.x, c.y, c.z, best % W, best / W); } }
            }
        }
    };
    // The grain put back as shaders/sparks.hlsl does it, behind a denoiser that is a running mean: what is left of the light in the end, by how bright the place is.
    vector<V> given_, back1, back2, ownSum, plainSum, logs3, back3, back4; vector<double> share2(N, 0), varied(N, 0), logP(N, 0), logO(N, 0); u32 putFrames = 0; double dimP = 0;
    auto putback = [&](u32 k, const vector<V>& own) {
        if (given_.empty()) { given_ = plainG; back1.assign(N, V{1, 1, 1}); back2 = back1; back3 = back1; back4 = back1; logs3.assign(N, V{0, 0, 0}); ownSum.assign(N, V{0, 0, 0}); plainSum = ownSum; }
        float keep = std::max(1.f / (k + 1), .05f), slow = std::max(1.f / (k + 1), 1.f / 96);
        for (u32 i = 0; i < N; i++) if (what[i] == 0)
        {
            given_[i] = given_[i] + (plainG[i] - given_[i]) * keep;
            float *a = &back1[i].x, *b = &back2[i].x; const float *g = &given_[i].x, *r = &timesG[i].x, *s_ = &shareG[i].x;
            for (int c = 0; c < 3; c++) { float sh = s_[c] / std::max(g[c], 1e-9f), one = 1 + (r[c] > 1 ? std::min(sh, 2.f) : std::min(sh, 1.f)) * (r[c] - 1), two = 1 + sh * (r[c] - 1); one = one >= 0 ? std::min(one, 256.f) : 1.f; a[c] += (one - a[c]) * slow; b[c] += (two - b[c]) * slow; }
            // (And behind one that takes the mean of logarithms, which loses what flickers: without and with what is known of the light by formula, "KNOWN_FROM" of sparks.hlsl.)
            {
                const float *p_ = &plainG[i].x; float *l = &logs3[i].x, *e3 = &back3[i].x, *e4 = &back4[i].x, all1 = p_[0] + p_[1] + p_[2], known = std::clamp(((s_[0] + s_[1] + s_[2]) / std::max(all1, 1e-9f) - .5f) / .35f, 0.f, 1.f); known = known * known * (3 - 2 * known);
                for (int c = 0; c < 3; c++)
                {
                    const float dim = 1e-3f; l[c] += (logf(p_[c] + dim) - l[c]) * keep; float light = std::max(expf(l[c]) - dim, 1e-9f), sh = s_[c] / light;
                    float a3 = 1 + (r[c] > 1 ? std::min(sh, 2.f) : std::min(sh, 1.f)) * (r[c] - 1), cap = (r[c] > 1 ? 2.f : 1.f) * (1 - known) + 6 * known, a4 = 1 + std::min(sh, cap) * (r[c] - 1) + known * (std::min(p_[c] / light, 6.f) - 1);
                    a3 = a3 >= 0 ? std::min(a3, 256.f) : 1.f; a4 = a4 >= 0 ? std::min(a4, 256.f) : 1.f; e3[c] += (a3 - e3[c]) * slow; e4[c] += (a4 - e4[c]) * slow;
                }
            }
            if (k >= warm_) { ownSum[i] = ownSum[i] + own[i]; plainSum[i] = plainSum[i] + plainG[i]; double q = lum(shareG[i]) / std::max(double(lum(given_[i])), 1e-9); share2[i] += q; varied[i] += q > 2; }
        }
        if (k >= warm_)
        {
            if (!(dimP > 0)) { u32 n = 0; for (u32 i = 0; i < N; i++) if (what[i] == 0) { dimP += lum(plainG[i]); n++; } dimP = .05 * dimP / std::max(n, 1u) + 1e-9; }
            for (u32 i = 0; i < N; i++) if (what[i] == 0) { logP[i] += log(lum(plainG[i]) + dimP); logO[i] += log(lum(own[i]) + dimP); }
            putFrames++;
        }
        if (k + 1 != num("warm") + num("frames")) return;
        // (By the middle of a place's light in all these frames, tiles of 8 x 8.)
        struct Row { double own = 0, plain = 0, one = 0, two = 0, toned[3] = {}, over = 0, fp = 0, fo = 0; u32 n = 0; }; std::map<int, Row> rows; double all_ = 0; u32 n_ = 0; for (u32 i = 0; i < N; i++) if (what[i] == 0) { all_ += lum(ownSum[i]) / putFrames; n_++; } all_ /= std::max(n_, 1u);
        for (u32 y = 0; y + 8 <= H; y += 8) for (u32 x = 0; x + 8 <= W; x += 8)
        {
            Row r; bool in = true; auto tone = [&](double v) { v = v / all_ * .12; return v / (1 + .4 * v) > 1 ? 1. : v / (1 + .4 * v); };
            for (u32 j = 0; j < 64; j++) { u32 i = (y + j / 8) * W + x + j % 8; if (what[i] != 0) { in = false; break; } V m1 = {given_[i].x * back1[i].x, given_[i].y * back1[i].y, given_[i].z * back1[i].z}, m2 = {given_[i].x * back2[i].x, given_[i].y * back2[i].y, given_[i].z * back2[i].z}; double o = lum(ownSum[i]) / putFrames; r.own += o; r.plain += lum(plainSum[i]) / putFrames; r.one += lum(m1); r.two += lum(m2); r.toned[0] += tone(o); r.toned[1] += tone(lum(m1)); r.over += varied[i] / putFrames; r.fp += exp(logP[i] / putFrames) - dimP; r.fo += exp(logO[i] / putFrames) - dimP; }
            if (!in) continue; int c = int(floor(log2(std::max(r.own / 64 / all_, 1e-3)))); Row& q = rows[c]; q.own += r.own; q.plain += r.plain; q.one += r.one; q.two += r.two; q.toned[0] += r.toned[0]; q.toned[1] += r.toned[1]; q.over += r.over / 64; q.fp += r.fp; q.fo += r.fo; q.n++;
        }
        { double a = 0, b = 0, c = 0, d = 0; for (u32 i = 0; i < N; i++) if (what[i] == 0) { V m = {expf(logs3[i].x) - 1e-3f, expf(logs3[i].y) - 1e-3f, expf(logs3[i].z) - 1e-3f}; a += lum(ownSum[i]) / putFrames; b += lum(plainSum[i]) / putFrames; c += lum(V{m.x * back3[i].x, m.y * back3[i].y, m.z * back3[i].z}); d += lum(V{m.x * back4[i].x, m.y * back4[i].y, m.z * back4[i].z}); } printf("behind logarithms: given %.3f, put back as it was %.3f, with what is known %.3f of ours\n", b / a, c / a, d / a); }
        Row s_; for (auto& [c, r] : rows) { printf("putback light 2^%d: %u tiles, given %.3f, put back %.3f, with no bounds %.3f, as the eye sees it %.3f, share above 2 in %.3f; left of what flickers: given %.3f, with grain %.3f\n", c, r.n, r.plain / r.own, r.one / r.own, r.two / r.own, r.toned[1] / r.toned[0], r.over / r.n, r.fp / r.plain, r.fo / r.own); s_.own += r.own; s_.plain += r.plain; s_.one += r.one; s_.two += r.two; }
        printf("putback all: given %.3f, put back %.3f, with no bounds %.3f\n", s_.plain / s_.own, s_.one / s_.own, s_.two / s_.own);
        vector<V> p1(N, V{0, 0, 0}), p2 = p1, p3 = p1; for (u32 i = 0; i < N; i++) if (what[i] == 0) { p1[i] = ownSum[i] * (1.f / putFrames); p2[i] = plainSum[i] * (1.f / putFrames); p3[i] = {given_[i].x * back1[i].x, given_[i].y * back1[i].y, given_[i].z * back1[i].z}; }
        save("own-" + which, p1, 1); save("given-" + which, p2, 1); save("putback-" + which, p3, 1);
    };
    doing = "light";
    // Ours.
    vector<V> lit, gleam, sumLit(N, V{0, 0, 0}), sumGleam(N, V{0, 0, 0}); vector<double> sq(N, 0), sqGleam(N, 0), step2(N, 0), block(N, 0), blocks(N, 0); vector<V> before; vector<double> byLog(N, 0); double leastSum = 0; u32 inBlock = 0, manyBlocks = 0;
    u32 warm = num("warm"), frames = num("frames"); double answered = 0, asked = 0, went = 0, heavy = 0, cellsLit = 0, cellsAsked = 0; t0 = GetTickCount64(); u32 bad = 0;
    // The camera comes from somewhere and stops at the scene's own place in frame "flies". What it sees in the first frames there against the mean of the last ones, when
    // all is settled, by tiles of 8 x 8: patches and light that lags behind, which a denoiser leaves, and no lone dots, which it does not.
    const V goal = s.eye; V from = {0, 0, 0}; sscanf(keys["from"].c_str(), "%f,%f,%f", &from.x, &from.y, &from.z);
    std::map<u32, std::pair<vector<V>, vector<V>>> arrived;
    auto shake = [&]() { if (keys["jitter"] == "0") return false; auto halton = [](u32 i, u32 b) { float f = 1, r = 0; while (i) { f /= b; r += f * (i % b); i /= b; } return r - .5f; }; jx = halton(tick % 32 + 1, 2); jy = halton(tick % 32 + 1, 3); look(); return true; };
    if (keys.count("tick")) tick += num("tick");
    for (u32 k = 0; k < warm + frames; k++)
    {
        // (All that glows turns another colour: red is green from then on.)
        if (keys.count("swap") && k == num("swap"))
        {
            for (size_t i = 0; i < s.boxes.size(); i++) { V& g = s.boxes[i].glow; std::swap(g.x, g.y); records[i * 29 + 7] = bits(g.x); records[i * 29 + 8] = bits(g.y); }
            ID3D12Resource* other = filled(records.data(), records.size() * 4); begin(); list->CopyBufferRegion(recordBuf, 0, other, 0, records.size() * 4); run(); other->Release();
        }
        const bool wet_ = which == "neon" || which == "avenue" || which.rfind("cars", 0) == 0;
        tick++; flying = num("flies") && k <= num("flies"); if (flying) { s.eye = goal + from * (1.f - float(k) / num("flies")); placed(); } bool moved = shake(); if (flying && !moved) look(); frame(tick, moved || flying || k == 0);
        timed = k + 4 >= warm + frames || (k < 2 && keys.count("each")); u64 b = GetTickCount64(); light(); if (k < 3) printf("frame %u: %.1f s\n", k, (GetTickCount64() - b) / 1000.0);
        const u32* extra = fetch(lit, gleam);
        for (u32 i = 0; i < N; i++) if (!finite(lit[i]) || !finite(gleam[i])) { bad++; lit[i] = gleam[i] = {0, 0, 0}; }
        showed(tick, lit, gleam);
        if (num("flies") && k >= num("flies")) { u32 n = k - num("flies"); if (n == 0 || n == 1 || n == 2 || n == 4 || n == 8 || n == 16) arrived[n] = {lit, gleam}; }
        if (which == "avenue" ? k == 30 || (k >= warm && (k - warm) % 12 == 0) : wet_ && k >= 8 && !keys.count("putback") && (k % 2 == 0 || studs_ > 0 || (keys.count("swap") && k >= num("swap") && k < num("swap") + 6))) patches(k, gleam);
        if (k >= 8) flash(k, lit, gleam);
        if (!plainG.empty()) putback(k, gleam);
        if (which == "neon" && (k + 1 == warm + frames || k == 62 || k == 50)) for (float x : {.04f, .16f, .5f, .8f}) for (float y : {.72f, .93f}) tells(k, u32(x * W), u32(y * H), gleam);
        // What of it is left to who takes the mean of logarithms, as the eye sees it, of 8 x 8 pixels over all these frames: a denoiser that learned on pictures does about that.
        if (which == "neon" && k >= warm)
        {
            if (logs.empty()) { logs.assign(3 * N, 0.0); vector<V> t = mirrored(); double a = 0; u32 n = 0; for (u32 i = 0; i < N; i++) if (what[i] == 0) { a += lum(t[i]); n++; } usual_ = a / std::max(n, 1u); }
            for (u32 i = 0; i < N; i++) logs[i] += log(lum(gleam[i]) + .05 * usual_);
            if (k + 8 >= warm + frames) { vector<V> t = mirrored(); for (u32 i = 0; i < N; i++) { logs[N + i] += log(lum(t[i]) + .05 * usual_) / 8; logs[2 * N + i] += lum(t[i]) / 8; } }
        }
        if (k == 0) printf("first frame %.1f s; words that were no views:", (GetTickCount64() - t0) / 1000.0), [&] { for (int j = 0; j < 32; j++) printf(" %x", extra[24 + j]); printf("\n"); }();
        if (k == warm - 1) printf("warm after %.1f s\n", (GetTickCount64() - t0) / 1000.0);
        if (k < warm) continue;
        answered += extra[0]; cellsLit += extra[56]; cellsAsked += extra[57]; asked += extra[4]; went += extra[13]; heavy += extra[12];
        for (u32 i = 0; i < N; i++)
        {
            sumLit[i] = sumLit[i] + lit[i]; sumGleam[i] = sumGleam[i] + gleam[i]; double l = lum(lit[i]), g = lum(gleam[i]); sq[i] += l * l; sqGleam[i] += g * g;
            if (!before.empty()) { double d = l - lum(before[i]); step2[i] += d * d; }
        }
        before = lit;
        // (What is left of the light to who takes the mean of logarithms of 3 x 3 pixels: "logs" in the table. Ray Reconstruction does about that where few ways find much.)
        {
            double usual = 0; u32 n = 0; for (u32 i = 0; i < N; i++) if (what[i] >= 0) { usual += lum(lit[i]); n++; } const double least = usual / std::max(n, 1u) * .002 + 1e-9; leastSum += least;
            for (u32 y = 0; y < H; y++) for (u32 x = 0; x < W; x++)
            {
                u32 i = y * W + x, m = 0; double a = 0; if (what[i] < 0) continue;
                for (int j = -1; j <= 1; j++) for (int q = -1; q <= 1; q++) { int c = int(x) + q, r = int(y) + j; if (c < 0 || r < 0 || c >= int(W) || r >= int(H) || what[u32(r) * W + u32(c)] != what[i]) continue; a += lum(lit[u32(r) * W + u32(c)]); m++; }
                byLog[i] += log(a / m + least);
            }
        }
        // (What a denoiser with a memory of some frames has left of the noise: how far the means of eight frames stray.)
        for (u32 i = 0; i < N; i++) block[i] += lum(lit[i]);
        if (++inBlock == 8) { inBlock = 0; manyBlocks++; for (u32 i = 0; i < N; i++) { double b = block[i] / 8; blocks[i] += b * b; block[i] = 0; } }
    }
    printf("%u frames %.1f s, a frame: %.0f rays of pixels, %.0f heavy, %.0f went on, %.0f by the picture; %.0f cells of %.0f; %u no numbers\n", warm + frames, (GetTickCount64() - t0) / 1000.0, asked / frames, heavy / frames, went / frames, answered / frames, cellsLit / frames, cellsAsked / frames, bad);
    if (!logs.empty())
    {
        double ours_ = 0, true_ = 0, oursAll = 0, trueAll = 0; for (u32 y = 0; y + 8 <= H; y += 8) for (u32 x = 0; x + 8 <= W; x += 8) { double a = 0, b = 0, c = 0, d = 0; bool in = true; for (u32 j = 0; j < 64; j++) { u32 i = (y + j / 8) * W + x + j % 8; if (what[i] != 0) in = false; a += logs[i] / frames / 64; b += logs[N + i] / 64; c += logs[2 * N + i] / 64; d += lum(sumGleam[i]) / frames / 64; } if (!in) continue; ours_ += exp(a) - .05 * usual_; true_ += exp(b) - .05 * usual_; trueAll += c; oursAll += d; }
        // (Each pixel by itself: what is left if only what comes and goes is lost, and what stands still is not.)
        double still = 0, stillTrue = 0, sumTrue = 0; for (u32 i = 0; i < N; i++) if (what[i] == 0) { still += exp(logs[i] / frames) - .05 * usual_; stillTrue += exp(logs[N + i]) - .05 * usual_; sumTrue += logs[2 * N + i]; }
        printf("left if only what flickers is lost: ours %.3f, the exact one's %.3f\n", still / sumTrue, stillTrue / sumTrue);
        printf("left to who goes by logarithms: ours %.3f, the exact one's %.3f, of the exact light; all of ours is %.3f of that\n", ours_ / trueAll, true_ / trueAll, oursAll / trueAll);
    }
    printf("flashes: %u tiles of %u pictures, %.4f of the mirrored light\n", flashes, warm + frames - 8, flashed / std::max(flashedOf, 1e-12));
    printf("ms of a frame:"); for (auto& t : times) printf(" %s %.0f", t.first.c_str(), t.second * 1000 / 4); printf("\n");
    for (u32 i = 0; i < N; i++) { sumLit[i] = sumLit[i] * (1.f / frames); sumGleam[i] = sumGleam[i] * (1.f / frames); }

    for (auto& [n, had] : arrived)
    {
        double sum[2] = {0, 0}, off[2] = {0, 0}, bias[2] = {0, 0}, far_[2] = {0, 0}; u32 tiles = 0;
        for (u32 y = 0; y + 8 <= H; y += 8) for (u32 x = 0; x + 8 <= W; x += 8)
        {
            double a[2] = {0, 0}, b[2] = {0, 0}; bool in = true; int first_ = what[y * W + x];
            for (u32 j = 0; j < 64; j++) { u32 i = (y + j / 8) * W + x + j % 8; if (what[i] < 0 || what[i] != first_) in = false; a[0] += lum(had.first[i]) / 64; b[0] += lum(sumLit[i]) / 64; a[1] += lum(had.second[i]) / 64; b[1] += lum(sumGleam[i]) / 64; }
            if (!in) continue;
            tiles++; for (int g = 0; g < 2; g++) { sum[g] += b[g]; bias[g] += a[g] - b[g]; double q = (a[g] - b[g]) / (b[g] + 1e-9); off[g] += (a[g] - b[g]) * (a[g] - b[g]); far_[g] += fabs(q) > .5 ? 1 : 0; }
        }
        printf("arrived +%u: light %.3f, tiles stray %.3f, %.1f %% of them by half; mirror %.3f, %.3f, %.1f %%\n", n, 1 + bias[0] / sum[0], sqrt(off[0] / tiles) / (sum[0] / tiles), 100 * far_[0] / tiles, 1 + bias[1] / std::max(sum[1], 1e-12), sqrt(off[1] / tiles) / std::max(sum[1] / tiles, 1e-12), 100 * far_[1] / tiles);
        if (n == 0) for (u32 y = 0; y < 6; y++) { for (u32 x = 0; x < 8; x++) { double a = 0, b = 0; for (u32 i = 0; i < N; i++) if (what[i] >= 0 && (i % W) * 8 / W == x && (i / W) * 6 / H == y) { a += lum(had.first[i]); b += lum(sumLit[i]); } if (b > 0) printf(" %.2f (%.3f)", a / b, b * 48 / N); else printf("  --         "); } printf("\n"); }
    }
    { double a = 0, g = 0, v = 0; u32 n = 0; for (u32 i = 0; i < N; i++) if (what[i] >= 0) { double m = lum(sumLit[i]); a += m; g += lum(sumGleam[i]); v += std::max(sq[i] / frames - m * m, 0.0); n++; } printf("light %.4f noise %.3f mirror %.4f\n", a / n, sqrt(v / n) / (a / n), g / n); }
    // And the reference, if nobody has it yet for this scene.
    vector<V> truth(N, V{0, 0, 0}), truthGleam(N, V{0, 0, 0}); string base = keys.count("base") ? which + "-" + keys["base"] : which, kept_ = out + "/" + base + "-truth.bin", keptG = out + "/" + base + "-truthg.bin";
    if (!num("truth"))
    {
        // (No reference: this is what others are compared with, by "base".)
        string me = out + "/" + which + "-" + (keys.count("name") ? keys["name"] : string("ours"));
        for (int g = 0; g < 2; g++) { FILE* f = fopen((me + (g ? "-truthg.bin" : "-truth.bin")).c_str(), "wb"); fwrite((g ? sumGleam : sumLit).data(), 12, N, f); fclose(f); }
        if (!keys.count("base")) { truth = sumLit; truthGleam = sumGleam; }
    }
    if (!num("truth") && !keys.count("base")) {}
    else
if (FILE* f = fopen(kept_.c_str(), "rb")) { fread(truth.data(), 12, N, f); fclose(f); f = fopen(keptG.c_str(), "rb"); fread(truthGleam.data(), 12, N, f); fclose(f); }
    else
    {
        if (lift != 0) { lift = 0; placed(); }
        program("truth"); t0 = GetTickCount64(); u32 many = num("truth"); u32 w[8]; memcpy(w, mode, 32); w[0] = keys.count("tb") ? num("tb") : 12; w[1] = 1; w[6] = bits(3500); w[7] = tune & ~(8u | 1u << 15);
        jx = jy = 0; if (keys["jitter"] != "0") look();
        for (u32 k = 0; k < many; k++)
        {
            tick++; frame(tick, k == 0);
            factsSet = false; begin(); bind(w); go("settings", 1, 1, 1); go("ready", 1, 1, 1); facts(); go("lent", 52, 1, 1); go("hints", 256, HINTS / 256, 1); go("grid", 6, 72, 1); go("starts", (W + 7) / 8, (H + 7) / 8, 1);
            // (The first by itself, with its time: a log that ends here says which of them hangs.)
            if (k == 0) { u64 a = GetTickCount64(); doing = "what truth needs"; run(); printf("before the reference %.1f s\n", (GetTickCount64() - a) / 1000.0); begin(); bind(w); doing = "truth"; }
            list->SetComputeRootUnorderedAccessView(4, sums->GetGPUVirtualAddress()); go("truth", (W + 7) / 8, (H + 7) / 8, 1); u64 b = GetTickCount64(); run(); if (k < 3) printf("reference frame %.1f s\n", (GetTickCount64() - b) / 1000.0);
        }
        fetch(truth, truthGleam); save(which + "-truth", truth, .35f); save(which + "-truthg", truthGleam, .35f); save(which + "-true", pictureOf(truth, truthGleam), 1);
        printf("reference: %u frames %.1f s\n", many, (GetTickCount64() - t0) / 1000.0);
    }
    string tag = which + "-" + (keys.count("name") ? keys["name"] : string("ours"));
    if (worstOf >= 0) { save(tag + "-patches", worstOurs, .35f); save(tag + "-true", worstTrue, .35f); }
    save(tag, pictureOf(sumLit, sumGleam), 1); save(tag + "-one", pictureOf(lit, gleam), 1); save(tag + "-light", sumLit, .35f); save(tag + "-gleam", sumGleam, .35f);

    // How they compare: all of it, each thing, each part of 8 x 6.
    auto told = [&](const char* name, std::function<bool(u32)> of) {
        double a = 0, b = 0, ga = 0, gb = 0, dim = 0, var = 0, step_ = 0, gvar = 0, off = 0, shows = 0, slow = 0; u32 n = 0; V ca = {0, 0, 0}, cb = {0, 0, 0};
        for (u32 i = 0; i < N; i++)
        {
            if (what[i] < 0 || !of(i)) continue;
            double m = lum(sumLit[i]), t = lum(truth[i]), g = lum(sumGleam[i]); n++; a += m; b += t; ga += g; gb += lum(truthGleam[i]); ca = ca + sumLit[i]; cb = cb + truth[i]; dim += std::max(exp(byLog[i] / frames) - leastSum / frames, 0.0);
            var += std::max(sq[i] / frames - m * m, 0.0); step_ += step2[i] / (frames - 1); gvar += std::max(sqGleam[i] / frames - g * g, 0.0); off += fabs(m - t); { double all1 = t + lum(sunny[i]) * s.exposure; shows += std::max(sq[i] / frames - m * m, 0.0) / std::max(all1 * all1, 1e-12); slow += std::max(blocks[i] / std::max(manyBlocks, 1u) - m * m, 0.0) / std::max(all1 * all1, 1e-12); }
        }
        if (!n) return;
        printf("%-10s %6u px  light %.4f true %.4f ratio %.3f (%.2f %.2f %.2f) off %.3f noise %.3f step %.3f seen %.3f slow %.3f logs %.3f | mirror %.4f true %.4f ratio %.3f noise %.3f\n", name, n, a / n, b / n, a / std::max(b, 1e-9), ca.x / std::max(cb.x, 1e-9f), ca.y / std::max(cb.y, 1e-9f), ca.z / std::max(cb.z, 1e-9f), off / std::max(b, 1e-9),
               sqrt(var / n) / std::max(b / n, 1e-9), sqrt(step_ / n) / std::max(b / n, 1e-9), sqrt(shows / n), sqrt(slow / n), dim / std::max(b, 1e-9), ga / n, gb / n, ga / std::max(gb, 1e-9), sqrt(gvar / n) / std::max(gb / n, 1e-9));
    };
    for (u32 c = 0; c < 48; c++) { if (c % 8 == 0) printf("mirror in parts:"); if (partTrue[c] > 0) printf(" %.2f (%.3f)", partOurs[c] / partTrue[c], partTrue[c] * 48 / N); else printf("  --         "); if (c % 8 == 7) printf("\n"); }
    printf("RESULT %s %s tune %08x\n", which.c_str(), tag.c_str(), tune);
    told("all", [](u32) { return true; });
    for (size_t b = 0; b < s.boxes.size(); b++) { char n[32]; snprintf(n, 32, "thing %zu", b); told(n, [&](u32 i) { return what[i] == int(b); }); }
    printf("parts:\n"); for (u32 y = 0; y < 6; y++) { for (u32 x = 0; x < 8; x++) { double a = 0, b = 0; for (u32 i = 0; i < N; i++) if (what[i] >= 0 && (i % W) * 8 / W == x && (i / W) * 6 / H == y) { a += lum(sumLit[i]); b += lum(truth[i]); } if (b > 0) printf(" %.2f", a / b); else printf("  -- "); } printf("\n"); }
    fflush(stdout); ExitProcess(0);
}
