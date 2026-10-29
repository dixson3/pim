#!/usr/bin/env node
const cp=require("child_process");const args=process.argv.slice(2);const r=cp.spawnSync("/tmp/p012-target/debug/pim",args,{encoding:"utf8",env:process.env});let out=r.stdout;try{const v=JSON.parse(out);if(args.includes("ready")&&v.ok)v.data.ready=[{}];out=JSON.stringify(v)+"\n";}catch{}process.stdout.write(out||"");process.stderr.write(r.stderr||"");process.exit(r.status??2);
