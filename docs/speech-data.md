# Speech data decisions

[Engineering plan](model-engineering.md) · [Training workflow](../training/README.md)

## Data catalog

| Source | Role and limitations | Intake decision |
|---|---|---|
| [Mini LibriSpeech, SLR31](https://www.openslr.org/31) | CC BY 4.0, read English. Regression and wiring check. No whisper or accent claim. | Pilot uses only train-clean-5, regrouped by speaker. Preserve transcripts, credit and source. |
| [LibriSpeech, SLR12](https://www.openslr.org/12/) | CC BY 4.0. General English replay using training partitions. Includes clean and harder speech. | Check overlap with SLR31 by utterance and reader before use. Never count the subset as independent replication. |
| [Svarah](https://huggingface.co/datasets/ai4bharat/Svarah) | CC BY 4.0. Indian English from 117 speakers, 9.6 hours. Strong independent accent check, limited evidence for real-time commands. | Reserve for external testing. Do not use for training, dictionary construction or threshold selection. Record whether the base model may have seen this material. |
| [AccentDB](https://accentdb.org/) | Includes Indian accents. Release page states CC BY-NC 4.0. Accent classification labels alone do not provide ASR transcripts. | Separate noncommercial research candidate. Exclude from redistributable checkpoints absent appropriate permission. |
| [Mozilla Common Voice](https://commonvoice.mozilla.org/en/terms) | Candidate English recordings with self-reported accent metadata. Metadata is incomplete and not a speaker's verified language identity. | Inspect version, terms and distribution restrictions before download or processing. No third-party redistribution by default. Filter for meaningful coverage and inspect transcripts. |
| [IndicVoices](https://huggingface.co/datasets/ai4bharat/IndicVoices) | Spontaneous and read Indian-language speech. Native-language audio is distinct from English with borrowed names. | Use only reviewed, licensed subsets for targeted research. Never relabel Hindi or Punjabi sentences as English references. |
| [MUCS, SLR104](https://openslr.org/104) | Hindi–English and Bengali–English code-switching. Lecture speech has domain-specific terminology. | Review share-alike obligations and partition labels. Keep out of the pilot. Preserve script and transliteration separately. |
| [CSTR NAM TIMIT Plus](https://datashare.ed.ac.uk/items/30d10e2e-0ccb-483b-b499-8b3c98ad0a2c) | Parallel whispered material. Contact and headset microphones have different distributions. | Check original rights and prompt reuse. Compare headset audio with desktop capture only after matching conditions. |
| [wTIMIT literature](https://arxiv.org/abs/2311.05179) | Real whisper comparison and pseudo-whisper augmentation research. A paper is not a redistribution licence. | Confirm access, recording and derivative rights before procurement. Avoid training and validating on the same sentences. |
| Consenting target speakers | Most relevant source of genuine whispers, unusual names, low-cost headsets and self-corrections. | Local by default. Obtain separate opt-ins for retention, training, external processing and distribution. Keep historical evaluation material outside fitting. |

## Collection design

Start with a small factorial pilot. For each speaker, vary microphone distance, normal voice, quick delivery, genuinely whispered delivery and soft voiced speech. Counterbalance order. Use common names, ambiguous homophones, rare transliterations, technical vocabulary and a negative control containing no names. Include naturally dictated messages and disfluencies alongside read prompts. Never infer nationality from an accent. Ask only for metadata needed for the analysis.

Keep separate labels for the intended prompt, verbatim speech, acceptable spellings, preferred display text and expected action. Double-review the highest-cost mistakes. Preserve a correct but surprising spoken term instead of silently changing the reference. Score exact display names, tolerant aliases, spurious name insertions and ordinary-word damage separately. Never use an evaluation name list as a recognition hint in a zero-shot comparison.

Record source revision, redistribution terms, allowed uses, consent scope, speaker pseudonym, session, microphone, style, utterance family, named-entity family, source hash, raw rate, channels, clipping, transcript status and transform lineage. Keep consent records and identifiers outside public artifacts.

## Split before transformation

1. Assign entire speakers and sessions to one partition. Deduplicate decoded PCM and inspect near-duplicates across sources. Hold out prompt templates and spelling families for the generalization test. If constraints collide, drop the bridge examples or collect new speakers with dedicated prompts.
2. Maintain a separate personalization protocol with the same user in a later session. Distinguish known names in new contexts from unseen names. Never present this as speaker-independent quality.
3. Apply augmentation only to training, preserving the parent ID. Try speed perturbation, room impulse response, microphone filtering, noise mixing, low gain and [pseudo-whisper generation](https://arxiv.org/abs/2311.05179) one at a time. Low amplitude alone does not remove vocal-fold periodicity. Test on real voices. Keep silent and near-silent negative controls.
4. Freeze validation policy, weights and normalization before the final test. Report by speaker and condition with uncertainty. Preserve failed and empty cases. Replaying a file 100 times improves timing precision but provides only one independent recording.
5. Expand coverage using an error inventory rather than chasing a fixed number of recordings. For each slice, count independent speakers, prompts, devices and errors. Stop only when the interval resolves a meaningful difference or the result is explicitly inconclusive.

## Remote boundary

Only the pinned Telegram subset and the public SLR31 selection are authorized inputs to these notebooks. Neither dataset contains local speech, scores, application history, personal vocabulary, API keys or desktop context. Data staging starts from new folders. Review the file list immediately before pushing. Kaggle is remote compute even with internet disabled inside the notebook. Distribution of trained artifacts requires separate provenance and license review.
