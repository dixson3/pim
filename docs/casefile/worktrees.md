---
type: Use Case
title: Software delivery from linked worktrees
---

# Software delivery from linked worktrees

An operator asks, “Build and integrate the feature described in issue XYZ for codebase ABC.” Momotron opens a Casefile and binds a working directory to the case, repository identity, branch and base commit. The planner adds bespoke implementation tasks and invokes reusable build, test and independent review processes. Another worktree can execute a different Casefile from the same clone at the same time. Both report to a repo-common store whose lifetime extends beyond either worktree.

A succession of agents can work in one worktree. At handoff the new agent reads the current assignment, exact commit, applicable guidance, prior attempt and evidence. A dispatch includes only the authorized case context. A review identifies the commit tested and its outputs. If that review requires a change, the new commit receives a new assessment. The previous verdict stays attached to the commit it covered.

The operator may integrate locally or through an upstream PR. When integration is required, the controller records the actual merge commit or merged PR and target branch before resolving delivery. A completed implementation, a green test run, an open PR and an integrated change are independently observable states. Retrying after a crash between merging and acknowledging the merge finds the existing integration evidence. Evidence needed at handoff survives deletion of the worktree.

## Acceptance scenario

Use two linked worktrees for two cases in one store. Replace an agent mid-task, invalidate one review with a new revision, then integrate one case locally and the other via a PR fixture. Reopen each case from a clean checkout. Its base, reviewed revision, final merge and decision evidence are traceable. A worker assigned to the other case cannot claim or resolve its tasks by substituting an ID. [Factory handoff](factory.md) · [Casefile model](casefile-model.md) · [Existing calculator case](https://github.com/dixson3/pim/blob/main/examples/momotron-calculator/README.md)
