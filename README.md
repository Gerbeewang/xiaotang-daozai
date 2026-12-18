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

从 v0.6.80 起，正式版使用岛仔项目专用的自签名证书，尚未经过 Apple 公证。首次打开时，macOS 可能提示无法验证开发者。升级后，系统也可能再次请求蓝牙、自动化或钥匙串等权限。

## 检查更新

**正在使用 v0.6.79 或更早版本？** 需要先手动升级一次。从菜单栏选择 **岛 → 退出**，打开[最新正式版 DMG](https://github.com/Gerbeewang/xiaotang-daozai/releases/latest)，把新版拖入「应用程序」替换旧版，再打开岛仔。

从 v0.6.80 起，打开 **设置 → 关于 → 检查更新**。岛仔只查询本仓库的 GitHub 正式版。发现新版后，点击 **更新并重启** 才会开始下载。

岛仔会核对 DMG 的 SHA-256 摘要和 Ed25519 签名，再检查应用标识、版本号和 macOS 代码签名。通过检查后，岛仔会在原路径替换应用并重启，保留本机设置和记录。如果安装目录不可写，可按上面的步骤手动升级。

## 常用操作

鼠标靠近小岛即可展开，移开后收起。在 **设置 → 页面管理** 里可以选择常用功能，调整页面顺序。

| 功能 | 用法 |
| --- | --- |
| 置物架 | 拖入文件后，点击打开或拖到支持接收文件的应用。置物架只记录路径，移除条目不会删除原文件。 |
| 剪贴板 | 点击历史记录重新复制，也可以把文字拖到编辑器。常用内容可以固定。 |
| 系统性能 | 在总览查看 CPU、内存、磁盘和网络。点击卡片查看趋势，在「系统性能」设置里选择常驻指标和排列顺序。 |
| 音乐 | 在音乐页开启「岛上歌词」，播放时收起小岛即可查看当前句和歌曲封面。 |
| 邮箱 | 在「设置 → 邮箱 → ＋ 添加邮箱」配置收信，查看新邮件和验证码。 |
| AI 额度 | 通过 API Key 查询余额或套餐用量，也可以连接本机客户端。 |
| 无线设备 | 查看 Mac 已连接的蓝牙设备。约每 20 秒刷新一次，仅在系统提供读数时显示电量。 |
| 日程与待办 | 添加本机日程、导入 `.ics` 文件、设置到期提醒，也可以开启专注或休息计时。 |

如果找不到邮箱、AI 额度或无线设备，可在 **设置 → 页面管理** 开启对应页面。在线日历和 CalDAV 待办同步尚未接入。

## 查询 AI 余额与额度

打开 **设置 → AI 额度 → ＋ 添加账号**。默认选中 DeepSeek，已填好官方 Base URL。粘贴 API Key，点 **仅查余额** 即可查看结果，无需登录 JSON 文件。

**仅查余额** 或 **仅查额度** 只查询一次，不保存密钥或添加账号。需要自动刷新时，点击 **验证并连接**。验证成功后，岛仔会将密钥存入 macOS 钥匙串。

| 服务 | 查询方式 |
| --- | --- |
| DeepSeek、Kimi API、302.AI、Vercel AI Gateway | 使用预设地址和 API Key 查余额。Kimi API 需选对账号地区，302.AI 的 Key 需开启余额查询权限。 |
| OpenRouter | 普通 Key 只查该 Key 的剩余额度。查询整个账户的余额需选「管理 Key · 账户余额」并填写管理 Key。 |
| 自定义中转站 | 填写站点的 Base URL 和 API Key，岛仔会尝试识别站点类型。若站点提供独立的余额接口，可在「高级设置 → 站点类型」选择「自定义余额 URL」，填写支持 GET 和 Bearer 认证的完整地址。 |
| GLM / ZCode、MiniMax、OpenCode Go | 使用套餐 Key 查看套餐用量。GLM 和 MiniMax 需选择账号地区。 |
| 本机客户端 | 已在 Mac 上使用 Codex、Claude、Kimi Code、Kiro 或 WorkBuddy 时，可点「识别本机账号」，或按所选客户端的提示连接账号、选择本地文件。 |

**使用 HTTP 中转站** 时，请输入带协议的完整地址，例如 `http://127.0.0.1:3000/v1`，再勾选「允许向此地址通过 HTTP 明文发送密钥」。这项授权只适用于当前地址，修改地址后需要重新确认。连接后的自动刷新也会使用该协议。HTTP 不加密密钥，建议优先使用 HTTPS，只在可信网络中使用 HTTP。中转站查询不会自动跟随重定向。

中转站能显示哪些数据取决于站点的查询接口和密钥权限。部分 New API 站点仅返回单个 Key 的用量，可改选 **用户 Token（账户余额）**，填写该站点的 Access Token 和用户 ID。

## 岛上歌词

在 **设置 → 页面管理** 打开音乐页，在小岛的音乐页开启 **岛上歌词**，使用顶部或底部停靠。侧边停靠时不显示横向歌词。

岛仔通过 [MediaRemoteAdapter](https://github.com/ungive/mediaremote-adapter) 读取 macOS「正在播放」中的音乐会话，按歌名、歌手和时长匹配歌词。无需事先选择播放器。Apple Music 和 Spotify 还可通过应用脚本提供补充信息，首次使用可能需要允许自动化。

如果封面稍后才到，岛仔会自动补上。播放器未向系统提供封面时显示音符，没有匹配的同步歌词时显示歌名。可在控制中心确认当前歌曲、播放进度和封面是否可见。不同播放器及系统版本提供的数据和控制能力有所不同。

## 添加邮箱

1. 在邮箱服务商处开启 IMAP，生成客户端授权码或 App 专用密码。支持 QQ 邮箱、163、126、腾讯企业邮、iCloud、Gmail 和自定义 IMAP。
2. 在岛仔选择服务商并填写邮箱地址、授权码。自定义服务器须使用 IMAP over TLS（通常为 993 端口），支持 LOGIN 认证。需要 OAuth 的 Outlook 和 Hotmail 账号暂不支持。
3. 点击 **测试连接**，成功后点 **保存并开始监控**。首次加载的历史邮件不会触发新邮件提醒。支持 IMAP IDLE 的邮箱可以接收推送，其他邮箱按设定间隔检查。

「同步邮件操作到邮箱」默认关闭。开启后，已读、删除和恢复等操作会同步到邮箱服务器。

## 数据与隐私

设置、待办、日程、置物架路径和剪贴板历史保存在 `~/Library/Application Support/Daozai/`。可从 **设置 → 关于 → 打开本地数据目录** 查看。需要排查问题时，可在同一页打开诊断目录。

- 文字剪贴板会在本机保留最近 30 条记录，另可固定常用条目。可在 **设置 → 待办与置物** 关闭「记录剪贴板」。
- 邮箱授权码保存在 macOS 钥匙串中。建议先打开「添加邮箱」再复制授权码，弹窗打开期间岛仔会暂停记录剪贴板。从岛仔复制的邮件验证码也会跳过历史记录。
- 建议先打开 AI 额度的「添加账号」再复制密钥，弹窗打开期间岛仔会暂停记录剪贴板。查询时密钥会发送到所选服务，请核对中转站地址，勿将密钥填入 URL。
- 检查更新时会访问 GitHub。天气、歌词和感谢墙等联网功能会访问相应的数据源。反馈问题时请勿附上剪贴板历史、账号凭据或私人文件路径。

## 从源码构建

在 Apple 芯片 Mac 上安装 Xcode 命令行工具和 Rust stable，进入仓库根目录运行以下命令。

```sh
cargo test --locked --lib --bin daozai --tests -- --test-threads=4
bash scripts/package-macos.sh
```

自行运行打包脚本时，默认使用临时签名（ad hoc），在 `dist/` 下生成 DMG。如需单独运行开发版，可使用 `cargo run --locked --bin daozai`。开发版与安装版默认共用数据目录，测试时可用 `DAOZAI_DATA_DIR` 指定独立目录。

从终端直接运行的开发版没有应用包内的媒体组件，验证系统播放会话及封面同步需要运行打包后的应用。

### 维护者发布更新

正式构建使用 \`DAOZAI_SIGNING_IDENTITY=local bash scripts/package-macos.sh\`。发布机需保管并备份专用代码签名目录 \`~/Library/Application Support/Daozai Release Signing/\` 和独立的更新私钥 \`~/.config/daozai-release/update.pk8\`，切勿提交这些文件。已有应用依赖这两份身份验证后续更新。

运行 \`cargo run --locked --example sign_update -- dist/Daozai-版本号-macos-arm64.dmg\`，将输出的签名注释原样单独放入对应 GitHub Release 正文。上传同一份 DMG，核对 GitHub 的 SHA-256 与本地一致。发布后可执行 \`cargo test --locked --lib updates::tests::live_update_check -- --ignored --exact\` 验证公开更新信息。

## 原作者与致谢

岛仔由小唐（小唐的Token）与原项目贡献者开发，Gerbee 负责本仓库的 macOS 移植与维护。原项目的 [Windows 版使用指南](https://github.com/Renly1994/xiaotang-daozai/blob/main/docs/USAGE.md)和[开发文档](https://github.com/Renly1994/xiaotang-daozai/blob/main/CONTRIBUTING.md)仍可在上游仓库查阅。

感谢「悬浮云」皮肤作者啵（[@hanhb123](https://github.com/hanhb123)）、egui／eframe、Rust 社区及提供素材的开源项目。可在 **设置 → 关于 → 支持作者** 分别请原作者小唐或二开作者 Gerbee 喝杯咖啡。支持完全自愿，不影响功能使用。

岛仔原创代码采用 [MIT License](LICENSE)。第三方依赖、图标及品牌标识沿用各自的许可或权利声明，MIT 许可不授予第三方商标使用权。详见[第三方声明](THIRD_PARTY_NOTICES.txt)和[依赖说明](docs/DEPENDENCIES.md)。
