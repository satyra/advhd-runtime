# 0x16 消息窗口请求与等待

2026-11-10，限定已校验的 1.9.9.10 候选样本。先定义宿主接口，不假装已实现 Lua/渲染器。

## 原程序证据

0x458C30 分别读取两个 u8：首字节 0 表示关闭，非零且非 FF 表示打开，FF 走重置分支（传给 0x47B240 的 show=false、reset=true）。第二字节按非零转 bool。普通开闭回调接收第二字节的 bool；重置分支向 resetMessageWindow 传 false（0x47B3EB 为 SETNE，reset 参数为 1）。首字节为零或 FF 还会清空原程序一个全局 UTF-16 字符串；具体用途尚未确认，本接口不模拟该未知字段。

处理函数返回值在首字节不是 FF 且第二字节为零时为 1，否则为 0。调度器 0x471B1C 遇非零结束当前批次；0x471634 调用 0x47B850 查询 isMessageWindowEffect；round109已确认该检查只属于特定opcode前置条件，不是全局停止脚本。这里不是“等待用户点击”。参数规范化与返回值片段经原机器码隔离验证 768 案例；Lua/渲染副作用未在隔离片段运行。

LegacyGame.lua 的 open/close/resetMessageWindow 默认函数向 g_MenuMsgWin 同名方法转发参数；对象为 nil 时不调用。isMessageWindowEffect 查询 MenuEffect 并结合 MenuInf.enabled，具体动画实现未完成。不能把方法调用当作空操作。

## Runtime 子集契约

NativeScriptVm 遇 16 发出唯一编号的 MessageWindowRequest，包含 Open/Close/Reset、原始两字节、回调参数和是否结束调度批次。单独 NativeControlVm 仍拒绝 16。请求发出后暂停，重复 step/run 仅返回等待，不重新发出效果。宿主必须实际应用对应操作后调用 message_window_applied。

当结束批次且宿主报告效果仍在进行，进入 Effect 等待；message_window_effect_changed 只有在效果结束后才恢复。其他分支应用完成后即可恢复，本接口不强加额外帧间等待。宿主事件必须匹配编号及阶段，旧事件、重复完成、未应用就上报效果均返回错误，不推进 PC。没有设置默认时长、自动完成或点击完成事件。

effect_active 必须表达完整 isMessageWindowEffect 条件的结果，而非仅用固定时长猜测动画结束。应用失败时宿主不得发送 applied；请求保留在原阶段，由宿主报告失败或停止会话。

为保证异步请求的错误原子性，VM 在完成前保持 opcode PC，完成时一次性移到 next_pc；原程序则在调用处理函数前已经解码推进 PC。这是宿主接口的显式状态表示差异，不是已实现原生存档恢复。暂停请求本身不计入 run 的成功步数，完成事件单独返回 from/to。

该接口未实现消息窗口动画、Lua 调用、上述全局字符串清理或一般调度器所有阻塞条件，属于消息窗口宿主边界的部分支持。无图形测试可以注入宿主完成状态，但必须标明是测试，不能声称真实效果已播放。

## round109 原Lua与独立时钟接入

已实际执行原normal窗口open/close并按原效果控制器推进，默认三层200ms、立即路径0ms仍需首tick；姓名立即隐藏而非opacity轨道。J6宿主对16只确认应用/封批，不使用旧Effect阶段伪造全局等待；14/15等已核对入口按原前置条件等待并隐式open，05/16/65/E6仍可继续。旧J1–J5保持原重放契约。详见[原码、参数和验收](E6_CALLBACK_AND_LUA_WINDOW.md)。上文历史接口测试不等同原窗口完整调度语义。
