"""Append to the verified frozen-feature cell. Experimental one-parameter TDT calibration."""
import numpy as np
import os

os.environ.update(V5_LANGS="en,ru,uk", V5_TOK_SIZE="1024", V5_BPE_DROPOUT="0")
for key in meta["files"]:
    if "/tokenizer/" in key or key.endswith("/v5tok.py"):
        target=lib/key.split("/tokenizer/")[-1] if "/tokenizer/" in key else lib/"v5tok.py"
        target.parent.mkdir(exist_ok=True,parents=True)
        target.write_bytes((source.parent/key.replace("/","__")).read_bytes())
from v5tok import Tokenizer

tok=Tokenizer(str(lib))
assert tok.range("en")== (32,1056)
state=load_file(str(weights))
lstm=nn.LSTM(512,512,batch_first=True).eval()
lstm.load_state_dict({k[13:]:v for k,v in state.items() if k.startswith("decoder.lstm.")},strict=True)
lstm.requires_grad_(False)


def project(x,layer):
    return F.linear(x,state[layer+".weight"],state.get(layer+".bias"))


def decoder(labels):
    x=state["decoder.embedding.weight"][torch.tensor([0]+labels)][None]
    z=F.conv1d(F.pad(x.transpose(1,2),(1,0)),state["decoder.conv.weight"],groups=128)
    h,_=lstm(x)
    out=F.relu(z.transpose(1,2))+state["decoder.lstm_gate_m.g"]*project(h,"decoder.lstm_proj")
    return project(out[0],"joiner.decoder_proj")


def token_logits(h):
    return F.linear(h,state["joiner.output_linear.weight"][:1056],state["joiner.output_linear.bias"][:1056])


def lattice(blank,emit,dur,grid):
    # alpha[t,u,b] sums paths consuming t frames and u symbols at bias b.
    # A blank must advance at least one frame. A label can advance zero.
    T,U=blank.shape
    alpha=np.full((T+1,U,len(grid)),-np.inf)
    alpha[0,0,:]=0
    for t in range(T):
        p=blank[t,:,None]
        change=np.log1p(np.exp(p)*np.expm1(grid))
        lb=p+grid-change
        le=emit[t,:,None]-change[:-1]
        a=alpha[t]
        for u in range(U-1):
            a[u+1]=np.logaddexp(a[u+1],a[u]+le[u]+dur[t,u,0])
        for step in range(1,min(4,T-t)+1):
            end=alpha[t+step]
            d=dur[t,:,step,None]
            end[:]=np.logaddexp(end,a+lb+d)
            end[1:]=np.logaddexp(end[1:],a[:-1]+le+d[:-1])
    return -alpha[T,-1]


def check_dp():
    # One frame, one label: emit with d=1 or emit d=0 followed by blank d=1.
    blank=np.log(np.array([[.4,.6]]))
    token=np.log(np.array([[.3]]))
    dur=np.log(np.array([[[.2,.8],[.1,.9]]]))
    grid=np.array([-.3,0.,.5])
    pred=np.exp(-lattice(blank,token,dur,grid))
    expected=.3/(.6+.4*np.exp(grid))*(.8+.2*.9*.6*np.exp(grid)/(.4+.6*np.exp(grid)))
    assert np.allclose(pred,expected)


check_dp()
grid=np.array([-.6,-.4,-.2,0.,.2,.4,.6])
losses={}
encoded={}
with torch.no_grad():
    for i,e in enumerate(examples):
        labels=tok.encode(e["text"].capitalize(),"en")
        assert labels and min(labels)>0 and max(labels)<1056
        enc=project(features[e["id"]][0].cpu(),"joiner.encoder_proj")
        encoded[e["id"]]=enc
        h=torch.tanh(enc[:,None,:]+decoder(labels)[None,:,:])
        lp=token_logits(h).log_softmax(-1)
        dur=project(h,"joiner.duration_linear").log_softmax(-1)
        label_lp=lp[:,torch.arange(len(labels)),torch.tensor(labels)]
        nll=lattice(lp[:,:,0].numpy().astype(float),label_lp.numpy(),dur.numpy(),grid)
        assert np.isfinite(nll).all()
        losses[e["id"]]=nll
        if (i+1)%30==0:
            print("Scored",i+1,flush=True)
train_loss=np.mean([losses[r["id"]] for r in train],axis=0)
dev_loss=np.mean([losses[r["id"]] for r in dev],axis=0)
best=int(train_loss.argmin())


@torch.no_grad()
def greedy(enc,bias):
    labels=[]
    pos=streak=0
    dec=decoder([])[0]
    while pos<len(enc):
        h=torch.tanh(enc[pos]+dec)
        logits=token_logits(h)
        logits[0]+=bias
        token=int(logits.argmax())
        step=int(project(h,"joiner.duration_linear").argmax())
        if token:
            labels.append(token)
            dec=decoder(labels)[-1]
            streak+=1
        if not token or streak>=4:
            step=max(step,1)
        if step:
            streak=0
        pos+=step
    import re
    return re.findall("[A-Z']+",tok.decode(labels).upper())


def word_score(bias):
    n=errors=0
    for e in dev:
        ref=e["text"].split()
        hyp=greedy(encoded[e["id"]],bias)
        n+=len(ref)
        errors+=distance(ref,hyp)
    return dict(words=n,errors=errors,wer=errors/n)


result=dict(scope="Single joiner blank bias. Native TDT weights frozen. Diagnostic Python decoder.",
            grid=grid.tolist(),training_nll=train_loss.tolist(),validation_nll=dev_loss.tolist(),
            selected=float(grid[best]),baseline=word_score(0.),candidate=word_score(float(grid[best])))
print(result,flush=True)
(work/"tdt.json").write_text(json.dumps(result,indent=2))
