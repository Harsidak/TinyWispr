"""Windows paired microphone trial. No WAV or transcript files."""
import argparse
import ctypes as c
import json
import queue
import threading
import tkinter as tk
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
from pathlib import Path

import bench as b
from dashboard import table

BANK = b.HERE.parent / 'replay/speech.template.json'
LINES = json.loads(BANK.read_text('utf-8-sig'))
NAMES = {w for line in LINES for w in line.get('names', [])}
REV = b.sha(BANK.read_bytes() + Path(__file__).read_bytes() + Path(b.__file__).read_bytes())
GROUPS = dict(normal='Everyday', fast='Speak quickly', whisper='Whisper',
              technical='Difficult words', names='Hindi and Punjabi names', literal='Read literally')
MM = c.windll.winmm
UINT = c.c_uint32


class Format(c.Structure):
    _pack_ = 1
    _fields_ = [('tag', c.c_ushort), ('channels', c.c_ushort), ('rate', UINT),
                ('bps', UINT), ('align', c.c_ushort), ('bits', c.c_ushort), ('extra', c.c_ushort)]


class Header(c.Structure):
    _fields_ = [('data', c.c_void_p), ('size', UINT), ('used', UINT), ('user', c.c_size_t),
                ('flags', UINT), ('loops', UINT), ('next', c.c_void_p), ('reserved', c.c_size_t)]


def check(code):
    if code:
        raise RuntimeError(f'Microphone error {code}. Check the Windows default input and permissions.')


class Mic:
    def __init__(self):
        self.h = c.c_void_p()
        self.buf = c.create_string_buffer(32000 * 20)
        self.header = Header(c.addressof(self.buf), len(self.buf))
        self.args = self.h, c.byref(self.header), c.sizeof(Header)
        fmt = Format(1, 1, 16000, 32000, 2, 16, 0)
        check(MM.waveInOpen(c.byref(self.h), -1, c.byref(fmt), 0, 0, 0))
        try:
            check(MM.waveInPrepareHeader(*self.args))
            check(MM.waveInAddBuffer(*self.args))
            check(MM.waveInStart(self.h))
        except Exception:
            self.stop()
            raise

    def stop(self):
        code = MM.waveInReset(self.h)
        MM.waveInUnprepareHeader(*self.args)
        MM.waveInClose(self.h)
        check(code)
        if self.header.used >= len(self.buf):
            raise RuntimeError('20 second limit reached. Try a shorter take.')
        return self.buf.raw[:self.header.used]


def validate(rows):
    if len(rows) > len(LINES):
        raise ValueError('Unexpected scores')
    for ref, row in zip(LINES, rows):
        if row['id'] != ref['id'] or row['revision'] != REV or set(row['scores']) != set(b.MODES):
            raise ValueError('Different prompt or runner version. Use a new directory.')


def render(rows, base):
    validate(rows)
    source = base.read_text('utf-8-sig')
    if '<main>' not in source or 'id="paired"' in source:
        raise ValueError('Choose a dashboard without an existing paired panel')
    parts = [f'<section id="paired"><div class="line"><h1>Your microphone</h1>'
             f'<span class="chip">{len(rows)} / {len(LINES)} accepted · local only</span></div>'
             '<p>One shared recording per line. F8 release to text displayed in this trial, including microphone shutdown, '
             'processing and queueing. No editor paste. TinyASR and direct Gemma run concurrently. '
             'Hybrid reuses TinyASR and waits for direct Gemma on one GPU worker.</p>']
    if rows:
        summary = []
        for mode in b.MODES:
            samples = [r['scores'][mode] for r in rows]
            s = b.summarize(samples)
            summary.append([mode, f"{s['errors']} / {s['words']}", f"{s['wer']:.2f}%",
                            f"{s['exact']} / {len(rows)}", f"{s['missed']} / {s['names']}", s['extra'],
                            f"{s['median']:.0f} ms", f"{s['p95']:.0f} ms", f"{s['cpu_ms']:.0f} ms",
                            sum(x['truncated'] for x in samples)])
        parts.append(table(['Pipeline','Edits','WER','Exact','Missed names','Extra names','Median','p95','CPU / line','Cut off'], summary))
        parts.append('<h2>Accuracy and release delay by speaking style</h2>')
        groups = []
        for key, label in GROUPS.items():
            subset = [x for x in rows if x['group'] == key]
            if subset:
                stats = [b.summarize([x['scores'][m] for x in subset]) for m in b.MODES]
                groups.append([label, len(subset), *[f"{x['wer']:.1f}% · {x['median']:.0f} ms" for x in stats]])
        parts.append(table(['Style','Lines',*b.MODES], groups))
        parts.append('<h2>Shared worker memory</h2>')
        parts.append(table(['Worker','Peak sampled private','Peak sampled resident'],
                           [[name, *[f"{max(r['memory'][name][i] for r in rows):.0f} MiB" for i in (0,1)]]
                            for name in ('TinyASR','Gemma')]))
        gpu = [x['gpu'] for x in rows if x['gpu'] is not None]
        parts.append('<p>Peak sampled device-wide GPU memory increase over startup: ' +
                     (f'{max(gpu):.0f} MiB' if gpu else 'unavailable') +
                     '. Hybrid uses both workers. CPU time includes TinyASR plus the edit call for hybrid. '
                     'Standalone resource measurements appear in the synthetic comparison below.</p>')
        parts.append('<details><summary>Inspect accepted prompts and release times</summary>' +
                     table(['Prompt',*b.MODES], [[r['id'], *[f"{s['errors']} edits · {s['ms']:.0f} ms"
                         for s in [r['scores'][m] for m in b.MODES]]] for r in rows]) + '</details>')
    return source.replace('<main>', '<main>'+''.join(parts)+'</section>', 1)


def save(path, text):
    temp = path.with_suffix(path.suffix + '.tmp')
    temp.write_text(text, encoding='utf8')
    temp.replace(path)


class Workers:
    def __init__(self, args, stack):
        self.gpu = b.GPU()
        self.idle = self.gpu.used()
        self.tiny = b.Tiny(args, stack)
        self.gemma = b.Gemma(args, stack, True)
        self.pool = stack.enter_context(ThreadPoolExecutor(2))
        self.compare(b.as_wav(bytes(32000)), lambda *a: None)

    def compare(self, wav, emit):
        def timed(worker, fn):
            before = b.process_stats(worker.p)[0]
            value = fn()
            cpu, resident, private, _ = b.process_stats(worker.p)
            return value, cpu-before, [private, resident]

        def tiny():
            res, cpu, ram = timed(self.tiny, lambda: self.tiny.infer(wav))
            emit('TinyASR', res['text'], cpu, False)
            return res['raw'], cpu, ram

        def direct():
            text, cpu, ram = timed(self.gemma, lambda: self.gemma.infer(wav=wav))
            emit('Gemma', text, cpu, self.gemma.truncated)
            return ram

        a = self.pool.submit(tiny)
        g = self.pool.submit(direct)
        raw, cpu, tr = a.result()
        gr = g.result()
        if raw.strip():
            text, extra, er = timed(self.gemma, lambda: self.gemma.infer(transcript=raw))
            emit('Hybrid', text, cpu+extra, self.gemma.truncated)
            gr = list(map(max, gr, er))
        else:
            emit('Hybrid', '', cpu, False)
        used = self.gpu.used()
        delta = used-self.idle if used is not None and self.idle is not None else None
        return {'TinyASR':tr, 'Gemma':gr}, delta


class Trial:
    def __init__(self, root, args, stack):
        self.root, self.args = root, args
        self.events = queue.Queue()
        self.state = 'loading'
        self.mic = None
        self.path = args.directory / 'scores.json'
        self.out = args.directory / 'dashboard.html'
        self.rows = json.loads(self.path.read_text('utf8')) if self.path.exists() else []
        validate(self.rows)
        root.title('TinyWispr   /   Paired voice test')
        root.geometry('900x670')
        root.configure(bg='#122439')
        def label(size, color, bold=False):
            w = tk.Label(root, font=('Segoe UI',size,'bold' if bold else 'normal'),
                         fg=color, bg='#122439', anchor='w', justify='left', wraplength=810)
            w.pack(fill='x',padx=34,pady=6)
            return w
        self.top = label(14,'#68e1cd',True)
        self.prompt = label(24,'white',True)
        self.note = label(14,'#ffdb95')
        self.results = {m:label(13,'#d6e5fa') for m in b.MODES}
        self.tip = label(11,'#a8c5df')
        self.tip.config(text='Windows default microphone   /   Esc cancels a take   /   Close to pause   /   No audio saved')
        self.note.config(text='Loading both engines locally. Please wait…')
        self.top.config(text='TINYWISPR     /     LIVE COMPARISON')
        self.display()
        root.bind('<KeyPress-F8>', self.start)
        root.bind('<KeyRelease-F8>', self.stop)
        root.bind('<Return>', self.accept)
        root.bind('<Escape>', self.cancel)
        root.bind('<FocusOut>', self.blur)
        root.protocol('WM_DELETE_WINDOW',self.close)
        root.after(15,self.poll)
        if len(self.rows)==len(LINES):
            self.finish()
        else:
            self.work(lambda: ('ready', Workers(args,stack)))

    def work(self, fn):
        def task():
            try:
                self.events.put(fn())
            except Exception as e:
                self.events.put(('failed', type(e).__name__))
        threading.Thread(target=task,daemon=True).start()

    def display(self):
        save(self.out,render(self.rows,self.args.base))

    def ready(self):
        self.state = 'ready'
        self.ref = LINES[len(self.rows)]
        self.top.config(text=f"{len(self.rows)+1:02}  /  {len(LINES)}     ·     {GROUPS[self.ref['group']].upper()}")
        self.prompt.config(text=self.ref['spoken'])
        self.note.config(text='Hold F8, read this line, then release.')
        for m, label in self.results.items():
            label.config(text=m+'    —')

    def start(self, event):
        if self.state not in ('ready','review'):
            return
        self.ready()
        try:
            self.mic = Mic()
        except Exception as e:
            self.note.config(text=str(e))
            return
        self.state = 'listening'
        self.note.config(text='Listening…   Release F8 when finished.')
        mic = self.mic
        self.root.after(20000,lambda: self.cancel() if self.mic is mic else None)

    def cancel(self, event=None):
        if self.state == 'listening':
            try:
                self.mic.stop()
            except RuntimeError:
                pass
            self.mic = None
            self.ready()

    def blur(self,event):
        if event.widget is self.root:
            self.cancel()

    def stop(self,event):
        if self.state != 'listening':
            return
        lag = (c.windll.kernel32.GetTickCount() - event.time) & 0xffffffff
        self.release = b.CLOCK()-(lag/1000 if lag<20000 else 0)
        self.state = 'busy'
        mic,self.mic = self.mic,None
        try:
            pcm = mic.stop()
            if len(pcm)<6400 or not any(pcm):
                raise RuntimeError('No usable capture. Check input and try F8 again.')
        except RuntimeError as e:
            self.ready()
            self.note.config(text=str(e))
            return
        self.note.config(text='Comparing the same take on all three pipelines…')
        self.duration = len(pcm)/32
        self.take = dict(id=self.ref['id'],group=self.ref['group'],revision=REV,scores={})
        def compare():
            def emit(*values):
                self.events.put(('text',*values))
            return ('done',*self.workers.compare(b.as_wav(pcm),emit))
        self.work(compare)

    def poll(self):
        while not self.events.empty():
            kind,*args = self.events.get()
            if kind=='ready':
                self.workers = args[0]
                self.ready()
            elif kind=='text':
                mode,text,cpu,cut=args
                self.results[mode].config(text=f"{mode}    {text[:145] or '[empty]'}")
                self.root.update_idletasks()
                elapsed = (b.CLOCK()-self.release)*1000
                score = b.grade(self.ref['expected'],text,NAMES)
                score.update(duration_ms=self.duration,ms=elapsed,cpu_ms=cpu,truncated=cut)
                self.take['scores'][mode]=score
            elif kind=='done':
                self.take.update(memory=args[0],gpu=args[1])
                self.state='review'
                self.note.config(text='Read the right line and style? Enter saves even recognition mistakes. F8 retries a misread.')
            elif kind=='failed':
                self.state='error'
                self.note.config(text=f'Worker failed ({args[0]}). Close and reopen to resume. This take was not saved.')
        self.root.after(8,self.poll)

    def accept(self,event):
        if self.state!='review':
            return
        rows=self.rows+[self.take]
        try:
            validate(rows)
            save(self.path,json.dumps(rows,indent=2))
        except (OSError,ValueError):
            self.note.config(text='Could not save. Check disk space and press Enter to retry.')
            return
        self.rows=rows
        self.state='saved'
        if len(rows)==len(LINES):
            self.finish()
        else:
            self.ready()
            self.display()

    def finish(self):
        self.state='complete'
        self.display()
        self.top.config(text='60 / 60    ·    COMPLETE')
        self.prompt.config(text='All scores saved.')
        self.note.config(text='Close this window to free the models. Your local dashboard is ready.')
        for label in self.results.values():
            label.config(text='')
        b.os.startfile(str(self.out))

    def close(self):
        if self.state in ('loading','busy'):
            self.note.config(text='Finishing the current operation before closing…')
            self.root.after(250,self.close)
            return
        self.cancel()
        self.root.destroy()


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('--kit',type=Path,default=b.ROOT/'.local/bench-kit')
    parser.add_argument('--models',type=Path,required=True)
    parser.add_argument('--base',type=Path,default=b.ROOT/'.local/benchmarks/dashboard.html')
    parser.add_argument('--directory',type=Path,default=b.ROOT/'.local/live-paired')
    parser.add_argument('--layers',type=int,default=99)
    options=parser.parse_args()
    options.directory.mkdir(exist_ok=True,parents=True)
    with ExitStack() as stack:
        window=tk.Tk()
        Trial(window,options,stack)
        window.mainloop()

