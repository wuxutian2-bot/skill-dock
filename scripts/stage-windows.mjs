import { createHash } from "node:crypto";
import { copyFileSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

// npm runs this from the project root after the NSIS build succeeds.
const { productName, version } = JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8"));
const source = join("src-tauri", "target", "release", "bundle", "nsis",
  `${productName}_${version}_x64-setup.exe`);
const filename = `${productName}-${version}-Windows-x64-Setup.exe`;
const dir = join("release", version);
const installer = join(dir, filename);
mkdirSync(dir, { recursive: true });
copyFileSync(source, installer);
const hash = createHash("sha256").update(readFileSync(installer)).digest("hex");
writeFileSync(installer + ".sha256", `${hash}  ${filename}\n`);
console.log(installer, hash);
