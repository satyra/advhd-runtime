# WS2 结构扫描复现

CLI 命令 `inspect-ws2-19-decoded` 只扫描调用方已经还原的 WS2 字节，不做 ROR2 解旋，也不判断脚本是否可运行。

## 合成检查

在仓库根目录执行：

```powershell
cargo test -p advhd-script -p advhd-cli
```

这会覆盖 12 个已登记 opcode 的字段边界、原始字节保留、截断与字符串终止错误、错误粘滞行为，以及 CLI 对未知 opcode 和截断输入的非零退出诊断。

## 外部样本检查

设置 `ADVHD_SAMPLE_DIR` 为包含 ARC 文件的游戏目录，再单独运行 ignored test。Windows PowerShell 示例：

```powershell
$env:ADVHD_SAMPLE_DIR = 'D:\path\to\game'
cargo test -p advhd-cli --test real_ws2 -- --ignored --nocapture *> 'D:\path\to\analysis\real-ws2-rust.log'
```

测试遍历目录中的 ARC 文件，显式应用 `RotateRight2`，扫描所有 `.ws2` entry，并将每个脚本记为完整或部分。单个 ARC 大于 1 GiB 会显式失败；空目录、找不到 WS2 entry 或没有完整脚本也会失败。日志只包含 ARC 名、entry 序号、长度、指令数、状态、失败 PC/opcode 和最多 8 个上下文字节；不输出脚本文本。未知 opcode 是当前 profile 覆盖范围之外的证据，不能算作兼容成功；截断或未终止字符串会使测试失败。日志由命令重定向保存到仓库外。
