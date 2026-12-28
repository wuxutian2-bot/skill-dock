import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const { productName, version } = JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8"));
const target = resolve(process.env.CARGO_TARGET_DIR || "src-tauri/target");
const output = resolve("release", version);
mkdirSync(output, { recursive: true });
const run = (cmd, ...args) => execFileSync(cmd, args, { stdio: "inherit" });
let filename;
if (process.argv[2] === "macos" && process.platform === "darwin") {
  const app = join(target, "universal-apple-darwin/release/bundle/macos", productName + ".app");
  const executable = execFileSync("plutil", ["-extract", "CFBundleExecutable", "raw", "-o", "-", join(app, "Contents/Info.plist")], {encoding: "utf8"}).trim();
  run("lipo", join(app, "Contents/MacOS", executable), "-verify_arch", "arm64", "x86_64");
  run("codesign", "--verify", "--deep", "--strict", app);
  filename = productName + "-" + version + "-macOS-Universal-Test.dmg";
  const staging = mkdtempSync(join(tmpdir(), "skill-island-dmg-"));
  try {
    run("ditto", app, join(staging, productName + ".app"));
    symlinkSync("/Applications", join(staging, "Applications"));
    run("hdiutil", "create", "-ov", "-fs", "HFS+", "-format", "UDZO", "-volname", productName,
        "-srcfolder", staging, join(output, filename));
    run("hdiutil", "verify", join(output, filename));
  } finally {
    rmSync(staging, { recursive: true, force: true });
  }
} else if (process.argv[2] === "ubuntu" && process.platform === "linux") {
  const arch = {x64: "amd64", arm64: "arm64"}[process.arch];
  if (!arch) throw new Error("Unsupported CPU: " + process.arch);
  filename = productName + "-" + version + "-Ubuntu-24.04-" + arch + ".deb";
  const deb = join(target, "release/bundle/deb", productName + "_" + version + "_" + arch + ".deb");
  run("dpkg-deb", "--info", deb);
  copyFileSync(deb, join(output, filename));
} else {
  throw new Error("Run the packaging command on the matching OS");
}
const digest = createHash("sha256").update(readFileSync(join(output, filename))).digest("hex");
writeFileSync(join(output, filename + ".sha256"), digest + "  " + filename + "\n");
console.log(filename, digest);
run(process.execPath, "scripts/sign-updates.mjs", "--if-key");
