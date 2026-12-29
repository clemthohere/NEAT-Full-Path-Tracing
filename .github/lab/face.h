// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
//
// Somebody for the lab: a head with ears, a throat, a chest and shoulders in a jacket, made of round shapes that melt into each other, and hair by the strand. The picture has all of it,
// finely; the rays' scene a coarser body, up to half a centimetre beside that, and of the hair a closed shell, as in the title. (Included by lab.cpp, behind its scene; it knows no card.)

// ------------------------------------------------------------- things that are no boxes
struct Thread { V a, b; float ra, rb; u32 id; }; // a stretch of a hair
struct Shape
{
    vector<V> at, n; vector<u32> tri;  // corners, which way it faces there, three of them for each triangle
    vector<Thread> threads;
    struct Node { V lo, hi; u32 first, many; }; // (many = 0: two more nodes, from "first" on)
    vector<Node> nodes; vector<u32> order;
    size_t pieces() const { return tri.size() / 3 + threads.size(); }
    void bounds(u32 k, V& lo, V& hi) const
    {
        V p[3]; int many = 3; float r = 0;
        if (k < tri.size() / 3) for (int i = 0; i < 3; i++) p[i] = at[tri[k * 3 + i]]; else { const Thread& t = threads[k - tri.size() / 3]; p[0] = t.a; p[1] = t.b; many = 2; r = std::max(t.ra, t.rb); }
        lo = {1e30f, 1e30f, 1e30f}; hi = lo * -1;
        for (int i = 0; i < many; i++) { lo = {std::min(lo.x, p[i].x - r), std::min(lo.y, p[i].y - r), std::min(lo.z, p[i].z - r)}; hi = {std::max(hi.x, p[i].x + r), std::max(hi.y, p[i].y + r), std::max(hi.z, p[i].z + r)}; }
    }
    static float side(V lo, V hi) { V d = hi - lo; return d.x < 0 ? 0 : d.x * d.y + d.y * d.z + d.z * d.x; }
    void build()
    {
        u32 n_ = u32(pieces()); order.resize(n_); vector<V> lo(n_), hi(n_), mid(n_); for (u32 i = 0; i < n_; i++) { order[i] = i; bounds(i, lo[i], hi[i]); mid[i] = (lo[i] + hi[i]) * .5f; }
        nodes.clear(); nodes.reserve(n_ * 2 + 2); nodes.push_back({}); vector<std::array<u32, 3>> todo; if (n_) todo.push_back({0, 0, n_});
        while (!todo.empty())
        {
            auto [me, from, to] = todo.back(); todo.pop_back(); V a = {1e30f, 1e30f, 1e30f}, b = a * -1, c = a, d = b; auto grow = [](V& l, V& h, V x, V y) { l = {std::min(l.x, x.x), std::min(l.y, x.y), std::min(l.z, x.z)}; h = {std::max(h.x, y.x), std::max(h.y, y.y), std::max(h.z, y.z)}; };
            for (u32 i = from; i < to; i++) { u32 k = order[i]; grow(a, b, lo[k], hi[k]); grow(c, d, mid[k], mid[k]); }
            nodes[me].lo = a; nodes[me].hi = b;
            if (to - from <= 3) { nodes[me].first = from; nodes[me].many = to - from; continue; }
            // (Sixteen places along the longest way, the one that costs rays the least.)
            V w = d - c; int axis = w.x > w.y && w.x > w.z ? 0 : w.y > w.z ? 1 : 2; float l0 = (&c.x)[axis], wide = (&w.x)[axis]; u32 cut = from;
            if (wide > 1e-9f)
            {
                V bl[16], bh[16]; u32 bn[16] = {}; for (int i = 0; i < 16; i++) { bl[i] = {1e30f, 1e30f, 1e30f}; bh[i] = bl[i] * -1; }
                auto of = [&](u32 k) { return std::min(15, int(((&mid[k].x)[axis] - l0) / wide * 16)); };
                for (u32 i = from; i < to; i++) { u32 k = order[i]; int q = of(k); bn[q]++; grow(bl[q], bh[q], lo[k], hi[k]); }
                float best = 1e30f, right[16]; int at_ = -1; { V l = {1e30f, 1e30f, 1e30f}, h = l * -1; u32 m = 0; for (int i = 15; i > 0; i--) { m += bn[i]; grow(l, h, bl[i], bh[i]); right[i] = side(l, h) * m; } }
                { V l = {1e30f, 1e30f, 1e30f}, h = l * -1; u32 m = 0; for (int i = 0; i < 15; i++) { m += bn[i]; grow(l, h, bl[i], bh[i]); float all = side(l, h) * m + right[i + 1]; if (m && m < to - from && all < best) { best = all; at_ = i; } } }
                if (at_ >= 0) cut = u32(std::partition(order.begin() + from, order.begin() + to, [&](u32 k) { return of(k) <= at_; }) - order.begin());
            }
            if (cut <= from || cut >= to) cut = (from + to) / 2;
            u32 kids = u32(nodes.size()); nodes.push_back({}); nodes.push_back({}); nodes[me].first = kids; nodes[me].many = 0; todo.push_back({kids, from, cut}); todo.push_back({kids + 1, cut, to});
        }
    }
    // The nearest from "from" to "t" ("any": any), whose number comes back, or -1; "n" how it faces there, "runs" along which way a hair goes.
    int cast(V o, V d, float from, float& t, V& n_, V& runs, bool any) const
    {
        if (order.empty()) return -1;
        int found = -1; float u = 0, v = 0; u32 stack[64]; int top = 0; stack[top++] = 0; V in = {1 / (fabsf(d.x) > 1e-12f ? d.x : 1e-12f), 1 / (fabsf(d.y) > 1e-12f ? d.y : 1e-12f), 1 / (fabsf(d.z) > 1e-12f ? d.z : 1e-12f)};
        auto enters = [&](const Node& b) { float x0 = (b.lo.x - o.x) * in.x, x1 = (b.hi.x - o.x) * in.x, y0 = (b.lo.y - o.y) * in.y, y1 = (b.hi.y - o.y) * in.y, z0 = (b.lo.z - o.z) * in.z, z1 = (b.hi.z - o.z) * in.z;
            float a = std::max(std::max(std::min(x0, x1), std::min(y0, y1)), std::max(std::min(z0, z1), from)), e = std::min(std::min(std::max(x0, x1), std::max(y0, y1)), std::min(std::max(z0, z1), t)); return a <= e * 1.0000004f ? a : 1e30f; };
        if (enters(nodes[0]) >= 1e30f) return -1;
        const u32 flat = u32(tri.size() / 3); const float dd = dot(d, d);
        while (top)
        {
            const Node& b = nodes[stack[--top]];
            if (!b.many)
            {
                float x = enters(nodes[b.first]), y = enters(nodes[b.first + 1]); u32 k = b.first; if (y < x) { std::swap(x, y); k++; }
                if (y < 1e30f) stack[top++] = k == b.first ? b.first + 1 : b.first; if (x < 1e30f) stack[top++] = k;
                continue;
            }
            for (u32 i = b.first; i < b.first + b.many; i++)
            {
                u32 k = order[i];
                if (k < flat)
                {
                    V p = at[tri[k * 3]], e = at[tri[k * 3 + 1]] - p, f = at[tri[k * 3 + 2]] - p, h = cross(d, f); float a = dot(e, h); if (fabsf(a) < 1e-20f) continue;
                    V s = o - p; float x = dot(s, h) / a; if (x < -1e-6f || x > 1.000001f) continue; V q = cross(s, e); float y = dot(d, q) / a; if (y < -1e-6f || x + y > 1.000001f) continue;
                    float z = dot(f, q) / a; if (z <= from || z >= t) continue; t = z; found = int(k); u = x; v = y; if (any) return found;
                }
                else
                {
                    // (A round thread; from the place nearest to it, or its few tenths of a millimetre are lost in the numbers.)
                    const Thread& h = threads[k - flat]; V run = h.b - h.a; float len = sqrtf(dot(run, run)); if (!(len > 1e-9f)) continue; run = run * (1 / len);
                    float t0 = dot(h.a + run * (len * .5f) - o, d) / dd; V s = o + d * t0 - h.a; float r = (h.ra + h.rb) * .5f, sa = dot(s, run), da = dot(d, run); V so = s - run * sa, da_ = d - run * da;
                    float A = dot(da_, da_), B = dot(so, da_), C = dot(so, so) - r * r, D = B * B - A * C; if (!(D > 0) || A < 1e-12f) continue;
                    float x = (-B - sqrtf(D)) / A, z = x + t0, along = sa + x * da; if (z <= from || z >= t || along < -r || along > len + r) continue;
                    t = z; found = int(k); if (any) return found; V out = so + da_ * x; n_ = out * (1 / std::max(sqrtf(dot(out, out)), 1e-12f)); runs = run;
                }
            }
        }
        if (found >= 0 && u32(found) < flat) { const u32* c = &tri[found * 3]; V m = n[c[0]] * (1 - u - v) + n[c[1]] * u + n[c[2]] * v; n_ = norm(m); runs = {0, 0, 0}; }
        return found;
    }
};
// The skin of what "f" is below 0 of, in cells so wide: a place in each cell it goes through, moved onto it ("surface nets", after Gibson 1998).
template <class F> static std::shared_ptr<Shape> skinOf(F f, V lo, V hi, float cell)
{
    auto s = std::make_shared<Shape>(); int nx = int((hi.x - lo.x) / cell) + 2, ny = int((hi.y - lo.y) / cell) + 2, nz = int((hi.z - lo.z) / cell) + 2; vector<float> v(size_t(nx) * ny * nz); auto i_ = [&](int x, int y, int z) { return (size_t(z) * ny + y) * nx + x; };
    { std::atomic<int> next{0}; vector<std::thread> crew; for (int k = 0; k < 4; k++) crew.emplace_back([&]() { for (int z; (z = next++) < nz;) for (int y = 0; y < ny; y++) for (int x = 0; x < nx; x++) v[i_(x, y, z)] = f(lo + V{x * cell, y * cell, z * cell}); }); for (auto& c : crew) c.join(); }
    auto slope = [&](V p) { const float e = 6e-4f; return V{f(p + V{e, 0, 0}) - f(p - V{e, 0, 0}), f(p + V{0, e, 0}) - f(p - V{0, e, 0}), f(p + V{0, 0, e}) - f(p - V{0, 0, e})} * (.5f / e); };
    vector<u32> place(v.size(), ~0u);
    for (int z = 0; z + 1 < nz; z++) for (int y = 0; y + 1 < ny; y++) for (int x = 0; x + 1 < nx; x++)
    {
        float c[8]; int in = 0; for (int k = 0; k < 8; k++) { c[k] = v[i_(x + (k & 1), y + (k >> 1 & 1), z + (k >> 2))]; in += c[k] < 0; } if (in == 0 || in == 8) continue;
        V sum = {0, 0, 0}; float many = 0; for (int k = 0; k < 8; k++) for (int b = 1; b < 8; b <<= 1) { if (k & b) continue; float p = c[k], q = c[k | b]; if ((p < 0) == (q < 0)) continue; float t = p / (p - q); V a = {float(k & 1), float(k >> 1 & 1), float(k >> 2)}; (&a.x)[b >> 1] = t; sum = sum + a; many++; }
        V p = lo + (V{float(x), float(y), float(z)} + sum * (1 / many)) * cell, was = p; for (int k = 0; k < 3; k++) { V g = slope(p); p = p - g * (f(p) / std::max(dot(g, g), .05f)); } { V m = p - was; if (!(dot(m, m) < cell * cell)) p = was; }
        place[i_(x, y, z)] = u32(s->at.size()); s->at.push_back(p); V g = slope(p); s->n.push_back(dot(g, g) > 1e-12f ? norm(g) : V{0, 0, 1});
    }
    auto four = [&](size_t a, size_t b, size_t c, size_t d) { u32 q[4] = {place[a], place[b], place[c], place[d]}; for (u32 k : q) if (k == ~0u) return; for (auto t : {std::array<u32, 3>{q[0], q[1], q[2]}, std::array<u32, 3>{q[0], q[2], q[3]}}) { V x = s->at[t[0]], y = s->at[t[1]], z = s->at[t[2]]; if (dot(cross(y - x, z - x), s->n[t[0]] + s->n[t[1]] + s->n[t[2]]) < 0) std::swap(t[1], t[2]); s->tri.insert(s->tri.end(), t.begin(), t.end()); } };
    for (int z = 1; z + 1 < nz; z++) for (int y = 1; y + 1 < ny; y++) for (int x = 1; x + 1 < nx; x++)
    {
        bool a = v[i_(x, y, z)] < 0; if (a != (v[i_(x + 1, y, z)] < 0)) four(i_(x, y - 1, z - 1), i_(x, y, z - 1), i_(x, y, z), i_(x, y - 1, z)); if (a != (v[i_(x, y + 1, z)] < 0)) four(i_(x - 1, y, z - 1), i_(x, y, z - 1), i_(x, y, z), i_(x - 1, y, z)); if (a != (v[i_(x, y, z + 1)] < 0)) four(i_(x - 1, y - 1, z), i_(x, y - 1, z), i_(x, y, z), i_(x - 1, y, z));
    }
    return s;
}

// ------------------------------------------------------------- somebody
// (Metres from the middle of the head; the face looks to -y, z is up.)
static float eggOf(V p, V c, V r) { p = p - c; V a = {p.x / r.x, p.y / r.y, p.z / r.z}, b = {a.x / r.x, a.y / r.y, a.z / r.z}; float k = sqrtf(dot(a, a)), m = sqrtf(dot(b, b)); return m > 1e-9f ? k * (k - 1) / m : -std::min(r.x, std::min(r.y, r.z)); }
static float rodOf(V p, V a, V b, float ra, float rb) { V d = b - a, q = p - a; float t = sat(dot(q, d) / dot(d, d)); V e = q - d * t; return sqrtf(dot(e, e)) - (ra + (rb - ra) * t); }
static float melt(float a, float b, float k) { float h = std::max(k - fabsf(a - b), 0.f) / k; return std::min(a, b) - h * h * k * .25f; }
static float carve(float a, float b, float k) { return -melt(-a, b, k); } // "a" without "b"
static V mir(V p) { return {fabsf(p.x), p.y, p.z}; }
static float skullOf(V p) { return eggOf(p, {0, .012f, .035f}, {.074f, .095f, .085f}); }
static float headOf(V p)
{
    V m = mir(p); float d = skullOf(p);
    d = melt(d, eggOf(p, {0, -.026f, -.02f}, {.061f, .064f, .086f}), .03f);
    d = melt(d, rodOf(m, {.047f, .004f, -.058f}, {.012f, -.066f, -.096f}, .021f, .02f), .03f);
    d = melt(d, eggOf(p, {0, -.077f, -.097f}, {.021f, .016f, .015f}), .018f);
    d = melt(d, eggOf(m, {.043f, -.062f, -.016f}, {.023f, .02f, .02f}), .025f);
    d = melt(d, rodOf(p, {-.032f, -.083f, .03f}, {.032f, -.083f, .03f}, .0095f, .0095f), .016f);
    d = carve(d, eggOf(m, {.031f, -.104f, .01f}, {.019f, .02f, .0135f}), .012f);
    d = melt(d, eggOf(m, {.031f, -.0765f, .009f}, {.0145f, .0135f, .0125f}), .004f);
    d = melt(d, rodOf(p, {0, -.088f, .016f}, {0, -.111f, -.021f}, .0068f, .0098f), .011f);
    d = melt(d, eggOf(m, {.0115f, -.099f, -.026f}, {.0075f, .0095f, .0075f}), .006f);
    d = melt(d, eggOf(p, {0, -.0905f, -.0505f}, {.023f, .0095f, .0056f}), .005f);
    d = melt(d, eggOf(p, {0, -.0895f, -.0622f}, {.0195f, .0098f, .0066f}), .005f);
    return d;
}
static float bodyOf(V p) // the skin below the jaw
{
    V m = mir(p); float d = rodOf(p, {0, .022f, -.07f}, {0, .042f, -.215f}, .053f, .058f);
    d = melt(d, rodOf(m, {.06f, .028f, -.055f}, {.017f, -.012f, -.207f}, .011f, .0115f), .022f);
    d = melt(d, eggOf(p, {0, -.027f, -.135f}, {.0105f, .011f, .016f}), .014f);
    d = melt(d, eggOf(p, {0, .06f, -.36f}, {.165f, .098f, .165f}), .035f);
    return melt(d, rodOf(m, {.016f, -.018f, -.224f}, {.055f, -.006f, -.226f}, .008f, .007f), .02f);
}
static float skinAt(V p) { return melt(headOf(p), bodyOf(p), .012f); }
static float clothAt(V p, float less = 0) // ("less": thinner by so much, but for the collar)
{
    V m = mir(p); float d = melt(rodOf(m, {.055f, .055f, -.232f}, {.185f, .062f, -.285f}, .056f, .062f), eggOf(p, {0, .062f, -.42f}, {.2f, .125f, .23f}), .04f);
    d = melt(d, rodOf(m, {.187f, .062f, -.285f}, {.232f, .06f, -.56f}, .061f, .056f), .03f);
    d = melt(d, eggOf(p, {0, .06f, -.36f}, {.178f, .11f, .178f}), .02f);
    d += .0022f * sinf(p.z * 95 + 9 * sinf(p.x * 21)) * sinf(p.x * 60 + p.z * 40) + .0016f * sinf(p.x * 140 - p.z * 60);
    // Open in front, in a V down to the breast bone; and a collar that stands off the neck.
    float v = std::max((m.x - (.3f + p.z + .06f) * .52f) * .887f, p.y - .035f); if (p.z > -.2f) v = std::max(v, -1.f);
    d = std::max(d, -v) + less; { V q = {p.x, p.y - .045f, 0}; float around = sqrtf(dot(q, q)), at = .083f + .28f * (p.z + .2f), band = std::max(fabsf(around - at) - .0036f, fabsf(p.z + .2f) - .036f); band = std::max(band, -std::max(m.x - .036f - .5f * std::max(p.z + .2f, -.03f), p.y - .0f)); d = std::min(melt(d, band, .004f), band); }
    return d;
}
// Where hair may be: around the skull, down to the neck behind and over the ear on the left; not in the face, nor before the other ear.
static float faceOpen(V p) { return std::min(eggOf(p, {.004f, -.095f, -.045f}, {.0725f, .085f, .105f}), eggOf(p, {-.09f, .004f, -.012f}, {.036f, .034f, .045f})); }
static float hairAround(V p) { float d = eggOf(p, {0, .02f, .038f}, {.0935f, .1135f, .106f}); d = melt(d, eggOf(p, {0, .068f, -.055f}, {.086f, .056f, .1f}), .03f); return melt(d, eggOf(p, {.078f, .012f, -.05f}, {.0225f, .046f, .098f}), .02f); }
static float hairAt(V p) { return std::max(hairAround(p), -faceOpen(p)); }
static u32 mixed(u32 x) { x ^= x >> 16; x *= 0x7feb352du; x ^= x >> 15; x *= 0x846ca68bu; return x ^ (x >> 16); }
struct Dice { u32 s; float operator()() { s += 0x9e3779b9u; return float(mixed(s) >> 8) / 16777216.f; } };
template <class F> static V slopeOf(F f, V p) { const float e = 1e-3f; V g = {f(p + V{e, 0, 0}) - f(p - V{e, 0, 0}), f(p + V{0, e, 0}) - f(p - V{0, e, 0}), f(p + V{0, 0, e}) - f(p - V{0, 0, e})}; float l = sqrtf(dot(g, g)); return l > 1e-9f ? g * (1 / l) : V{0, 0, 1}; }
// Hair by the strand, in locks: each lock has a way of its own over the skull, combed from a parting to the sides and back, and its hairs go along with it, closer to each other towards the tips.
static std::shared_ptr<Shape> hairOf(u32 locks, u32 each, float thick)
{
    auto s = std::make_shared<Shape>(); Dice u = {77}; const int steps = 18;
    for (u32 l = 0, tries = 0; l < locks && tries < locks * 50; tries++)
    {
        float z = 1 - 2 * u(), a = 6.2831853f * u(), r = sqrtf(std::max(1 - z * z, 0.f)); V way = {r * cosf(a), r * sinf(a), z}, root = V{0, .012f, .035f} + V{way.x * .074f, way.y * .095f, way.z * .085f};
        if (root.z < -.045f || faceOpen(root) < .006f || hairAround(root) > -.004f) continue;
        l++; float layer = .002f + .0165f * powf(u(), .8f), length_ = .11f + .13f * u(), curl = .0035f * u(), turn = 6.28f * u(), spin = 25 + 45 * u(), left = root.x < .022f ? -1.f : 1.f; V p = root, d = slopeOf(skullOf, root); vector<V> guide = {p};
        for (int i = 1; i <= steps; i++)
        {
            V n_ = slopeOf(headOf, p), to = V{left * .65f * sat((p.z - .02f) / .06f), .42f, -.95f}; to = to - n_ * dot(to, n_); d = norm(d * .55f + norm(to) * .45f + (i < 3 ? n_ * .5f : V{0, 0, 0})); p = p + d * (length_ / steps);
            float deep = layer * sat(i / 4.f) + .001f, h = headOf(p); h = std::min(h, bodyOf(p)); if (h < deep) p = p + slopeOf(skinAt, p) * (deep - h); else if (h > deep && i > 2) p = p - slopeOf(skinAt, p) * std::min((h - deep) * .5f, .004f);
            float f = faceOpen(p); if (f < .001f) p = p + slopeOf(faceOpen, p) * (.001f - f);
            float o = hairAround(p); if (o > -.001f) p = p - slopeOf(hairAround, p) * (o + .001f);
            guide.push_back(p);
        }
        for (u32 k = 0; k < each; k++)
        {
            float q = 6.2831853f * u(), w = sqrtf(u()) * .0085f, wild = u() < .035f ? .004f + .014f * u() : .0008f, own = 6.28f * u(), cut = .7f + .3f * u(), sx = u() - .5f, sy = u() - .5f, sz = u() - .3f, tone = u(); V had = {0, 0, 0}; u32 id = (l * each + k) << 8 | u32(tone * 255);
            for (int i = 0; i <= steps; i++)
            {
                float t = float(i) / steps; if (t > cut) break; V along = norm(guide[std::min(i + 1, steps)] - guide[std::max(i - 1, 0)]), n_ = slopeOf(skullOf, guide[i]), beside = norm(cross(along, n_)), up = cross(beside, along);
                float close = w * (1 - .55f * t), c = curl * t; V at_ = guide[i] + beside * (cosf(q) * close + c * sinf(turn + spin * t)) + up * (sinf(q) * close * .45f + c * cosf(turn + spin * t)) + V{sx, sy, sz} * (wild * t * 2 + .0006f * sinf(own + 9 * t));
                float h = headOf(at_); if (h < .0006f) at_ = at_ + slopeOf(headOf, at_) * (.0006f - h);
                if (i) s->threads.push_back({had, at_, thick * (1.f - .3f * t), thick * (1.f - .3f * (t + 1.f / steps)), id}); had = at_;
            }
        }
    }
    return s;
}
// Locks that hang beside the throat, half a centimetre to three off it, on the side that has no sun ("hanging=1"; 2: closer, two to ten millimetres): the skin's edge beside them.
static void hangingOf(Shape& s, float thick, bool close)
{
    Dice u = {4711}; const int steps = 16;
    for (u32 l = 0; l < 46; l++)
    {
        const bool loose = l >= 40; const float turn = (loose ? 28 + 20 * u() : 50 + 58 * u()) * .0174533f, gap = close ? .0015f + .009f * u() : .005f + .025f * u(), low = -.168f - .03f * u(), bow = .25f * (u() - .5f), wave_ = 6.28f * u(); vector<V> guide;
        for (int i = 0; i <= steps; i++)
        {
            float t = float(i) / steps, z = -.045f + (low + .045f) * t, a = turn + bow * t + .05f * sinf(wave_ + 7 * t); V out = {-.408f * cosf(a) - .913f * sinf(a), -.913f * cosf(a) + .408f * sinf(a), 0}, p = V{0, .022f + (-.07f - z) * .138f, z} + out * .05f;
            for (int k = 0; k < 12; k++) p = p + out * ((gap - std::min(skinAt(p), clothAt(p) + gap - .0025f)) * .8f); guide.push_back(p);
        }
        for (u32 k = 0; k < (loose ? 7u : 34u); k++)
        {
            float q = 6.2831853f * u(), w = sqrtf(u()) * (loose ? .002f : .0055f), own = 6.28f * u(), cut = .75f + .25f * u(), tone = u(); V had = {0, 0, 0}; u32 id = (900000u + l * 64 + k) << 8 | u32(tone * 255);
            for (int i = 0; i <= steps; i++)
            {
                float t = float(i) / steps; if (t > cut) break; V along = norm(guide[std::min(i + 1, steps)] - guide[std::max(i - 1, 0)]), beside = norm(cross(along, V{.408f, .913f, 0})), up = cross(beside, along); float close = w * (.8f + .4f * sinf(own + 4 * t));
                V p = guide[i] + beside * (cosf(q) * close) + up * (sinf(q) * close * .6f); float h = std::min(skinAt(p), clothAt(p)); if (h < .001f) p = p + slopeOf(skinAt, p) * (.001f - h);
                if (i) s.threads.push_back({had, p, thick, thick, id}); had = p;
            }
        }
    }
}
// An ear: a thin shell, thicker at its rim.
static float earAt(V p, float s) { p = {p.x * s, p.y, p.z}; V q = p - V{.0745f, .012f, -.008f}; float c = .9135f, k = .4067f; V r = {q.x * c - q.y * k, q.x * k + q.y * c, q.z}; r.y -= .25f * r.z; float d = eggOf(r, {.008f, .011f, 0}, {.0046f, .0175f, .031f}); return carve(d, eggOf(r, {.0145f, .009f, .003f}, {.0075f, .0095f, .018f}), .004f); }

enum { OF_HEAD = 1, OF_EAR, OF_CLOTH, OF_HAIR, OF_SHELL };
typedef Scene::Turned Turned;
static void turnShape(Shape& s, const Turned& t) { Turned way = t; way.at = {0, 0, 0}; for (V& p : s.at) p = t.out(p); for (V& n : s.n) n = way.out(n); for (Thread& h : s.threads) { h.a = t.out(h.a); h.b = t.out(h.b); } }
// What of somebody a place is, for the tables.
enum { NOBODY, CHEEK, FACE, THROAT, CHEST, EAR, CLOTH, HAIR_SUN, HAIR_SHADE, HAIR_BETWEEN, HAIR_EDGE, PARTS_OF };
static const char* const PART_NAMES[] = {"nobody", "cheek", "face", "throat", "chest", "ear", "cloth", "hair sun", "hair shade", "hair half", "hair edge"};
static int partAt(int part, V p) // ("p": from the middle of the head)
{
    if (part == OF_EAR) return EAR; if (part == OF_CLOTH) return CLOTH; if (part == OF_HAIR) return HAIR_BETWEEN; if (part != OF_HEAD) return NOBODY;
    if (headOf(p) < bodyOf(p) && p.z > -.112f) return p.z > -.06f && p.z < .0f && fabsf(p.x) > .02f && p.y < -.01f ? CHEEK : FACE;
    return p.z > -.205f ? THROAT : CHEST;
}
// Where sunlit skin glows on skin beside it that lies in shade: the upper lip under the nose, under the lower lip, the socket of the eye on the side of the sun, beside the nose there; and all of the
// face below the eyes, which has the sum of it. (Bits, for a place may be in more than one.)
enum { UNDER_NOSE = 1, UNDER_LIP = 2, EYE = 4, BESIDE_NOSE = 8, LOWER = 16, UNDER_CHIN = 32, GLOWS_OF = 6 };
static const char* const GLOW_NAMES[] = {"under nose", "under lip", "eye", "nose side", "lower face", "under chin"};
static int glowAt(int part, V p) // ("p": from the middle of the head)
{
    if (partAt(part, p) != FACE && partAt(part, p) != CHEEK) return 0; int of = p.z < -.006f && p.z > -.095f ? LOWER : 0;
    if (fabsf(p.x) < .02f && p.z > -.046f && p.z < -.031f && p.y < -.07f && p.y > -.1f) of |= UNDER_NOSE;
    if (fabsf(p.x) < .02f && p.z > -.083f && p.z < -.0665f && p.y < -.07f) of |= UNDER_LIP;
    if (p.x > .012f && p.x < .05f && p.z > -.004f && p.z < .024f) of |= EYE;
    if (p.x > .012f && p.x < .032f && p.z > -.03f && p.z < -.004f) of |= BESIDE_NOSE;
    return of;
}
// Bumps by chance, smooth between places a unit apart: three numbers of -1 to 1.
static V bumps(V p, u32 seed)
{
    int x = int(floorf(p.x)), y = int(floorf(p.y)), z = int(floorf(p.z)); V f = {p.x - x, p.y - y, p.z - z}, sum = {0, 0, 0}; f = {f.x * f.x * (3 - 2 * f.x), f.y * f.y * (3 - 2 * f.y), f.z * f.z * (3 - 2 * f.z)};
    for (int k = 0; k < 8; k++) { int a = k & 1, b = k >> 1 & 1, c = k >> 2; u32 h = mixed(u32(x + a) * 0x9e3779b1u ^ mixed(u32(y + b) * 0x85ebca77u ^ mixed(u32(z + c) * 0xc2b2ae3du ^ seed))); float w = (a ? f.x : 1 - f.x) * (b ? f.y : 1 - f.y) * (c ? f.z : 1 - f.z); sum = sum + V{(h & 1023) / 511.5f - 1, (h >> 10 & 1023) / 511.5f - 1, (h >> 20 & 1023) / 511.5f - 1} * w; }
    return sum;
}
// A normal with the fine relief of skin on it, pores and creases, or of cloth: slopes of a tenth to three tenths. "cell": how wide a pore is (metres; as many pixels as a real one has in play).
static V finely(V p, V n, float cell, bool skin, float strong)
{
    V b = skin ? bumps(p * (1 / cell), 1) * .36f + bumps(V{p.x * .55f, p.y * .55f, p.z * 1.3f} * (.4f / cell), 2) * .27f : bumps(V{p.x * 1.4f, p.y * 1.4f, p.z * .7f} * (1 / cell), 3) * .4f;
    b = (b - n * dot(b, n)) * strong; return norm(n + b);
}
// What may be asked of these scenes ("keys" of the lab).
struct Asked { u32 locks = 900, each = 32; float thick = .00025f, beside = 1, fine = .0028f; u32 hanging = 0; V hair = {.12f, .062f, .031f}; };
static float wave(V p) { return .5f + .5f * sinf(p.x * 47 + 3 * sinf(p.z * 31)) * sinf(p.y * 53 + 2.f) * sinf(p.z * 41 + 1.f); }
// Everybody of it in the scene: "seen" the picture's, "met" the rays'.
static void addSomebody(Scene& s, const Asked& k)
{
    const float turn = .42f; Turned t; t.at = {0, 0, 1.6f}; t.c = cosf(turn); t.s = sinf(turn); s.who = t; const V skin = {.52f, .335f, .255f}, cloth = {.17f, .19f, .24f}, hair = k.hair;
    auto add = [&](const char* name, std::shared_ptr<Shape> of, V colour, float rough, float mirror, int where, u32 number, u32 mask, int part) { turnShape(*of, t); of->build(); Box b = {of->nodes[0].lo, of->nodes[0].hi, colour, rough, mirror, where}; b.name = name; b.shape = of; b.number = number; b.family = 1; b.mask = mask; b.part = part; s.boxes.push_back(b); };
    const float o = .0025f * k.beside, w = .0025f * k.beside; const bool same = !(k.beside > 0);
    add("skin", skinOf(skinAt, {-.17f, -.13f, -.4f}, {.17f, .17f, .14f}, k.fine), skin, .45f, .028f, 1, 159, 0x80, OF_HEAD);
    for (float side : {-1.f, 1.f}) add(side < 0 ? "left ear" : "right ear", skinOf([=](V p) { return earAt(p, side); }, {side < 0 ? -.12f : .045f, -.03f, -.055f}, {side < 0 ? -.045f : .12f, .055f, .04f}, .0014f), skin, .45f, .028f, 1, 159, 0x80, OF_EAR);
    add("jacket", skinOf([](V p) { return clothAt(p); }, {-.32f, -.12f, -.66f}, {.32f, .22f, -.13f}, .0036f), cloth, .85f, .04f, 1, 160, 0x80, OF_CLOTH);
    if (k.locks) { auto h = hairOf(k.locks, k.each, k.thick); if (k.hanging) hangingOf(*h, k.thick, k.hanging == 2); add("hair", h, hair, .42f, .0465f, 1, 161, 0x80, OF_HAIR); }
    add("skin met", skinOf([=](V p) { return skinAt(p) + o + w * (2 * wave(p) - 1); }, {-.17f, -.13f, -.4f}, {.17f, .17f, .14f}, same ? k.fine : .0075f), skin, .45f, .028f, 2, 159, 0x80, OF_HEAD);
    for (float side : {-1.f, 1.f}) add("ear met", skinOf([=](V p) { return earAt(p, side); }, {side < 0 ? -.12f : .045f, -.03f, -.055f}, {side < 0 ? -.045f : .12f, .055f, .04f}, same ? .0014f : .003f), skin, .45f, .028f, 2, 159, 0x80, OF_EAR);
    add("jacket met", skinOf([=](V p) { return clothAt(p, o + w * (2 * wave(p) - 1)); }, {-.32f, -.12f, -.66f}, {.32f, .22f, -.13f}, same ? .0036f : .0055f), cloth, .85f, .04f, 2, 160, 0x80, OF_CLOTH);
    if (k.locks) add("hair met", skinOf(hairAt, {-.13f, -.13f, -.2f}, {.13f, .17f, .17f}, .006f), hair, .42f, .0465f, 2, 161, 0x01, OF_SHELL);
    Box legs = {{-.15f, -.08f, 0}, {.15f, .13f, 1.05f}, {.1f, .1f, .12f}, .85f, .04f, 3}; legs.name = "legs"; legs.family = 1; legs.number = 160; legs.mask = 0x80; s.boxes.push_back(legs);
}
static Scene faceScene(const string& name, const Asked& k)
{
    Scene s; const V white = {.62f, .6f, .56f};
    if (name == "faceroom")
    {
        // By a window, which is on the left and before the face; the rest of the room behind.
        s.boxes.push_back({{-2.2f, -2.4f, -.2f}, {2.4f, 3.2f, 0}, {.3f, .18f, .1f}, .4f, .04f, 3}); s.boxes.push_back({{-2.2f, -2.4f, 2.6f}, {2.4f, 3.2f, 2.8f}, white, .9f, 0, 3});
        s.boxes.push_back({{2.2f, -2.4f, 0}, {2.4f, 3.2f, 2.6f}, {.5f, .2f, .14f}, .8f, 0, 3}); s.boxes.push_back({{-2, 3, 0}, {2.2f, 3.2f, 2.6f}, white, .8f, 0, 3}); s.boxes.push_back({{-2, -2.4f, 0}, {2.2f, -2.2f, 2.6f}, white, .8f, 0, 3});
        wallWithHole(s, -2.2f, -2, -2.4f, 3.2f, 0, 2.6f, -1.7f, .2f, .9f, 2.2f, white); s.boxes.push_back({{.4f, 2.4f, 0}, {1.7f, 3, 1.9f}, {.3f, .18f, .1f}, .35f, .04f, 3});
        s.boxes.push_back({{-60, -60, -.6f}, {60, 60, -.35f}, {.3f, .29f, .27f}, .8f, 0, 3}); s.boxes.push_back({{-16, -14, -.35f}, {-10, 12, 6}, {.55f, .42f, .33f}, .8f, 0, 3});
        s.sun = norm({.62f, -.2f, .6f}); s.sunny = {9, 8.2f, 7}; s.high = {.35f, .55f, 1.0f}; s.low = {.8f, .85f, .95f}; s.exposure = 5;
    }
    else
    {
        // A street: a house right behind on the left, the open street on the right, houses across it, and a van that keeps a low sun from all below the chin.
        s.boxes.push_back({{-80, -80, -.3f}, {80, 80, 0}, {.2f, .19f, .18f}, .85f, 0, 3}); s.boxes.push_back({{-20, 2.8f, 0}, {.12f, 12, 7}, {.55f, .4f, .3f}, .8f, 0, 3}); s.boxes.push_back({{5, 26, 0}, {24, 38, 9}, {.6f, .58f, .52f}, .8f, 0, 3});
        s.boxes.push_back({{-20, -18, 0}, {24, -9, 6}, {.42f, .24f, .18f}, .8f, 0, 3}); s.boxes.push_back({{2.6f, -2.6f, .3f}, {4.7f, 2.4f, 2.76f}, {.55f, .56f, .58f}, .4f, .04f, 3}); s.boxes.push_back({{2.8f, -2.2f, 0}, {4.5f, 2, .3f}, {.03f, .03f, .03f}, .8f, 0, 3});
        s.sun = norm({.86f, -.22f, .42f}); s.sunny = {8.5f, 6.2f, 3.9f}; s.high = {.22f, .36f, .72f}; s.low = {.85f, .74f, .62f}; s.exposure = .62f;
        if (name == "facenoon") { s.sun = norm({.28f, -.35f, .85f}); s.sunny = {11, 10.4f, 9.4f}; s.high = {.3f, .5f, .95f}; s.low = {.75f, .85f, 1.0f}; s.exposure = .36f; }
        if (name == "facenight")
        {
            s.sunny = {0, 0, 0}; s.high = {.002f, .003f, .006f}; s.low = {.006f, .005f, .006f}; s.exposure = 6;
            s.lights.push_back({{1.9f, -2.2f, 3.4f}, {160, 95, 38}, .1f, 30}); s.lights.push_back({{-.03f, 1.5f, 1.64f}, {12, 13, 16}, .05f, 15});
        }
    }
    for (Box& b : s.boxes) b.mask = 0x7e; // (0x80 is people's, 0x01 their hair's)
    s.eye = {0, -1.2f, 1.56f}; s.look = {0, 0, 1.535f}; s.fov = 35;
    addSomebody(s, k); return s;
}
// The camera as a player has it: so far from the head and so many degrees around it (204: right behind, 114 the side with the sun, 294 the other).
static void aroundThem(Scene& s, float round_, float dist) { float a = round_ * 3.14159265f / 180; if (dist > 0) { s.eye = {sinf(a) * dist, -cosf(a) * dist, 1.6f + .1f * dist}; s.look = {0, 0, 1.56f}; } }
