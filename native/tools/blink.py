# NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
# Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
"""What blinks in films whose camera stands still (`film NAME 60` in a scene). It only reads, and prints some 15 lines a film.

    python blink.py FOLDER [--names bed,bath]
    python blink.py FOLDER --names bed-still --at 1232,488,1280,560

"large" and "strong" are places that change for one to three pictures and come back, "step" is what changes from one picture to the next and stays: by more
than 8 of 255, in blocks of 8 x 8 pixels of the film, 14,400 in all. A palm's shadow that flashed was 96 blocks by 93; a steady room has up to 4 blocks. With
--at it tells how light one place of the film is in each picture, and how it looks before and behind its largest jump.
"""
import argparse
import pathlib

import numpy as np
from PIL import Image

import films

Image.MAX_IMAGE_PIXELS = None
WIDE, HIGH = 1280, 720


def clusters(mask):
    """The blocks that touch one another."""
    todo, out = set(zip(*(a.tolist() for a in np.nonzero(mask)))), []
    while todo:
        stack, got = [todo.pop()], []
        while stack:
            y, x = stack.pop()
            got.append((y, x))
            near = {(y + a, x + b) for a in (-1, 0, 1) for b in (-1, 0, 1)} & todo
            todo -= near
            stack.extend(near)
        out.append(got)
    return out


def place(blocks):
    y, x = np.array(blocks).T
    return "x %d-%d y %d-%d" % (x.min() * 8, x.max() * 8 + 8, y.min() * 8, y.max() * 8 + 8)


def blinks(g):
    """(blocks, by how much, first picture, for how many, where) of what changes and comes back, and all blocks that ever do."""
    seen, ever = [], set()
    for long in (1, 2, 3):
        before, behind = g[:-long - 1], g[long + 1:]
        between = np.stack([g[1 + i:len(g) - long + i] for i in range(long)]) - (before + behind) / 2
        by = np.where((between > 0).all(0) | (between < 0).all(0), np.abs(between).min(0) * np.sign(between[0]), 0)
        for sign in (1, -1):
            hit = (by * sign > 8) & (np.abs(before - behind) < 4)
            for t in np.nonzero(hit.any((1, 2)))[0]:
                for c in clusters(hit[t]):
                    ever.update(c)
                    y, x = np.array(c).T
                    seen.append((len(c), float(np.abs(by[t][y, x]).max()) * sign, int(t) + 1, long, place(c)))
    return seen, ever


def steps(g):
    """(blocks, picture, where) of the largest place that changes at once and stays."""
    out = []
    for t in range(3, len(g) - 3):
        before, behind = g[t - 3:t], g[t:t + 3]
        s = (np.abs(behind.mean(0) - before.mean(0)) > 8) & (np.ptp(before, axis=0) < 3) & (np.ptp(behind, axis=0) < 3)
        if s.any():
            c = max(clusters(s), key=len)
            out.append((len(c), t, place(c)))
    return out


def whole(name, film):
    g = np.stack([p.reshape(HIGH // 8, 8, WIDE // 8, 8).mean((1, 3)) for p in film])
    change = np.abs(np.diff(g, axis=0)).mean((1, 2))
    seen, ever = blinks(g)
    at = steps(g)
    print("%s: %d pictures, brightness %.1f, change from picture to picture mean %.2f most %.2f at %d; blinking blocks %d of %d, blinks %d; steps %d"
          % (name, len(g), g.mean(), change.mean(), change.max(), change.argmax() + 1, len(ever), g[0].size, len(seen), len(at)))
    for n, by, t, long, where in sorted(seen, key=lambda k: (-k[0], -abs(k[1])))[:6]:
        print("   large: %d blocks by %+.0f, picture %d for %d, %s" % (n, by, t, long, where))
    for n, by, t, long, where in sorted(seen, key=lambda k: -abs(k[1]))[:4]:
        print("   strong: %+.0f, %d blocks, picture %d for %d, %s" % (by, n, t, long, where))
    for n, t, where in sorted(at, reverse=True)[:4]:
        print("   step: %d blocks at picture %d, %s" % (n, t, where))


def one_place(name, film, box):
    x0, y0, x1, y1 = box
    g = np.stack([p[y0:y1, x0:x1] for p in film])
    light = g.mean((1, 2))
    k = int(np.abs(np.diff(light)).argmax()) + 1
    print(name, "each picture:", " ".join("%.1f" % v for v in light))
    h, w = (y1 - y0) // 4, (x1 - x0) // 4
    for t in (k - 1, k):
        print("   picture %d, in squares of 4:" % t)
        for row in g[t, :h * 4, :w * 4].reshape(h, 4, w, 4).mean((1, 3)):
            print("     " + " ".join("%3.0f" % v for v in row))


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("folder", type=pathlib.Path)
    p.add_argument("--names", default="", help="only films whose names begin so, with commas between")
    p.add_argument("--at", help="X0,Y0,X1,Y1 in the film's 1280 x 720")
    a = p.parse_args()
    for f in sorted(a.folder.glob("*.png")):
        with Image.open(f) as im:
            wide, high = im.size
        if not f.name.startswith(tuple(a.names.split(","))) or wide != WIDE or high % HIGH or high < 8 * HIGH:
            continue
        film = [np.asarray(q)[..., :3].astype(np.float32).mean(2) for q in films.film(f, high // HIGH)]
        if a.at:
            one_place(f.stem, film, [int(v) for v in a.at.split(",")])
        else:
            whole(f.stem, film)


if __name__ == "__main__":
    main()
