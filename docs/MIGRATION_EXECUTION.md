# 最小迁移执行记录

日期：2026-11-06。用户批准后执行；Android 保持第一交付目标。

## M0：保存基线

- 实现基线提交：`6e5b256d2df214c0b2307ea5c87b58a40da18058`，包含原始四 crate、配置、README、测试和 Phase 1 记录。
- 架构规划独立提交：`ed372a3`。此前文档描述的是审计时快照，不代表迁移后的代码状态。
- 作者：`satyra <42938603+satyra@users.noreply.github.com>`。基线不含游戏资源、凭据或构建产物。
- Windows GNU / Rust 1.99.1：fmt check、Clippy `-D warnings`、workspace tests 均通过，原 22 项测试全部通过。

## M1：边界迁移

独立实现提交：`8c8eadf`。可与 `6e5b256` 基线比较或按提交回退。

`advhd-core` 现在仅保留纯资源扩展名分类。本机目录扫描、Path/PathBuf、文件打开与 seek/read 位于 CLI `host` 模块；目录直属条目上限、候选排序、扩展名规则保持原样。

新增 `advhd-resource`：关联类型的不透明 ID、源枚举/打开、`ResourceReader::length/read_at`、`read_all_bounded`。CLI 的 ARC/PNA 检查已实际使用该读取边界。没有 Android URI、窗口、JNI 或平台路径进入资源契约。资源枚举的具体范围由源规定；本机源枚举的是扩展名候选，不是全目录资源优先级解析。

整文件读取保留 256 MiB CLI 上限，支持短读拼接，按实际读取字节数防止长度低报/读取时增长绕过预算。权限与 IO 错误直接传播。一个可观察的错误优先级差异：同时超限且无法打开的文件现在先报告打开错误；正常可打开的超限文件仍报告相同超限信息。

ARC/PNA 解析器与原有 22 项测试不修改。没有新增引擎格式、像素解码、WS2 指令、游戏识别能力或平台宿主。

## M2：版本与接口契约

见 [RUNTIME_CONTRACTS.md](RUNTIME_CONTRACTS.md)。继续显式选择 WillV2/PNAP，没有从扩展名自动推断脚本版本。profile、输入、渲染、音频与存档的数据边界已记录；因缺少真实脚本证据和消费者，没有添加空类型或未经证实的 opcode。未来实现仍需真实样本规格与测试。

## M3：验证设施

新增 GitHub Actions 配置，Rust 版本固定为 1.99.1，Windows/Ubuntu 执行格式、Clippy、测试，单独对四个公共库进行 Android ARM64 类型检查。该 CI 不创建任何桌面宿主；未推送时远端工作流尚未执行。NDK/API 版本将在 Android 链接阶段选定，本轮不声称锁定了完整 Android 构建链。

本地 Windows GNU / Rust 1.99.1 验证：原 22 项加资源接口 6 项、文件适配 3 项，共 31 项测试通过；fmt check、Clippy `-D warnings` 通过。原 ARC/PNA 源码与原有测试相对基线的 Git 差异为空。新增测试覆盖短读/Interrupted、错误传播、长度低报增长、精确及零预算、枚举限制、排序、范围读取和内容一致性。

Android `aarch64-linux-android` 标准库已安装，以下命令在本机通过（仅类型检查，不链接/运行）：

```text
cargo check --locked --target aarch64-linux-android -p advhd-archive -p advhd-image -p advhd-core -p advhd-resource --lib
```

真实游戏样本验证仍为 0，Android APK/设备运行、Linux/Windows 游戏宿主及 macOS/Steam Deck 均未验证。远端 CI 尚未执行，本轮提交仅保存在本地。

## 后续范围

继续 Android 优先：取得真实 ARC/PNAP/WS2 样本后先校正规格，再做 SAF/生命周期接入与实际剧情垂直切片。缺少样本时不伪造兼容结论。Windows 游戏宿主等待 Android MVP；本轮没有同时开发多平台客户端。
