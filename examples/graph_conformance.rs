//! Verify an explicitly selected fixture branch through the real Rust runtime.

#[path = "../tests/support/graph_run.rs"]
mod graph_run;

fn main() {
    let rows =
        fancy_conformance::cases("flow/graph-runs", None).expect("required shared fixture set");
    assert!(!rows.is_empty(), "an empty fixture suite is not a pass");
    let summary = fancy_conformance::run_table(
        "flow/graph-runs",
        fancy_conformance::Language::Rust,
        None,
        |case| graph_run::run_case(case.input()),
    )
    .expect("fixture loader");
    println!("{}", fancy_conformance::format_summary(&summary));
    assert!(summary.ok);
    assert_eq!(summary.passed, rows.len());
    assert_eq!(summary.skipped, 0);
}
