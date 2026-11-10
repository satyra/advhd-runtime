# 第二十六轮：命名计时器与 VM 等待恢复

2026-11-10，基线 7c27175。完整开场到文本等待的目标尚未完成。

## 命名容器证据

新增外部探针 emulate_timer_pool.py 执行原 4F6930 创建/替换、4F6D70 删除、406100
查找、4F7880/405B40 扩容和 4F78E0 插入。仅替换分配/释放、wstring 构造/析构、
安全 cookie 检查及导入的 ceil；ceil 按其实际数学语义计算。未替换哈希、查找、链表、
扩容或计时 payload 写入。

初始配置并非凭 MSVC 常识猜测：46CC89 开始初始化 engine+4C，46CCD7..46CCE5
明确写 mask=7、bucket_count=8、load factor=1.0。

- 名称是 UTF-16 精确匹配；FNV-1a 处理其小端字节，不折叠大小写。
- 同名创建先移除旧计时器，再插入 running=1、elapsed=0 的新 payload；不操作事件列表。
- 空桶成员追加到全局链表尾部；已有桶的新名称插到该桶首成员前面。
- 小于 512 桶时触发扩容采用八倍增长，其后至少扩到满足容量的二次幂。
  重建时访问旧链表，按新桶聚集碰撞成员。因此不能用 Rust BTreeMap 的排序代替事件顺序。
- 删除不缩桶。更新按链表顺序投递已到期名称，再删除 payload。

528 次原函数操作覆盖同名替换、空名、非 ASCII、长名、碰撞和 8→64→512→1024 扩容。
文本证据记录每次操作与桶数，在关键点保存完整顺序。JSON 全量观察仅保留于外部分析目录。

## VM 接入

NativeScriptVm 新增 step_timer、advance_timers、consume_timer_events；名字转换通过
显式宿主闭包传入，核心不引入 Android/Windows API。

- 11 支持直接时长和已验证浮点变量间接读取。当前接受换算后 [0, 2^31) 的有限 tick；
  其他输入在修改计时器和 PC 前明确报错，不宣称完整 x86 异常转换兼容。
- 12 支持空回调等待，mode 0 也等待；mode FF 只缩放、不登记等待，原函数此分支忽略
  回调内容，因此非空字符串不影响 FF 行为。其他非空回调仍明确拒绝。
- 80 个原 handler 观察覆盖 mode 0/1/2/254/255、speed 0/1/2/3、fast 开关及空/非空回调，
  比对缩放因子、登记与 callback 字段。改变 getEffectSpeed stub 后清除 Unicorn 翻译缓存。
- 缺失目标的 FF 与原程序一样不操作。其他缺失目标由 TimerError::MissingTimer 明确报告并
  保留 PC；原程序会记录诊断后继续，这是当前保守错误边界，尚未实现其日志后继续策略。
- 到期移除计时器并排队类型 2 事件，但不直接解除等待。消费名称匹配的事件后解除等待；
  不生成自造 epoch ID，旧的同名排队事件也可能释放后登记的等待。
- 普通 step/run、scene、graphics、transition 入口均检查 timer wait，避免换入口越过等待。

另执行原 520600 与 521260 的类型 2 匹配：空回调记录命中后删除并返回 -1，与事件 6
正常通知路径一致；不调用 selected-event 清理。非空回调及输入选择仍不在 VM 支持范围。

证据：

- [容器顺序](../../tests/compatibility/ws2-timer-order-evidence.txt)
- [等待控制](../../tests/compatibility/ws2-timer-wait-evidence.txt)
- [类型 2 匹配](../../tests/compatibility/ws2-timer-match-evidence.txt)

探针均在 D:/codex/analysis/emulate_timer_*.py。固定原 EXE SHA256 与前轮一致，原资源及
机器码没有入库。当前 Vec 实现按观察重建顺序，以少量计时器的清晰性优先；尚未做性能优化。

## 真实样本与回归

1. 原 execute_real_opening_standard_layer 改为同一 VM 从入口 PC=0 连续执行
   16,64,37,33,04,3F,05,46 到 PC=67。窗口/捕获完成仍为显式测试注入，CPU 图层加载
   真实 PNG 和原调用脚本；没有实际 GPU 绘制，不能当作游戏画面验收。
2. 新增真实脚本计时片段测试：从解码器找出的首个 11（PC=81）开始，执行 11/12，
   原时长为 500 ticks，先验证 499 ticks 不完成，再推进 1 tick，验证消费事件前仍等待。
   消费后到 PC=106 并请求下一次场景捕获。这是独立片段，不声称跨过了 PC=67 的转场。

新增 7 个普通测试和 1 个外部测试；workspace 153 通过、0 失败、14 外部测试默认忽略。
显式运行 4 个真实开场回归全部通过。日志 D:/codex/analysis/round26-tests.log。
Clippy 首次指出测试 chunks_exact 固定块写法；改成 as_chunks 并断言无残余后重跑通过。
fmt、diff 与 Android ARM64 check 通过。

当前缺口仍是把 65 的具体场景/资源准备宿主接进连续开场，以及 PC=106 之后的图像属性、
动画、音频、Lua 状态及文本阻塞。不会把上述两段拼成已经完成整段执行的声明。
目标保持 active，继续推进，不等待用户逐步授权。
