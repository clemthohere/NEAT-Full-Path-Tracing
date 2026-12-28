"""What some starts of the title lack, from the "things:" lines of their logs (LARP_SCENE_THINGS, crates/hustler-pc/src/scene/things.rs).

  python things.py LOG [LOG ...] [--model 0123456789abcdef] [--bytes]

For each log: how many things each shot of the scene had, those that one shot of a place lacks and another one of it has, what is known of these (when they
came, relative to the scene's last `go`), the title's room there, since when it knew the models of LARP_SCENE_THINGS_MODEL and had their files, and which of its stores ran full before the first shot. With several logs also what the
first shots of some have and those of others do not, and the stores that were fullest in those that lack something. --model says all lines about one model;
--bytes also where the bytes of the same thing differ between the logs' first shots, for one that is there and yet not shown.
"""
import argparse, collections, pathlib, re

FRAME = re.compile(r"title frame (\d+)\s*$")
THING = re.compile(r"things: (comes|goes|is far|there): ([0-9a-f]{16}) at (-?[\d.]+) (-?[\d.]+) (-?[\d.]+)")
MADE = re.compile(r"made in (\d+)")
SHOT = re.compile(r"things: shot ([^,]+), within")
STORE = re.compile(r"things: store: (title\+0x[0-9a-f]+) has (\d+) of (\d+), (\d+) at most, of (0x[0-9a-f]+) bytes")
FULL = re.compile(r"things: the store (title\+0x[0-9a-f]+) is full: (\d+)")
MODEL = re.compile(r"things: model ([0-9a-f]{16}): (.+?)(?:, [0-9a-f]{64,})?, title frame")
GO = re.compile(r"scene: go [^:]+: teleport started")
RAW = re.compile(r", ([0-9a-f]{64,}), title frame")


class Log:
    def __init__(self, path: pathlib.Path):
        self.name = path.stem
        self.shots: dict[str, dict] = {}
        self.events: list[tuple[int, str, str, tuple]] = []
        self.full, self.rooms, self.stores, self.gos, self.models = [], [], {}, [], []
        shot, last = None, 0
        for line in path.read_text("utf-8", "replace").splitlines():
            frame = FRAME.search(line)
            frame = int(frame[1]) if frame else 0
            last = frame or last
            if m := THING.search(line):
                # (To a decimetre: a thing that lies there may have been nudged.)
                thing = (m[2], tuple(round(float(v), 1) for v in m.groups()[2:5]))
                if m[1] == "there":
                    raw, made = RAW.search(line), MADE.search(line)
                    self.shots[shot][thing] = (int(made[1]) if made else 0, bytes.fromhex(raw[1]) if raw else b"", line)
                else:
                    self.events.append((frame, m[1], *thing))
            elif m := SHOT.search(line):
                shot = m[1]
                self.shots[shot] = {}
            elif m := STORE.search(line):
                # (As they were at the first shot.)
                self.stores.setdefault(m[1], (int(m[4]), int(m[3]), m[5]))
            elif m := FULL.search(line):
                self.full.append((frame, m[1], int(m[2]), not self.shots))
            elif m := MODEL.search(line):
                # (With each shot it is told again, changed or not.)
                if "asked" in m[2] or m[2] != next((what for _, model, what in reversed(self.models) if model == m[1] and "asked" not in what), None):
                    self.models.append((frame, m[1], m[2]))
            elif "things: room " in line or "things: interior " in line or "things: models set aside" in line or "things: aside: " in line or "things: requests: " in line:
                self.rooms.append((frame, line.split("things: ", 1)[1].rsplit(", title frame", 1)[0]))
            elif "the engine: the model " in line:
                # (From LARP_MODEL_WAITS, which names no frame.)
                self.rooms.append((last, line.split("the engine: ", 1)[1].rstrip()))
            elif GO.search(line) and frame:
                self.gos.append(frame)
        self.first = next(iter(self.shots), None)

    def since(self, frame: int) -> str:
        """A frame, counted from the scene's last `go` before it."""
        go = max((g for g in self.gos if g <= frame), default=None)
        return f"frame {frame}" + (f" (go + {frame - go})" if go is not None else "")

    def count(self, shot: str) -> collections.Counter:
        return collections.Counter(model for model, _ in self.shots[shot])


def lacks(a: collections.Counter, b: collections.Counter) -> dict[str, int]:
    """The models of which `a` has fewer than `b`, and how many fewer."""
    return {model: n - a[model] for model, n in b.items() if n > a[model]}


def about(log: Log, model: str) -> list[str]:
    lines = [f"      {what} {log.since(frame)} at {place}" for frame, what, m, place in log.events if m == model]
    for shot, things in log.shots.items():
        lines += [f"      in {shot}: at {place}, made in {log.since(made)}" for (m, place), (made, *_) in things.items() if m == model]
    return lines or ["      nothing at all"]


def main():
    ask = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ask.add_argument("logs", nargs="+", type=pathlib.Path)
    ask.add_argument("--model")
    ask.add_argument("--bytes", action="store_true")
    ask = ask.parse_args()
    logs = [Log(path) for path in ask.logs]
    wanted = {ask.model.lower()} if ask.model else set()
    lacking = set()
    for log in logs:
        print(f"{log.name}: " + ", ".join(f"{shot} {len(things)} things" for shot, things in log.shots.items()))
        for shot in list(log.shots)[1:]:
            for a, b in ((log.first, shot), (shot, log.first)):
                for model, n in sorted(lacks(log.count(a), log.count(b)).items()):
                    print(f"  {a} lacks {n} of {model}, which {b} has {log.count(b)[model]} times")
                    if a == log.first:
                        lacking.add(log.name)
                        wanted.add(model)
        for frame, room in log.rooms:
            print(f"  {room}: {log.since(frame)}")
        for frame, model, what in log.models:
            print(f"  model {model} {what}: {log.since(frame)}")
        for frame, store, size, before in log.full:
            print(f"  {store} ran full at {size}: {log.since(frame)}{'' if before else ', behind the first shot'}")
    logs = [log for log in logs if log.first]
    if len(logs) > 1:
        firsts = {log.name: log.count(log.first) for log in logs}
        most = collections.Counter()
        for count in firsts.values():
            most |= count
        print("first shots, where they differ:")
        for model, n in sorted(most.items()):
            if any(count[model] != n for count in firsts.values()):
                print(f"  {model}: " + ", ".join(f"{name} {count[model]}" for name, count in firsts.items()))
                # (What walks or drives by comes and goes in all of them.)
                if any(count[model] == 0 for count in firsts.values()):
                    lacking |= {name for name, count in firsts.items() if count[model] == 0} if model in wanted else set()
        bad, good = [log for log in logs if log.name in lacking], [log for log in logs if log.name not in lacking]
        if bad and good:
            print(f"stores, share at most before the first shot: lacking something {[log.name for log in bad]}, the others {[log.name for log in good]}")
            for store in sorted({s for log in logs for s in log.stores}):
                share = lambda of: [round(log.stores[store][0] / log.stores[store][1], 2) for log in of if store in log.stores]
                a, b = share(bad), share(good)
                if a and b and (min(a) > max(b) + 0.02 or max(a) < min(b) - 0.02 or max(a + b) >= 0.95):
                    print(f"  {store} {logs[0].stores.get(store, ('', '', ''))[1:]}: {a} against {b}")
    for model in sorted(wanted):
        print(f"{model}:")
        for log in logs:
            print(f"   {log.name}")
            print("\n".join(about(log, model)))
    if ask.bytes and len(logs) > 1:
        print("bytes that differ at the first shot (thing, offset: each log's):")
        common = set.intersection(*(set(log.shots[log.first]) for log in logs))
        for thing in sorted(t for t in common if not ask.model or t[0] == ask.model.lower()):
            raws = [log.shots[log.first][thing][1] for log in logs]
            # (Eight at a time; what is an address differs in every start.)
            for at in range(0, min(map(len, raws)) - 7, 8):
                words = [int.from_bytes(raw[at:at + 8], "little") for raw in raws]
                if len(set(words)) > 1 and not all(0x10000 <= w < 1 << 47 for w in words):
                    print(f"  {thing[0]} {thing[1]} +{at + 0x28:#x}: " + " ".join(f"{w:016x}" for w in words))


if __name__ == "__main__":
    main()
