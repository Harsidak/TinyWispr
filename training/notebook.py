"""Generate a private offline Kaggle notebook from a reviewed source file."""
import argparse
import json
import re
from pathlib import Path

parser=argparse.ArgumentParser()
parser.add_argument("owner")
parser.add_argument("--out",type=Path,default=Path(".local/kaggle/notebook"))
parser.add_argument("--tdt",action="store_true")
args=parser.parse_args()
assert re.fullmatch("[a-zA-Z0-9_-]+",args.owner)
code=Path(__file__).with_name("probe.py").read_text(encoding="utf-8")
if args.tdt:
    code=code.split("head=nn.Sequential")[0]+"\n"+Path(__file__).with_name("calibrate.py").read_text(encoding="utf-8")
compile(code,"probe.py","exec")
args.out.mkdir(parents=True,exist_ok=True)
book=dict(nbformat=4,nbformat_minor=4,metadata={"kernelspec":dict(name="python3",language="python",display_name="Python 3")},
          cells=[dict(cell_type="code",execution_count=None,metadata={},outputs=[],source=code.splitlines(True))])
metadata=dict(id=args.owner+"/tinywispr-frozen-encoder-probe",title="TinyWispr Frozen Encoder Probe",
              code_file="probe.ipynb",language="python",kernel_type="notebook",
              is_private=True,enable_gpu=False,enable_internet=False,
              dataset_sources=[args.owner+"/tinywispr-"+part+"-pilot" for part in ("zipformer-english","mini-librispeech")])
if args.tdt:
    metadata.update(id=args.owner+"/tinywispr-tdt-calibration",title="TinyWispr TDT Calibration")
for name,item in (("probe.ipynb",book),("kernel-metadata.json",metadata)):
    (args.out/name).write_text(json.dumps(item,indent=1),encoding="utf8")
