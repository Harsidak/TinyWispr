"""Seal and verify a local split manifest. No network or audio export."""
import argparse
import hashlib
import json
import re
import unicodedata
import wave
from pathlib import Path

SPLITS = {"development", "validation", "confirmation"}
KEYS = ("id", "split", "speaker", "device", "family", "prompt", "wav", "source", "license", "consent")


def normalize(value):
    return " ".join(re.findall(r"[^\W_]+", unicodedata.normalize("NFKC", value).casefold()))


def fingerprint(root, filename):
    path = (root / filename).resolve(strict=True)
    if not path.is_relative_to(root) or Path(filename).is_absolute():
        raise ValueError("Audio outside manifest directory")
    with wave.open(str(path), "rb") as wav:
        if (wav.getnchannels(), wav.getsampwidth(), wav.getframerate()) != (1, 2, 16000):
            raise ValueError("Expected 16 kHz mono PCM16")
        size = wav.getnframes()
        if not 0 < size <= 16000 * 120:
            raise ValueError("Invalid clip duration")
        data = wav.readframes(size)
        if len(data) != size * 2:
            raise ValueError("Truncated audio")
    return hashlib.sha256(data).hexdigest()


def inspect(manifest):
    root = manifest.resolve().parent
    raw = manifest.read_bytes()
    rows = json.loads(raw.decode("utf-8-sig"))
    if not isinstance(rows, list):
        raise ValueError("Expected an array")
    counts = dict.fromkeys(sorted(SPLITS), 0)
    ownership = {}
    ids, ids_audio, digests = set(), set(), []
    for n, row in enumerate(rows, 1):
        if not isinstance(row, dict) or set(row) != set(KEYS):
            raise ValueError(f"Row {n}: unexpected or missing fields")
        for key in KEYS:
            if not isinstance(row[key], str) or not row[key].strip():
                raise ValueError(f"Row {n}: invalid {key}")
        split = row["split"]
        if split not in SPLITS or row["consent"] not in ("licensed-public", "local-evaluation"):
            raise ValueError(f"Row {n}: invalid split or consent scope")
        uid = row["id"].strip().casefold()
        if uid in ids:
            raise ValueError(f"Row {n}: duplicate ID")
        ids.add(uid)
        for field in ("speaker", "device", "family", "prompt"):
            value = normalize(row[field])
            if not value or (field != "prompt" and value in ("unknown", "none", "na", "n a")):
                raise ValueError(f"Row {n}: missing {field}")
            if ownership.setdefault((field, value), split) != split:
                raise ValueError(f"Row {n}: {field} crosses splits")
        digest = fingerprint(root, row["wav"])
        if digest in ids_audio:
            raise ValueError(f"Row {n}: duplicate audio")
        ids_audio.add(digest)
        digests.append(digest)
        counts[split] += 1
    if not all(counts.values()):
        raise ValueError("All three splits must contain recordings")
    return {"version": 1, "counts": counts, "manifest_sha256": hashlib.sha256(raw).hexdigest(),
            "pcm_sha256": digests}


def run(action, manifest, seal):
    snapshot = inspect(manifest)
    if action == "seal":
        with seal.open("x", encoding="utf8") as f:
            json.dump(snapshot, f, indent=2)
    elif snapshot != json.loads(seal.read_text(encoding="utf8")):
        raise ValueError("Manifest or recordings differ from the seal")
    return snapshot["counts"]


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("seal", "verify"))
    parser.add_argument("manifest", type=Path)
    parser.add_argument("seal", type=Path)
    args = parser.parse_args()
    print(run(args.action, args.manifest, args.seal))
