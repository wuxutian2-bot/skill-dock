// Run on the release machine after collecting and code-signing the final assets.
import { createHash, createPrivateKey, createPublicKey, generateKeyPairSync, sign } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join } from "node:path";

const keyFile = process.env.SKILL_ISLAND_UPDATE_KEY_FILE ||
  join(homedir(), ".config", "SkillIsland-release", "update-key.pem");
const pubFile = "src-tauri/update.pub";
const pub = key => Buffer.from(createPublicKey(key).export({format:"jwk"}).x, "base64url").toString("base64");
if (process.argv[2] === "--init") {
  if (existsSync(pubFile) || existsSync(keyFile)) throw Error("Refusing to replace an existing update key.");
  const { privateKey } = generateKeyPairSync("ed25519");
  mkdirSync(dirname(keyFile), { recursive: true, mode: 0o700 });
  writeFileSync(keyFile, privateKey.export({format:"pem", type:"pkcs8"}), {flag:"wx",mode:0o600});
  writeFileSync(pubFile, pub(privateKey) + "\n", {flag:"wx"});
  console.log("Created release key outside the project. Back up", keyFile);
} else if (process.argv.includes("--if-key") && !existsSync(keyFile)) {
  console.log("No local release key. Skipping update signatures for this test build.");
} else {
  const key = createPrivateKey(readFileSync(keyFile));
  if (key.asymmetricKeyType !== "ed25519" || pub(key) !== readFileSync(pubFile, "utf8").trim()) {
    throw Error("Update signing key does not match src-tauri/update.pub");
  }
  const {version} = JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8"));
  const dir = join("release",version);
  const windowsTest = process.argv.includes("--windows-test");
  const names = [
    ...["Setup", "Portable"].map(kind => `Windows-x64-${windowsTest ? "Test-" : ""}${kind}.exe`),
    "macOS-Universal-Test.dmg", "macOS-Universal.dmg",
    "Ubuntu-24.04-amd64.deb", "Ubuntu-24.04-arm64.deb",
  ];
  const signatures = {};
  for (const suffix of names) {
    const name = "SkillIsland-" + version + "-" + suffix;
    const file = [join(dir,name), join(dir,"self-signed-test",name)].find(existsSync);
    if (windowsTest && !file && suffix.startsWith("Windows-")) throw Error("Missing " + name);
    if (!file) continue;
    const bytes = readFileSync(file);
    const digest = createHash("sha256").update(bytes).digest("hex");
    const signature = sign(null, Buffer.from(name + "\nsha256:" + digest), key).toString("base64");
    signatures[name] = { size: bytes.length, signature };
    console.log("Signed", file);
  }
  if (!Object.keys(signatures).length) throw Error("No release assets to sign");
  const manifest = join(dir,"SkillIsland-updates.json");
  writeFileSync(manifest, JSON.stringify(signatures, null, 2) + "\n");
  console.log("Include this file in the GitHub release:", manifest);
}
