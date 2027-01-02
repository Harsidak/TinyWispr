// TinyWispr-Eval disables its binary test harness. Exercise the same module here.
#[path = "../evals/replay/score.rs"]
mod score;

#[test]
fn pooling_retains_edits_without_inventing_silence_wer() {
    let mut total = score::score("", "noise");
    assert_eq!(total.wer(), None);
    total.add(score::score("a b", "a"));
    assert_eq!(total.errors(), 2);
    assert_eq!(total.wer(), Some(100.0));
}
