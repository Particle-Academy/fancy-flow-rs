//! `flow/graph-runs` — the shared golden whole-graph cases, from the shared table.
//!
//! **Loaded through a runner. Rows are never transcribed into this repo.**
//! `satisfiesRange` was asserted against a hand-copied duplicate until someone
//! added a row to one copy and nothing reported it; these 23 goldens spent
//! their whole life as a private fixture directory copied between two runtimes
//! for the same reason. They live in `particle-academy/fancy-conformance` now,
//! and this file reads that one file.
//!
//! The run is fully specified by the suite manifest and must be reproduced
//! exactly: **lenient import, a LOCAL kind registry with the structural kinds
//! registered, and the built-in offline executors.** A runner that hands the
//! registry to `FlowRunner` instead gets `for_each`'s `item`/`done` ports from
//! the kind fallback and disagrees on a case nobody changed.

use fancy_conformance::{cases, format_summary, run_table, Language};
use fancy_json::Value;

#[path = "support/graph_run.rs"]
mod graph_run;
use graph_run::run_case;

#[test]
fn the_rust_engine_reproduces_every_golden_graph_run() {
    let summary = run_table("flow/graph-runs", Language::Rust, None, |case| {
        run_case(case.input())
    })
    .expect("the shared suite must load; a missing checkout is a FAILURE, not a skip");

    // Rule 3: print it unconditionally, skips and all. A bare "3 skipped" reads
    // identically to full coverage at a glance.
    println!("{}", format_summary(&summary));

    assert!(
        summary.ok,
        "the Rust engine diverges from the shared graph goldens"
    );
    assert_eq!(summary.passed, 42, "every case must actually run");
    assert_eq!(summary.skipped, 0, "no case is skipped for Rust");
}

#[test]
fn the_suite_is_the_one_the_other_runtimes_assert() {
    // A vacuity guard. If this file ever pointed at an empty or renamed suite,
    // the test above would pass by running nothing.
    let rows = cases("flow/graph-runs", None).expect("suite loads");
    assert_eq!(rows.len(), 42);

    let ids: Vec<&str> = rows.iter().map(fancy_conformance::Case::id).collect();
    assert!(
        ids.contains(&"0005-merge-after-decision"),
        "the merge-after-decision case (#1)"
    );
    assert!(
        ids.contains(&"0023-merge-same-handle"),
        "the dead-edge clobber case"
    );
    assert!(ids.contains(&"0021-cycle"));
    assert!(ids.contains(&"0022-unknown-kind"));
}

#[test]
fn other_routing_values_remain_accepted() {
    let rows = cases("flow/graph-runs", None).expect("suite loads");
    for (id, key) in [
        ("0024-branch-bare-path", "condition"),
        ("0028-switch-case-bare-path", "value"),
    ] {
        let row = rows.iter().find(|row| row.id() == id).expect("refusal row");
        for value in [
            Value::from(""),
            Value::from("  "),
            Value::from("\n\t"),
            Value::Bool(true),
            Value::Bool(false),
            Value::from(1),
            Value::from(0),
            Value::Null,
            Value::from("{{ in.data.fits }}"),
            Value::from("prefix {{ in.kind }}"),
            Value::from("{{ in.kind }}-{{ in.kind }}"),
        ] {
            let scalar_true =
                key == "condition" && (value == Value::Bool(true) || value == Value::from(1));
            let mut input = row.input().clone();
            let nodes = input
                .as_object_mut()
                .unwrap()
                .get_mut("schema")
                .unwrap()
                .as_object_mut()
                .unwrap()
                .get_mut("graph")
                .unwrap()
                .as_object_mut()
                .unwrap()
                .get_mut("nodes")
                .unwrap()
                .as_array_mut()
                .unwrap();
            *nodes[1]
                .as_object_mut()
                .unwrap()
                .get_mut("config")
                .unwrap()
                .as_object_mut()
                .unwrap()
                .get_mut(key)
                .unwrap() = value;
            let actual = run_case(&input).expect("runs");
            assert_eq!(actual.get("ok"), Some(&Value::Bool(true)), "{actual:?}");
            if scalar_true {
                assert!(actual.get("outputs").unwrap().get("deal").is_some());
                assert!(actual.get("outputs").unwrap().get("drop").is_none());
            }
        }
    }
}
