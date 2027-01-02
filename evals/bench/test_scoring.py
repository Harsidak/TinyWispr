"""Independent audit of the benchmark scorer (#19). Synthetic text only.

Run: python -m unittest evals/bench/test_scoring.py   (from the repo root)

The reference below shares no code with bench.py: it uses a full alignment
matrix with backtrace and a character scanner instead of a regex. Expected
values in FIXTURES were counted by hand.
"""
import math
import random
import statistics
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import bench as b  # noqa: E402


def ref_tokens(text):
    """Words are runs of letters/digits; a single '-' between two alphanumerics
    keeps a compound together. Underscores and other punctuation separate."""
    out, cur, i = [], '', 0
    while i < len(text):
        ch = text[i]
        if ch.isalnum():
            cur += ch
        elif (ch == '-' and cur and i + 1 < len(text) and text[i + 1].isalnum()):
            cur += ch
        else:
            if cur:
                out.append(cur)
            cur = ''
        i += 1
    if cur:
        out.append(cur)
    return out


def ref_align(a, h):
    """Return (substitutions, insertions, deletions) of a minimal alignment."""
    n, m = len(a), len(h)
    d = [[0] * (m + 1) for _ in range(n + 1)]
    for i in range(n + 1):
        d[i][0] = i
    for j in range(m + 1):
        d[0][j] = j
    for i in range(1, n + 1):
        for j in range(1, m + 1):
            cost = 0 if a[i - 1] == h[j - 1] else 1
            d[i][j] = min(d[i - 1][j - 1] + cost, d[i - 1][j] + 1, d[i][j - 1] + 1)
    s = ins = dele = 0
    i, j = n, m
    while i or j:
        if i and j and d[i][j] == d[i - 1][j - 1] + (0 if a[i - 1] == h[j - 1] else 1):
            s += a[i - 1] != h[j - 1]
            i, j = i - 1, j - 1
        elif i and d[i][j] == d[i - 1][j] + 1:
            dele += 1
            i -= 1
        else:
            ins += 1
            j -= 1
    return s, ins, dele


def ref_grade(ref, text, names):
    a, h = ref_tokens(ref), ref_tokens(text)
    s, i, d = ref_align([w.lower() for w in a], [w.lower() for w in h])
    want = {}
    for w in a:
        if w in names:
            want[w] = want.get(w, 0) + 1
    got = {}
    for w in h:
        if w in names:
            got[w] = got.get(w, 0) + 1
    missed = sum(max(c - got.get(w, 0), 0) for w, c in want.items())
    extra = sum(max(c - want.get(w, 0), 0) for w, c in got.items())
    return dict(words=len(a), errors=s + i + d, exact=ref == text,
                names=sum(want.values()), missed=missed, extra=extra, empty=not text)


# (reference, hypothesis, words, errors) counted by hand.
FIXTURES = [
    ('the cat sat', 'the cat sat', 3, 0),
    ('the cat sat', 'the sat', 3, 1),              # one deletion
    ('the cat', 'the big cat', 2, 1),              # one insertion
    ('a b c', 'a x c', 3, 1),                      # one substitution
    ('hello world', '', 2, 2),                     # empty prediction
    ('', 'hello', 0, 1),                           # empty reference
    ('', '', 0, 0),
    ('no no no', 'no no', 3, 1),                   # repeated word dropped
    ('no no', 'no no no no', 2, 2),
    ('Hello, world.', 'hello world', 2, 0),        # case and punctuation ignored
    ('well-known fact', 'well known fact', 2, 2),  # hyphen compound vs split
    ('well known fact', 'well-known fact', 3, 2),
    ('well-known fact', 'Well-Known fact', 2, 0),
    ("don't go", 'dont go', 3, 2),                 # policy: apostrophe splits (don,t)
    ("don't go", "don't go", 3, 0),
    ('snake_case word', 'snake case word', 3, 0),  # policy: underscore separates
    ('one two three four', 'four three two one', 4, 4),
    ('a b', 'b a', 2, 2),
    ('x y z', 'x', 3, 2),
    ('one\ttwo\nthree', 'one two three', 3, 0),
    ('caf\u00e9 time', 'cafe time', 2, 1),         # accents are not folded
    ('room 101', 'room one oh one', 2, 3),         # numerals are not normalized
]

NAMES = {'Aria', 'Bram'}


class Tokens(unittest.TestCase):
    def test_agree_on_fixture_text(self):
        for ref, hyp, _, _ in FIXTURES:
            for text in (ref, hyp):
                self.assertEqual(b.tokens(text), ref_tokens(text), text)

    def test_edge_tokens(self):
        for text, want in [('--a--b--', ['a', 'b']), ('a--b', ['a', 'b']),
                           ('a-b-c', ['a-b-c']), ('-', []), ('   ', []),
                           ('a - b', ['a', 'b']), ('3-4', ['3-4'])]:
            self.assertEqual(ref_tokens(text), want, text)
            self.assertEqual(b.tokens(text), want, text)


class CrossScorer(unittest.TestCase):
    """Pins the differences from evals/replay/score.rs (pinned there too)."""

    def test_double_hyphen_and_non_ascii_case(self):
        self.assertEqual(b.tokens('a--b'), ['a', 'b'])     # Rust: ['a--b']
        self.assertEqual(b.grade('a--b', 'a b', NAMES)['errors'], 0)   # Rust: 2
        self.assertEqual(b.grade('\u00c9lan', '\u00e9lan', NAMES)['errors'], 0)  # Rust: 1


class Edits(unittest.TestCase):
    def test_hand_counted(self):
        for ref, hyp, words, errors in FIXTURES:
            g = b.grade(ref, hyp, NAMES)
            self.assertEqual((g['words'], g['errors']), (words, errors), (ref, hyp))
            r = ref_grade(ref, hyp, NAMES)
            self.assertEqual(g, r, (ref, hyp))

    def test_random_differential(self):
        rng = random.Random(19)
        vocab = ['a', 'b', 'c', 'd', 'Aria', 'no']
        for _ in range(2000):
            x = [rng.choice(vocab) for _ in range(rng.randint(0, 8))]
            y = [rng.choice(vocab) for _ in range(rng.randint(0, 8))]
            s, i, d = ref_align(x, y)
            self.assertEqual(b.edits(x, y), s + i + d, (x, y))
            self.assertEqual(b.edits(x, y), b.edits(y, x), (x, y))  # symmetric


class Names(unittest.TestCase):
    def test_case_sensitive_miss(self):
        g = b.grade('Aria said hi', 'aria said hi', NAMES)
        self.assertEqual((g['errors'], g['names'], g['missed'], g['extra']), (0, 1, 1, 0))

    def test_extra_name(self):
        g = b.grade('say hi', 'say Bram hi', NAMES)
        self.assertEqual((g['errors'], g['names'], g['missed'], g['extra']), (1, 0, 0, 1))

    def test_repeated_name_counts(self):
        g = b.grade('Aria met Aria', 'Aria met', NAMES)
        self.assertEqual((g['names'], g['missed'], g['extra']), (2, 1, 0))

    def test_swapped_names_are_one_miss_and_one_extra(self):
        g = b.grade('Aria and Bram', 'Bram and Bram', NAMES)
        self.assertEqual((g['errors'], g['names'], g['missed'], g['extra']), (1, 2, 1, 1))

    def test_name_inside_compound_is_not_a_name(self):
        g = b.grade('Aria-Bram paper', 'Aria-Bram paper', NAMES)
        self.assertEqual((g['names'], g['missed']), (0, 0))

    def test_exact_is_raw_string_equality(self):
        self.assertTrue(b.grade('Hi.', 'Hi.', NAMES)['exact'])
        self.assertFalse(b.grade('Hi.', 'Hi', NAMES)['exact'])  # policy: punctuation counts
        self.assertFalse(b.grade('Hi', 'hi', NAMES)['exact'])


def record(words, errors, ms, **kw):
    base = dict(words=words, errors=errors, names=0, missed=0, extra=0, exact=0,
                empty=0, ms=ms, cpu_ms=0, duration_ms=1000)
    base.update(kw)
    return base


class Summary(unittest.TestCase):
    def test_pooled_not_averaged(self):
        s = b.summarize([record(10, 1, 1), record(1, 1, 2)])
        self.assertAlmostEqual(s['wer'], 100 * 2 / 11)  # not (10% + 100%) / 2
        self.assertNotAlmostEqual(s['wer'], 55.0)

    def test_silence_excluded_from_denominators(self):
        s = b.summarize([record(4, 1, 10), record(0, 3, 999)])
        self.assertEqual((s['n'], s['words'], s['errors']), (1, 4, 1))
        self.assertEqual(s['median'], 10)

    def test_median_and_p95_nearest_rank(self):
        rows = [record(1, 0, ms) for ms in range(1, 21)]
        s = b.summarize(rows)
        self.assertEqual(s['median'], statistics.median(range(1, 21)))  # 10.5
        self.assertEqual(s['p95'], 19)  # ceil(.95 * 20) = 19th value
        rows = [record(1, 0, ms) for ms in range(1, 11)]
        self.assertEqual(b.summarize(rows)['p95'], 10)
        self.assertEqual(b.summarize([record(1, 0, 7)])['p95'], 7)
        self.assertEqual(math.ceil(.95 * 20), 19)

    def test_unsorted_input(self):
        rows = [record(1, 0, ms) for ms in (5, 1, 4, 2, 3)]
        self.assertEqual(b.summarize(rows)['median'], 3)

    def test_no_speech_has_no_rate(self):
        for rows, noise in [([], 0), ([record(0, 3, 5)], 3)]:
            s = b.summarize(rows)
            self.assertEqual((s['n'], s['words'], s['silence_words']), (0, 0, noise))
            for key in ('wer', 'median', 'p95', 'cpu_ms', 'rtf'):
                self.assertIsNone(s[key])

    def test_reject_injected_metric_failures(self):
        for key, value in [('words', -1), ('errors', -1), ('errors', 1.5),
                           ('ms', math.nan), ('cpu_ms', math.inf), ('duration_ms', 0),
                           ('missed', 1), ('names', 2)]:
            with self.subTest(key=key), self.assertRaises(ValueError):
                b.summarize([{**record(1, 0, 10), key: value}])
        self.assertEqual(b.summarize([record(1, 3, 10)])['wer'], 300.0)


if __name__ == '__main__':
    unittest.main()
