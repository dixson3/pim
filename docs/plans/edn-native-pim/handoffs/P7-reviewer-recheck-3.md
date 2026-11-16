# P7 reviewer re-check 3 (read-only, final; report blocker and major findings only)

The worker reports these changes:

- **Claimant identity.** `pim run` uses a claimant unique to its process. `next`, `submit` and `takeover` use a session claimant, chosen in this order: `--claimant`, then `MOMOTRON_CLAIMANT`, then a no-clobber `<ws>/.momotron-claimant` file. Every reply carries `claimant_source`.
- **Submit.** `submit` never impersonates another worker, unless `--as-holder` is given and reported.
- **Gateways.** Gateway occurrences are completed during recovery and are never handed out as packets.
- **`in-progress` replies** show the holder, the attempt and `held_since`.
- **Takeover ordering.** The holdership check and the reassignment form one frontier-checked plan write, which runs before `run-fail`. If the takeover crashes partway, it gives `takeover-incomplete` and can be re-run idempotently.

The controller verified 452 passing tests, 58 PIM-backed tests in required mode, and a clean ruff run.

The rules are unchanged: read-only, and scratch files go only under `/tmp/pim-edn-controller-3137c65e/P7/review/`. Re-run `cli.sh` with distinct `MOMOTRON_CLAIMANT` values, `gw.py`, and an adapted `race3.py`. Report only **blocker or major** findings (severity, file:line, reproduction). If there are none, say so, list anything minor in one line each, and give a one-line verdict.
