//! The Working Group's conformance suite, run against our Chart.

use rustdoit_chart::Chart;

#[test]
fn conforms_to_the_working_group_suite() {
    common::conformance::all::<Chart>();
}
