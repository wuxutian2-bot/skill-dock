# SkillIsland

**English** | [简体中文](./README.zh-CN.md)

**SkillIsland** (*Skill 灵动岛*) is a cross-platform desktop **Dynamic Island** utility for discovering and managing AI agent skills across Windows, macOS, and Ubuntu. It scans local skills, looks up their GitHub documentation, and lets you reuse prompts or install skills across agents. Alongside Windows, it provides macOS (Universal) and Ubuntu 24.04 (x86-64) test builds with the same interface.

> **Note**: The application UI and Windows NSIS setup wizard are currently in Simplified Chinese.

## Download & Installation

### In-app updates starting with 1.4.0

SkillIsland checks the [latest stable GitHub release](https://github.com/wuxutian2-bot/skill-dock/releases/latest) at startup (falling back to the release redirect if the GitHub API is rate-limited). When the pill shows **有新版**, expand it and click **更新至 v…** to download, verify, install, and restart. You can also open **设置 → 软件更新** to check manually, retry, or open **发布记录**. Checking sends no local skill inventory and downloads no package until you click.

Before installing, SkillIsland verifies the downloaded package's size, SHA-256 digest, and Ed25519 signature in `SkillIsland-updates.json` against the built-in public key; any verification failure stops installation. Updating preserves your settings, cache, and local skills. Versions through 1.3.1 require one manual upgrade. On Windows, the installer keeps the existing install location, while portable builds replace the executable in place with a `.exe.skillisland-previous` backup and automatic rollback on launch failure. macOS requires a writable app directory (with `codesign` verification and rollback on launch failure). Ubuntu requests system authorization (`pkexec`) for APT. If a release lacks the matching platform asset or signature manifest, **查看** opens the release page.

Maintainers can follow the [release signing instructions](docs/updates.md).

### macOS and Ubuntu test packages

Download the artifact for your platform from a successful [Desktop test packages run](https://github.com/wuxutian2-bot/skill-dock/actions/workflows/desktop-test.yml). Extract the archive to find the package and its SHA-256 checksum. These builds do not publish a release.

| Desktop | Installation | Toggle |
| --- | --- | --- |
| macOS 13+, Apple silicon and Intel | Open `SkillIsland-1.4.0-macOS-Universal-Test.dmg`, drag SkillIsland into Applications, and launch it there. | ⌥⌘S |
| Ubuntu 24.04 x86-64 | Run `sudo apt install ./SkillIsland-1.4.0-Ubuntu-24.04-amd64.deb` from the download folder and open SkillIsland from the application menu. | Alt+S |

The Mac build uses an ad hoc signature and has no Apple notarization. Gatekeeper may block it. APT downloads missing runtime dependencies on Ubuntu. The app prefers XWayland in Wayland sessions. Positioning, tray integration and shortcuts depend on the desktop environment. You can always click the pill and exit from Settings.

Settings live in `~/Library/Application Support/SkillIsland/` on macOS and normally in `~/.local/share/SkillIsland/` on Ubuntu. Both platforms support `~/` in custom paths, use `~/.agents/skills` for shared Codex installs, and use symlinks for linked installs.

### Windows

Download the latest Windows 10 / 11 x64 builds from [GitHub Releases](https://github.com/wuxutian2-bot/skill-dock/releases):

- **Installer (Recommended)**: `SkillIsland-1.4.0-Windows-x64-Test-Setup.exe` (or `SkillIsland-1.4.0-Windows-x64-Setup.exe` when built locally via `npm run package:windows`).
  - Double-click to run the setup wizard, then launch **SkillIsland** from the Start Menu. Uninstall via **Windows Settings → Apps → SkillIsland**.
  - Before installing, the setup checks for the **Visual C++ x64 Redistributable** and **Microsoft Edge WebView2 Runtime**. Already-installed components are skipped. If either is missing, the installer downloads it from Microsoft via Windows PowerShell, verifies Microsoft's digital signature and filename, installs it automatically, and re-checks. Keep an internet connection active; Windows may request administrator elevation.
  - If prerequisite installation fails, retry or manually install [Visual C++ x64](https://aka.ms/vc14/vc_redist.x64.exe) and [WebView2 Runtime](https://developer.microsoft.com/en-us/microsoft-edge/webview2/) before running the setup again.
- **Portable**: `SkillIsland-1.4.0-Windows-x64-Test-Portable.exe` (or `SkillIsland.exe` for local single-file builds).
  - Standalone single-file executable—no installation needed. Requires the Visual C++ x64 Redistributable and WebView2 Runtime to already be present on the system.
  - Both installer and portable builds share the same per-user config and cache directory (`%LOCALAPPDATA%\SkillIsland\`).

> **Self-Signed Test Build Notice**: The binaries currently published on GitHub Releases are **self-signed test builds** (`CN=SkillIsland Test Only`). Windows may show an untrusted certificate chain or Microsoft Defender SmartScreen warning on other machines—this is expected for self-signed builds. Please verify the SHA-256 checksums listed on the release page after downloading.

### Interactions & Shortcuts

- **Top Dynamic Island Pill**: Docks at the top center of the screen and displays the deduplicated count of local skills. The transparent window hugs the pill dimensions so it does not block clicks on other apps. Drag horizontally by the left grip dot to reposition.
- **Click the pill**, press **Alt+S** on Windows or Ubuntu, or press **⌥⌘S** on macOS to toggle the panel.
- **`Esc`** or **Click outside the window**: Automatically collapse back to the top pill (click `📌` in the top-right corner to pin the panel so focus loss will not collapse it).
- **`↑` / `↓` Arrow Keys**: Quickly navigate through skills and preview their details.
- **System Tray Menu**: Expand/collapse, rescan local skills, center island position, open cache & config directory, quit.

## Key Features

1. **Multi-Agent Scanning, Deduplication, Search & Filtering**:
   - Automatically discovers skills across 10+ directories—including `.agents`, `.claude`, `.codex`, `.qoder`, `.cc-switch`, `.gemini/antigravity`, `builtin`, `plugins`, `.cursor`, `.croli`, `.dsh`, `.workbuddy-ai`, `.grok`/`.grokbot`, app built-in packages, and user-configured custom directories.
   - Parses `SKILL.md` and `_meta.json`, detects symlinks and NTFS directory junctions, and merges duplicate installations across agents into a single unified entry.
   - Supports instant keyword search, per-agent filtering, and live Markdown preview for both GitHub READMEs and local `SKILL.md` files.
2. **GitHub Provenance & Full README Lookup**:
   - Reuses your local `gh` CLI authentication in memory (never written to disk) and automatically respects Windows system proxy settings.
   - Resolves upstream repositories in priority order: local cache → `.git/config` and explicit GitHub links in `SKILL.md` → smart GitHub search ranked by skill name, agent/skill ecosystem relevance, and star count, then fetches repository metadata and the full Markdown README.
   - Switch between top candidate repositories in one click, or manually bind an `owner/repo` or GitHub URL permanently.
   - Results are cached locally in the per-user data directory (`%LOCALAPPDATA%\SkillIsland\store.json` on Windows, `~/Library/Application Support/SkillIsland/store.json` on macOS, and `~/.local/share/SkillIsland/store.json` on Ubuntu).
3. **Built-in Chinese Translation & Persistent Cache**:
   - Works out of the box without an API key using Bing Translate with MyMemory fallback to translate English skill summaries, GitHub repo descriptions, READMEs, and local `SKILL.md` files into Simplified Chinese, stored in a persistent local cache.
   - Preserves code blocks, shell commands, and links intact when translating Markdown; supports one-click batch translation of summaries from the top bar and instant **Original / Chinese** toggling in the detail view.
   - Optionally configure a custom OpenAI-compatible API (e.g., DeepSeek or GPT) in Settings for LLM-powered technical documentation translation.
4. **Cross-Agent Reuse & Prompt Copying**:
   - Click **Copy Prompt** to copy a ready-to-use prompt instructing another agent session to reference the local skill documentation.
   - Use the adjacent dropdown menu to copy raw `SKILL.md` content, and—when matched to a repository—copy the GitHub URL or install command.
   - For persistent cross-agent installation, click **Install to Other Agents**. Installation reads local files directly without contacting GitHub or running external install scripts.

## Built-in Skills

Standard scans check local skill folders and app packages for WorkBuddy, DeepSeek Harness (DSH), Croli, and Grok Bot, even with deep scanning disabled. On Windows, SkillIsland checks installation records and standard program folders to locate the apps; on macOS and Ubuntu, it checks standard application directories (`/Applications`, `~/Applications`, and `/opt`). It prefers WorkBuddy's active version, including its built-in plugins, and uses Croli's local manifest to identify managed skills. Online-only skills are outside the scan.

Agent filters count each skill identifier once. The `SKILL.md` tab lists all locations. Locations marked **内置 · 只读** (built-in, read-only) are protected from deletion in SkillIsland, while separate copies and links can still be managed individually. Documents packed in `app.asar` support preview and text copying only, and cannot be installed directly to other agents. Refresh after an app update to discover changes.

## Project Skills and Deep Scanning (1.3.0)

Select **项目** to search by project name, path, or skill name. A project selector appears when several workspaces contain skills. Each project and the global library keep separate entries for skills with the same name.

At startup, SkillIsland shows standard locations first, then scans projects in the background. It reads local workspace indexes from Codex, Claude, Gemini, and editors such as VS Code, Cursor, and Antigravity. It also checks immediate children of common development folders and, on Windows, local fixed drive roots. For other locations, add the project root under **设置 → 额外扫描目录**.

Deep scanning is on by default under **设置 → 深度扫描**. Refresh reuses unchanged directory listings during the session and rereads manifests. Turn it off to use standard and manually configured locations only. The search covers up to 10 levels, 6,000 directories per project, and 45,000 directories overall. It skips directory links, common dependency folders, caches, temporary folders, virtual environments, and additional manifests larger than 2 MiB.

The project count includes third-party sources. **其中第三方** filters by path hints such as `vendor`, `third_party`, and `*-source`. These labels are estimates. For matching names or identifiers, comparison covers only `SKILL.md` content, ignoring line ending differences and surrounding whitespace. Scripts and attachments may differ. Use a file manager to delete folders found only by deep scanning. A manifest at the project root is preview-only to avoid installing the entire project.

Project entries open the local `SKILL.md`. GitHub lookup and translation require a manual action. Choose **安装到其他 Agent** and click **安装** next to an agent to copy the skill into its user-level directory. The resulting global copy uses the usual global lookup and translation settings.

## Cross-Agent Local Installation

1. Select a skill that contains a standard `SKILL.md`, click **Install to Other Agents**, and verify the source path and version.
2. Check one or more target agents. Click **Paths** in the top-right corner to inspect full source and destination paths. A **"New directory"** indicator means the target folder does not exist yet (SkillIsland does not install the agent itself). Existing skills or folders with the same name are never overwritten.
3. Choose **Independent Copy** (recommended) to create an independently maintainable copy, or **Shared Link** to create an NTFS directory junction (Windows) or symlink (macOS / Ubuntu) pointing to the source directory (edits stay in sync, while moving or deleting the source breaks the link).
4. Confirm to install targets one by one and automatically trigger a rescan. Newly installed directories can be opened directly from the completion screen. Start a new session in the target agent (or restart it if needed) to discover the newly installed skill.

Selecting **`Codex · Agents Shared`** writes to the [Codex user-level skills directory](https://developers.openai.com/codex/skills/) (`%USERPROFILE%\.agents\skills` on Windows, `~/.agents/skills` on macOS and Ubuntu), which other agents reading that directory can also discover. Filtering by Codex merges `.agents/skills` and `.codex/skills` with deduplication; displayed counts reflect skills scanned by SkillIsland.

For example, installing Antigravity's `agy-customizations` into Codex copies the customization guide and companion documentation. Native plugins, UI components, tool permissions, hooks, and MCP servers are not migrated automatically, and external runtimes or dependencies (such as Python or Node.js) must be configured separately.

**Safety Notes**: Only install skills from trusted sources. Independent Copy skips common local credential files, VCS metadata directories, virtual environments, and dependency folders, though it cannot detect every secret written inside prose or scripts. Shared Link exposes the entire source directory and is automatically disabled when common sensitive config files are detected. SkillIsland never executes scripts bundled inside a skill during installation.

## Safe Skill Deletion

- Clicking **Delete** next to a specific install location in the `SKILL.md` view pre-selects only that location. The bottom trash button opens batch deletion, where multi-location installs and single built-in skills are unchecked by default. Press `Esc` to cancel.
- Regular directories go to the system Trash or Recycle Bin by default. A failed trash operation leaves the directory in place. Uncheck this option to explicitly choose **Permanent Delete**. Removing a symlink or junction removes only the link itself and skips the Trash.
- To preserve a shared source directory, select only the links you want to remove. SkillIsland blocks deleting a source directory that is still referenced by another scanned installation (references outside scanned directories cannot be detected automatically).

## Local Development, Testing & Packaging

Install Node.js 22, stable Rust, and the [Tauri build dependencies](https://v2.tauri.app/start/prerequisites/) for your OS. Run `npm ci` before packaging. Packages and SHA-256 checksums are written to `release/<version>/`.

```bash
# macOS with Xcode Command Line Tools
rustup target add aarch64-apple-darwin x86_64-apple-darwin
npm run package:macos

# Ubuntu 24.04
sudo apt install build-essential libwebkit2gtk-4.1-dev libayatana-appindicator3-dev libxdo-dev librsvg2-dev libssl-dev
npm run package:ubuntu
```

Use the following commands on Windows x64.

```powershell
# Install dependencies and build the frontend
npm install
npm run build

# Build the Windows x64 NSIS installer, portable executable, and SHA-256 checksums into release/<version>/
npm run package:windows

# Run Rust unit tests
cd src-tauri
cargo test

# Build the standalone single-file portable binary (output: src-tauri\target\release\skill-island.exe)
cd ..
npx tauri build --no-bundle
```

## Tech Stack & Project Structure

- **Tech Stack**: [Tauri 2](https://v2.tauri.app/) + Rust + TypeScript + Vite (`marked` & `DOMPurify` for safe Markdown rendering)
- **Project Layout**:

```text
.
├── .github/workflows/       # GitHub Actions CI for macOS Universal & Ubuntu 24.04 test packages
├── src/                     # Frontend UI, search/filter, Markdown preview, cross-agent install & update UI
├── src-tauri/
│   ├── src/                 # Rust backend: scanner, GitHub lookup, translation, install/deletion, auto-update, island window & tray
│   ├── installer/           # Windows NSIS prerequisite checks (VC++ x64 & WebView2 Runtime)
│   ├── update.pub           # Built-in Ed25519 public key for verifying in-app updates
│   └── tauri*.conf.json     # Tauri app & platform bundle configs (Windows NSIS, macOS DMG, Ubuntu DEB)
├── scripts/                 # Cross-platform release staging (SHA-256), update signing, Windows test-signing & Ubuntu smoke test
└── docs/                    # Design notes, plans & release update guide
```

## License

Licensed under the [Apache License 2.0](./LICENSE).
