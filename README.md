# AdvHD Runtime

## 目前能玩到哪里

截至 2026-11-29，以下范围仅适用于《少女之剑与秘密的协奏曲》的受测中文版本。Android 验收使用项目专用模拟器，运行时需自行提供游戏资源。

- **共通线与依夜主线**：共通线已在宿主跑完 4,948 页；依夜主线 13 章已在 Android 跑完 4,566 页，验证了中途存档、关闭进程后读档、片尾自然结束及通关返回标题。[依夜主线验收](docs/IYO_MAINLINE_VALIDATION.md)
- **后日谈与回想**：五篇 AFTER 后日谈均已在 Android 跑完；18 段回想也已在宿主和 Android 逐段验收。[全游戏覆盖记录](https://github.com/satyra/otome-no-tsurugi-research/blob/main/rounds/r30/REPORT.md)
- **尚待完整验收**：安娜、克莱尔、莉莉及 GRAND 主线共 52 章仍缺按整条路线从入口到结局的完整验收。共通线的 Android 逐页正文核对、真机兼容性及全游戏演出与原版的逐帧一致性也待验证。[分路线验收矩阵](https://github.com/satyra/otome-no-tsurugi-research/blob/main/rounds/r30/REPORT.md)

逆向研究现已暂停。我在自己的平板上用 Aether 试玩了这款游戏，人物边缘有些锯齿，整体体验已经满足我的游玩需求。继续为同一目标开发独立 Runtime 还需要投入大量时间复现和验证已有功能，因此决定先停在这里。

公开报告收录到 R51，包含脚本、图层、转场和渲染行为的证据与未决问题。[WorkBuddy 逆向研究报告](https://github.com/satyra/otome-no-tsurugi-research)

## 开发与验收记录

[round123 引擎恢复性能与快照验收](docs/ENGINE_SNAPSHOT_VALIDATION_20261115.md) · [round121 启动与呈现适配](docs/ENGINE_ADAPTATION_VALIDATION_20261115.md) · [round118 依夜主线覆盖](docs/IYO_MAINLINE_VALIDATION.md)

最新进展（round123）：测量并优化快照恢复传输、字节解码和归档按需读取。专用模拟器深层档进程冷恢复中位数约1.41秒，常规档约0.52秒；九个原存档冻结帧逐字节一致，新旧档及真实剧情续行回归通过。保留完整校验和原版已证实语义；精确计时口径、原版对照限制及验收记录见上方链接。

历史进展（round118）：依夜真实主线4,566页在专用Android模拟器完整通过，含四处跨进程冷读、ED_02自然结束和通关返回标题。支持范围见对应验收记录。

历史进展（round48）：AdvHD 独立 Android 模拟器已通过十五次点击，推进至第十六句 PC8334。
当时 Android 开场已接入脚本驱动的 BGM 和音效，逐帧转场、具名语音、存档和后续剧情尚待接入；后续支持范围以顶部最新验收记录为准。
见[Android入口](platforms/android/README.md)及[十三句基线证据](docs/compatibility/otohime-ws2-round46.md)。


历史进展（第四十三轮）：ARM64 Android字幕调试APK已显示真实开场首句，并由触摸输入驱动同一Rust VM到第二句（PC2278→2323）。普通测试226项、真实开场18项通过。当时限定两页、使用部分CPU宿主夹具，无背景演出或设备音频；见[验证报告](docs/compatibility/otohime-ws2-round43.md)与[Android构建说明](platforms/android/README.md)。

历史里程碑（2026-11-10）：同一 Rust VM 已用真实开场及调用脚本从 PC0 执行至首个文本等待 **PC2278**，验证已读、历史和等待快照。工作区225项、真实开场17项测试通过。当时是无图形核心验证，部分宿主事件与配置仍由显式测试夹具提供，尚无实际字幕显示、设备音频或可玩 Android 客户端。见[第四十二轮报告](docs/compatibility/otohime-ws2-round42.md)。以下资源检查说明和早期范围记录保留为各阶段背景。

早期增量提供只读资源检查。WillV2 ARC 和 PNAP 解析依据公开实现的格式调查。首个用户提供的游戏目录通过 ARC/PNAP 结构验证：20 个 ARC、133 个 PNAP；单独的结构检查不代表游戏可运行。具体样本和证据见[首个真实样本报告](docs/compatibility/otohime-20261109.md)，历史调查见[文件格式与指令调查](docs/AdvHD%20文件格式与指令调查.md)与 [Phase 1 实施范围](docs/Phase1%20首个实现增量.md)。

## 命令行

```text
cargo run -p advhd-cli -- inspect-arc path/to/file.arc
cargo run -p advhd-cli -- inspect-pna path/to/file.pna
cargo run -p advhd-cli -- inspect-game path/to/game
cargo run -p advhd-cli -- inspect-ws2-19-decoded path/to/already-restored.ws2
cargo run -p advhd-cli -- inspect-ws2-19910-raw path/to/raw.ws2
cargo run -p advhd-cli -- inspect-ws2-19910-flow-raw path/to/raw.ws2
```

- `inspect-arc` 按 WillV2 / Pulltop 布局校验非空索引，列出 UTF-16LE 名称和原始 payload 范围。该布局无固定魔数，结构匹配仅是格式线索。
- `inspect-pna` 按 `PNAP` 魔数读取记录，列出有符号坐标、尺寸和原始 payload 范围。空记录保留原始序号。
- `inspect-game` 按扩展名列出指定目录直属的 `.arc`、`.pna` 和 `.ws2` 普通文件，扩展名比较忽略 ASCII 大小写。输出仅表示候选资源，未验证文件格式、引擎、版本或兼容性。
- `inspect-ws2-19-decoded` 只读取已还原的脚本，显式使用 `DarthFly19Candidate` 的十二种结构规则。输出指令边界，不输出字符串，也不执行脚本。它不自动解旋、不探测版本；遇到未知或截断指令返回失败。

- `inspect-ws2-19910-raw` 显式分割原始 8 字节尾部，仅对正文 ROR2，使用原程序候选配置的 74 种结构规则。该配置限定于已研究 EXE 的证据，不承诺所有同版本游戏兼容，详见[原程序候选规格](docs/WS2_NATIVE_PROFILE.md)。

- `inspect-ws2-19910-flow-raw` 只读检查顶层 `01/02/06` 的直接转移目标，区分记录起点、正文末尾、记录内部及越界。不执行条件或脚本；默认限制 1,000,000 条索引记录，见[审计规格](docs/WS2_CONTROL_FLOW_AUDIT.md)。

当前 CLI 对单个普通文件设置 256 MiB 的读取上限，目录扫描最多枚举 10,000 个直属条目。读取上限只适用于命令行工具。命令均只读，结果输出到终端。检查失败时以非零状态退出。

## Rust 接口

- `advhd-script::Footer8Envelope::split_raw` 对未变换的 WS2 payload 显式分割编码正文与 8 字节原始尾部。两字段用途未知，详见 [外层规格](docs/WS2_ENVELOPE_SPEC.md)。原程序证据与旧工具 profile 有差异，不能用旧 `FF` 布局驱动 VM。

- `advhd-archive` 提供 `WillV2Archive::parse`。条目保留原始名称字节、文件偏移与原始 payload。调用方可显式选择 `PayloadTransform::Raw` 或 `PayloadTransform::RotateRight2`，文件名和扩展名不参与变换决策。
- `advhd-image` 提供 `Pna::parse`。记录借用完整的 40 字节元数据和原始 payload。容器还保留未知头部字节和最后一条 payload 之后的尾随字节。
- `advhd-image::decode_png_rgba8` 提供带预算的静态 PNG 原始 RGBA8 解码；不做颜色管理或 PNA alpha 语义转换。16 位 PNG/APNG 显式拒绝。规格见 [PNG 解码](docs/PNG_DECODE_SPEC.md)。
- `decode_embedded_png_rgba8` 同时返回 IEND 后的原始尾随切片，供存在尾随数据的 ARC 图像条目使用；严格单图入口仍拒绝尾随。尾随字节语义未知，不自动丢弃。
- `advhd-vm` 提供实验性的 `NativeProgram` / `NativeControlVm`：支持 `02/06` 直接跳转、`0B` 标志写入、`01` 标志/数值对立即常量比较和 `09` 数值赋值及四则运算；数值 RHS 支持已验证的间接索引。`NativeScriptVm` 提供宿主显式解析目标的 `04/05` 调用/返回。初始变量由宿主提供，标志 RHS 也支持间接索引，未知效果仍停止；变量回调尚未执行，不是游戏播放器，见[控制 VM 规格](docs/WS2_CONTROL_VM.md)和[数值与调用规格](docs/WS2_FLOAT_CALL_SPEC.md)。
- `advhd-core` 只提供平台无关的资源扩展名分类；本机目录扫描已移至 CLI 的 `host` 模块。
- `advhd-resource` 提供资源源、随机读取及有界整文件读取接口。CLI 通过本机文件适配调用，核心接口不使用路径或 Android URI。ARC/PNA 的字节切片解析 API 保持不变。
- `advhd-script` 提供候选 profile 下的 WS2 字节结构解码，返回借用的原始操作数与 PC，保留未知字段，不执行变量/控制流。支持范围见 [WS2 解码规格](docs/WS2_DECODE_SPEC.md)与[当前样本布局全集](docs/WS2_NATIVE_LAYOUTS.md)。

本增量的实现范围是资源索引、原始字节访问、静态 PNG 像素解码和分版本候选 WS2 指令的结构读取（旧工具配置十二种、原程序配置 74 种）。旧 Will ARC、PSP 解压、PNA 演出/alpha 语义、音频、其他版本的完整 WS2 解码、完整 WS2 执行、Lua 执行、图形渲染、Android 与存档属于后续阶段。

当前样本的 203 个 WS2 已全部扫描到正文 EOF，共 348,526 条结构记录，覆盖 74 个 opcode；其中只有 141 个不同正文。逐条边界与独立探针一致。这仅消除了当前样本的已知结构解码阻塞，仅有受限控制指令单步执行，尚未实现完整剧情执行。见[集中推进报告](docs/compatibility/otohime-ws2-round9.md)。

## 验证

需要可用的 Rust 工具链。本次 Windows 开发环境安装在用户目录 `LocalAppData/RustGNU`，没有修改系统 PATH。在本机新开的 PowerShell 中可先执行：

```powershell
$env:RUSTUP_HOME = "$env:LOCALAPPDATA/RustGNU/rustup"
$env:CARGO_HOME = "$env:LOCALAPPDATA/RustGNU/cargo"
$env:Path = "$env:CARGO_HOME/bin;$env:Path"
```

其他已经安装 Rust 的环境直接使用自己的工具链，不需要上述本机路径。PNG 解码使用开源 `png` crate，具体锁定版本、传递依赖和许可见[依赖清单](docs/THIRD_PARTY_DEPENDENCIES.md)。

CI 显式使用 Rust 1.99.1，包含 Windows/Linux 宿主检查与 Android ARM64 库类型检查；本机 `stable` 不自动锁版本，复现时请核对 `rustc --version`。CI 配置存在不表示远端已运行通过。Android 检查尚不涉及 NDK 链接、JNI 或 APK。

```text
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

接入真实样本时，先用合法取得的本地游戏目录运行候选扫描，再分别检查目标 ARC 和 PNAP。记录样本版本和哈希，将条目名称、数量和原始数据范围与调查文档所列工具的结果对照。游戏资源保留在本地。

跨平台迁移的基线、验证结果和限制见 [迁移记录](docs/MIGRATION_EXECUTION.md)，接口与版本边界见 [Runtime 约定](docs/RUNTIME_CONTRACTS.md)。Android 仍为第一交付目标；本轮未创建桌面游戏宿主。

最新调查：`AdvHD.cmv` 中的补丁脚本与原游戏运行时正文一致，已通过现有 ARC 解析器及显式外部样本测试验证。不能只按 `.arc` 扩展名确定有效资源来源，详见[第十四轮报告](docs/compatibility/otohime-ws2-round14.md)。

连续执行诊断：`trace-archive-script <archive> <entry-index> <flag-count> <number-count> <steps>` 使用显式零初始化研究状态，记录来源、PC 与阻塞原因；不是自动启动器。`NativeScriptVm::run` 支持预算切片和调用栈跟踪，真实开场目前停在消息窗口相关的 `0x16`，见[第十五轮报告](docs/compatibility/otohime-ws2-round15.md)。

第十六轮增量：`0x16` 已提供宿主窗口请求及应用/效果等待两阶段接口（部分支持）。真实开场在测试注入完成事件后推进至 PC 3 的 `0x64`；尚未到首个文本等待点。未实现窗口动画或自动确认，详见[消息窗口规格](docs/WS2_MESSAGE_WINDOW.md)和[验证报告](docs/compatibility/otohime-ws2-round16.md)。
