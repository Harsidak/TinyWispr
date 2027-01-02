"""Offline paired comparison with clustered uncertainty and regression gates (#22).

    python -B evals/bench/compare.py freeze config.json config.lock.json
    python -B evals/bench/compare.py compare config.json config.lock.json baseline.json candidate.json [--json out.json]
    python -B evals/bench/compare.py demo

Arm file: {"arm": "baseline", "seal": "<split seal digest or null>", "denominator": "all_started",
           "rows": [{"case","speaker","prompt","split","scoring_version","input_sha",
                     "words","errors","correction_free","critical","ms","group"}]}
The config and its SHA-256 are frozen before any comparison. Speakers are the
resampling clusters, so repeated takes of one speaker always move together.
Standard library only.
"""
import argparse
import hashlib
import json
import math
import random
import statistics
import sys
from collections import defaultdict
from pathlib import Path

REQUIRED = ('seed', 'confidence', 'resamples', 'min_speakers', 'min_subgroup_speakers', 'split',
            'scoring_version', 'denominator', 'metrics', 'margins')
# name -> (direction, unit). Harm is oriented so that positive is always worse.
METRICS = {'wer': ('lower', 'pp'), 'correction_free': ('higher', 'pp'),
           'critical': ('lower', 'pp of cases'), 'median_ms': ('lower', 'ms'),
           'p95_ms': ('lower', 'ms')}
FIELDS = {'wer': ('words', 'errors'), 'correction_free': ('correction_free',),
          'critical': ('critical',), 'median_ms': ('ms',), 'p95_ms': ('ms',)}


def digest(obj):
    return hashlib.sha256(json.dumps(obj, sort_keys=True).encode()).hexdigest()


def freeze(config):
    missing = [k for k in REQUIRED if k not in config]
    if missing:
        raise ValueError(f'config missing {missing}')
    if not 0.5 < config['confidence'] < 1 or config['resamples'] < 100:
        raise ValueError('confidence must be in (0.5, 1) and resamples >= 100')
    for m in config['metrics']:
        if m not in METRICS or m not in config['margins'] or config['margins'][m] < 0:
            raise ValueError(f'metric {m!r} needs a known name and a non-negative margin')
    return dict(config_sha256=digest(config))


def check_lock(config, lock):
    if lock.get('config_sha256') != digest(config):
        raise ValueError('config differs from its frozen lock; freeze a new config before comparing')


def validate(config, base, cand):
    errs = []
    arms = (base, cand)
    for arm in arms:
        if arm.get('denominator') != config['denominator']:
            errs.append(f"{arm.get('arm')}: denominator policy {arm.get('denominator')!r} != "
                        f"{config['denominator']!r}")
    if base.get('seal') != cand.get('seal'):
        errs.append('split seals differ between arms')
    tables = []
    for arm in arms:
        rows = {}
        for r in arm.get('rows', []):
            c = r.get('case')
            if not c or c in rows:
                errs.append(f"{arm.get('arm')}: case id missing or duplicated: {c!r}")
            rows[c] = r
            for k in ('speaker', 'prompt', 'input_sha'):
                if not r.get(k):
                    errs.append(f'{arm.get("arm")}/{c}: missing {k}')
            if r.get('split') != config['split']:
                errs.append(f"{arm.get('arm')}/{c}: split {r.get('split')!r} != {config['split']!r}")
            if r.get('scoring_version') != config['scoring_version']:
                errs.append(f"{arm.get('arm')}/{c}: scoring version {r.get('scoring_version')!r}")
            for m in config['metrics']:
                for f in FIELDS[m]:
                    v = r.get(f)
                    if v is None and f == 'ms':
                        continue
                    if not isinstance(v, (int, float)) or isinstance(v, bool) or not math.isfinite(v) or v < 0:
                        errs.append(f'{arm.get("arm")}/{c}: {f} must be a non-negative number')
                if m == 'correction_free' and r.get('correction_free') not in (0, 1):
                    errs.append(f'{arm.get("arm")}/{c}: correction_free must be 0 or 1')
        tables.append(rows)
    a, c = tables
    for k in sorted(set(a) ^ set(c), key=str):
        errs.append(f'unpaired case {k!r}: present in only one arm')
    for k in sorted(set(a) & set(c), key=str):
        for f in ('speaker', 'prompt', 'input_sha', 'split', 'scoring_version', 'group'):
            if a[k].get(f) != c[k].get(f):
                errs.append(f'case {k!r}: {f} differs between arms')
    return errs


def p95(xs):
    xs = sorted(xs)
    return xs[math.ceil(.95 * len(xs)) - 1]


class Cluster:
    """Per-speaker totals for both arms."""

    def __init__(self):
        self.n = 0
        self.w = [0, 0]
        self.e = [0, 0]
        self.cf = [0, 0]
        self.cr = [0, 0]
        self.ms = [[], []]

    def add(self, i, r):
        self.w[i] += r.get('words') or 0
        self.e[i] += r.get('errors') or 0
        self.cf[i] += r.get('correction_free') or 0
        self.cr[i] += r.get('critical') or 0
        if r.get('ms') is not None:
            self.ms[i].append(r['ms'])


def clusters(base, cand, group=None):
    by = defaultdict(Cluster)
    bc = {r['case']: r for r in cand['rows']}
    for r in base['rows']:
        if group is not None and r.get('group') != group:
            continue
        k = by[r['speaker']]
        k.n += 1
        k.add(0, r)
        k.add(1, bc[r['case']])
    return by


def harm(metric, cl):
    """Positive = candidate worse. Returns None when the metric is undefined."""
    n = sum(c.n for c in cl)
    if metric == 'wer':
        w = [sum(c.w[i] for c in cl) for i in (0, 1)]
        if not w[0] or not w[1]:
            return None
        return 100 * (sum(c.e[1] for c in cl) / w[1] - sum(c.e[0] for c in cl) / w[0])
    if metric == 'correction_free':
        return None if not n else -100 * (sum(c.cf[1] for c in cl) - sum(c.cf[0] for c in cl)) / n
    if metric == 'critical':
        return None if not n else 100 * (sum(c.cr[1] for c in cl) - sum(c.cr[0] for c in cl)) / n
    ms = [[x for c in cl for x in c.ms[i]] for i in (0, 1)]
    if not ms[0] or not ms[1]:
        return None
    f = statistics.median if metric == 'median_ms' else p95
    return f(ms[1]) - f(ms[0])


def decide(lo, hi, margin):
    if hi < 0:
        return 'improved'
    if hi <= margin:
        return 'non_inferior'
    if lo > margin:
        return 'regressed'
    return 'inconclusive'


def estimate(config, metric, by, rng, min_speakers):
    """by: speaker -> Cluster. Returns one metric report."""
    cl = list(by.values())
    speakers = len(cl)
    cases = sum(c.n for c in cl)
    direction, unit = METRICS[metric]
    margin = config['margins'][metric]
    out = dict(metric=metric, unit=unit, direction=f'{direction} is better', margin=margin,
               speakers=speakers, cases=cases)
    if metric == 'wer':
        out.update(words=[sum(c.w[i] for c in cl) for i in (0, 1)],
                   errors=[sum(c.e[i] for c in cl) for i in (0, 1)])
    if metric == 'correction_free':
        out.update(successes=[sum(c.cf[i] for c in cl) for i in (0, 1)])
    if metric == 'critical':
        out.update(events=[sum(c.cr[i] for c in cl) for i in (0, 1)])
    if metric.endswith('_ms'):
        out.update(latency_n=[sum(len(c.ms[i]) for c in cl) for i in (0, 1)])
    point = harm(metric, cl)
    out['harm_point'] = point
    out['ci'] = None
    if point is None:
        out.update(status='inconclusive', reason='metric undefined (no speech, no latency or no cases)')
        return out
    if speakers < min_speakers:
        out.update(status='inconclusive',
                   reason=f'{speakers} independent speakers < required {min_speakers}')
        return out
    draws = []
    for _ in range(config['resamples']):
        pick = [cl[rng.randrange(speakers)] for _ in range(speakers)]
        h = harm(metric, pick)
        if h is not None:
            draws.append(h)
    if len(draws) < config['resamples'] * 0.9:
        out.update(status='inconclusive', reason='metric undefined in too many resamples')
        return out
    draws.sort()
    a = (1 - config['confidence']) / 2
    lo = draws[int(a * (len(draws) - 1))]
    hi = draws[math.ceil((1 - a) * (len(draws) - 1))]
    out['ci'] = [lo, hi]
    out['status'] = decide(lo, hi, margin)
    out['significantly_worse_within_margin'] = bool(out['status'] == 'non_inferior' and lo > 0)
    if metric == 'critical':
        ev = out['events']
        if ev[1] > ev[0]:
            out.update(status='regressed', reason='critical failures increased')
        elif ev == [0, 0]:
            bound = 100 * (1 - (1 - config['confidence']) ** (1 / speakers))
            out['zero_event_upper_bound_pp'] = bound
            out['reason'] = (f'zero events in both arms. This is not zero risk: the upper '
                             f'{100 * config["confidence"]:.0f}% bound for a per-speaker rate is '
                             f'{bound:.1f} pp.')
            out['status'] = 'non_inferior' if bound <= margin else 'inconclusive'
    return out


def compare(config, base, cand):
    errs = validate(config, base, cand)
    if errs:
        return dict(valid=False, errors=errs)
    rng = random.Random(config['seed'])
    by = clusters(base, cand)
    sizes = sorted(c.n for c in by.values())
    result = dict(valid=True, config_sha256=digest(config), seed=config['seed'],
                  confidence=config['confidence'], resamples=config['resamples'],
                  seal=base.get('seal'), cases=sum(sizes), speakers=len(by),
                  takes_per_speaker=[sizes[0], sizes[-1]] if sizes else [0, 0],
                  note='Speakers are clusters. Repeated takes by one speaker are never independent.',
                  metrics=[], subgroups={})
    notes = []
    for m in config['metrics']:
        result['metrics'].append(estimate(config, m, by, rng, config['min_speakers']))
    groups = sorted({r.get('group') for r in base['rows'] if r.get('group') is not None}, key=str)
    for g in groups:
        gby = clusters(base, cand, g)
        result['subgroups'][str(g)] = [estimate(config, m, gby, rng, config['min_subgroup_speakers'])
                                       for m in config['metrics']]
    statuses = [x['status'] for x in result['metrics']]
    sub = [x['status'] for v in result['subgroups'].values() for x in v]
    if 'regressed' in statuses or 'regressed' in sub:
        verdict = 'reject'
        notes.append('at least one metric or adequately sized subgroup regressed')
    elif not statuses or 'inconclusive' in statuses:
        verdict = 'inconclusive'
        notes.append('evidence is inadequate for at least one metric')
    else:
        verdict = 'pass'
        if 'inconclusive' in sub:
            notes.append('some subgroups are too small to judge and are not covered by this pass')
    if verdict == 'pass' and not any(s == 'improved' for s in statuses):
        notes.append('pass means non-inferior within margins, not improved')
    result.update(verdict=verdict, verdict_notes=notes)
    return result


def fmt(x):
    return 'n/a' if x is None else f'{x:.2f}'


def render(res):
    if not res['valid']:
        return 'INVALID COMPARISON\n' + '\n'.join(' - ' + e for e in res['errors'])
    out = [f"Verdict: {res['verdict'].upper()}  (config {res['config_sha256'][:12]}, seed {res['seed']}, "
           f"{res['resamples']} speaker-cluster resamples, {100 * res['confidence']:.0f}% CI)",
           f"{res['cases']} paired cases from {res['speakers']} speakers "
           f"({res['takes_per_speaker'][0]}-{res['takes_per_speaker'][1]} takes each). "
           'Harm is positive when the candidate is worse.']
    out += ['  ' + n for n in res['verdict_notes']]

    def line(x, pre=''):
        ci = 'no CI' if x['ci'] is None else f"[{fmt(x['ci'][0])}, {fmt(x['ci'][1])}]"
        den = ', '.join(f'{k} {v}' for k, v in x.items() if k in
                        ('words', 'errors', 'successes', 'events', 'latency_n'))
        s = (f"{pre}{x['metric']:<16} harm {fmt(x['harm_point'])} {x['unit']} {ci} "
             f"margin {x['margin']}: {x['status']} ({x['speakers']} speakers, {x['cases']} cases; {den})")
        if x.get('reason'):
            s += f"\n{pre}    {x['reason']}"
        return s
    out += [line(x) for x in res['metrics']]
    for g, v in res['subgroups'].items():
        out.append(f'subgroup {g}:')
        out += [line(x, '  ') for x in v]
    return '\n'.join(out)


# ---------- synthetic demo ----------

def synth(speakers=12, takes=5, seed=1, base_rate=.10, cand_rate=.10, cf_base=.7, cf_cand=.7,
          critical_cand=0.0, sizes=None, groups=('clean', 'noisy')):
    rng = random.Random(seed)
    arms = []
    base_rows, cand_rows = [], []
    for s in range(speakers):
        k = sizes[s] if sizes else takes
        for t in range(k):
            case = f'S{s:02d}-{t}'
            words = 10
            common = dict(case=case, speaker=f'S{s:02d}', prompt=f'P{t}', split='confirmation',
                          scoring_version='v1', input_sha=hashlib.sha256(case.encode()).hexdigest(),
                          group=groups[s % len(groups)], words=words)
            u = rng.random()
            e0 = sum(rng.random() < base_rate for _ in range(words))
            e1 = sum(rng.random() < cand_rate for _ in range(words))
            base_rows.append(dict(common, errors=e0, correction_free=int(u < cf_base),
                                  critical=0, ms=300 + rng.random() * 100))
            cand_rows.append(dict(common, errors=e1, correction_free=int(u < cf_cand),
                                  critical=int(rng.random() < critical_cand),
                                  ms=300 + rng.random() * 100))
    for name, rows in (('baseline', base_rows), ('candidate', cand_rows)):
        arms.append(dict(arm=name, seal='seal-demo', denominator='all_started', rows=rows))
    return arms


DEMO_CONFIG = dict(seed=2022, confidence=.95, resamples=1000, min_speakers=8,
                   min_subgroup_speakers=5, split='confirmation', scoring_version='v1',
                   denominator='all_started',
                   metrics=['wer', 'correction_free', 'critical', 'median_ms', 'p95_ms'],
                   margins=dict(wer=2.0, correction_free=5.0, critical=20.0, median_ms=50, p95_ms=100))


def demo():
    cases = []
    base, cand = synth(speakers=30, takes=10, seed=3)
    cand['rows'] = json.loads(json.dumps(base['rows']))
    cand['arm'] = 'candidate'
    cases.append(('A/A identical', compare(DEMO_CONFIG, base, cand), 'pass'))
    base, cand = synth(speakers=30, takes=10, seed=3, cand_rate=.30, cf_cand=.4)
    cases.append(('planted regression (30% word errors vs 10%)', compare(DEMO_CONFIG, base, cand), 'reject'))
    base, cand = synth(speakers=30, takes=10, seed=3, base_rate=.30, cand_rate=.08, cf_base=.4, cf_cand=.8)
    cases.append(('planted improvement', compare(DEMO_CONFIG, base, cand), 'pass'))
    base, cand = synth(speakers=3, takes=10, seed=3)
    cases.append(('three speakers only', compare(DEMO_CONFIG, base, cand), 'inconclusive'))
    bad = dict(cand, rows=cand['rows'][:-1])
    cases.append(('missing pair', compare(DEMO_CONFIG, base, bad), 'invalid'))
    return cases


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    sub = ap.add_subparsers(dest='cmd', required=True)
    sub.add_parser('demo')
    p = sub.add_parser('freeze')
    p.add_argument('config')
    p.add_argument('lock')
    p = sub.add_parser('compare')
    for n in ('config', 'lock', 'baseline', 'candidate'):
        p.add_argument(n)
    p.add_argument('--json')
    a = ap.parse_args(argv)
    load = lambda f: json.loads(Path(f).read_text('utf-8-sig'))  # noqa: E731
    if a.cmd == 'freeze':
        Path(a.lock).write_text(json.dumps(freeze(load(a.config)), indent=1), 'utf-8')
        print('frozen', a.lock)
        return 0
    if a.cmd == 'demo':
        bad = 0
        for name, res, want in demo():
            got = res['verdict'] if res['valid'] else 'invalid'
            print(f'=== {name}: expected {want}, got {got}')
            print(render(res))
            bad += got != want
        out = Path(__file__).resolve().parents[2] / '.local' / 'compare-demo'
        out.mkdir(parents=True, exist_ok=True)
        (out / 'demo.json').write_text(json.dumps([r for _, r, _ in demo()], indent=1), 'utf-8')
        print('demo expectations ' + ('FAILED' if bad else 'met'), '; json in', out)
        return 1 if bad else 0
    config = load(a.config)
    check_lock(config, load(a.lock))
    res = compare(config, load(a.baseline), load(a.candidate))
    print(render(res))
    if a.json:
        Path(a.json).write_text(json.dumps(res, indent=1), 'utf-8')
    return 0 if res['valid'] and res['verdict'] == 'pass' else 2 if not res['valid'] else 3


if __name__ == '__main__':
    sys.exit(main())
