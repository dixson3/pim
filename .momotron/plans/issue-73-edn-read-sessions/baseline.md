# Momotron read baseline for PIM #73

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
