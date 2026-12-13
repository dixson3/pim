---
type: Use Case
title: Software factory across repositories and environments
---

# Software factory across repositories and environments

A Casefile spans a producer repository, a consumer repository and documents in a common datastore. Independent workers in different environments pull eligible tasks from one authoritative queue. Workers can be disconnected from each other. Case membership and access travel with the assignment. A worker authorized for both cases still receives separate attempt contexts and staging directories.

1. A worker claims one eligible task matching its capabilities and access. The service atomically checks readiness and grants an expiring assignment with an attempt identity. Two simultaneous claimants for one task produce one winner.
2. The dispatch manifest names the case, task, attempt, pinned process and guidance, repository URLs and commits, and document locators, versions or digests. The worker materializes and verifies these inputs under local paths using its own authorized access. Another host can reproduce the same workspace inputs.
3. The worker renews its lease, uploads the result artifact and submits an attributed evidence reference. The controller accepts the current attempt once and releases eligible dependent work. The next worker can retrieve the first result from an independent checkout.
4. If the first worker loses contact with the service, it can stage work for its existing assignment. Once the lease expires another worker can take over. Reconnection checks the attempt before advancing case state. Identical accepted submissions recover the existing acknowledgment, and a stale or conflicting submission cannot displace the deciding result.
5. If an external service or human must respond, the case persists the gate and releases the worker. An authorized overseer can list pending gates by case, reason and age, record an intervention and recover the earlier condition and deciding evidence later.

## Acceptance scenario

Interrupt the producer after artifact upload and before acknowledgment. Restart the controller, recover or reassign the task, and deliver the old reply after reassignment. Exactly one result advances the consumer task. A second case using the same shared procedure and document cannot read, modify or export the first case’s evidence. The case report identifies which document versions and commits each worker actually used. [Worktree delivery](worktrees.md) · [Underwriting counterpart](underwriting.md) · [Deployment options](architecture-options.md)
