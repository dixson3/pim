// Drives a real pi-durable Harness (MemoryStorage + faux model provider) that
// calls `pim_query`; the tool hits a file-backed SQLite pim store through the
// napi-rs addon. Pattern from jhonsfran/pi-durable-memory test/pi.test.ts.

import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { BACKGROUND_CONTEXT } from "@earendil-works/chord/context";
import { createModels, fauxAssistantMessage, fauxProvider, fauxText, fauxToolCall } from "@earendil-works/pi-ai";
import { createRegistry, Harness, MemoryStorage } from "@earendil-works/pi-durable";
import { afterAll, describe, expect, it } from "vitest";
import { createPimExtension, loadPim } from "../src/extension.ts";

const context = BACKGROUND_CONTEXT;
const addon = process.env.PIM_NODE_ADDON ?? join(import.meta.dirname, "..", "pim.node");
const { PimStore } = loadPim(addon);
const dir = mkdtempSync(join(tmpdir(), "pim-ext-"));
afterAll(() => rmSync(dir, { recursive: true, force: true }));

async function setup() {
	const store = PimStore.open(join(dir, `pim-${Math.random()}.db`));
	const a = store.create("issue", { title: "wire pim into pi-durable" });
	store.create("rule", { title: "never push without approval" });
	store.apply([{ target: a, by: "agent", op: { op: "label_add", label: "embedding" } }]);

	const faux = fauxProvider();
	const models = createModels();
	models.setProvider(faux.provider);
	const registry = createRegistry();
	registry.install(createPimExtension({ store }));
	const harness = await Harness.open(new MemoryStorage(), { models, registry }, context);
	const root = await harness.root(context, { agent: { model: { provider: "faux", modelId: "faux-1" } } });
	return { store, a, faux, root };
}

async function toolResults(root: Awaited<ReturnType<typeof setup>>["root"]) {
	const { messages } = await root.context(context);
	return messages.flatMap((m) =>
		m.role === "toolResult"
			? [{ text: m.content.map((p) => (p.type === "text" ? p.text : "")).join(""), isError: m.isError }]
			: [],
	);
}

describe("pim_query extension", () => {
	it("binding round-trips a node outside the harness", async () => {
		const { store, a } = await setup();
		const node = store.get(a);
		expect(node?.kind).toBe("issue");
		expect(node?.labels).toEqual(["embedding"]);
	});

	it("the model calls pim_query and gets matching nodes", async () => {
		const { a, faux, root } = await setup();
		faux.setResponses([
			fauxAssistantMessage(fauxToolCall("pim_query", { kind: "issue", label: "embedding" }), {
				stopReason: "toolUse",
			}),
			fauxAssistantMessage([fauxText("done")]),
		]);
		await (await root.submit({ type: "input", content: "what am I working on?" }, context)).wait(context);
		const results = await toolResults(root);
		expect(results).toHaveLength(1);
		expect(results[0]?.isError).toBe(false);
		expect(results[0]?.text).toBe(`${a.slice(0, 12)} [issue/open] wire pim into pi-durable {embedding}`);
	});

	it("binding errors come back as tool errors, not crashes", async () => {
		const { faux, root } = await setup();
		faux.setResponses([
			fauxAssistantMessage(fauxToolCall("pim_query", { ids: ["not-hex"] }), { stopReason: "toolUse" }),
			fauxAssistantMessage([fauxText("done")]),
		]);
		await (await root.submit({ type: "input", content: "go" }, context)).wait(context);
		const [result] = await toolResults(root);
		expect(result?.isError).toBe(true);
		expect(result?.text).toContain("[invalid_args]");
	});
});
