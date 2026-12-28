# 通用工作规则

- 任务完成后做冒烟测试：实际运行或打开验证结果，不只看代码。
- 回复用中文；说明改了什么、怎么验证的、还有什么没做。
- 不确定的地方先说清假设，不要默默猜。
- 动手前先读现有代码，沿用项目已有的写法、命名和结构。
- 改动保持最小范围，不顺手重构无关代码。
- 执行中遇到项目特有的约定、用户明确提出的要求、或反复踩坑的经验，主动写入当前项目的 `AGENTS.md`「项目特殊规则」一节，不要只留在对话里。

# 分支与环境

| 环境 | 对应 | 内容 |
|---|---|---|
| 线上 | `main` 上的版本标签（如 `v0.6.66`） | 用户正在用的正式版 |
| 预发布 | `main` | 已验收、准备进下一版的改动 |
| 测试 | `test/acceptance` | `main` 加上所有待验收的功能分支 |

- 确定无争议的小修复直接提交到 `main`。
- 新功能和较大改动在 `feat/…`、`fix/…` 分支开发，做完先合进 `test/acceptance`，不进 `main`。
- 功能验收通过后才合进 `main`；被否掉的从 `test/acceptance` 撤出，`main` 保持干净。
- `main` 有新提交后，把 `main` 合进 `test/acceptance`。合并冲突在 `test/acceptance` 上解决，不回写 `main`。
- 发版只在 `main` 上进行：改版本号、写 CHANGELOG 和公告、打标签。线上急修而 `main` 有不想带出去的改动时，从线上标签拉 `hotfix/…`，发版后合回 `main`。
- 待验收的功能分支列在 `test/acceptance` 的合并记录里；临时测试分支用完就删，不长期保留。

# 对话工作方式

用户只说要做什么，分支、工作树和出包由对话按本文件和工作区根规则处理。

- 开工前先判断：确定无争议的小修复在 `main` 工作树改；新功能和较大改动新建 `feat/…` 或 `fix/…` 分支和对应工作树，已有对应分支的接着用。同一时间只由一个对话改 `main`，`main` 正被其他对话修改时改用 `fix/…` 分支。开工时告诉用户放在哪条分支。
- 改完先做相关的定向验证并提交。需要测试版时，按工作区根规则登记已就绪的提交，合批验收并交付。用户明确说不用出包时只提交。
- 用户说「出包给我看」时，按工作区根规则交付当前已就绪批次。
- 用户验收说「可以」时，把对应功能分支合进 `main`，删除分支和工作树；说「不要」时，从 `test/acceptance` 撤出该分支的合并，删除分支和工作树，撤出后重新出包。
- 一个对话只做一件事；用户中途提出不相关的事，另开对话处理。

# 邮箱与日历兼容

- 单个服务商反馈触发的修复，先判断能否覆盖使用同一协议的其他服务。通用的认证、连接、同步、解析和交互改进放在共享层，内置平台和自定义接入共用。需要选择行为时，优先依据服务端能力或账号配置。
- 平台专用逻辑用于默认配置、授权指引和已确认的服务端差异。验证兼容性修复时，覆盖触发问题的平台、同协议的自定义入口及已有连接方式。

# 插件设置

插件提供的设置在所属设置页的标题旁显示「插件」小标。插件开关开启用紫色，关闭用灰色。新增或修改这类设置时复用宿主的小标和开关组件，显示位置开关只调整对应的显示偏好。验收以所属设置页的实际显示为准。 具体见[插件 SDK 的设置规范](docs/plugins/sdk-v1-design.md)。

# 工作树

一条分支对应一个固定工作树：

| 分支 | 工作树 |
|---|---|
| `main` | `D:\A-TangHao\REA\Windows小工具\00-主工程\daozai` |
| `test/acceptance` | `D:\daozai-build\worktrees\acceptance` |
| `feat/…`、`fix/…` | `D:\A-TangHao\REA\Windows小工具\01-专项工程\<功能中文名>` |
| 临时复测、审 PR | `D:\daozai-build\tmp\<事由>` |

- 功能分支用 `feat/` 或 `fix/` 开头，名字说清功能，不带日期。
- 功能合进 `main` 后，删除分支和它的工作树。
- 复测旧版本、审 PR 等临时任务在 `tmp` 下建工作树，任务结束时删除；需要提交的临时分支用 `test/…`，一并删除。
- 工作树不建在 `target`、`D:\Temp` 或其他工作树里面。

# 本机测试版交付

桌面「岛仔－当前测试版」只运行 `test/acceptance` 的编译结果，快捷方式指向测试分支工作树 `D:\daozai-build\worktrees\acceptance` 里的 `target/x86_64-pc-windows-msvc/release/daozai.exe`。任何会话都不用自己的分支或 `main` 直接覆盖测试版。

所有工作树的编译排队、资源门槛、就绪登记和合批交付规则见 `D:\A-TangHao\REA\Windows小工具\AGENTS.md`。从验收工作树直接开工时也先读这份规则。

# Git 与版本号

- 每次完成代码改动后，主动在本地 `git commit`，留存一个历史版本；提交后询问用户是否要推送到 GitHub 仓库（`git push` 前必须得到确认）。分支与合并流程按上文「分支与环境」和「对话工作方式」执行。
- 版本号格式 `vX.Y.Z`，基于项目当前版本递增（当前 `v1.4.3`）：
- 修 bug：末位 +1，例如 `v1.4.3` → `v1.4.4`
- 加功能：中间位 +1，例如 `v1.4.3` → `v1.5.0`
- 大版本更新：判断需要升大版本号时，先询问用户再改。
- 版本号写在 `Cargo.toml` 的 `version` 字段，并同步更新 `Cargo.lock` 与 `CHANGELOG.md`。

# 项目专属信息

### 项目简介
- 是什么：岛仔（Daozai）macOS 桌面伙伴与信息岛，基于小唐（Renly1994）开源项目的 macOS 分支；仓库为 `Gerbeewang/xiaotang-daozai`。
- 给谁用：Intel Mac 与 Apple 芯片 Mac 用户，用于在屏幕边缘查看音乐、待办、置物架、剪贴板、日程、系统性能、邮箱和 AI 额度等。

### 技术栈
- 语言 / 框架：Rust（edition 2021）+ egui / eframe 0.31（glow、wgpu）；macOS 原生壳用 objc2 / AppKit。
- 包管理器：Cargo（`--locked` 锁定依赖）。
- 运行环境：macOS 11.0+，Intel（x86_64）与 Apple 芯片（arm64），无窗口录制与测试另支持 Linux。

### 常用命令
- 安装依赖：安装 Xcode 命令行工具和 Rust stable（`rustup`）。
- 本地运行：`DAOZAI_DATA_DIR="$(mktemp -d)" cargo run --locked --bin daozai`
- 测试：`cargo test --locked --lib --bin daozai --tests -- --test-threads=4`；Node 测试 `node --test tests/*.test.mjs`
- 构建：`cargo build --locked --release --bin daozai`
- 打包：`bash scripts/package-macos.sh`（输出 `dist/Daozai-<版本号>-macos-universal.dmg`，arm64 与 x86_64 通用二进制）
- 冒烟测试：`bash scripts/smoke-macos.sh [可执行文件路径]`
- 代码检查 / 格式化：未配置 rustfmt / clippy；脚本改动用 `bash -n scripts/package-macos.sh` 做语法检查。

### 目录结构
- `src/`：主程序。`app.rs`、`pages.rs` 应用状态与主界面；`macos_shell.rs`、`macos/` 原生窗口与系统交互；`performance/`、`performance_ui.rs` 系统性能采集与显示；`updates.rs` 版本检查；`ui_tests.rs` 界面回归测试。
- `spike/`：插件与功能试验；`tests/`：集成测试与 Node 测试；`scripts/`：打包、签名与冒烟脚本；`docs/`：文档；`vendor/`：依赖补丁；`assets/`：图标等资源。
- 配置文件：`Cargo.toml`、`Cargo.lock`、`.github/workflows/ci.yml`。

### 代码约定
- 命名：Rust 沿用 snake_case 函数/变量、CamelCase 类型；界面文案使用中文（参照现有 `Cmd`、`pages.rs` 等写法）。
- 错误处理：函数多用 `Result<T, String>`；启动与运行错误经 `diagnostics` 写入本地诊断日志。
- 日志：`diagnostics::report`、`diagnostics::startup` 与 `eprintln!`，只写本地诊断目录，不上传账号或应用数据。

### 禁止事项
- 不要修改：`vendor/` 下的依赖补丁（除非任务明确需要）；不要覆盖 `main` 或测试版产物。
- 不要提交 / 不要外泄：个人配置、授权码、Cookie、编译产物、真实账号数据；签名目录 `~/Library/Application Support/Daozai Release Signing/` 和更新私钥 `~/.config/daozai-release/update.pk8` 切勿提交。

### 提交规范
- commit message 用中文说明改动，例如「修复 …」「发布岛仔 macOS v1.4.3」。
- 小修复直接提交 `main`；新功能和较大改动走 `feat/…`、`fix/…` 并先合进 `test/acceptance`。

### 完成标准（DoD）
- 需要跑通：`cargo test --locked --lib --bin daozai --tests -- --test-threads=4`；改动脚本时加 `bash -n scripts/package-macos.sh`；改动 Node 部分时跑 `node --test tests/*.test.mjs`。
- 需要验证：实际启动做冒烟测试 `bash scripts/smoke-macos.sh`；界面改动需查看实际显示效果，并确认没有引入编译警告级问题。

### 项目特殊规则（AI 自行维护）

> 以下规则由 AI 在执行过程中自动追加，用户无需手动填写。遇到项目特有的约定、用户明确要求、反复踩坑的经验时，直接写入本节。

- **`panic = "abort"`**：任何 panic 都会直接结束整个应用。`vendor/` 里遗留的 `unreachable!()` 不是「不可能发生」，而是崩溃点——发现后必须实测复现再修，不能只看注释里的假设。
- **改动 `vendor/` 需要理由**：AGENTS 禁止随手改 vendor 补丁，但会让应用 abort 或功能失效的缺陷属于「任务明确需要」，改完要在提交说明里写清触发条件。
- **「测试失败是环境干扰」必须实证**：本次连续三次误判（先归因 rustc 抢内存、再归因 toast 过期、最后才定位到匹配串漏覆盖）。判断既有测试失败的原因时，要在完整测试套件里打印实际值取证，单独跑通过不能说明问题。
- **依赖真实系统状态的测试不可靠**：内存回收、时钟、日历类测试会随机器负载和运行时刻变化。断言要覆盖实现可能产生的全部分支，不能只匹配其中几种文案。
- **测试里的时间计算要避开跨日**：用「现在 + N 分钟」构造数据、再用「今天」做断言，会在 23:50 之后必然失败。日期一律从数据自身的时间戳推导。
- **冒烟脚本的鼠标移动需要辅助功能权限**：`AXIsProcessTrusted()` 为 false 时系统会静默丢弃合成事件（`cghidEventTap` 和 `cgSessionEventTap` 都无效）。脚本应检测权限并跳过，不要判失败。
- **岛仔是 `Accessory` 形态**：不在 Dock，也不在 System Events 的 `background only is false` 列表里，检查进程是否存在不要按该属性过滤。
- **`url` crate 的 `host_str()` 对 IPv6 返回带方括号的 `"[::1]"`**：判断回环地址要用 `url::Host` 枚举，直接 `parse::<IpAddr>()` 会失败。
- **通用包发布**：DMG 改名后要同步 `examples/sign_update.rs` 里的文件名常量，否则签名工具会拒绝签名。
- **已接受的技术债（v1.4.3 审计结论，用户已确认接受，勿重复讨论）**：
  - 剪贴板 `changed()` 在持锁状态下做 `atomic_write`（含 `sync_all`），实测每次复制阻塞 UI 线程约 4 ms。**不改**：`drop_text`（`src/clipboard.rs:64-69`）的「写盘失败就恢复列表」依赖同步写盘的返回值，改异步会让磁盘写失败时用户看到成功提示、退出后记录消失。数据完整性优先于 4 ms 延迟。
  - 设置界面每帧两次 `format!("{:?}", self.settings)`（111 字段）。**不改**：实测每帧 6.3 µs，占 60fps 帧预算的 0.04%，且 `src/extras.rs` 的 `if !self.settings_open{return;}` 在格式化之前，窗口关闭时不执行。改成显式脏标记需要让所有修改 settings 的路径都递增版本号，漏一处就会导致设置不保存。
- **审计验收边界（用户已确认）**：`plugin_*` 子系统（约 5000 行）全部由 `#[cfg(feature="sdk-js")]` 门控（`src/lib.rs:56-67`），发布构建 `cargo build --locked --release` 不带 `--features`，这些模块不编译、发布版不可达，因此不在发布版审计范围内。开发或录制版开启 `sdk-js` 时才需要单独审计。
