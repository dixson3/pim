**No material correction needed.** The README’s conditional recommendation is consistent with the supporting reports and saved evidence. Neither direction is presented as implemented or proved.

- **Commit semantics are explicit.** Direction 1 changes native recovery authority from today’s recoverable COMMIT to a protected publication decision. Direction 2 makes durable publication of the exact-event package the PIM commit point, including commands that never reach native COMMIT. The text correctly treats subsequent native failure as committed-but-pending materialization.
- **The failed witness argument is supported.** The original attempt report confirms S01 discarded commit 6 beyond witness floor 5, and eleven S03 cuts discarded complete commit 5. Those cases were incorrectly counted as successful recovery. The saved summary accurately reports the incomplete campaign and exceeded elapsed-time budgets.
- **Recovery guarantees remain conditional.** Both directions require surviving authoritative data and protected decision evidence. The README expressly rejects silently selecting an older generation after losing the latest decision, and disclaims detection after coordinated loss of every newer payload and record of its existence. Neither checksums nor immutable frames are falsely presented as sufficient.
- **Upstream claims are appropriately limited.** Saved metadata supports the issue descriptions, dates and diverged ancestry comparisons. I independently confirmed that the saved transaction-manager source matches the installed crate-bundled file and its stated SHA-256. The README correctly limits that finding to one source file, without claiming prebuilt-binary equivalence or excluding cherry-picked fixes.

One optional evidence clarification: the saved **v0.22.3 release notes credit PR #1522**, while the README discusses **#1520** for the torn-record crash fix. It does not currently claim that #1520’s merge is included in the pin, so this is not a material error. Explicitly distinguishing the release-note reference would prevent readers from inferring that inclusion.

The **key unresolved tradeoff** is ownership of commitment and availability after it. Native-only authority requires maintaining or qualifying an engine protocol change. Keeping the native engine unchanged moves authority into an external journal and commits PIM to retaining and serving the outcome of commands whose native materialization may fail or remain unavailable. “Recovery retries” is coherent, but is not a guarantee that retries eventually succeed; permanent native failure requires repair or rebuilding materialization while preserving the committed journal.

The README already identifies the necessary authority, freshness, retention and failure-contract work. Those unresolved design choices do not make the recommendation self-contradictory and do not justify demanding another broad benchmark campaign.

Review was read-only; no tests or native tools were run.

Author disposition: added the optional release-note clarification and made persistent materialization failure/freshness behavior explicit. No native tests or implementation added.
