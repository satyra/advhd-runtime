# Otohime WS2 / Lua 静态证据

日期：2026-11-09。样本及 ARC 验证背景见[样本报告](otohime-20261109.md)。本记录只读解析 ARC 条目与头部/可读字节线索；没有执行游戏、EXE、Lua 字节码、WS2 或 INC 指令，也没有把剧情文本或商业资源写入仓库。

## 样本证据

- `Rio.arc` 有 120 个 `.ws2` 和一个额外条目，`Rio1.arc` 有 83 个 `.ws2`；`Script.arc` 有 13 个 `.lua` 和 1 个 `.inc`。条目数与样本报告一致。以下变换仅指逐字节 ROR2：`(b >> 2) | ((b << 6) & 0xff)`，不改 ARC 文件。
- 已对 203 个 WS2 及 Script.arc 内 14 个 Lua/INC 条目记录 raw 与 ROR2 形式的 SHA-256、大小和包内序号。完整明细留在样本本机 `analysis/otohime-script-hashes.csv`，不纳入仓库。
- `Rio.arc` 的 120 个 WS2 文件中存在大量相同的 146 字节条目；样本编号 0–9 的 raw SHA-256 相同，ROR2 后可见 `LAYER_ORDER`、`ANIMATION` 等 ASCII 标识。此处只记录标识类型，不推断这些短脚本的运行语义。
- `Rio1.arc` 多个 WS2 条目的 ROR2 后可见资源名/扩展名形态的 ASCII 字符串；候选含背景、音频等资源路径特征。仅说明字节串可读且适合后续资源引用索引，不能据此断言完整指令边界、字符串编码、加载关系或可达性。未在报告中复制任何剧情文本或具体资源路径。
- 对 `Script.arc` 全部 13 个 Lua 条目读取并比对了完整头部（至少 33 字节），不只是头部探针的前 16 字节：每个条目的五个 `sizeof` 声明都是 `4,4,4,8,8`；随后 8 字节整数哨兵均为 `78 56 00 00 00 00 00 00`（小端 `0x5678`），再后 8 字节浮点哨兵均为 `00 00 00 00 00 28 77 40`（`370.5` 的 IEEE-754 double 表示）。signature `\x1bLua`、version `0x53`、format `0` 和 `LUAC_DATA` `19 93 0d 0a 1a 0a` 也在 13 个条目中一致。所有字段均与官方 Lua 5.3 lundump 头校验约定吻合。[Lua 5.3 lundump.h](https://www.lua.org/source/5.3/lundump.h.html)、[Lua 5.3 lundump.c](https://www.lua.org/source/5.3/lundump.c.html)
- `size_t=4` 与常见 64 位 Lua 5.3 构建不同，但官方格式把各 C 类型宽度写入 chunk 并据此校验；所以它兼容一种 32 位 `size_t` ABI 的可能性较高。头部吻合不能证明完整 chunk 通过 Lua loader，也不能确定具体 Lua 补丁版本、端序以外的编译配置、VM/宿主 API 或游戏实际加载方式。没有加载或执行字节码。
- `.inc` 是 209 字节文本。只抽取了标识符并计数：检测到 9 条 `include` 指令形式，涉及 `ArcFileName`、`LegacyGame_utf8` 及菜单/界面类标识符；未运行这些指令，也未复制文件全文。此结果支持“存在 Arc 文件名与菜单配置接口线索”，不证明实现、调用方或生命周期。

## 公开工具与许可边界

核查固定提交 [`DarthFly/advhd_ws2_tools@d30d48c`](https://github.com/DarthFly/advhd_ws2_tools/tree/d30d48c809b7c809fde21ab920aa5dd548a31d28)：仓库在该提交提供 MIT LICENSE；README 声明其反编译参数支持 `1.0|1.4|1.9`，并称 1.9 用于较新的样本，也说明其他游戏可能遇到未支持 opcode。因此这个工具覆盖“1.9 工具模式”，不是“已证实 Otohime/AdvHD.exe 1.9.9.12 的全部指令”。README 对 tested games 与受影响游戏作了区分；本样本并未列为明确测试对象。[该提交 README](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/README.md)、[该提交 LICENSE](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/LICENSE)。本调查只核对授权和版本范围，没有运行/复制其代码。

## 结论分级

**已证实（本地字节事实）：** 三个 ARC 的 WS2/Lua/INC 数量；所列样本脚本 raw/ROR2 哈希明细已本地留存；ROR2 后存在可读标识/资源名形态；Lua raw 头字段与 Lua 5.3 chunk 头模式和常量一致；INC 含上述 include 形式与接口标识。

**推断：** 这批 Lua 是 Lua 5.3 格式族的预编译 chunk，且可能面向 `size_t=4` 的 ABI；WS2 的 ROR2 形式适合作为静态字符串/资源引用候选扫描输入；INC 文本可能声明或引用宿主接口。上述均不能升级为运行兼容结论。

**未知：** WS2 opcode 布局、完整参数边界与可达 CFG；Lua chunk 完整可加载性、Lua VM 精确构建与宿主绑定；WS2 如何调用 Lua/INC；补丁、松散文件和多个 ARC 的覆盖顺序；资源引用的运行时解析语义；Otohime 在 1.9 工具模式下的实际覆盖率。

## 下一步最小只读调查

1. 按本机 hash 清单和条目序号，抽样对比 raw 与 ROR2 的标识密度、有限 ASCII/UTF-16LE 字符串及资源扩展名候选，仅输出类型/偏移/哈希，不输出剧情文本；保留无匹配条目，避免将全文件扫描误称为反汇编。
2. 当前阶段只静态解析 Lua 5.3 header/chunk 字段，不执行游戏逻辑；可验证全部 13 个 chunk 的哨兵、递归原型区和 EOF 边界，并只记录结构计数、错误偏移与哈希，不输出常量字符串。后续如需参考工具，再单独核对适用范围和授权。
3. 后续若研究 WS2，先选择一条短配置类脚本与一条 Rio1 脚本，依固定版本工具源码逐条记录解码边界/未知 opcode 和样本偏移；独立实现前确认指令表版本与 MIT 许可范围。不能把 EXE 文件版本等同 WS2 工具版本。
4. 需要确认 Lua 宿主 API 和覆盖规则时，转向官方/授权开发材料或允许范围内的受控行为证据；当前静态样本不足以断言引擎行为。
