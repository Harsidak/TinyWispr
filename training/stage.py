"""Stage only pinned public inputs for two private Kaggle datasets."""
import argparse
import io
import zipfile
import hashlib
import json
import re
import tarfile
from pathlib import Path

REV = "92e3cd22052e233b2eec70f91f5fafb6ceda338b"
SOURCE = f"https://huggingface.co/TelegramMessenger/TinyASR/tree/{REV}"
WEIGHTS = "e5c47d158af0c31fe0dde7471876b967f6b0cadb99964caa9e2e3108dc72f461"
BASE = "checkpoints/float32/en-ru-uk/"
FILES = ["LICENSE", BASE+"model.safetensors", BASE+"config.json", BASE+"tokenizer/own.json",
         "train/support/v5tok.py"]
FILES += [BASE+f"tokenizer/{lang}/tokenizer.{ext}" for lang in ("en","ru","uk") for ext in ("model","vocab")]
FILES += ["train/zipformer_v9a/"+name+".py" for name in ("encoder_interface","scaling","subsampling","zipformer")]


def digest(blob):
    return hashlib.sha256(blob).hexdigest()


def metadata(folder, owner, title, license_id):
    folder.mkdir(parents=True, exist_ok=False)
    assert re.fullmatch("[a-zA-Z0-9_-]+", owner)
    (folder/"dataset-metadata.json").write_text(json.dumps(dict(
        title=title, id=owner+"/"+title.lower().replace(" ","-"), licenses=[dict(name=license_id)]
    ),indent=2), encoding="utf8")


def model(src, dest, owner):
    folder = dest/"encoder"
    metadata(folder,owner,"TinyWispr Zipformer English Pilot","apache-2.0")
    hashes = {}
    for name in FILES:
        data = (src/"upstream"/name).read_bytes()
        if name.endswith(".safetensors") and digest(data)!=WEIGHTS:
            raise ValueError("Unexpected weights")
        hashes[name] = digest(data)
        (folder/name.replace("/","__")).write_bytes(data)
    manifest=json.dumps(dict(
        source=SOURCE, attribution="TelegramMessenger TinyASR, Apache 2.0. Unmodified files with flattened paths.",
        files=hashes),indent=2)
    expected="8c6158449c7b00428df375b90baa855e04fd42ff8b647b5b34ddb1481eb0b8ed"
    if digest(manifest.replace("\n","\r\n").encode())!=expected:
        raise ValueError("Unexpected model sources")
    (folder/"tinyasr-source.json").write_text(manifest,encoding="utf8",newline="\r\n")


def audio(src,dest,owner):
    archive=src/"train-clean-5.tar.gz"
    with archive.open("rb") as f:
        if hashlib.file_digest(f,"sha256").hexdigest()!="47805806c8b15f7549f3c51bd6b7da72ec0128a34d32830c8014a88658c0292d":
            raise ValueError("SLR31 archive checksum mismatch")
    groups={}
    candidates=[]
    with tarfile.open(archive,"r:gz") as tf:
        for item in tf:
            if not item.isfile():
                continue
            if item.name.endswith(".trans.txt"):
                for line in tf.extractfile(item).read().decode().splitlines():
                    key,text=line.split(" ",1)
                    groups[key]=text.strip()
            elif item.name.endswith(".flac"):
                blob=tf.extractfile(item).read()
                assert blob[:4]==b"fLaC"
                info=int.from_bytes(blob[18:26],"big")
                rate=info>>44
                frames=info & ((1<<36)-1)
                if rate==16000 and 3*rate<=frames<=8*rate:
                    candidates.append((Path(item.name).stem,blob,frames))
    speakers=sorted({k.split("-")[0] for k,_,_ in candidates})
    assert len(speakers)>=8
    assigned={sp:("dev" if i%5==0 else "train") for i,sp in enumerate(speakers)}
    seen=set()
    record=[]
    pack=io.BytesIO()
    with zipfile.ZipFile(pack,"w") as z:
        for split,cap in (("dev",24),("train",96)):
            n=0
            for key,blob,frames in sorted(candidates,key=lambda x:(int(x[0].split("-")[-1]),x[0])):
                speaker=key.split("-")[0]
                text=groups[key]
                if assigned[speaker]!=split or text in seen or digest(blob) in seen:
                    continue
                assert re.fullmatch("[0-9-]+",key)
                assert re.fullmatch("[A-Z' ]+",text),text
                seen.update((text,digest(blob)))
                z.writestr(key+".flac",blob)
                record.append(dict(id=key,speaker=speaker,text=text,split=split,frames=frames,sha=digest(blob)))
                n+=1
                if n==cap:
                    break
            assert n==cap
    folder=dest/"speech"
    metadata(folder,owner,"TinyWispr Mini LibriSpeech Pilot","CC-BY-4.0")
    (folder/"speech.pack").write_bytes(pack.getvalue())
    (folder/"speech-index.json").write_text(json.dumps(dict(
        license="CC BY 4.0 https://creativecommons.org/licenses/by/4.0/",
        credit="Vassil Panayotov, Guoguo Chen, Daniel Povey and Sanjeev Khudanpur. LibriSpeech via OpenSLR SLR31. Selected and regrouped clips from train-clean-5. Audio unchanged.",
        source="https://www.openslr.org/31/",records=record),indent=2),encoding="utf8",newline="\r\n")
    for split in ("train","dev"):
        group=[r for r in record if r["split"]==split]
        print(split,len(group),len({r["speaker"] for r in group}),sum(r["frames"] for r in group)/16000)


if __name__=="__main__":
    parser=argparse.ArgumentParser()
    parser.add_argument("kind",choices=["model","audio"])
    parser.add_argument("owner")
    parser.add_argument("--src",type=Path,default=Path(".local/research"))
    parser.add_argument("--dest",type=Path,default=Path(".local/kaggle"))
    args=parser.parse_args()
    {"model":model,"audio":audio}[args.kind](args.src,args.dest,args.owner)
