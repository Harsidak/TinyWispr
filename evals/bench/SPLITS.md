# Seal a local speech benchmark

Keep the input manifest, WAVs and resulting seal inside an ignored local directory. Provide a JSON array of records with the following shape. Use pseudonymous identifiers. Never copy personal files into CI.

```json
{"id":"take-001","split":"development","speaker":"person-01","device":"mic-01","family":"booking-01","prompt":"Book a call for Monday.","wav":"clips/001.wav","source":"consented-session-01","license":"consent-record-01","consent":"local-evaluation"}
```

Use all three partitions, development, validation and confirmation. Assign speakers, devices and phrase families before collecting recordings. Give paraphrases, repeated styles and transformations of the same phrase one family ID. Within one split, different utterances can share a speaker, device or phrase family. Audio must be mono PCM16 at 16 kHz, at most 120 seconds per clip. Each ID and decoded waveform must be unique. Use licensed-public only for verified public inputs. Neither scope grants uploading permission.

```powershell
python -B evals/bench/splits.py seal .local/set/manifest.json .local/set/seal.json
python -B evals/bench/splits.py verify .local/set/manifest.json .local/set/seal.json
python -B -m unittest discover -s evals/bench -p test_splits.py
```

Seal once before selecting a model. Keep a trusted copy of the seal separately, verify immediately before evaluation, and record the seal digest with results. Keep confirmation data inaccessible during tuning. Reverify consent manually. On revocation retire the old set and create a new version. Verification checks exact PCM duplication, normalized prompts, declared IDs, byte-level manifest changes and audio changes. It cannot infer identity, near-duplicate audio, mislabeled families, permission or whether someone replaced both files.

A single-speaker set cannot demonstrate speaker-independent performance. Keep personal replay as a separate longitudinal test. Never manufacture speaker or device IDs to pass validation. The automated tests generate temporary waveforms only.
