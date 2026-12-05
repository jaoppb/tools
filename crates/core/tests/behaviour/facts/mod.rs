//! The small value objects of the domain.

use tools_core::domain::{Blocker, Blockers, Lifecycle};

use crate::support::number;

#[test]
fn no_blockers_counts_as_all_closed() {
    assert!(Blockers::new(Vec::new()).all_closed());
    let open = Blockers::new(vec![Blocker::new(number(1), Lifecycle::Open)]);
    assert!(!open.all_closed());
}

#[test]
fn an_issue_number_prints_with_a_hash() {
    assert_eq!(number(92).to_string(), "#92");
}
