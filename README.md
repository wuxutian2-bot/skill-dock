# Skill 灵动岛 (`SkillIsland.exe`)

一个轻量级（~6 MB 单文件便携版）Windows 桌面「灵动岛」工具，双击即用，帮你随时看清本机所有 AI Agent 已安装的 Skills、每个 Skill 的用途，并**优先从 GitHub 拉取原仓库与详细 README 注解**，方便一键复制到其他 Agent 使用。

## 快速使用

推荐使用 Windows 10 / 11 x64 的中文安装包 **`SkillIsland-1.0.0-Windows-x64-Setup.exe`**。双击后按向导安装，完成后从开始菜单打开 SkillIsland。卸载时在 Windows「设置 → 应用」中选择 SkillIsland。

安装程序会检测 x64 的 Visual C++ 运行库和 Microsoft Edge WebView2。已满足要求的组件会跳过。缺少组件时，安装程序会通过 Windows PowerShell 从微软下载，验证微软签名和文件名，再自动安装并重新检测。请保持联网，系统可能会要求管理员授权。安装失败时可按提示重试，或先手动安装 [Visual C++ x64](https://aka.ms/vc14/vc_redist.x64.exe) 和 [WebView2 Runtime](https://developer.microsoft.com/zh-cn/microsoft-edge/webview2/) 再运行安装包。

也可以使用项目根目录下的便携版 **`SkillIsland.exe`**，它需要电脑上已有上述运行库。安装版和便携版共用当前用户的配置和缓存。

### 交互与快捷键
- **顶部灵动岛胶囊**：启动后停靠屏幕顶部中央，显示本机去重后的 Skill 数量；窗口紧贴胶囊尺寸，不遮挡其他软件点击。按住左侧小圆点可横向拖动位置。
- **`Alt + S`** 或 **点击胶囊**：平滑展开 / 收起灵动岛面板（可在「设置」中开启鼠标悬停自动展开）。
- **`Esc`** 或 **点击窗口外部**：自动收起回顶部胶囊（点击右上角 `📌` 钉住后失焦不会收起）。
- **上下方向键 `↑` / `↓`**：快速切换 Skill 查看详情。
- **系统托盘右键菜单**：展开/收起、重新扫描、居中位置、打开缓存目录、退出。

## 核心功能
1. **多 Agent 自动扫描与去重**：自动发现 `.agents`、`.claude`、`.codex`、`.qoder`、`.cc-switch`、`.gemini/antigravity`、`builtin`、`plugins`、`.cursor`、`.croli` 等 10+ 目录及自定义目录；解析 `SKILL.md` 与 `_meta.json`，识别软链接/Junction，并将多端重复安装的 Skill 自动合并展示。
2. **优先 GitHub 溯源与详细注解**：
   - 自动复用本机 `gh` 登录态（仅内存中读取，不落盘）并自动适配 Windows 系统代理。
   - 依次从缓存 → 本地 `.git/config` & `SKILL.md` 内显式链接 → GitHub 智能检索（结合名称、Agent/Skill 生态相关性与 Stars 打分）获取仓库信息与完整 Markdown README。
   - 支持一键切换 Top 候选仓库或手动输入 `owner/repo` / URL 永久绑定。
   - 缓存保存在 `%LOCALAPPDATA%\SkillIsland\store.json`。
3. **内置自动中文翻译 + 永久缓存**：
   - 无需配置 API Key，内置必应翻译 + MyMemory 直连双引擎兜底，打开面板自动将英文 Skill 简介、GitHub 仓库简介与详细 README / 本地 `SKILL.md` 翻译成简体中文并本地缓存。
   - 翻译 Markdown 时自动保护代码块、终端命令和链接原样不被破坏；支持顶栏 **`译 全部`** 一键翻译所有英文简介，详情页随时点击 **`看原文 / 看中文`** 秒切。
   - 也支持在「设置」中填入自定义 OpenAI 兼容 API（如 DeepSeek / GPT）以获得大模型级技术文档翻译。
4. **跨 Agent 一键复用**：详情页底部支持一键打开 GitHub、复制仓库链接、复制安装命令（`npx skills add ...`）、复制「跨 Agent 提示词」（含 GitHub 地址与本地 `SKILL.md` 路径）、复制本地 `SKILL.md` 全文或打开所在目录。

## 删除 Skill

在「本地 SKILL.md」里点击某个安装位置旁的「删除」，只会预选该位置。底部「删除 Skill」可以批量操作，多处安装或单个内置 Skill 默认不勾选。按 Esc 可以取消。

每次打开确认框，普通文件夹默认移入 Windows 回收站。取消勾选后，确认按钮会显示「永久删除」。两种方式都会处理整个文件夹及其中的文件。软链接和目录联接只移除链接本身，链接不进入回收站。

如需保留共享源目录，只勾选要移除的链接。程序会阻止删除仍被其他已扫描安装使用的源目录。扫描范围以外的引用无法自动检查。

## 本地开发与重新打包

```powershell
# 前端构建
npm install
npm run build

# 在 Windows x64 上生成安装包和 SHA-256 校验文件，输出至 release/<版本号>/
npm run package:windows

# 运行 Rust 单元测试
cd src-tauri
cargo test

# 重新打包单文件便携 exe（输出在 src-tauri\target\release\skill-island.exe）
cd ..
npx tauri build --no-bundle
```
