"""What flashes in a film of a test scene (`film NAME FRAMES`, crates/hustler-pc/src/render/pictures.rs).

  python films.py NAME.png FRAMES [--out FOLDER] [--worst 12] [--frames 10,11,12] [--crop X,Y,W,H]

The picture is cut into blocks of 8 x 8 of its texels. A block flashes where its brightness leaves what it is most of the time and comes back: said are the
worst, with their place in the window's pixels and their brightness in every frame. --out gets NAME-flash.png, the picture with those marked, and the frames
that are asked for, cropped and twice as large. NAME.rays beside it has the instances that rays could hit: those that are not there in every frame are said too.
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


def lists(path: pathlib.Path):
    data, at = path.read_bytes(), 0
    while at + 24 <= len(data):
        frame, to, size = struct.unpack_from("<QQQ", data, at)
        yield frame, to, np.frombuffer(data, np.uint32, size // 4, at + 24).reshape(-1, 16)
        at += 24 + size


def rays(path: pathlib.Path) -> None:
    """An instance is its structure and its place to half a metre. (What moves changes its place, and is not counted.)"""
    kinds: dict[int, list] = collections.defaultdict(list)
    seen = collections.defaultdict(int)
    for frame, to, instances in lists(path):
        # (The engine builds the same lists in the same order in each frame.)
        kinds[seen[frame]].append((frame, instances)); seen[frame] += 1
    for kind, all_ in sorted(kinds.items()):
        counts = [len(i) for _, i in all_]
        there = []
        for _, i in all_:
            place = np.round(i[:, [3, 7, 11]].copy().view(np.float32) * 2).astype(np.int64)
            there.append({(int(a[14]) | int(a[15]) << 32, *p, int(a[12]) >> 24) for a, p in zip(i, place.tolist())})
        often = collections.Counter(x for t in there for x in t)
        gaps = []
        for x, n in often.items():
            line = [x in t for t in there]
            changes = sum(a != b for a, b in zip(line, line[1:]))
            if changes >= 2:
                gaps.append((changes, n, x))
        print(f"list {kind}: {len(all_)} frames, {min(counts)} to {max(counts)} instances; {len(gaps)} come and go more than once")
        for changes, n, (address, x, y, z, mask) in sorted(gaps, reverse=True)[:12]:
            print(f"   {address:#x} at {x / 2:.1f} {y / 2:.1f} {z / 2:.1f} mask {mask:#x}: there in {n} of {len(all_)}, {changes} changes")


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


if __name__ == "__main__":
    main()
