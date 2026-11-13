# 活动E6正文边界存档与callback内E6（round110）

2026-11-14；基线c8dadf4。Android优先，仅LD index10 advhd-runtime-qa-20261111 / emulator-5574 / ro.serialno005e2fff，回想跳过。原商业程序、Lua、资源及重打包夹具不入库。

## 原版保存的实际范围

原EXE SHA256 f3826cfc878aec4fee75b624fd8b04245e5bd26b915f6ca78836dfa8ae9c59b1。原481000在4815F4保存根正文/调用帧，48160F检查host+F0；写LE u32存在标志，非空调用4557A0。实跑父检查点切片的有/无E6两组，根/子PC保持不变，没有保存时强制推进E6。

4557A0依次保存phase、force、split、end（4个LE u32），然后保存当前活动子正文PC、+0C未知标量、UTF16单位数及无终止符名字，再保存独立子调用帧。每帧保存返回PC、+1C未知标量、UTF16单位数和名字。当前子正文可能已经是外部callback，而非注册E6的原正文。455540读取E6标量，4E1150恢复子正文，483E70恢复帧。

隔离oracle实际执行五组写出（phase0/1/2/3和一个callback返回帧），输出42/42/48/48/70字节逐字节校验；前四组空调用栈再由原读处理器恢复，字段一致。非空调用栈只验证写出，未宣称完整roundtrip。内存流、资源构造、字符串读边界和分配有明确替身；样例是合成状态，非原GUI真实保存操作。原普通481BE0在5E47F8为0的路径直接调481000，非0路径拷贝缓存，触发含义仍未知。不能据此说原引擎只存正文边界。

证据留本机round110-save-e6-codec-oracle.py/json/log及round110-save-audit.md。首次Python编码名错误修正后成功，不属于原处理器失败。

## 本轮Runtime保存契约

接通活动E6根正文**已发布T边界**的自有格式保存：同一边界的J6轨迹、冻结画面和缩略图一起保留。用户在该正文显示数秒后保存，恢复目标仍是正文发布时刻；之后尚未纳入边界的时钟/动画不会假装已保存。此能力不是原版商业存档互通，也不是任意中间帧/音频游标完整快照。

共享Probe只有在parallel_active且非child dispatch的根T发布时声明root_checkpoint；其它重复可见通知不生成能力。native在同一T、S快照之后发送PS(wait id)，并检查J6能力和journal可用。PS只属于宿主能力事件，不改旧journal的visible或时钟token，quiet重放期间不呈现。目标T到达后重发PS，允许冷读后再次保存。

Android要求PS对应当前wait id、并行正文标志、非空journal及冻结图，才解除原来无条件的并行禁存；数据禁用、恢复中及callback检查仍保留。切换T/W/B等使旧边界失效时清PS，清会话也清PS；所有存档按钮、数据菜单、快捷入口使用同一条件。后续L false不生成新能力，但原来完整的T原子快照可继续保存，不能把现场新画面拼入旧journal。

## callback内E6原调度

E6仍是两个直接LE u32绝对split/end，起始child由结构next PC决定，无额外参数、间接变量或资源引用。沿用round109的context0/1等待归属与共享状态。原46BA70、471F1F..472233、471900、真实timer457380/text457860登记和call/return实跑三组完整生命周期：prefix timer加tail timer/root timer、tail text/root timer、tail timer/root text。

普通callback根保留旧caller一帧，child从空栈开始；prefix/tail执行后释放并回callback根。callback自己的root等待完成不会清原先的context0旧timer，旧timer完成后才允许原05返回caller。原码实验用显式事件完成，不冒充真实墙钟/完整原呈现；构造、资源与呈现边界替身见本机round110-e6-inside-callback-lifecycle-oracle.py/json。

VM把callback_frames与根PC/调用栈/根timer/text一起暂存，切child时分离、释放时恢复。只开放普通首批单帧callback、无现存E6、无旧text或PNA/effect等待、旧timer不接受提前输入的已验证范围。旧input timer、旧shake/effect、再嵌套E6及未知组合继续明确拒绝。callback首批直接05和未结束首批就切child仅设拒绝边界，没有声称已证实原行为。

补充原码父/child回调并存实验：父根保持callback PC16/栈深1，child再派nested callback并在独立栈深1等待；nested timer完成仍被旧child timer阻塞。child返回空栈、E6释放后父根栈与callback标志恢复，旧root timer仍控制父返回。原调度、call/return和timer队列实际执行，资源/解码为替身，child vector预留容量避开分配替身限制，没有声称真实PNA时钟覆盖。VM新增同类真实PNA注册/嵌套timer/释放前clone回归通过。仅原码和VM覆盖，Android尚未覆盖该额外组合；证据round110-e6-parent-child-callback-oracle.py/json/log。

## 真实资源构造测试

两夹具在隔离副本构造callback E6@0，child9、split36、end77，尾段Capture71。prefix timer0.3秒，tail timer0.4秒；callback root分别为0.6秒timer或14@77至T109；旧root timer8秒。原01分别要求flag950/951，只有prefix/tail能写入，避免未执行子流仍误过验收。timer return128/trap129；text return125/trap126。

CPU最终源码运行：Capture tick170，text callback T109 tick125；两类CO_01 T2278/T2323 tick501，T3301 tick578。这里每tick16ms，时钟与flag门控同时断言。原码和VM另覆盖child tail text；真实商业资源整合仅覆盖timer tail加callback root timer/text，不能合并宣称全组合完成。

原round109 immediate/timer子callback夹具复用，root T2278、child1265/split1322/end2220、flag950门控、后续T2323/3301；本轮用于活动root T的冻结保存和冷重放。

## 软件回归

最终工作区469通过、0失败、99默认忽略；fmt和workspace all-target Clippy通过。真实callback全套18通过。最终收紧旧input timer/旧shake边界后，VM PNA 29项及两真实E6夹具补验通过；子集不重复累加。ARM目标native Clippy另通过；Android测试与最终包证据见后续验收记录。

## 仍未开放

原商业存档完整编解码、非空E6原帧读取实跑、活动E6任意相位/音频游标快照、callback内E6叠旧正文或可点击timer、AUTOREMOVE并行、外正文取消、再嵌套E6、其它引擎版本和真机均不据本轮扩大声明。回想继续跳过。


## Android端到端验收

最终生产APK SHA256 b02ab55062a8a7d8bbffff6f8259f174d20244bf4ddb8a7d5694e034ee8cf857。专用模拟器新增9阶段、5次独立force-stop冷读全部通过：

- 原E6 child immediate/timer两路径，各prepare/cold。在根T2278发布约3秒后保存原发布边界；等待超过8秒期间不消费正文。冷读仍恢复该T精确冻结图，随后通过callback flag950门控到T2323/3301，一次点击只推进一页。
- callback内E6 root timer路径，prepare/cold_return；完成prefix/tail两flag门控和旧8秒timer，保存/冷读返回后的CO_01 T2278，再到2323/3301。
- callback内E6 root text路径，prepare/cold_callback/cold_return；在CALLBACK_TEST T109保存，冷读保持原E6根能力，点击后旧timer继续阻塞而非立即回源；随后返回CO_01 T2278，保存/冷读和后续两页通过。返回源T后旧PS能力清除。

Android逐项检查冻结全图hash、JPEG、完整J6、PS能力及输入次数；主代理另读取本机JSON和无损PNG，5对完整J6和1280×720 RGBA一致，其中3对活动E6根T能力一致。冷读不新增/重写存档。这里保存/恢复的是根T发布边界，不是保存按钮按下时的任意动画相位。证据round110-device-results.json、round110-independent-audit.json和round110-screens，原资源留本机。


旧档兼容另通过两份round109原J6 XML直接冷读（原窗口cold B、原E6 timer稳定T），未在新包重建或重存prepare。主代理独立比较原轮次PNG/JSON与本次恢复，2对完整J6/1280×720 RGBA一致，原窗口alpha状态一致；本机round110-independent-old-j6-audit.json。旧窗口测试的私有sidecar按原轮次完整PNG/trace重建，但存档XML逐字节取原件，未改变恢复目标。


原slot103开场及自动/快速各六次写入、仅保留最新五条完整记录的回归也通过，其它存档不变。本轮总计13次instrumentation（新增9、原J6直接冷读2、slot103和轮转各1），其中7次冷读；测试没有通过重新保存旧档掩盖轨迹变化。


## 验收后恢复

原设置/存档XML逐字节恢复，私有files恢复原空状态，测试包及本轮夹具、设备端证据副本移除；原cache/proc_auxv内容保持一致并从备份恢复核对。原18个资源包SHA256、名称/大小/日期/权限及资源指纹不变，13份原截图和原外部文件不变。私有目录和prefs修改时间因测试恢复变化，不宣称其元数据完全未动。/data/local/tmp无本轮残留，保留b02a最终APK，Neko未触碰。本机round110-final-cleanup.json、round110-cache-restore.json与round110原始备份可审计。
