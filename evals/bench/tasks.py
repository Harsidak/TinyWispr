"""Correction-free completion and repair effort (#21). Standard library only.

A session file holds one consent record and a list of attempts. Every started
attempt stays in the denominator. Nothing here reads keystrokes, polls the
clipboard or looks at other applications: the runner only observes its own
editable target widget.

    python -B evals/bench/tasks.py demo            # synthetic, unattended
    python -B evals/bench/tasks.py plan  tasks.json P01 P02 > plan.json
    python -B evals/bench/tasks.py run   tasks.json .local/tasks/s1.json --participant P01 --engine E1
    python -B evals/bench/tasks.py sheet .local/tasks/s1.json tasks.json sheet.json key.json
    python -B evals/bench/tasks.py score .local/tasks/s1.json tasks.json key.json reviews.json
"""
import argparse
import hashlib
import json
import math
import random
import statistics
import sys
import time
from collections import Counter, defaultdict
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import bench as b  # noqa: E402

ROOT = b.ROOT
SCOPE = 'local-task-trial'
VERSION = 'task-v1'
OUTCOMES = {'completed', 'abandoned', 'insert_failed'}
CONDITIONS = ('dictation', 'typing')
STATUSES = ('correction_free', 'repaired', 'typed_ok', 'wrong_final', 'insert_failed',
            'abandoned', 'unreviewed')


def digest(obj):
    return hashlib.sha256(json.dumps(obj, sort_keys=True).encode()).hexdigest()


def write_json(path, data, local=True):
    path = Path(path).resolve()
    if local and (ROOT / '.local').resolve() not in path.parents:
        raise SystemExit(f'refusing to write outside {ROOT / ".local"}: {path}')
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_suffix(path.suffix + '.tmp')
    tmp.write_text(json.dumps(data, indent=1), 'utf-8')
    tmp.replace(path)


def read_json(path):
    return json.loads(Path(path).read_text('utf-8-sig'))


# ---------- facts, classification ----------

def has_fact(text, fact):
    h = [w.lower() for w in b.tokens(text or '')]
    f = [w.lower() for w in b.tokens(fact)]
    return bool(f) and any(h[i:i + len(f)] == f for i in range(len(h) - len(f) + 1))


def missing_facts(text, task):
    return [f for f in task['facts'] if not has_fact(text, f)]


def classify(a, task, review=None):
    """review is True/False (reviewer judgement of meaning) or None (not reviewed)."""
    out = dict(id=a['id'], participant=a['participant'], task=a['task'],
               condition=a['condition'], engine=a.get('engine'), order=a.get('order'),
               edited=False, edit_words=0, edit_chars=0, total_s=None, repair_s=0.0,
               missing=[])
    if a['outcome'] == 'insert_failed':
        out['status'] = 'insert_failed'
        return out
    if a['outcome'] == 'abandoned':
        out['status'] = 'abandoned'
        return out
    final = a['final_text']
    out['missing'] = missing_facts(final, task)
    out['total_s'] = (a['t_end'] - a['t_start']) / 1000
    if a['condition'] == 'dictation':
        first = a['first_text']
        out['edited'] = first.strip() != final.strip()
        if out['edited']:
            out['edit_words'] = b.edits(b.tokens(first), b.tokens(final))
            out['edit_chars'] = b.edits(list(first.strip()), list(final.strip()))
            out['repair_s'] = (a['t_end'] - a['t_first_insert']) / 1000
    if out['missing'] or review is False:
        out['status'] = 'wrong_final'
    elif review is None:
        out['status'] = 'unreviewed'
    elif a['condition'] == 'typing':
        out['status'] = 'typed_ok'
    else:
        out['status'] = 'repaired' if out['edited'] else 'correction_free'
    return out


# ---------- validation ----------

def num(x):
    return isinstance(x, (int, float)) and not isinstance(x, bool) and math.isfinite(x)


def validate(session, tasks, require_pairs=True):
    errs = []
    c = session.get('consent') or {}
    if not (c.get('granted') is True and c.get('scope') == SCOPE):
        errs.append(f'consent: need granted=true and scope={SCOPE!r}')
    by_task = {t['id']: t for t in tasks}
    if len(by_task) != len(tasks):
        errs.append('duplicate task ids')
    for t in tasks:
        if not t.get('intended') or not t.get('facts'):
            errs.append(f"task {t.get('id')}: needs intended text and at least one critical fact")
    seen, ids = set(), set()
    pairs = defaultdict(set)
    for a in session.get('attempts', []):
        i = a.get('id')
        if not i or i in ids:
            errs.append(f'attempt id missing or duplicated: {i!r}')
        ids.add(i)
        if a.get('task') not in by_task:
            errs.append(f'{i}: unknown task {a.get("task")!r}')
        if a.get('condition') not in CONDITIONS:
            errs.append(f'{i}: bad condition')
            continue
        if a.get('outcome') not in OUTCOMES:
            errs.append(f'{i}: bad outcome')
            continue
        if not a.get('participant'):
            errs.append(f'{i}: missing participant')
        key = (a.get('participant'), a.get('task'), a['condition'], a.get('engine'))
        if key in seen:
            errs.append(f'{i}: duplicate attempt for {key}')
        seen.add(key)
        pairs[(a.get('participant'), a.get('task'))].add(a['condition'])
        if a['condition'] == 'dictation' and not a.get('engine'):
            errs.append(f'{i}: dictation attempt needs an engine code')
        if not num(a.get('t_start')):
            errs.append(f'{i}: t_start must be a finite number')
            continue
        stamps = [a['t_start']]
        if a['outcome'] == 'insert_failed':
            if a['condition'] == 'typing':
                errs.append(f'{i}: typing cannot have a failed insertion')
            if a.get('t_first_insert') is not None or a.get('first_text'):
                errs.append(f'{i}: failed insertion cannot have a first insertion')
        if a['outcome'] == 'completed':
            if not isinstance(a.get('final_text'), str) or not a['final_text'].strip():
                errs.append(f'{i}: completed without final text')
            if a['condition'] == 'dictation':
                if not isinstance(a.get('first_text'), str) or not num(a.get('t_first_insert')):
                    errs.append(f'{i}: dictation needs the unedited first insertion and its time')
                else:
                    stamps.append(a['t_first_insert'])
            elif a.get('first_text') is not None:
                errs.append(f'{i}: typing attempt has a first insertion')
        if a['outcome'] != 'insert_failed' or num(a.get('t_end')):
            if not num(a.get('t_end')):
                errs.append(f'{i}: t_end must be a finite number')
                continue
            stamps.append(a['t_end'])
        if stamps != sorted(stamps):
            errs.append(f'{i}: timestamps not monotonic')
    if require_pairs:
        for (p, t), conds in sorted(pairs.items(), key=str):
            if len(conds) < 2:
                errs.append(f'incomplete pair: {p}/{t} only has {sorted(conds)}')
    return errs


# ---------- plan, sheet, reviews ----------

def plan(tasks, participants):
    """Counterbalance: the first condition alternates over participant and task."""
    rows = []
    for i, p in enumerate(participants):
        for j, t in enumerate(tasks):
            first = CONDITIONS[(i + j) % 2]
            for k, cond in enumerate((first, CONDITIONS[1 - CONDITIONS.index(first)]), 1):
                rows.append(dict(participant=p, task=t['id'], condition=cond, order=k))
    return rows


def sheet(session, tasks, seed=0):
    """Blind review sheet. Condition, engine, first insertion and timing are omitted."""
    by_task = {t['id']: t for t in tasks}
    done = sorted((a for a in session['attempts'] if a['outcome'] == 'completed'),
                  key=lambda a: a['id'])
    order = list(range(len(done)))
    random.Random(seed).shuffle(order)
    key = {f'R{n + 1:03d}': done[k]['id'] for n, k in enumerate(order)}
    items = [dict(code=c, intended=by_task[next(a for a in done if a['id'] == i)['task']]['intended'],
                  final_text=next(a for a in done if a['id'] == i)['final_text'])
             for c, i in key.items()]
    return dict(key_sha256=digest(key), items=items), key


def join_reviews(reviews, key):
    errs, out, seen = [], {}, set()
    if reviews.get('key_sha256') != digest(key):
        return out, ['review sheet does not match the key (scoring is not locked to this sheet)']
    for r in reviews.get('reviews', []):
        c = r.get('code')
        if c not in key:
            errs.append(f'unknown review code {c!r}')
        elif c in seen:
            errs.append(f'duplicate review code {c!r}')
        elif not isinstance(r.get('meaning_ok'), bool):
            errs.append(f'{c}: meaning_ok must be true or false')
        else:
            seen.add(c)
            out[key[c]] = r['meaning_ok']
    return out, errs


# ---------- scoring ----------

def group_of(row):
    return 'typing' if row['condition'] == 'typing' else f"dictation:{row['engine']}"


def summarize(rows):
    n = len(rows)
    counts = Counter(r['status'] for r in rows)
    done = [r for r in rows if r['total_s'] is not None]
    rep = [r for r in rows if r['edited']]
    ok = counts['correction_free'] + counts['typed_ok']
    return dict(
        started=n, counts={s: counts[s] for s in STATUSES},
        success_rate=None if not n else ok / n,  # correction-free for dictation, typed ok for typing
        completed_n=len(done),
        total_s_median=statistics.median(r['total_s'] for r in done) if done else None,
        repaired_n=len(rep),
        edit_words_total=sum(r['edit_words'] for r in rep),
        edit_chars_total=sum(r['edit_chars'] for r in rep),
        repair_s_median=statistics.median(r['repair_s'] for r in rep) if rep else None,
        order_counts=dict(Counter(r['order'] for r in rows)))


def score(session, tasks, verdicts, require_pairs=True):
    errs = validate(session, tasks, require_pairs)
    if errs:
        return dict(valid=False, errors=errs)
    by_task = {t['id']: t for t in tasks}
    rows = [classify(a, by_task[a['task']], verdicts.get(a['id']))
            for a in session['attempts']]
    groups = defaultdict(list)
    for r in rows:
        groups[group_of(r)].append(r)
    result = dict(valid=True, version=VERSION, denominator='all started attempts',
                  groups={g: summarize(v) for g, v in sorted(groups.items())}, paired={})
    typing = {(r['participant'], r['task']): r for r in rows if r['condition'] == 'typing'}
    for g, v in groups.items():
        if g == 'typing':
            continue
        diffs, matched, both = [], 0, 0
        for r in v:
            t = typing.get((r['participant'], r['task']))
            if t:
                matched += 1
                if r['total_s'] is not None and t['total_s'] is not None:
                    both += 1
                    diffs.append(t['total_s'] - r['total_s'])
        result['paired'][g] = dict(
            matched_pairs=matched, both_completed=both,
            typing_minus_dictation_s_median=statistics.median(diffs) if diffs else None,
            note='positive = dictation faster; completed pairs only, failures excluded here '
                 'but counted in every rate above')
    result['rows'] = rows
    return result


def observations(session, tasks, verdicts, engine, split='local-task'):
    """Rows for compare.py (#22): one per started dictation attempt of one engine."""
    by_task = {t['id']: t for t in tasks}
    out = []
    for a in session['attempts']:
        if a['condition'] != 'dictation' or a.get('engine') != engine:
            continue
        r = classify(a, by_task[a['task']], verdicts.get(a['id']))
        out.append(dict(case=f"{a['participant']}:{a['task']}", speaker=a['participant'],
                        prompt=a['task'], split=split, scoring_version=VERSION,
                        input_sha=hashlib.sha256(by_task[a['task']]['intended'].encode()).hexdigest(),
                        correction_free=int(r['status'] == 'correction_free'),
                        critical=int(r['status'] in ('wrong_final', 'insert_failed')),
                        ms=None if r['total_s'] is None else r['total_s'] * 1000))
    return out


# ---------- synthetic demo ----------

DEMO_TASKS = [
    dict(id='T1', intended='Tell Priya the meeting moved to 3 pm on Friday.',
         facts=['Priya', '3 pm', 'Friday']),
    dict(id='T2', intended='Do not ship build 42 until Rahul approves it.',
         facts=['do not ship', '42', 'Rahul']),
    dict(id='T3', intended='Call Harpreet at 9 am and confirm the invoice.',
         facts=['Harpreet', '9 am', 'invoice']),
    dict(id='T4', intended='Send the report to Meera by Monday.',
         facts=['Meera', 'Monday']),
]
# (participant, task, engine) -> (outcome, first, final, secs to first, secs to end)
_DEMO = {
    ('P1', 'T1', 'E1'): ('completed', None, None, 4, 5),                     # unedited and right
    ('P1', 'T2', 'E1'): ('completed', 'Do ship build 42 until Rahul approves it.', None, 4, 12),
    ('P1', 'T3', 'E1'): ('completed', 'Call Harpreet at 9 am and confirm the invoice.',
                         'Call Harpreet at 9 am and confirm the invoice.', 4, 6),
    ('P1', 'T4', 'E1'): ('insert_failed', None, None, None, None),
    ('P2', 'T1', 'E1'): ('completed', 'Tell Pria the meeting moved to 3 pm on Friday.',
                         'Tell Priya the meeting moved to 3 pm on Friday.', 5, 11),  # corrected
    ('P2', 'T2', 'E1'): ('completed', 'Do not ship build 24 until Rahul approves it.',
                         'Do not ship build 24 until Rahul approves it.', 4, 5),     # unchanged wrong
    ('P2', 'T3', 'E1'): ('abandoned', None, None, None, 9),
    ('P2', 'T4', 'E1'): ('completed', 'Send the report to Meera by Monday.', None, 3, 4),
}


def demo_session():
    by = {t['id']: t for t in DEMO_TASKS}
    attempts, clock = [], 1000.0
    for (p, t, e), (outcome, first, final, t1, t2) in _DEMO.items():
        for cond, order in (('dictation', 1), ('typing', 2)):
            a = dict(id=f'{p}-{t}-{cond}', participant=p, task=t, condition=cond,
                     order=order, outcome='completed', t_start=clock)
            if cond == 'typing':
                a.update(first_text=None, final_text=by[t]['intended'],
                         t_end=clock + 30000)
            else:
                a.update(engine=e, outcome=outcome)
                first = by[t]['intended'] if (first is None and outcome == 'completed') else first
                if outcome == 'completed':
                    a.update(first_text=first, final_text=final or first,
                             t_first_insert=clock + t1 * 1000, t_end=clock + t2 * 1000)
                elif outcome == 'abandoned':
                    a.update(t_end=clock + t2 * 1000)
                else:
                    a.update(t_end=clock + 2000)
            attempts.append(a)
            clock += 60000
    return dict(version=1, consent=dict(granted=True, scope=SCOPE, note='synthetic'),
                attempts=attempts)


DEMO_EXPECTED = dict(started=8, correction_free=3, repaired=1, wrong_final=2,
                     insert_failed=1, abandoned=1)
# P1/T2 typed "Do ship" (negation lost, wrong); P2/T2 unchanged wrong number.
# correction_free: P1/T1, P1/T3, P2/T4. repaired: P2/T1.


def demo():
    session = demo_session()
    sh, key = sheet(session, DEMO_TASKS, seed=7)
    by_id = {a['id']: a for a in session['attempts']}
    reviews = dict(key_sha256=sh['key_sha256'], reviews=[
        dict(code=c, meaning_ok=not missing_facts(by_id[i]['final_text'], next(
            t for t in DEMO_TASKS if t['id'] == by_id[i]['task'])))
        for c, i in key.items()])
    verdicts, errs = join_reviews(reviews, key)
    assert not errs, errs
    res = score(session, DEMO_TASKS, verdicts)
    assert res['valid'], res
    g = res['groups']['dictation:E1']
    got = dict(started=g['started'], **{s: g['counts'][s] for s in
               ('correction_free', 'repaired', 'wrong_final', 'insert_failed', 'abandoned')})
    assert got == DEMO_EXPECTED, (got, DEMO_EXPECTED)
    return session, sh, res


def render(res):
    if not res['valid']:
        return 'INVALID\n' + '\n'.join(' - ' + e for e in res['errors'])
    lines = [f"Correction-free completion ({res['version']}; denominator: {res['denominator']})"]
    for g, s in res['groups'].items():
        rate = 'n/a (no tasks)' if s['success_rate'] is None else \
            f"{100 * s['success_rate']:.1f}% of {s['started']}"
        lines.append(f"{g}: success {rate}; " +
                     ', '.join(f'{k} {v}' for k, v in s['counts'].items() if v))
        lines.append(f"    median total {s['total_s_median']} s over {s['completed_n']} completed; "
                     f"repaired {s['repaired_n']} ({s['edit_words_total']} word edits, "
                     f"{s['edit_chars_total']} char edits, median repair {s['repair_s_median']} s)")
    for g, p in res['paired'].items():
        lines.append(f"{g} vs typing: {p['matched_pairs']} matched pairs, "
                     f"{p['both_completed']} both completed, median typing-minus-dictation "
                     f"{p['typing_minus_dictation_s_median']} s")
    return '\n'.join(lines)


# ---------- interactive runner (Tk). Only observes its own editable target. ----------

def run_gui(tasks, out, participant, engine, planned):  # pragma: no cover - needs a display
    import tkinter as tk
    from tkinter import messagebox
    mono = time.monotonic
    root = tk.Tk()
    root.title('TinyWispr task trial')
    if not messagebox.askyesno('Consent', 'This trial records only the text typed or inserted '
                               'into the box in this window, plus timings, saved under .local. '
                               'It does not record keystrokes elsewhere, the clipboard or other '
                               'apps. Continue?'):
        root.destroy()
        return
    by_task = {t['id']: t for t in tasks}
    session = read_json(out) if Path(out).exists() else dict(
        version=1, consent=dict(granted=True, scope=SCOPE, participant=participant),
        attempts=[])
    todo = [p for p in planned if p['participant'] == participant and p['condition'] in CONDITIONS
            and not any(a['task'] == p['task'] and a['condition'] == p['condition']
                        for a in session['attempts'] if a['participant'] == participant)]
    state = dict(i=0, a=None, first=None, after=None)
    head = tk.Label(root, wraplength=600, justify='left', font=('Segoe UI', 12))
    cond = tk.Label(root)
    text = tk.Text(root, width=70, height=6, state='disabled')
    bar = tk.Frame(root)
    for w in (head, cond, text, bar):
        w.pack(padx=8, pady=4, anchor='w')

    def show():
        if state['i'] >= len(todo):
            head.config(text='All tasks finished. You can close this window.')
            cond.config(text='')
            return
        p = todo[state['i']]
        head.config(text='Intended message (press Start first):\n' + by_task[p['task']]['intended'])
        cond.config(text=('Use dictation into the box.' if p['condition'] == 'dictation'
                          else 'Type it by hand into the box.'))
        text.config(state='normal')
        text.delete('1.0', 'end')
        text.config(state='disabled')
        state.update(a=None, first=None)

    def start():
        if state['a'] or state['i'] >= len(todo):
            return
        p = todo[state['i']]
        a = dict(id=f"{participant}-{p['task']}-{p['condition']}", participant=participant,
                 task=p['task'], condition=p['condition'], order=p['order'],
                 t_start=mono() * 1000, outcome='completed', first_text=None)
        if p['condition'] == 'dictation':
            a['engine'] = engine
        state['a'] = a
        text.config(state='normal')
        text.edit_modified(False)
        text.focus_set()

    def modified(_e=None):
        a = state['a']
        if not a or not text.edit_modified():
            return
        text.edit_modified(False)
        if a['condition'] == 'dictation' and state['first'] is None and \
                text.get('1.0', 'end').strip():
            state['first'] = mono() * 1000
            root.after(700, settle)

    def settle():
        a = state['a']
        if a and a['condition'] == 'dictation' and a.get('first_text') is None \
                and state['first'] is not None:
            a['first_text'] = text.get('1.0', 'end').strip()
            a['t_first_insert'] = state['first']

    def finish(outcome):
        a = state['a']
        if not a:
            return
        settle()
        a['t_end'] = mono() * 1000
        a['outcome'] = outcome
        a['final_text'] = text.get('1.0', 'end').strip()
        if outcome != 'completed':
            a['final_text'] = a['final_text'] or None
        if outcome == 'insert_failed':
            a['first_text'] = None
            a.pop('t_first_insert', None)
        if a['condition'] == 'dictation' and outcome == 'completed' and a.get('first_text') is None:
            a['outcome'] = 'insert_failed'
        session['attempts'].append(a)
        write_json(out, session)
        state['i'] += 1
        show()

    text.bind('<<Modified>>', modified)
    for label, fn in (('Start', start), ('Done', lambda: finish('completed')),
                      ('Gave up', lambda: finish('abandoned')),
                      ('Insertion failed', lambda: finish('insert_failed'))):
        tk.Button(bar, text=label, command=fn).pack(side='left', padx=4)
    show()
    root.mainloop()


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    sub = ap.add_subparsers(dest='cmd', required=True)
    sub.add_parser('demo')
    p = sub.add_parser('plan')
    p.add_argument('tasks')
    p.add_argument('participants', nargs='+')
    p = sub.add_parser('run')
    p.add_argument('tasks')
    p.add_argument('session')
    p.add_argument('--participant', required=True)
    p.add_argument('--engine', required=True)
    p.add_argument('--plan')
    p = sub.add_parser('sheet')
    for n in ('session', 'tasks', 'sheet', 'key'):
        p.add_argument(n)
    p.add_argument('--seed', type=int, default=0)
    p = sub.add_parser('observe', help='write a compare.py arm file for one engine')
    for n in ('session', 'tasks', 'key', 'reviews', 'engine', 'out'):
        p.add_argument(n)
    p.add_argument('--arm', default='candidate')
    p.add_argument('--split', default='local-task')
    p = sub.add_parser('score')
    for n in ('session', 'tasks', 'key', 'reviews'):
        p.add_argument(n)
    p.add_argument('--allow-incomplete', action='store_true')
    p.add_argument('--json')
    a = ap.parse_args(argv)
    if a.cmd == 'demo':
        session, sh, res = demo()
        out = ROOT / '.local' / 'tasks-demo'
        write_json(out / 'session.json', session)
        write_json(out / 'sheet.json', sh)
        write_json(out / 'score.json', res)
        print(render(res))
        print(f'demo expectations met: {DEMO_EXPECTED}; files in {out}')
    elif a.cmd == 'plan':
        print(json.dumps(plan(read_json(a.tasks), a.participants), indent=1))
    elif a.cmd == 'run':
        tasks = read_json(a.tasks)
        planned = read_json(a.plan) if a.plan else plan(tasks, [a.participant])
        run_gui(tasks, a.session, a.participant, a.engine, planned)
    elif a.cmd == 'sheet':
        session, tasks = read_json(a.session), read_json(a.tasks)
        sh, key = sheet(session, tasks, a.seed)
        write_json(a.sheet, sh)
        write_json(a.key, key)
        print(f'{len(sh["items"])} items; give the reviewer only {a.sheet}, keep {a.key} sealed')
    elif a.cmd == 'observe':
        session, tasks = read_json(a.session), read_json(a.tasks)
        verdicts, errs = join_reviews(read_json(a.reviews), read_json(a.key))
        errs += validate(session, tasks)
        if errs:
            raise SystemExit('rejected:\n - ' + '\n - '.join(errs))
        write_json(a.out, dict(arm=a.arm, seal=None, denominator='all_started',
                               rows=observations(session, tasks, verdicts, a.engine, a.split)))
        print('wrote', a.out)
    else:
        session, tasks = read_json(a.session), read_json(a.tasks)
        verdicts, errs = join_reviews(read_json(a.reviews), read_json(a.key))
        if errs:
            raise SystemExit('reviews rejected:\n - ' + '\n - '.join(errs))
        res = score(session, tasks, verdicts, not a.allow_incomplete)
        print(render(res))
        if a.json:
            write_json(a.json, res)
        return 0 if res['valid'] else 1


if __name__ == '__main__':
    sys.exit(main())
