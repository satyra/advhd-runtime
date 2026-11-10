# 第二十五轮：11/12 参数与原计时器行为

2026-11-10，基线 3f51806。继续首个文本等待目标，真实执行里程碑仍为 PC=67。
本轮实现参数解析与计时 payload，不将命名容器、事件登记或等待恢复标成已支持。

## 规格与原函数证据

原 co_01 开场 PC=81 的 11 创建计时器，PC=95 的 12 使用模式 1、空回调等待。
资源字节仍仅保留在外部样本中，项目不加入脚本文件。

- 11：NUL 终止的原编码名称、u8 config、f32 duration。4572D9 的有符号字节判断
  只检查 config 高位：置位则将浮点参数截断成索引，读取浮点变量；否则使用直接值。
  457300 乘以 1000，转换后调用 4F6930。新增 parser 只解码，不擅自进行字符编码转换、
  变量读取或越界浮点转换。
- 12：NUL 名称、u8 mode、NUL 回调名称。模式 FF 不是“删除计时器”：存在目标时
  45752C..457548 调用 4F6C30，以 1e-6 缩放时长，然后不登记等待。
- 其他模式在存在计时器时会登记事件 2。**mode 0 也登记等待**，不能复用 65 的
  “mode 0 异步”规则。非空回调为另一种登记路径，暂未接入。
- mode 非零且非 FF：fast 全局状态或 speed=2 采用 1e-6；speed=1 采用 0.33；
  其他值采用 1.0。mode 0 只有 fast 全局状态时才缩放，否则不调用缩放函数。
  此控制策略来自反汇编，尚未增加 handler 全分支执行证据或 VM 支持声明。

4F6930 创建的 payload 为 running=1、duration=传入值、elapsed=0。
4F6E90 遍历命名计时器；4F6ED6..4F6EF8 的规则为：

1. running 非零时，elapsed 按 u32 环绕加 delta。
2. 以无符号比较检查 elapsed >= duration，满足时 running 置零。
3. running 已为零或本次到期时，投递类型 2、该名称、空第二字符串、-1 参数。
4. 从哈希索引与链表删除该计时器；未到期则保留。

没有首帧限幅，也没有饱和加法。初始 duration=0 在第一次 update（包括 delta=0）
即可到期；从保存状态恢复的 running=0 payload 同样会在下次 update 被投递并移除。

4F6D2A..4F6D50 把 **总时长** 从 u32 转成 f32 后乘倍率，再转换并取低 32 位。
不调整 elapsed 或 running。即使倍率为 1.0，也可能发生浮点舍入：u32::MAX 先舍入
为 2^32，随后低字回绕为 0。Rust 的直接 `as u32` 饱和转换不能复刻这个边界。
TimerScale 限定原指令已知的 1.0、0.33、1e-6，转换经 u64 再取低字，不扩大到任意倍率。

## 验证

外部脚本 D:/codex/analysis/emulate_timer_clock.py，固定前轮 EXE SHA256：

- 执行完整原 4F6E90 及真实单节点索引/链表删除；仅 stub 消息投递、析构、free，
  预先提供全局消息队列，避免初始化 Windows 同步对象。
- 240 组更新观察覆盖活动/非活动、零时长、边界时长、已有 elapsed、大 delta、环绕。
  比对 running、elapsed、事件次数及容器剩余记录数。
- 原缩放片段 27 组观察覆盖大于 2^24 的精度边界、符号位及 u32::MAX。

证据：[更新](../../tests/compatibility/ws2-timer-clock-evidence.txt)、
[缩放](../../tests/compatibility/ws2-timer-scale-evidence.txt)。均只含数值观察，无原机器码。

新增 TimerClock 明确要求调用它的命名容器在到期时移除并投递事件；它本身不登记名字、
不消费事件、不恢复 VM。新增两个 parser 独立测试覆盖全部 config/mode 值、非 ASCII
原字节、负零、截断与多余数据。没有修改已通过测试的转场模块。

全 workspace 146 通过、0 失败、13 外部测试默认忽略，日志
D:/codex/analysis/round25-tests.log。Clippy 全目标 -D warnings、fmt、diff 与 Android
ARM64 check 通过。真实样本回归沿用前轮三项通过结果，本轮未重新运行或宣称推进 PC。

后续继续：确认命名容器替换及多计时器投递顺序，接入 11/12 的单上下文事件等待，
处理转场具体场景宿主/预取边界，再沿原脚本处理后续阻塞。首个文本等待目标保持 active。
