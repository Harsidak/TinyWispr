# Offline case banks

| File | What it measures |
|---|---|
| core.json | 39 frozen smoke cases, including 14 versus 15 frames of silence. |
| extended.json | 129 planner cases. Six actions at longer pauses, short pauses, embedded instructions, 48 monitored fictional name mentions, numeric and technical text, cleanup and multi-segment edits. |
| speech.template.json | 60 planned audio trials. Ten sentences repeat in normal, naturally fast and genuinely whispered conditions. Thirty more probe technical vocabulary, names and literal language. No recordings included. |

Text fixtures start after recognition. Their pass rates cannot measure acoustic accuracy. Use fresh prompts and speakers for confirmation.

For speech tests copy the template to .local/speaker01/speech.json. Use only authorized recordings with the listed filenames and 16 kHz mono PCM16 format. For partial batches, retain only complete entries. Keep inputs and reports private. Count misreads, omissions and exclusions. Rotate speaking order across sessions and preserve matched numbers across the three conditions. Label softly voiced readings separately from real whispers.

Run the [replay tool](README.md) with that local manifest and model directory. Report each condition separately. Expected punctuation is strict. Name counts monitor listed terms only. A correct token count does not guarantee the right recipient. These tests never record speech.
