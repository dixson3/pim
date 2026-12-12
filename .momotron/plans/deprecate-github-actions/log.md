# GitHub Actions retirement record

Momotron accepted [revision 2](revisions/23d417a2a7292acf369f9f8976af771a45b1ca4c4a3aa67381b11a8335000377.edn) after separate reviewer and red-team passes. The [review notes](revisions/23d417a2a7292acf369f9f8976af771a45b1ca4c4a3aa67381b11a8335000377.notes.json) require documenting how merge eligibility was confirmed and distinguishing access errors from issue-pin mismatches.

The repository had one Actions workflow. It ran on push and pull request events with two Ubuntu jobs. The Rust job ran formatting, Clippy and workspace tests. The overview job used Git history, authenticated issue reads, Chromium and axe-core to verify the published reader. The contributor and overview instructions retain those checks for maintainer-run verification.

GitHub reported that `main` was unprotected and returned an empty required-status-check list. The rulesets endpoint returned HTTP 403 and stated that the feature requires GitHub Pro or a public repository. No tracked badges or workflow references depended on the retired check names. External consumers could not be independently verified.
