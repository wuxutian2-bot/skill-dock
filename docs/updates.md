# 发布可一键更新的版本

客户端检查 `wuxutian2-bot/skill-dock` 的最新正式版。发布前，请确认 Git 标签、`package.json`、`package-lock.json`、`src-tauri/tauri.conf.json`、`Cargo.toml` 和 `Cargo.lock` 的应用版本一致。使用递增的正式版标签，例如 `v1.4.0`。草稿、预发布、同版本和旧版本不会触发更新。

## 签名密钥

客户端内置的 Ed25519 公钥来自 `src-tauri/update.pub`。发布机的私钥默认保存在 `~/.config/SkillIsland-release/update-key.pem`，也可以用 `SKILL_ISLAND_UPDATE_KEY_FILE` 指向同一私钥的受保护副本。请在仓库外加密备份。不要将私钥提交到仓库、打包或上传至 Release。

该密钥用于应用内更新，与 Windows 测试证书、macOS 代码签名分别管理。保留现有密钥。更换密钥前需要先用旧密钥签署包含新公钥的过渡版本，否则旧客户端无法自动升级。仅全新独立分发且尚无密钥时才使用 `node scripts/sign-updates.mjs --init`。

## 打包和发布

1. 在对应平台运行 `npm run package:windows`、`npm run package:macos` 或 `npm run package:ubuntu`。Windows 会同时输出安装版和便携版。使用 Windows 测试签名时，按现有流程运行 `scripts/sign-windows-test.ps1`。
2. 将最终发布文件集中到签名机的 `release/<版本号>/`。Windows 测试签名文件也可放在其 `self-signed-test/` 子目录。保留脚本生成的文件名。每个平台仅上传一套最终包。Windows 同时存在两套时客户端优先选择不含 `-Test-` 的文件。
3. 完成所有代码签名后，发布 Windows 测试签名版时运行 `npm run prepare:updates -- --windows-test`，发布普通版时运行 `npm run prepare:updates`。该命令核对公钥，按文件名及其 SHA-256 摘要签名，生成 `SkillIsland-updates.json`。每次修改文件后都需重新生成。没有私钥的 CI 只生成测试包，无需把私钥交给 CI。
4. 执行 `cargo test --locked --manifest-path src-tauri/Cargo.toml --lib verify_staged_packages -- --ignored --nocapture`。确认每个计划上传的包都通过验证。
5. 在同一个 GitHub Release 草稿中上传清单内的所有包和 `SkillIsland-updates.json`，核对文件名与签名清单后再发布为最新正式版。签名清单必须使用固定文件名。无需额外部署更新服务器。

## 验证

- 运行 `cargo test --locked --manifest-path src-tauri/Cargo.toml --lib` 检查版本选择、签名、替换和回滚。Windows 测试会在临时目录运行独立的替换测试。
- 运行 `cargo test --locked --manifest-path src-tauri/Cargo.toml --lib github_latest_and_real_asset_download -- --ignored --nocapture` 进行联网检查。测试下载已知的 1.3.1 便携包并比对摘要，不执行下载文件。
- 发布后，在安装了上一版客户端（1.4.0 或更高版本）的测试机器上从「设置 → 软件更新」更新，确认重启后显示新版本、保留配置，且再次检查不会提示重复安装。
