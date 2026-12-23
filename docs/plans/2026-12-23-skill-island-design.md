# Skill Island (技能灵动岛) Design Document

Date: 2026-12-23
Workspace: `e:\skill整理器`

## 1. Goal

Build a lightweight portable Windows `.exe` (`SkillIsland.exe`) styled as a desktop Dynamic Island. Double-clicking opens a top-center floating pill showing installed local AI Agent skills across all local agent directories, expands into a searchable panel explaining what each skill does, prioritizes locating the skill's GitHub repository and full README/annotations, caches results locally, and offers one-click copy/reuse actions for other agents.

## 2. Architecture

- **Framework**: Tauri v2 (Rust backend + native Windows WebView2 frontend, Vite + TypeScript)
- **Single-file portable deliverable**: `SkillIsland.exe` (~5–8 MB, no installer required, uses built-in Windows WebView2)

### Rust Backend (`src-tauri/src/`)
1. `scanner.rs`
   - Auto-discovers standard agent skill roots under `%USERPROFILE%`:
     - `.agents/skills` (Agents)
     - `.claude/skills` (Claude)
     - `.codex/skills` (Codex)
     - `.qoder/skills` (Qoder)
     - `.cc-switch/skills` (CC-Switch)
     - `.gemini/antigravity/skills` (Antigravity)
     - `.gemini/antigravity/builtin/skills` (Antigravity Builtin)
     - `.gemini/config/plugins/*/skills` (Antigravity Plugins)
     - `.cursor/skills` (Cursor)
     - `.openclaw/skills` (OpenClaw)
     - `.opencode/skills` (OpenCode)
     - `.trae/skills` (Trae)
     - `.croli/skills`, `.dsh/skills`, `.grok/skills`, `.workbuddy-ai/skills`
     - Plus user-configured custom directories
   - Parses `SKILL.md` YAML frontmatter (`name`, `description`) + body, `_meta.json` (`slug`, `version`, `publishedAt`), `.git/config` remotes, and detects Windows junctions/symlinks.
   - Normalizes slugs/names (e.g., stripping trailing `-1.0.1` version suffixes for deduplication) and merges multi-agent installations into unified `SkillEntry` records while preserving all per-agent installation paths.

2. `github.rs`
   - Four-tier lookup strategy:
     1. Persistent cache hit (`%LOCALAPPDATA%\SkillIsland\cache.json`, 7-day TTL, user manual bindings never expire).
     2. Explicit GitHub repo extraction from `.git/config`, `SKILL.md`, and `_meta.json`.
     3. GitHub Search API lookup (`repositories` + `code` with `SKILL.md` / `skill` heuristics), scored by name/slug match, skill relevance, stars, and recency, returning top 5 candidates + primary match full README.
     4. Optional in-memory `gh auth token` reuse (never logged or written to disk) with graceful unauthenticated fallback and browser search URL fallback.

3. `store.rs`
   - Persists user settings (`customDirs`, `hoverExpand`, `pillX`, `hotkey`, `pinned`), GitHub lookup cache, and user manual GitHub bindings under `%LOCALAPPDATA%\SkillIsland\`.

4. `island.rs` & `lib.rs`
   - Frameless, transparent, always-on-top Dynamic Island window.
   - Collapsed pill (`268x42` logical px, top-center or user-dragged X position) so clicks outside pass cleanly to underlying apps.
   - Expanded panel (`900x580` logical px, clamped inside current monitor work area).
   - Global shortcut `Alt+S` toggle, Esc/blur auto-collapse (unless pinned), system tray icon with menu (Show/Hide, Rescan, Open Cache Folder, Quit).

### Frontend (`src/`)
- Pure TypeScript + CSS + `marked` + `dompurify` (zero heavy UI framework bloat).
- Compact obsidian pill with breathing indicator, skill count, quick expand trigger, and drag handle.
- Expanded 2-column island panel:
  - Header: search box, agent filter chips, pin toggle, rescan, settings modal.
  - Left pane: virtual-smooth skill cards with version, deduplicated agent badges, GitHub badge, and concise description.
  - Right pane: GitHub Annotations tab (repo card, stars, topics, candidate switcher, manual URL bind, sanitized Markdown README) & Local `SKILL.md` tab (install paths, open-in-Explorer, local Markdown).
  - Footer reuse bar: Copy GitHub URL, Copy Cross-Agent Install/Prompt Command, Copy Local Path/Content, Open Folder.
