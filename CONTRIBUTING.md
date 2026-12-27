# 参与岛仔 Mac 版开发

欢迎在 [Gerbeewang/xiaotang-daozai](https://github.com/Gerbeewang/xiaotang-daozai) 反馈问题或提交改进。报告问题时，请附上岛仔版本、macOS 版本、芯片型号和复现步骤。遇到显示问题时，请说明屏幕数量、缩放设置及小岛所在的屏幕。

## 本地开发

在 Apple 芯片 Mac 上安装 Xcode 命令行工具和 Rust stable。进入仓库根目录后，在当前终端为开发实例指定临时数据目录，避免覆盖日常使用的数据。

```sh
export DAOZAI_DATA_DIR="$(mktemp -d)"
cargo test --locked --lib --bin daozai -- --test-threads=1
cargo run --locked --bin daozai
```

常规测试使用合成数据。需要真实账号或导出截图的测试请单独在本机运行，不要在公共 CI 中连接私人账号。

需要验证安装包时，运行 `bash scripts/package-macos.sh`，然后在 `dist/` 下查看生成的 DMG。

## 发布 Mac 版

发布机需妥善保管并备份代码签名目录 `~/Library/Application Support/Daozai Release Signing/` 和更新私钥 `~/.config/daozai-release/update.pk8`。切勿将这些文件提交到仓库。

1. 同步更新 `Cargo.toml`、`Cargo.lock` 和更新记录。在 `main` 的发布提交上打 `v主版本.次版本.修订号` 标签。
2. 运行 `DAOZAI_SIGNING_IDENTITY=local bash scripts/package-macos.sh` 生成正式安装包。保留文件名格式 `Daozai-版本号-macos-universal.dmg`，其中版本号不带 `v`。
3. 将命令中的「版本号」替换为实际版本号，运行 `cargo run --locked --example sign_update -- dist/Daozai-版本号-macos-universal.dmg`。将输出的签名注释原样放在对应 GitHub Release 正文中，单独占一行。编辑发布说明时保留这行注释。
4. 上传同一份 DMG，核对 GitHub 的 SHA-256 与本地一致，再将正式版标记为 Latest。草稿和预发布版不会被「检查更新」选中。

岛仔会核对 DMG 的 SHA-256 摘要和 Ed25519 签名，再检查应用标识、版本号和 macOS 代码签名。发布后可运行以下测试，检查公开的更新地址和签名信息。

```sh
cargo test --locked --lib updates::tests::live_update_check -- --ignored --exact --nocapture
```

## 代码导航

| 目录或文件 | 内容 |
| --- | --- |
| `src/main.rs`、`src/macos_shell.rs`、`src/macos/` | 应用入口、原生窗口与系统交互 |
| `src/app.rs`、`src/pages.rs` | 应用状态与主界面 |
| `src/performance/macos.rs`、`src/performance_ui.rs` | 系统性能采集与显示 |
| `src/updates.rs` | 版本检查 |
| `src/ui_tests.rs` | 界面交互与布局回归测试 |
| `scripts/package-macos.sh` | 构建应用与 DMG |

## 提交要求

修复问题时请提供能复现的测试，界面变更请附上已遮挡私人信息的截图。不要提交个人配置、授权码、Cookie、编译产物或真实账号数据。

源码贡献沿用仓库的 [MIT + NO CLAUDE License (MITNC-1.0)](LICENSE)（上游原项目部分保留原 MIT 许可）。第三方素材请注明来源和许可，保留第三方依赖的原始版权声明。
