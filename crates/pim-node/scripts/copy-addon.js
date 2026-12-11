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
// Replace the inode. On macOS, overwriting a previously loaded addon in
// place can leave the kernel using its prior code signature on the next load.
const staging = fs.mkdtempSync(path.join(dir, ".pim-addon-"));
try {
	const next = path.join(staging, "pim.node");
	fs.copyFileSync(path.join(dir, built[0].n), next);
	fs.renameSync(next, path.join(dir, "pim.node"));
} finally {
	fs.rmSync(staging, { recursive: true, force: true });
}
