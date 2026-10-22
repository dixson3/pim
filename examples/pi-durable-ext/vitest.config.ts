// Resolve the pi packages from the pi monorepo's TypeScript sources: the
// monorepo's own `vitest.base.ts` source aliases plus the `source` condition
// and pi-durable alias from packages/durable/vitest.config.ts. The example
// therefore runs against the checkout at $PI_MONOREPO without building it.
import { homedir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { defineConfig, mergeConfig, type UserConfig } from "vitest/config";

const pi = process.env.PI_MONOREPO ?? join(homedir(), "workspace/3rdparty/pi");
const durable = join(pi, "packages/durable/src");

export default defineConfig(async () => {
	const base = (await import(pathToFileURL(join(pi, "vitest.base.ts")).href)).default as UserConfig;
	return mergeConfig(base, {
		test: { environment: "node", include: ["test/**/*.test.ts"] },
		resolve: {
			conditions: ["source"],
			alias: [{ find: /^@earendil-works\/pi-durable$/, replacement: join(durable, "index.ts") }],
		},
		ssr: { resolve: { conditions: ["source"] } },
	});
});
