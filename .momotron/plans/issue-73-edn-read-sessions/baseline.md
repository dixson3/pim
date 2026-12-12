# Momotron read baseline for PIM #73

## Decision at capture implementation

At merge `fd261b58b8860e9d50ae6ce1169a4a485dca9465`, `docs/architecture.md` assigns the EDN read session to PIM. `docs/observation/measurements.json` records the #51 trials. The accompanying `docs/observation/measurements.md` explains that a reused Python handle still opened and replayed EDN on every query. This design follows that decision. Each session captures the store identity, head and sequence with the same bytes used to build its graph. Queries reuse that graph after the shared lock is released. Momotron selects namespaces and decides when to refresh.

## Downstream baseline

A single run of Momotron's completed-plan benchmark used revision `70fefd130460f506371cd7ad6f85862ba79305a8` and the installed PIM Python binding built from `acdfbbdca29b`. Both backend cases passed. The EDN fixture had 82 commands. The table records elapsed time in seconds.

| Backend | Store bytes | Controller step | PIM calls | Observe | PIM calls | One node list |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| EDN | 346,321 | 0.8875 | 47 | 0.3774 | 20 | 0.0210 |
| Ladybug | 10,244,222 | 0.4710 | 47 | 0.1834 | 20 | 0.0071 |

Run the command from the matching Momotron checkout with `MOMOTRON_PIM_SITE` set to the installed binding directory.

```sh
MOMOTRON_PIM_REQUIRE=1 uv run pytest tests/test_graph_execute.py::test_the_cost_of_a_step_on_a_completed_run_is_measured -q
```

`test-artifacts/step-cost-{edn,ladybug}.json` contains the measurements. Compare identical read sequences and count physical store captures separately when testing the new API. The original downstream measurements were made under different machine load. [Momotron #17](https://github.com/dixson3/momotron/issues/17)
