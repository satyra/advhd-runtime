# WS2 第三轮排查与原程序观察

日期：2026-11-09。代码基线 `e4c1df6`。本轮获用户明确许可后运行现有游戏程序；静态解析与原程序行为观察分别记录。

## 新增结构规则

来源固定为 `DarthFly/advhd_ws2_tools@d30d48c809b7c809fde21ab920aa5dd548a31d28`，沿用已登记 MIT 许可。

- `0x64`：1 字节原始参数，总长 2。[Unk64.php](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes/Unk64.php) 返回的 size 是参数长度；[AbstractUndefined.php](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes/AbstractUndefined.php) 明确在该长度外加 opcode 字节。不能把它误作无参数指令。
- `0x53`：两个 NUL 终止字节串，总长 `1 + len(S1) + len(S2)`，无额外尾部字段。[VariableUnk4.php](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes/VariableUnk4.php) 是结构来源；类名不构成变量赋值语义证据。

两条已加入显式 `DarthFly19Candidate`；仅保留操作数字节，不执行。其他版本、执行效果、状态读写、等待行为均未知。`0x01` 仍不登记。

样本边界：`Rio.arc #71` 的 `53 [19,59)` 后遇到未知 `6F`；`Rio1.arc #1` 的 `64 [3,5)` 后遇到未知 `37`。文件大小及原始/ROR2 SHA-256 与[第二轮](otohime-ws2-round2.md)的同序号条目一致。

## 实测统计

20 个 ARC、203 个 WS2，71 个扫描到物理 EOF、132 个停在未知指令、0 个截断、0 个未终止字符串。完整条目仍仅 9 种不同内容；没有增加完整剧情支持。

完整记录由 843 增至 940：新增 `53` 37 条、`64` 60 条。独立 Python 探针已读字节由 24,191 增至 25,791，总字节仍为 6,710,309。Rust 与探针对全部 203 个条目的停止偏移、记录数、完成状态一致；共用来源布局，不等于独立的语义验证。

首个未知 opcode 分布：`00:1`、`01:22`、`0E:1`、`14:4`、`1C:2`、`28:1`、`29:1`、`33:1`、`37:60`、`3F:1`、`45:1`、`6F:37`。

仓库外证据：样本根 `analysis/ws2-ten-opcode-reference.json`、`analysis/real-ws2-round3.log`，以及 `D:\codex\analysis\ws2_ten_probe.py`。Rust 本次扫描耗时 4.05 秒，不是 Android 性能结论。复现方式见 [WS2_CHECK.md](../../tests/compatibility/WS2_CHECK.md)。

## 原游戏程序观察

执行对象为用户提供目录中的 `AdvHD_CN.exe`，SHA-256：`f3826cfc878aec4fee75b624fd8b04245e5bd26b915f6ca78836dfa8ae9c59b1`。这是带汉化补丁的程序，不是自行实现的 Runtime，也不能默认等同未修改的原版行为。

直接启动 API 首次未获得可操作窗口；从现有游戏目录窗口启动后成功。仅能记录启动方式的差异，尚未确认失败原因。保留启动设置的 1280×720 窗口模式，观察到汉化名单、标题菜单；点击 START 后进入开场 CG 和文本，单次点击推进到下一段文本。最后通过游戏退出确认正常关闭，窗口消失。

本轮没有手动存档、读取已有存档、修改 ARC/WS2 或程序文件。游戏可能自行写入配置、已读记录或恢复数据，本轮未对这些副作用作前后差分。截图只用于本地 UI 观察，不进入仓库；无音频录制，因此不声称已验证 BGM 或语音。

**命令效果尚未验证**：没有运行时脚本名/PC/操作数跟踪，无法确定观察时执行了哪一个 `53` 或 `64`。启动成功和画面变化不能作为这两条的因果证据，也不能据此实现 VM。

下一阶段先核对 `37`、`6F` 的公开布局。语义验证需要定位解释器分发位置并获取受控的指令轨迹，记录脚本、PC、操作数及执行前后状态，再与观察对应。应先做只读跟踪；差分实验应使用独立样本副本，不能直接修改玩家资源或套用特定剧情行为。

## 改动与回归

变更仅涉及两个 WS2 注册项、两项边界测试及规格/记录；ARC、PNAP、PNG、资源访问和平台宿主未改。53 项常规测试通过，3 项外部样本测试默认忽略；本轮单独通过 WS2 扫描。Clippy 所有 target、格式检查与 Android ARM64 的 `advhd-script` 编译检查通过。没有重跑像素全量测试，也未完成 Android 链接、APK 或真机验收。
