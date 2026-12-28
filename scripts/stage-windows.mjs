import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

// npm runs this from the project root after the NSIS build succeeds.
const { productName, version } = JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8"));
const source = join("src-tauri", "target", "release", "bundle", "nsis",
  `${productName}_${version}_x64-setup.exe`);
const dir = join("release", version);
mkdirSync(dir, { recursive: true });
for (const [kind, path] of [
  ["Setup", source],
  ["Portable", join("src-tauri", "target", "release", "skill-island.exe")],
]) {
  const filename = `${productName}-${version}-Windows-x64-${kind}.exe`;
  const destination = join(dir, filename);
  copyFileSync(path, destination);
  const hash = createHash("sha256").update(readFileSync(destination)).digest("hex");
  writeFileSync(destination + ".sha256", `${hash}  ${filename}\n`);
  console.log(destination, hash);
}
execFileSync(process.execPath, ["scripts/sign-updates.mjs", "--if-key"], { stdio: "inherit" });
