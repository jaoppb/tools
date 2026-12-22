### Description

Release `{tag}` from `{base}` (currently `{previous}`). Follow [Releasing](../blob/main/CONTRIBUTING.md#releasing): from this issue's worktree, run `just release-bump {version} --issue <this issue>` (add `--base {base}` on a maintenance branch), with `docs/migrations/{tag}.md` completed on the bump branch.

After the release is published, run `just repo-milestones-sync` from `main`, then merge the stacked workflow pins pull request (base `main`) last: it closes this issue.

### Dependencies

None.

### Definition of Done

- [ ] `docs/migrations/{tag}.md` exists and covers every consumer-visible change (and the previous guide links forward to it)
- [ ] Bump pull request merged; `{tag}` tagged and published as a GitHub release with all assets
- [ ] Workflow pins pull request merged
- [ ] Milestone `{milestone}` closed in `tools.toml` and on GitHub
- [ ] `just check` and `just issues-check` pass
