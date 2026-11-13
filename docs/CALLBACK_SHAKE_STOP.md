# 回调停止震动与等待恢复（round108）

基线01f4c20；仅受测AdvHD 1.9.9.10样本，Android优先，回想跳过。生产改动限于共享VM的callback指令白名单及参数限制，Android继续消费已解释的事件，不新增游戏专用指令解释。

## 原处理器证据

原EXE SHA256 f3826cfc878aec4fee75b624fd8b04245e5bd26b915f6ca78836dfa8ae9c59b1。68处理器464290，通过454E70读取一个直接u8；总指令2字节，无间接变量、资源、字符串、默认参数或callback字段。自然原样本CO_07@0x36C8和ANNA_1_06@0x129F0均为68 00。

活动震动时，00只将scene+80剩余重复清零，保留scene+84活动状态和当前周期进度；非零只清活动状态，不清重复字段。非活动时不写状态。处理器返回0，不封批、不新增等待或完成事件。515AF0→428830在当前周期自然结束后经43F910发type14/%Quake%，520600仅移除匹配等待。不能把“已不活动”当成真实完成事件。

本机round108-callback-stop-shake-oracle.py/json为12组：67 mode1/repeat2，68值00/01/FF，旧正文有无，直接return或先yield。round108-callback-stop-shake-modes-oracle.py/json为8组：67 mode0/2/repeat2，68=00，旧正文有无，直接return或先yield。20组带断言全部通过。mode1登记type14/field64=0，mode2为field64=1；mode0无登记但自然完成仍发事件。mode1/2负repeat被原464123→4F5680诊断，不构造无限阻塞震动。

callback 68→05同批返回caller并继续，其旧登记仍保留；68→yield→05则重新受旧等待阻塞，震动完成不能消费旧正文。非零停止后原时钟不发type14，旧Quake登记遗留，因此本轮callback明确拒绝非零，不伪造完成解除。

原场景、67/68、调度/call/return、时钟及登记匹配实际执行；参数解析向量、资源/字符串/分配与正文渲染沿用受控替身。不是完整Win32渲染或OS输入验证。

## 实现与测试契约

callback仅开放操作数[0]，其它值在修改PC和状态前报UnsupportedCallbackInstruction。复用原有SceneShake，不增加独立Android语义，不改变非callback原路径。三个新增VM测试覆盖repeat2缩短为当前周期、40/100ms停止后仍需60ms、立即不清等待、不封批/同批return、yield后旧等待阻塞、单次自然完成与旧正文保留、无活动状态和非零原子拒绝。

两类合法原资源构造：旧67 kind3/stage2/repeat2/seconds6/values[24,24,0,0]，分别mode2等待与mode0加旧正文；root PNA2秒后callback执行68 00，再启动空callback PNA mode2 6秒。参数均按既有原解析布局保留，构造记录不冒充原剧情自然出现。B31→callback T55→原CO_01，旧mode2返回T2278/下一页2323；旧正文路径先T2278，返回T2323/下一页3301。CPU两类均精确500个16ms tick到回调正文（2秒+6秒），不等待原来的三轮震动；无输入不消费旧正文。

新夹具和原资源均留本机round108-old-shake-stop-*及round108-shake-stop-text-*。Android复用CrossWaitScenario的完整J5、冻结帧/JPEG、输入次数、后续单击断言；新kind仅natural，旧effect仍活动时提前输入不在本次开放范围。

## 构建及软件回归

工作区463通过/0失败/97默认忽略；完整真实资源callback套件16通过（新增测试含两夹具），VM子集不重复相加。Clippy首次指出新增测试可用直接模式匹配，修正后all-target Clippy通过；fmt通过。日志round108-workspace.log、round108-real-callback-all.log、round108-clippy-final.log。

最终验收APK SHA256 b90c498f7a81a041c57045500f33a44c096bf294a97eb74ea457d0867341b693。新夹具设备验收结果见下文。

## 保留限制

callback非零68、活动effect提前输入取消、同类effect覆盖仍明确拒绝。E6并行区段的双游标/调用帧/等待context归属与真实Lua窗口效果时钟仍待原码实验，不因本次开放。存档仍恢复发布边界而非任意时刻完整音画相位；不扩大其他AdvHD版本、所有主线或真机性能声明。

## Android 新路径验收

唯一设备LD index10 advhd-runtime-qa-20261111 / emulator-5574 / ro.serialno005e2fff。两条natural路径共9阶段、7次外部force-stop冷读通过。主代理独立重跑审计，7对完整J5逐字节、1280×720 RGBA逐像素一致，JPEG及输入/回调返回/后续页由设备断言核对；同时目视确认冷读B31的实际PNA画面和等待入口。没有把旧effect活动时的提前点击标为支持。证据round108-cross-results.json、round108-independent-cross-audit.json与round108-cross-screens。

## 旧J5直接冷读

上一版round107的new-shake early B档与自动marker201原XML直接读入新包，未先在新版重存，两项通过。cross复用上一版冻结帧hash/PNG、完整轨迹与JPEG；marker原证据仅留XML没有独立完整帧，因此新增明确legacy_cold测试阶段，只比较原JPEG和完整J5，并检查身份、无重复自动写档、下一正文T2307及单击T3301，不宣称旧marker逐像素一致。默认prepare/cold仍保留原full-frame检查强度。日志round108-direct-old-results.json及对应instrumentation/device日志。

## 回归与清理

原slot103的中文摘要与PC通过；自动/快速各六次保存均保留最新五条完整记录且其它档不变。共13个设备阶段（新9、旧J5直读2、开场1、轮转1），其中7次新路径冷读以及2次旧版本直接冷读，不与父项重复累加。round108-android-qa-summary.json记录完整范围。

round108-final-cleanup.json确认两prefs原字节恢复，SHA为dc3d4a375ac9eb2ae7a7e41688bc3b0cb0d90d60154c2093e5185321c2de436b及ff56725254bc349db01f1c659a0a155253308e0d63f278fcda9a0f9d94797a8f；私有files为空，测试包/夹具和本轮设备截图输出已移除，18资源完整SHA/名称/大小/时间/权限与13原截图不变，指纹缓存172d74dc2852cec6365fe9d0c2e473bfd6a02df166032e8b169b9303832c49e3保留。cache/proc_auxv原字节及空code_cache另由round108-cache-restore.json核对。最终回读主APK SHA为上述b90c完整值，Neko未触碰。只提交代码、测试、文档，原资源和本地证据不入Git。
