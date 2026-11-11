# 候选 1.9.9.10 动画参数与通道

round46增量：已对照原管理器实现group0的alpha、同名group1/2混合轨道及mode3同批等待。
整组重播、多个完成事件与宿主封批边界见[round46](compatibility/otohime-ws2-round46.md)；
下文早期范围记录不表示上述新路径仍未实现。

依据固定样本 AdvHD_CN.exe handler 45EED0/45F3B0；仅限该候选版本。

47：NUL 原始图层名、NUL 原始动画名、u16 group、u8 curve、u8 indirect_mask、
四个 f32 通道数值、f32 duration_seconds、i16 repeat、f32 delay_seconds，总定宽尾部 30 字节。
45EFC0..45F082 依次处理四个数值和 duration，间接位依次 80/40/20/10/08；
45F0A1..45F0D9 处理 delay 的 04 位。索引遵循既有 CVTTSS2SI 和数值变量校验。
repeat 的命名依据相同 44 字节控制器中 +1C/+24 计数槽，但循环边界仍需单独验证。
原 handler 只接受 group<=10、curve<=3，其他值进入诊断；不可静默当作默认曲线。

48：两个 NUL 原始名字、i16 repeat_override、u8 wait_mode、u8 flag、NUL callback。
调用 layer+11C 的 425080，传入动画名、repeat_override、flag!=0。
非空 callback 注册类型 5 的回调记录；空回调且 wait_mode!=0 才预取并注册等待。
模式 3 返回 0，其他非零模式返回 1；与是否登记等待不能混为一谈。
完整回调、容器生命周期、完成事件匹配仍未实现。

490750 将 47 的 group 展开到标量通道，委派 423C30 登记到 layer+11C 的命名容器。
输入 v0..v3 的映射：0→(0,v3)；1→(1,v0),(2,v1)；2→(3,v0),(4,v1)；
3→(5,v2),(6,v1),(7,v0)；4→(8,v0),(9,v1)；5→(10..13,v0..v3)；
6→(14,v0),(15,v1)；7→(16..18,v0..v2)；8→(19,v0),(20,v1)；
9→(21,v0)；10→(22,v0),(23,v1)。不要把 group 当作 45/46 的属性编号。

外部 emulate_animation_channels.py 执行原 490750，通过捕获 423C30 参数验证全部 24 次分派；
仅替换 423C30 为记录/返回，不验证其容器实现或最终像素效果。
证据在 tests/compatibility/ws2-animation-channel-evidence.txt。

427FE0 是增量输出：曲线比例乘目标量转 f32 后，减去上一次累计输出，再更新累计值。
状态 3 返回剩余差值。完整驱动还需核实曲线、更新顺序、通道到层字段映射及完成/清理。
当前只建立格式与分派规格，不宣称 VM 已支持 47/48。


## 单次曲线与位置队列（第二十八轮）

原 4E99F0 的曲线 0 为 t，1 为 sin(t*pi/2-pi/2)+1，2 为 sin(t*pi/2)，
3 为 (sin(t*pi-pi/2)+1)/2。比例、sin 和乘目标量采用 f64，之后转 f32 再减上次累计 f32。
原导入为 _libm_sse2_sin_precise。探针在此边界使用 Python math.sin；因此原控制流、
截断和增量运算经过验证，但不宣称原 CRT 与每个平台 sin 最低位完全一致。
Rust 以明确数值容差比较 288 帧，状态精确比较；只支持已启动的 one-shot 标量控制器。

直接执行原 490750、423C30、425080、424050 的容器/更新逻辑，替换分配/释放、
wstring 构造/析构、memcpy/memmove、cookie、sin 和事件队列输出边界。
保留原红黑树、同通道多段登记、启动、更新、移除与整组重复逻辑。
96 帧覆盖一段/两段 group=1、整组 replay=0/1/2、完成后继续 tick。
ws2-animation-manager-evidence.txt 记录位置位模式、剩余名字数、事件数量。

- group 1 的通道 1/2 分别加到 layer+08/+0C，即位置向量 XY；Z 保留。
- 47 只登记、48 启动；登记后不启动不会随帧移动。
- 同名同通道多次登记形成队列；一段结束后启动下一段，但下一段到下一帧才推进。
- 48 非零 repeat_override 是额外整组重放次数：1 共播放两次，2 共三次。
- 所有通道清空且无整组重放时移除名字，发一次类型 5 事件；继续 tick 不重复发送。
- 原 424EB3..424ECA 携带图层名、动画名及调用方上下文值；探针固定类型 5 分支。

PositionAnimationBank 仅实现配对 XY 队列与有限重放；活动期间再登记/启动明确报
AlreadyRunning，缺失名字报 MissingName。其他组、不等长通道、无限重复、快进、
flag!=0、运行中修改、VM 等待登记尚未实现。不宣称 47/48 已完整支持。


## 已运行的同名动画追加独立通道

CO_01 在 PC12856 为 st02/effect01 登记 group1/curve0、间接位 C0、位置增量 (-400,0)、60 秒、repeat=0、delay=0。PC12901 的模式 0 启动后不注册等待。PC13002 为同名对象登记 group0/curve0、间接位 10、第四通道索引 5 由前置指令设为当前 alpha 的负值、4 秒、repeat=0、delay=0。PC13047 再以模式 0、重复覆盖 0、flag 0 和空回调启动。

本地 round59-running-animation.py 用原 490750、425080、424050 复现。移动 2000 ms 后位置约 -13.333。追加 alpha 后继续 1000 ms，位置为 -20，alpha 保持 1。再次启动后经过 2000 ms，位置约 -33.333，alpha 为 0.5。再过 2000 ms，位置约 -46.667，alpha 为 0，名字仍在运行。Rust 对已验证的无重播、独立通道组合保留各自进度。对已启动通道的再登记和运行中重播仍报错。
