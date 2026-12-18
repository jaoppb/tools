### Description

Add `tools review plan snapshot|diff`, the *plan/spec pillar* of the review engine designed in
`docs/spikes/review-engine.md` (spike #150).

* `tools review plan snapshot <file|issue-body> [-o snap.json]` extracts a `review-plan/v1` snapshot
  (per issue: `scope`, `non_goals`, `acceptance_criteria`, `grill_decisions`, `dependencies`, `touched_files`)
  from Markdown using a `pulldown-cmark` AST over fixed headings; a missing section is a parser error naming it,
  never a guess.
* `tools review plan diff <old.json> <new.json> [--json]` reports which fields changed per issue plus DAG edge
  additions, removals and cycles.
* Creates the offline `review` cargo feature (core module and CLI), which compiles alone and without it
  (`just check-features`). Whichever of the three `review` features merges first creates the scaffold.
* Exit codes: `0` ok, `1` violations, `2` bad input.

### Dependencies

None.

### Definition of Done

* [x] **Prose-only edits** (re-wrap, bullet and checkbox style, emphasis) report zero changes in a test over a real issue body
* [x] Edits to a non-goal, acceptance criterion, dependency or touched path are each reported under the right field
* [ ] `just check` passes with zero warnings
* [ ] `just issues-check` passes

## Non-goals

1. Implementing `tools review diff classify` or `tools review ledger` (#163, #164).
2. Asking authors to _write JSON_.

## Touched files

* crates/core/src/domain/review/plan.rs
* docs/spikes/review-engine.md
