# TinyASR training experiments

[Engineering decisions](../docs/model-engineering.md) · [Data catalog](../docs/speech-data.md) · [Upstream training code](https://huggingface.co/TelegramMessenger/TinyASR/tree/92e3cd22052e233b2eec70f91f5fafb6ceda338b/train)

The Windows app has no Kaggle dependency. These are two independent CPU experiments using public assets on a remote service. Neither notebook updates the installed model. Weights, transcripts, audio, derived artifacts, results and API credentials stay outside Git.

## Reproduce the inputs

Run from the repository root with Python 3.11 or newer. Fetch the pinned upstream subset and [SLR31 training archive](https://www.openslr.org/31) into an ignored directory. The following commands use PowerShell.

```powershell
$root = '.local/research'
New-Item -ItemType Directory -Force $root | Out-Null
$rev = '92e3cd22052e233b2eec70f91f5fafb6ceda338b'
$files = python -B -c "from training.stage import FILES;print(*FILES,sep=chr(10))"
foreach ($name in $files) {
    $target = Join-Path "$root/upstream" $name
    New-Item -ItemType Directory -Force (Split-Path $target) | Out-Null
    curl.exe -fsSL --retry 2 "https://huggingface.co/TelegramMessenger/TinyASR/resolve/$rev/$name" -o $target
    if ($LASTEXITCODE) { throw "Failed to retrieve $name" }
}
curl.exe -fsSL --retry 2 https://www.openslr.org/resources/31/train-clean-5.tar.gz -o "$root/train-clean-5.tar.gz"
if ($LASTEXITCODE) { throw 'SLR31 download failed' }
```

TelegramMessenger TinyASR is Apache-2.0. Staging retains the license and source names. Speech comes from LibriSpeech by Panayotov, Chen, Povey and Khudanpur via OpenSLR, CC BY 4.0. Audio remains unchanged. Selection, grouping and metadata are new. The source fingerprint and all FLAC digests are checked inside the notebook. A different release needs a fresh review.

## Stage and run

Use an authenticated [Kaggle CLI](https://github.com/Kaggle/kaggle-cli/blob/main/docs/kernels.md). Keep the token in the local CLI environment only. Set the account slug locally. Staging requires fresh dataset directories. Never point upload commands at the project root. Inspect the staged names before submitting. Verify both datasets are private and ready before launching notebooks.

```powershell
$owner = Read-Host 'Kaggle username'
python -B training/stage.py model $owner
python -B training/stage.py audio $owner
python -B training/notebook.py $owner
python -B training/notebook.py $owner --tdt --out .local/kaggle/tdt
Get-ChildItem .local/kaggle -Recurse -File | Select-Object FullName
kaggle datasets create -p .local/kaggle/encoder -t
kaggle datasets create -p .local/kaggle/speech -t
kaggle datasets status "$owner/tinywispr-zipformer-english-pilot"
kaggle datasets status "$owner/tinywispr-mini-librispeech-pilot"
kaggle kernels push -p .local/kaggle/notebook -t 1200
kaggle kernels push -p .local/kaggle/tdt -t 1200
```

Use `kaggle kernels status OWNER/SLUG` and `kaggle kernels output OWNER/SLUG/VERSION -p .local/kaggle/results/SLUG` for each run. The slugs are `tinywispr-frozen-encoder-probe` and `tinywispr-tdt-calibration`. The [metadata](https://github.com/Kaggle/kaggle-cli/blob/main/docs/kernels_metadata.md) disables internet and GPU and sets private visibility. The CPU image used PyTorch 2.11.0+cpu. Future images may differ.

## What each run establishes

Both load the same 96 train clips from 21 speakers and 24 validation clips from six other speakers. No shared text, speaker, ID or file hash. Time totals are 509 and 148 seconds respectively. Neither evaluation is a held-out product test. Upstream pretraining overlap is unknown.

* **Frozen encoder.** Load strict Zipformer and subsampling weights, select English, use 16-frame chunks with 128 left context. The notebook substitutes upstream PyTorch Swoosh arithmetic for fused k2 in evaluation and uses a local 80-bin frontend. Train 15,901 new parameters in a 29-class CTC probe for 30 epochs. The loss fell and the head still made errors on most words. Keep it diagnostic.
* **TDT calibration.** Recreate the learned predictor and joiner, preserve the English output mask and original tokenizer. Search one additive logit offset on blank over seven values using training sequence likelihood. Sum valid duration paths, including zero-duration labels but excluding zero-duration blank. This diagnostic omits the upstream auxiliary losses and uses sentence-cased labels, an approximate frontend and a separate greedy decoder. The chosen boundary value improved likelihood but increased validation edits by one. Reject the change. No development-set search for another winner.
* **Deployment.** Neither output is an app model. Confirm feature, tokenizer, streaming and decoder parity against the official toolchain before attempting a deployable update. Use the upstream Zipformer recipe, then evaluate a fresh quantized export in the Rust worker.

## Official trainer preflight

From a full checkout of the pinned Telegram artifact on Linux with prepared manifests and a compatible Icefall environment, inspect a short proposed launch. The dry run only validates argument construction. Check whether the GPU supports the recipe's BF16 setting. Use a supported precision instead if needed.

```bash
python train/run.py --config train/recipes/zipformer_tdt.json \
  --init checkpoints/float32/en-ru-uk/model.safetensors \
  --tok-dir checkpoints/float32/en-ru-uk/tokenizer --langs en,ru,uk \
  --mix data/mix.json --dev data/valid.jsonl.gz --exp-dir exp/english-pilot \
  --gpus 0 --start-step 1000 --end-step 1020 --cooldown 5 \
  --max-duration 20 --lr-scale 0.01 --save-every 10 --dry-run
```

The positive start step is a schedule position for initialization. It does not restore optimizer state. These values test wiring only. Do not infer an optimal learning rate from them.
