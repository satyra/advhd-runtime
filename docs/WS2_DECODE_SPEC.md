# WS2 字节结构解码规格

**2026-11-10 更正与限制：** 原程序证据显示正文与末尾 8 字节分开加载，且 `33`、`13` 的原程序布局与公开工具并不一致。现有 `DarthFly19Candidate` 保留为工具兼容的调查模式；尤其 `FF + B[8]` 不能用作原引擎执行规格。历史扫描到 EOF 不代表正确识别了全部真实指令。新文件边界入口见 [WS2 外层规格](WS2_ENVELOPE_SPEC.md)，没有把有冲突的 `33`、`13` 加入该工具 profile。另设独立的 [`AdvHd19910Candidate`](WS2_NATIVE_PROFILE.md)，包含这两条的原程序候选布局与单字节 `FF`。

## 输入与边界

`advhd_script::Decoder::new(bytes, Profile::DarthFly19Candidate)` 接收调用方已经还原的 WS2 字节。对于当前调查的 Otohime ARC 条目，还原是逐字节循环右移 2 位（ROR2）。解码器不依扩展名或 EXE 版本选择 profile，也不尝试还原或探测输入。`DarthFly19Candidate` 只登记固定版本工具和下述样本证据共同支持的结构，不表示通用 AdvHD 1.9 兼容。

从输入偏移 0 开始逐条读取。每条记录由一个 opcode 字节和依 profile 决定的操作数组成。所有偏移均相对还原后输入的开头。字符串以第一个 `00` 字节终止，允许空串和非 UTF-8 字节；终止符计入记录长度。按宽度读取的未知字段原样保留。

`Decoder::next_instruction()` 返回 `Result<Option<Instruction>, DecodeError>`。成功记录包含 `pc`、`next_pc`、`opcode` 和借用的原始 `operands`（不含 opcode，包含 NUL 和其余操作数字节）。解码过程不为指令或错误分配堆内存。`position()` 返回下一条记录的起点；只有完整读取该记录后才推进。输入恰好用尽时返回 `Ok(None)`；`0xFF` 不改变这一规则。

未登记 opcode、定宽字段截断和缺少字符串终止符分别报告 `UnknownOpcode`、`Truncated` 和 `UnterminatedString`。错误保留失败记录的 `pc`、可用的 `opcode` 和至多 8 字节的原始上下文；截断和缺终止符另带失败字段的偏移。普通错误显示和调试输出不打印操作数或原始上下文。失败后再次读取会返回相同错误；不会跳过字节重同步。

这个接口仅给出线性字节边界。它不判断代码可达性、地址有效性、变量或调用语义，不加载 Lua，也不运行任何脚本。

## Profile 登记

结构来源是 [`DarthFly/advhd_ws2_tools@d30d48c`](https://github.com/DarthFly/advhd_ws2_tools/tree/d30d48c809b7c809fde21ab920aa5dd548a31d28) 的 1.9 工具模式。下文 `S` 表示一个字节 NUL 终止串（长度含终止符），`B[n]` 表示读取并保留 `n` 个原始字节。工具的类名只用于定位来源。下列十二项由 `Profile::supported_opcodes()` 按 opcode 升序列出。

- `0x04`：`S`，记录长度 `1 + len(S)`。来源：[RunFile](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes/RunFile.php) 的 [AbstractNullByteText](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes/AbstractNullByteText.php) 路径；样本 `Rio.arc #0` 偏移 `0`。
- `0x05`：无操作数，记录长度 `1`。[Unk05](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes/Unk05.php) 为 [AbstractUndefined](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes/AbstractUndefined.php) 提供零字节操作数长度；样本 `Rio.arc #0` 偏移 `136`。
- `0x0B`：`B[3]`，记录长度 `4`。[SetFlag](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes/SetFlag.php) 读取小端 `u16` 和一个字节；本解码器原样返回三字节。样本 `Rio1.arc #0` 偏移 `34`。
- `0x1E`：`S, S, B[17]`，记录长度 `18 + len(S1) + len(S2)`。[PlayMusic](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes/PlayMusic.php) 在版本值大于 `1.06` 时读取 17 字节后缀；样本 `Rio1.arc #0` 偏移 `0`。
- `0x51`：`S, S, B[7]`，记录长度 `8 + len(S1) + len(S2)`。来源：[VariableUnk51](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes/VariableUnk51.php)；样本 `Rio.arc #0` 偏移 `13`、`54`、`95`。
- `0xFF`：`B[8]`，记录长度 `9`。[FileEnd](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes/FileEnd.php) 读取小端 `u32` 和四个字节；本解码器原样返回八字节。样本 `Rio.arc #0` 偏移 `137`。若记录后还有字节，下一次读取仍会从 `next_pc` 开始。

## 样本观察

第四轮（2026-11-10）新增 `0x37 = S`、`0x6F = S`：均为一个 NUL 终止字节串，总长 `1 + len(S)`。固定来源的 `ClearLayer.php`、`VariableUnk.php` 均继承 `AbstractNullByteText.php`。类名不是执行语义证明。样本 `Rio1.arc #1` 为 `37 [5,8)`；`Rio.arc #71` 为 `6F [59,77)`，随后还有一条 `6F`。运行时观察与证据限制见[第四轮记录](compatibility/otohime-ws2-round4.md)。

第三轮新增候选布局：`0x53 = S, S`，总长 `1 + len(S1) + len(S2)`，来源固定提交的 `VariableUnk4.php`；`0x64 = B[1]`，总长 2，来源 `Unk64.php` 和 `AbstractUndefined.php`。`Rio.arc #71` 的 `53 [19,59)` 后为未知 `6F`；`Rio1.arc #1` 的 `64 [3,5)` 后为未知 `37`。两者的执行语义均未知，详见[第三轮记录](compatibility/otohime-ws2-round3.md)。

新增两条候选布局（2026-11-09）：

- `0x16`：`B[2]`，总长 3 字节。[Unk16.php](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes/Unk16.php) 的实际分支是版本 `>1.06` 时读取两字节；旧分支只读一字节，本 profile 不支持旧分支。样本 `Rio1.arc #1` 的 `[0,3)` 符合此候选布局，随后为未知 `64`。
- `0x38`：`S, B[1]`，总长 `2 + len(S)`。[VariableUnk3.php](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes/VariableUnk3.php) 读取 NUL 字节串后再读一个字节。样本 `Rio.arc #71` 的 `[0,19)` 符合此候选布局，随后为未知 `53`。

这两条的运行含义仍未知。`0x01` 尚未登记：来源存在按配置和下一字节决定长度的启发式分支，不能将其直接当成通用格式。详见[第二轮排查](compatibility/otohime-ws2-round2.md)。

样本来源见 [Otohime 静态证据](compatibility/otohime-script-evidence.md)。以下位置均为十进制、区间右端不包含在当前记录中。未将样本操作数写入仓库。

- `Rio.arc #0`，146 字节；ROR2 后 SHA-256 为 `81e694cd8d2885157ba1c7a094e90afd8468fe314d15562fb70c9332563e609e`。线性边界：`04 [0,13)`、`51 [13,54)`、`51 [54,95)`、`51 [95,136)`、`05 [136,137)`、`FF [137,146)`，正好耗尽输入。
- `Rio1.arc #0`，84,302 字节；ROR2 后 SHA-256 为 `84fea148f990a7e44feaa23d4f2361a1bcca4eb48138a1dec1f45202284cee1c`。前缀：`1E [0,34)`、`0B [34,38)`；在 `pc=38` 遇到本 profile 未登记的 `0x14` 后停止。该前缀结果不说明其余字节的结构或执行路径。
