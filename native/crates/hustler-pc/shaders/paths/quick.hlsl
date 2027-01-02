// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
// Builds on path.hlsl / trace.hlsl from VIPT by noasden (https://github.com/noasden/VIPT), GPL-3.0-or-later.
//
// Point 8 (Light changes, PHOTOREALISM_PLAN.md §8 steps 4-5):
// Per-8x8-tile re-trace change detector based on Schied et al. (2018),
// "Gradient Estimation for Real-Time Adaptive Temporal Filtering" (HPG 2018).
//
// For each 8x8 pixel tile, one representative path from the previous frame is re-traced
// from the same world-space surface point with the exact same replay dice (Point 0 step 5:
// pixel + tick) and order-invariant direct lighting (sun + top-4 brightest lamps).
// Because both frames evaluate identical rays with identical dice:
//  - Static scenes (and smooth camera motion over static lighting) produce ~0.0 change.
//  - Real lighting changes (lamp toggles, headlights, sun/cloud shifts) jump immediately.
//  - Moving occluders (opening/closing doors, passing vehicles, props) shift hit distances
//    immediately and stamp OFF_GRID_DOOR + OFF_QUICK_MOVED (2 m invalidation radius).
#define FACTS
#include "path.hlsl"

#define PROBE_STAGE 0x51c40000u
#define DOOR_RADIUS 2.0

// Compact 13-bit / 11-bit / 10-bit positive float packing (top bits of IEEE f16) and 10-bit octahedral normal.
uint packF13(float x) { return (f32tof16(clamp(x, 0.0, 65000.0)) >> 2) & 0x1fffu; }
float unpackF13(uint v) { return f16tof32((v & 0x1fffu) << 2); }
uint packF11(float x) { return (f32tof16(clamp(x, 0.0, 65000.0)) >> 4) & 0x7ffu; }
float unpackF11(uint v) { return f16tof32((v & 0x7ffu) << 4); }
uint packF10(float x) { return (f32tof16(clamp(x, 0.0, 65000.0)) >> 5) & 0x3ffu; }
float unpackF10(uint v) { return f16tof32((v & 0x3ffu) << 5); }
uint packOct10(float3 n)
{
    float s = abs(n.x) + abs(n.y) + abs(n.z);
    float2 p = s > 1e-6 ? n.xy / s : float2(0.0, 0.0);
    if (n.z < 0.0) p = (1.0 - abs(p.yx)) * select(p >= 0.0, float2(1.0, 1.0), float2(-1.0, -1.0));
    uint2 q = uint2(clamp(round((p * 0.5 + 0.5) * 31.0), 0.0, 31.0));
    return q.x | (q.y << 5);
}
float3 unpackOct10(uint v)
{
    float2 p = float2(v & 31u, (v >> 5) & 31u) * (2.0 / 31.0) - 1.0;
    float3 n = float3(p.x, p.y, 1.0 - abs(p.x) - abs(p.y));
    if (n.z < 0.0) n.xy = (1.0 - abs(n.yx)) * select(n.xy >= 0.0, float2(1.0, 1.0), float2(-1.0, -1.0));
    return normalize(n);
}

// Deterministic, lamp-list-order-invariant direct light at (p, n) for change detection.
// Uses top-4 brightest lamps from gridAt(p) (always inside deterministic GRID_SURE=8) + sun.
float3 probeDirect(float3 p, float3 n, bool bounceOnly)
{
    float close = gClose;
    gClose = 1e-4;
    gNear = 0.02;
    float3 e = 0.0;
    float3 o = p + n * 0.015;
    uint4 sun = facts.Load4(48);
    float3 s = asfloat(sun.xyz);
    float c = dot(n, s);
    if (sun.w && c > 0.0)
    {
        float through = cloudAt(p + gCam.position - asfloat(facts.Load3(80)));
        if (sunny(o, inSun(s, through)))
            e += asfloat(facts.Load3(64)) * (c * through) * panes();
    }
    uint cell = gridAt(p);
    uint count = min(gFarN, 256u);
    uint4 low = 0u, high = 0u;
    if (cell)
    {
        low = world.Load4(cell);
        high = world.Load4(cell + 16u);
        count = min(low.x & 255u, GRID_HELD);
    }
    float bestW[4] = { 0.0, 0.0, 0.0, 0.0 };
    uint bestI[4] = { 0xffffffffu, 0xffffffffu, 0xffffffffu, 0xffffffffu };
    [loop] for (uint j = 0u; j < count; j++)
    {
        uint li = cell ? lampHere(low, high, j) : lampFar(j);
        Lamp lamp = lampOf(min(li, 255u));
        float w = guess(lamp, p, n) * (bounceOnly ? share(lamp) : 1.0);
        if (!(w > bestW[3])) continue;
        // Order-invariant insertion into top-4 sorted descending by weight.
        [unroll] for (uint k = 0u; k < 4u; k++)
        {
            if (w > bestW[k])
            {
                [unroll] for (uint m = 3u; m > k; m--) { bestW[m] = bestW[m - 1u]; bestI[m] = bestI[m - 1u]; }
                bestW[k] = w;
                bestI[k] = lamp.i;
                break;
            }
        }
    }
    [loop] for (uint t = 0u; t < 4u; t++)
    {
        if (bestI[t] == 0xffffffffu) break;
        float3 l;
        float dist;
        Lamp lamp = lampWhole(bestI[t]);
        float sh = bounceOnly ? share(lamp) : 1.0;
        float3 v = lampLight(lamp, p, n, l, dist) * sh;
        if (!any(v > 0.0) || !all(isfinite(v))) continue;
        if (clearToLamp(o, l, max(dist - gapOf(lamp, l), 0.01)))
            e += v * panes();
    }
    gNear = 0.0;
    gClose = close;
    return all(isfinite(e)) ? e : 0.0;
}

// Re-trace a tile's single representative path with deterministic replay RNG (Point 0 step 5).
void evalProbe(float3 pRel, float3 n, uint seedPix, uint seedTick, out float dirLum, out float bncLum, out float hitDist, out bool hasHit, out float3 rayDir)
{
    gSeed = hash32(seedPix * 0x9e3779b1u + PROBE_STAGE) ^ hash32(seedTick >> 10u);
    gDiceTick = seedTick;
    gDimension = 0u;
    rayDir = cosineSample(n, rnd2());
    dirLum = lum(probeDirect(pRel, n, false));
    Hit h = beyond(pRel + n * 0.02, rayDir, 0.01, reach);
    hasHit = h.kind != 0u;
    if (!hasHit)
    {
        hitDist = 10000.0;
        bncLum = lum(skyLight(rayDir));
    }
    else
    {
        hitDist = h.t;
        bncLum = lum(probeDirect(h.position, h.normal, true));
    }
}

groupshared float gsChange[64];
groupshared uint gsGroupMoved;

// Marks the 2 m neighborhood of a world-space point in OFF_GRID_DOOR[side].
void stampDoorVoxels(float3 pWorld, uint side)
{
    float3 pRel = pWorld - gCam.position;
    int3 lo = clamp(int3(floor((pRel - DOOR_RADIUS) / GRID_M)) + GRID_N / 2, 0, GRID_N - 1);
    int3 hi = clamp(int3(floor((pRel + DOOR_RADIUS) / GRID_M)) + GRID_N / 2, 0, GRID_N - 1);
    uint base = OFF_GRID_DOOR + side * GRID_BITS_BYTES;
    [loop] for (int z = lo.z; z <= hi.z; z++)
        [loop] for (int y = lo.y; y <= hi.y; y++)
            [loop] for (int x = lo.x; x <= hi.x; x++)
            {
                uint idx = uint((z * GRID_N.y + y) * GRID_N.x + x);
                world.InterlockedOr(base + (idx >> 5) * 4u, 1u << (idx & 31u));
            }
}

// Step 5: records a moving occluder (door, vehicle, prop) where it was and is (2 m radius).
void recordMoved(float3 oldWorld, float3 newWorld, uint side)
{
    stampDoorVoxels(oldWorld, side);
    stampDoorVoxels(newWorld, side);
    uint local_;
    InterlockedAdd(gsGroupMoved, 1u, local_);
    if (local_ >= 2u) return;
    uint slot_;
    world.InterlockedAdd(OFF_QUICK_META + 4u, 1u, slot_);
    if (slot_ < QUICK_MOVED_MAX)
    {
        world.Store4(OFF_QUICK_MOVED + slot_ * 32u, asuint(float4(oldWorld, DOOR_RADIUS)));
        world.Store4(OFF_QUICK_MOVED + slot_ * 32u + 16u, uint4(asuint(newWorld), gTick));
    }
}

static const uint2 TILE_OFFSETS[4] = { uint2(3u, 3u), uint2(1u, 1u), uint2(6u, 6u), uint2(1u, 6u) };

// Finds a valid non-sky pixel inside tile `tile`, preferring its center.
bool tileSurface(uint2 tile, out uint2 pix, out uint offIdx, out float z, out float3 pRel, out float3 n)
{
    pix = 0u; offIdx = 0u; z = 0.0; pRel = 0.0; n = float3(0.0, 0.0, 1.0);
    [unroll] for (uint k = 0u; k < 4u; k++)
    {
        uint2 q = min(tile * 8u + TILE_OFFSETS[k], gFull - 1u);
        uint idx = q.y * gFull.x + q.x;
        uint2 fg = world.Load2(OFF_FG + idx * 16u);
        float d = asfloat(fg.x);
        if (d > 0.0 && d < FAR_FADE)
        {
            pix = q;
            offIdx = k;
            z = d;
            pRel = viewRay(q) * d;
            n = unpackNormal(fg.y);
            return all(isfinite(pRel)) && all(isfinite(n));
        }
    }
    return false;
}

uint2 packProbe(uint offIdx, uint age, uint tick, bool valid, bool hasHit, uint nPack, uint zPack, float dirExp, float bncExp, float dist)
{
    uint w0 = (offIdx & 3u) | ((age & 7u) << 2) | ((tick & 3u) << 5) | (valid ? (1u << 7) : 0u) | (hasHit ? (1u << 8) : 0u)
        | ((nPack & 0x3ffu) << 9) | ((zPack & 0x1fffu) << 19);
    uint w1 = packF11(dirExp) | (packF11(bncExp) << 11) | (packF10(dist) << 22);
    return uint2(w0, w1);
}

[RootSignature(RS)]
[numthreads(8, 8, 1)]
void tileChange(uint3 id : SV_DispatchThreadID, uint lane : SV_GroupIndex, uint3 group : SV_GroupID)
{
    header();
    if (!QUICK || gFull.x == 0u || gFull.y == 0u || gFull.x * gFull.y > PIXELS) return;
    if (lane == 0u) gsGroupMoved = 0u;
    gsChange[lane] = 0.0;
    GroupMemoryBarrierWithGroupSync();

    uint2 tiles = (gFull + 7u) >> 3;
    bool inTile = all(id.xy < tiles);
    uint side = gTick & 1u;
    float raw = 0.0, change = 0.0;
    loadLamps();

    if (inTile)
    {
        uint2 pix;
        uint offIdx;
        float zCur;
        float3 pCur, nCur;
        bool hasSurf = tileSurface(id.xy, pix, offIdx, zCur, pCur, nCur);
        if (!hasSurf)
        {
            world.Store2(tileProbeAt(id.xy, gFull.x, side), 0u);
        }
        else
        {
            float globalChange = asfloat(facts.Load(992));
            if (!(globalChange >= 0.0) || !isfinite(globalChange)) globalChange = 0.0;
            if (JUMPED) globalChange = 1.0;

            // Reproject current surface into previous frame to locate previous tile & probe.
            axes(FACT_OLD);
            float3 moved = gCam.position - gOld.position;
            float3 pOld = pCur + moved;
            float deep = dot(pOld, gZ);
            float2 uvOld = float2(dot(pOld, gX), -dot(pOld, gY)) / max(deep, 1e-4) * 0.5 + 0.5;
            int2 prevTileI = int2(floor(uvOld * float2(gFull) / 8.0));
            bool reprojOk = !AGED && !JUMPED && deep > 0.05 && all(prevTileI >= 0) && all(prevTileI < int2(tiles))
                && distance(gCam.position, gOld.position) < 5.0;

            float prevChange = 0.0;
            bool keepProbe = false;
            uint2 newProbe = 0u;

            if (reprojOk)
            {
                uint2 prevTile = uint2(prevTileI);
                float pc = f16tof32(world.Load(tileChangeAt(prevTile, gFull.x, side ^ 1u)) & 65535u);
                if (isfinite(pc)) prevChange = saturate(pc);

                uint2 probe = world.Load2(tileProbeAt(prevTile, gFull.x, side ^ 1u));
                bool valid = (probe.x & (1u << 7)) != 0u;
                uint prevTick2 = (probe.x >> 5) & 3u;
                uint prevZPack = (probe.x >> 19) & 0x1fffu;
                float prevZ = unpackF13(prevZPack);
                if (valid && prevTick2 == ((gTick - 1u) & 3u) && prevZ > 0.0 && prevZ < FAR_FADE)
                {
                    uint prevOffIdx = probe.x & 3u;
                    uint prevAge = (probe.x >> 2) & 7u;
                    bool prevHasHit = (probe.x & (1u << 8)) != 0u;
                    uint prevNPack = (probe.x >> 9) & 0x3ffu;
                    uint2 prevPix2 = min(prevTile * 8u + TILE_OFFSETS[prevOffIdx], gFull - 1u);
                    uint prevPix = prevPix2.y * gFull.x + prevPix2.x;
                    float2 prevNdc = (float2(prevPix2) + 0.5) / float2(gFull) * 2.0 - 1.0;
                    float3 prevWorld = gOld.position + (gOld.x * prevNdc.x - gOld.y * prevNdc.y + gOld.z) * prevZ;
                    float3 fromNow = prevWorld - gCam.position;
                    float3 prevN = unpackOct10(prevNPack);

                    // Verify surface continuity before comparing (avoids false positives on disocclusion edges).
                    if (dot(prevN, nCur) > 0.75 && distance(fromNow, pCur) < 1.5 + 0.12 * zCur)
                    {
                        float oldExp = max(gOld.exposure, 1e-20);
                        float dirPrev = unpackF11(probe.y) / oldExp;
                        float bncPrev = unpackF11(probe.y >> 11) / oldExp;
                        float distPrev = unpackF10(probe.y >> 22);
                        uint originTick = gTick - 1u - prevAge;

                        float dirNow, bncNow, distNow;
                        bool hasHitNow;
                        float3 rayDir;
                        evalProbe(fromNow, prevN, prevPix, originTick, dirNow, bncNow, distNow, hasHitNow, rayDir);

                        float floorLum = 0.015 * gLevel / max(gCam.exposure, 1e-20);
                        float relDir = abs(dirNow - dirPrev) / max(max(dirNow, dirPrev), floorLum);
                        float relBnc = abs(bncNow - bncPrev) / max(max(bncNow, bncPrev), floorLum);
                        raw = max(saturate((relDir - 0.08) / 0.42), saturate((relBnc - 0.10) / 0.45));

                        bool hitChanged = (hasHitNow != prevHasHit)
                            || (hasHitNow && abs(distNow - distPrev) > 0.15 + 0.08 * min(distNow, distPrev));
                        if (hitChanged)
                        {
                            raw = max(raw, 0.85);
                            if (distPrev < 60.0 || distNow < 60.0)
                            {
                                float3 oldHit = prevWorld + rayDir * min(distPrev, 60.0);
                                float3 newHit = prevWorld + rayDir * min(distNow, 60.0);
                                recordMoved(prevHasHit && distPrev < 60.0 ? oldHit : newHit, hasHitNow && distNow < 60.0 ? newHit : oldHit, side);
                            }
                        }

                        // When camera is stationary and probe is young (<7 frames), keep it without tracing a second ray.
                        bool staticCam = all(prevTile == id.xy) && distance(gCam.position, gOld.position) < 0.002;
                        if (staticCam && !hitChanged && prevAge < 7u)
                        {
                            keepProbe = true;
                            newProbe = packProbe(prevOffIdx, prevAge + 1u, gTick, true, hasHitNow, prevNPack, prevZPack, dirNow * gCam.exposure, bncNow * gCam.exposure, distNow);
                        }
                    }
                    else if (all(prevTile == id.xy) && distance(gCam.position, gOld.position) < 0.02 && abs(prevZ - zCur) > 0.25 && abs(prevZ - zCur) < 8.0)
                    {
                        // Stationary camera, primary surface depth jumped: guard against sub-pixel TAA/DLSS jitter
                        // across static silhouettes (3x3 neighborhood must all shift for a real moving door/occluder).
                        bool silhouette = false;
                        float tol = 0.15 + 0.05 * prevZ;
                        [loop] for (int dy = -1; dy <= 1 && !silhouette; dy++)
                            [loop] for (int dx = -1; dx <= 1 && !silhouette; dx++)
                            {
                                int2 np = clamp(int2(prevPix2) + int2(dx, dy), int2(0, 0), int2(gFull) - 1);
                                float nz = asfloat(world.Load(OFF_FG + (uint(np.y) * gFull.x + uint(np.x)) * 16u));
                                if (nz > 0.0 && abs(nz - prevZ) <= tol) silhouette = true;
                            }
                        if (!silhouette)
                        {
                            raw = max(raw, 0.90);
                            recordMoved(prevWorld, pCur + gCam.position, side);
                        }
                    }
                }
            }

            if (!keepProbe)
            {
                uint curPix = pix.y * gFull.x + pix.x;
                uint nPack = packOct10(nCur);
                uint zPack = packF13(zCur);
                float3 nUse = unpackOct10(nPack);
                float3 pUse = viewRay(pix) * unpackF13(zPack);
                float dirCur, bncCur, distCur;
                bool hasHitCur;
                float3 rayDirCur;
                evalProbe(pUse, nUse, curPix, gTick, dirCur, bncCur, distCur, hasHitCur, rayDirCur);
                newProbe = packProbe(offIdx, 0u, gTick, true, hasHitCur, nPack, zPack, dirCur * gCam.exposure, bncCur * gCam.exposure, distCur);
            }
            world.Store2(tileProbeAt(id.xy, gFull.x, side), newProbe);

            // Fold in local lamp-dirty / door-dirty grid tags and global change (e.g. sun jump).
            if (gridLampDirty(pCur) || gridDoorDirty(pCur)) raw = max(raw, 0.75);
            raw = max(raw, globalChange);
            change = max(raw, prevChange * 0.80);
            gsChange[lane] = change;
        }
    }

    GroupMemoryBarrierWithGroupSync();

    // Spatial 3x3 cardinal propagation within the 8x8 tile-group (Schied et al. 2018 §4.2).
    if (inTile)
    {
        uint lx = lane & 7u, ly = lane >> 3;
        float nbr = 0.0;
        if (lx > 0u) nbr = max(nbr, gsChange[lane - 1u]);
        if (lx < 7u) nbr = max(nbr, gsChange[lane + 1u]);
        if (ly > 0u) nbr = max(nbr, gsChange[lane - 8u]);
        if (ly < 7u) nbr = max(nbr, gsChange[lane + 8u]);
        change = max(change, 0.65 * nbr);
        world.Store(tileChangeAt(id.xy, gFull.x, side), f32tof16(saturate(change)) | (f32tof16(saturate(raw)) << 16));
    }
    tellWrong();
}
