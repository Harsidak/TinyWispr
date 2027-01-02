"""Synthetic tests for the correction-free task scorer (#21)."""
import copy
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import tasks as t  # noqa: E402

TASKS = t.DEMO_TASKS
T = {x['id']: x for x in TASKS}


def attempt(task, first, final, cond='dictation', outcome='completed', p='P', engine='E'):
    a = dict(id=f'{p}-{task}-{cond}', participant=p, task=task, condition=cond, order=1,
             outcome=outcome, t_start=0.0)
    if cond == 'dictation':
        a['engine'] = engine
    if outcome == 'completed':
        a.update(first_text=first, final_text=final, t_end=10000.0)
        if cond == 'dictation':
            a['t_first_insert'] = 3000.0
    else:
        a.update(t_end=5000.0)
    return a


def sess(*attempts):
    return dict(consent=dict(granted=True, scope=t.SCOPE), attempts=list(attempts))


def status(a, review=True):
    return t.classify(a, T[a['task']], review)['status']


class Classify(unittest.TestCase):
    def test_wrong_name_number_negation(self):
        self.assertEqual(status(attempt('T1', 'Tell Pria the meeting moved to 3 pm on Friday.',
                                        'Tell Pria the meeting moved to 3 pm on Friday.')), 'wrong_final')
        self.assertEqual(status(attempt('T2', 'Do not ship build 24 until Rahul approves it.',
                                        'Do not ship build 24 until Rahul approves it.')), 'wrong_final')
        self.assertEqual(status(attempt('T2', 'Do ship build 42 until Rahul approves it.',
                                        'Do ship build 42 until Rahul approves it.')), 'wrong_final')

    def test_unchanged_wrong_even_if_reviewer_says_ok_is_never_success(self):
        a = attempt('T2', 'Do not ship build 24 until Rahul approves it.',
                    'Do not ship build 24 until Rahul approves it.')
        self.assertEqual(status(a, True), 'wrong_final')

    def test_reviewer_can_reject_when_facts_present(self):
        a = attempt('T4', 'Send the report to Meera by Monday.', 'Send the report to Meera by Monday.')
        self.assertEqual(status(a, False), 'wrong_final')

    def test_correction_free_and_corrected(self):
        ok = 'Send the report to Meera by Monday.'
        self.assertEqual(status(attempt('T4', ok, ok)), 'correction_free')
        bad = 'Send the report to Mira by Monday.'
        c = t.classify(attempt('T4', bad, ok), T['T4'], True)
        self.assertEqual((c['status'], c['edited'], c['edit_words']), ('repaired', True, 1))
        self.assertEqual(c['repair_s'], 7.0)

    def test_whitespace_only_difference_is_not_an_edit(self):
        ok = 'Send the report to Meera by Monday.'
        self.assertEqual(status(attempt('T4', ok + '\n', ok)), 'correction_free')

    def test_unreviewed_is_not_success(self):
        ok = 'Send the report to Meera by Monday.'
        self.assertEqual(status(attempt('T4', ok, ok), None), 'unreviewed')

    def test_failed_and_abandoned(self):
        self.assertEqual(status(attempt('T4', None, None, outcome='insert_failed')), 'insert_failed')
        self.assertEqual(status(attempt('T4', None, None, outcome='abandoned')), 'abandoned')

    def test_typing_baseline(self):
        ok = 'Send the report to Meera by Monday.'
        self.assertEqual(status(attempt('T4', None, ok, cond='typing')), 'typed_ok')


class Validate(unittest.TestCase):
    def full(self):
        ok = 'Send the report to Meera by Monday.'
        return sess(attempt('T4', ok, ok), attempt('T4', None, ok, cond='typing'))

    def test_clean(self):
        self.assertEqual(t.validate(self.full(), TASKS), [])

    def test_duplicate_id_and_attempt(self):
        s = self.full()
        s['attempts'].append(copy.deepcopy(s['attempts'][0]))
        e = ' '.join(t.validate(s, TASKS))
        self.assertIn('duplicated', e)
        self.assertIn('duplicate attempt', e)

    def test_bad_timestamps(self):
        s = self.full()
        s['attempts'][0]['t_end'] = -1.0
        self.assertIn('not monotonic', ' '.join(t.validate(s, TASKS)))
        s = self.full()
        s['attempts'][0]['t_start'] = float('nan')
        self.assertIn('t_start', ' '.join(t.validate(s, TASKS)))

    def test_incomplete_pair_and_override(self):
        s = self.full()
        del s['attempts'][1]
        self.assertIn('incomplete pair', ' '.join(t.validate(s, TASKS)))
        self.assertEqual(t.validate(s, TASKS, require_pairs=False), [])

    def test_missing_consent(self):
        s = self.full()
        s['consent'] = dict(granted=False, scope=t.SCOPE)
        self.assertIn('consent', ' '.join(t.validate(s, TASKS)))

    def test_typing_mismatch_and_dictation_without_first_insertion(self):
        s = self.full()
        s['attempts'][1]['first_text'] = 'x'
        self.assertIn('typing attempt has a first insertion', ' '.join(t.validate(s, TASKS)))
        s = self.full()
        s['attempts'][0]['first_text'] = None
        self.assertIn('unedited first insertion', ' '.join(t.validate(s, TASKS)))

    def test_unknown_task_and_no_facts(self):
        s = self.full()
        s['attempts'][0]['task'] = 'T9'
        self.assertIn('unknown task', ' '.join(t.validate(s, TASKS)))
        self.assertIn('critical fact', ' '.join(t.validate(self.full(), [dict(id='T4', intended='x', facts=[])])))

    def test_invalid_session_is_not_scored(self):
        s = self.full()
        s['consent'] = {}
        self.assertFalse(t.score(s, TASKS, {})['valid'])


class Score(unittest.TestCase):
    def test_no_tasks(self):
        r = t.score(sess(), TASKS, {})
        self.assertTrue(r['valid'])
        self.assertEqual(r['groups'], {})
        self.assertIn('Correction-free', t.render(r))
        self.assertIsNone(t.summarize([])['success_rate'])

    def test_failures_stay_in_denominator(self):
        ok = 'Send the report to Meera by Monday.'
        rows = [attempt('T4', ok, ok, p='A'), attempt('T4', None, ok, cond='typing', p='A'),
                attempt('T4', None, None, outcome='insert_failed', p='B'),
                attempt('T4', None, ok, cond='typing', p='B'),
                attempt('T4', None, None, outcome='abandoned', p='C'),
                attempt('T4', None, ok, cond='typing', p='C')]
        v = {r['id']: True for r in rows}
        r = t.score(sess(*rows), TASKS, v)
        g = r['groups']['dictation:E']
        self.assertEqual((g['started'], g['counts']['correction_free']), (3, 1))
        self.assertAlmostEqual(g['success_rate'], 1 / 3)
        self.assertEqual(r['groups']['typing']['started'], 3)
        self.assertEqual(r['paired']['dictation:E']['matched_pairs'], 3)
        self.assertEqual(r['paired']['dictation:E']['both_completed'], 1)

    def test_demo_matches_hand_counts(self):
        _, _, res = t.demo()
        g = res['groups']['dictation:E1']
        self.assertEqual(g['counts']['correction_free'], 3)
        self.assertEqual(g['success_rate'], 3 / 8)
        self.assertEqual(g['edit_words_total'] > 0, True)
        self.assertEqual(res['groups']['typing']['counts']['typed_ok'], 8)

    def test_observations_for_comparison(self):
        session, _, res = t.demo()
        verdicts = {r['id']: r['status'] in ('correction_free', 'repaired') for r in res['rows']}
        obs = t.observations(session, TASKS, verdicts, 'E1')
        self.assertEqual(len(obs), 8)
        self.assertEqual(sum(o['correction_free'] for o in obs), 3)
        self.assertEqual(sum(o['critical'] for o in obs), 3)


class Blind(unittest.TestCase):
    def test_sheet_hides_condition_and_lock(self):
        session, sh, _ = t.demo()
        blob = str(sh)
        for word in ('dictation', 'typing', 'E1', 'first_text', 'engine'):
            self.assertNotIn(word, blob)
        self.assertEqual(len(sh['items']), 14)  # completed attempts only
        s2, key = t.sheet(session, TASKS, seed=7)
        self.assertEqual(s2, sh)
        v, errs = t.join_reviews(dict(key_sha256='bad', reviews=[]), key)
        self.assertTrue(errs)
        v, errs = t.join_reviews(dict(key_sha256=sh['key_sha256'], reviews=[
            dict(code='R001', meaning_ok=True), dict(code='R001', meaning_ok=True),
            dict(code='R999', meaning_ok=True), dict(code='R002', meaning_ok='yes')]), key)
        self.assertEqual(len(errs), 3)

    def test_counterbalanced_plan(self):
        p = t.plan(TASKS, ['A', 'B'])
        firsts = [r['condition'] for r in p if r['order'] == 1]
        self.assertEqual(firsts.count('dictation'), firsts.count('typing'))
        self.assertEqual(len(p), 2 * 4 * 2)


class Paths(unittest.TestCase):
    def test_refuses_non_local_output(self):
        with self.assertRaises(SystemExit):
            t.write_json(Path(__file__).with_name('should-not-exist.json'), {})


if __name__ == '__main__':
    unittest.main()
