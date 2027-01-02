"""Embed a complete local benchmark in a standalone TinyWispr dashboard."""
import argparse
import html
import json
from statistics import median
from pathlib import Path

HERE = Path(__file__).resolve().parent
LABELS = {'TinyASR':'TinyASR + rules','Gemma':'Gemma 4 E2B · audio','Hybrid':'TinyASR → Gemma text'}


def cell(value, tag='td'):
    return f'<{tag}>{html.escape(str(value))}</{tag}>'


def table(head, rows):
    heading=''.join(cell(v,'th') for v in head)
    body=''.join('<tr>'+''.join(map(cell,row))+'</tr>' for row in rows)
    return f'<div style="overflow:auto"><table><thead><tr>{heading}</tr></thead><tbody>{body}</tbody></table></div>'


def pct(a,b):
    return f'{100*a/b:.1f}%' if b else '—'


def panel(data, repeats=()):
    runs=data['runs']
    if not data['complete'] or data['smoke'] or len(runs)!=3:
        raise ValueError('Three completed, full runs required')
    by_mode={r['summary']['mode']:r for r in runs}
    baseline=by_mode['TinyASR']['cases']
    def signature(cases):
        return [(c['id'],c['group'],c['clip'],c['words']) for c in cases]
    if len(baseline)!=61 or len(set(c['clip'] for c in baseline))!=61:
        raise ValueError('Invalid or duplicate audio')
    scores=[]
    for mode in LABELS:
        r=by_mode[mode]
        if signature(r['cases'])!=signature(baseline):
            raise ValueError('Different cases or audio')
        scores.append(r['summary'])
    parts=['<section id="models"><div class="line"><h1>Model comparison</h1>'
           '<span class="chip">Offline · matched audio</span></div>'
           '<p>60 synthetic speech clips + 1 silence control per system. Same waveform hashes and order for every run. '
           'Two Windows voices. No personal recordings.</p>']
    if repeats:
        passes=[data,*repeats]
        keys=('corpus_sha256','runner_sha256','tiny_exe_sha256','runtime_sha256','models','layers','voices')
        for other in repeats:
            panel(other)
            if any(other[k]!=data[k] for k in keys) or signature(other['runs'][0]['cases'])!=signature(baseline):
                raise ValueError('Incompatible benchmark inputs')
        parts.append(f'<p>{len(passes)} passes. Quality and case details use pass 1. Times and RTF are medians of pass statistics. Memory shows the largest sample across passes.</p>')
        rows=[]
        for i,item in enumerate(passes,1):
            for j,r in enumerate(item['runs'],1):
                x=r['summary']
                rows.append([i,j,x['mode'],x['errors'],x['missed'],x['extra'],x['exact'],
                             f"{x['median']:.0f} ms",f"{x['p95']:.0f} ms"])
        parts.append('<details><summary>Run order and variability</summary>'+
                     table(['Pass','Order','Pipeline','Edits','Missed names','Extra names','Exact','Median','p95'],rows)+'</details>')
        scores=[s.copy() for s in scores]
        for score in scores:
            samples=[r['summary'] for item in passes for r in item['runs'] if r['summary']['mode']==score['mode']]
            for key in ('median','p95','load_ms','cpu_ms','rtf','peak_private_mib','peak_working_mib','gpu_delta_mib'):
                values=[x[key] for x in samples if x[key] is not None]
                if values:
                    score[key]=(max if key.endswith('_mib') else median)(values)
    cards=[]
    for title,key,unit,prec in [('Lowest word error','wer','%',2),('Fastest median','median',' ms',0),
                                ('Lowest p95','p95',' ms',0),('Least private RAM','peak_private_mib',' MiB',0)]:
        best=min(scores,key=lambda s:s[key])
        winners=[s['mode'] for s in scores if s[key]==best[key]]
        cards.append(f"<article><small>{title}</small><strong>{best[key]:.{prec}f}{unit}</strong><small>{' / '.join(winners)}</small></article>")
    parts.append('<div class="cards" style="margin:18px 0">'+''.join(cards)+'</div>')
    parts.append('<h2>Transcription quality</h2>')
    parts.append(table(['Pipeline','Word errors','WER','Exact lines','Names correct','Extra names','Words on silence','Truncated'],
        [[LABELS[s['mode']],f"{s['errors']} / {s['words']}",f"{s['wer']:.2f}%",f"{s['exact']} / {s['n']}",
          f"{s['names']-s['missed']} / {s['names']}",s['extra'],s['silence_words'],s['truncated']] for s in scores]))
    parts.append('<h2 style="margin-top:18px">Time and worker resources</h2>')
    parts.append(table(['Pipeline','Median','p95','Load','CPU / clip','Private RAM','Resident RAM','GPU Δ¹','RTF'],
        [[LABELS[s['mode']],f"{s['median']:.0f} ms",f"{s['p95']:.0f} ms",f"{s['load_ms']/1000:.2f} s",
          f"{s['cpu_ms']:.0f} ms",f"{s['peak_private_mib']:.0f} MiB",f"{s['peak_working_mib']:.0f} MiB",
          '—' if s['gpu_delta_mib'] is None else f"{s['gpu_delta_mib']:+.0f} MiB",f"{s['rtf']:.2f}"] for s in scores]))
    parts.append('<p>Warm whole-clip time includes local transport, inference and cleanup. Live release-to-editor timing is separate. '
                 'RTF is processing time divided by audio duration. RAM is the largest sample across worker processes after each call. '
                 '¹ GPU memory change is device-wide relative to pre-load usage and includes other activity.</p>')
    parts.append('<h2 style="margin-top:18px">Word error rate by condition</h2>')
    groups=['normal','fast','attenuated','technical','names','literal']
    parts.append(table(['Condition','Words',*LABELS],[[g if g!='attenuated' else 'Reduced volume (−24 dB)',
          scores[0]['groups'][g]['words'],*[f"{s['groups'][g]['wer']:.1f}%" for s in scores]] for g in groups]))
    parts.append('<p>Lower is better for errors and delays. Exact lines include case and punctuation. The attenuated samples are not human whispers. '
                 'This synthetic test cannot predict accent or microphone performance. Text-only refinement gets the raw TinyASR transcript, never the reference.</p>')
    parts.append('<details><summary>Inspect the matched cases</summary>')
    rows=[]
    for group in zip(*(by_mode[m]['cases'] for m in LABELS)):
        rows.append([group[0]['id'],group[0]['clip'][:12],*[f"{r['errors']} edits · {r['ms']:.0f} ms" for r in group]])
    parts.append(table(['ID','WAV SHA-256',*LABELS],rows))
    parts.append('</details><small>Corpus '+html.escape(data['corpus_sha256'][:16])+
                 ' · Gemma 4 E2B IT Q4_0 · BF16 projector for audio · llama.cpp Vulkan</small></section>')
    return ''.join(parts)


def build(report, base, output, repeats=()):
    template=base.read_text(encoding='utf-8-sig')
    if '<main>' not in template or 'id="models"' in template:
        raise ValueError('Expected original dashboard')
    data=json.loads(report.read_text(encoding='utf-8-sig'))
    more=[json.loads(p.read_text(encoding='utf-8-sig')) for p in repeats]
    result=template.replace('<main>','<main>'+panel(data,more),1)
    output.write_text(result,encoding='utf-8')


if __name__=='__main__':
    parser=argparse.ArgumentParser()
    parser.add_argument('report',type=Path)
    parser.add_argument('--base',type=Path,default=HERE.parent/'dashboard/index.html')
    parser.add_argument('--output',type=Path)
    parser.add_argument('--repeat',type=Path,action='append',default=[])
    args=parser.parse_args()
    inputs=[args.report,*args.repeat]
    if len(set(p.resolve() for p in inputs))!=len(inputs):
        parser.error('Each pass requires a different report')
    build(args.report,args.base,args.output or args.report.with_name('dashboard.html'),args.repeat)
