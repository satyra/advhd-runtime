# 窗口、转场、震动交叉等待与自动存档恢复（round107）

基线bd76468，Android优先；仅AdvHD专用LD index10 advhd-runtime-qa-20261111 / emulator-5574 / ro.serialno005e2fff。原资源与商业程序留本机，回想跳过。本轮分别记录原处理器证据、Rust能力与设备冷恢复，不能互相替代。

## 原处理器调查

原0x16为458C30→47B240→Lua window，并非直接51FFF0登记；0x65为463A00，转场等待type6/%Transition%；0x67为463FF0，震动等待type14/%Quake%。471900调度先查520500就绪callback，再查5204C0普通阻塞；进入callback后471A25直接开始执行。本机round107-callback-effects-oracle为16组、window-oracle为8组、effects-native-clock为2组，oracle-audit共26组断言通过。真实515AF0发出type6/%Transition%及type14/%Quake%，交520600仅清匹配登记，旧正文仍阻回调返回；正文完成后才恢复caller。67直接使用原处理器写出的clock；65场景应用4990A0为替身，另以原427EC0/427F10构造同300ms控制器验证自然时钟，不能称原完整渲染验证。

原窗口16[0,0]返回yield，旧正文保留；16[0,1]可在同batch直接return，旧正文同样不丢失。Lua执行、UI effect查询与其真实时钟仍为受控边界，不由此开放任意窗口演出时长。初次震动事件key误写%Shake%的失败log独立保留，原真实key为%Quake%。EXE SHA256 f3826cfc878aec4fee75b624fd8b04245e5bd26b915f6ca78836dfa8ae9c59b1。

额外原shake-singleton-overwrite反例：旧1秒震动被回调新0.3秒震动覆盖，原时钟仅发一次完成，只清最早登记，新登记遗留且不能返回。实现保留同类等待覆盖拒绝，不生成第二个假完成事件。

真实资源构造参数：67固定25字节操作数，kind3/stage2、LE i16 repeats0、LE f32 seconds6、values[24,24,0,0]、wait_mode2；64模式0准备截图，65为LE i16 effect5、style0、primary6秒、secondary0、mode2、空NUL资源；16为两个u8[0,0]或[0,1]。这些参数没有间接数值掩码，资源仍按原层/脚本来源解析。完整构造字段与原证据实验参数分别记录，不混称相同二进制输入。

## 自动marker恢复契约

现有非正文输入后0x19档缺少明确的journal终点。新会话J5追加A:{script}:{pc}:{ordinal}:{enabled}终点，位于既有auto/skip决定之后；J1–J4完全不追加A并保留旧能力。恢复核对脚本/PC/ordinal，解除quiet后发B(save=false)及O，直接继续后续正文，不注入advance，不重复写201。

B消息尾字段原子携带marker所需轨迹及requireReplay，Android先应用该B帧，再在同一UI回调绑定checkpointImage/marker身份并保存201；保留旧五字段B解析。普通手动档必须marker身份为空，避免A已发布但下一T未发布时，把A日志错误存成marker0普通档。最终APK设备测试已验证A间隙手动88拒存、随后T相同槽允许，以及冷读无重复自动写。

## 验收与边界

最终包验收按下文逐项记录。未知参数与未验证组合仍明确拒绝，不静默跳过；不将构造场景当作商业原剧情自然出现的证明。


## 调度集成

旧转场/震动允许callback首批进入；遇到已验证的yield边界后旧等待重新参与阻塞。step类handler使用相同dispatch gate，但输入取消、同类重启等保护不因callback入口绕过。窗口[0,0]同步应用不伪造“先忙再完成”的效果时钟；未知窗口演出仍不扩大支持。

Probe把有callback的转场/震动等待并入共同tick，推进PNA/属性动画/timer与相应完成事件。64/16应用完成恢复旧T时重新发布parallel_text_wait，修复旧正文等待恢复到VM但未通知宿主的遗漏；无用户输入不消费旧正文。公共wait显式以active/finished shake触发Motion，并应用实际draw_frame变换及结束无变换终帧，避免没有其他动画时只推进时钟不呈现。CPU首次失败v1–v3保留于本机，不计为通过。


## 最终构造场景与软件回归

六类：old-shake、old-transition、new-shake、new-transition、window、window-no-yield。旧两类在6秒effect等待期间由2秒源PNA进入callback；新两类由旧正文进入回调后启动effect。窗口分别16 00 00与16 00 01，后者同batch继续启动PNA；CPU到callback正文分别535/500 tick，yield差异保留。随后均使用可输入PNA等待，以发布可保存的B边界，再到callback正文和原CO_01；不凭空新增可输入的effect等待。

旧两类B29/T53→CO_01 T2278；new-shake B55/T79→T2323；new-transition B70/T94→T2323；两种window B32/T56→T2323。源旧T为2278，返回后单击分别进入2323或3301。旧effect仍active时的输入取消继续拒绝，设备旧两类仅natural；新四类的effect已结束后分别验证early与natural。

新转场capture后用已验证46 SET将st02位置移80像素，避免捕获/目标相同而只能证明时钟。progress0.45866665时capture与target差495699像素，middle与capture差216798、middle与target差278901；三图确实不同。原无差夹具的早期诊断记录不作视觉通过。CrossWait运动取完整1280×720画面，避免位移后的窄ROI假阴性；冻结边界图仍须不变。

最终workspace460通过/0失败/96默认ignored，fmt及all-target Clippy通过。实际启用的真实callback套件15项全部通过（包含六类cross与pure shake+timer终帧专项）；新增VM交叉5项和native30项属于工作区子集，不重复相加。首次旧窗口全族拒绝测试失败，改为已确认close正向与仍未确认open参数拒绝，旧保护并未删除。日志round107-workspace-complete.log、round107-clippy-complete.log、round107-real-callback-all-final.log、round107-cross-unit-final.log。

最终验收APK SHA256 6009f2040f994ba0442462f1715acee743b776901e75df5036a494ece1d3fa7c；round107-build-complete.log、round107-test-ready.log。先前b1aa marker诊断不混作最终APK通过结果，设备完整范围见下述结果。

## 设备计时断言修正

前43阶段通过后，window-no-yield自然prepare曾在4574ms触发“B后至少5秒”断言。J5证据表明源T至B已经推进3280ms，源PNA于2000ms触发callback，新的6秒PNA在B前已运行1280ms，剩余4720ms；B不是动画启动时刻。仅修改测试为核对源T至callback T精确8000ms、图片输入计数为0和30秒活性上限，不降低播放时长要求。失败现场没有记录截图测量偏移的具体值，不补造该值。原43阶段和失败记录独立保留，主APK没有变化，仅重建测试APK重跑该路径五阶段。

## 已确认的恢复兼容性

最终6009包的MarkerJournal prepare/cold通过：实际19产生A:CO_01:2279:1:true，冻结全帧、JPEG及完整J5一致，继续T2307后单击到T3301，无重复自动存档。普通自然动画marker prepare/cold也通过：手动88和自动201保持空journal，冷读后不重复写档。旧round99 repeat0/1的J4原XML直接冷读通过，没有先重存转换；源SHA256分别为5100dd9e5e4c08d9c63f7368533746ce6dc0fcd1c34120d3eb17b2e315e7bbf9及0296c2fe30b0cd3e247a3abf258c29d4529d3ae23897c68a155e9aa98dd19198。

## 明确未开放

任意Lua窗口动画与时钟、parallel交叉、同类活动effect覆盖、旧effect仍活动时的输入取消、capture非零模式、未确认的PNA参数及其他引擎版本仍不扩大。当前恢复重建发布边界，不是保存停留后的任意瞬间动画相位/音频游标，不是商业原版存档格式。本轮不重复四篇后日谈1453页全程，也不声明所有主线、影片或真机性能完成；回想继续跳过。

## 最终交叉等待设备结果

六类十条路径48阶段全部通过，其中38次外部force-stop冷读；旧shake/transition各natural四阶段，新shake/transition及两种window各early/natural五阶段。逐项检查冻结全帧、JPEG、J5完整轨迹、等待身份、输入次数、返回原CO_01及随后单击一页。提前解除PNA等待后动画继续，冻结存档帧不跟随活动画面漂移。既有callback J5代表九阶段全部通过（text early五、naked natural四）。最终五阶段使用修正计时断言的测试APK，前43阶段没有改动生产包或通过标准。

主代理独立读取48阶段日志，并将38对冷读前后J5逐字节比较、1280×720 RGBA逐像素比较，全部一致；证据为本机round107-independent-cross-audit.json。上次失败的4张PNG和JSON保留在failed-timing子目录，不参加最终配对。另目视检查专用Android新震动路径冷读B55截图，实际呈现PNA画面与动画等待入口。

安娜代表冷读首次在目标正文已发布、恢复完成事件尚未处理时触发测试断言“Cold restore target pending”。AfterScenario仅补充在UI线程观察restorePc为空且restoringJournal为false的有界等待，仍保留失败断言和120秒超时；生产包未改，初次日志/XML保留为before-ready-wait证据。

最终代表回归：安娜后日谈14页及真实语音播放位置推进、槽90外部force-stop冷读及重新进入原首正文通过；修正测试同步后anna_cold重跑成功。原开场槽103中文摘要/PC通过；自动及快速存档各六次写入均只保留最近五份，其他档不变。

## 最终清理与提交范围

round107-android-qa-summary.json合计67个最终有效instrumentation阶段（48交叉、2自动marker、2自然marker、2旧J4、9既有callback、2安娜、1开场、1轮转），38冷读为交叉子集，不重复相加。round107-final-cleanup.json核对两prefs逐字节恢复，SHA分别dc3d4a375ac9eb2ae7a7e41688bc3b0cb0d90d60154c2093e5185321c2de436b及ff56725254bc349db01f1c659a0a155253308e0d63f278fcda9a0f9d94797a8f；私有files为空，测试包与本轮设备产物已移除，18原包SHA及名称/大小/日期/权限不变，13原截图不变，原缓存172d74dc2852cec6365fe9d0c2e473bfd6a02df166032e8b169b9303832c49e3不变。回读安装包SHA为上述6009完整值，Neko未触碰。仅代码、测试和开发文档入Git；原资源、商业程序、日志/XML/截图均留本机analysis。
