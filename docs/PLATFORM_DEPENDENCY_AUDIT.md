# 平台依赖审计

日期：2026-11-06。范围：迁移前 AdvHD 工作区全部 4 个 crate、Cargo 配置、测试和开发说明。以下保留只读审计快照；后续基线保存与修改见 [迁移记录](MIGRATION_EXECUTION.md)。

## 1. 基线与结论

远端/本地 HEAD 为 `ca7d11cd781da867fd3030029d32b18d462b5398`，该提交只有调查文档。Rust workspace、README 与 Phase 1 测试仍是未跟踪的本地文件，因此不能仅引用 HEAD 重现本次代码审计。实施迁移前应先保存这份已测试的源码基线；本轮不提交或推送。

**Android 专属直接依赖：0。Android 专属传递 crate 依赖：0。** Cargo.lock 只有四个工作区包；没有 JNI/Kotlin/Gradle/NDK 配置，没有 Android/Windows/macOS 原生 API 引用，也没有 wgpu、Oboe 或其他运行时依赖。这个结论限定当前代码树，不能外推到未来引入的组件。

现有 ARC/PNA 解析实现可直接复用；主要架构债是 core 放置了本机目录访问。标准库跨平台 API 不等于 Android 专属依赖，也不意味着任意文件来源都能适配。当前验证平台只有 Windows GNU，未做 Android、Linux、macOS 或 Steam Deck 构建/运行认证。

## 2. 按模块审计

### A01：ARC 解析——已平台无关，保留

证据：[API](../crates/advhd-archive/src/lib.rs) 的 `WillV2Archive::parse(&[u8])`；[解析实现](../crates/advhd-archive/src/parse.rs) 的 UTF-16LE、`from_le_bytes` 和 checked 偏移；`PayloadTransform` 为显式 Raw/RotateRight2。

无 `File`、`Path`、JNI、平台 API；返回借用 payload，不修改源数据。当前限制是格式覆盖（仅 WillV2 非空索引），不是平台限制。不为战略调整改写它，也不按宿主文件系统规则归一化包内名称。

使用 `usize` 表示进程内切片位置合理；目标 Android ARM64 和桌面 64 位均可表达 u32 字段。若未来扩大目标或设计存档/FFI，需要检查转换与固定宽度编码；当前没有存档，不能把“未来不能序列化 usize”误报为已有存档缺陷。

### A02：PNAP 解析——已平台无关，保留

证据：[API](../crates/advhd-image/src/lib.rs)、[解析实现](../crates/advhd-image/src/parse.rs)。输入为切片；魔数、固定记录表、signed XY、未知头/记录字节、空记录和尾随数据均在 Rust 中处理。

没有图形设备或图像系统 API，名字叫 image 也不代表已实现像素解码/渲染。当前只有容器元数据和原始字节读取。将来 PNG 解码和 alpha 行为必须依据样本，不把平台图像库默认值当作引擎规范。

### A03：core 目录扫描——唯一直接侵入核心边界的宿主 IO

证据：[core lib.rs](../crates/advhd-core/src/lib.rs) 第 3–7 行导入 `std::fs`、`Path/PathBuf`；第 20–22 行 `ResourceCandidate.path`；第 28 行 `scan_game_directory`、第 30 行 `fs::read_dir`。

它并非 Windows API，在桌面 Rust 上有可移植基础；问题是它要求普通路径和目录枚举，Android SAF URI 无法直接满足。它目前也只是候选扫描，不是完整 Runtime Core。

建议审核后将本机扫描实现移到 CLI 的宿主适配模块，在有 Android 消费者时再提炼最小 ResourceSource。不要删除过滤/普通文件检查和 10,000 条目录预算。风险级别：Android 文件接入前必须处理；现在不阻塞纯解析器测试。

### A04：路径、名称和覆盖顺序——需要区分宿主与游戏语义

core 按 ASCII 不区分大小写匹配文件扩展名，忽略非 UTF-8 扩展名，排除非普通文件，并按 PathBuf 排序。这些是当前 CLI 候选展示规则，不是已验证的 AdvHD 名称查找/patch 规则。

Windows、Linux、macOS 在大小写、编码和 Unicode 规范化上可能不同；未来 Resource Manager 使用逻辑资源身份和原始名称证据，不把 PathBuf 排序或文件系统大小写规则用于游戏资源优先级。现有包内重名保留原序的测试应保留。

### A05：CLI 文件与终端——宿主层合理，不能上移到核心

证据：[CLI main.rs](../crates/advhd-cli/src/main.rs) 的 `args_os`、stdout/stderr、`read_input`、`fs::metadata`、`File::open` 和 `Read::take`。参数、路径、终端 IO 的职责应留在 CLI。

读取上限 256 MiB、防文件增长的有界读和目录上限是工具策略，不是格式限制。未来手机可能需要大包随机读和更低内存峰值，但无真实样本不能直接估算。先新增带预算的资源访问层，保持现有检查命令及错误退出行为。

### A06：测试与构建——可迁移但尚未跨平台验证

证据：[CLI 集成测试](../crates/advhd-cli/tests/inspect.rs) 使用 `temp_dir`、本机子进程和 `env!("CARGO_BIN_EXE_advhd-cli")`；不写死 `.exe`，有利于桌面移植。临时文件路径、权限和 256 MiB+1 的 `set_len` 仍需要不同系统实际运行。`set_len` 不保证所有文件系统都稀疏，低空间设备不宜直接照搬此宿主测试。

ARM64 Android 不能直接运行桌面子进程测试；拆分为可在 host 执行的格式单元测试、目标编译检查和 Android 集成测试，不能删除既有 CLI 覆盖。当前没有 CI 矩阵、固定 Rust 版本文件、目标平台依赖分支；Cargo.lock 只锁包依赖，不锁编译器/NDK。

README 中 LocalAppData/RustGNU 是本机开发说明，不是运行时依赖。跨平台构建文档需保留通用 cargo 命令，并把该说明作为 Windows 开发环境附录，不让其他平台依赖这个目录。

### A07：尚不存在的模块——不能审计为“已完成解耦”

WS2 Parser、VM、GameState、SceneManager、Renderer、Audio、Input、Save、Resource Manager、Android 宿主均未实现。没有“清理现有 Android VM”这项工作；需要在新增功能时遵守设计边界。现有两个格式 crate 可复用，不等于未来整套引擎无需适配。

版本兼容层目前没有通用 profile 类型，只有明确的 WillV2/PNAP API 与调查证据。新增 profile 时保留格式、编码和语义差异，不能统一成跨平台通用猜测格式。

## 3. 复验与可复用范围

原基线为 Windows GNU 上 22 项合成测试（ARC 10、PNAP 5、CLI 7），fmt 和 Clippy 通过。2026-11-06 本次只读复验：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` 全部通过，仍为 22 项测试。使用本机 Rust 1.99.1、x86_64-pc-windows-gnu 工具链。真实游戏样本验证仍为 0；此项目没有 NekoPack 的 DAT/MNG 差分结果可借用。

可直接保留：两个解析器的实现/API/测试、显式变换、错误上下文与 CLI 的只读检查逻辑。需移动而非重写：本机目录扫描。需后续新增：资源访问边界、版本 profile、状态/事件契约与设备后端。此结论不承诺二进制 ABI 兼容或未经测试的平台运行。

## 4. 审计方法与限制

阅读所有当前 crate 源文件、manifest、lock、README 及 Phase 1 验收，搜索平台符号、文件访问、数值转换和 cfg，并复验既有测试。记录审计前后代码/配置/测试文件 SHA-256，防止未提交源码被无意改动。

本轮没有获取游戏资源，没有新增依赖、平台工程或 CI，没有修改格式推断，没有进行设备实测。后续每个平台的“可运行”结论必须附目标、构建与真实场景记录。
