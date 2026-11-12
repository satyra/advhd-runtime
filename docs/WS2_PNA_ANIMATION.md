# 1.9.9.10 PNA 图层与动画

round46增量：52的mode1及其不可由type0输入解除的等待已实现；mode2输入解除后轨道继续。
原链路对照、真实ANA026F时钟与宿主事件顺序见[round46](compatibility/otohime-ws2-round46.md)。

证据限定本地 AdvHD_CN.exe，SHA256 为
`f3826cfc878aec4fee75b624fd8b04245e5bd26b915f6ca78836dfa8ae9c59b1`。
以下区分原机器码执行观测与静态分析，不能外推全部 AdvHD 版本。

## 图层创建 34

处理器 45BD50，参数描述与 33 相同：两个字符串字段 6/10、两个字节。
工厂 4960D0 使用类型 2；33 使用类型 4。先比较类型，再比较封包和资源的
UTF-16 名称。类型 2 的名称比较在 4D5CD0；完全匹配只更新 +70 选项，返回 -1。
不同类型必须替换，即使资源身份相同。

静态控制流：496230 为类型 2 复用；49651F 创建、4D2D90 构造、4D30D0 加载。
替换仅在新类型为 4 且旧类型为 4/11 时恢复关联名和 +164。
因此类型 2 不能照搬标准层的关联状态恢复。类型 11 尚未实现。
新建/替换取消同名图层事件；复用保留事件与动画状态。
通知 7 条件与标准层一致；类型 2 的 virtual+3C 指向 4D6780，
同样查询相同封包中的资源 stem.mos。外部附件管理器仍属于未实现边界。

Rust 增加类型标识和独立 PNA 资源宿主入口。名称由 VM 的 NamedStrings
按字段 6/10 展开后交给宿主路由，不在样本宿主中硬编码字符串变量替换。
创建失败、名称展开失败、mos 查询失败均不提交 PC 或替换已有场景。

## PNAP 资源观测

原资源构造函数 4D8090 在 Unicorn 中执行，文件读取和分配为显式替身。
输入是原 ANA039A.PNA，SHA256 为
`aed8aa6302e4c9d5fff56579a3051ab7827474a96438cf0933c061575916089b`。
输出数字在 `tests/compatibility/ws2-pna-resource-evidence.json`。

- 文件头依次为 magic、188、画布宽 1280、高 720、记录数 4。
  188 的语义仍未知，不能当作版本号。
- 记录保持文件次序；磁盘 40 字节映射为内存 48 字节，包含对齐填充。
  磁盘 +28 的 8 字节按 f64 读到内存 +32，本样本均为 1.0；具体用途尚未确认。
- 表后数据偏移 180。记录第二个 dword 为 3/2/1/0，不能据此倒置 PNG 列表。
- 原加载器 4D30D0 另行执行：资源对象采用上述真实解析结果，COM 和分配使用替身。
  返回成功，画布中心为 640/360，enabled=1，四个子对象槽均为空。
  数字记录在 `ws2-pna-load-evidence.json`。这不是 GPU 绘制验证。
- 静态循环仅为记录首 dword 非零者初始化子对象。本样本首 dword 全零；
  当前真实样本宿主明确拒绝非零初始子对象分支，不能声称完整 PNA 图层支持。

Rust 仍独立解码全部四张嵌入 PNG 并保留像素，作为后续动画加载的资源。
当前没有把解码成功等同于已创建/显示四个原生子对象。

## 关键帧注册 51

处理器 460CB0：两个字段 6 的名称、i16 帧索引、f32 位置、非零归一化布尔值。
只对类型 2 图层调用 4D1BA0 的命名动画表；缺失图层或其他类型是原生空操作。
4D1120 执行实际追加，尚未启动的轨道具有以下已观测行为：

- 首个位置必须等于 0；位置必须在 [0,1]，后续位置不得比最后一个位置小。
- 不满足条件时返回 0，保留已有轨道；调用方仍继续脚本。
- 相同位置允许重复；记录按注册顺序保留。
- 帧索引在注册阶段不检查资源边界，负索引也能记录。
- 另外维护排序、去重的帧索引列表，注册标志随关键帧保存。

11 次连续原函数观测在 `ws2-pna-key-evidence.txt`，每行字段为：
帧索引 | f32 位模式 | 标志 | 接受结果 | 完整关键帧列表 | 去重索引列表。
执行原追加与排序代码，预分配容器容量，memmove/cookie 使用替身。
Rust 对非有限浮点数明确报未支持；已启动轨道的追加按原规则忽略。

## 真实调用链与剩余未知

co_01 PC574 调用 Rio.arc 的 ANA039A.ws2（条目 50、解码体 179 字节，
SHA256 `697d59363937150da40cc45b1af35f41493656f59fca1825b270fd7c664e0e1b`）。
该脚本先嵌套调用 LAYER_ORDER，再按 0/0.25/0.5/0.75 注册索引 0/1/2/3，随后返回。
这些数据从原脚本执行得来，没有在 VM 中硬编码。

### 播放 52（第三十三轮）

处理器 460E90：两个字段 6 的名称、f32 时长、i16 重复参数、f32 延迟、
u8 等待模式、字段 10 回调名。五组原处理器执行结果见
`ws2-pna-playback-handler-evidence.json`；字符串/VARIANT 读取、图层查找、
启动和注册函数为边界替身，时间换算和分支执行原机器码。
时长先取绝对值，负号单独传作延迟加载标志；秒乘 f32 1000 后截断为 i32。
mode 0 无等待；空回调 mode 2 注册类型 10、返回 1；非空回调走另外分支。
当前 Rust 支持非负时长、repeat=0、mode 0/2、空回调；其他路径明确报错。

4D5690 会检查去重帧数，非延迟模式且少于 15 帧才逐一预加载；更多帧自动采用延迟加载。
当前实现明确拒绝该延迟分支、关键帧渐变标志和多轨道同时控制子层的组合。
宿主必须验证/初始化所需帧资源，返回准备耗时；原启动函数将耗时加到延迟。
真实回归使用已解码 CPU 图片和显式零准备耗时夹具，不是 GPU 上传耗时测量。

4D1F20 启动轨道时，若末关键帧位置小于 1.0，则追加相同帧索引、位置 1.0、标志 0。
0 时长的时钟长度取 1。4D2490 调用 428830 时钟，第一次 delta 受明确的上限约束；
该上限原值为全局 double 5DE0D0 乘 **2** 后截断，不是乘 1000。
已有 TransitionClock 对应同一原函数，PNA 单次播放复用其实现。

4D1260 选择帧：活动时使用 f64 elapsed/duration，再转 f32 与注册位置比较；
恰好到关键帧边界即选该帧，重复位置取首次匹配。完成时选末关键帧并保留。
正常 eager、flag=0 分支在 4D4D89 后使选中子层 enabled=1、颜色/alpha=1，
同轨道其他帧 enabled=0；延迟加载、别名子层和关键帧渐变尚不包含在当前支持范围内。

198 组原启动/更新/选帧对照在 `ws2-pna-clock-evidence.txt`，字段为
duration、delay、first_tick_cap、delta、frame、key_index、原状态、elapsed、累计事件数。
使用真实单节点原树查找和原时钟/选帧代码；分配、复制及事件入队为显式替身。
覆盖零/短/240 时长、延迟、首帧上限、完成后重复更新。Rust 与全部观测一致。
原轨道开始播放后（包括完成状态）不再接受 51 追加；重新执行 52 可以重启。

正常完成将状态由 2 改为 3，仅排队一次类型 10，名称为图层/动画，上下文 -1。
原 520600/521260 的八组对照 `ws2-pna-match-evidence.txt` 证明：类型 10
只要求双名称相等，**不检查上下文**，与类型 5 不同。
正常分派表 `473B5C[(10-3)]` 指向 472767（继续事件循环），无类型专属清理。
Rust 更新只排队事件，消费匹配事件才解除 WaitingForPnaAnimation；全部脚本入口均检查此等待。
类型 1 等输入抢先结束路径仍未实现，不能借用正常完成行为冒充支持。

真实回归现已从 PC0 执行到 PC668，记录帧 0→1→2→3，使用实际时钟完成并恢复。
没有注入 PNA 动画完成事件，没有 GPU 绘制，首个文本等待尚未到达。


## 静态人物部件选择 39

PC17890 的实际参数为 NUL 字符串 st02、模式 2、启用字节 1、计数 3，接三个小端 i16 记录位置 33、28、18，结构后继 PC17905。PC19433 对 st01 使用相同模式及启用字节，记录位置 33、28、1，后继 PC19448。两个数组均不含间接变量或默认项。

原 455ABB 把 45C9C0 注册为 39。处理器只对类型 2 读取数组，依脚本次序把记录位置、启用值非零及最后参数 0 传给 4D3410。后者以位置索引访问 48 字节内存记录和子对象槽。启用值在 4897C0 写入子对象 +4。模式 2 通过 45CE22 分支删除未列出的已存在子对象，并调用 521050 清对应事件。其他模式有独立行为，当前仍拒绝。样本可复核脚本 round60-character-handler.py 执行原 45C9C0，查找、加载、销毁和事件调用采用记录替身。返回 0，选择 [33,28,18]，销毁此前存在的记录 32，并清其槽和对应事件。

原 Lua 路由把 ST01C_L.PNA 和 ST09A_M.PNA 放在 Chip4.arc。前者是条目 10，画布 1408×1121，记录 36 个。记录 33 为 (145,66,891,1055)，28 为 (745,457,15,11)，18 为 (567,311,284,218)，顺序分别为 x、y、宽、高。它们的磁盘首字段及 +24 均为 0，+28 为 f64 1.0。首字段 1/2 的无像素记录表示嵌套边界，原 4897C0 为这些记录存配对位置。原 4D3EAF 从记录数减一遍历，4D3EE9 跳过非叶对象，普通分支经 4D3FBE 绘制子对象。

当前 CPU 接入只覆盖 mode 2、enabled 1、选中记录均为普通叶且不参与活动子动画的组合。按记录倒序把 PNG 放到画布，用既有图层变换和颜色合成。两个实际人物组合已通过原样本的静态场景回归。Android 验证 PC18676 确实显示原人物。仍需验证原 GPU 舍入、组合遮罩和动画部件。


## CO_01 的按需解码和带偏移的帧

0x34@0x2CA14 的间接图层名 @ANIMATION_SETKEY 解析为 st01，资源为 ANA033D.PNA，末尾参数为 1、6。0x52@0x2CA72 使用 st01、间接动画名 @ANIMATION_KEY（st01_ANIME）、0.2 秒、重复 0、延迟 0、等待模式 2 和空回调。Chip2.arc 的该资源包含 31 个 1280×720、原点为 (0,0) 的普通图像记录。原 4D575F 在不同帧数达到 15 时选用按需路径，4D57BE 绕过预加载，4D4EE6 经 4D3410 初始化当前子图像。Rust 在选中帧时解码并复用成功结果，正常推进时钟产生类型 10 的完成事件。Android 实测该段输出 11 个不同帧摘要。原 4D3499 在父对象选项 6 时创建选项 1 的子图像，父对象最终混合仍待像素比对。

0x34@0x2D858 通过同一间接变量解析到 st08，资源为 ANA010A.PNA，末尾参数为 1、1。0x52@0x2D89D 使用 st08、间接动画名 st08_ANIME、0.2 秒、重复 0、延迟 0、等待模式 2 和空回调。首个可见图像原点为 (-13,-7)，尺寸为 1306×734。原 489A7E 从记录 +8/+12 读取有符号坐标，489AA4/489AD7 写入子图像位置。参考渲染器按原点放置图像并裁切到屏幕；目前已接入无旋转、单位缩放的组合。带旋转或缩放的偏移帧仍会报告指令位置。

`ANNA_1_10@0xF781` 的 `st05` 播放 `ANA010A.PNA`，局部缩放为 1、旋转为 0，镜头缩放约 1.0206784。`4D36DF` 调用 `48AA10` 生成父画布矩阵，`4D3766` 向子图像绘制传入该矩阵。独立执行原矩阵路径，1280×720 画布以 1.05 缩放，子帧原点 (−13,−7) 映射到 (−45.65,−25.35)，非居中夹具 (100,40) 映射到 (73,24)。Rust 将子帧原点放入父画布缩放，再映射到子帧中心坐标。此次覆盖镜头缩放，带局部旋转或局部缩放的偏移帧仍报未验证。

### round91：裁剪帧二维父变换

上述历史限制现扩展到已验证的二维缩放与roll组合，yaw/pitch仍拒绝。原`4D36DF→48AA10`从独立变换参数`+0/+4`读位置、`+0x14`读roll、`+0x18/+0x1c`读缩放，以父画布中心生成矩阵；`4D3766`将它交给子图绘制。原EXE SHA256沿用`f3826cfc878aec4fee75b624fd8b04245e5bd26b915f6ca78836dfa8ae9c59b1`。本地`round91-pna-transform-oracle.py/json`执行原机器码并使用真实D3DX9矩阵栈，仓库仅保存六组数值观测`tests/compatibility/ws2-pna-transform-evidence.txt`，覆盖非均匀缩放、正负roll、负轴和零轴。

令父中心`C=canvas/2`、子中心`c=origin+part/2`、`d=c-C`，则`c'=C+(sx*(cos(r)*dx+sin(r)*dy),sy*(-sin(r)*dx+cos(r)*dy))`，其中r为roll，缩放沿用已解释的local×camera。子绘制位置为`parent_position+c'-part/2`，并沿用相同缩放和roll。只变换子原点、忽略父中心会造成偏移。Rust与原矩阵中心坐标误差小于0.001px；这不是原GPU完整像素一致声明，更上层局部／镜头合并全链没有新增原码实验。

真实资源构造集成将首个PNA换为`ANA010A.PNA`，保留原`ANA039A`注册子程序并仅把第四关键帧索引3改成2（该资源只有三帧），设置局部scale(1.2,0.8)、roll30°，mode0、2秒，随后跳至原首句。原点(-13,-7)、尺寸1306×734保持资源原值。CPU执行得到三种画面，128tick内保持PC2278输入等待，恰有一个完成帧，终帧ARGB hash639440356，点击后到2323。Android最终APK同样通过变化、终帧hash、稳定等待与点击继续；这是构造脚本使用真实资源，不能冒称自然剧情出现该参数组合。回归代码`real_idle_animation.rs`，本地日志`round91-cropped-pna.log`。

### round91：非空回调调查范围

对Rio.arc、Rio1.arc及AdvHD.cmv共286个WS2条目完整解码，224处0x52均为非负时长、repeat0、空回调：208处mode2、16处mode1；0x48也没有非空回调。封包间包含重复脚本，这不是286个唯一脚本。扫描记录`round91-pna-callback-scan.py/json`留本机。此结果仅说明本样本没有该回调组合，不能推导其他游戏不使用。

非空callback仍明确拒绝，不能仅根据注册type10便伪造执行。原处理器`460E90`非空分支在mode0/1/2/3的构造观测均注册固定`registration_kind=2、input_accept=0`，返回0；不是透传原mode。`520600`匹配双名称后仅置ready，忽略完成事件context；`520500`按注册链顺序返回首个ready且不消费。`471900`在检查普通阻塞前处理ready，所以kind0/context0等待仍在链中时可以进入回调。普通字符串路径`471A0D→46C3A0`复用WS2普通call（非Lua、新线程或传递图层参数），成功后`471A20→5205A0`删除恰一条ready。原call/return实验恢复caller PC12345，栈深0→1→0，返回帧保存脚本名、PC和零值。特殊名`AUTOREMOVE`走`4984A0`清指定层、`520F50`清关联注册，不能按普通WS2名处理。

上述事件原码实验在本机`round91-callback-ready-oracle.py/json`、`round91-callback-call-return-oracle.py/json`，调用／资源边界替身已注明。调度call失败会保留ready，但原call在加载前已经修改返回栈并释放旧脚本，因此未证明失败原子回滚。真实文本对象及输入状态的完整保存恢复仍未执行核对；现有Rust的全局pending_text会阻止callback脚本推进，直接加名称队列会造成假支持。后续必须先验证“对白等待中回调进入、返回后原对白仍需点击”及AUTOREMOVE关联生命周期，再接入运行时。

### round92：回调批次、共享文本等待和AUTOREMOVE接入

本节以新增原码实验修正／扩展上节调查，不把先前假设“return后立即恢复旧对白等待”作为实现语义。仍针对同一1.9.9.10样本及上述EXE哈希。`0x52`全部字段保持原布局：两个field6 NUL名称、LE f32 duration、i16 repeat、f32 delay、u8 mode、field10 NUL callback。先完成名称／间接变量展开，再判断callback是否为空：非空支持已实测mode0..3，固定异步注册kind2，mode不透传；展开为空按普通mode0..2处理，mode3仍在准备资源前拒绝。当前duration非负、repeat0及原已支持关键帧范围不变；其他参数组合不静默忽略。

- `471900`先取ready，再检查普通阻塞注册；进入callback的首个执行批次绕过已有文本等待。`46C3A0`压当前脚本与当前PC，进入callback PC0，使用同一变量及调用栈。`4565C0/46C520`成功return返回0，因此同一批次继续执行caller后续指令；return本身不是yield。下一批才重新检查仍在链中的等待。原实验使用显式返回yield的marker边界，不代表普通变量赋值天然yield。
- callback新`0x14`向全局事件链追加第二条`context0 / 阻塞类别0 / event kind0 / %Message% / registration kind0`，不替换旧等待。真实`471900`派发的handler实参context仍0，新脚本`+0C=0`，不是手动改变上下文的实验。
- 每次type0只移除首条匹配等待。原`47283D..472A19→520600→caller unlink→472260→4B1760→4E8130/4E7C80`清理的是**当前选中消息组件**，不是事件所属的旧正文。当前页有`%P`时首个输入就清当前callback页；第二条等待仍存在。无`%P`时记录保留。return不重新显示旧正文。
- 原`4F58B0`处理合成`WM_LBUTTONDOWN/UP`，经`4778A0/477F60`及真实`4B0E50/4E80C0`，两轮按下抬起各产生恰一条空名称type0/context-1。清页后vector为0表示没有揭示中的内容，因此第二次点击仍可发继续事件；等待数2→1→0。配置／组件树查找、坐标变换、命中测试、路由预拦截及队列记录使用明确替身，Lua对象为空；这是原机器码路由实验，不是向商业游戏真实窗口发送输入。支持边界限正常整页显示、消息区无按钮命中、无Lua覆盖。

以上本地实验为`round92-callback-{text-lifecycle,scheduler-text,text-clear,empty-input-clear,second-input,win-mouse}-oracle.py/json`。Rust按同一顺序保存旧等待注册，新正文仍使用共享TextState，不做旧页栈。首次输入返回`StillWaiting`并产生新宿主token，重复旧token不能消费剩余等待；第二输入后普通return恢复caller PC。token是宿主防重复输入机制，不是原事件链字段。程序读取、正文identity和read-table取当前callback程序，不能误用主线脚本的PC索引。

type10匹配也只处理最早一条同双名称注册；重复完成事件在首条未删时不会越过它使第二条ready。callback与普通PNA wait维持相对注册顺序。`AUTOREMOVE`经`4984A0`清主选择器图层，再经`520F50`按**精确名称**取消type5/7/10/11注册（含自身），不增加opcode37的额外关联对象扫描，timer type2保留。随后`5205A0`重新从链头找首个kind2 ready：若另一层也ready，会继续删除另一层的该条记录而不执行它；不能私自修成“只删除原选中token”。四组合原码对照在`round92-autoremove-ready-delete-oracle.json`，Rust保留此观测行为；已发出的完成通知不被当作注册删除。场景清理仍只支持已验证的通配／ASCII literal选择器范围，关联对象或regex未知组合报错。

当前普通callback进入仅支持无其他等待或仅有文本等待；并行上下文、timer／transition／window等进入组合明确报错。首批允许已验证控制、调用返回、正文及即时向量／字符串操作；其他opcode报告PC与操作码。callback执行期间触发新的未验证等待不会用默认行为替代。内存VM clone保留注册顺序、调用栈和等待队列；Android持久档目前按剧情重放，不能可靠重现定时callback，因此首次注册即禁用本session的手动、快速和自动写档（早于下一条自动档marker），读取已有档仍可用，重开session清除限制。

真实资源构造回归保留原PNA资源和原关键帧子程序：原第一条播放改为2秒mode2、callback=`CALLBACK_TEST`，注册后加入构造`0x19`，再跳原首句。125个16ms空闲tick后从`CO_01 PC2278`进入构造`CALLBACK_TEST PC24`正文`Callback%K%P`；首个Advance清页并重新武装新token，第二次回到原`CO_01 PC2323`。另一夹具callback=`AUTOREMOVE`，动画结束清层为不透明黑，但原PC2278/input保留，单击到2323。两条CPU及Android APK流程已验证；构造文本与封包仅在本机生成，不冒称原剧情自然使用了非空callback。本样本原扫描224处52均为空callback的事实不变。
## 播放前反转动画键

CO_05@0x7137 的 0x6B 参数是 NUL 结尾的直接图层名 st02 和动画名 st02_ANIME。原 464720 只对类型 2 的图层调用 4D1DB0 查找轨道。原 4D1320 反转键顺序，并以反转前最后一键的时间为基准，对每键执行绝对差。独立执行原函数和 ANA033B 的 31 个实际键，帧号 0 至 30 变为 30 至 0，首四个时间为 0、0.032999992、0.064999998、0.097，最后时间仍为 0.968。Rust 保留帧资源索引及每键属性，仅在首次播放前应用该变换。原处理器对播放中轨道另有时间与状态路径，尚未接入。


### round93：回调与 timer 等待组合

本节扩展 round92 的 timer 进入限制，其他 transition、window、capture、图层动画、PNA 阻塞等待和并行 callback 上下文仍拒绝。原 EXE SHA256 仍为 `f3826cfc878aec4fee75b624fd8b04245e5bd26b915f6ca78836dfa8ae9c59b1`。本机 `round93-callback-timer-oracle.py/json` 执行真实 `471900` 调度器、`457380` timer wait handler、`4565C0/46C520` return、`46C3A0` call，以及 `51FFF0/520210` 注册、`5204C0` 阻塞查询和 `520600` 事件匹配删除。timer 存在查询 `4F7060` 返回存在、缩放 `4F6C30` 为替身；参数解码使用明确向量、`4715D0` fast-skip 返回 0、marker handler 返回 1。字符串、资源等继承已标明替身，完成 event2 显式注入；这组实验没有执行真实时钟推进或原窗口。

四组观测：已有 `old` timer wait 时，ready PNA callback 进入；callback 直接 return 会在同批继续 caller marker，旧记录仍存在，下一调度批次才重新阻塞。callback 内真实 `0x12` 注册新 timer wait 会 yield，旧、新两条 context0/event2 记录同时存在。分别按 new→old、old→new 注入完成，均在两条全部移除后才继续 callback return。同名 old→old 组合保留两条记录，每个完成事件只删除最早匹配的一条，第一次事件后仍阻塞。

Rust 的 timer 注册改为显式 FIFO 队列，计时池始终留在原位置并继续推进，完成通知仍在独立事件队列消费；不把 timer 会话冻结或压到 callback 栈里。`callback_batch` 内原有 timer 注册暂不挡指令，return 不是边界；`0x11` 沿用已有创建语义，空 callback 的 `0x12` 沿用已有模式及缩放语义，成功注册新等待后结束该批，全部残留注册重新参与阻塞。非空 timer callback 仍拒绝，未知等待类型没有扩大支持。`has_pending_timer_wait()` 报告实际注册，宿主调度使用 `timer_wait_blocks_dispatch()`，避免 ready callback 首批被宿主旧 timer 循环提前拦截。并行 root/child 各自保存等待队列，完成先匹配较早注册的 root，一条 event2 不能同时移除 root 和 child 的同名记录；callback 进入并行上下文仍拒绝。

VM 回归覆盖旧 timer 下嵌入 callback、return 后同批继续、批次结束阻塞、batch 内计时完成、新旧 timer 两种完成顺序、同名 FIFO，以及 clone 在首批和双等待阶段保存独立的活动时钟和记录。时钟自身沿用先前 timer 原码观测，不把这次显式事件实验写成新增真实时钟证明。跨类型输入抢先取消 timer、其他阻塞家族组合、timer 非空 callback 的执行仍不在此次支持范围。


真实资源构造 timer 回归复用原 PNA 资源、原关键帧子程序和原 CO_01 首句，保留 round92 两个夹具的字节布局。新增夹具在 2 秒 PNA 非空 callback 注册后创建 `old` 3 秒 timer 并等待，暂未显示主线首句；callback 创建 `new` 2 秒 timer 并等待，再提交 `Callback%K%P`。CPU 外部测试实测第 250 个 16ms tick 首次显示 `CALLBACK_TEST PC41`，单次输入执行 return、原跳转并到 `CO_01 PC2278`。这证明 PNA 在旧 timer 阻塞中仍推进、callback 约第 125 tick 进入后可创建新 timer 并 yield，不能等旧 timer 完成才进入 callback（否则约第 313 tick 才会显示）。构造包 `round93-timer-{opening,calls}.arc` 与日志 `round93-real-pna-timer.log` 仅留本机，非商业自然剧情；Android 需单独验收，不能用此 CPU 结果代替。原双文本 callback 与 AUTOREMOVE 的两条外部回归也通过。

Android 后续独立验收通过 `CALLBACK_TEST PC41 → CO_01 PC2278` 的旧timer组合。另一个真实资源构造场景先保留原PC2278文本，再由callback创建timer：CPU确认250tick后仍因旧文本等待而停留；专用APK保持原页与token，先点旧页才进入callback PC41，再点击直接回原PC2323。这条路径没有W事件，因为旧文本在新正文提交前已经消费。Probe在timer yield恢复旧文本注册时同步恢复原页poll，不把它误判为仅timer阻塞，也不跳过旧输入。此处文字补充的是已执行的独立验收，不改变上段CPU证据的性质。

### round94：callback 与 PNA mode1 阻塞等待

本节扩展上述 PNA mode1 等待限制，旧 PNA mode2 输入等待、window、transition、capture、图层属性动画、shake 和并行 callback 上下文仍保留显式拒绝。mode2 的原 type0 上层选中记录删除路径尚未在本组合完整验证，不能仅凭先进入 callback 的观测扩大支持。原 EXE 哈希不变。本机 `round94-callback-pna-wait-oracle.py/json` 执行原 `471900` 调度器、`460E90` PNA handler、`4565C0` return、`46C3A0/46C520` call/return、`51FFF0/520210` 注册以及 `5204C0/520600` 阻塞和事件匹配。场景查找 `4974C0` 返回构造的类型2图层，实际播放 `4D5690` 返回成功；参数解码、字符串、资源等替身沿用前述明确边界，fast-skip 返回0，marker 返回yield。完成 type10 事件由实验显式提供，这不是原动画时钟或原窗口验收。

空 callback 的 `52` 参数布局不变：图层与动画名称、LE f32 duration、i16 repeat、f32 delay、u8 mode、NUL callback。mode1 在播放成功后注册 `context0 / field0c=0 / event10 / 双名称 / kind0 / input_accept=0`，handler 返回1形成批次边界。非空 callback 的固定 kind2 异步注册规则保持不变。新接入的 callback 活动上下文内 `52` 仅允许展开后空 callback、mode1、既有非负时长及 repeat0 等已验证参数组合；mode0、mode2、非空 callback 等尚未验证的组合在准备帧或播放前拒绝；等待 yield 后恢复执行仍检查此参数限制。

已有 mode1 PNA wait 时，ready callback 先进入。callback 直接 return 后同一批继续 caller marker，旧 wait 不删除，下一批重新阻塞。callback 新建 mode1 wait 会 yield，旧、新 wait 同时留在事件链；不论 old→new 或 new→old 完成，都须全部等待删除才能 return。同双名称的两条阻塞注册由两个完成事件依次删除，每个事件只消费最早的一条。阻塞注册与 callback 使用同一个 registration 次序；较早 callback 已 ready 但尚未派发时，重复完成事件仍命中它，不能跨过它释放较晚同名 wait。重新播放同一轨道不凭空生成第二个完成事件，因此同名等待可能持续阻塞，不能把重复注册合并成一个。

`round94-callback-pna-two-ready-oracle.py/json` 以不同图层的两条 ready callback 验证连续两个调度批次均可抢先进入旧 PNA wait，第三批才被旧 wait 阻塞。`round94-callback-pna-text-oracle.py/json` 和 `round94-callback-text-pna-oracle.py/json` 分别执行旧 PNA + 新正文、旧正文 + 新 PNA：任一新等待 yield 后全部残留注册重新阻塞，完成 PNA 不会消费正文，return 不恢复旧页。这两组使用原 text handler，但正文渲染仍为替身，具名 type0 完成事件直接提供。

Rust 将 PNA 阻塞注册由单个 Option 改为 FIFO，完成事件仍独立排队，按双名称及全局 registration 与 callback 比较后只处理一条。`has_pending_pna_wait()` 报告真实注册，宿主调度使用 `pna_wait_blocks_dispatch()`；首批绕过阻塞时动画时钟与事件消费继续运行。成功注册新 mode1 wait 后调用 `finish_callback_batch()`，同时恢复先前暂存的正文等待供宿主重新建立 poll。VM clone 独立保留所有注册、首批状态和未消费事件，图层取消删除该层全部阻塞及 callback 注册，不删除已经发出的完成通知。

VM 回归覆盖旧 PNA wait 的 return 后同批推进、批次恢复阻塞、新旧 PNA 两种完成顺序、同名 FIFO、callback 与 wait 的交错次序、两阶段 clone、旧正文 + 新 PNA yield、新正文 + 旧 PNA，以及未验证 callback `52` 参数在准备资源前拒绝。原码实验与合成 VM 测试不代替设备结果。

真实资源 CPU 构造回归复用原 ANA039A.PNA 和原关键帧程序。`round94-text-pna-{opening,calls}.arc` 保留原 CO_01 PC2278 正文；2秒 callback 进入后重播 st02_ANIME，空 callback、mode1、2秒。第250个16ms tick 动画已完成但旧正文仍阻塞，首次输入才显示 CALLBACK_TEST PC53，第二次输入回 CO_01 PC2323。`round94-pna-waits-{opening,calls}.arc` 在原 ANA039A.ws2 的 return（PC0xB1）前加入同资源、原34选项1/1的独立 st03 图层；原51的四组 frame/fraction/flag `(0,0,false)、(1,0.25,false)、(2,0.5,false)、(3,0.75,false)` 复制到 st03_OLD，原四键及调用顺序保留。root 的 st02_ANIME 2秒 callback 与 st03_OLD 3秒 mode1 wait 并存，callback 再播放 st02_ANIME 2秒 mode1；第250tick首次显示 CALLBACK_TEST PC53，一次输入回原 CO_01 PC2278。若 callback 被旧3秒等待拦住，新等待结束应约在第313tick；实测250tick证明旧等待被抢先派发。这是构造脚本复用真实资源，不是商业自然剧情。

同层多轨仍由原有 `MultipleTracks` 支持边界拒绝，以上双等待特意使用独立图层，不为测试删除该保护。普通速度0下的两条新增 CPU 外部测试和原正文／AUTOREMOVE／timer／movie callback 共7条外部回归通过，记录在本机 `round94-real-{text-pna,pna-waits,callback-all}.log`。持久化与 Android 需分别验收，不能以这些 CPU 结果代替；其他速度与快进的精确时长不在此次新证据范围。

round94专用Android验收（effect_speed=0）：旧T2278＋callback新PNA完成后仍等待原文本输入，同token停留4.5秒，点击进入callback PC53，再点击返回原PC2323；独立图层旧PNA＋callback新PNA等待均完成后到callback PC53，点击回到原T2278。两场景均使用本机原资源构造夹具，不是原自然剧情新增非空callback的发现。测试前后设置prefs字节精确恢复。其他演出速度及未列明等待族不能据此标为已验证。
