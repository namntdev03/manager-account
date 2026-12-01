// Kiểm tra cú pháp (sh -n) cho các script shell nhúng trong file Rust (khối r###"..."###).
// Chạy: node scripts/check-embedded-sh.mjs
import { readFileSync, readdirSync } from "node:fs";
import { spawnSync } from "node:child_process";

const dir = new URL("../src-tauri/src/", import.meta.url);
let bad = 0, total = 0;
for (const f of readdirSync(dir).filter((n) => n.endsWith(".rs"))) {
  const src = readFileSync(new URL(f, dir), "utf8");
  for (const m of src.matchAll(/r###"([\s\S]*?)"###/g)) {
    total++;
    const r = spawnSync("sh", ["-n"], { input: m[1] });
    if (r.status !== 0) {
      bad++;
      const line = src.slice(0, m.index).split("\n").length;
      console.error(`✗ ${f}:${line}\n${r.stderr}`);
    }
  }
}
console.log(`${total - bad}/${total} script shell hợp lệ`);
process.exit(bad ? 1 : 0);
