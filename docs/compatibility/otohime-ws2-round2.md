# WS2 第二轮结构排查

日期：2026-11-09。基线提交 `50bd85d`；沿用同一真实样本，不运行游戏、PHP 工具或脚本。历史六指令结果保留在 [第一轮记录](otohime-ws2-layout.md)。

## 证据与取舍

源码固定于 `DarthFly/advhd_ws2_tools@d30d48c809b7c809fde21ab920aa5dd548a31d28`，MIT 许可登记不变。

- [Unk16.php](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes/Unk16.php)：实际代码在版本大于 1.06 时读取两字节，小于等于时读一字节。当前候选 1.9 profile 增加 `16 + B[2]`，不套用到其他版本。
- [VariableUnk3.php](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes/VariableUnk3.php)：读取 NUL 字节串及一个额外字节。增加 `38 + S + B[1]`，保留原始操作数，未知字段不赋予含义。
- [Condition.php](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes/Condition.php)：`01` 先读取配置字节；配置属于十进制 2/128/129/130/192 时再读 14 字节。配置 3 的路径额外窥视下一字节，并带特定脚本差异注释。这是工具的判断规则，不足以认定通用格式；当前仍不登记 `01`，也不推断条件和跳转语义。

## 样本观测

- `Rio.arc #71`，110 字节：`38 [0,19)` 后遇到 `53`。原始 SHA-256 `fdfc5ea9350010065be95aa880b54c8a4881c2489bf7abdf3cf622204c1020cd`；ROR2 后 `0ed80f91a4d4dc4695cda34d280f64d956c2b76dc2f1407f9e796f61b645d680`。
- `Rio1.arc #1`，66,566 字节：`16 [0,3)` 后遇到 `64`。原始 SHA-256 `33ad6bab5de14ac8dfa1e617c664ea57835a65203f54e981be205ee10ccf8d8b`；ROR2 后 `b5ec9366792a6ea3083fb675a872ee0db0aeae53b54abc7692651f7593d83314`。
- 当前停止在 `01` 的 22 个条目，配置字节分别为 2（19 个）、128（1 个）、130（2 个）。按来源长结构观察的两个候选地址均未超出各自文件长度；这不证明地址落在指令边界、可达性或运行行为。配置 3 在这些停止位置未出现；不能因此证明样本中不存在该分支。

以上是源码驱动的结构一致性检查，不是原引擎执行轨迹验证。两条新规则暂留候选 profile；其他年代和游戏尚未验证。

## 扫描与回归

20 个 ARC、203 个 WS2 的 Rust 扫描通过：71 个到物理 EOF、132 个遇未知指令停止、0 个截断、0 个缺少字符串终止符。完整文件数未增加，仍只有 9 种独立内容；已读记录由 747 增至 843，新增 `16` 59 条、`38` 37 条。

独立 Python 探针统计已读字节从 23,311 增至 24,191，总脚本字节仍为 6,710,309。Rust 与探针对全部 203 个条目的停止偏移、已读指令数、完成状态逐条一致。两者共享来源规则，不能当作两个独立格式真值。

首个未知 opcode 分布：`00:1`、`01:22`、`0E:1`、`14:4`、`1C:2`、`28:1`、`29:1`、`33:1`、`3F:1`、`45:1`、`53:37`、`64:60`。下一步调查 `64`、`53` 的边界，并补充 `01` 的配置与地址证据；不扫描未知字节后继续猜解码。

影响仅为 WS2 注册表增加两条规则、两项边界测试及相关文档；ARC、PNAP、PNG、资源层和平台宿主未修改。常规测试 51 项通过，3 项外部样本测试默认忽略；本轮另行通过 WS2 真实样本测试。Clippy 所有 target 无警告，Android ARM64 的改动库 `advhd-script` 编译检查通过，不代表 APK 或真机运行。全量像素扫描本轮未重跑。

复现命令见 [WS2_CHECK.md](../../tests/compatibility/WS2_CHECK.md)。仓库外证据位于样本根 `analysis/ws2-eight-opcode-reference.json` 和 `analysis/real-ws2-round2.log`，探针在 `D:\codex\analysis\ws2_eight_probe.py`；测试不修改游戏资源。日志耗时 4.29 秒仅为本次桌面观测。
