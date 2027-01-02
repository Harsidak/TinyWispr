"""Scripted smoke test of the Tk runner (#21). Skipped without a display.
It drives only the runner's own widgets. A human Windows pass is still required.
"""
import sys
import tempfile
import time
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import tasks as t  # noqa: E402

try:
    import tkinter as tk
    _r = tk.Tk()
    _r.destroy()
    HAVE_TK = True
except Exception:  # pragma: no cover
    HAVE_TK = False


@unittest.skipUnless(HAVE_TK, 'no display')
class Runner(unittest.TestCase):
    def test_scripted_session_records_first_insertion_and_outcomes(self):
        plan = [dict(participant='P', task='T4', condition='dictation', order=1),
                dict(participant='P', task='T4', condition='typing', order=2),
                dict(participant='P', task='T1', condition='dictation', order=1)]
        tasks = t.DEMO_TASKS

        def drive(root):
            kids = root.winfo_children()
            text = next(k for k in kids if isinstance(k, tk.Text))
            bar = next(k for k in kids if isinstance(k, tk.Frame))
            start, done, gave_up, failed = bar.winfo_children()

            def pump(ms):
                end = time.monotonic() + ms / 1000
                while time.monotonic() < end:
                    root.update()
                    time.sleep(0.01)
            start.invoke()
            text.insert('1.0', 'Send the report to Mira by Monday.')   # stands in for a paste
            pump(1000)
            text.delete('1.0', 'end')
            text.insert('1.0', 'Send the report to Meera by Monday.')  # manual correction
            done.invoke()
            start.invoke()
            text.insert('1.0', 'Send the report to Meera by Monday.')
            done.invoke()
            start.invoke()
            failed.invoke()
            root.destroy()

        with tempfile.TemporaryDirectory() as d, \
                mock.patch('tkinter.messagebox.askyesno', return_value=True), \
                mock.patch('tkinter.Tk.mainloop', lambda self: drive(self)), \
                mock.patch.object(t, 'write_json', lambda p, data, local=True:
                                  Path(p).write_text(t.json.dumps(data))):
            out = Path(d) / 's.json'
            t.run_gui(tasks, out, 'P', 'E1', plan)
            s = t.read_json(out)
        a = s['attempts']
        self.assertEqual([x['outcome'] for x in a], ['completed', 'completed', 'insert_failed'])
        self.assertEqual(a[0]['first_text'], 'Send the report to Mira by Monday.')
        self.assertEqual(a[0]['final_text'], 'Send the report to Meera by Monday.')
        self.assertLess(a[0]['t_start'], a[0]['t_first_insert'])
        self.assertLess(a[0]['t_first_insert'], a[0]['t_end'])
        self.assertEqual(a[1]['condition'], 'typing')
        self.assertIsNone(a[1]['first_text'])
        self.assertIsNone(a[2]['first_text'])
        self.assertEqual(t.validate(dict(s, attempts=a[:2]), tasks, require_pairs=True), [])


if __name__ == '__main__':
    unittest.main()
