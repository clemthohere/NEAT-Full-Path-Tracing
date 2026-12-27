"""What flashes in a film of a test scene (`film NAME FRAMES`, crates/hustler-pc/src/render/pictures.rs).

  python films.py NAME.png FRAMES [--out FOLDER] [--worst 12] [--frames 10,11,12] [--crop X,Y,W,H]

The picture is cut into blocks of 8 x 8 of its texels. A block flashes where its brightness leaves what it is most of the time and comes back: said are the
worst, with their place in the window's pixels and their brightness in every frame. --out gets NAME-flash.png, the picture with those marked, and the frames
that are asked for, cropped and twice as large. NAME.rays beside it has the instances that rays could hit: where one goes and comes back is said too.
"""
import argparse, collections, pathlib, struct
import numpy as np
from PIL import Image

Image.MAX_IMAGE_PIXELS = None
BLOCK = 8


def film(path: pathlib.Path, frames: int) -> np.ndarray:
    rows = np.asarray(Image.open(path).convert("RGB"))
    return rows.reshape(rows.shape[0] // frames, frames, rows.shape[1], 3).transpose(1, 0, 2, 3)


def blocks(pictures: np.ndarray) -> np.ndarray:
    t, h, w, _ = pictures.shape
    h, w = h // BLOCK * BLOCK, w // BLOCK * BLOCK
    out = np.empty((t, h // BLOCK, w // BLOCK), np.float32)
    for i in range(t):
        grey = pictures[i, :h, :w] @ np.array([0.2126, 0.7152, 0.0722], np.float32)
        out[i] = grey.reshape(h // BLOCK, BLOCK, w // BLOCK, BLOCK).mean((1, 3))
    return out


def flashes(light: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    """For each block the sum of the smaller of the two steps around each frame (what goes and comes back), and the largest one."""
    before, after = light[1:-1] - light[:-2], light[1:-1] - light[2:]
    back = np.where(before * after > 0, np.minimum(abs(before), abs(after)), 0)
    return back.sum(0), back.max(0)


def lists(path: pathlib.Path, notes: bool = False):
    data, at = path.read_bytes(), 0
    while at + 24 <= len(data):
        frame, to, size = struct.unpack_from("<QQQ", data, at)
        # (An address this low is a note's kind: `Note` of pictures.rs.)
        if (to < 16) == notes:
            yield frame, to, np.frombuffer(data, np.uint64, 8, at + 24) if notes else np.frombuffer(data, np.uint32, size // 4, at + 24).reshape(-1, 16)
        at += 24 + size


def told(path: pathlib.Path) -> None:
    """The notes between the lists: where the materials' records were for the lists of instances and for the sun's rays, and which leaves had others."""
    all_ = [(frame, kind, note.tolist()) for frame, kind, note in lists(path, True)]
    if not all_:
        return
    # (Its first frame, counted as the lists are: they were recorded while the one before was shown. Older films do not say it.)
    first = next((n[0] - 1 for _, kind, n in all_ if kind == 4), all_[0][0] + 1)
    at = {n[0]: frame - first for frame, kind, n in all_ if kind == 1}
    late = [frame - first for frame, kind, n in all_ if kind == 1 and n[1] != n[3]]
    print(f"records of the materials: {len(at)} frames, in {len(set(late))} the last view was of others when the lists were recorded" + (f": {sorted(set(late))[:20]}" if late else ""))
    rows, slots, wrong = {n[0]: n[3] for _, kind, n in all_ if kind == 1}, collections.defaultdict(set), set()
    for frame, kind, n in all_:
        if kind == 3:
            slots[n[2]].add(n[1])
            if rows.get(n[0], n[1]) != n[1]:
                wrong.add(frame - first)
    print(f"the sun's rays look in {', '.join(f'slot {s} ({len(a)} addresses)' for s, a in slots.items()) or 'nothing'}; elsewhere than the lists were made of: {sorted(wrong)[:20]}")
    others = collections.defaultdict(list)
    for _, kind, n in all_:
        if kind == 2:
            others[at.get(n[3], -1)].append(n)
    print(f"moving leaves with other records than their micromaps' in {len(others)} frames" + "".join(f"; {f}: {len(v)}" for f, v in sorted(others.items())[:20]))


def rays(path: pathlib.Path) -> None:
    """What is in one frame's list and not in the next one's: said by the structure, or by a place that another structure has not taken over (within 0.5)."""
    kinds: dict[int, list] = collections.defaultdict(list)
    seen = collections.defaultdict(int)
    for frame, to, instances in lists(path):
        # (The engine builds the same lists in the same order in each frame.)
        kinds[seen[frame]].append((frame, instances)); seen[frame] += 1
    for kind, all_ in sorted(kinds.items()):
        counts = [len(i) for _, i in all_]
        frames = []
        for _, i in all_:
            at = i[:, [3, 7, 11]].copy().view(np.float32)
            own = i[:, 14].astype(np.uint64) | i[:, 15].astype(np.uint64) << np.uint64(32)
            of = collections.defaultdict(list)
            for n, address in enumerate(own.tolist()):
                of[address].append(n)
            frames.append((at, i[:, 12] >> 24, of))
        came = collections.defaultdict(list)
        for f, ((a, am, ao), (b, bm, bo)) in enumerate(zip(frames, frames[1:])):
            gone, new = [], []
            for address in ao.keys() | bo.keys():
                one, two = ao.get(address, []), bo.get(address, [])
                if len(one) != len(two):
                    # (Those of the longer list that have no partner in the shorter one, the nearest first.)
                    short, long, x, y = (one, two, a, b) if len(one) < len(two) else (two, one, b, a)
                    far = [min((abs(y[n] - x[m]).max() for m in short), default=np.inf) for n in long]
                    extra = [long[n] for n in np.argsort(far)[::-1][:len(long) - len(short)]]
                    (new if short is one else gone).extend((n, address) for n in extra)
            for n, address in gone:
                near = next((k for k, (m, _) in enumerate(new) if m is not None and abs(b[m] - a[n]).max() < 0.5 and bm[m] == am[n]), None)
                if near is None:
                    came[(*np.round(a[n]).astype(int).tolist(), int(am[n]))].append((f + 1, "gone", address))
                else:
                    new[near] = (None, 0)
            for m, address in new:
                if m is not None:
                    came[(*np.round(b[m]).astype(int).tolist(), int(bm[m]))].append((f + 1, "there", address))
        back = {k: v for k, v in came.items() if len({w for _, w, _ in v}) > 1}
        if came:
            print(f"list {kind}: {len(all_)} frames, {min(counts)} to {max(counts)} instances; at {len(came)} places one comes or goes, at {len(back)} both")
        for (x, y, z, mask), v in sorted(back.items(), key=lambda kv: -len(kv[1]))[:12]:
            print(f"   at {x} {y} {z} mask {mask:#x}: {len(v)} changes: " + ", ".join(f"{f} {w} {a:#x}" for f, w, a in v[:6]))


def main() -> None:
    a = argparse.ArgumentParser()
    a.add_argument("film", type=pathlib.Path); a.add_argument("count", type=int)
    a.add_argument("--out", type=pathlib.Path); a.add_argument("--worst", type=int, default=12)
    a.add_argument("--frames", default=""); a.add_argument("--crop", default="")
    a = a.parse_args()
    pictures = film(a.film, a.count)
    light = blocks(pictures)
    total, most = flashes(light)
    print(f"{a.film.stem}: {a.count} frames of {pictures.shape[2]}x{pictures.shape[1]}; blocks that go and come back by over 8 of 255: {(most > 8).sum()}, over 20: {(most > 20).sum()}, of {most.size}")
    left = total.copy()
    marked = Image.fromarray(np.median(pictures[::max(1, a.count // 15)], 0).astype(np.uint8)) if a.out else None
    for n in range(a.worst):
        y, x = np.unravel_index(left.argmax(), left.shape)
        print(f"{n + 1:2}. at {2 * BLOCK * x + BLOCK},{2 * BLOCK * y + BLOCK}: sum {total[y, x]:.0f}, most {most[y, x]:.0f}: " + " ".join(f"{v:.0f}" for v in light[:, y, x]))
        left[max(0, y - 3):y + 4, max(0, x - 3):x + 4] = 0
    if a.out:
        a.out.mkdir(parents=True, exist_ok=True)
        heat = np.asarray(Image.fromarray(np.clip(most * 6, 0, 255).astype(np.uint8)).resize(marked.size, Image.NEAREST), np.float32)[..., None]
        base = np.asarray(marked, np.float32) * 0.6
        Image.fromarray(np.clip(base + heat * np.array([1.0, 0.0, 0.3]), 0, 255).astype(np.uint8)).save(a.out / f"{a.film.stem}-flash.png")
        x, y, w, h = map(int, a.crop.split(",")) if a.crop else (0, 0, 2 * pictures.shape[2], 2 * pictures.shape[1])
        for f in filter(None, a.frames.split(",")):
            cut = pictures[int(f), y // 2:(y + h) // 2, x // 2:(x + w) // 2]
            Image.fromarray(cut).resize((2 * cut.shape[1], 2 * cut.shape[0]), Image.LANCZOS).save(a.out / f"{a.film.stem}-{int(f):03}.png")
    beside = a.film.with_suffix(".rays")
    if beside.exists():
        rays(beside)
        told(beside)


if __name__ == "__main__":
    main()
