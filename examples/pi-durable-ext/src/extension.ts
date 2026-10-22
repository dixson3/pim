// pim as a pi-durable extension: one `pim_query` tool backed by the
// napi-rs binding (crates/pim-node) over a SQLite pim store.
//
// Shape follows jhonsfran/pi-durable-memory (src/pi/extension.ts):
// a factory `createPimExtension(options)` returning `defineExtension({...})`
// with `defineTool` tools, `Type.Object` parameters, `replay: "safe"` for
// read-only tools, and model-actionable errors returned as `isError` results
// rather than thrown.

import { createRequire } from "node:module";
import { Type } from "@earendil-works/pi-ai";
import { defineExtension, defineTool, type Extension, type ToolExecutionResult } from "@earendil-works/pi-durable";

/** The JS surface of crates/pim-node (`PimStore`). */
export interface PimStore {
	readonly namespace: string;
	apply(mutations: unknown[], namespace?: string | null): { created: string[]; iotas: number };
	create(kind: string, props?: Record<string, unknown> | null, namespace?: string | null): string;
	get(id: string): PimNode | null;
	query(query?: PimQuery | null, namespace?: string | null): PimNode[];
}

export interface PimStoreStatic {
	open(path: string, replica?: string | null, namespace?: string | null): PimStore;
}

export interface PimQuery {
	kind?: string;
	status?: string;
	label?: string;
	ids?: string[];
	limit?: number;
}

export interface PimNode {
	id: string;
	ns: string;
	kind: string;
	status: string;
	labels?: string[];
	props?: Record<string, unknown>;
}

/** Load the addon. `path` is a `.node` file (a renamed `libpim_node.{dylib,so}` / `pim_node.dll`). */
export function loadPim(path: string): { PimStore: PimStoreStatic } {
	return createRequire(import.meta.url)(path) as { PimStore: PimStoreStatic };
}

export interface PimExtensionOptions {
	/** An open store; one handle may serve every conversation. */
	readonly store: PimStore;
	/** Extension name. Default "pim". */
	readonly name?: string;
}

const text = (value: string, isError = false): ToolExecutionResult => ({
	output: [{ type: "text", text: value }],
	isError,
});

/** One line per node: `<short id> [<kind>/<status>] <title> {labels}`. */
function formatNodes(nodes: readonly PimNode[]): string {
	if (nodes.length === 0) return "No match.";
	return nodes
		.map((n) => {
			const title = typeof n.props?.title === "string" ? n.props.title : "";
			const labels = n.labels?.length ? ` {${n.labels.join(",")}}` : "";
			return `${n.id.slice(0, 12)} [${n.kind}/${n.status}] ${title}${labels}`.trimEnd();
		})
		.join("\n");
}

export function createPimExtension(options: PimExtensionOptions): Extension {
	const pimQuery = defineTool({
		name: "pim_query",
		description:
			"Query the pim agent-memory graph. Every given filter must match: kind (e.g. issue, rule, fact), status (open|closed), label, ids (full 64-hex ids). Returns one line per node.",
		parameters: Type.Object({
			kind: Type.Optional(Type.String()),
			status: Type.Optional(Type.String()),
			label: Type.Optional(Type.String()),
			ids: Type.Optional(Type.Array(Type.String())),
			limit: Type.Optional(Type.Number({ description: "Max nodes; default 50" })),
			namespace: Type.Optional(Type.String({ description: "Default: the store's namespace" })),
		}),
		replay: "safe",
		execute: async (args) => {
			const { namespace, ...query } = args;
			try {
				const nodes = options.store.query({ limit: 50, ...query }, namespace ?? null);
				return { ...text(formatNodes(nodes)), details: { count: nodes.length } };
			} catch (error) {
				// The binding prefixes errors with a stable code, e.g. "[invalid_args] ...".
				return text(error instanceof Error ? error.message : String(error), true);
			}
		},
	});
	return defineExtension({ name: options.name ?? "pim", tools: [pimQuery] });
}
