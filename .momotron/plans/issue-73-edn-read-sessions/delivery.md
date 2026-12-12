# Delivery record for PIM #73

Momotron run `20261212-01` executes reviewed revision `df3af43176c808da5406a25c80b9d209f3d8d16919f93e389f12eabe32f0a3a1`. The feature worktree was created from pushed `origin/main` commit `242a0eb3ffa1a184a8326b474cc86c674b2d0f7c` after #51 closed.

The #51 merge `fd261b58b8860e9d50ae6ce1169a4a485dca9465` includes the [observation decision](../../../docs/architecture.md#observe-a-running-plan), [measurement report](../../../docs/observation/measurements.md) and [raw measurements](../../../docs/observation/measurements.json). The decision calls for one identifiable writer-synchronized EDN capture, releasing the lock before subsequent reads. Momotron retains responsibility for refresh timing and projection. This agrees with the reviewed #73 capture and binding requirements. Head notifications and lease proposals remain separate work.

## Capture

The controller accepted and closed `capture`. Commit `9bb9dae87a3d686e2a1c22b651aa4cdd4c6ca362` adds the detached graph and its store ID, chain head and sequence. It copies the main file and sidecar under a shared lock, then parses and replays the owned bytes after releasing the lock. An independent `cargo test -p pim-app --lib session_` passed both the compressed-base/sidecar case and the failed-capture lock-release case.
