# Scene 回想原参数与执行边界

## 样本与来源

目标EXE SHA256 `f3826cfc878aec4fee75b624fd8b04245e5bd26b915f6ca78836dfa8ae9c59b1`；原`Script.arc/LegacyGame.lua` SHA256 `9bbe3bc337e2f403787a4b674b121386e7780805da20f500ede54af400ed54ba`。本机原资源、解码脚本和完整参数在 `D:/codex/analysis/round120`，不进Git。

原`ArcFileName.lua`字节码实际执行结果：MAINMENU、REPLAY_EXE、EVRET、TITLE均返回`Rio.arc`；18个故事名均返回`Rio1.arc`。因此本入口使用原CP932故事，不能因为本机另有`AdvHD.cmv`汉化覆盖包，就把其不同PC/GBK文本混入原Rio1的入口。两来源都已扫描，但只把Rio1结果纳入本profile。`scene-original-routes.json`、`scene-target-instructions.json`、`scene-entry-map.json`记录来源与指纹。

## MAINMENU 到回想正文

原鉴赏Scene选择回调写number99=2、number110=所选编号；关闭菜单还写number100/101/102为CG/Scene/BGM页码。页码是菜单记忆，不代替回想编号。原Lua门控使用flag1100..1117，依次对应编号1..18。菜单事件完整证据由`scene-lifecycle-oracle.json`记录。

共享冷标题入口从原MAINMENU PC`0x29C`开始，number99=2、number110=selection；初始低区来自确定的冷启动零状态、永久区来自入口快照。**这里没有0x0D/0x0E清零指令**，不能复用After清局部区的行为，也不能把冷启动profile误称热菜单会清零。

- `0x29C` opcode01：参数`82 6300 00000040 00000000 D1020000`，number99等于2才进入，失败PC0x2D1。
- `0x2AC` opcode0B：`7F00 01`，置flag127=true。
- `0x2B0` opcode01：`80 6E00 0000803F 00000000 CC020000`，number110>=1才进入，否则PC0x2CC回鉴赏。
- `0x2C0` opcode07：NUL终止ASCII `REPLAY_EXE`，从该原脚本PC0开始。
- REPLAY_EXE先检查number110>=1，再执行清层`*`、bg01/BLACK.PNG、FD、0.5秒0号转场、清bg01、0.5秒全名声音淡出(29)、0.5秒精确名字`*`BGM淡出(1F，通常无该名字而无操作)。原`getGraphicsArcFileName(bg01,BLACK.PNG)`返回`Graphic.arc`；不能按默认Chip2解释。
- REPLAY_EXE PC0x48起18个opcode01分支：`82 6E00 <selection-f32-LE> 00000000 <下一分支PC-u32-LE>`；匹配后opcode07尾跳原故事PC0。无匹配则PC0x21A跳TITLE。
- 每个目标PC0 opcode01为flag127==true；PC0x10 opcode01为number110==selection；二者成立时PC0x20 opcode06跳回想内部PC；否则落PC0x25正常章节开头。不能直接把entry_pc当故事root起点替代这段原判断。

下面每项依次为编号、原Rio1资源、内部回想PC、受双判断保护的EVRET尾跳PC。全部资源SHA存于`scene_replay.rs`，只保存指纹与控制流坐标，不保存商业正文。

1. `ANNA_1_07.ws2`：`0x89D1` → `0x1D27E`。
2. `ANNA_1_08.ws2`：`0x7DA4` → `0x18904`。
3. `ANNA_1_09.ws2`：`0xB7C6` → `0x1BC2E`。
4. `ANNA_1_12.ws2`：`0x248A` → `0x15B1D`。
5. `IYO_08.ws2`：`0x76` → `0x14E77`。
6. `IYO_09.ws2`：`0xE020` → `0x1D9E8`。
7. `IYO_10.ws2`：`0x98B1` → `0x1B564`。
8. `IYO_14.ws2`：`0x439F` → `0x14F64`。
9. `CLAIRE_01.ws2`：`0x1798E` → `0x19929`。
10. `CLAIRE_06.ws2`：`0x38D` → `0x1503A`。
11. `CLAIRE_08.ws2`：`0x1AEBB` → `0x27748`。
12. `CLAIRE_09.ws2`：`0x7FAD` → `0x15416`。
13. `CLAIRE_10.ws2`：`0xF12B` → `0x17E8A`。
14. `CLAIRE_13.ws2`：`0xA68` → `0x12EBD`。
15. `RIRI_10.ws2`：`0xE9CD` → `0x20093`。
16. `RIRI_11.ws2`：`0x81CA` → `0x17421`。
17. `RIRI_13.ws2`：`0x9D71` → `0x1EC74`。
18. `RIRI_16.ws2`：`0x269D` → `0x1325C`。

## 自然结束与提前退出

18条回想结束前都有同样两条opcode01，位置为EVRET尾跳PC减32、减16。flag127=true且number110匹配才跳EVRET。正常章节从尾跳后7字节继续，并在那里置对应flag1100..1117。回想不能跳过该判断再执行正常章节后续，也不能靠回想播放给自己补上这个后置解锁位。

EVRET PC0 opcode01参数`02 8200 00000000 1C000000 2C000000`：flag130==false时继续PC0x10跳TITLE；flag130=true时转PC0x1C，opcode09 `01 6200 0000803F`把number98加1，再跳NMSSCN。本profile的flag130冷零，NMSSCN分支未接入，不能伪造其行为。

TITLE原PC0..0x1E执行00、16 FF01、1D FFFF、停止SE/BGM、清层、32、68、17、71，然后尾跳MAINMENU。MAINMENU PC0x14看flag127非零，转0x1B9；在flag140=false时转0x200；flag127仍true使其到0x226清flag127，再0x22A调用`openGallery`参数`00 0200 00`，回到Scene页。正常回想返回不是最终停在标题。TITLE的1D是TitleMessageWindowReset，只清正文窗口；TitleMenuRequested由MAINMENU的openTitle产生。Scene返回的实际阻塞是MAINMENU PC0x22A的openGallery回调未支持，需精确接入该原回调。

提前退出的原Lua证据：root.61手势功能9请求`openConfirm(LUA_CONFIRM_TITLE)`；原root.101在flag127=true时改为ALBUM确认，原root.110确认执行删除system快照、提交`NeedProcess(LUA_PROCESS_TITLE,0)`，没有写flags/numbers。`review-early-exit-oracle.json`实际执行两段原Lua。

原native将LUA_PROCESS_TITLE注册为6；50CF30绑定调用47E6E0入队；47581D分派表case6=475990，先480A90(-1,0)清运行状态，再46FB20(TITLE,0,0)。`title-process-oracle.py/.json`从case6实际执行这两个原函数，500字节flags（含127=true）与300个numbers哨兵逐字节不变，根程序装为TITLE/Rio.arc PC0，engine+E0/+28/+2C归零。因此提前退出也保留回想标志并经原TITLE/MAINMENU回Scene。此oracle用空容器，图形/历史/回调清理、allocator和资源构造是明确边界桩；不声称整个真实GUI运行状态已重建。480A90清活跃E6、脚本和调用栈、历史/事件容器等，宿主不能只换根脚本名而保留旧等待。运行时提前退出与自然结束仍须分别验收。

## 数据操作和快照

`closeGallery(2)`查询DISABLEDATA，只有为false时调用单参数SetGameState翻转为true；`closeGallery(0)`反向仅在true时翻转false。原`LegacyGame.lua` root.17 `checkOverlayFunction`已实际执行：在其它状态均允许时，DISABLEDATA=true使功能5快速保存、6快速读取、7普通保存、8普通读取、13选择点回退返回false；0跳过、1Ctrl跳过、2自动、3日志、4设置、9回标题、10最小化、11屏幕模式、12隐藏窗口保持可用。证据`scene-shortcut-oracle.py/.json`。这不是“全部输入禁止”，也不应把函数13的选择点回退扩大成未验证的全部历史行为。

18个原回想范围内没有opcode19自动存档，没有DisableSC，没有FA/FB/FC/FD；所有1C均为`GetMsgSkip`写flag999，没有改写127/130/140或number110。唯一CALL为LAYER_ORDER，仅有0x3F层序、0x05返回、FF，无正文。故原回想本身没有恢复数据操作的指令；没有凭空新增自动存档需求。本结论限精确18个回想区间，不涵盖章节其它部分。

旧AFTER文档把FB说成启用快照，已纠正：原注册表engine+1EA8=46BD60是opcodeFA；engine+1EAC=46BD80才是FB；FD位于+1EB4=46BEA0。FA设全局5E47F8=1并调用481750写engine+1A90；FB读取一字节布尔写engine+E0，非零归一为1，不改5E47F8。`fb-handler-oracle.py/.json`实际执行原46BD80与454E70，覆盖0/1/2/255。不能把FB当snapshot开关。FA/FB在此Scene路径均未出现，不为其添加通用实现。

FD仍按round103原46BEA0证据：清state17/string、仅capture存在时清scene+1C、不释放capture图。Scene只扩展已证明的REPLAY_EXE调用位置，不将所有来源FD默认为合法。

## 路由与验证层级

18段所有1940条0x33/34/35资源原回调求值：Chip2 396、Chip3 19、Chip4 9、Chip6 389、Chip7 397、Chip8 374、Chip9 356。`scene-graphic-routes.json`逐项保留脚本、PC、图层、资源和档案结果。

`scene_replay_launch_plan`验证ArcFileName、LegacyGame、四系统脚本和选中Rio1脚本SHA，返回原入口坐标；`original_eighteen_scene_dispatch_and_return_guards`独立执行MAINMENU控制段、REPLAY_EXE分派、18故事入口/出口双判断、EVRET冷分支及MAINMENU回Scene分支，并验证局部哨兵未被清零。该原资源控制流用例已在本机执行1/1通过（内部覆盖全部18条，约0.27秒）；它不执行图像/声音前导或正文，不能替代共享Runtime整段与Android验收。最新整段和设备结果须由实际测试报告另记。

## REPLAY_EXE 星号声音淡出

原REPLAY_EXE PC0x3A为`29 2A00 0000003F`、PC0x41为`1F 2A00 0000003F`。两者都是ASCII星号和f32 0.5秒，但原调用目标不同：29→45AEC0→4EC040对星号走全名字支，每个有效voice发4EF070(handle,500)，随后移除名字映射；voice=-1的映射也移除。活动音轨由既有淡出机制继续保留到完成。1F→459B50→4EB570以精确名字查询星号，仅真有名字为星号的槽才淡出/移除，通常不存在时无操作。不能把后者也当全部声音淡出。

`scene-audio-star-oracle.py/.json`实际执行4EC040与4EB570的原机器码，字符串容器、map迭代/擦除和设备调用为明确边界桩；分别验证四映射（3有效voice、1无voice）与空映射，不宣称真实设备声波已验收。`audio_stop.rs`只扩展这两个已证星号组合；其它regex、非法时间与Round119非默认双轨参数仍拒绝。使用原14字节连续指令的回归验证29全名Fade500与1F精确星号Fade500分派及两处Host拒绝不推进PC。`cargo test -p advhd-vm --test audio_stop` 4/4通过。


原确认类型的本轮补证：AdvHD_CN.exe注册机器码`0x5121E5..0x51223D`实际执行得到TITLE=1、ALBUM=2；原Config初始化映射到确认设置第2/3项（零起索引1/2）。四组原Lua设置组合证明flag127=true时只读取ALBUM确认开关，不能沿用TITLE的跳过确认设置。Android因此消费共享Rust解释的确认类型2，并使用`skip_confirm_2`；普通剧情保持类型1。

## CLAIRE_09 的异步马赛克

`CLAIRE_09@0x818A` 的原参数为 `19 00 00 00 00 C0 3F 00 00 00 00 00 00`：效果25、style0、主时间1.5秒、延迟0、mode0、空回调。效果25是既有Mosaic，原51B9B0与bltBasic P12的混合、格点双线性采样证据见`WS2_TRANSITION_PARAMETERS.md`；不能将其视为透明度淡出。

本机`scene-mosaic-mode-oracle.py/.json`执行原463B2A..463C62、4990A0、427EC0/427F10和515AF0，仅在分配器与事件派发边界设桩。mode0/2传给控制器的参数都为`25,0,1500,0,0,0`，44字节时钟初态一致，16+734+750 ticks后都产生事件6并释放时钟。差别是mode0没有等待注册，mode2登记一个事件6等待；两者都结束本次脚本分派。mode不进入效果绘制器，沿用原马赛克采样。

该段此前0x7FF0阻塞转场已完成；0x8174零时长65清捕获，0x8182重新捕获，0x8184清st10。0x8198..0x8201的45/09/09/47/48启动st01位置动画，0x8209创建1.5秒timer01，0x8217等待该计时器，下一正文位于0x825D。共享Runtime的异步Captured路径同时推进当前目标动画、马赛克时钟和命名计时器，不能改成65处同步等待。相位检查沿用现有已验证捕获条件；该区间没有活动转场再捕获或同时场景震动。Scene本身禁数据，不据此开放回想相位存档。

本次只在既有非parallel、场景呈现、style0、secondary0、空回调边界内放行Mosaic mode0。`transition_session`精确组合回归验证继续创建原timer01、主时钟中点0.5，以及消费转场事件不会代替计时器事件；该测试文件8/8通过。

## 连续回想的局部变量依赖

原程序保留低区，不能仅凭条件跳转读取110就推断新VM等价。本机`scene-local-def-use-audit.py/.json`对上述18个原Rio1区间构建完整前向控制流，条件分支两边均遍历，汇合处对已写集合取交集。检查09算术左值和间接右值、01数字/布尔比较及间接项、45图层属性写数值、46四值间接项、47四属性与duration/delay六项间接值、11计时器间接时长，以及GetMsgSkip写flag999。

18段所有读取中，仅出口守卫flag127和number110没有被本段写入支配；其余数值与flag999都在每条到达路径上先写后读。1236条45的图层均已在相应路径创建，未把缺图时不会写数值的情况误算为定义。所有名字和资源字符串没有`@key`或`<...>`替换依赖；3D/3E仅使用字面效果11和清效果容器，不读变量；唯一CALL仍为无正文、无变量操作的LAYER_ORDER。显式09仅写number5/6/10/11/12/13，0B没有低区写入，127/130/140和110在正文不改写。

因此，对于此处校验SHA的18个条目，从原Scene自然返回后继续选择另一条，或提前退出后重选，本段行为不依赖上一条遗留的低区值。新VM提供原选择号/回想标志与永久快照即可；这是逐条原参数与控制流证明的结果，不是新增“原回想清零”语义，也不推广到其它脚本或NMSSCN分支。
