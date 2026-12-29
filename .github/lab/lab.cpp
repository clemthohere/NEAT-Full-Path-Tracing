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
#include <array>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <functional>
#include <initializer_list>
#include <atomic>
#include <map>
#include <memory>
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
typedef uint8_t u8; typedef uint32_t u32; typedef uint64_t u64;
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
static V unpacked(u32 v) { return unoct((v & 65535) / 65535.f, (v >> 16) / 65535.f); }
static u32 pack9(V c)
{
    c = {std::min(std::max(c.x, 0.f), 65000.f), std::min(std::max(c.y, 0.f), 65000.f), std::min(std::max(c.z, 0.f), 65000.f)};
    float m = std::max(1.52587891e-05f, std::max(c.x, std::max(c.y, c.z)));
    u32 e = (bits(m) + 125845504u) & 2139095040u; float b = real(e);
    return ((e << 4) + 268435456u) | (bits(b + c.z) << 18) | ((bits(b + c.y) & 511u) << 9) | (bits(b + c.x) & 511u);
}

// ------------------------------------------------------------- the scene
enum { SEEN = 1, MET = 2 }; // in the picture, in the rays' scene
struct Shape; // (face.h)
struct Box { V lo, hi, colour; float rough, mirror; int where; V glow = {0, 0, 0}; const char* name = ""; std::shared_ptr<Shape> shape; u32 number = 5, family = 0, mask = 255; int part = 0; }; // ("shape": no box, but that)
struct Light { V at, rgb; float size, radius; };
struct Scene
{
    vector<Box> boxes; vector<Light> lights;
    V eye, look; float fov = 65;
    V sun = {0, 0, 1}, sunny = {0, 0, 0}, high = {0, 0, 0}, low = {0, 0, 0};
    float exposure = 1; struct Turned { V at = {0, 0, 0}; float c = 1, s = 0; V in(V p) const { p = p - at; return {p.x * c + p.y * s, p.y * c - p.x * s, p.z}; } V out(V p) const { return V{p.x * c - p.y * s, p.x * s + p.y * c, p.z} + at; } } who; // (where somebody's head is, and how turned)
};
static void wallWithHole(Scene& s, float x0, float x1, float y0, float y1, float z0, float z1, float hy0, float hy1, float hz0, float hz1, V c)
{
    s.boxes.push_back({{x0, y0, z0}, {x1, hy0, z1}, c, .8f, 0, 3}); s.boxes.push_back({{x0, hy1, z0}, {x1, y1, z1}, c, .8f, 0, 3});
    s.boxes.push_back({{x0, hy0, z0}, {x1, hy1, hz0}, c, .8f, 0, 3}); s.boxes.push_back({{x0, hy0, hz1}, {x1, hy1, z1}, c, .8f, 0, 3});
}
#include "face.h"
static Scene sceneOf(const string& name, const Asked& asked)
{
    if (name.rfind("face", 0) == 0) return faceScene(name, asked);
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
struct Seen { int box = -1; float t = 1e30f; V n = {0, 0, 0}, runs = {0, 0, 0}; int piece = 0; };
static Seen cast(const Scene& s, V o, V d, int whom, float from = 0, bool any = false, float most = 1e30f)
{
    Seen best; best.t = most;
    for (size_t i = 0; i < s.boxes.size(); i++)
    {
        const Box& b = s.boxes[i];
        if (!(b.where & whom)) continue;
        if (b.shape) { V n, runs; int k = b.shape->cast(o, d, from, best.t, n, runs, any); if (k >= 0) { best.box = int(i); best.n = n; best.runs = runs; best.piece = k; if (any) return best; } continue; }
        float t0 = -1e30f, t1 = 1e30f; int axis = 0;
        const float *lo = &b.lo.x, *hi = &b.hi.x, *p = &o.x, *w = &d.x; bool out = false;
        for (int k = 0; k < 3; k++)
        {
            if (fabsf(w[k]) < 1e-12f) { if (p[k] < lo[k] || p[k] > hi[k]) out = true; continue; }
            float a = (lo[k] - p[k]) / w[k], c = (hi[k] - p[k]) / w[k]; if (a > c) std::swap(a, c);
            if (a > t0) { t0 = a; axis = k; } t1 = std::min(t1, c);
        }
        if (out || t0 > t1 || t0 <= from || t0 >= best.t) continue;
        best.box = int(i); best.t = t0; float n[3] = {0, 0, 0}; n[axis] = w[axis] > 0 ? -1.f : 1.f; best.n = {n[0], n[1], n[2]}; if (any) return best;
    }
    if (best.box < 0) best.t = 1e30f;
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
    // (The software card can fall over inside a program: this says how and where, before the card hides it.)
    AddVectoredExceptionHandler(1, [](EXCEPTION_POINTERS* e) -> LONG {
        static std::atomic<int> said = 0; auto* r = e->ExceptionRecord; u32 code = u32(r->ExceptionCode);
        if ((code == 0xC0000005 || code == 0xC00000FD || code == 0xC000001D || code == 0xC0000094 || code == 0xE06D7363) && said++ < 6)
        {
            HMODULE m = nullptr; char name[260] = "no module, so a program's own code"; GetModuleHandleExA(6, (const char*)r->ExceptionAddress, &m); if (m) GetModuleFileNameA(m, name, 260);
            ULONG_PTR low = 0, high = 0; GetCurrentThreadStackLimits(&low, &high); char here;
            printf("\nFELL OVER %08x at %p (%s + %llx), of %p, %llu KB of %llu KB of stack used, during %s\n", code, r->ExceptionAddress, name, m ? (unsigned long long)((char*)r->ExceptionAddress - (char*)m) : 0ull,
                r->NumberParameters > 1 ? (void*)r->ExceptionInformation[1] : nullptr, (unsigned long long)(high - (ULONG_PTR)&here) / 1024, (unsigned long long)(high - low) / 1024, doing);
        }
        return EXCEPTION_CONTINUE_SEARCH;
    });
    SetUnhandledExceptionFilter([](EXCEPTION_POINTERS* e) -> LONG {
        HMODULE m = nullptr; char n[MAX_PATH] = ""; GetModuleHandleExA(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, (LPCSTR)e->ExceptionRecord->ExceptionAddress, &m); GetModuleFileNameA(m, n, MAX_PATH);
        printf("CRASH %08lx at %s+%llx, during %s\n", (unsigned long)e->ExceptionRecord->ExceptionCode, n, (unsigned long long)((char*)e->ExceptionRecord->ExceptionAddress - (char*)m), doing); ExitProcess(3); });
    if (argc < 4) return 1;
    string programs = argv[1], which = argv[2], out = argv[3];
    std::map<string, string> keys = {{"w", "320"}, {"h", "180"}, {"warm", "40"}, {"narrowhair", ".02"}, {"truthmost", "420"}, {"frames", "48"}, {"truth", "128"}, {"off", ""}, {"on", ""}, {"picture", "clean"}, {"bounces", "6"}, {"samples", "1"}, {"picks", "1"}, {"cells", "48"}, {"jitter", "0"}, {"flies", "0"}, {"from", "-20,0,0"}, {"pores", "2"}, {"relief", "1"}, {"narrow", "0.5"}, {"narrowpow", "1"}, {"narrowrays", "64"}, {"skip", ""}, {"strands", "0"}, {"exact", "128"}, {"locks", "900"}, {"hairs", "32"}, {"beside", "1"}, {"order", "0"}, {"measure", "exact"}, {"slices", "6"}, {"looks", "8"}, {"reach", ".4"}, {"most", "100"}, {"fall", "2"}, {"hanging", "0"}, {"fov", "0"}, {"at", ""}, {"lamp", ""}, {"more", "0"}, {"sunny", "1"}, {"round", "0"}, {"dist", "0"}, {"hair", ""}};
    const bool given_narrow = [&] { for (int i = 4; i < argc; i++) if (!strncmp(argv[i], "narrow=", 7)) return true; return false; }();
    for (int i = 4; i < argc; i++) { string a = argv[i]; size_t e = a.find('='); if (e != string::npos) keys[a.substr(0, e)] = a.substr(e + 1); }
    auto num = [&](const char* k) { return u32(atoi(keys[k].c_str())); };
    auto real_ = [&](const char* k) { return float(atof(keys[k].c_str())); };
    if (keys.count("scene")) which = keys["scene"]; // (several scenes in one line, on one computer: "face | name=a ; scene=facenoon name=a")
    const bool somebody = which.rfind("face", 0) == 0;
    // (With somebody there the software card made the reference's program in a minute and a half and then sat on its first picture for more than a quarter of an hour. So this computer's own rays are
    // the reference unless a line asks for another.)
    { bool asked = false, ways = false; for (int i = 4; i < argc; i++) { asked |= !strncmp(argv[i], "truth=", 6); ways |= !strncmp(argv[i], "exact=", 6); } if (somebody && !asked) keys["truth"] = "exact"; if (keys["truth"] == "exact" && !ways) keys["exact"] = "512"; }
    const u32 W = num("w"), H = num("h"), N = W * H;
    const std::map<string, u32> parts = {{"misty", 1}, {"half", 2}, {"shown", 8}, {"signs", 64}, {"glossy", 128}, {"glints", 1u << 13}, {"light", 1u << 15}, {"cover", 1u << 21}, {"through", 1u << 24}, {"alike", 1u << 27}, {"glitter", 1u << 29}, {"wet", 1u << 30}, {"rests", 1u << 23}};
    u32 tune = 1 | 8 | 64 | 128 | 16u << 8 | 1u << 13 | 1u << 15 | 1u << 27 | 1u << 29 | 1u << 30 | 1u << 23;
    if (somebody) tune |= 1u << 24 | 4u << 16; // (as in the title: light comes through people, and the measure of narrow places counts a quarter on what is nobody)
    if (keys.count("narrows")) tune = (tune & ~(31u << 16)) | num("narrows") << 16;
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
    // ("with=flesh:flesh_a,mix:mix_b": another make of a program in its place. compile.ps1 needs a row for it, with a name that has a "_": see build.sh.)
    auto fileOf = [&](const string& n) { string all_ = "," + keys["with"] + ","; size_t at = all_.find("," + n + ":"); if (at == string::npos) return n; at += n.size() + 2; return all_.substr(at, all_.find(',', at) - at); };
    auto program = [&](const char* n) {
        vector<char> code = file(programs + "/" + fileOf(n) + ".dxil"), had; string kept = programs + "/" + fileOf(n) + ".made";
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
    auto there = [&](const string& programs, const char* n) { FILE* f = fopen((programs + "/" + fileOf(n) + ".dxil").c_str(), "rb"); if (f) fclose(f); else printf("no %s\n", n); return f != nullptr; };
    // ("flesh" in two halves, where patch.sh could make them: the software card falls over in the whole one. "whole=1" is that all the same.)
    const bool halves = somebody && !keys.count("whole") && fileOf("flesh") == "flesh" && [&] { FILE* f = fopen((programs + "/flesh_hair.dxil").c_str(), "rb"); if (f) fclose(f); return f != nullptr; }();
    {
        // (The long ones first, four at a time.)
        static const char* names[] = {"truth", "goOn", "shadeHeavy", "shade", "mix", "settle", "aim", "leafSun", "look", "ways", "shoot", "choose", "signsNear", "starts", "signs", "cellsSettle", "cellsAim", "hints", "cellsFind", "grid", "lent", "evenFind", "even", "settings", "ready", "tally", "tallyMore", "lampsGive", "glitterGive", "settleGleam", "tellFacts", "flesh", "flesh_skin", "flesh_hair", "skin"};
        std::atomic<size_t> next_ = keys.count("only") ? 0 : 1; vector<std::thread> crew;
        for (int k = 0; k < 4; k++) crew.emplace_back([&]() { for (size_t i; (i = next_++) < sizeof(names) / sizeof(names[0]);) if (!(!strcmp(names[i], "flesh") ? halves : !strncmp(names[i], "flesh_", 6) && !halves) && there(programs, names[i])) program(names[i]); });
        for (auto& c : crew) c.join();
    }
    if (keys.count("only")) { printf("all programs %.1f s\n", (GetTickCount64() - t0) / 1000.0); ExitProcess(0); }
    printf("programs: %.1f s\n", (GetTickCount64() - t0) / 1000.0);
    D3D12_INDIRECT_ARGUMENT_DESC arg = {}; arg.Type = D3D12_INDIRECT_ARGUMENT_TYPE_DISPATCH; D3D12_COMMAND_SIGNATURE_DESC sd = {}; sd.ByteStride = 12; sd.NumArgumentDescs = 1; sd.pArgumentDescs = &arg;
    ID3D12CommandSignature* indirect; MUST(dev->CreateCommandSignature(&sd, nullptr, IID_PPV_ARGS(&indirect)));

    doing = "scene";
    // The scene: a structure for each box, in the camera's place.
    Asked asked_; asked_.locks = num("locks"); asked_.each = num("hairs"); asked_.beside = real_("beside"); asked_.hanging = num("hanging"); { V c; if (sscanf(keys["hair"].c_str(), "%f,%f,%f", &c.x, &c.y, &c.z) == 3) asked_.hair = c; } Scene s = sceneOf(which, asked_); // ("hair=r,g,b": its colour)
    if (somebody) aroundThem(s, real_("round"), real_("dist")); // ("dist=2.5 round=204": the camera so far from the head, behind it: face.h)
    // ("at=x,y,z": the camera looks there, from the middle of the head; "fov": how wide.)
    { V a; if (sscanf(keys["at"].c_str(), "%f,%f,%f", &a.x, &a.y, &a.z) == 3) s.look = s.who.out(a); if (real_("fov") > 0) s.fov = real_("fov"); s.sunny = s.sunny * real_("sunny"); if (!s.lights.empty() && sscanf(keys["lamp"].c_str(), "%f,%f,%f", &a.x, &a.y, &a.z) == 3) s.lights[0].at = a; { const V at_[] = {{-2.2f, -1.5f, 2.6f}, {2.5f, .5f, 2.9f}, {.4f, -2.4f, 2.2f}, {-1.5f, 2.2f, 2.8f}}; for (u32 k = 0; k < std::min(num("more"), 4u); k++) s.lights.push_back({at_[k], {40, 34, 26}, .06f, 20}); } } // ("lamp=x,y,z": where the first lamp is) // ("sunny=5": the sun so much stronger beside all else, as in a dark street)
    if (somebody) for (const Box& b : s.boxes) if (b.shape) printf("%s: %zu pieces\n", b.name, b.shape->pieces());
    // (All black but what glows: the ground mirrors that alone then, which is what is worked out for it.)
    if (keys.count("dark")) for (Box& b : s.boxes) if (!(lum(b.glow) > 0)) b.colour = {0, 0, 0};
    V fwd = norm(s.look - s.eye), right = norm(cross(fwd, {0, 0, 1})), up = cross(right, fwd);
    float tanx = tanf(s.fov * .5f * 3.14159265f / 180), tany = tanx * float(H) / float(W);
    vector<D3D12_RAYTRACING_INSTANCE_DESC> things, late; vector<u32> pool, offsets, records, lateAt; // ("late": what only the reference has)
    vector<ID3D12Resource*> kept;
    for (size_t i = 0; i < s.boxes.size(); i++)
    {
        const Box& b = s.boxes[i];
        vector<V> at; vector<u32> facing;
        auto faces_ = [&](V m) { float ox, oy; oct(m, ox, oy); facing.push_back(u32(uint16_t(int16_t(roundf(ox * 32767)))) | u32(uint16_t(int16_t(roundf(oy * 32767)))) << 16); };
        // (With "strands" the hair is in the reference's scene, too: each stretch of a hair a flat ribbon that lies anyhow, as wide as gives it a round one's shade on the mean.)
        const bool strands_ = b.shape && b.part == OF_HAIR && num("strands");
        if (strands_) for (const Thread& h : b.shape->threads)
        {
            V run = norm(h.b - h.a), t = norm(cross(run, fabsf(run.z) < .9f ? V{0, 0, 1} : V{1, 0, 0})), k = cross(run, t); float a = 6.2831853f * float(mixed(h.id * 31u + u32(facing.size())) >> 8) / 16777216.f; V side = t * cosf(a) + k * sinf(a), m = cross(run, side), p = side * (h.ra * 1.5707963f), q = side * (h.rb * 1.5707963f);
            for (V v : {h.a - p, h.a + p, h.b - q, h.a + p, h.b + q, h.b - q}) at.push_back(v); faces_(m); faces_(m);
        }
        if (b.shape && (b.where & MET)) for (size_t k = 0; k + 2 < b.shape->tri.size(); k += 3) { V x = b.shape->at[b.shape->tri[k]], y = b.shape->at[b.shape->tri[k + 1]], z = b.shape->at[b.shape->tri[k + 2]], m = cross(y - x, z - x); float l = sqrtf(dot(m, m)); at.push_back(x); at.push_back(y); at.push_back(z); faces_(l > 1e-14f ? m * (1 / l) : V{0, 0, 1}); }
        if (!b.shape) for (int k = 0; k < 3; k++) for (int side = 0; side < 2; side++)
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
        if ((b.where & MET) || strands_)
        {
            ID3D12Resource* corners = filled(at.data(), at.size() * 12);
            D3D12_RAYTRACING_GEOMETRY_DESC g = {}; g.Type = D3D12_RAYTRACING_GEOMETRY_TYPE_TRIANGLES; g.Flags = D3D12_RAYTRACING_GEOMETRY_FLAG_OPAQUE;
            g.Triangles.VertexFormat = DXGI_FORMAT_R32G32B32_FLOAT; g.Triangles.VertexCount = UINT(at.size()); g.Triangles.VertexBuffer = {corners->GetGPUVirtualAddress(), 12};
            D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS in = {}; in.Type = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_BOTTOM_LEVEL; in.Flags = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_PREFER_FAST_TRACE; in.NumDescs = 1; in.DescsLayout = D3D12_ELEMENTS_LAYOUT_ARRAY; in.pGeometryDescs = &g;
            ID3D12Resource* body = structure(in); kept.push_back(body);
            D3D12_RAYTRACING_INSTANCE_DESC t = {}; t.Transform[0][0] = t.Transform[1][1] = t.Transform[2][2] = 1; t.Transform[0][3] = -s.eye.x; t.Transform[1][3] = -s.eye.y; t.Transform[2][3] = -s.eye.z;
            t.InstanceID = UINT(i << 10); t.InstanceMask = b.mask; t.InstanceContributionToHitGroupIndex = UINT(i); t.AccelerationStructure = body->GetGPUVirtualAddress();
            if (strands_) { t.Flags = D3D12_RAYTRACING_INSTANCE_FLAG_TRIANGLE_CULL_DISABLE; late.push_back(t); lateAt.push_back(u32(pool.size() * 4)); }
            else { things.push_back(t); offsets.push_back(u32(pool.size() * 4)); }
        }
        pool.push_back(1); pool.push_back(0); pool.push_back(u32(facing.size())); pool.insert(pool.end(), facing.begin(), facing.end());
        // Its record: a plain thing (family 0) of one colour, a picture of one pixel.
        u32 r[29] = {}; r[0] = (lum(b.glow) > 0 ? 158u : b.number) << 22 | b.family; r[7] = bits(b.glow.x); r[8] = bits(b.glow.y); r[9] = bits(b.glow.z); r[13] = 200 + u32(i); r[17] = bits(1); r[18] = bits(1); records.insert(records.end(), r, r + 29);
    }
    records.resize(records.size() + 29 * 32); // (some programs look at the first few whatever there is)
    ID3D12Resource* named = filled(things.data(), things.size() * sizeof(D3D12_RAYTRACING_INSTANCE_DESC));
    D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS tin = {}; tin.Type = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_TOP_LEVEL; tin.Flags = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_PREFER_FAST_TRACE; tin.NumDescs = UINT(things.size()); tin.DescsLayout = D3D12_ELEMENTS_LAYOUT_ARRAY; tin.InstanceDescs = named->GetGPUVirtualAddress();
    ID3D12Resource* scene = structure(tin);
    // (The camera moves on: everything stands somewhere else for it.)
    ID3D12Resource* again = nullptr;
    auto placed = [&]() {
        if (!again) { D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO info = {}; dev->GetRaytracingAccelerationStructurePrebuildInfo(&tin, &info); again = own(std::max<u64>(info.ScratchDataSizeInBytes, 256)); }
        for (auto& t : things) { t.Transform[0][3] = -s.eye.x; t.Transform[1][3] = -s.eye.y; t.Transform[2][3] = -s.eye.z; }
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
    float jx = 0, jy = 0; V zaxis = fwd; vector<u32> coned; // (the measure of narrow places, once it is known: "narrows")
    // "grain": the road is no mirror's plane: stones a few pixels large each lean another way, less so where a pixel has many of them.
    const float grain_ = keys.count("grain") ? float(atof(keys["grain"].c_str())) : 0.f; vector<V> leans(N, V{0, 0, 1});
    auto stones = [&](float x, float y, u32 which) { auto at = [&](int i, int j) { u32 h = u32(i) * 0x9e3779b1u ^ u32(j) * 0x85ebca77u ^ which * 0xc2b2ae3du; h ^= h >> 15; h *= 0x2c1b3c6du; h ^= h >> 12; h *= 0x297a2d39u; h ^= h >> 15; return float(h >> 8) / 8388608.f - 1.f; };
        int i = int(floorf(x)), j = int(floorf(y)); float u = x - i, v = y - j; u = u * u * (3 - 2 * u); v = v * v * (3 - 2 * v); return (at(i, j) * (1 - u) + at(i + 1, j) * u) * (1 - v) + (at(i, j + 1) * (1 - u) + at(i + 1, j + 1) * u) * v; };
    auto leaning = [&](V p, V n, float deep_) { if (!(grain_ > 0)) return n; float wide = deep_ * 2 * tanx / W, sx = 0, sy = 0; for (float cell : {.06f, .2f}) { float a = grain_ * 1.5f / sqrtf(1 + wide * wide / (cell * cell)); sx += a * stones(p.x / cell, p.y / cell, 1); sy += a * stones(p.x / cell, p.y / cell, 2); } return norm(V{sx, sy, 1}); };
    const bool film_ = keys.count("film") != 0;
    // Of somebody: which way the surface faces without its fine relief, what of them it is, how light its colour is there, and for hair the way it runs and its colour as "matter" keeps them.
    vector<V> plain(N, V{0, 0, 0}), tint(N, V{1, 1, 1}); vector<u8> whose(N, 0), glows_(N, 0); vector<u32> stuff(N, 0), dye(N, 0); const float pores = real_("pores"), relief = real_("relief"), narrow = real_("narrow");
    auto rows = [&](std::function<void(u32)> of) { std::atomic<u32> next_{0}; vector<std::thread> crew; for (int k = 0; k < 4; k++) crew.emplace_back([&]() { for (u32 y; (y = next_++) < H;) of(y); }); for (auto& c : crew) c.join(); };
    auto look = [&]() {
        zaxis = fwd + right * (jx * 2 / W * tanx) + up * (jy * 2 / H * tany);
        rows([&](u32 y) { for (u32 x = 0; x < W; x++)
        {
            float nx = (x + .5f) / W * 2 - 1, ny = 1 - (y + .5f) / H * 2; u32 i = y * W + x;
            V d = right * (nx * tanx) + up * (ny * tany) + zaxis; Seen h = cast(s, s.eye, d, SEEN);
            what[i] = h.box; deep[i] = h.box < 0 ? 0 : h.t; sunny[i] = {0, 0, 0};
            face[i * 4] = face[i * 4 + 1] = face[i * 4 + 2] = face[i * 4 + 3] = 0;
            if (h.box < 0) continue;
            if (h.box == 0 && grain_ > 0) h.n = leans[i] = leaning(s.eye + d * h.t, h.n, h.t);
            const Box& its = s.boxes[h.box]; const V place_ = s.eye + d * h.t; plain[i] = h.n; whose[i] = glows_[i] = 0; stuff[i] = dye[i] = 0; tint[i] = {1, 1, 1};
            if (its.shape)
            {
                const V q = s.who.in(place_); whose[i] = u8(partAt(its.part, q)); glows_[i] = u8(glowAt(its.part, q)); if (dot(h.n, d) > 0) { h.n = norm(h.n - d * (1.02f * dot(h.n, d) / dot(d, d))); plain[i] = h.n; } if ((whose[i] == FACE || whose[i] == THROAT) && q.z < -.088f && q.z > -.13f && h.n.z < -.35f) glows_[i] |= UNDER_CHIN;
                if (its.part == OF_HAIR)
                {
                    V runs = h.runs.z > 0 ? h.runs * -1 : h.runs, c = its.colour * (tint[i] = V{1, 1, 1} * (.72f + .56f * float(its.shape->threads[h.piece - its.shape->tri.size() / 3].id & 255) / 255)); float ox, oy; oct(runs, ox, oy);
                    stuff[i] = 0x4000000u | std::min(u32((ox * .5f + .5f) * 255 + .5f) | u32((oy * .5f + .5f) * 255 + .5f) << 8, 0xfffeu); dye[i] = u32(sqrtf(sat(c.x)) * 255 + .5f) | u32(sqrtf(sat(c.y)) * 255 + .5f) << 8 | u32(sqrtf(sat(c.z)) * 255 + .5f) << 16 | u32(its.rough * 255 + .5f) << 24;
                }
                else if (pores > 0) h.n = finely(q, h.n, std::max(pores * h.t * 2 * tanx / W, .0005f), its.part != OF_CLOTH, relief);
            }
            face[i * 4] = bits(h.t); face[i * 4 + 1] = packNormal(h.n); face[i * 4 + 2] = u32(s.boxes[h.box].rough * 127 + .5f); face[i * 4 + 3] = coned.empty() ? 0xffffffu : coned[i];
            // "film": the ground is dull and flat, and what mirrors lies on it, as water does.
            if (h.box == 0 && film_)
            {
                float ox, oy; oct(h.n, ox, oy); u32 faces = u32(roundf(sat(ox * .5f + .5f) * 4095)) | u32(roundf(sat(oy * .5f + .5f) * 4095)) << 12;
                face[i * 4 + 1] = packNormal({0, 0, 1}); face[i * 4 + 2] = u32(.85f * 127 + .5f) | 128u | faces << 8; face[i * 4 + 3] = 0x80ffffffu | u32(s.boxes[0].rough * 127 + .5f) << 24;
            }
            float nl = dot(h.n, s.sun);
            if (somebody)
            {
                // (By the picture's own shapes, hair and all, as the title's maps of shadows have them. On a hair it is as on a thread, which has no side.)
                if (stuff[i]) { float c = dot(h.runs, s.sun); nl = sqrtf(std::max(1 - c * c, 0.f)) * .7f; }
                if (nl > 0 && lum(s.sunny) > 0 && cast(s, place_ + plain[i] * 6e-4f, s.sun, SEEN, 0, true).box < 0) sunny[i] = s.sunny * (nl / 3.14159265f);
            }
            else if (nl > 0 && lum(s.sunny) > 0 && cast(s, s.eye + d * h.t + h.n * 1e-3f, s.sun, MET).box < 0) sunny[i] = s.sunny * (nl / 3.14159265f);
        } });
    };
    look();
    // The title's measure of narrow places (the last word of OFF_FG: the way that is open on the mean, as long as so much of all around is open): rays against what the picture has, strands
    // and all, by their cosine, as far as "narrow" says; those of hair begin "narrowhair" metres off, since the title's own sees a head of hair as one thing, not what lies between its strands; then evened a little over the pixels around, as one made of the picture alone is. (Once, for the camera's own place.)
    vector<float> openness(N, 1);
    // ("measure=title": as an engine makes it, by the horizon in the picture's own depth of half size, in which strands of hair are walls: "slices" ways around, "looks" on each side of each, "reach" metres
    // but no more than "most" pixels of the half size; what lies before by a "fall"th of the distance counts no more.)
    auto horizons = [&](vector<V>& cone) {
        const u32 hw = (W + 1) / 2, hh = (H + 1) / 2, S = num("slices"), T = num("looks"); vector<float> low(hw * hh); for (u32 y = 0; y < hh; y++) for (u32 x = 0; x < hw; x++) low[y * hw + x] = deep[std::min(y * 2, H - 1) * W + std::min(x * 2, W - 1)];
        auto dir_ = [&](float x, float y) { return right * ((x / W * 2 - 1) * tanx) + up * ((1 - y / H * 2) * tany) + zaxis; }; const float fall = real_("fall");
        rows([&](u32 y) { for (u32 x = 0; x < W; x++)
        {
            u32 i = y * W + x; if (what[i] < 0) continue; V n = plain[i], p = dir_(x + .5f, y + .5f) * deep[i], eye = norm(p * -1), sum = {0, 0, 0}; if (dot(n, eye) < 0) n = n * -1; float open_ = 0, all = 0; Dice u = {i * 2654435761u + 5}; const float t0 = u(), t1 = u(), most_ = std::min(2 * real_("most"), real_("reach") / std::max(deep[i] * 2 * tanx / W, 1e-6f));
            for (u32 a_ = 0; a_ < S; a_++)
            {
                float a = 3.14159265f * (a_ + t0) / S, wx = cosf(a), wy = sinf(a); V way = right * wx - up * wy, t = norm(way - eye * dot(way, eye)), axis = norm(cross(way, eye)), pn = n - axis * dot(n, axis); float pl = std::max(sqrtf(dot(pn, pn)), 1e-4f), co = sat(dot(pn, eye) / pl), g = acosf(co) * (dot(pn, t) < 0 ? 1.f : -1.f), sg = sinf(g), lim[2] = {-sg, sg}, h[2];
                // ("g": below 0 where the surface leans towards "t"; so what is open goes from g - 90 to g + 90 degrees, measured from the eye towards "-t".)
                for (int side = 0; side < 2; side++) { lim[side] = cosf(g + (side ? 1.5707963f : -1.5707963f)); h[side] = lim[side]; }
                for (int side = 0; side < 2; side++) for (u32 k = 0; k < T; k++)
                {
                    float v = (k + t1) / T, r = 1.3f + v * v * most_, q = side ? -1.f : 1.f; int px = int(floorf(x + .5f + q * r * wx)), py = int(floorf(y + .5f + q * r * wy)); if (px < 0 || py < 0 || px >= int(W) || py >= int(H)) continue; float z = low[u32(py / 2) * hw + u32(px / 2)]; if (!(z > 0)) continue;
                    V d = dir_(px / 2 * 2 + .5f, py / 2 * 2 + .5f) * z - p; float l = sqrtf(dot(d, d)); if (l < 1e-6f) continue; float f = fall * (z - deep[i]) / deep[i]; h[side] = std::max(h[side], dot(d, eye) / l + (lim[side] - dot(d, eye) / l) * sat(f * f));
                }
                float h0 = std::max(-acosf(std::min(h[0], 1.f)), g - 1.5707963f), h1 = std::min(acosf(std::min(h[1], 1.f)), g + 1.5707963f), mid = .5f * (h0 + h1);
                open_ += pl * .25f * (2 * co + 2 * (h0 + h1) * sg - cosf(2 * h0 - g) - cosf(2 * h1 - g)); all += pl * (co + g * sg); sum = sum + (eye * cosf(mid) - t * sinf(mid)) * pl;
            }
            cone[i] = norm(sum) * std::max(sat(open_ / std::max(all, 1e-6f)), .01f);
        } });
    };
    auto narrows = [&]() {
        if (!somebody && !given_narrow) return; vector<V> cone(N, V{0, 0, 0}); const u32 many = std::max(num("narrowrays"), 1u); const float power = real_("narrowpow"), off_ = std::min(real_("narrowhair"), .5f * narrow);
        const bool titles = keys["measure"] == "title"; if (titles) horizons(cone); else
        rows([&](u32 y) { for (u32 x = 0; x < W; x++)
        {
            u32 i = y * W + x; if (what[i] < 0) continue; V n = plain[i], sum = {0, 0, 0}; if (!(narrow > 0)) { cone[i] = n; continue; }
            V p = s.eye + (right * (((x + .5f) / W * 2 - 1) * tanx) + up * ((1 - (y + .5f) / H * 2) * tany) + zaxis) * deep[i] + n * 8e-4f, t = norm(cross(fabsf(n.z) < .9f ? V{0, 0, 1} : V{1, 0, 0}, n)), k = cross(n, t); u32 open_ = 0; Dice u = {i * 2654435761u};
            for (u32 j = 0; j < many; j++) { float r2 = (j + u()) / many, a = 2.39996323f * j + 6.2831853f * u(), r = sqrtf(r2); V d = t * (r * cosf(a)) + k * (r * sinf(a)) + n * sqrtf(std::max(1 - r2, 0.f)); if (cast(s, p, d, SEEN, stuff[i] ? off_ : 0.f, true, narrow).box < 0) { open_++; sum = sum + d; } }
            float l = sqrtf(dot(sum, sum)); cone[i] = open_ ? sum * (powf(float(open_) / many, power) / std::max(l, 1e-6f)) : n * .01f;
        } });
        rows([&](u32 y) { for (u32 x = 0; x < W; x++)
        {
            u32 i = y * W + x; if (what[i] < 0) continue; V sum = {0, 0, 0}; float all = 0, length_ = 0;
            for (int j = -2; j <= 2; j++) for (int k = -2; k <= 2; k++) { int q = int(x) + k, r = int(y) + j; if (q < 0 || r < 0 || q >= int(W) || r >= int(H)) continue; u32 o = u32(r) * W + u32(q); if (titles) { if (what[o] < 0 || abs(j) > 1 || abs(k) > 1 || fabsf(deep[o] - deep[i]) > .15f * deep[i]) continue; } else if (what[o] < 0 || (stuff[o] != 0) != (stuff[i] != 0) || fabsf(deep[o] - deep[i]) > .02f + .01f * deep[i] || (!stuff[i] && dot(plain[o], plain[i]) < .6f)) continue;
                float w = expf(-.25f * (j * j + k * k)); sum = sum + cone[o] * w; length_ += w * sqrtf(dot(cone[o], cone[o])); all += w; }
            // (As long as the lengths are on the mean: ways that differ do not make a place narrow.)
            float l = sqrtf(dot(sum, sum)); V c = sum * (length_ / std::max(all * l, 1e-6f)); openness[i] = length_ / std::max(all, 1e-6f); auto byte_ = [](float v) { return u32(sat(v * .5f + .5f) * 255 + .5f); }; face[i * 4 + 3] = (face[i * 4 + 3] & 0xff000000u) | byte_(c.x) | byte_(c.y) << 8 | byte_(c.z) << 16;
        } });
        coned.resize(N); for (u32 i = 0; i < N; i++) coned[i] = what[i] < 0 ? 0xffffffu : face[i * 4 + 3];
    };
    { u64 b = GetTickCount64(); narrows(); if (somebody) printf("narrow places: %.1f s\n", (GetTickCount64() - b) / 1000.0); }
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
            words(OFF_LAMP + i * LAMP_SIZE, {bits(at.x), bits(at.y), bits(at.z), bits(1 / (l.radius * l.radius)), bits(rgb.x), bits(rgb.y), bits(rgb.z), 0, bits(0), bits(0), bits(-1), bits(r2), bits(1), 0, 0, 0, half(l.size), 0, i, (0x1234567u * u32(1 + int(l.at.x * 10) + int(l.at.y * 1000))) & ~3u, bits(1), 0, 0, bits(lum(rgb) * r2)});
            words(OFF_CLIP + i * 256u, {half(1) << 16, bits(1 / (lum(rgb) * r2)), half(l.size), 0});
            words(OFF_CLIP + i * 256u + 208u, {30u});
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
        if (faces) { put(OFF_FG, face.data(), face.size() * 4); vector<u32> had_(N); for (u32 i = 0; i < N; i++) had_[i] = lum(sunny[i]) > 0 ? 255u : 0u; put(OFF_SUN, had_.data(), N * 4); if (somebody) put(OFF_DYE, dye.data(), N * 4); }
        if (somebody) { vector<u32> v = stuff; for (u32& w : v) if (w) w |= (tick & 7) << 23; put(OFF_STUFF, v.data(), N * 4); } // (good for this frame alone)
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
    // ("skip=flesh,skin,even": those that are left out.)
    auto goes = [&](const char* name) { return states.count(name) && ("," + keys["skip"] + ",").find("," + string(name) + ",") == string::npos; };
    // (Each alone on the card if they are timed.)
    u32 mode[8] = {num("bounces"), num("samples") | num("order") << 17, num("picks"), num("cells") * 1024, 0, 1, bits(2000), tune};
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
        if (tune >> 24 & 1 && halves && ("," + keys["skip"] + ",").find(",flesh,") == string::npos) { one("flesh_skin", gx, gy, 1); one("flesh_hair", gx, gy, 1); } else if (tune >> 24 & 1 && goes("flesh")) one("flesh", gx, gy, 1);
        one(apart ? "ways" : "choose", gx, gy, 1);
        if (tune & 64 && !early) one("signs", SPOTS / 64, 1, 1);
        if (tune & 64) one("signsNear", HINTS / 64, 1, 1);
        if (!apart) one("look", gx, gy, 1);
        one("mix", gx, gy, 1); if (goes("skin")) one("skin", gx, gy, 1); if (goes("even")) { one("evenFind", gx, gy, 1); one("even", gx, gy, 1); }
        next("end"); run();
    };
    char* had; MUST(back->Map(0, nullptr, (void**)&had));
    auto fetch = [&](vector<V>& lit, vector<V>& gleam) {
        begin(); list->CopyBufferRegion(back, 0, world, OFF_LIGHT, N * 8); list->CopyBufferRegion(back, N * 8, world, OFF_GLOW, N * 8); list->CopyBufferRegion(back, N * 16, world, OFF_SHOWN + 92u, 4); list->CopyBufferRegion(back, N * 16 + 16, world, OFF_RAYS, 64); list->CopyBufferRegion(back, N * 16 + 96, world, OFF_WRONG, 128); list->CopyBufferRegion(back, N * 16 + 256, world, OFF_SPARKS, N * 8); list->CopyBufferRegion(back, N * 16 + 224, world, OFF_CACHE, 16); list->CopyBufferRegion(back, N * 24 + 256, world, OFF_THRU, N * 4); run();
        const u32* u = (const u32*)had; lit.resize(N); gleam.resize(N);
        for (u32 i = 0; i < N; i++) { lit[i] = {unhalf(u[i * 2] & 65535), unhalf(u[i * 2] >> 16), unhalf(u[i * 2 + 1] & 65535)}; gleam[i] = {unhalf(u[(N + i) * 2] & 65535), unhalf(u[(N + i) * 2] >> 16), unhalf(u[(N + i) * 2 + 1] & 65535)}; }
        // People's lies where the second layer has its light, evened by "skin", their lamps' with it ("putLight", instead.hlsl); without "skin" that is their lamps' alone.
        for (u32 i = 0; i < N; i++)
        {
            u32 beside_ = u[N * 6 + 64 + i]; if (!(unhalf(u[i * 2 + 1] >> 16) > .5f) || beside_ == ~0u) continue;
            float e = exp2f(float(beside_ >> 27) - 24); V b = V{float(beside_ & 511), float(beside_ >> 9 & 511), float(beside_ >> 18 & 511)} * e; lit[i] = goes("skin") ? b : lit[i] + b;
        }
        // (The grain of the ground, which goes back into the finished picture there: "sparks=1" has it in this one.)
        if (keys.count("sparks")) for (u32 i = 0; i < N; i++)
        {
            const u32* g = u + N * 4 + 64 + i * 2; auto un = [](u32 v) { float e = exp2f(float(v >> 27) - 24); return V{(v & 511) * e, ((v >> 9) & 511) * e, ((v >> 18) & 511) * e}; };
            if (!g[1]) continue; V r = un(g[0]), s_ = un(g[1]);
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
            const Box& b = s.boxes[what[i]]; p[i] = p[i] + b.colour * tint[i] * (lit[i] + sunny[i] * s.exposure) + gleam[i] * b.mirror;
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
    // ("picture=logs": the mean of logarithms, of 3 x 3 pixels of the same thing and over the frames, which is about what Ray Reconstruction leaves of light that few find. "wide": 0 each pixel by itself.)
    auto byLogs = [&](const vector<V>& from, vector<V>& had, vector<V>& to, int wide = 1) {
        double usual = 0; u32 n = 0; for (u32 i = 0; i < N; i++) if (what[i] >= 0) { usual += lum(from[i]); n++; } const float least = float(usual / std::max(n, 1u)) * .002f + 1e-9f;
        const bool first = had.empty() || flying; if (first) had.assign(N, V{0, 0, 0}); to.resize(N);
        for (u32 y = 0; y < H; y++) for (u32 x = 0; x < W; x++)
        {
            u32 i = y * W + x; V a = {0, 0, 0}; float m = 0;
            for (int j = -wide; j <= wide; j++) for (int k = -wide; k <= wide; k++) { int q = int(x) + k, r = int(y) + j; if (q < 0 || r < 0 || q >= int(W) || r >= int(H)) continue; u32 o = u32(r) * W + u32(q); if (what[o] != what[i]) continue; a = a + from[o]; m++; }
            a = a * (1 / std::max(m, 1.f)); V l = {logf(std::max(a.x, 0.f) + least), logf(std::max(a.y, 0.f) + least), logf(std::max(a.z, 0.f) + least)};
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
    double partOurs[48] = {}, partTrue[48] = {}; u32 warm_ = num("warm");
    auto patches = [&](u32 k, const vector<V>& gleam) {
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
    doing = "light";
    // Ours.
    vector<V> lit, gleam, sumLit(N, V{0, 0, 0}), sumGleam(N, V{0, 0, 0}); vector<double> sq(N, 0), sqGleam(N, 0), step2(N, 0), block(N, 0), blocks(N, 0); vector<V> before; vector<double> byLog(N, 0); double leastSum = 0; u32 inBlock = 0, manyBlocks = 0;
    u32 warm = num("warm"), frames = num("frames"); double answered = 0, asked = 0, went = 0, heavy = 0, cellsLit = 0, cellsAsked = 0; t0 = GetTickCount64(); u32 bad = 0;
    // The camera comes from somewhere and stops at the scene's own place in frame "flies". What it sees in the first frames there against the mean of the last ones, when
    // all is settled, by tiles of 8 x 8: patches and light that lags behind, which a denoiser leaves, and no lone dots, which it does not.
    vector<V> eachLog, eachLit, aboutLog, aboutLit, gleamLog, gleamLit; vector<vector<V>> ones, onesGleam; // (for the fine relief: "reliefs")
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
        const bool wet_ = which == "neon" || which == "avenue";
        tick++; flying = num("flies") && k <= num("flies"); if (flying) { s.eye = goal + from * (1.f - float(k) / num("flies")); placed(); } bool moved = shake(); if (flying && !moved) look(); frame(tick, moved || flying || k == 0);
        timed = k + 4 >= warm + frames || (k < 2 && keys.count("each")); u64 b = GetTickCount64(); light(); if (k < 3) printf("frame %u: %.1f s\n", k, (GetTickCount64() - b) / 1000.0);
        const u32* extra = fetch(lit, gleam);
        for (u32 i = 0; i < N; i++) if (!finite(lit[i]) || !finite(gleam[i])) { bad++; lit[i] = gleam[i] = {0, 0, 0}; }
        showed(tick, lit, gleam);
        if (num("flies") && k >= num("flies")) { u32 n = k - num("flies"); if (n == 0 || n == 1 || n == 2 || n == 4 || n == 8 || n == 16) arrived[n] = {lit, gleam}; }
        if (which == "avenue" ? k == 30 || (k >= warm && (k - warm) % 12 == 0) : wet_ && k >= 8 && (k % 2 == 0 || (keys.count("swap") && k >= num("swap") && k < num("swap") + 6))) patches(k, gleam);
        if (k >= 8) flash(k, lit, gleam);
        // What of it is left to who takes the mean of logarithms, as the eye sees it, of 8 x 8 pixels over all these frames: a denoiser that learned on pictures does about that.
        if (which == "neon" && k >= warm)
        {
            if (logs.empty()) { logs.assign(3 * N, 0.0); vector<V> t = mirrored(); double a = 0; u32 n = 0; for (u32 i = 0; i < N; i++) if (what[i] == 0) { a += lum(t[i]); n++; } usual_ = a / std::max(n, 1u); }
            for (u32 i = 0; i < N; i++) logs[i] += log(lum(gleam[i]) + .05 * usual_);
            if (k + 8 >= warm + frames) { vector<V> t = mirrored(); for (u32 i = 0; i < N; i++) { logs[N + i] += log(lum(t[i]) + .05 * usual_) / 8; logs[2 * N + i] += lum(t[i]) / 8; } }
        }
        if (k == 0) printf("first frame %.1f s; words that were no views:", (GetTickCount64() - t0) / 1000.0), [&] { for (int j = 0; j < 32; j++) printf(" %x", extra[24 + j]); printf("\n"); }();
        if (k == 0) { double all1 = 0; for (u32 i = 0; i < N; i++) all1 += lum(lit[i]); if (!(all1 > 0)) { printf("FAILED no light at all: the card gave up, at the last program that took long\n"); for (auto& t : times) printf(" %s %.0f", t.first.c_str(), t.second * 1000); printf("\n"); ExitProcess(5); } }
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
        if (somebody) { byLogs(lit, eachLog, eachLit, 0); byLogs(lit, aboutLog, aboutLit, 1); byLogs(gleam, gleamLog, gleamLit, 0); if (k + 16 >= warm + frames) { ones.push_back(lit); onesGleam.push_back(gleam); } }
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
    vector<V> truth(N, V{0, 0, 0}), truthGleam(N, V{0, 0, 0}), half1, half2, halfG, halfG2; // (the reference's two halves, to know how much of it is noise)
    string base = keys.count("base") ? which + "-" + keys["base"] : which, kept_ = out + "/" + base + "-truth.bin", keptG = out + "/" + base + "-truthg.bin";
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
        program("truth"); t0 = GetTickCount64(); u32 many = num("truth"), firsts = 0; u32 w[8]; memcpy(w, mode, 32); w[0] = 12; w[1] = 1; w[6] = bits(3500); w[7] = tune & ~(8u | 1u << 15);
        jx = jy = 0; if (keys["jitter"] != "0") look();
        // ("strands": the reference's rays meet the hairs, too. Its first ones begin 3 cm and more off somebody, so what lies nearer than that is still not in their way.)
        if (!late.empty())
        {
            u64 b = GetTickCount64(); vector<D3D12_RAYTRACING_INSTANCE_DESC> all_ = things; all_.insert(all_.end(), late.begin(), late.end()); offsets.insert(offsets.end(), lateAt.begin(), lateAt.end());
            tin.NumDescs = UINT(all_.size()); tin.InstanceDescs = filled(all_.data(), all_.size() * sizeof(all_[0]))->GetGPUVirtualAddress(); scene = structure(tin); offsetBuf = given(offsets.data(), offsets.size() * 4); printf("hair by the strand for the reference: %.1f s\n", (GetTickCount64() - b) / 1000.0);
        }
        for (u32 k = 0; k < many; k++)
        {
            tick++; frame(tick, k == 0);
            factsSet = false; begin(); bind(w); go("settings", 1, 1, 1); go("ready", 1, 1, 1); facts(); go("lent", 52, 1, 1); go("hints", 256, HINTS / 256, 1); go("grid", 6, 72, 1); go("starts", (W + 7) / 8, (H + 7) / 8, 1);
            list->SetComputeRootUnorderedAccessView(4, sums->GetGPUVirtualAddress()); go("truth", (W + 7) / 8, (H + 7) / 8, 1); u64 b = GetTickCount64(); run(); if (k < 3) printf("reference frame %.1f s\n", (GetTickCount64() - b) / 1000.0);
            if (k == 0) { fetch(truth, truthGleam); double all_ = 0; for (V v : truth) all_ += lum(v); if (!(all_ > 0)) { printf("FAILED no light in the reference: the card gave up\n"); ExitProcess(5); } }
            // ("truthmost": seconds. As many frames as that allows are the reference then.)
            if (k > 0 && k + 1 < many && GetTickCount64() - t0 > u64(num("truthmost")) * 1000) { printf("reference: stopped after %u frames of %u\n", k + 1, many); many = k + 1; }
            if (somebody && !firsts && k + 1 < many && ((k + 1) * 2 >= many || GetTickCount64() - t0 > u64(num("truthmost")) * 500)) { fetch(half1, halfG); firsts = k + 1; }
        }
        // (The second half: what is left of the mean of all without the first.)
        fetch(truth, truthGleam); if (firsts && firsts < many) { float a_ = float(many) / (many - firsts), b_ = float(firsts) / (many - firsts); for (u32 i = 0; i < N; i++) { half2.push_back(truth[i] * a_ - half1[i] * b_); halfG2.push_back(truthGleam[i] * a_ - halfG[i] * b_); } } else { half1.clear(); halfG.clear(); }
        save(which + "-truth", truth, .35f); save(which + "-truthg", truthGleam, .35f); save(which + "-true", pictureOf(truth, truthGleam), 1);
        printf("reference: %u frames %.1f s\n", many, (GetTickCount64() - t0) / 1000.0);
    }
    string tag = which + "-" + (keys.count("name") ? keys["name"] : string("ours"));
    if (worstOf >= 0) { save(tag + "-patches", worstOurs, .35f); save(tag + "-true", worstTrue, .35f); }
    save(tag, pictureOf(sumLit, sumGleam), 1); save(tag + "-one", pictureOf(lit, gleam), 1); save(tag + "-light", sumLit, .35f); save(tag + "-gleam", sumGleam, .35f);
    // ("told=hair": what the hair's pixels have of light and of mirror, all frames' and the last one's, and how much both tremble, for "fair" to hold against strands as fibres.)
    auto hairTold = [&](const string& name) { FILE* f = fopen((out + "/" + name + ".hair").c_str(), "wb"); if (!f) return;
        vector<u32> v = {0, W, H}; auto two = [&](float a, float b) { v.push_back(half(a) | half(b) << 16); };
        for (u32 i = 0; i < N; i++) if (stuff[i]) { v[0]++; v.push_back(i); two(sumLit[i].x, sumLit[i].y); two(sumLit[i].z, sumGleam[i].x); two(sumGleam[i].y, sumGleam[i].z); two(lit[i].x, lit[i].y); two(lit[i].z, gleam[i].x); two(gleam[i].y, gleam[i].z);
            float a = float(sq[i] / frames - lum(sumLit[i]) * lum(sumLit[i])), b = float(sqGleam[i] / frames - lum(sumGleam[i]) * lum(sumGleam[i])); two(sqrtf(std::max(a, 0.f)), sqrtf(std::max(b, 0.f))); two(openness[i], 0); }
        fwrite(v.data(), 4, v.size(), f); fclose(f);
    };
    if (keys["told"] == "hair")
    {
        hairTold(tag);
        // ("then=NAME:ORDER,NAME:ORDER:PROGRAM": the same once more by other bits of "path_order", or without a program: 4 frames that do not count and as many as before. Making the programs takes three times as long.)
        const vector<V> l0 = sumLit, g0 = sumGleam, l1 = lit, g1 = gleam; const auto q0 = sq, q1 = sqGleam; const string skip_ = keys["skip"]; string rest = keys["then"] + ",";
        for (size_t at; (at = rest.find(',')) != string::npos; rest = rest.substr(at + 1))
        {
            string it = rest.substr(0, at); size_t a = it.find(':'), b = it.find(':', a + 1); if (a == string::npos) continue; mode[1] = num("samples") | u32(atoi(it.c_str() + a + 1)) << 17; keys["skip"] = b == string::npos ? skip_ : it.substr(b + 1);
            for (u32 i = 0; i < N; i++) { sumLit[i] = sumGleam[i] = {0, 0, 0}; sq[i] = sqGleam[i] = 0; }
            for (u32 k = 0; k < frames + 4; k++) { tick++; frame(tick, false); timed = false; light(); fetch(lit, gleam); showed(tick, lit, gleam); if (k >= 4) for (u32 i = 0; i < N; i++) { if (!finite(lit[i]) || !finite(gleam[i])) lit[i] = gleam[i] = {0, 0, 0}; sumLit[i] = sumLit[i] + lit[i]; sumGleam[i] = sumGleam[i] + gleam[i]; double l = lum(lit[i]), g = lum(gleam[i]); sq[i] += l * l; sqGleam[i] += g * g; } }
            for (u32 i = 0; i < N; i++) { sumLit[i] = sumLit[i] * (1.f / frames); sumGleam[i] = sumGleam[i] * (1.f / frames); } printf("then %s\n", it.c_str()); hairTold(tag + "-" + it.substr(0, a));
        }
        sumLit = l0; sumGleam = g0; lit = l1; gleam = g1; sq = q0; sqGleam = q1; keys["skip"] = skip_; mode[1] = num("samples") | num("order") << 17;
    }

    // The light once more by this computer's own rays, in what the picture has: strands, collar and all, from right on the surface, where the reference's begin 3 cm and more off somebody and meet
    // the coarser body. All that comes from around, five times on, and the lamps; every surface dull. (On walls it has to be what the reference says. On hair it is what falls on a round
    // thread, not what that sends to the eye.) "exact=N": so many ways a pixel, 0 none.
    vector<V> exact; const u32 ways_ = somebody ? num("exact") : 0;
    if (ways_)
    {
        u64 b = GetTickCount64(); exact.assign(N, V{0, 0, 0}); const bool only_ = keys["truth"] == "exact"; const u32 first_ = ways_ / 2; if (only_) half1.assign(N, V{0, 0, 0});
        // (Once for each view on one computer.)
        string kept_e = out + "/exact"; for (const char* k : {"w", "h", "fov", "at", "locks", "hairs", "hanging", "pores", "relief", "exact", "sunny", "lamp", "more", "round", "dist"}) kept_e += "-" + keys[k]; kept_e += "-" + which + ".kept"; bool had_ = false;
        if (only_) if (FILE* f = fopen(kept_e.c_str(), "rb")) { had_ = fread(exact.data(), 12, N, f) == N && fread(half1.data(), 12, N, f) == N; fclose(f); }
        auto below = [&](V d) { V v = sky(norm(V{d.x, d.y, std::max(d.z, .012f)})); return d.z >= 0 ? v : v * .35f; };
        auto straight = [&](V p, V n, bool sun) {
            V e = {0, 0, 0}; float c = dot(n, s.sun); if (sun && c > 0 && lum(s.sunny) > 0 && cast(s, p, s.sun, SEEN, 0, true).box < 0) e = e + s.sunny * c;
            for (const Light& l : s.lights) { V to = l.at - p; float d2 = dot(to, to), x = d2 / (l.radius * l.radius); c = dot(n, to) / sqrtf(d2); if (c > 0 && x < 1 && cast(s, p, to, SEEN, 0, true, 1).box < 0) e = e + l.rgb * (c / d2 / 20 * (1 - x * x) * (1 - x * x)); }
            return e * (1 / 3.14159265f);
        };
        if (!had_) rows([&](u32 y) { for (u32 x = 0; x < W; x++)
        {
            u32 i = y * W + x; if (what[i] < 0) continue; V d = right * (((x + .5f) / W * 2 - 1) * tanx) + up * ((1 - (y + .5f) / H * 2) * tany) + zaxis, n = unpacked(face[i * 4 + 1]), at_ = s.eye + d * deep[i] + plain[i] * 4e-4f, base_ = straight(at_, n, false), sum = {0, 0, 0}; Dice u = {i * 2654435761u + 99}; const float u0 = u(), u1 = u();
            for (u32 j = 0; j < ways_; j++)
            {
                if (only_ && j == first_) half1[i] = (base_ + sum * (1.f / first_)) * s.exposure;
                V o = at_, m = n, through = {1, 1, 1};
                for (int k = 0; k < 5; k++)
                {
                    float a = k ? u() : u0 + j * .7548776662f, r2 = k ? u() : u1 + j * .5698402909f; a = 6.2831853f * (a - floorf(a)); r2 = r2 - floorf(r2); float r = sqrtf(r2); V t = norm(cross(fabsf(m.z) < .9f ? V{0, 0, 1} : V{1, 0, 0}, m)), q = cross(m, t), w = norm(t * (r * cosf(a)) + q * (r * sinf(a)) + m * sqrtf(std::max(1 - r2, 0.f)));
                    if (k == 0 && dot(w, plain[i]) <= 0) break;
                    Seen g = cast(s, o, w, SEEN); if (g.box < 0) { sum = sum + through * below(w); break; }
                    through = through * s.boxes[g.box].colour; m = dot(g.n, w) > 0 ? g.n * -1 : g.n; o = o + w * g.t + m * 4e-4f; sum = sum + through * straight(o, m, true);
                }
            }
            exact[i] = (base_ + sum * (1.f / ways_)) * s.exposure;
        } });
        if (only_ && !had_) if (FILE* f = fopen(kept_e.c_str(), "wb")) { fwrite(exact.data(), 12, N, f); fwrite(half1.data(), 12, N, f); fclose(f); }
        // ("truth=exact": this is the reference then, for the light alone. What is mirrored is held against itself.)
        if (only_) { truth = exact; truthGleam = sumGleam; if (first_) for (u32 i = 0; i < N; i++) half2.push_back((exact[i] * float(ways_) - half1[i] * float(first_)) * (1.f / (ways_ - first_))); halfG = halfG2 = sumGleam; }
        printf("exact: %u ways %.1f s\n", ways_, (GetTickCount64() - b) / 1000.0);
    }
    // Of somebody: each part, the fine relief of their skin, and pictures of them alone.
    auto somebodyTold = [&](std::function<void(const char*, std::function<bool(u32)>)> told) {
        // (Hair in the sun: where more than a quarter of the hair around is. Its edge: two pixels, before what is nobody.)
        vector<u8> part = whose;
        for (u32 y = 0; y < H; y++) for (u32 x = 0; x < W; x++)
        {
            u32 i = y * W + x; if (!stuff[i]) continue; int lit_ = 0, all_ = 0; bool edge = false;
            for (int j = -4; j <= 4; j++) for (int k = -4; k <= 4; k++) { int q = int(x) + k, r = int(y) + j; if (q < 0 || r < 0 || q >= int(W) || r >= int(H)) continue; u32 o = u32(r) * W + u32(q); if (stuff[o]) { all_++; if (lum(sunny[o]) > 0) lit_++; } if (abs(j) <= 2 && abs(k) <= 2 && (what[o] < 0 || s.boxes[what[o]].family != 1)) edge = true; }
            part[i] = edge ? HAIR_EDGE : lit_ * 4 > all_ ? HAIR_SUN : lit_ * 12 > all_ ? HAIR_BETWEEN : HAIR_SHADE;
        }
        auto skin_ = [&](u32 i) { return part[i] >= CHEEK && part[i] <= CHEST; };
        printf("somebody:\n"); told("all skin", skin_); told("all hair", [&](u32 i) { return stuff[i] != 0; }); for (int k = 1; k < PARTS_OF; k++) told(PART_NAMES[k], [&](u32 i) { return part[i] == k; });
        // The throat within ten pixels of hair, and all else of it; and folds: where the exact light is below three quarters of what skin has around, beside hair and away from it.
        // (Between hairs, "near_" 2: where more than four of ten pixels there are hair's.)
        vector<u8> near_(N, 0), fold_(N, 0); for (u32 i = 0; i < N; i++) if (skin_(i)) { int x = i % W, y = i / W, all_ = 0, of_ = 0; for (int j = -10; j <= 10; j++) for (int k = -10; k <= 10; k++) { int q = x + k, r = y + j; if (j * j + k * k > 100 || q < 0 || r < 0 || q >= int(W) || r >= int(H)) continue; all_++; if (stuff[r * W + q]) of_++; } near_[i] = !of_ ? 0 : of_ * 10 <= all_ * 4 ? 1 : 2; }
        const vector<V>& real__ = exact.empty() ? truth : exact; auto about = [&](u32 i, int reach) { int x = i % W, y = i / W; double sum = 0; u32 n = 0; for (int j = -reach; j <= reach; j++) for (int k = -reach; k <= reach; k++) { int q = x + k, r = y + j; if (j * j + k * k > reach * reach || q < 0 || r < 0 || q >= int(W) || r >= int(H) || !skin_(r * W + q)) continue; sum += lum(real__[r * W + q]); n++; } return sum / std::max(n, 1u); };
        for (u32 i = 0; i < N; i++) if (skin_(i)) fold_[i] = about(i, 1) < .75 * about(i, 14);
        told("throat edge", [&](u32 i) { return part[i] == THROAT && near_[i] == 1; }); told("throat dark", [&](u32 i) { return part[i] == THROAT && near_[i] == 1 && openness[i] < .3f; }); told("throat between", [&](u32 i) { return part[i] == THROAT && near_[i] == 2; }); told("throat free", [&](u32 i) { return part[i] == THROAT && !near_[i]; }); told("skin edge", [&](u32 i) { return skin_(i) && near_[i] == 1; }); told("skin free", [&](u32 i) { return skin_(i) && !near_[i]; });
        told("folds edge", [&](u32 i) { return fold_[i] && near_[i] == 1; }); told("folds free", [&](u32 i) { return fold_[i] && !near_[i]; });
        { double o[3] = {0, 0, 0}; u32 n[3] = {0, 0, 0}; for (u32 i = 0; i < N; i++) if (part[i] == THROAT) { o[near_[i]] += openness[i]; n[near_[i]]++; } printf("open by the measure: throat edge %.3f, between hairs %.3f, throat free %.3f\n", o[1] / std::max(n[1], 1u), o[2] / std::max(n[2], 1u), o[0] / std::max(n[0], 1u)); }
        // What of the glow of sunlit skin on skin in shade is there ("glowAt"): the light in red, green and blue, ours and the exact one; and hair in shade beside the sunlit cheek.
        for (int k = 0; k <= GLOWS_OF; k++)
        {
            auto of = [&](u32 i) { if (what[i] < 0 || lum(sunny[i]) > 0) return false; if (k < GLOWS_OF) return (glows_[i] >> k & 1) != 0; if (!stuff[i]) return false; int x = i % W, y = i / W; for (int j = -4; j <= 4; j++) for (int l = -4; l <= 4; l++) { int q = x + l, r = y + j; if (q >= 0 && r >= 0 && q < int(W) && r < int(H) && skin_(r * W + q) && lum(sunny[r * W + q]) > 0) return true; } return false; };
            V a = {0, 0, 0}, e = {0, 0, 0}; double var = 0; u32 n = 0; for (u32 i = 0; i < N; i++) if (of(i)) { a = a + sumLit[i]; e = e + real__[i]; var += std::max(sq[i] / frames - lum(sumLit[i]) * lum(sumLit[i]), 0.0); n++; } if (!n) continue; a = a * (1.f / n); e = e * (1.f / n);
            printf("glow %-12s %5u px  ours (%.3f %.3f %.3f) exact (%.3f %.3f %.3f) warmth %.3f of %.3f, noise %.3f\n", k < GLOWS_OF ? GLOW_NAMES[k] : "hair beside", n, a.x, a.y, a.z, e.x, e.y, e.z, a.x / std::max(a.z, 1e-9f), e.x / std::max(e.z, 1e-9f), sqrt(var / n) / std::max(lum(e), 1e-9f));
        }
        // Beside their outline: what is nobody within two pixels of hair.
        told("beside", [&](u32 i) { if (stuff[i] || whose[i]) return false; int x = i % W, y = i / W; for (int j = -2; j <= 2; j++) for (int k = -2; k <= 2; k++) { int q = x + k, r = y + j; if (q >= 0 && r >= 0 && q < int(W) && r < int(H) && stuff[r * W + q]) return true; } return false; });
        for (int k = 0; k < PARTS_OF; k++) { double a = 0; u32 n = 0; for (u32 i = 0; i < N; i++) if (what[i] >= 0 && part[i] == k) { float c = .97f * (1 - powf(openness[i], 3)); a += powf(std::max(1 - c * c, .02f), .55f); n++; } if (n) { double o = 0; for (u32 i = 0; i < N; i++) if (what[i] >= 0 && part[i] == k) o += openness[i]; printf("%s%s %.2f open, leaves %.2f", k ? ", " : "narrow places: ", PART_NAMES[k], o / n, a / n); } } printf("\n");
        // The fine relief: what is left of the light's brightness once its mean over so many pixels of the same skin is taken away, against the reference's. "same": how much one goes with the
        // other (1: the very same); "deep": how much of the reference's relief is in it (1: all; noise does not count); "rough": all that is left, noise too, against the reference's. The reference
        // has noise as well: its two halves against each other say how much ("itself"), and "same" is what it would be without that.
        auto high = [&](const vector<V>& p, float wide, std::function<bool(u32)> of) {
            vector<double> to(N, 0); int reach = int(ceilf(wide * 2.5f)); for (u32 i = 0; i < N; i++) { if (!of(i)) continue; int x = i % W, y = i / W; double sum = 0, all = 0; for (int j = -reach; j <= reach; j++) for (int k = -reach; k <= reach; k++) { int q = x + k, r = y + j; if (q < 0 || r < 0 || q >= int(W) || r >= int(H)) continue; u32 o = u32(r) * W + u32(q); if (!of(o) || dot(plain[o], plain[i]) < .7f) continue; double w = exp(-(j * j + k * k) / (2.0 * wide * wide)); sum += w * lum(p[o]); all += w; } to[i] = lum(p[i]) - sum / all; } return to; };
        struct Pair { double ab = 0, aa = 0, bb = 0; void add(const vector<double>& a, const vector<double>& b) { for (size_t i = 0; i < a.size(); i++) { ab += a[i] * b[i]; aa += a[i] * a[i]; bb += b[i] * b[i]; } } double same() const { return ab / std::max(sqrt(aa * bb), 1e-30); } };
        for (int g = 0; g < 2; g++) for (float wide : {2.f, 4.f}) for (int which_ = 0; which_ < 3; which_++)
        {
            auto of = [&](u32 i) { return which_ == 0 ? skin_(i) : which_ == 1 ? part[i] == CHEEK : part[i] == THROAT; }; double mean = 0; u32 n = 0; for (u32 i = 0; i < N; i++) if (of(i)) { mean += lum((g ? truthGleam : truth)[i]); n++; } if (n < 30) continue;
            vector<double> t = high(g ? truthGleam : truth, wide, of), a; Pair halves; double clean = 1; if (!half2.empty()) { vector<double> x = high(g ? halfG : half1, wide, of), y = high(g ? halfG2 : half2, wide, of); halves.add(x, y); clean = std::min(1.0, std::max(2 * halves.ab / std::max(halves.aa + halves.bb, 1e-30), 0.0)); clean = 2 * clean / (1 + clean); }
            // ("clean": how much of the square of the reference's relief is no noise.)
            Pair own; own.add(t, t); printf("%s of %s, finer than %.0f px: true %.3f of the light, itself %.2f", g ? "mirror" : "relief", which_ == 0 ? "skin" : which_ == 1 ? "cheek" : "throat", wide, sqrt(own.aa * clean / n) / std::max(mean / n, 1e-12), clean);
            auto say = [&](const char* name, std::function<void(Pair&)> fill) { Pair p; fill(p); double b = std::max(p.bb * clean, 1e-30); printf(" | %s same %.2f deep %.2f rough %.2f", name, p.ab / sqrt(std::max(p.aa * b, 1e-60)), p.ab / b, sqrt(p.aa / b)); };
            say("mean", [&](Pair& p) { p.add(high(g ? sumGleam : sumLit, wide, of), t); }); say("one", [&](Pair& p) { for (auto& v : g ? onesGleam : ones) p.add(high(v, wide, of), t); }); say("logs", [&](Pair& p) { p.add(high(g ? gleamLit : eachLit, wide, of), t); }); if (!g) say("logs3", [&](Pair& p) { p.add(high(aboutLit, wide, of), t); }); printf("\n");
        }
        // Them alone, twice as large.
        u32 x0 = W, x1 = 0, y0 = H, y1 = 0; for (u32 i = 0; i < N; i++) if (stuff[i] || skin_(i)) { x0 = std::min(x0, i % W); x1 = std::max(x1, i % W); y0 = std::min(y0, i / W); y1 = std::max(y1, i / W); } x0 = x0 > 8 ? x0 - 8 : 0; y0 = y0 > 8 ? y0 - 8 : 0; x1 = std::min(x1 + 9, W); y1 = std::min(y1 + 9, H);
        auto large = [&](const string& name, const vector<V>& p, float gain) { FILE* f = fopen((out + "/" + name + ".ppm").c_str(), "wb"); fprintf(f, "P6 %u %u 255\n", (x1 - x0) * 2, (y1 - y0) * 2); for (u32 y = y0 * 2; y < y1 * 2; y++) for (u32 x = x0 * 2; x < x1 * 2; x++) { V c = p[y / 2 * W + x / 2]; for (float v : {c.x, c.y, c.z}) { v = std::max(v * gain, 0.f); v = v / (1 + .4f * v); fputc(int(sat(powf(v, 1 / 2.2f)) * 255 + .5f), f); } } fclose(f); };
        // (The light by itself: so bright that the skin's mean is a middle grey.)
        double mean = 0; u32 n = 0; for (u32 i = 0; i < N; i++) if (skin_(i)) { mean += lum(truth[i]); n++; } float gain = float(.35 / std::max(mean / std::max(n, 1u), 1e-9)); auto alone = [&](vector<V> v) { for (u32 i = 0; i < N; i++) if (what[i] < 0) v[i] = {0, 0, 0}; return v; };
        large(tag + "-face-light", alone(sumLit), gain); large(tag + "-face-one", alone(lit), gain); large(tag + "-face-logs", alone(eachLit), gain); large(tag + "-face", pictureOf(sumLit, sumGleam), 1);
        if (num("truth") || keys["truth"] == "exact") { large(which + "-face-truth-light", alone(truth), gain); large(which + "-face-truth", pictureOf(truth, truthGleam), 1); }
        if (!exact.empty()) large(which + "-face-exact-light", alone(exact), gain);
        { vector<V> v(N); for (u32 i = 0; i < N; i++) v[i] = V{1, 1, 1} * (what[i] < 0 ? 0 : openness[i]); large(which + "-face-narrow", v, 1.6f); }
    };
    // How uneven ours lies on the exact one: by how much their share, over 5 x 5 pixels of the same thing, strays from what it is on the mean.
    auto patchy = [&](std::function<bool(u32)> of, double mean) {
        double sum = 0, all = 0; for (u32 i = 0; i < N; i++) { if (what[i] < 0 || !of(i)) continue; int x = i % W, y = i / W; double a = 0, e = 0; for (int j = -2; j <= 2; j++) for (int k = -2; k <= 2; k++) { int q = x + k, r = y + j; if (q < 0 || r < 0 || q >= int(W) || r >= int(H)) continue; u32 o = u32(r) * W + u32(q); if (what[o] != what[i] || !of(o)) continue; a += lum(sumLit[o]); e += lum(exact[o]); } double d = a / std::max(e, 1e-12) / std::max(mean, 1e-9) - 1; sum += std::min(d * d, 9.0); all++; }
        return sqrt(sum / std::max(all, 1.0)); };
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
        if (!exact.empty())
        {
            V ce = {0, 0, 0}; double e = 0; for (u32 i = 0; i < N; i++) if (what[i] >= 0 && of(i)) { ce = ce + exact[i]; e += lum(exact[i]); }
            printf("%-10s exact %.4f ours %.3f (%.2f %.2f %.2f) true %.3f (%.2f %.2f %.2f) logs %.3f patchy %.3f\n", "", e / n, a / std::max(e, 1e-9), ca.x / std::max(ce.x, 1e-9f), ca.y / std::max(ce.y, 1e-9f), ca.z / std::max(ce.z, 1e-9f), b / std::max(e, 1e-9), cb.x / std::max(ce.x, 1e-9f), cb.y / std::max(ce.y, 1e-9f), cb.z / std::max(ce.z, 1e-9f), dim / std::max(e, 1e-9), patchy(of, a / std::max(e, 1e-9)));
        }
    };
    for (u32 c = 0; c < 48; c++) { if (c % 8 == 0) printf("mirror in parts:"); if (partTrue[c] > 0) printf(" %.2f (%.3f)", partOurs[c] / partTrue[c], partTrue[c] * 48 / N); else printf("  --         "); if (c % 8 == 7) printf("\n"); }
    printf("RESULT %s %s tune %08x\n", which.c_str(), tag.c_str(), tune);
    told("all", [](u32) { return true; });
    for (size_t b = 0; b < s.boxes.size(); b++) { char n[48]; snprintf(n, 48, "thing %zu%s%s", b, *s.boxes[b].name ? " " : "", s.boxes[b].name); told(n, [&](u32 i) { return what[i] == int(b); }); }
    if (somebody) { if (keys["truth"] == "exact") printf("(\"true\" is this computer's own rays here, for the light; the mirror is held against itself)\n"); somebodyTold(told); }
    printf("parts:\n"); for (u32 y = 0; y < 6; y++) { for (u32 x = 0; x < 8; x++) { double a = 0, b = 0; for (u32 i = 0; i < N; i++) if (what[i] >= 0 && (i % W) * 8 / W == x && (i / W) * 6 / H == y) { a += lum(sumLit[i]); b += lum(truth[i]); } if (b > 0) printf(" %.2f", a / b); else printf("  -- "); } printf("\n"); }
    fflush(stdout); ExitProcess(0);
}
