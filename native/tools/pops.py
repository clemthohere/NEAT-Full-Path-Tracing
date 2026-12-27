"""What comes, goes or changes places among the things rays can hit, in a film of a test scene that moves (`film NAME FRAMES EVERY`, docs/scenes/pops.txt).

  python pops.py NAME.rays [--view PITCH,HEADING,FOV] [--near 60] [--list 1,4] [--most 25] [--out FOLDER]

A shadow or a mirror image jumps where a thing comes into the rays' scene near the camera, leaves it there, or makes room for another one at the same place (a
coarser level). What stands still gives the way of the camera from frame to frame; with it every thing has a place in the world, and is followed from there.
Told are the events nearest to the camera: when, how far away, of how many parts, and where in the picture with --view (the camera's pitch, heading and field
of view, which stay while it flies). --out gets the pictures before and behind each of the nearest ones, with the place marked. NAME.png lies beside it.
"""
import argparse, collections, math, pathlib
import numpy as np
from PIL import Image, ImageDraw
import films

SAME = 0.35     # metres a thing at rest may seem to move between two frames
SWAP = 0.8      # metres between a thing and the one that takes its place
FAST = 45.0     # metres a second of the fastest thing
TOGETHER = 3.0  # metres between parts of one event


def frames_of(path: pathlib.Path):
    """The lists by the structure they are for, each with its frames in order: (frame, instances)."""
    out: dict[int, dict[int, np.ndarray]] = collections.defaultdict(dict)
    for frame, to, instances in films.lists(path):
        out[to][frame] = instances
    return list(out.values())


def parts(i: np.ndarray):
    at = i[:, [3, 7, 11]].copy().view(np.float32).astype(np.float64)
    own = i[:, 14].astype(np.uint64) | i[:, 15].astype(np.uint64) << np.uint64(32)
    good = np.isfinite(at).all(1) & (own != 0)
    return at[good], own[good], (i[:, 12] >> 24)[good]


def way(a, b) -> np.ndarray:
    """How far what stands still has moved for the camera."""
    (pa, oa, _), (pb, ob, _) = a, b
    ua, ia, ca = np.unique(oa, return_index=True, return_counts=True)
    ub, ib, cb = np.unique(ob, return_index=True, return_counts=True)
    _, x, y = np.intersect1d(ua[ca == 1], ub[cb == 1], return_indices=True)
    d = pb[ib[cb == 1][y]] - pa[ia[ca == 1][x]]
    if len(d) == 0:
        return np.zeros(3)
    # (The place most of them agree on, to a centimetre, and not a mean between those and the traffic.)
    where = collections.Counter(map(tuple, np.round(d, 2).tolist())).most_common(1)[0][0]
    near = np.abs(d - where).max(1) < 0.03
    return d[near].mean(0)


def unmatched(a, b, moved, step):
    """Those of `a` that `b` does not have any more, and those of `b` that are new."""
    (pa, oa, _), (pb, ob, _) = a, b
    pa = pa + moved
    of_a, of_b = collections.defaultdict(list), collections.defaultdict(list)
    for n, o in enumerate(oa.tolist()): of_a[o].append(n)
    for n, o in enumerate(ob.tolist()): of_b[o].append(n)
    gone, new = [], []
    for o in of_a.keys() | of_b.keys():
        x, y = of_a.get(o, []), of_b.get(o, [])
        if not x or not y:
            gone += x; new += y
            continue
        d = np.linalg.norm(pa[x][:, None] - pb[y][None], axis=2)
        taken_a, taken_b = set(), set()
        # (Things at rest first; then the nearest pairs of those that move.)
        for limit in (SAME, max(SAME, FAST * step)):
            for k in np.argsort(d, axis=None):
                m, n = divmod(int(k), len(y))
                if d[m, n] > limit: break
                if m not in taken_a and n not in taken_b:
                    taken_a.add(m); taken_b.add(n)
        gone += [x[m] for m in range(len(x)) if m not in taken_a]
        new += [y[n] for n in range(len(y)) if n not in taken_b]
    return gone, new


def together(points: np.ndarray) -> list[list[int]]:
    left, out = set(range(len(points))), []
    while left:
        group, edge = [], [left.pop()]
        while edge:
            n = edge.pop(); group.append(n)
            near = [m for m in left if np.linalg.norm(points[m] - points[n]) < TOGETHER]
            left.difference_update(near); edge += near
        out.append(group)
    return out


def seen_at(p, view, size):
    pitch, heading, fov = (math.radians(v) for v in view)
    ahead = np.array([-math.sin(heading) * math.cos(pitch), math.cos(heading) * math.cos(pitch), math.sin(pitch)])
    right = np.array([math.cos(heading), math.sin(heading), 0.0])
    z = float(p @ ahead)
    if z < 0.3:
        return None
    k = size[1] / 2 / math.tan(fov / 2) / z
    x, y = size[0] / 2 + float(p @ right) * k, size[1] / 2 - float(p @ np.cross(right, ahead)) * k
    return (x, y) if -100 < x < size[0] + 100 and -100 < y < size[1] + 100 else None


def main() -> None:
    a = argparse.ArgumentParser()
    a.add_argument("rays", type=pathlib.Path); a.add_argument("--view"); a.add_argument("--near", type=float, default=60)
    a.add_argument("--list", default="1,4"); a.add_argument("--most", type=int, default=25); a.add_argument("--out", type=pathlib.Path)
    a.add_argument("--rate", type=float, default=60, help="frames a second the film was shown at")
    a = a.parse_args()
    view = tuple(map(float, a.view.split(","))) if a.view else None
    first, every = next(((int(n[0]), int(n[1])) for _, kind, n in films.lists(a.rays, True) if kind == 4), (None, 1))
    all_ = frames_of(a.rays)
    events = []
    for which in map(int, a.list.split(",")):
        frames = sorted(all_[which].items())
        if first is None: first = frames[0][0] + 2
        walked, home, last_seen, told = np.zeros(3), {}, {}, collections.Counter()
        before = parts(frames[0][1])
        for (fa, _), (fb, ib) in zip(frames, frames[1:]):
            now = parts(ib)
            moved = way(before, now)
            walked -= moved
            gone, new = unmatched(before, now, moved, (fb - fa) / a.rate)
            told["frames"] += 1; told["gone"] += len(gone); told["new"] += len(new)
            pg, pn = before[0][gone] + moved, now[0][new]
            kinds = np.zeros(len(new), bool)
            left = np.ones(len(gone), bool)
            if len(gone) and len(new):
                d = np.linalg.norm(pg[:, None] - pn[None], axis=2)
                kinds = d.min(0) < SWAP; left = d.min(1) >= SWAP
            for kind, points, own in (("changes", pn[kinds], now[1][new][kinds]), ("comes", pn[~kinds], now[1][new][~kinds]), ("goes", pg[left], before[1][gone][left])):
                close = np.linalg.norm(points, axis=1) < a.near if len(points) else np.zeros(0, bool)
                points, own = points[close], own[close]
                for group in together(points):
                    p = points[group]; nearest = p[np.linalg.norm(p, axis=1).argmin()]
                    again = [last_seen[k] for k in ((int(own[n]), *np.round((points[n] + walked) / 2).astype(int).tolist()) for n in group) if kind != "goes" and k in last_seen]
                    if kind == "goes":
                        for n in group: last_seen[(int(own[n]), *np.round((points[n] + walked) / 2).astype(int).tolist())] = fb
                    events.append((float(np.linalg.norm(nearest)), kind, which, (fb + 1 - first) // every, len(group), nearest, p.mean(0), int(own[group[0]]), fb - max(again) if again else 0))
            before = now
        print(f"list {which}: {len(frames)} lists, the camera went {np.linalg.norm(walked):.1f} m; {told['new']} parts came and {told['gone']} went in all")
    for kind in ("comes", "goes", "changes"):
        d = [e[0] for e in events if e[1] == kind]
        bins = [sum(lo <= x < lo + 10 for x in d) for lo in range(0, int(a.near), 10)]
        print(f"{kind:8} {len(d):5} times nearer than {a.near:.0f} m; for each 10 m: {bins}")
    back = [e for e in events if e[8]]
    print(f"{len(back)} came back to where they had gone from")
    picture = a.rays.with_suffix(".png")
    size = (Image.open(picture).width, 720) if picture.exists() else (1280, 720)
    events.sort(key=lambda e: e[0])
    shown = []
    for far, kind, which, frame, count, nearest, middle, own, gap in events:
        at = seen_at(middle, view, size) if view else None
        if view and at is None and len(shown) < a.most // 2 and far > 15: continue
        if any(s[1] == kind and s[3] == frame and np.linalg.norm(s[6] - middle) < 1 for s in shown): continue
        shown.append((far, kind, which, frame, count, nearest, middle, own, gap, at))
        if len(shown) >= a.most: break
    for n, (far, kind, which, frame, count, nearest, middle, own, gap, at) in enumerate(shown, 1):
        place = f" at {at[0]:.0f},{at[1]:.0f}" if at else (" out of view" if view else "")
        print(f"{n:3}. frame {frame:4} {kind:8} {far:5.1f} m, {count:3} parts, list {which}, {np.round(middle, 1).tolist()}{place}, {own:#x}" + (f", was gone for {gap} frames" if gap else ""))
    if a.out and view and picture.exists():
        a.out.mkdir(parents=True, exist_ok=True)
        rows = Image.open(picture).height
        count = max(1, rows // size[1])
        pictures = films.film(picture, count)
        for n, e in enumerate(shown, 1):
            if e[9] is None or not 1 <= e[3] < count - 1: continue
            x, y = (int(np.clip(v, 160, s - 160)) for v, s in zip(e[9], (pictures.shape[2], pictures.shape[1])))
            strip = Image.new("RGB", (4 * 324, 320))
            for k, f in enumerate(range(e[3] - 2, e[3] + 2)):
                cut = Image.fromarray(pictures[max(f, 0), y - 160:y + 160, x - 160:x + 160])
                if k in (0, 3): ImageDraw.Draw(cut).ellipse((e[9][0] - x + 152, e[9][1] - y + 152, e[9][0] - x + 168, e[9][1] - y + 168), outline=(255, 0, 0))
                strip.paste(cut, (324 * k, 0))
            strip.save(a.out / f"{a.rays.stem}-{n:02}-{e[1]}.jpg", quality=88)


if __name__ == "__main__":
    main()
