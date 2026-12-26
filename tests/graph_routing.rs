//! Pre-release shared host-input cases, without changing the released fixture pin.

use fancy_conformance::{cases, equals, Case};
use fancy_json::Value;
use std::path::Path;

#[path = "support/graph_run.rs"]
mod graph_run;

const IDS: [&str; 5] = [
    "0043-router-object-routes",
    "0044-router-host-decision",
    "0045-subflow-unmapped-output",
    "0046-subflow-unmapped-stream",
    "0047-subflow-unmapped-both",
];

fn rows() -> Vec<Case> {
    let root = std::env::var("FANCY_FLOW_ROUTING_CONFORMANCE_ROOT").ok();
    let selected: Vec<Case> = cases("flow/graph-runs", root.as_deref().map(Path::new))
        .expect("required shared rows")
        .into_iter()
        .filter(|row| IDS.contains(&row.id()))
        .collect();
    assert_eq!(selected.iter().map(Case::id).collect::<Vec<_>>(), IDS);
    selected
}

#[test]
fn all_five_shared_host_input_rows_match_exactly() {
    for row in rows() {
        let actual = graph_run::run_case(row.input()).expect("offline graph run");
        assert!(
            equals(&actual, row.expected()),
            "{}: actual={actual:?}, expected={:?}",
            row.id(),
            row.expected()
        );
        println!("{}: pass", row.id());
    }
}

#[test]
fn removing_workflows_fails_each_subflow_row() {
    let mut checked = 0;
    for row in rows()
        .iter()
        .filter(|row| row.input().get("workflows").is_some())
    {
        let mut input = row.input().clone();
        input.as_object_mut().unwrap().remove("workflows");
        let actual = graph_run::run_case(&input).expect("offline graph run");
        assert!(
            !equals(&actual, row.expected()),
            "{} ignored workflows",
            row.id()
        );
        checked += 1;
    }
    assert_eq!(checked, 3);
}

#[test]
fn changing_route_choice_fails_the_host_decision_row() {
    let rows = rows();
    let row = rows
        .iter()
        .find(|row| row.id() == "0044-router-host-decision")
        .unwrap();
    for fault in ["missing", "port", "reason"] {
        let mut input = row.input().clone();
        let input = input.as_object_mut().unwrap();
        if fault == "missing" {
            input.remove("routeChoice");
        } else {
            let choice = input
                .get_mut("routeChoice")
                .unwrap()
                .as_object_mut()
                .unwrap();
            choice.insert(
                if fault == "port" { "port" } else { "reason" },
                Value::from(if fault == "port" {
                    "billing"
                } else {
                    "altered host reason"
                }),
            );
        }
        let actual = graph_run::run_case(&Value::Object(input.clone())).expect("offline graph run");
        assert!(
            !equals(&actual, row.expected()),
            "ignored routeChoice {fault}"
        );
    }
}
