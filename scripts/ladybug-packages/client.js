// Installed-package client driver for scripts/check-ladybug-packages.sh
// (plan `ladybugdb-option-b`, step `bindings-packages`). Copied into an
// isolated npm environment and run there, so `require` resolves only the
// installed `@dixson3/pim-node` package. Reads one JSON spec (argv[2]):
//   {store, ns?, opts?, low?: {path, replica}, ops: [...]}
// and prints one JSON line per op: {"ok":true,"data":...,"command"?} or
// {"ok":false,"error":{"code","message","details"?,"exitCode"?}}.
// `command` is the binding's durable receipt (`pim.lastCommand()`) of a
// committed command on a journal-authority store; `details`/`exitCode` come
// from the binding's structured `pim.lastError()` (typed command outcomes).
"use strict";

const pkg = require("@dixson3/pim-node");

const spec = JSON.parse(process.argv[2]);

function codeOf(e) {
	const m = /^\[([a-z_]+)\]/.exec(String(e && e.message));
	// Store errors are `[code] message`; document errors also set `e.code`.
	return m ? m[1] : (e && typeof e.code === "string" && e.code) || "unknown";
}

function out(v) {
	process.stdout.write(JSON.stringify(v) + "\n");
}

function attempt(f) {
	try {
		const data = f();
		const line = { ok: true, data };
		if (pim && typeof pim.lastCommand === "function") {
			const c = pim.lastCommand();
			if (c) line.command = c;
		}
		out(line);
		return true;
	} catch (e) {
		const error = { code: codeOf(e), message: String(e.message) };
		if (pim && typeof pim.lastError === "function") {
			const le = pim.lastError();
			if (le) {
				error.details = le.details;
				error.exitCode = le.exitCode;
			}
		}
		out({ ok: false, error });
		return false;
	}
}

let pim = null;
let low = null;
const opened = attempt(() => {
	if (spec.low) {
		low = pkg.PimStore.open(spec.low.path, spec.low.replica || null, spec.ns || null);
		return { backend: low.backend };
	}
	if (spec.store !== undefined) {
		pim = pkg.Pim.open(spec.store, spec.ns || null, spec.opts || {});
		return { store: pim.storeUri };
	}
	return {};
});

for (const op of spec.ops || []) {
	if (!opened && op.op !== "identity") {
		out({ ok: false, error: { code: "not_opened", message: "open failed" } });
		continue;
	}
	switch (op.op) {
		case "identity":
			attempt(() => pkg.nativeIdentity());
			break;
		case "init":
			attempt(() => pim.init(op.dir, op.app, op.args || null));
			break;
		case "verb": {
			const name = op.name.replace(/_([a-z])/g, (_, c) => c.toUpperCase());
			attempt(() => (op.args === undefined ? pim[name]() : pim[name](op.args)));
			break;
		}
		case "run":
			attempt(() => pim.run(op.command, op.args || null, op.by || null));
			break;
		case "loop_create": {
			const ids = [];
			attempt(() => {
				for (let i = 0; i < op.n; i++) {
					ids.push(pim.run("create", { title: `${op.prefix}-${i}` }).node.id);
				}
				return { ids };
			});
			break;
		}
		case "low_create":
			attempt(() => low.create(op.kind, op.props || null, null));
			break;
		case "low_get":
			attempt(() => low.get(op.id));
			break;
		case "low_apply":
			attempt(() => low.apply(op.mutations, null));
			break;
		case "sleep_ms":
			attempt(() => {
				Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, op.ms);
				return null;
			});
			break;
		default:
			out({ ok: false, error: { code: "bad_op", message: op.op } });
	}
}
