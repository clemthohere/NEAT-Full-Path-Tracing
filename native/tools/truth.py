"""How far pictures of a test scene are from the reference of the path traced light (`set path_reference on`, docs/scenes/paths-truth.txt).

NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.

  python truth.py REFERENCE.png PICTURE.png [PICTURE.png ...] [--out FOLDER] [--worst 8] [--tile 32] [--crop X,Y,W,H] [--even]
  python truth.py --folder FOLDER        every NAME-truth.png there against NAME.png, NAME-was.png and so on

For each picture a line, in linear light (the pictures' sRGB undone):
  red green blue  how much light there is for that of the reference, all in all: 1.00 as much
  off             the mean over tiles in stops (factors of two), with its sign: below 0 too dark
  stray           the same without the sign: what is too dark here and too bright there does not make up for itself
  noise           how far single pixels are from their reference beside what their tile is, for its light
  tiles           how many of the tiles are off by more than a quarter of a stop
Then its worst tiles, with their place in the window's pixels. PICTURE-from-truth.png has where: blue is darker than the reference, orange brighter, the full colour
one stop and more, grey as it should be; the worst tiles are framed.
Left out is what either picture has as white (nobody knows how much more it is) or next to black. A window's picture has the title's tone curve in it, which
is not undone: where it is bright, what is off by a stop looks like less. --even takes one factor for all of the picture out first, for pictures of another
exposure. Plants, hair, glass and the haze are not what the reference is for (docs/PC_RENDER.md): --crop leaves them out.
"""
import argparse, pathlib, sys
import numpy as np
from PIL import Image, ImageDraw

GREY = np.array([0.2126, 0.7152, 0.0722], np.float32)
WHITE, BLACK = 250, 0.0015  # from this byte on it may be cut off; linear light below which the bytes have hardly any steps
TILE_LEAST = 0.25           # of a tile so much has to be known
QUARTER = 0.25
PAINTED = "-from-truth"      # what is painted here is called so (scenes have a NAME-off.png of their own: NAME without path tracing)
DARKER, BRIGHTER, SAME = np.array([33, 102, 214], np.float32), np.array([230, 97, 1], np.float32), np.array([128, 128, 128], np.float32)


def picture(path: pathlib.Path, crop: tuple[int, int, int, int] | None) -> tuple[np.ndarray, np.ndarray]:
    """Its linear light, and where that is known."""
    with Image.open(path) as image:
        rgb = np.asarray(image.convert("RGB").crop((crop[0], crop[1], crop[0] + crop[2], crop[1] + crop[3])) if crop else image.convert("RGB"))
    x = np.arange(256, dtype=np.float32) / 255
    linear = np.where(x > 0.04045, ((x + 0.055) / 1.055) ** 2.4, x / 12.92).astype(np.float32)
    return linear[rgb], (rgb < WHITE).all(2)


def tiles(values: np.ndarray, known: np.ndarray, side: int) -> tuple[np.ndarray, np.ndarray]:
    """The mean of what is known in each tile, and how much of it that is. (Those at the right and lower edge are smaller.)"""
    down, right = np.arange(0, values.shape[0], side), np.arange(0, values.shape[1], side)
    add = lambda v: np.add.reduceat(np.add.reduceat(v.astype(np.float64), down, 0), right, 1)
    weight = add(known)
    total = add(np.where(known[..., None], values, 0) if values.ndim == 3 else np.where(known, values, 0))
    share = weight / add(np.ones_like(known))
    return total / np.maximum(weight if values.ndim == 2 else weight[..., None], 1), share


def smooth(v: np.ndarray, r: int) -> np.ndarray:
    """The mean of the (2 r + 1)^2 pixels around each."""
    for axis in (0, 1):
        pad = [(0, 0)] * v.ndim
        pad[axis] = (r + 1, r)
        sums = np.cumsum(np.pad(v, pad, mode="edge").astype(np.float64), axis)
        n = v.shape[axis]
        v = (np.take(sums, np.arange(n) + 2 * r + 1, axis) - np.take(sums, np.arange(n), axis)) / (2 * r + 1)
    return v


def stops(of: np.ndarray, reference: np.ndarray) -> np.ndarray:
    return np.log2((of + BLACK) / (reference + BLACK))


def compare(name: str, other: np.ndarray, other_known: np.ndarray, truth: np.ndarray, truth_known: np.ndarray, side: int, worst: int, even: bool):
    known = other_known & truth_known & ((truth @ GREY > BLACK) | (other @ GREY > BLACK))
    if not known.any():
        sys.exit(f"{name}: nothing of it can be compared")
    if even:
        factor = float((truth[known] @ GREY).sum() / (other[known] @ GREY).sum())
        other = other * factor
        name += f" x{factor:.2f}"
    ratio = other[known].sum(0, np.float64) / np.maximum(truth[known].sum(0, np.float64), 1e-9)
    grey, grey_truth = other @ GREY, truth @ GREY
    (mean, share), (mean_truth, _) = tiles(grey, known, side), tiles(grey_truth, known, side)
    counts = share >= TILE_LEAST
    off = np.where(counts, stops(mean, mean_truth), 0)
    # (Each pixel for its tile: what the tile as a whole is off by is no noise.)
    big = lambda t: np.repeat(np.repeat(t, side, 0), side, 1)[: grey.shape[0], : grey.shape[1]]
    left = (grey - grey_truth - big(mean - mean_truth))[known] / (big(mean_truth)[known] + BLACK)
    n = max(int(counts.sum()), 1)
    row = (name, *ratio, off.sum() / n, abs(off).sum() / n, float(np.sqrt(np.mean(left**2))), float((abs(off) > QUARTER).sum()) / n)
    order = np.argsort(-abs(off), axis=None)[:worst]
    places = [(int(i) % off.shape[1], int(i) // off.shape[1]) for i in order if off.flat[i] != 0]
    told = [(x * side, y * side, off[y, x], mean[y, x], mean_truth[y, x]) for x, y in places]
    seen = smooth(known.astype(np.float32), 2)
    at = stops(smooth(np.where(known, grey, 0), 2) / np.maximum(seen, 1e-3), smooth(np.where(known, grey_truth, 0), 2) / np.maximum(seen, 1e-3))
    return row, told, np.where(seen > 0.2, at, 0)


def paint(off: np.ndarray, truth: np.ndarray, places: list, side: int, origin: tuple[int, int]) -> Image.Image:
    much = np.clip(abs(off), 0, 1)[..., None]
    colour = SAME * (1 - much) + np.where(off[..., None] < 0, DARKER, BRIGHTER) * much
    # (The picture shows through faintly, to know what is where.)
    dim = 0.55 + 0.45 * np.clip(truth @ GREY, 0, 1)[..., None] ** (1 / 2.2)
    image = Image.fromarray(np.clip(colour * dim, 0, 255).astype(np.uint8))
    draw = ImageDraw.Draw(image)
    for i, (x, y, *_) in enumerate(places, 1):
        x, y = x - origin[0], y - origin[1]
        draw.rectangle((x, y, x + side - 1, y + side - 1), outline=(255, 255, 255))
        draw.text((x + 3, y + 2), str(i), fill=(255, 255, 255))
    return image


def pairs(folder: pathlib.Path) -> list[tuple[pathlib.Path, list[pathlib.Path]]]:
    """Each reference with the pictures of its place: those whose name goes on behind that of another place are that one's."""
    names = sorted((p.stem[: -len("-truth")] for p in folder.glob("*-truth.png")), key=len, reverse=True)
    found: dict[str, list[pathlib.Path]] = {name: [] for name in names}
    for path in sorted(folder.glob("*.png")):
        place = next((n for n in names if path.stem == n or path.stem.startswith(n + "-")), None)
        if place is not None and path.stem != place + "-truth" and not path.stem.endswith(PAINTED):
            found[place].append(path)
    return [(folder / f"{name}-truth.png", found[name]) for name in sorted(names)]


def main() -> None:
    ask = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ask.add_argument("pictures", nargs="*", type=pathlib.Path)
    ask.add_argument("--folder", type=pathlib.Path)
    ask.add_argument("--out", type=pathlib.Path)
    ask.add_argument("--worst", type=int, default=8)
    ask.add_argument("--tile", type=int, default=32)
    ask.add_argument("--crop", type=lambda s: tuple(int(v) for v in s.split(",")))
    ask.add_argument("--even", action="store_true")
    given = ask.parse_args()
    if given.crop and len(given.crop) != 4 or given.tile < 1:
        ask.error("--crop is X,Y,W,H, and a tile has a side")
    if bool(given.folder) == bool(given.pictures) or len(given.pictures) == 1:
        ask.error("either --folder, or a reference and the pictures to compare with it")
    todo = pairs(given.folder) if given.folder else [(given.pictures[0], given.pictures[1:])]
    if not any(others for _, others in todo):
        ask.error("there is no NAME-truth.png with a NAME.png beside it")
    if given.out:
        given.out.mkdir(parents=True, exist_ok=True)
    print(f"{'':32}  red  green  blue    off  stray  noise  tiles")
    for reference, others in todo:
        truth, truth_known = picture(reference, given.crop)
        for path in others:
            other, known = picture(path, given.crop)
            if other.shape != truth.shape:
                print(f"{path.name} is {other.shape[1]}x{other.shape[0]}, {reference.name} {truth.shape[1]}x{truth.shape[0]}: left out")
                continue
            row, worst, off = compare(path.stem, other, known, truth, truth_known, given.tile, given.worst, given.even)
            name, r, g, b, mean, stray, noise, many = row
            print(f"{name:32} {r:5.2f} {g:5.2f} {b:5.2f}  {mean:+5.2f}  {stray:5.2f}  {noise:5.2f}  {many:4.0%}")
            origin = given.crop[:2] if given.crop else (0, 0)
            worst = [(x + origin[0], y + origin[1], *rest) for x, y, *rest in worst]
            for i, (x, y, by, had, should) in enumerate(worst, 1):
                print(f"    {i:2} at {x:4},{y:4}: {by:+5.2f} stops, {had:.4f} for {should:.4f}")
            paint(off, truth, worst, given.tile, origin).save((given.out or path.parent) / f"{path.stem}{PAINTED}.png")


if __name__ == "__main__":
    main()
