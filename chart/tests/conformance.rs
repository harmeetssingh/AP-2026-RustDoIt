//! The Working Group's conformance suite, run against our Chart.

use rustdoit_chart::{Chart, GroupRoster};

#[test]
fn conforms_to_the_working_group_suite() {
    common::conformance::all::<Chart>();
}

/// same suite but with our 8 islands
#[test]
fn conforms_with_our_islands() {
    common::conformance::all::<Chart<GroupRoster>>();
}
