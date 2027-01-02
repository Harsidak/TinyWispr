"""Kaggle training cell. Runs with both private input mounts and internet off."""
import hashlib
import io
import json
import math
import random
import sys
import tempfile
import zipfile
from pathlib import Path

import soundfile as sf
import torch
from safetensors.torch import load_file, save_file
from torch import nn
from torch.nn import functional as F

SEED=316
random.seed(SEED)
torch.manual_seed(SEED)
torch.set_num_threads(2)
device=torch.device("cuda" if torch.cuda.is_available() else "cpu")
print(torch.__version__,device,flush=True)
inputs=Path("/kaggle/input")
work=Path("/kaggle/working")


def one(name):
    matches=list(inputs.rglob(name))
    if len(matches)!=1:
        raise ValueError((name,len(matches)))
    return matches[0]


def sha(data):
    return hashlib.sha256(data).hexdigest()


source=one("tinyasr-source.json")
assert sha(source.read_bytes())=="8c6158449c7b00428df375b90baa855e04fd42ff8b647b5b34ddb1481eb0b8ed"
meta=json.loads(source.read_text())
index=one("speech-index.json")
assert sha(index.read_bytes())=="13f53713cc4e98c774a8bfc40074fb805e55b1a3b1ea1e32f0c057c46b1d0347"
examples=json.loads(index.read_text())["records"]
train=[e for e in examples if e["split"]=="train"]
dev=[e for e in examples if e["split"]=="dev"]
assert len(train)==96 and len(dev)==24
for field in ("speaker","text","sha","id"):
    assert not {r[field] for r in train}.intersection(r[field] for r in dev)
tmp=tempfile.TemporaryDirectory()
lib=Path(tmp.name)
for key,expected in meta["files"].items():
    p=source.parent/key.replace("/","__")
    assert sha(p.read_bytes())==expected,key
    if key.endswith("model.safetensors"):
        weights=p
    if "zipformer_v9a/" in key:
        # Modified for this frozen forward-only probe. Use upstream reference
        # Swoosh arithmetic instead of k2 extensions. No gradients in encoder.
        code=p.read_text().replace("from icefall.utils import torch_autocast",
                                   "from torch.cuda.amp import autocast as torch_autocast")
        code=code.replace("import k2\n","").replace("k2.swoosh_l_forward(x)","SwooshLForward(x)").replace(
            "k2.swoosh_r_forward(x)","SwooshRForward(x)")
        (lib/p.name.split("__")[-1]).write_text(code)
sys.path.insert(0,str(lib))
from subsampling import Conv2dSubsampling
from zipformer import Zipformer2

state=load_file(str(weights))
embed=Conv2dSubsampling(in_channels=80,out_channels=192,dropout=0.)
encoder=Zipformer2(output_downsampling_factor=2,downsampling_factor=(1,2,4,8,4,2),
    num_encoder_layers=(2,2,3,3,3,2),encoder_dim=(192,256,384,512,384,256),
    encoder_unmasked_dim=(192,192,256,256,256,192),query_head_dim=32,
    pos_head_dim=4,value_head_dim=12,pos_dim=48,num_heads=(4,4,4,8,4,4),
    feedforward_dim=(512,768,1024,1536,1024,768),cnn_module_kernel=(31,31,15,15,15,31),
    causal=True,chunk_size=(16,),left_context_frames=(128,))
for module,prefix in ((embed,"encoder_embed."),(encoder,"encoder.")):
    part={k[len(prefix):]:v for k,v in state.items() if k.startswith(prefix)}
    module.load_state_dict(part,strict=True)
    module.eval().requires_grad_(False).to(device)
english=state["lang_embed.weight"][0].to(device)
del state
print("Loaded frozen English encoder",flush=True)

# Kaldi-style 80-bin features. This diagnostic does not certify runtime parity.
def fbank(wave):
    frames=wave.unfold(0,400,160)
    frames=frames-frames.mean(1,keepdim=True)
    frames=frames-.97*torch.cat([frames[:,:1],frames[:,:-1]],1)
    power=torch.fft.rfft(frames*torch.hann_window(400,periodic=False).pow(.85),n=512).abs().square()
    mel=1127*torch.log1p(torch.arange(257)*16000/512/700)
    edges=torch.linspace(1127*math.log1p(20/700),1127*math.log1p(7600/700),82)
    bank=(1-(mel[:,None]-edges[1:-1]).abs()/(edges[1]-edges[0])).clamp_min(0)
    return (power@bank).clamp_min(1.1921e-7).log()


alphabet="_ ABCDEFGHIJKLMNOPQRSTUVWXYZ'"
features={}
with zipfile.ZipFile(one("speech.pack")) as z, torch.no_grad():
    for i,e in enumerate(examples):
        blob=z.read(e["id"]+".flac")
        assert sha(blob)==e["sha"]
        wav,sr=sf.read(io.BytesIO(blob),dtype="float32")
        assert sr==16000 and wav.shape==(e["frames"],)
        x=fbank(torch.from_numpy(wav)).to(device)[None]
        x,n=embed(x,torch.tensor([x.shape[1]],device=device))
        mask=torch.arange(x.shape[1],device=device)[None]>=n[:,None]
        x,n=encoder((x+english).transpose(0,1),n,mask)
        x=x[:int(n.item()),0]
        y=torch.tensor([alphabet.index(ch) for ch in e["text"]],device=device)
        if len(x)<len(y)+int((y[1:]==y[:-1]).sum()):
            raise ValueError("Insufficient CTC frames "+e["id"])
        features[e["id"]]=(x,y)
        if (i+1)%30==0:
            print("Encoded",i+1,flush=True)


def distance(a,b):
    prev=list(range(len(b)+1))
    for i,x in enumerate(a):
        cur=[i+1]
        for j,y in enumerate(b):
            cur.append(min(cur[-1]+1,prev[j+1]+1,prev[j]+int(x!=y)))
        prev=cur
    return prev[-1]


head=nn.Sequential(nn.LayerNorm(512),nn.Linear(512,len(alphabet))).to(device)
opt=torch.optim.AdamW(head.parameters(),lr=.003)


def batch(items):
    xs,ys=zip(*(features[r["id"]] for r in items))
    lengths=torch.tensor(list(map(len,xs)))
    target_lengths=torch.tensor(list(map(len,ys)))
    logits=head(nn.utils.rnn.pad_sequence(xs)).log_softmax(2)
    loss=F.ctc_loss(logits,torch.cat(ys),lengths,target_lengths,blank=0)
    if not torch.isfinite(loss):
        raise ValueError("Non-finite loss")
    return loss,logits,lengths


@torch.no_grad()
def evaluate():
    loss,p,n=batch(dev)
    errors=words=edits=chars=0
    for i,e in enumerate(dev):
        ids=p[:n[i],i].argmax(-1).unique_consecutive().tolist()
        pred="".join(alphabet[j] for j in ids if j).strip()
        ref=e["text"]
        errors+=distance(ref.split(),pred.split())
        words+=len(ref.split())
        edits+=distance(ref,pred)
        chars+=len(ref)
    return dict(loss=loss.item(),word_errors=errors,words=words,wer=errors/words,cer=edits/chars)


initial=evaluate()
print("Initial",initial,flush=True)
for epoch in range(30):
    random.shuffle(train)
    for i in range(0,len(train),8):
        opt.zero_grad()
        loss,_,_=batch(train[i:i+8])
        loss.backward()
        torch.nn.utils.clip_grad_norm_(head.parameters(),5.)
        opt.step()
    if (epoch+1)%10==0:
        print(epoch+1,"train batch loss",loss.item(),flush=True)
final=evaluate()
print("Final",final,flush=True)
report=dict(initial=initial,final=final,seed=SEED,epochs=30,train=len(train),dev=len(dev),
            device=str(device),torch=str(torch.__version__),encoder=meta["source"],
            alphabet=alphabet,parameters=sum(x.numel() for x in head.parameters()),
            scope="Character CTC probe only. No TDT update or production WER comparison.")
(work/"probe.json").write_text(json.dumps(report,indent=2))
save_file(head.cpu().state_dict(),str(work/"diagnostic-head.safetensors"))
