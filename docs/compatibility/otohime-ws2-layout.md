# Otohime WS2 指令布局证据

日期：2026-11-09。本记录基于 Otohime 的两个 ARC 样本条目，以及公开工具 [`DarthFly/advhd_ws2_tools` 固定提交 `d30d48c809b7c809fde21ab920aa5dd548a31d28`](https://github.com/DarthFly/advhd_ws2_tools/tree/d30d48c809b7c809fde21ab920aa5dd548a31d28)，整理首批小型静态解码布局。没有运行游戏、游戏脚本或参考仓库中的 PHP 程序。

## 范围与字节处理

- 样本为 `Rio.arc` 条目 #0（`ANa002a.ws2`，146 字节）和 `Rio1.arc` 条目 #0（`anna_1_01.ws2`，84,302 字节）；样本背景见[样本报告](otohime-20261109.md)。
- 解码布局针对 ARC 条目 payload 逐字节 ROR2 后的字节，变换为 `b.rotate_right(2)`；未修改 ARC 文件。
- `DarthFly19Candidate` 是受限的候选配置，仅表示这些已支持指令采用参考工具的 1.9 布局。它不证明样本引擎的完整版本、不代表完整 WS2 覆盖，也不构成运行兼容性结论。参考工具 README 列出多个脚本版本，并提示其他游戏可能含未支持指令；本记录没有确认 Otohime 属于该工具完整测试对象。
- NUL 终止字符串按字节解析：读取到下一个 `0x00`，结构扫描保留原始字节及终止符，不将内容硬编码或预先解码为 UTF-8。参考 `Reader::getString` 调用字节串读取；UTF-16 是单独选择的读取方式。
- 每条指令的 opcode 固定为 1 字节。参数字段长度按字节计；除参考方法明确读取为整数的字段外，参数应保留为原始字节。参考 Reader 对 word/dword 使用小端读取。

## 已确认的布局

以下只描述编码结构，不推断 opcode 的运行语义。`S` 表示一个 NUL 终止字节串，`B<n>` 表示恰好 n 个原始字节，`U16LE`/`U32LE` 表示参考 Reader 按小端读取的 2/4 字节整数。总长度包含 1 字节 opcode。

- `04`：`RunFile` 经 `AbstractNullByteText` 读取一个 `S`；总长 `1 + encoded_len(S)`。
- `05`：`Unk05` 通过 `AbstractUndefined` 声明参数长度为 0；总长 1 字节。
- `0B`：`SetFlag` 读取 `U16LE + B<1>`；总长 4 字节。
- `1E`：`PlayMusic` 读取 `S + S + B<17>`（候选版本 1.9）；总长 `1 + encoded_len(S1) + encoded_len(S2) + 17`。参考方法在版本 `<=1.06` 时读取 13 个尾随字节，版本 `>1.06` 时增加 4 字节。
- `51`：`VariableUnk51` 读取 `S + S + B<7>`；总长 `1 + encoded_len(S1) + encoded_len(S2) + 7`。
- `FF`：`FileEnd` 读取 `U32LE + B<4>`；总长 9 字节。

对 `1E`、`51`、`05`、`FF` 的参数仅记录源码明确规定的字段宽度，不赋予其余运行含义。

## 样本边界核对

### Rio.arc 条目 #0

变换后 payload 长 146 字节。raw SHA-256 为 `ed11080fa763da14e0f29a701a0e78046a1e290006f301a8cbf0bd1b0bd9ef41`；ROR2 后 SHA-256 为 `81e694cd8d2885157ba1c7a094e90afd8468fe314d15562fb70c9332563e609e`。

- PC `0`：`04`，下一条边界 PC `13`。
- PC `13`：`51`，下一条边界 PC `54`。
- PC `54`：`51`，下一条边界 PC `95`。
- PC `95`：`51`，下一条边界 PC `136`。
- PC `136`：`05`，下一条边界 PC `137`。
- PC `137`：`FF`，下一条边界 PC `146`，正好到达 EOF。

这些边界仅证明该短条目在上述布局下可顺序解析到 EOF，不证明控制流或指令语义。

### Rio1.arc 条目 #0

变换后 payload 长 84,302 字节。raw SHA-256 为 `fde9e0b5fa0e4de4d8b3a9f721d226be1838beaaef3a7dd496c781d6c2b0c74b`；ROR2 后 SHA-256 为 `84fea148f990a7e44feaa23d4f2361a1bcca4eb48138a1dec1f45202284cee1c`。

- `1E` 位于 PC `0`，按候选 1.9 的双字符串加 17 字节布局，下一 PC 为 `34`。
- `0B` 位于 PC `34`，按 `U16LE + B<1>` 布局，下一 PC 为 `38`。
- PC `38` 的 opcode 为 `14`，本记录未确认其布局。仅支持本记录六种 opcode 的解码器应在 PC `38` 报告未知指令并停止，不猜长度或继续扫描。

## 独立静态统计的限制

另一份独立六 opcode 静态 metadata 扫描统计为：203 个 WS2 条目 payload 共 `6,710,309` 字节；按这些已知布局消耗 `23,311` 字节，其中完整到达可判定边界的字节为 `23,158`。这仅反映极小部分结构可由当前六条布局解释；不得用条目数比例推断游戏级 opcode 覆盖率或运行兼容性。重复 payload 也不能视为独立脚本案例。

独立探针中，71 个条目扫描到物理 EOF，但其原始 payload 只有 9 个不同 SHA-256；另 132 个条目停在第一个未知 opcode。首个未知 opcode 的条目数为：`00:1`、`01:22`、`0E:1`、`14:4`、`16:59`、`1C:2`、`28:1`、`29:1`、`33:1`、`38:37`、`3F:1`、`45:1`、`64:1`。这是停止位置分布，不是所有指令的出现频率。

后续优先核对 `16`、`38`、`01` 的公开读取规则和样本边界，再扩展 profile。它们的执行语义、后续未扫描区域以及变量/跳转/调用规则仍待验证；当前不据此实现 VM 行为。

## Rust 实测结果（2026-11-09）

使用 [真实样本测试](../../tests/compatibility/WS2_CHECK.md) 对 20 个 ARC 中全部 203 个 `.ws2` 条目进行 ROR2 后的结构扫描，得到 71 个物理 EOF、132 个未知指令停止、0 个定宽字段截断、0 个未终止字符串，共读取 747 条完整记录。按已读 opcode 统计为 `04:71`、`05:72`、`0B:4`、`1E:4`、`51:525`、`FF:71`，与独立探针统计一致。

扫描耗时 4.18 秒，仅为本次桌面测试观测，不是 Android 性能保证。原始日志在仓库外 `D:\BaiduNetdiskDownload\AdvHD资源解包-少女之剑-20261109\analysis\real-ws2-rust.log`；包含包名、条目序号、PC、候选配置和最多 8 字节错误上下文，不提交游戏脚本。测试通过表示扫描符合当前候选布局，不能将 132 个未知条目视为解码成功。

## 改动范围与回归

本次增加 `advhd-script`、只读 CLI 子命令、合成测试和外部样本扫描；现有 ARC、PNAP、PNG、资源读取模块没有修改。原有 37 项常规测试和新增 12 项测试共 49 项通过；3 项外部样本测试在常规测试中默认忽略，本次另行执行并通过其中的 WS2 扫描。既有图像实测结果保留，不声称本轮重新执行了全量像素扫描。

`cargo fmt --check`、工作区所有 target 的 Clippy（警告作为错误）通过；五个公共库的 `aarch64-linux-android` 类型编译检查通过。这不包含 Android NDK 链接、JNI、APK 或真机运行，远端 CI 尚未验证。

## 参考来源与许可

布局依据来自固定提交中的 [`Reader.php`](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Reader.php)（NUL 字符串、小端整数读取）、[`AbstractNullByteText.php`](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes/AbstractNullByteText.php) 和 [`RunFile.php`](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes/RunFile.php)、[`Unk05.php`](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes/Unk05.php) 和 [`AbstractUndefined.php`](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes/AbstractUndefined.php)、[`SetFlag.php`](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes/SetFlag.php)、[`PlayMusic.php`](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes/PlayMusic.php)、[`VariableUnk51.php`](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes/VariableUnk51.php) 和 [`FileEnd.php`](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes/FileEnd.php)。固定提交的 [README](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/README.md) 说明版本选择；仓库附有 [MIT 许可证](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/LICENSE)。本记录只引用结构事实，没有复制其实现。参考仓库快照保存在仓库外 `D:\codex\analysis\references\advhd_ws2_tools-d30d48c`。

本地静态探针为 `D:\codex\analysis\otohime_ws2_layout_probe.py`。它读取 ARC 索引与 payload，在内存中执行 ROR2，仅输出条目名、长度、哈希及核对边界，不输出脚本正文。
