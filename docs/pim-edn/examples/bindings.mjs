// Node example for docs/pim-edn/operations.md (MIT, James Dixson).
// Usage: node docs/pim-edn/examples/bindings.mjs ADDON WORKDIR
//   ADDON   path to the built pim-node addon (crates/pim-node/pim.node)
//   WORKDIR an empty scratch directory holding a copy of storage-plan.edn
import { createRequire } from "node:module";
const require = createRequire(import.meta.url);
const [addon, cwd] = process.argv.slice(2);
const { doc } = require(addon);
const opts = { actor: "alice", replica: "r-docs", cwd };

const show = (label, value) => console.log(label, JSON.stringify(value));
show("instantiate:", doc("instantiate", { definition: "storage-plan.edn", out: "plan.edn", "instance-id": "plan-1" }, opts));
show("ready:", doc("ready", { file: "plan.edn" }, opts).ready);
const claimed = doc("claim", { file: "plan.edn", alias: "research" }, opts);
show("claim written:", claimed.written);
try {
  doc("claim", { file: "plan.edn", alias: "research" }, { ...opts, actor: "bob" });
} catch (e) {
  show("second claimer:", { code: e.code, exitCode: e.exitCode, document_code: e.details?.document_code ?? null, message: e.message });
}
try {
  doc("ready", { file: "plan.edn", colour: "blue" }, opts);
} catch (e) {
  show("unknown key:", { code: e.code, message: e.message });
}
