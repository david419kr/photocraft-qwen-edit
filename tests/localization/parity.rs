//! Known missing translations shared by the pinned upstream release and the fork.
//! Only regression tests read these rows. Runtime fallback and translation reporting stay independent.
use std::sync::LazyLock;

type Gap = (String, String, String, Vec<String>);

static GAPS: LazyLock<Vec<Gap>> = LazyLock::new(|| {
    include_str!("upstream-gaps.jsonl")
        .lines()
        .flat_map(|line| {
            let row = serde_json::from_str::<Gap>(line);
            assert!(row.is_ok(), "invalid localization baseline row: {row:?}");
            row
        })
        .collect()
});

pub fn allows(check: &str, locale: &str, context: &str, source: &str) -> bool {
    GAPS.binary_search_by(|(gate, ctx, key, _)| (gate.as_str(), ctx.as_str(), key.as_str()).cmp(&(check, context, source)))
        .is_ok_and(|index| GAPS[index].3.iter().any(|code| code == locale))
}

/// Emit one diagnostic per group, independently of libtest output capture.
pub fn report(gate: &str, locale: &str, context: &str, keys: impl IntoIterator<Item = impl AsRef<str>>) {
    use std::io::Write;
    let mut missing = keys.into_iter().map(|key| key.as_ref().to_owned()).collect::<Vec<_>>();
    if missing.is_empty() {
        return;
    }
    missing.sort();
    missing.dedup();
    missing.sort_by_key(|key| allows(gate, locale, context, key));
    let count = missing.len();
    missing.truncate(5);
    let result = writeln!(std::io::stderr().lock(), "warning: translation coverage: {gate}/{locale}/{context}: {count} missing, examples {missing:?}");
    assert!(result.is_ok(), "write coverage report: {result:?}");
}

pub fn verify_fallback(expected: &str, actual: &str) {
    assert!(!expected.trim().is_empty(), "empty fallback");
    assert_eq!(actual, expected, "invalid translation fallback");
}

#[test]
#[should_panic(expected = "invalid translation fallback")]
fn broken_fallback_is_an_error() {
    verify_fallback("Missing {key}", "Missing");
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
