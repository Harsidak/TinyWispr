"""Generated PCM only. No user inputs required."""
import json
import tempfile
import unittest
import wave
from pathlib import Path

from evals.bench.splits import run


class Seals(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.manifest = self.root / "manifest.json"
        self.seal = self.root / "seal.json"
        self.rows = []
        for i, split in enumerate(("development", "validation", "confirmation")):
            row = dict(id=str(i), split=split, speaker=f"s{i}", device=f"d{i}", family=f"f{i}",
                       prompt=f"Read number {i}", source="generated", license="fixture",
                       consent="local-evaluation", wav=f"{i}.wav")
            self.rows.append(row)
            self.audio(i, i+1)

    def audio(self, i, sample):
        with wave.open(str(self.root / f"{i}.wav"), "wb") as w:
            w.setparams((1, 2, 16000, 0, "NONE", ""))
            w.writeframes(sample.to_bytes(2, "little") * 320)

    def check(self, action="seal"):
        self.manifest.write_text(json.dumps(self.rows), encoding="utf8")
        return run(action, self.manifest, self.seal)

    def test_roundtrip_and_no_overwrite(self):
        self.assertEqual(sum(self.check().values()), 3)
        self.assertEqual(self.check("verify")["confirmation"], 1)
        with self.assertRaises(FileExistsError):
            self.check()

    def test_cross_split_leaks(self):
        for k in ("speaker", "device", "family", "prompt", "id"):
            with self.subTest(k=k):
                old = self.rows[2][k]
                self.rows[2][k] = " " + self.rows[0][k].upper() + " "
                with self.assertRaisesRegex(ValueError, "crosses splits|duplicate ID"):
                    self.check()
                self.rows[2][k] = old
        self.rows[2]["prompt"] = "READ, number ０!"
        with self.assertRaisesRegex(ValueError, "prompt crosses"):
            self.check()

    def test_duplicate_clip_under_different_name(self):
        self.audio(1, 1)
        with self.assertRaisesRegex(ValueError, "duplicate audio"):
            self.check()

    def test_changed_pcm_or_metadata(self):
        self.check()
        self.audio(1, 55)
        with self.assertRaisesRegex(ValueError, "differ"):
            self.check("verify")
        self.audio(1, 2)
        self.rows[1]["source"] = "other"
        with self.assertRaisesRegex(ValueError, "differ"):
            self.check("verify")

    def test_incomplete_provenance(self):
        for k, bad in (("license", ""), ("source", " "), ("consent", "revoked"),
                       ("speaker", "unknown"), ("device", "N/A")):
            old = self.rows[0][k]
            self.rows[0][k] = bad
            with self.assertRaises(ValueError):
                self.check()
            self.rows[0][k] = old
        self.rows.pop()
        with self.assertRaisesRegex(ValueError, "three splits"):
            self.check()


if __name__ == "__main__":
    unittest.main()
