"""Synthetic tests for paired comparison gates (#22)."""
import copy
import json
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import compare as c  # noqa: E402

CFG = c.DEMO_CONFIG


def run(base, cand, cfg=CFG):
    return c.compare(cfg, base, cand)


def status(res, metric):
    return next(m for m in res['metrics'] if m['metric'] == metric)['status']


class Gates(unittest.TestCase):
    def test_aa_is_deterministic_and_non_inferior(self):
        b, a = c.synth(speakers=20, takes=6, seed=5)
        a['rows'] = copy.deepcopy(b['rows'])
        r1, r2 = run(b, a), run(b, a)
        self.assertEqual(json.dumps(r1, sort_keys=True), json.dumps(r2, sort_keys=True))
        self.assertEqual(r1['verdict'], 'pass')
        self.assertEqual([m['harm_point'] for m in r1['metrics']], [0, 0, 0, 0, 0])
        self.assertNotIn('improved', [m['status'] for m in r1['metrics']])

    def test_seed_changes_interval_not_point(self):
        b, a = c.synth(speakers=20, takes=6, seed=5, cand_rate=.14)
        x = run(b, a)
        y = run(b, a, dict(CFG, seed=CFG['seed'] + 1))
        self.assertEqual(x['metrics'][0]['harm_point'], y['metrics'][0]['harm_point'])
        self.assertNotEqual(x['metrics'][0]['ci'], y['metrics'][0]['ci'])

    def test_planted_regression_rejected_sign_direction(self):
        b, a = c.synth(speakers=25, takes=8, seed=2, cand_rate=.35, cf_cand=.3)
        r = run(b, a)
        self.assertEqual(r['verdict'], 'reject')
        self.assertGreater(r['metrics'][0]['harm_point'], 0)  # WER up = harm
        self.assertGreater(r['metrics'][1]['harm_point'], 0)  # fewer correction-free = harm
        self.assertEqual((status(r, 'wer'), status(r, 'correction_free')), ('regressed', 'regressed'))

    def test_improvement_sign(self):
        b, a = c.synth(speakers=25, takes=8, seed=2, base_rate=.3, cand_rate=.05, cf_base=.3, cf_cand=.9)
        r = run(b, a)
        self.assertEqual(r['verdict'], 'pass')
        self.assertLess(r['metrics'][0]['harm_point'], 0)
        self.assertEqual(status(r, 'wer'), 'improved')
        self.assertEqual(status(r, 'correction_free'), 'improved')

    def test_latency_regression(self):
        b, a = c.synth(speakers=20, takes=6, seed=9)
        for row in a['rows']:
            row['ms'] += 400
        r = run(b, a)
        self.assertEqual(status(r, 'median_ms'), 'regressed')
        self.assertEqual(r['verdict'], 'reject')

    def test_small_difference_within_margin_is_non_inferior_not_improved(self):
        b, a = c.synth(speakers=30, takes=10, seed=4, cand_rate=.105)
        self.assertIn(status(run(b, a), 'wer'), ('non_inferior', 'inconclusive'))


class Critical(unittest.TestCase):
    def test_any_critical_increase_is_rejected(self):
        b, a = c.synth(speakers=20, takes=6, seed=1)
        a['rows'][3]['critical'] = 1
        r = run(b, a)
        self.assertEqual(status(r, 'critical'), 'regressed')
        self.assertEqual(r['verdict'], 'reject')

    def test_zero_events_never_means_zero_risk(self):
        b, a = c.synth(speakers=20, takes=6, seed=1)
        r = run(b, a, dict(CFG, margins=dict(CFG['margins'], critical=1.0)))
        m = next(x for x in r['metrics'] if x['metric'] == 'critical')
        self.assertEqual(m['events'], [0, 0])
        self.assertEqual(m['status'], 'inconclusive')
        self.assertGreater(m['zero_event_upper_bound_pp'], 10)
        self.assertIn('not zero risk', m['reason'])
        self.assertEqual(r['verdict'], 'inconclusive')

    def test_decrease_in_critical_is_not_a_regression(self):
        b, a = c.synth(speakers=20, takes=6, seed=1)
        for i in range(0, 120, 6):
            b['rows'][i]['critical'] = 1
        self.assertNotEqual(status(run(b, a), 'critical'), 'regressed')


class Evidence(unittest.TestCase):
    def test_single_speaker_is_inconclusive(self):
        b, a = c.synth(speakers=1, takes=40, seed=1, cand_rate=.4)
        r = run(b, a)
        self.assertEqual(r['verdict'], 'inconclusive')
        self.assertIn('independent speakers', r['metrics'][0]['reason'])
        self.assertIsNone(r['metrics'][0]['ci'])

    def test_repeated_takes_do_not_create_speakers(self):
        few, _ = c.synth(speakers=4, takes=200, seed=1)
        r = run(*c.synth(speakers=4, takes=200, seed=1, cand_rate=.5))
        self.assertEqual(r['speakers'], 4)
        self.assertEqual(r['verdict'], 'inconclusive')

    def test_no_speech(self):
        b, a = c.synth(speakers=12, takes=3, seed=1)
        for arm in (b, a):
            for row in arm['rows']:
                row.update(words=0, errors=0)
        r = run(b, a)
        self.assertEqual(status(r, 'wer'), 'inconclusive')
        self.assertIn('undefined', r['metrics'][0]['reason'])
        self.assertIn(r['verdict'], ('inconclusive',))

    def test_unequal_speaker_sizes_pool_rows_not_speakers(self):
        sizes = [1, 1, 1, 1, 1, 1, 1, 1, 1, 60]
        b, a = c.synth(speakers=10, sizes=sizes, seed=3, base_rate=.05, cand_rate=.5)
        r = run(b, a)
        m = r['metrics'][0]
        want = 100 * (sum(x['errors'] for x in a['rows']) / sum(x['words'] for x in a['rows'])
                      - sum(x['errors'] for x in b['rows']) / sum(x['words'] for x in b['rows']))
        self.assertAlmostEqual(m['harm_point'], want)
        self.assertEqual(r['takes_per_speaker'], [1, 60])
        lo, hi = m['ci']
        self.assertLess(lo, m['harm_point'] + 1e-9)
        self.assertGreater(hi, m['harm_point'] - 1e-9)

    def test_tiny_subgroup_is_inconclusive_and_never_blocks_or_passes(self):
        b, a = c.synth(speakers=20, takes=6, seed=1, groups=('big', 'big', 'big', 'tiny'))
        # make the tiny group speakers few: keep only 2 speakers in 'tiny'
        for arm in (b, a):
            for row in arm['rows']:
                n = int(row['speaker'][1:])
                row['group'] = 'tiny' if n in (0, 1) else 'big'
        r = run(b, a)
        self.assertEqual(r['subgroups']['tiny'][0]['speakers'], 2)
        self.assertEqual({m['status'] for m in r['subgroups']['tiny']}, {'inconclusive'})
        self.assertTrue(any('too small' in n for n in r['verdict_notes']))

    def test_subgroup_regression_rejects_even_if_pooled_is_fine(self):
        b, a = c.synth(speakers=40, takes=6, seed=2)
        for row in a['rows']:
            if row['group'] == 'noisy':
                row['errors'] = min(row['words'], row['errors'] + 4)
        r = run(b, a, dict(CFG, margins=dict(CFG['margins'], wer=5.0)))
        self.assertEqual(r['verdict'], 'reject')
        self.assertEqual(r['subgroups']['noisy'][0]['status'], 'regressed')


class Integrity(unittest.TestCase):
    def pair(self):
        return c.synth(speakers=12, takes=3, seed=1)

    def errors(self, b, a, cfg=CFG):
        r = run(b, a, cfg)
        self.assertFalse(r['valid'])
        return ' '.join(r['errors'])

    def test_missing_pair(self):
        b, a = self.pair()
        a['rows'].pop()
        self.assertIn('unpaired case', self.errors(b, a))

    def test_duplicate_case(self):
        b, a = self.pair()
        a['rows'].append(copy.deepcopy(a['rows'][0]))
        self.assertIn('duplicated', self.errors(b, a))

    def test_wrong_split_and_scoring_version(self):
        b, a = self.pair()
        a['rows'][0]['split'] = 'development'
        self.assertIn('split', self.errors(b, a))
        b, a = self.pair()
        b['rows'][0]['scoring_version'] = 'v0'
        self.assertIn('scoring version', self.errors(b, a))

    def test_mixed_denominator_policy(self):
        b, a = self.pair()
        a['denominator'] = 'completed_only'
        self.assertIn('denominator', self.errors(b, a))

    def test_input_and_seal_and_speaker_mismatch(self):
        b, a = self.pair()
        a['rows'][2]['input_sha'] = 'x'
        a['rows'][3]['speaker'] = 'other'
        a['seal'] = 'different'
        e = self.errors(b, a)
        self.assertIn('input_sha differs', e)
        self.assertIn('speaker differs', e)
        self.assertIn('seals differ', e)

    def test_bad_values(self):
        b, a = self.pair()
        a['rows'][0]['errors'] = -1
        a['rows'][1]['correction_free'] = 2
        self.assertIn('non-negative', self.errors(b, a))
        self.assertIn('0 or 1', self.errors(b, a))

    def test_config_freeze(self):
        lock = c.freeze(CFG)
        c.check_lock(CFG, lock)
        with self.assertRaises(ValueError):
            c.check_lock(dict(CFG, seed=1), lock)
        with self.assertRaises(ValueError):
            c.freeze({k: v for k, v in CFG.items() if k != 'margins'})
        with self.assertRaises(ValueError):
            c.freeze(dict(CFG, margins=dict(CFG['margins'], wer=-1)))

    def test_demo_expectations(self):
        for name, res, want in c.demo():
            self.assertEqual(res['verdict'] if res['valid'] else 'invalid', want, name)


if __name__ == '__main__':
    unittest.main()
