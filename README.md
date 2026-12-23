# SkillIsland

**English** | [简体中文](./README.zh-CN.md)

**SkillIsland** (*Skill 灵动岛*) is a lightweight (~6 MB single-file portable) Windows desktop **Dynamic Island** utility for discovering, inspecting, reusing, installing, and managing AI Agent skills across your machine. It scans installed skills from multiple AI agents, automatically resolves their upstream GitHub repositories and full `README` documentation, and lets you reuse prompts or install skills across agents locally.

> **Note**: The application UI and Windows NSIS setup wizard are currently in Simplified Chinese.

## Download & Installation

Download the latest Windows 10 / 11 x64 builds from [GitHub Releases](https://github.com/wuxutian2-bot/skill-dock/releases):

- **Installer (Recommended)**: `SkillIsland-1.1.1-Windows-x64-Test-Setup.exe` (or `SkillIsland-1.1.1-Windows-x64-Setup.exe` when built locally via `npm run package:windows`).
  - Double-click to run the setup wizard, then launch **SkillIsland** from the Start Menu. Uninstall via **Windows Settings → Apps → SkillIsland**.
  - Before installing, the setup checks for the **Visual C++ x64 Redistributable** and **Microsoft Edge WebView2 Runtime**. Already-installed components are skipped. If either is missing, the installer downloads it from Microsoft via Windows PowerShell, verifies Microsoft's digital signature and filename, installs it automatically, and re-checks. Keep an internet connection active; Windows may request administrator elevation.
  - If prerequisite installation fails, retry or manually install [Visual C++ x64](https://aka.ms/vc14/vc_redist.x64.exe) and [WebView2 Runtime](https://developer.microsoft.com/en-us/microsoft-edge/webview2/) before running the setup again.
- **Portable**: `SkillIsland-1.1.1-Windows-x64-Test-Portable.exe` (or `SkillIsland.exe` for local single-file builds).
  - Standalone single-file executable—no installation needed. Requires the Visual C++ x64 Redistributable and WebView2 Runtime to already be present on the system.
  - Both installer and portable builds share the same per-user config and cache directory (`%LOCALAPPDATA%\SkillIsland\`).

> **Self-Signed Test Build Notice**: The binaries currently published on GitHub Releases are **self-signed test builds** (`CN=SkillIsland Test Only`). Windows may show an untrusted certificate chain or Microsoft Defender SmartScreen warning on other machines—this is expected for self-signed builds. Please verify the SHA-256 checksums listed on the release page after downloading.

### Interactions & Shortcuts

- **Top Dynamic Island Pill**: Docks at the top center of the screen and displays the deduplicated count of local skills. The transparent window hugs the pill dimensions so it does not block clicks on other apps. Drag horizontally by the left grip dot to reposition.
- **`Alt + S`** or **Click the pill**: Smoothly expand or collapse the panel (hover-to-expand can be enabled in Settings).
- **`Esc`** or **Click outside the window**: Automatically collapse back to the top pill (click `📌` in the top-right corner to pin the panel so focus loss will not collapse it).
- **`↑` / `↓` Arrow Keys**: Quickly navigate through skills and preview their details.
- **System Tray Menu**: Expand/collapse, rescan local skills, center island position, open cache & config directory, quit.

## Key Features

1. **Multi-Agent Scanning, Deduplication, Search & Filtering**:
   - Automatically discovers skills across 10+ directories—including `.agents`, `.claude`, `.codex`, `.qoder`, `.cc-switch`, `.gemini/antigravity`, `builtin`, `plugins`, `.cursor`, `.croli`, and user-configured custom directories.
   - Parses `SKILL.md` and `_meta.json`, detects symlinks and NTFS directory junctions, and merges duplicate installations across agents into a single unified entry.
   - Supports instant keyword search, per-agent filtering, and live Markdown preview for both GitHub READMEs and local `SKILL.md` files.
2. **GitHub Provenance & Full README Lookup**:
   - Reuses your local `gh` CLI authentication in memory (never written to disk) and automatically respects Windows system proxy settings.
   - Resolves upstream repositories in priority order: local cache → `.git/config` and explicit GitHub links in `SKILL.md` → smart GitHub search ranked by skill name, agent/skill ecosystem relevance, and star count, then fetches repository metadata and the full Markdown README.
   - Switch between top candidate repositories in one click, or manually bind an `owner/repo` or GitHub URL permanently.
   - Results are cached locally at `%LOCALAPPDATA%\SkillIsland\store.json`.
3. **Built-in Chinese Translation & Persistent Cache**:
   - Works out of the box without an API key using Bing Translate with MyMemory fallback to translate English skill summaries, GitHub repo descriptions, READMEs, and local `SKILL.md` files into Simplified Chinese, stored in a persistent local cache.
   - Preserves code blocks, shell commands, and links intact when translating Markdown; supports one-click batch translation of summaries from the top bar and instant **Original / Chinese** toggling in the detail view.
   - Optionally configure a custom OpenAI-compatible API (e.g., DeepSeek or GPT) in Settings for LLM-powered technical documentation translation.
4. **Cross-Agent Reuse & Prompt Copying**:
   - Click **Copy Prompt** to copy a ready-to-use prompt instructing another agent session to reference the local skill documentation.
   - Use the adjacent dropdown menu to copy raw `SKILL.md` content, and—when matched to a repository—copy the GitHub URL or install command.
   - For persistent cross-agent installation, click **Install to Other Agents**. Installation reads local files directly without contacting GitHub or running external install scripts.

## Cross-Agent Local Installation

1. Select a skill that contains a standard `SKILL.md`, click **Install to Other Agents**, and verify the source path and version.
2. Check one or more target agents. Click **Paths** in the top-right corner to inspect full source and destination paths. A **"New directory"** indicator means the target folder does not exist yet (SkillIsland does not install the agent itself). Existing skills or folders with the same name are never overwritten.
3. Choose **Independent Copy** (recommended) to create an independently maintainable copy, or **Shared Link** to create an NTFS directory junction pointing to the source directory (edits stay in sync, while moving or deleting the source breaks the link).
4. Confirm to install targets one by one and automatically trigger a rescan. Newly installed directories can be opened directly from the completion screen. Start a new session in the target agent (or restart it if needed) to discover the newly installed skill.

Selecting **`Codex · Agents Shared`** writes to the [Codex user-level skills directory](https://developers.openai.com/codex/skills/) `%USERPROFILE%\.agents\skills`, which other agents reading that directory can also discover. Filtering by Codex merges `.agents\skills` and `.codex\skills` with deduplication; displayed counts reflect skills scanned by SkillIsland.

For example, installing Antigravity's `agy-customizations` into Codex copies the customization guide and companion documentation. Native plugins, UI components, tool permissions, hooks, and MCP servers are not migrated automatically, and external runtimes or dependencies (such as Python or Node.js) must be configured separately.

**Safety Notes**: Only install skills from trusted sources. Independent Copy skips common local credential files, VCS metadata directories, virtual environments, and dependency folders, though it cannot detect every secret written inside prose or scripts. Shared Link exposes the entire source directory and is automatically disabled when common sensitive config files are detected. SkillIsland never executes scripts bundled inside a skill during installation.

## Safe Skill Deletion

- Clicking **Delete** next to a specific install location in the `SKILL.md` view pre-selects only that location. The bottom trash button opens batch deletion, where multi-location installs and single built-in skills are unchecked by default. Press `Esc` to cancel.
- Regular directories default to moving into the **Windows Recycle Bin**. Unchecking that option switches the confirmation action to **Permanent Delete**. Both modes apply to the entire skill directory and its contents. Symlinks and directory junctions remove only the link itself and do not go to the Recycle Bin.
- To preserve a shared source directory, select only the links you want to remove. SkillIsland blocks deleting a source directory that is still referenced by another scanned installation (references outside scanned directories cannot be detected automatically).

## Local Development, Testing & Packaging

Prerequisites: Node.js / npm, Rust `1.88+`, and Windows x64 (for NSIS installer packaging).

```powershell
# Install dependencies and build the frontend
npm install
npm run build

# Build the Windows x64 NSIS installer and SHA-256 checksum into release/<version>/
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
├── src/                     # Frontend UI, search/filter, Markdown preview, cross-agent install modal
├── src-tauri/
│   ├── src/                 # Rust backend: scanner, GitHub lookup, translation, install/deletion, island window & tray
│   ├── installer/           # Windows NSIS prerequisite checks (VC++ x64 & WebView2 Runtime)
│   └── tauri.conf.json      # Tauri app & Windows NSIS bundle configuration
├── scripts/                 # Windows release staging (SHA-256) and local test-signing scripts
└── docs/                    # Design notes and plans
```

## License

Licensed under the [Apache License 2.0](./LICENSE).
