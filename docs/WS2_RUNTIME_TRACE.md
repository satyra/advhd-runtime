# WS2 原程序跟踪约定

2026-11-10 后续校准：正文不包含原文件末尾 8 字节；运行 `CO_01` 的缓冲区长度与同名磁盘条目不一致，不能直接复用磁盘 PC。详见[第五轮更正](compatibility/otohime-ws2-round5.md)。

2026-11-10：已在一个明确哈希的汉化 EXE 上验证参数读取入口及实际处理函数调用点。此文档是研究复现说明，不是通用 AdvHD ABI。证据与效果分级见[第四轮报告](compatibility/otohime-ws2-round4.md)。

## 版本与位置

目标 EXE SHA-256：`f3826cfc878aec4fee75b624fd8b04245e5bd26b915f6ca78836dfa8ae9c59b1`。本轮基址 `0x400000`，下列 RVA 要加实际基址；不得以文件名代替版本验证。

- 参数解码入口 RVA `0xE0320`：ECX 为脚本对象。入口栈为返回地址、输出参数向量指针、PC 指针、opcode 参数、额外上下文。opcode 取参数低 8 位。实际捕获到多个调用者重复解析相同 opcode 和 PC。
- 已观察到脚本对象 `+0x10` 为偏移，`+0x14` 为缓冲区起点，`+0x18` 为终点；`+0x20` 开始是带小字符串优化的 UTF-16 脚本标识。该对象布局仅适用于已验证版本。
- 实际处理函数间接调用 RVA `0x71B1A`：调用前 EAX 为处理函数地址、ECX 为引擎对象，opcode 在当前栈帧的 `EBP-0x5D`。该路径通过引擎对象 `+0x1AC0 + opcode*4` 取处理函数。
- 调用返回 RVA `0x71B1C`：配对记录 EAX 返回值；其意义另行调查。引擎对象 `+0x30` 指向当前脚本对象。此处脚本偏移已越过操作数，不应直接标为指令起点。
- 本轮实际 `37` 处理函数 RVA `0x5C770`；从运行时表读取的 `6F` 处理函数 RVA `0x64D00`，后者尚无调用命中。

## 已运行的实验

首次 Frida attach 失败后停止该路径。只读扫描使用 `OpenProcess` 的查询/读取权限与 `ReadProcessMemory`；完整 WS2 匹配未能识别活动脚本，不能由此猜测当前 PC。

后续使用 Windows 调试 API 和 WOW64 硬件执行断点：第一轮观察参数读取，第二轮只在真正的处理函数调用/返回点记录。没有写入目标代码或资源；临时设置线程调试寄存器，线程可能暂停。使用 `DebugSetProcessKillOnExit(False)`，在 finally 中恢复已保存寄存器、恢复线程、继续悬挂事件并 detach。原型检查已有调试寄存器占用，不能同时与其他调试器使用。

本地原型：`D:\codex\analysis\advhd_hwtrace.py`、`advhd_dispatch_trace.py`。两个脚本是固定版本、固定研究路径的实验实现，尚未具备公共工具所需的完整镜像身份校验和通用生命周期测试；本次执行前由研究流程核对目标程序和代码位置。不应直接将其推广到其他 EXE 或作为 Runtime 依赖。

官方 API 依据：[WOW64_CONTEXT](https://learn.microsoft.com/en-us/windows/win32/api/winnt/ns-winnt-wow64_context)、[DEBUG_EVENT](https://learn.microsoft.com/en-us/windows/win32/api/minwinbase/ns-minwinbase-debug_event)、[DebugActiveProcessStop](https://learn.microsoft.com/en-us/windows/win32/api/debugapi/nf-debugapi-debugactiveprocessstop)。

## 下一次采集的最低要求

1. 核对 EXE 哈希、位数、实际模块基址和断点位置，记录启动方式及补丁状态。
2. 先验证停止和 detach，确认游戏能继续运行，再开始实验。普通调试事件不要误作游戏失败；真正异常按原处理路径交还。
3. 记录脚本标识、指令起点、参数结束位置、opcode、目标处理函数和配对返回，明确预读/参数解析与实际执行。
4. 每次重新获取活动缓冲区；不能复用旧堆地址。对操作数记录类型、长度及必要标识，避免输出剧情文本或完整资源。
5. 效果验证记录目标对象/变量集合的前后差分，并对比未匹配名称、通配符、已存在/不存在对象等独立情况。没有这些证据时只标推断，不实现通用语义。
6. 保存元数据日志到仓库外，恢复寄存器并确认 detach 成功。只有元数据结论和独立实现进入仓库。
