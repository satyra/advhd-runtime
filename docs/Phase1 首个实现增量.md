# Phase 1 首个实现增量

日期：2026-11-06。用户已批准开始实现。本增量以公开代码证据为基础实现只读资源检查，不宣称游戏兼容。

## 目标与边界

交付可测试的 Rust workspace：WillV2 ARC 索引及原始条目、PNAP 索引及原始子图、游戏目录候选扫描、只读命令行工具。暂不包含旧 Will ARC、PSP 解压、PNG 像素解码、音频解码、WS2 解码/VM、Renderer、Android 宿主和存档。

依据《AdvHD 文件格式与指令调查》2.1、3.1 的固定源码证据实现；这些规格尚未通过本项目真实游戏样本验证。字段语义未知的字节完整保留。不得因合成测试通过将功能标为“真实游戏已验证”。

## 接口与实施顺序

1. 建立 `advhd-archive`、`advhd-image` 的借用式解析 API；元数据只读、payload 生命周期与输入一致。错误含字段/偏移，不静默吞错。
2. 实现 WillV2 的长度、UTF-16LE 名称、相对数据区地址和完整索引约束。仅明确请求时进行字节右旋 2 位；不按文件名自动解旋。
3. 实现 PNAP magic、固定表、累计 payload 偏移；空记录不删除，XY 为有符号值，未知头/记录字节及尾随数据保留。
4. `advhd-core` 提供候选目录检查，`advhd-cli` 提供 inspect-arc、inspect-pna、inspect-game。候选证据与引擎识别分开；不解包写盘，不执行脚本。
5. 解析器独立测试、真实样本接入说明、CLI smoke tests、格式与静态检查。整合后记录实际结果。

只建立当前有职责的模块，后续阶段按依赖引入其他 crate，不预置空 VM 或假功能。

## 输入契约与验收

- 外部输入必须校验长度、溢出、终止符和 payload 边界；根据输入可容纳的最小记录数约束分配，不按未验证 count 大量分配。
- 文件名不静默修复或归一化，重名保持原序，不实现未经验证的覆盖规则。
- 合成样本覆盖有效结构、多记录、空 payload、非 ASCII 名称、错误编码、表截断、错误 count、越界偏移以及 PNAP 空记录/负坐标/未知字段保留。
- 对有效 fixture 的每个截断位置检查不会 panic；测试失败须直接暴露，不以 catch-all 改成成功。
- CLI 文件读取有明确上限，目录扫描只读；输出只报告实际实现范围，失败退出非零。
- `cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` 通过后交付。
- 真实游戏验证需用户提供合法样本目录；缺少样本时记录“未执行”，不将本增量称为 Phase 1 全部完成。

## 协作分工

Astra 负责范围、规格、集成与验收；GPT-6.1 Sol 搭建 workspace、API 和 CLI 集成；GPT-6 Luna 按接口实现解析器及必要测试，并准备工具链。独立文件可并行修改，接口变更先协调。

## 本轮交付与验收结果

2026-11-06：上述四 crate、CLI 和测试已实现，当前仅保存在本地工作区，未提交或推送到 GitHub。

- 环境：Windows x86_64，Rust/Cargo 1.99.1，`stable-x86_64-pc-windows-gnu`；工具链安装在用户 LocalAppData/RustGNU 下，使用 Rust 自带 GNU 链接组件。
- `cargo fmt --all`：完成格式化。
- `cargo clippy --workspace --all-targets -- -D warnings`：通过。首次检查发现测试中的不必要 Vec 分配，已改用固定数组后通过，无 lint 豁免。
- `cargo test --workspace`：22 项通过，0 项失败。ARC 10 项、PNAP 5 项、CLI 集成 7 项；无真实游戏测试混入计数。
- 实际覆盖：UTF-16 中文及代理项、错误编码保留原字节、重名原序、显式右旋、索引/payload 边界、逐字节截断、PNAP 空记录/负坐标/未知元数据/尾随字节、CLI 退出状态、路径上下文、只读性和 256 MiB 读取限制。
- 影响范围：新增资源检查模块和开发文档，没有修改两份调查结论，没有原版游戏资源或第三方运行时进入仓库。

真实样本验证仍为 0。用户正在寻找资源；本轮在此暂停，不把本增量视为 Phase 1 全部完成。下一步先使用真实文件复核规格与解析结果，按 tests/compatibility/README.md 记录来源、哈希与差异，再决定补充格式、像素/音频解码或后续脚本研究。
