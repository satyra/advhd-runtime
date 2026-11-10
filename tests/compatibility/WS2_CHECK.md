# WS2 结构扫描复现

本文件的工具 profile 扫描不等于原程序布局验证。另有同文件 ignored test `inspect_real_ws2_raw_footer_boundaries`：使用未变换的 payload 分割末尾 8 字节，统计正文长度、正文末字节 ROR2 后为 FF 的数量和非零原始尾部数量，不执行脚本。另有 `decode_real_ws2_native_body` 使用 `AdvHd19910Candidate`，仅还原去掉尾部后的正文。另有直接转移审计测试 `audit_real_ws2_direct_transfers`。新增 `step_real_ws2_control_subset` 后，下列命令现在会运行五项测试；历史输出应按各自 profile 与日期区分。

CLI 命令 `inspect-ws2-19-decoded` 只扫描调用方已经还原的 WS2 字节，不做 ROR2 解旋，也不判断脚本是否可运行。

## 合成检查

在仓库根目录执行：

```powershell
cargo test -p advhd-script -p advhd-cli
```

这会分别覆盖旧工具配置的 12 个、原程序候选配置的 74 个已登记 opcode 的字段边界、原始字节保留、截断与字符串终止错误、错误粘滞行为，以及 CLI 对未知 opcode 和截断输入的非零退出诊断。

## 外部样本检查

设置 `ADVHD_SAMPLE_DIR` 为包含 ARC 文件的游戏目录，再单独运行 ignored test。Windows PowerShell 示例：

```powershell
$env:ADVHD_SAMPLE_DIR = 'D:\path\to\game'
cargo test -p advhd-cli --test real_ws2 -- --ignored --nocapture *> 'D:\path\to\analysis\real-ws2-rust.log'
```

测试遍历目录中的 ARC 文件，工具配置对整个 payload 应用 `RotateRight2`，原程序候选配置先分割原始尾部再还原正文，扫描所有 `.ws2` entry，并将每个脚本记为完整或部分。单个 ARC 大于 1 GiB 会显式失败；空目录、找不到 WS2 entry 或没有完整脚本也会失败。日志只包含 ARC 名、entry 序号、长度、指令数、状态、失败 PC/opcode 和最多 8 个上下文字节；不输出脚本文本。未知 opcode 是当前 profile 覆盖范围之外的证据，不能算作兼容成功；截断或未终止字符串会使测试失败。日志由命令重定向保存到仓库外。

## 2026-11-10 原程序候选配置回归

`inspect-ws2-19910-raw` 接收未还原的 WS2 payload。CLI 报告原始尾部的两个小端整数，随后只列正文指令边界，不打印操作数文本。不可将已经 ROR2 的输入传入此命令。

本轮普通测试 63 项通过，5 项真实样本测试默认忽略；显式运行 `real_ws2` 的 3 项全部通过。旧配置 71/203 个扫描到 EOF；新配置 108/203 个扫描到正文 EOF，余下 95 个均在未知 opcode 处停止。详见[第六轮记录](../../docs/compatibility/otohime-ws2-round6.md)。这些计数不代表已验证的剧情执行或控制流。


第七轮追加：原程序候选配置新增 `01`、`46`，普通测试增至 65 项通过，真实 WS2 三项检查通过；203 条 Rust 记录与独立探针一致，已读指令增至 1,370 条，完整扫描仍为 108。历史第六轮数据不覆盖本轮结果，详见[第七轮记录](../../docs/compatibility/otohime-ws2-round7.md)。


第八轮追加：新增 `06`、`07`、`65` 的原程序候选布局；67 项普通测试、3 项真实 WS2 检查通过。已读 1,753 条指令，203 条记录与独立探针一致，完整扫描仍为 108。见[第八轮记录](../../docs/compatibility/otohime-ws2-round8.md)。


## 第九轮完整样本检查

74 项布局均有合成边界与逐字节截断测试，包含计数 0/1/255、内嵌指令仅解参数不执行处理函数、未知内嵌 opcode 的位置报告。普通测试 74 项通过，5 项默认忽略；真实 WS2 三项显式检查通过。

当前样本原程序候选配置：203/203 个脚本扫描到正文 EOF，348,526 条顶层记录，未知/截断/未终止均为 0。独立 Python 与 CLI 逐条比较全部记录的 `(pc,next_pc,opcode)`，全部相同；不是仅对齐每个脚本最终长度。原始正文有 141 个不同 SHA-256。

[证据元数据](ws2-native-layout-evidence.json)只记录 EXE 身份、ARC/entry 序号、首个布局区间与文件哈希，不包含游戏字节。可复现元数据报告见[第九轮](../../docs/compatibility/otohime-ws2-round9.md)。通用真实样本测试仍允许明确报告未知 opcode，以支持调查不同版本；本样本的完整结果不能泛化为其他游戏保证。


## 第十轮直接转移审计

`audit_real_ws2_direct_transfers` 完整解码样本后检查顶层 `01/02/06` 的候选目标均处于记录起点；这是当前样本的严格回归条件，不是所有格式的普遍有效性规则。当前样本 203 个脚本、3,474 个目标全部通过。其余三个真实扫描测试结果保持不变。

当前普通测试 81 项通过、6 项默认忽略。CLI `inspect-ws2-19910-flow-raw` 对位置异常仍正常输出分类，遇到格式错误或索引预算超限才失败；没有执行循环，回跳到 0 不会挂起检查。详见[第十轮报告](../../docs/compatibility/otohime-ws2-round10.md)。


## 第十一轮控制子集单步

普通测试合计 88 项通过，7 项默认忽略；`real_ws2` 五项显式运行全部通过。新增单步测试使用原始脚本记录和人为注入的标志状态：5,636 条写入、1,335 条跳转、1,330 条条件各测试两个左值（2,660 次），809 条不支持配置显式拒绝。不是从游戏入口连续运行，不表示这些注入状态在剧情中可达。

独立原程序片段模拟执行覆盖 2,112 个比较案例和 384 个标志写入案例；该研究工具不属于 Cargo 或 Android 依赖。见[第十一轮报告](../../docs/compatibility/otohime-ws2-round11.md)。
