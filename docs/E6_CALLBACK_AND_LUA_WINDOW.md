# E6子流回调与原Lua窗口时钟（round109）

基线7fa6e6a。仅AdvHD独立模拟器LD index10 advhd-runtime-qa-20261111 / emulator-5574 / ro.serialno005e2fff；Android优先，回想跳过。原资源、商业EXE/Lua和本机证据不入Git。本文分别记录原码隔离实验、Rust实现、构造资源与设备验收，不互相替代。

## E6原调度与接入范围

E6处理器46BA70，两个直接LE u32绝对PC：split/end；没有隐含第三操作数、资源引用或间接变量。独立子正文和子调用栈，共享寄存器/场景，按context0/1筛等待。沿用WS2_PARALLEL_PARAMETERS规格。本轮实际执行471F1F..472233、471900、call/return、vector保存与真实457380/457860 timer/text登记；分配、资源及呈现边界仍有替身。

子流已被调度后，ready callback优先于普通等待和帧门控；同批return返回子游标并可越过旧等待继续当前批次。callback yield时原E6保存外部callback正文及子调用栈，主PC/栈不变。子新timer完成不清旧child timer，全部相关子等待完成后才恢复return。phase阈值只比较活动PC数值，不比较正文身份；外部callback PC恰好碰到split/end也按原数值分支。

主等待提前结束时，原码把当前活动callback正文PC设为split而不是恢复注册正文。实现取消前核对该正文split/end边界，不满足则在任何删除/改PC前明确报错。没有把无法解释的原行为“修正”为另一条剧情。仅开放已选定child批次的普通callback；AUTOREMOVE及callback内部新建E6仍拒绝。后者本轮只证明原创建和首批跳转，完整生命周期未知。

证据：本机round109-e6-callback-stack-oracle、callback-waits-oracle、inside-callback-oracle的py/json。VM新增三类集成验证（timer、text、取消前原子诊断）与数值边界验证。Probe在观察旧batch后才选择child并派callback，统一推进PNA时钟；修复有主正文或callback时E6缺少宿主节拍的问题。

## E6真实资源构造与执行证明

两夹具E6 split1322/end2220、child1265；tail原01条件门控1322检查callback唯一写入的临时flag950，成功才Capture@1338，失败走trap1351。flag低于永久旗标区，原程序在隔离重打包副本执行，未改玩家资源。Immediate callback写flag@0/return@4；Timer在此基础上create@4、wait@17、return@27，时长0.3f32原位3E99999A。

CPU验证主T2278→T2323→T3301。Capture严格相对rootT在Immediate tick125、Timer tick250（16ms）；前者原同批return先执行尾段而旧child4秒等待仍存在，后者yield受旧child timer阻塞。T2323 tick401，T3301 tick478。不是仅由最后页到达推测callback已执行。最初夹具误用09无操作数造成解码失败，改为已确认64；之后Capture缺少节拍暴露真实宿主调度缺口，修复后带门控/时间证据重新通过，旧失败日志保留。

活动E6的主正文尚不宣称可存档。设备测试等待子流完成后在稳定T2323保存，再冷读并单击3301。

## 原Lua窗口调用与真实时钟

原EXE SHA256 f3826cfc878aec4fee75b624fd8b04245e5bd26b915f6ca78836dfa8ae9c59b1；LegacyGame.lua SHA256 9bbe3bc337e2f403787a4b674b121386e7780805da20f500ede54af400ed54ba。实际执行原root15.51/open和15.52/close，生成分层计划；不是把Lua改写成固定200ms动画。支持原正常窗口window_id0/move0，其它布局明确拒绝。

16有两个u8：普通show/close和callback bool；第二字节0结束batch，非0不结束。47B240同状态调用不重启动画。初始closed由PE状态/原Menu初始化及reset路径核对。默认开/关都只对Msg01、MsgMenu01、Txt01设置WndDisp线性opacity；开从0到1，关从1到0，反向切换按原初值重建。姓名是立即隐藏，不是第四条alpha轨道；MsgFace只取消旧effect，关闭不淡出。打开EndJob恢复三层及MsgFace颜色到1，关闭EndJob为空。

通常duration=200*rate；立即参数或MSGSKIP选原LUA_SKIPSPEED_NONE=1e-6，原桥转换为整数0。原clock仍max1，故200ms在16ms更新下13tick完成，0ms也要首个tick，不能同步伪造完成。保留f32增量累加，关闭终值位模式33000000，非人为吸附0；打开EndJob按原Lua恢复1。原Lua8组、独立select/window查询的30组前置检查、原clock4组及隐式open/同状态实验留本机round109-window-*。

4715D0不是全局窗口锁：0F/19先select再window，14/15查window并在closed时隐式open后重试，1D无条件查window；1A/1B/FA及28/81只在窗口open时查window（其它已有前置条件不据此跳过）；05/16/65/E6不因WndDisp阻塞。47B850是窗口effect，47B9D0是选择effect，不能混用。本轮仅添加已确认窗口部分。

共享Rust执行原Lua并推进独立controller，16同步应用/封批后动画可继续，只有上述指令等待效果。Android接收WF的open/active/close_name及五层alpha，显示原框/菜单/正文；框透明度乘用户设置，不在Kotlin猜原参数。重启/换档清理alpha及菜单enabled，避免新窗口关闭状态污染旧档。

## J6恢复契约

新会话J6启用窗口WF轨迹和E6新增时钟能力；J1–J5保留旧窗口同步路径及旧parallel节拍/PNA行为，不改写旧身份。窗口事件记录每层float位模式、open/active/name状态；冷重放先在Rust重建状态，quiet期间不呈现WF，到目标发布前推送最终窗口状态。冻结背景像素与实际窗口View状态分别核对，不把背景hash当作完整UI像素证据。

## 软件验证与诊断

工作区466通过/0失败/98默认忽略，fmt及all-target Clippy通过。Windows本机缺gcc/dlltool，无法运行完整lua-menu特性测试，因此交叉构建ARM测试并在专用设备执行。首轮ARM普通3项通过；真实Lua测试首次错误预期Name01轨道而失败，原计划实际输出正确三层，修正测试与报告；首次失败保留在会话执行记录，独立日志被成功复跑覆盖，未另行保留文件。设备最终结果及最终APK另记下文。

## 保留边界

callback内启动E6、AUTOREMOVE并行、外正文取消（即使边界存在也未开放完整取消语义）、活动并行任意瞬间存档、其它窗口布局/移动效果、其它引擎版本及真机表现仍不扩大声明。窗口已执行原即时/skip分支取证，但宿主跳过/演出设置的所有组合不据此视为全量覆盖。原商业存档格式、音频游标与任意相位完整快照仍未接入，回想继续跳过。

最终软件回归：完整真实callback套件17项通过（新增一项含两E6夹具），ARM特性Clippy通过；最终ARM窗口普通3项及真实原资源1项通过，覆盖8组原Lua组合。子集不重复计入工作区466。原Name轨道错误断言的独立日志已被成功复跑覆盖；初始9c候选设备记录独立归档，不充当最终包验收。最终包fba610f1ddda552374c298a0929224d1eb3f6b9e0004f55d3dd0649f2b513886用于下述设备验收。

## Android交叉验收与旧档回归

最终包在专用模拟器执行normal close及immediate/no-yield close各prepare、cold B、cold T、cold return，共8阶段/6次外部force-stop冷读。检查关闭中间帧、原三层alpha、Name立即隐藏、窗口重新打开、旧正文不被吞掉及返回后点击只前进一页；每次冷读分别核对冻结图、JPEG、精确J6以及五层实际View alpha和open/active状态。

旧round107 J5窗口原XML直接冷读通过，主代理另比对原prepare和本次cold的精确J5及1280×720完整RGBA一致。旧J5自动marker原XML冷读通过，随后T2307→T3301；该旧证据仅有JPEG/轨迹，没有完整冻结图，不据此宣称全帧比较。未修改的原slot103开场通过；自动/快速各写六次后仅保留最新五条完整记录，其它存档不变。

E6首轮设备测试误等callbackCheckpointBlocked=true而超时；实际活动E6由parallelTextDisplayed和禁用saveButton保护。修正测试为核对这两个真实状态，并分别记录callback标志；没有修改生产代码或删除callback flag950门控、8秒不点击保持、稳定保存及下一页检查。首次失败日志/截图独立保留为round109-e6-first-failed-*。

E6 immediate/timer两路径共4阶段/2次外部force-stop冷读通过：根T2278不点击保持超过8秒、callback唯一写flag950通过原01门控、在稳定T2323保存、冷读后单击T3301。活动E6根T明确验证parallelTextDisplayed=true且存档按钮禁用，不把该状态列为可保存。CPU精确tick与Android真实呈现验收分开记录。

本轮新增合计12阶段/8次冷读；主代理独立读取JSON及PNG，8对J6完整轨迹与1280×720 RGBA一致，6对窗口open/active/alpha位模式及实际View alpha一致。证据为本机round109-device-results.json、round109-independent-audit.json和round109-screens；旧J5的独立复核为round109-independent-old-j5-audit.json。最终生产APK始终为fba6；E6状态断言修正仅重建测试APK（3d6ddad0a2c82c934f849a06e0c02e89769d091e5ae57dfd5a253e93547f28d2）。


## 验收后恢复

2026-11-14完成清理：原设置/存档两个XML逐字节恢复；私有files恢复原空目录；测试夹具、外部测试证据副本和test包移除，证据留在本机analysis目录。原18个资源包的SHA256、名称/大小/时间/权限和原资源指纹保持一致，原外部文件不变。cache/code_cache只有原proc_auxv且SHA相同，无本轮新增缓存；/data/local/tmp无本轮临时ELF或夹具残留。保留已验收fba6 APK，未操作Neko。详见本机round109-precleanup-state.json和round109-final-cleanup.json。
