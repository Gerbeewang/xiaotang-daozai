<div align="center">

<img src="assets/daozai-logo.png" width="112" alt="岛仔" />

# 岛仔 · Daozai for macOS

**一座小岛，装下桌面日常。**

在屏幕边缘切歌、记待办、暂存文件，随时查看日程和 Mac 的系统负载。

**[下载 Mac 版](https://github.com/Gerbeewang/xiaotang-daozai/releases/latest)** · [更新记录](CHANGELOG.md) · [原作者的 Windows 版](https://github.com/Renly1994/xiaotang-daozai)

</div>

这是 Gerbee 基于小唐的开源项目[岛仔](https://github.com/Renly1994/xiaotang-daozai)制作的 macOS 分支。当前提供 **Apple 芯片 Mac（arm64）** 的 DMG 安装包。

## 下载安装

1. 前往[本仓库最新正式版](https://github.com/Gerbeewang/xiaotang-daozai/releases/latest)，在 **Assets** 中下载文件名以 `-macos-arm64.dmg` 结尾的安装包。
2. 打开 DMG，把「岛仔」拖到「应用程序」文件夹。
3. 从「应用程序」打开岛仔。点击菜单栏的「岛」可打开设置、切换开机启动或退出。岛仔运行时不显示在程序坞中。

当前安装包使用本地临时签名（ad hoc），尚未经过 Apple 公证。首次打开时，macOS 可能提示无法验证开发者。

## 检查更新

在 **设置 → 关于 → 检查更新** 中查询 [Gerbeewang/xiaotang-daozai 的最新正式版](https://github.com/Gerbeewang/xiaotang-daozai/releases/latest)。Mac 版只检查本仓库的 GitHub Releases。

有新版本时，下载新版 DMG，从菜单栏选择 **岛 → 退出**，再把新版拖入「应用程序」替换旧版。重新打开后，可在「关于」查看版本号。替换应用会保留本机设置和记录。

## 常用操作

鼠标靠近小岛即可展开，移开后收起。在 **设置 → 页面管理** 里可以选择常用功能，调整页面顺序。

| 功能 | 用法 |
| --- | --- |
| 置物架 | 拖入文件后，点击打开或拖到支持接收文件的应用。置物架只记录路径，移除条目不会删除原文件。 |
| 剪贴板 | 点击历史记录重新复制，也可以把文字拖到编辑器。常用内容可以固定。 |
| 系统性能 | 在总览查看 CPU、内存、磁盘和网络。点击卡片查看趋势，在「系统性能」设置里选择常驻指标和排列顺序。 |
| 音乐 | 查看「音乐」或 Spotify 的播放信息，控制播放。首次使用时，macOS 可能请求自动化权限。 |
| 日程与待办 | 添加本机日程、导入 `.ics` 文件、设置到期提醒，也可以开启专注或休息计时。 |

当前 Mac 版暂不支持连接邮箱收信、在线日历同步、CalDAV 待办同步和蓝牙电量监测。

## 数据与隐私

设置、待办、日程、置物架路径和剪贴板历史保存在 `~/Library/Application Support/Daozai/`。可从 **设置 → 关于 → 打开本地数据目录** 查看。需要排查问题时，可在同一页打开诊断目录。

- 文字剪贴板会在本机保留最近 30 条记录，另可固定常用条目。可在 **设置 → 待办与置物** 关闭「记录剪贴板」。
- 检查更新时会访问 GitHub。天气、歌词和感谢墙等联网功能会访问相应的数据源。反馈问题时请勿附上剪贴板历史、账号凭据或私人文件路径。

## 从源码构建

在 Apple 芯片 Mac 上安装 Xcode 命令行工具和 Rust stable，进入仓库根目录运行以下命令。

```sh
cargo test --locked --lib --bin daozai -- --test-threads=1
bash scripts/package-macos.sh
```

打包脚本会编译发布版，并在 `dist/` 下生成 DMG。如需单独运行开发版，可使用 `cargo run --locked --bin daozai`。开发版与安装版默认共用数据目录，测试时可用 `DAOZAI_DATA_DIR` 指定独立目录。

## 原作者与致谢

岛仔由小唐（小唐的Token）与原项目贡献者开发，Gerbee 负责本仓库的 macOS 移植与维护。原项目的 [Windows 版使用指南](https://github.com/Renly1994/xiaotang-daozai/blob/main/docs/USAGE.md)和[开发文档](https://github.com/Renly1994/xiaotang-daozai/blob/main/CONTRIBUTING.md)仍可在上游仓库查阅。

感谢「悬浮云」皮肤作者啵（[@hanhb123](https://github.com/hanhb123)）、egui／eframe、Rust 社区及提供素材的开源项目。可在 **设置 → 关于 → 支持作者** 分别请原作者小唐或二开作者 Gerbee 喝杯咖啡。支持完全自愿，不影响功能使用。

岛仔原创代码采用 [MIT License](LICENSE)。第三方依赖、图标及品牌标识沿用各自的许可或权利声明，MIT 许可不授予第三方商标使用权。详见[第三方声明](THIRD_PARTY_NOTICES.txt)和[依赖说明](docs/DEPENDENCIES.md)。
