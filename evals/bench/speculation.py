"""Offline ABBA comparison. Synthetic by default or pass a local verified index."""
import argparse
import json
import random
import time
from pathlib import Path
from unittest.mock import patch

import bench


class TimedGemma(bench.Gemma):
    def call(self, path, data, timeout=90):
        status, value = super().call(path, data, timeout)
        if data is not None:
            self.timings = {k: v for k, v in value.get("timings", {}).items()
                            if type(v) in (int, float)}
        return status, value


def load_clips(folder):
    if folder is None:
        rows, names = bench.corpus()
        return [(key, ref, wav) for key, _, ref, wav, _ in rows if ref], names
    bank = json.loads((folder / "reference-v1/index.json").read_text("utf8"))["prompts"]
    clips = []
    root = (folder / "recordings").resolve(strict=True)
    for r in bank:
        if not r.get("wav"):
            continue
        path = (root / r["wav"]).resolve(strict=True)
        if path.parent != root or path.suffix.lower() != ".wav":
            raise ValueError("Unexpected WAV path")
        wav = path.read_bytes()
        if bench.sha(wav) != r["sha256"] or bench.as_wav(wav[44:]) != wav:
            raise ValueError("Changed clip or noncanonical PCM")
        clips.append((r["id"], r["expected"], wav))
    if not clips or len(set(x[0] for x in clips)) != len(clips):
        raise ValueError("Missing clips or duplicate IDs")
    return clips, {n for r in bank for n in r.get("names", [])}


def run(args):
    clips, names = load_clips(args.trial)
    random.Random(7321).shuffle(clips)
    dest = bench.ROOT / ".local" / "speculation" / time.strftime("%Y%m%d-%H%M%S")
    dest.mkdir(parents=True)
    print(dest, flush=True)
    original = bench.launch
    baseline = {}
    for i, kind in enumerate(("none", "ngram-simple", "ngram-simple", "none")):
        flags = ["--perf", "--spec-type", kind]
        if kind != "none":
            flags += ["--spec-ngram-simple-size-n", "3", "--spec-ngram-simple-size-m", "4"]

        def launch(cmd, *a, **kw):
            return original(cmd + flags, *a, **kw)

        with bench.ExitStack() as stack:
            # Keep the original runner and its historical digest unchanged.
            with patch.object(bench, "launch", launch):
                engine = TimedGemma(args, stack, True)
            engine.infer(wav=clips[-1][2])
            records = []
            for key, ref, wav in clips:
                cpu = bench.process_stats(engine.p)[0]
                start = bench.CLOCK()
                result = engine.infer(wav=wav)
                ms = 1000 * (bench.CLOCK() - start)
                row = bench.grade(ref, result, names)
                baseline.setdefault(key, result)
                row.update(cpu_ms=bench.process_stats(engine.p)[0]-cpu,
                           ms=ms, clip=bench.sha(wav), changed=result != baseline[key],
                           duration_ms=(len(wav)-44)/32, timings=engine.timings)
                records.append(row)
            stats = bench.summarize(records)
            print(kind, stats["errors"], round(stats["median"]), round(stats["p95"]),
                  sum(x["changed"] for x in records), flush=True)
            (dest / f"{i}.json").write_text(json.dumps(dict(
                flags=flags, summary=stats, records=records), indent=2), encoding="utf8")
        time.sleep(3)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--trial", type=Path)
    parser.add_argument("--kit", type=Path, default=bench.ROOT / ".local/bench-kit")
    parser.add_argument("--layers", type=int, default=99)
    run(parser.parse_args())
