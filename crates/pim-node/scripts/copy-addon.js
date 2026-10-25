// Copy the platform-suffixed addon that `napi build --platform` just wrote
// (`pim.<platform>-<arch>[-abi].node`) to the stable name `pim.node`, which
// the parity harness and `node -e 'require("./pim.node")'` load directly.
// The generated `index.js` loader keeps loading the suffixed file.
"use strict";

const fs = require("node:fs");
const path = require("node:path");

const dir = path.resolve(__dirname, "..");
const built = fs
	.readdirSync(dir)
	.filter((n) => /^pim\..+\.node$/.test(n))
	.map((n) => ({ n, t: fs.statSync(path.join(dir, n)).mtimeMs }))
	.sort((a, b) => b.t - a.t);
if (built.length === 0) {
	console.error("copy-addon: no pim.<platform>.node found; did `napi build --platform` run?");
	process.exit(1);
}
fs.copyFileSync(path.join(dir, built[0].n), path.join(dir, "pim.node"));
