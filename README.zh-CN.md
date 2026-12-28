# Skill 灵动岛 (`SkillIsland`)

[English](./README.md) | **简体中文**

**SkillIsland**（*Skill 灵动岛*）是一个跨平台桌面「灵动岛」工具（支持 Windows、macOS 与 Ubuntu），可以查看本机 AI Agent 安装的 Skills、搜索文档、复制提示词，并在不同 Agent 之间安装或共享本地 Skill。在保留 Windows 界面的基础上，现已提供 macOS（Universal）与 Ubuntu 24.04（x86-64）测试版。

## 下载与快速使用

### 软件更新（从 1.4.0 开始）

启动时，灵动岛在后台自动检查 [GitHub 最新正式版](https://github.com/wuxutian2-bot/skill-dock/releases/latest)（GitHub API 限流时自动回退至发布页跳转检查）。看到「有新版」后展开面板，点击「更新至 v…」即可下载、校验、安装并重启；也可以在「设置 → 软件更新」手动检查、重新检查或打开「发布记录」。只检查版本时不会下载软件包，也不会上传本机 Skill 清单。

安装前，灵动岛会按文件大小、SHA-256 摘要及内置公钥对 `SkillIsland-updates.json` 中的 Ed25519 签名进行校验，任何校验失败都会停止安装。升级过程会保留现有设置、缓存与本地 Skill。1.3.1 及更早版本需要先手动升级一次。Windows 安装版沿用原安装目录；便携版在原位置替换并保留 `.exe.skillisland-previous` 备份，新版启动失败时自动回滚。macOS 需要当前用户有权写入应用目录（校验 `codesign` 签名，启动失败时自动回滚），Ubuntu 通过系统授权（`pkexec`）调用 APT 安装 DEB。若发布页缺少对应平台的更新包或签名清单，可点击「查看」前往发布页。

发布者请参阅[更新签名与发布步骤](docs/updates.md)。

### macOS 和 Ubuntu 测试版

从 [GitHub Actions 构建记录](https://github.com/wuxutian2-bot/skill-dock/actions/workflows/desktop-test.yml) 选取成功的任务，下载对应系统的 Artifact 并解压。测试包不会自动发布到 Releases。

| 系统 | 安装与启动 | 快捷键 |
| --- | --- | --- |
| macOS 13 及以上，Apple 芯片和 Intel | 打开 `SkillIsland-1.3.1-macOS-Universal-Test.dmg`，把 SkillIsland 拖到「应用程序」，从那里启动 | ⌥⌘S |
| Ubuntu 24.04 桌面版，x86-64 | 在安装包目录执行下方命令，安装后在应用菜单中搜索 SkillIsland | Alt+S |

```bash
sudo apt install ./SkillIsland-1.3.1-Ubuntu-24.04-amd64.deb
```

macOS 测试版使用本地临时签名，未经 Apple Developer ID 签名和公证，系统可能阻止首次打开。应用使用透明窗口，面向直接分发。Ubuntu 使用 APT 安装依赖，可能需要联网。在 Wayland 会话中优先使用 XWayland，窗口位置、快捷键和托盘支持取决于桌面环境。可以直接点击胶囊展开，在「设置」中退出。

macOS 缓存位于 `~/Library/Application Support/SkillIsland/`，Ubuntu 默认位于 `~/.local/share/SkillIsland/`。这两个系统的 Codex 共享目录均为 `~/.agents/skills`。自定义路径支持 `~/`。共享链接使用符号链接。

### Windows

前往 [GitHub Releases](https://github.com/wuxutian2-bot/skill-dock/releases) 下载最新版本（当前提供 Windows 10 / 11 x64 安装版与便携版）：

- **安装版（推荐）**：`SkillIsland-1.3.1-Windows-x64-Test-Setup.exe`（本地通过 `npm run package:windows` 构建为 `SkillIsland-1.3.1-Windows-x64-Setup.exe`）。双击后按中文向导安装，完成后从开始菜单打开 SkillIsland；卸载时在 Windows「设置 → 应用」中选择 SkillIsland。
  - 安装程序会检测 x64 的 Visual C++ 运行库和 Microsoft Edge WebView2。已满足要求的组件会跳过；缺少组件时，安装程序会通过 Windows PowerShell 从微软下载，验证微软签名和文件名，再自动安装并重新检测。请保持联网，系统可能会要求管理员授权。
  - 安装失败时可按提示重试，或先手动安装 [Visual C++ x64](https://aka.ms/vc14/vc_redist.x64.exe) 和 [WebView2 Runtime](https://developer.microsoft.com/zh-cn/microsoft-edge/webview2/) 再运行安装包。
- **便携版**：`SkillIsland-1.3.1-Windows-x64-Test-Portable.exe`（本地单文件构建为 `SkillIsland.exe`）。无需安装，双击即用，但需要电脑上已有上述运行库。安装版和便携版共用当前用户的配置和缓存（`%LOCALAPPDATA%\SkillIsland\`）。

> **自签名测试版说明**：当前 GitHub Releases 中的安装版与便携版均为**自签名测试版**（签名主体：`CN=SkillIsland Test Only`）。在其他电脑上运行时，Windows 可能提示证书链不受信任或触发 Microsoft Defender SmartScreen 警告，属于正常现象；建议下载后核对 Release 页面附带的 SHA-256 校验值。

### 交互与快捷键

- **顶部灵动岛胶囊**：启动后停靠屏幕顶部中央，显示本机去重后的 Skill 数量；窗口紧贴胶囊尺寸，不遮挡其他软件点击。按住左侧小圆点可横向拖动位置。
- **点击胶囊**、Windows 和 Ubuntu 上的 **Alt+S** 或 Mac 上的 **⌥⌘S** 均可展开或收起面板。
- **`Esc`** 或 **点击窗口外部**：自动收起回顶部胶囊（点击右上角 `📌` 钉住后失焦不会收起）。
- **上下方向键 `↑` / `↓`**：快速切换 Skill 查看详情。
- **系统托盘右键菜单**：展开/收起、重新扫描、居中位置、打开缓存目录、退出。

## 核心功能

1. **多 Agent 自动扫描、筛选与搜索**：自动发现 `.agents`、`.claude`、`.codex`、`.qoder`、`.cc-switch`、`.gemini/antigravity`、`builtin`、`plugins`、`.cursor`、`.croli`、`.dsh`、`.workbuddy-ai`、`.grok`/`.grokbot` 等 10+ 目录、应用内置包及自定义目录；解析 `SKILL.md` 与 `_meta.json`，识别软链接/Junction，并将多端重复安装的 Skill 自动合并展示；支持按 Agent 筛选、关键词实时搜索以及 Markdown 详情预览。
2. **优先 GitHub 溯源与详细注解**：
   - 自动复用本机 `gh` 登录态（仅内存中读取，不落盘）并自动适配 Windows 系统代理。
   - 依次从缓存 → 本地 `.git/config` & `SKILL.md` 内显式链接 → GitHub 智能检索（结合名称、Agent/Skill 生态相关性与 Stars 打分）获取仓库信息与完整 Markdown README。
   - 支持一键切换 Top 候选仓库或手动输入 `owner/repo` / URL 永久绑定。
   - 缓存保存在当前用户数据目录中（Windows 为 `%LOCALAPPDATA%\SkillIsland\store.json`，macOS 为 `~/Library/Application Support/SkillIsland/store.json`，Ubuntu 默认为 `~/.local/share/SkillIsland/store.json`）。
3. **内置自动中文翻译 + 永久缓存**：
   - 无需配置 API Key，内置必应翻译 + MyMemory 直连双引擎兜底，打开面板自动将英文 Skill 简介、GitHub 仓库简介与详细 README / 本地 `SKILL.md` 翻译成简体中文并本地缓存。
   - 翻译 Markdown 时自动保护代码块、终端命令和链接原样不被破坏；支持顶栏 **翻译** 一键翻译所有英文简介，详情页随时点击 **原文 / 中文** 秒切。
   - 也支持在「设置」中填入自定义 OpenAI 兼容 API（如 DeepSeek / GPT）以获得大模型级技术文档翻译。
4. **跨 Agent 复用**：用「复制提示词」让另一个对话参考本机文档。旁边的下拉箭头可复制 `SKILL.md`，匹配仓库后也能复制仓库链接和安装命令。需要持久安装时，点击「安装到其他 Agent」。安装直接读取本机文件，无需访问 GitHub 或执行安装命令。

## 应用内置 Skill

常规扫描会检查 WorkBuddy、DeepSeek Harness（DSH）、Croli 和 Grok Bot 的本地技能目录与应用包，无需开启深度扫描。在 Windows 上，灵动岛通过安装记录与默认程序目录定位应用；在 macOS 和 Ubuntu 上，会检查标准应用目录（`/Applications`、`~/Applications` 与 `/opt`）。WorkBuddy 优先读取当前启用版本的主目录和内置插件，Croli 通过本地清单识别内置项。仅在线提供的技能不会显示。

按 Agent 筛选时，同一标识只计一次。「SKILL.md」页列出各个位置。标有「内置 · 只读」的位置无法从灵动岛删除，独立副本和链接仍可单独管理。封装在 `app.asar` 中的文档可预览和复制文本，不能直接安装到其他 Agent。应用升级后点击刷新即可重新识别。

## 项目 Skill 与深度扫描（1.3.0）

在「项目」中按项目名、路径或 Skill 名搜索。多个项目同时存在时可从下拉框指定项目。不同项目里的同名 Skill 和全局安装分别显示。

启动时先显示常规目录中的 Skill，再在后台扫描项目。灵动岛从 Codex、Claude、Gemini、VS Code、Cursor、Antigravity 等应用的工作区记录和常用开发目录发现项目。Windows 还会检查本地固定磁盘根目录下的一级项目。找不到项目时，可在「设置 → 额外扫描目录」添加项目根目录。

「设置 → 深度扫描」默认开启。点击刷新时复用本次运行中未变化的目录清单，重新读取文档。关闭后只扫描常规目录和手动配置的位置。深度扫描最多向下查找 10 层，每个项目最多检查 6,000 个目录，总计最多 45,000 个目录。它跳过目录链接、常见依赖、缓存、虚拟环境和临时目录，忽略超过 2 MiB 的额外文档。

「项目」包含第三方源码中的 Skill。「其中第三方」按 `vendor`、`third_party`、`*-source` 等路径特征筛选，归属可能有误。对同名或同标识的 Skill，仅比较 `SKILL.md` 内容，忽略换行格式和首尾空白，不比较脚本与附件。深度扫描额外发现的源目录需在文件管理器中删除。直接位于项目根目录的文档仅供预览，避免安装整个项目。

项目默认打开本地 `SKILL.md`，仅在手动选择时查询 GitHub 或翻译。点击「安装到其他 Agent」后，点目标旁的「安装」即可独立复制到该 Agent 的全局目录。全局副本沿用全局的查询和翻译设置。

## 安装到其他 Agent

1. 选择带有标准 `SKILL.md` 的 Skill。点击「安装到其他 Agent」，核对来源路径和版本。
2. 勾选一个或多个目标。点击右上角「路径」查看来源和目标的完整路径。「新建目录」表示对应目录还不存在，灵动岛不会安装 Agent 本身。已有同名 Skill 或同名目录时不会覆盖。
3. 推荐用「独立复制」保留一份可独立维护的副本。选「共享链接」会创建指向源目录的目录联接（Windows）或符号链接（macOS / Ubuntu），修改会同步，移动或删除来源会使链接失效。
4. 确认后，灵动岛逐个写入并重新扫描。完成页可以直接打开新目录。请在目标 Agent 的新会话中查找 Skill，必要时重启目标 Agent。

选择「Codex · Agents 共享」会写入 [Codex 用户级目录](https://developers.openai.com/codex/skills/)（Windows 为 `%USERPROFILE%\.agents\skills`，macOS / Ubuntu 为 `~/.agents/skills`）。其他读取该目录的 Agent 也可发现这些文件。Codex 筛选会合并该目录与 `.codex/skills` 的结果并去重，数字仅代表灵动岛扫描到的 Skill。

例如，将 Antigravity 的 `agy-customizations` 安装到 Codex，得到的是定制指南和配套文档。原生插件、界面、工具权限、Hooks 和 MCP 服务不会自动迁移。Python、Node.js 等运行环境和依赖需自行配置。

只安装可信来源。复制时跳过常见的本地凭据文件、版本库、虚拟环境和依赖目录，无法识别所有写在正文或脚本里的敏感内容。共享链接直接暴露整个来源目录，检测到常见敏感配置文件时会禁用链接。安装过程不会运行 Skill 附带的脚本。

## 删除 Skill

在「SKILL.md」里点击某个安装位置旁的「删除」，只会预选该位置。底部的垃圾桶按钮可以批量操作，多处安装或单个内置 Skill 默认不勾选。按 `Esc` 可以取消。

普通文件夹默认移入系统回收站或废纸篓。如果该操作不可用，程序会提示失败，保留目录。取消勾选后，确认按钮会显示「永久删除」。软链接和目录联接只移除链接本身，链接不进入回收站。

如需保留共享源目录，只勾选要移除的链接。程序会阻止删除仍被其他已扫描安装使用的源目录。扫描范围以外的引用无法自动检查。

## 本地开发与重新打包

在目标系统安装 Node.js 22、稳定版 Rust 和 [Tauri 编译依赖](https://v2.tauri.app/start/prerequisites/)，执行 `npm ci`。测试包和校验文件位于 `release/<version>/`。

```bash
# macOS，需安装 Xcode 命令行工具
rustup target add aarch64-apple-darwin x86_64-apple-darwin
npm run package:macos

# Ubuntu 24.04
sudo apt install build-essential libwebkit2gtk-4.1-dev libayatana-appindicator3-dev libxdo-dev librsvg2-dev libssl-dev
npm run package:ubuntu
```

Windows 构建命令如下。

```powershell
# 前端构建
npm install
npm run build

# 在 Windows x64 上生成安装版、便携版和 SHA-256 校验文件，输出至 release/<版本号>/
npm run package:windows

# 运行 Rust 单元测试
cd src-tauri
cargo test

# 重新打包单文件便携 exe（输出在 src-tauri\target\release\skill-island.exe）
cd ..
npx tauri build --no-bundle
```

## 技术栈与目录结构

- **技术栈**：Tauri 2 + Rust + TypeScript + Vite（Markdown 渲染使用 `marked` 与 `DOMPurify`）
- **核心目录**：
  - `.github/workflows/`：macOS Universal 与 Ubuntu 24.04 测试包 GitHub Actions 工作流
  - `src/`：前端界面、搜索筛选、Markdown 预览、跨 Agent 安装弹窗与软件更新交互
  - `src-tauri/src/`：Rust 后端（多 Agent 扫描、GitHub 检索、翻译缓存、跨 Agent 安装、安全删除、自动更新、灵动岛窗口与系统托盘）
  - `src-tauri/installer/`：Windows NSIS 运行库前置检测脚本
  - `src-tauri/update.pub`：应用内更新校验使用的内置 Ed25519 公钥
  - `src-tauri/tauri*.conf.json`：Tauri 应用与多平台打包配置（Windows NSIS、macOS DMG、Ubuntu DEB）
  - `scripts/`：跨平台发布归档（SHA-256）、更新清单签名、Windows 测试签名与 Ubuntu 冒烟测试脚本
  - `docs/`：设计笔记、方案文档与更新发布指南

## 开源协议

本项目基于 [Apache License 2.0](./LICENSE) 开源。
