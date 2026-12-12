# Tutorial verification

From the checkout root, build the CLI and run the verifier.

```bash
cargo build -p pim-cli -p pim-owner --bins
uv run docs/tutorial/verify.py
```

The verifier runs each tutorial's Bash blocks in order in a fresh shell. Each shell creates a new `/tmp/pimt.*` directory, uses the implicit EDN store for general examples, and isolates and stops the owners used by the Ladybug examples. The tutorial directories remain available for inspection. Set `PIM` to an absolute executable path to select another build.

The final stage runs the calculator workflow in another temporary directory and removes that directory after stopping the owner. Its test worker reports missing tests, a failing assertion and then a passing attempt. The demo also exercises the human approval gate by recording approval for that specific passing attempt and checking that release becomes ready. Either a CLI failure or an unexpected gate/readiness result makes verification fail.
