---
type: Use Case
title: Underwriting decision and asset reassessment
---

# Underwriting decision and asset reassessment

An operator asks, “Prepare an underwriter decision report for this borrower that complies with our guidelines and the governing regulations.” The planner creates a Casefile for the request and borrower, selects applicable guidance and reusable process revisions, and records the resulting plan. Its epics cover identity and KYC checks, creditworthiness, collateral analysis, and assessment against the guidelines. The plan may mix bespoke tasks with tasks instantiated from formulas. This is a proposed workflow using fictional subjects.

## One procedure, multiple assets

The collateral epic invokes the same revision of **Assess Asset** for a truck and a warehouse. Each invocation has its own subject, inputs, caller, task IDs and result. Each checks the asset category, determines commercial value, searches for other liens and confirms ownership. Workers can assess the two assets independently. A delivery retry of the truck invocation returns the original task IDs. The warehouse invocation receives new IDs even if both calls used identical process instructions.

The warehouse ownership attempt finds insufficient documentation. It records what was checked, the missing document and the applicable requirement. That is a completed finding. Ownership and the parent collateral obligation remain outstanding. The finding invokes **Ask for Additional Information** and opens a gate for a recorded deed. Nobody needs to hold a worker lease while the gate waits. The case can remain open for weeks and resume after a controller restart.

When deed revision 1 arrives, the receipt names the gate, Casefile, warehouse and document revision. A duplicate receipt cannot generate duplicate work. Completing the request triggers a fresh **Assess Asset** invocation for the warehouse. Its record links to the earlier finding and the new input. The truck assessment stays settled. An authorized overseer can instead record a waiver with its scope and rationale. A waiver and receipt of a deed remain distinguishable in the final report.

## What the deciding reviewer sees

Case-level underwriting guidance, epic-level collateral rules, process-level valuation instructions and issue-level title requirements contribute to the dispatch manifest. The attempt records the effective document versions and passages supplied. The reviewer separately cites the evidence actually used, for example deed revision 1 page 2 and policy X version 7 section A.4. Future policy revisions are adopted explicitly. Historic assessments retain their original context.

Every resolution has an attributed result and evidence, including an inconclusive finding, a human response and the final report. A worker submits references to immutable versions in the organization's document system. Where available the manifest records content digests. An authorized reader can recover the material or identify exactly which required item is unavailable.

## Acceptance scenario

Run two borrower cases concurrently against the same policy and procedure. Reassign an abandoned warehouse attempt, receive a late reply, repeat the request callback and restart the controller. Only the current authorized attempt advances the obligation. Export the first case and reopen it in a fresh environment. Recover the failed check, request, receipt or waiver, reassessment and deciding report. The second borrower’s records, documents, agent context and attempts are absent. [Proposed model](casefile-model.md) · [Factory handoff](factory.md)
