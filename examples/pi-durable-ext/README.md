# Query PIM from a pi-durable extension

`pim_query` gives a pi-durable agent read access to a Ladybug store through the native `crates/pim-node` binding. The extension accepts an open `PimStore`. Each test opens its own in-process store with `PimStore.open(":memory:")`. For a multi-process CLI example with a shared store, see the [calculator release](../calculator/README.md).

`src/extension.ts` defines the read-only tool. `test/extension.test.ts` drives a real pi-durable harness with its faux model provider, checks the rendered node and exercises the tool's error result for an invalid ID.

## Run the tests

The example uses `@earendil-works/pi-durable` 1.3.0 and development dependencies from the pi monorepo checkout at `$PI_MONOREPO`. Use Node.js 22.19 or newer.

```bash
export PI_MONOREPO="${PI_MONOREPO:-$HOME/workspace/3rdparty/pi}"
(cd "$PI_MONOREPO" && npm ci --ignore-scripts)
examples/pi-durable-ext/run-test.sh
```

The script builds the native addon, links the pi dependencies into the example and runs Vitest against the monorepo's TypeScript sources.
