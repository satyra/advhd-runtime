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

## 车内演出的循环位移

CO_01 的 0x85DE、0x864F、0x86C0 依次给 bg01、bg02、bg03 注册 effect01。
组为 1，曲线为 0，间接掩码为 0xC0，变量 5 和 6 解析为
(2400,0)、(2400,0)、(2500,0)。其余两个 f32 通道为 0，时长分别为
42、42、5 秒，i16 repeat=-1，前置延迟为 0。随后 0x48 均以零覆盖、
模式 0、标志 0 和空回调启动。

本地用原 490750、425080、424050 运行线性位移 (100,0)、100 tick、
repeat=-1，替换分配等外部边界。首帧增量 50 受 16 tick 上限约束；
再传 184、100、100、16、284、1 tick，X 依次为
100、100、100、16、100、1。精确落在周期边界时保留末值，跨过后继续
从剩余时间计算，名字仍存在且未发完成事件。Rust 只接入正时长、零延迟
的线性 XY 循环和模式 0 启动。等待式启动、非线性循环与同名追加保留显式错误。

## 组 3 旋转轨道

CO_01 的 0x97DE 与 0x98AC 依次为 st08 和 st09 登记 effect01。
原始组 3、曲线 2、间接掩码 0xE0，三个 f32 索引 5、6、7
在前置指令中被写为 (0,0,30)，第四通道为 0，时长 0.36 秒，
重复及延迟为 0。0x980B/0x98D9 以模式 3 和 2 配对等待，
重复覆盖与标志均为 0，回调为空。Rust 与原版相同将通道 5、6、7
依次加到旋转 Z、Y、X。独立执行原 490750、425080 和 424050，
输入 (1,2,12)，180/360 tick 观测 (0.70710677,1.41421354,8.48528099)，
结束为 (1,2,12) 并发一次完成事件。Rust 核对同一时间点。
本样本这两条轨道只绘制平面 Z 轴旋转，X/Y 轴绘制仍未接入。

## 场景镜头与进行中追加

CO_01 从 0xB6BE 的 0x98 注册 effect01，组 2、曲线 2、间接位 0，
前两个 f32 为 0.05、0.05，另外两个为 0，时长 1 秒，重复和延迟为 0。
0xB6E6 的 0x99 以零重复覆盖、模式 2、标志 0、空回调启动。
原 0x489FF0 将前两值追加到镜头管理器通道 3/4，原 0x489F80
调用 0x424050 更新场景 +0x4F0/+0x4F4。用原管理器运行该组合，
500 tick 得到 (1.03535533,1.03535533)，1000 tick 得到 (1.05,1.05)
并发一次完成事件。0x99 的原等待键为 %Camera% / effect01 / -1。
0xB86D 的 0x97 组 2、掩码 0 直接写 (1,1,0)，末浮点 0。
原 0x48AA10 的矩阵调用也核实等比镜头缩放保留图层的局部枢轴。
当前 CPU 呈现支持这段正比例缩放组合。

`ANNA_1_07@0x2C18` 的 `0x99` 使用 `skybox\0`、i16 重复覆盖 `0`、
u8 等待模式 `0`、u8 标志 `0`、空回调。此前 `0x98` 登记组 2、曲线 2、
直接值 `(0.03,0.03,0,0)`、时长 3.5 秒、重复 0、延迟 0。隔离运行原
`46A720` 确认模式 0 仍调用 `425080` 启动镜头，返回 0 且不调用 `51FFF0`。
同一夹具下模式 2 额外注册类型 5 等待并返回 1。Rust 在模式 0 立即推进
PC，让后续 0.8 秒计时和对白等待继续更新同一镜头轨道。

0xCA55 为正在运行的 st01/effect01 的 XY 通道登记下一段，紧随
0xCA00 登记的同名 alpha 通道。独立运行原管理器，先向 X 增加 100，
行至 40 后追加 −50。原 X 轨道连续到 100，再依次到 96、71、50；
原位置进度不因登记或随后 0x48 重置，完成后发一次事件。
Rust 保留当前时间并按队列执行。单段无限循环仍拒绝同名追加。
## 删除指定动画

CO_05@0x23A2 的 0x58 使用两个 NUL 结尾的直接名称 st01 和 effect01，无数值或等待参数。隔离执行原 462530 记录到存在图层时先调用 5208D0，以图层、动画名与 −1 删除匹配的类型 5 注册，再调用 4255E0 释放同名轨道。图层缺失时只查找。原 4255E0 的有效路径释放轨道节点，保留已应用的图层属性。Rust 仅移除匹配的命名轨道和批内等待，保留其他动画。

## 计时器封闭动画批次

CO_06@0x4234 和 0x42A5 的 0x48 分别启动 bg01、st01 上的 effect01。两条均为重播覆盖 0、模式 3、flag 0 和空回调。此前 0x47 的位置通道为 group 1、曲线 2，间接掩码 0xC0 将变量 5、6 解析为 −50、0，持续 0.3 秒，重播和延迟均为零。0x42C1 以直接 f32 0.2 秒创建 timer01，0x42CF 以模式 1、空回调等待。原 471B24 在同批内继续分派，0x12 返回后下批由 471A34 查询所有未消费注册。Rust 在计时器等待处封批，同时推进动画、计时器和异步蒙版，匹配的动画与计时器都完成后才继续。

## 有限重播中的同名追加

CO_09@0x1C197、0x1C1D4、0x1C38E、0x1C3CB、0x1C430、0x1C46D 的 0x47 都引用现有图层 st01 的 effect01，无新资源。依次使用组 1、1、1、1、2、2，曲线均为 3。间接掩码 0xC0 使四个 f32 通道 [5,6,0,0] 的前两项读取变量 5 和 6，后两项为直接零。前两段时长 0.2 秒，后四段 0.3 秒。所有段的 i16 单段重复数为 0，f32 延迟为 0。0x48@0x1C201 用同名层和动画，额外重播数 2、模式 0、flag 0、空回调。0x48@0x1C49A 则使用覆盖 0、模式 2、flag 0、空回调。

隔离执行原 490750、425080、424050，先运行原队列 120 ticks 再追加同名位置和缩放。0 覆盖启动会激活新通道，保留已启动的位置时钟及原重播。追加段参加当前轮，下一轮重播原启动队列。可观测例中，追加的 50 像素位移出现后归零，下一轮第一帧回到原 −5 像素段，缩放保持零。Rust 保留初次启动的队列边界；当前轮结束后按原边界重播，并仍通过 0x48 的匹配完成事件恢复等待。运行中非零重播覆盖未确认。


## round95：PNA callback 与图层属性动画等待

本节只扩展既有 47/48 图层属性动画的 callback 调度组合，不表示支持
48 非空 callback、mode1、flag 非零、并行 callback 上下文，或 99 镜头 callback。
固定候选原 EXE SHA256 为
`f3826cfc878aec4fee75b624fd8b04245e5bd26b915f6ca78836dfa8ae9c59b1`。
本机 `round95-callback-animation-oracle.py/json` 执行原 `471900` 调度器、
`45F3B0` 的 48 handler、`4565C0` return、`46C3A0/46C520` call/return、
`51FFF0/520210` 注册与 `5204C0/520600` 阻塞/事件匹配。
场景查找 `4974C0` 返回构造层，`425080` 启动返回成功，
`4421E0/484E20` 准备/预取为空替身；参数解码、字符串、资源、正文渲染继承
已标明替身，`4715D0` 返回 0，09 marker 返回 yield，type5 完成事件显式注入。
因此这组实验验证原调度、等待注册与完成匹配，未执行原动画时钟或窗口。

48 参数向量为直接图层名 old/new、动画名 move、i16 重播覆盖 0、
u8 mode 2/3、u8 flag 0、空 callback；其余布局仍见本文前述。
原 handler 给两种 mode 登记相同 type5、kind0、context -1、field64=1 的记录，
mode2 返回 1，mode3 返回 0。旧 mode2 等待存在时，ready PNA callback 仍先执行：
新 mode2 保留旧、新两条等待并 yield 在 callback；新 mode3 保留两条等待，
同批继续 return 到原 caller 并到 marker。下一调度批重新查询全部等待，
无论 old/new 哪个先完成，另一条仍阻塞；同名两条注册收到一次完成只删除第一条，
必须第二次完成才能全部释放。callback 无新等待时 return 后同批原 caller 也可前进，
下一批旧等待仍生效。

`round95-callback-animation-text-oracle.py/json` 补充原正文 handler 的交叉组合：
旧正文加 callback 新 mode2 动画，正文 input 可以消费旧正文，但动画仍阻塞；
动画自然完成后才可 return。旧动画加新正文则存在不同的输入路由：
`520740..5207AF` 在 type0 名字不匹配、遇到 field64 非零记录时返回其索引，
不是继续匹配后面的新正文，也不是在 matcher 内删除旧动画。
此次尚未验证上层 selected-record 取消/快进路径，Rust 对 callback 首批中
尚有旧动画等待时提交新正文明确返回 `UnsupportedCallbackContext { pc }`，
不会消费正文或伪造动画完成。已经显示的旧正文与 callback 新动画仍可自然推进；
动画未完时的中断式输入不在新增支持范围内。

Rust 新增 `animation_wait_blocks_dispatch()`，与 timer/PNA 一样仅让 ready
callback 的首批绕过旧等待；宿主仍用 `has_pending_animation_wait()` 查询实际注册。
`end_animation_dispatch_batch` 将新等待追加到旧队列，保留注册顺序和同名项。
mode2 结束批次，mode3 必须由宿主在真正 yield 处封批，return 本身不是封批边界。
完成事件按精确图层名、动画名、context 匹配并只移除第一项。
VM clone 保留旧、新等待及其独立后续完成状态；这只是内存 checkpoint 验证，
不等同于落盘恢复或 Android 验收。

Probe 本轮端到端范围仅覆盖 mode2。原码实验中的 callback mode3 后直接 return
虽已证实原调度行为，Probe 的批内指令契约仍会对此明确诊断；不能把 VM 队列支持
等同于宿主已开放该组合。宿主既有 mode3 后 mode2/timer 等封批路径沿用原范围。


### round95 真实资源构造接线

两组夹具复用原ANA039A.PNA和原PNA关键帧程序，root PNA st02_ANIME持续2秒、repeat0、delay0、mode2、callback=CALLBACK_TEST。新增47为NUL直接层名/动画名、group1、curve0、indirect_mask0、四个LE f32 `[x,0,0,0]`、duration秒、i16 repeat0、f32 delay0；48为相同直接名称、i16 repeat_override0、u8 mode2、flag0、空callback。新动画st02/NEW位移+80、2秒，callback PC0创建、PC40开始、PC55提交正文、PC79 return。

`round95-text-animation-{opening,calls}.arc`保留原CO_01 PC2278旧正文；callback新动画自然完成后仍须一次输入消费旧正文，才提交callback正文，再点击回CO_01 PC2323。`round95-animation-waits-{opening,calls}.arc`在原ANA039A return前增加独立st03层并选择真实frame3：PC0xb1加载ANA039A.PNA、option=true/1；PC0xc5的51设置STILL/frame3/fraction0/flag0；PC0xd8的52持续0、repeat0、delay0、mode0、空callback以确定可见帧；PC0xf0的47定义st03/OLD位移+40、3秒，PC0x118 return。root CO_01 PC0x513以48 mode2启动OLD；新旧动画都完成后提交callback正文，一次输入回原PC2278。

两组CPU测试均在第250个16ms tick到callback PC79，排除错误串行等待的313tick；验证中间画面变化、最终左80/40像素黑边、旧层在x40..80仍有真实像素、返回原文后最终位置保持。原资源首个14前47/48数量9/4改由夹具改写前断言；Probe仍逐条验证扫描参数并输出实际数量，不把商业固定指令数作为执行器约束。本轮完整真实资源callback外部测试9/9通过，日志`D:/codex/analysis/round95-real-callback-final.log`。构造ARC只留本机，不冒称原商业剧情自然含非空callback。

此外修正完成事件消费：旧waiting队列未命中时继续查询新same_batch_waits，避免新动画在封批前完成时事件被丢弃、之后形成永久等待；同名先消费旧队列且每次只删一项，新增针对性VM回归。Android与落盘恢复结果另记兼容性报告。


### 输入中断后续定位（静态证据，尚未接入）

本机`round95-input-followup.txt`定位到520600的直接调用472854；非负selected索引在472892遍历、47291D..472959解除链结并释放，然后按原event_kind分派。type5到472A75，普通layer/context=-1路径经472B76→472A9C调用423EE0，随后472AA1..472AD4重新登记type5但input_accept=0。静态代码只证实423EE0逐controller写首dword为1；其在424050中如何影响最终增量及完成事件时序仍需实际执行验证，不能直接实现成同步跳到终点。旧正文先登记时匹配正文不会进入此selected type5路径，未发现与本轮旧正文＋新动画范围矛盾。该定位用于下一轮输入中断研究，不扩大本轮支持声明。


## round96：提前点击图层动画及正文输入级联

本节覆盖并替代 round95 对“旧动画等待＋callback 新正文”的输入拒绝，
不改变该轮自然完成的证据。固定 EXE SHA256 仍为
`f3826cfc878aec4fee75b624fd8b04245e5bd26b915f6ca78836dfa8ae9c59b1`。
本机 `D:/codex/analysis/round96-animation-input-oracle.py/json` 实际执行
`490750/423C30` 轨道创建、`425080` 启动、`45F3B0` 的 48 注册、
`47283D` 事件调用方、`423EE0` 标志写入和 `424050` 帧更新。
场景查找构造普通 layer，动画 context=-1；类型 0 为真实空名称事件布局。
字符串、资源准备、分配器及必要数学导入使用已记录替身；`43F910` 是排队记录边界，
正文 `472260` 也是记录边界，其清页、关联 voice 和 click-wait 行为复用 round92 的
真实 `472260→4B1760→4E8130/4E7C80` 独立实验。本轮未执行 OS 窗口输入。

已执行的普通位置 XY 通道使用 layer=`old`、animation=`move`，group1、curve0、
位移 `[100,20,0,0]`、持续 1000ms、单段 repeat0；48 为 repeat_override0、
mode2、flag0、空 callback。两次更新 16+184ms 后原位置为 `[20,4,0]`。
空 type0 选中旧 type5 后：原调用方先解除并释放该注册，`423EE0` 对命名组中
每个 controller 首 dword 写 1，重新在链尾登记同名 type5/context=-1、
input_accept=0，并由 `43F910` 追加一个空 type0/context=-1。
此刻位置仍为 `[20,4,0]`，没有 type5 完成事件。下一次 `424050(16ms)`
才应用 `[80,16,0]` 的剩余增量，到达 `[100,20,0]`，生成一次 type5；再更新不重复生成。
500ms 延迟中的相同动画，在输入前位置仍为零，输入后的下一帧同样到终点并生成一次完成。
因此 Rust 保留轨道至下一帧，不能在点击线程同步落终点或同步解除动画等待。

旧 type5 在新 `%Message%` type0 之前时，输入先选旧动画。将 `43F910` 记录的事件
按原队列布局放回组件后，继续执行真实 `472A19→472767` 取队列与 `47283D` 路径：
同一次事件循环消费新正文 type0 并调用 `472260`，然后在 `473A6D` 确认队列为空。
因此这一组合的一次点击会清当前正文并释放正文等待；动画等待仍保留到下一帧生成且
消费 type5 后才能 return。它不需要保留当前页或再生成空页输入 token。
旧正文注册在动画之前时，首先匹配并消费正文，动画下一帧只正常前进到 `[21.6,4.32,0]`，
不会进入 `423EE0`。存在两条正文时仍只移除较早一条，沿用既有清页及新 token 重武装。

重复/同名边界分开记录：repeat_override2 的提前输入确实只结束当前轮，下一帧开始重播，
并未立即发最终 type5；当前 Rust 对这种输入返回 `UnsupportedInterrupt`。
两个同名 48 注册的实验确认一次选中会把旧记录移到链尾、保留另一条 input_accept1，
且最终只生成一次 type5，不等于两个等待自动都释放。本轮没有验证一手势穿过多个旧动画
的完整队列生产/消费链，因此提前输入只开放文字之前恰好一条可选图层动画；多条输入
返回 `UnsupportedInput { pc, registrations }`，包含图层、动画名和 context。
镜头、特殊对象、context!=-1、无限/有限重播和同通道排队多段的提前输入未开放。
已有自然动画运行范围维持不变，未知组合在输入产生效果之前明确报错。

Rust 的 `advance_text_with_animations(scene, displayed, host)` 统一作出上述输入决定；
无动画及既有 parallel 正文分支保持原文字入口行为。过期 displayed token 在输入前被忽略。
每条动画注册保留 `Option<登记序号>`：选中后仍保留 `None` 记录，精确完成事件只移除
全局顺序中首个同名记录，不能误删后续同名新动画的输入资格。文字 token 与登记序号分离：
旧文字被消费后，当前页 fresh token 通过 `text_input_order` 保留原登记序号，不会把更晚动画
错误排到文字之前。VM clone 和 scene clone 分别保留这些序号、input_accept 状态、
controller finish_requested 及剩余增量；回归覆盖点击前、点击后下一帧前的独立恢复。
落盘重放与 Android 验收属于宿主验证，不能只由 clone 单测推断。


输入登记顺序使用独立的 `next_input_order`，不会递增既有 `next_text_id`，
因而动画登记不改变旧 J1 重放中的正文 token 序列；正文创建时登记序号，
rearm 只分配 fresh token 并转移原序号，parallel 根正文结束时也释放对应映射。
图层或命名动画已缺失的中断请求显式报告 `UnsupportedInput`，不跳过控制器后假装完成。

纯动画等待没有当前正文 token 时的宿主输入入口未在本节开放；这里的用户手势入口
要求实际显示的 `TextWait`，不得用伪造正文 token 调用。


### round96 可输入 timer 的 callback 入口边界

最后一次跨族输入核对发现，round93 的 timer oracle 只测 mode0，不能据此推断所有
计时器等待都不可输入。本机 `round96-timer-input-boundary-oracle.py/json/log` 复用该
固定 SHA256 原 EXE 和 round93 harness，实际执行 `457380`、`51FFF0` 和 `520600`：
同名 old、空 callback，mode0 登记 type2/input_accept(field64)=0，空 type0 返回 -1；
mode1 登记 type2/field64=1，同一空 type0 返回选中索引0且 matcher 尚未删记录。
存在性查询 `4F7060` 返回1、缩放 `4F6C30` 为空替身，配置速度查询 `440120` 返回0；
本实验没有执行 selected caller 的 timer 删除。静态 `4575FB..457600` 把非零 mode
写为第5注册参数；modeFF 在 `457527` 分流而不注册。静态 `472A32→4F6D70` 表明
选中的 type2 另有清理分支，不能用正文清页或动画中断替代它。

因此本轮不实现 timer 提前输入，而在 `dispatch_ready_pna_callback` 遇到已有
可输入 timer 等待时返回 `UnsupportedCallbackContext { pc }`，保留 ready callback、
PC、调用栈及等待队列；timer 自然完成并消费事件后可再次进入。mode0 的旧 timer
仍允许 ready callback 入场。callback 创建前只有旧正文、callback 内再创建新 timer 的
既有路径保持原行为，其 timer 注册晚于旧正文，且 timer yield 阻止后续正文抢先提交。
PNA mode1 既有 round94 注册 field64=0，不抢 type0；mode2 为1，沿用既有入口拒绝。

`TimerSession.waiting` 现在每条记录统一保存 name 与 accepts_input，后者对应
`mode != 0 && mode != 0xFF` 的已登记分支。完成匹配仍按同名 FIFO 只移除一条；
parallel 根游标保存/恢复及 VM clone 直接携带同一记录类型，不另设可失同步的名字集合
或布尔汇总。回归覆盖 mode0 入场、mode1 拒绝不消费、自然完成后入场、同名完成
保留下条输入属性，以及 parallel 根游标恢复和独立 clone 的元数据。

round96 同步补齐取消路径的登记元数据：已验证的0x58名称删除同时移除匹配的已封批等待、批内等待及输入资格，仍保留已应用图层属性；parallel子任务取消清除子等待与输入登记，保留仍运行的scene轨道和已排队完成事件。后者回归验证取消后新正文点击不会误选旧轨道，后续轨道正常前进并自然完成。

## round97：无正文动画输入、重播与多段快进

本节扩展 round96 的单段输入范围。固定原 EXE SHA256 仍为
`f3826cfc878aec4fee75b624fd8b04245e5bd26b915f6ca78836dfa8ae9c59b1`。
本机 `D:/codex/analysis/round97-animation-input-oracle.py/json/log` 继承 round96
harness，实际执行原 `490750/423C30/425080/45F3B0/47283D/423EE0/424050`；
普通构造 layer/context=-1、空 type0 输入、不执行 OS 窗口，资源/字符串/分配器/
数学导入和 `43F910` 排队记录边界同 round96。每次输入前后的全部注册、
input_accept、位置、队列及调用轨迹保存在 JSON，未把原程序或资源放入仓库。

每组 47 原参数为 NUL 直接名称 old/move、group1、curve0、indirect_mask0、
四个 LE f32 `[100*(段序号+1),20,0,0]`，duration1000ms、i16 repeat0 或 -1、
delay0 或500ms。48 原参数为相同直接名称、i16 repeat_override0/2/-1、
u8 mode2、u8 flag0、空 callback。所有分支的输入都是空名称 type0/context=-1。
开始后 delta16+184ms 再点击；后续 delta 及快照标签逐项记录。新增组合包括
有限2次重播、无限整轮重播、三段、三段加2次重播、单段 repeat=-1、
已进入第二段及延迟中的三段。没有测原非空 callback、非零 flag、镜头或特殊对象。

原结果：普通单段 repeat_override2 在点击后下一帧先从 `[20,4]` 到 `[100,20]`，
再下一帧正常增量到 `[101.6,20.32]`；最终三轮到 `[300,60]` 才生成一次 type5。
repeat_override=-1 相同行为但后轮持续，没有 type5。三段点击后依次每次更新
到 `[100,20]`、`[300,40]`、`[600,60]`，不在点击线程同步落终点，且每帧只完成一段。
三段加有限2次重播仅快进当前整轮，后两轮恢复原时钟，最终 `[1800,180]` 生成一次 type5。
第二段中点击的起点 `[140,24]`，随后两帧到 `[300,40]`、`[600,60]`；
500ms延迟中点击起点为零，仍连续三帧完成三段。单段 repeat=-1 则在点击后
下一帧到 `[100,20]` 并发一次 type5，停止单段循环。

各组首次选中后同名注册重入 input_accept=0，第二次输入不再调用 finish，
不改变剩余正常重播，也不产生第二个空 type0。Rust 因此把 finish_requested
保留至当前排队段全部完成，每帧应用当前段剩余增量；整轮重新开始时清除该标志。
单段无限循环先处理 finish，再运行通常循环时钟，以当前累计增量计算余量。
48 的整轮 -1 与单段 repeat=-1 新增允许已实测 mode2；无限 mode3 仍明确拒绝。
多条可输入动画同次手势、镜头/context!=-1等原有未确认组合继续在产生输入效果前报错。

无正文宿主使用 `pending_animation_input() -> Option<u64>` 获取真实登记号，
再用 `interrupt_animation_waits(scene, id)` 投递点击；不创建 TextWait 或正文 token。
登记号过期返回 false，选中返回 true，此后 input_accept0 对应 None。
返回 true 后等待仍存在，后续正常帧更新及 type5 消费才可能释放；无限整轮重播
会一直等待，后续点击不能越过已经失去输入资格的注册。存在真实正文或 parallel
上下文时该入口明确拒绝，正文继续走已有注册顺序级联入口。
VM/scene clone 回归分别覆盖点击前、点击后下一帧前、过期点击和新登记隔离，
并验证等待不随输入同步消失。该证据只表示内存复制；落盘重放及宿主结果另记。

round97 的纯动画点击入口进一步限定交叉上下文：先比较实际登记 token，过期输入
返回 false，保留所有状态；匹配 token 才检查真实正文、parallel、可输入 timer/PNA、
窗口、capture、active/等待中的 transition、active/等待中的 shake。未验证交叉组合
返回 `UnsupportedInputContext { pc, context }`，不改轨道、等待、登记号或其他状态。
`pending_animation_input` 不因 timer/PNA/window/capture/transition/shake 而隐藏登记号，
因此宿主点击时会得到明确上下文诊断。已自然完成且无等待的 shake 不在拒绝条件中。
回归使用原52布局创建 mode2 PNA 等待，并逐项验证其他交叉上下文、过期 token 优先、
拒绝前后位置/输入资格及等待不变；PNA 和位置轨道与独立 clone 的后续推进一致。
