//! Known missing translations shared by the pinned upstream release and the fork.
//! Only regression tests read these rows. Runtime fallback and translation reporting stay independent.
use std::sync::LazyLock;

type Gap = (String, String, String, Vec<String>);

static GAPS: LazyLock<Vec<Gap>> =
    LazyLock::new(|| include_str!("upstream-gaps.jsonl").lines().map(|line| serde_json::from_str(line).expect("valid localization baseline row")).collect());

pub(crate) fn allows(check: &str, locale: &str, context: &str, source: &str) -> bool {
    GAPS.binary_search_by(|(gate, ctx, key, _)| (gate.as_str(), ctx.as_str(), key.as_str()).cmp(&(check, context, source)))
        .is_ok_and(|index| GAPS[index].3.iter().any(|code| code == locale))
}

// Reviewed fork additions with a plain English fallback. Prompt is the Qwen field
// introduced after upstream v0.24.1. Recheck its ownership when updating the pin.
pub(crate) fn warn_japanese_fallback(locale: &str, context: &str, source: &str, falls_back: impl FnOnce() -> bool) -> bool {
    if locale != "ja" || !context.is_empty() || source != "Prompt" || !falls_back() {
        return false;
    }
    // Write to the test process log even when libtest captures successful test output.
    use std::io::Write;
    writeln!(std::io::stderr().lock(), "warning: Japanese fork UI translation missing; displaying English: {source}").expect("write coverage warning");
    true
}

#[test]
fn japanese_warning_requires_an_approved_plain_key_and_working_fallback() {
    assert!(!warn_japanese_fallback("ja", "", "Prompt", || false));
    assert!(!warn_japanese_fallback("ko", "", "Prompt", || true));
    assert!(!warn_japanese_fallback("ja", "cameraData", "Prompt", || true));
    assert!(!warn_japanese_fallback("ja", "", "Open", || true));
    assert!(!warn_japanese_fallback("ja", "", "{prompt}", || true));
}

#[test]
fn baseline_rows_are_unique_and_searchable() {
    assert!(!GAPS.is_empty());
    for (gate, context, source, locales) in GAPS.iter() {
        assert!(!locales.is_empty());
        assert!(locales.windows(2).all(|pair| pair[0] < pair[1]));
        for code in locales {
            assert!(allows(gate, code, context, source));
        }
    }
    assert!(GAPS.windows(2).all(|pair| (&pair[0].0, &pair[0].1, &pair[0].2) < (&pair[1].0, &pair[1].1, &pair[1].2)));
}
