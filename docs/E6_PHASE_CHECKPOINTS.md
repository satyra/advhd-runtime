# 活动 E6 中间相位检查点（round111）

2026-11-14；基线 c766edd。本文记录原处理器证据、Runtime 自有 J7 契约及实际回归范围。原商业程序、资源、Lua 和重打包夹具留在本机，不入库。

## 原处理器保存的内容

目标 EXE SHA256 为 f3826cfc878aec4fee75b624fd8b04245e5bd26b915f6ca78836dfa8ae9c59b1。此前原 4815F4..481640 父检查点切片已实跑根正文/调用帧及 host+F0 活动 E6 分支；保存后根/子 PC 不变，没有运行 E6 调度器强制完成子流。普通保存 481BE0 在全局 5E47F8 为零时直接调用 481000，另一分支拷贝缓存；缓存选择的完整 GUI 触发条件仍未知。

原 4557A0 保存四个 LE u32：phase、force、split、end。对应内存 record+0/+4/+C/+8，序列化先 split 后 end。随后保存当前活动子正文 PC、正文+0C 未知标量、UTF16 单位数及无终止符名字，再保存独立子调用栈。每帧保存返回 PC、帧+1C 未知标量、UTF16 单位数和名字；当前活动正文可以是 callback。

本轮原 455540、4E1150、483E70 和 487F10 实际恢复非空子帧：phase0/1 各一帧，phase2/3 各两帧，70/70/92/92 字节全部消费，所有字段及帧顺序一致。合成 phase0 callback 记录用于 codec 覆盖，未声称它是调度自然可达状态。流、字符串读、资源路由/正文构造和继承分配/字符串操作为显式替身。原 round109 分配替身 487C90 的返回清栈修正为 ret4 后新增长路径通过；这是 oracle 环境修正。

原 timer codec 4F68E0/4F6890 保存/读取三个 LE u32：running、duration、elapsed，位于 timer 池节点+20/+24/+28。原父保存 481673→4F7170→4F68E0 的链路属于反汇编证据；本轮实际执行标量 codec，未冒充整个父函数实跑。elapsed0/375/999、duration1000 三组往返通过。独立双池实跑原 4F6E90：从已过375ms恢复后推进124、500、1ms，依次为499、999、1000，最后才删除节点并恰好发一次完成事件；剩余等待625ms得到验证。事件投递43F910为记录 sink。

PNA 共用 clock 的原 428940/4289D0 保存/读取七个 LE u32：+0 剩余 loop、+4 running、+8 elapsed、+C duration、+10 已开始标志、+14 delay、+18 delay elapsed。三组覆盖非loop中途、loop中途及delay中途，28字节往返一致；随后原428830推进16/16/16/300/1000ms，恢复前后逐步一致，覆盖delay结束、loop边界和非loop结束。原 PNA manager 4D2B81/4D14D9 对对象+30调用这对codec；manager另保存其它标量与vector，不能把七个clock字段当成完整PNA快照。

clock+1C 首tick guard不保存。原428830会在该guard为零时按全局阈值限制首次delta；本轮首次16ms未触发差异。大首次delta、其它全局时钟设置、完整对象呈现和音频游标精度仍未知。

原520BB0/51FE90与520C00实际往返一个192字节等待队列：context0旧timer、context1 timer及context1 ready callback的顺序、归属、名字、callback、动画名、ready状态一致。队列字段中+4/+58/+5C保留原值，未扩大解释。该实跑与此前交叉等待调度证据相互支持，但不是一次完整原GUI存读档。

本机证据：round111-save-audit.md，round111-save-e6-codec-oracle、round111-save-clock-oracle、round111-save-timer-remaining-oracle、round111-save-waits-oracle 的 py/json/log。

## J7 自有检查点契约

新会话使用 J7；在已发布且具有活动 E6 根正文能力的 T 上，保存请求由 native 接收，在随后一个可采样的调度循环边界获取完整场景图像和 journal。目标是该逻辑边界，不是点击手势的精确墙钟时刻。保存菜单暂停 native 时，请求允许前进到下一个逻辑边界；不能声称暂停菜单内绝无逻辑步进。

Probe 仅显式启用 phase_checkpoint_enabled 时发布 ParallelPhase。根身份源于实际根 T 发布，后续事件沿用同一 wait.id；正文输入消费或新边界清掉旧根。活动 host transition composition 或 shake transform 时，can_checkpoint=false，native拒绝该次请求。此范围不等于所有音画对象的任意时刻完整快照，也不开放尚未验证的 opcode/参数组合。

journal 为每个调度 phase 记录 phase-save:id:ordinal 决策；真值后增加 P:script:rootPC:id:ordinal 端点。旧保存决策在后续重放时也会消费，因此多次保存不会改变后续事件身份。渲染、journal 和端点必须属于同一个采样；Android 由 PF 响应写入请求槽位，不将旧根 T 图片拼入新相位 journal。pending 请求期间的正文点击延后到响应后处理。

冷读按原资源指纹、分支、输入和时钟轨迹 quiet 重放到目标 P；到达前不展示中间 T/PF，目标发布缓存根 T、当前目标图像及 PF，再结束恢复。保存后原等待继续按剩余时间推进，不能重开 duration，也不能直接把 child 跑到 end。音频由现有恢复路径处理，不宣称准确音频播放游标或原商业存档互通。

## 旧版本契约

J1–J6 保持原版本号和旧事件身份。读取旧 journal 时 phase_checkpoint_enabled=false，不插入 phase-save/P。J7允许P作为终点；J1–J6拒绝P终点。J6的活动E6存档仍恢复原已发布根T边界，不能在升级后被解释为保存手势时的中间相位。旧档恢复后的同根保存仍遵循该旧版本契约。

## 真实资源夹具及 CPU 验证

新增 ParallelPhaseTimer 直接复用此前 ParallelCallbackTimer 固定patch布局，只改两个同长度direct f32：CO_01的ec timer4.0→8.0；CALLBACK_TEST的nested timer0.3→3.0。两个封包长度不变，逐字节比较仅对应两个float变化。所有PC保留。

CO_01 E6@1256，直接LEu32 split1322/end2220，child结构起点1265。PNA52@1265保持layer st02、animation st02_ANIME、duration2.0、repeat0、delay0.0、mode2、callback CALLBACK_TEST。timer11@1307创建ec8秒，12@1316等待；原01@1322检查flag950==1.0，false target1351、未知u32保留0；64@1338执行tailCapture，随后06跳2220。根T2278，后续T2323/3301。

CALLBACK_TEST 0B@0写临时flag950；11@4创建nested3秒；12@17等待；05@27返回。只由callback写flag，避免子流未执行仍误过验证。

CPU每tick16ms：根T2278 tick0，PNA callback对应L false tick125，tailCapture严格tick500。nested完成阈值tick313由参数与时钟推导；当前Probe不提供timer完成事件，未将它写成直接观测。tick313仍未tail，旧ec8秒继续约束返回。输入阈值为tick625（10秒），实际下一次host poll与T2323在tick626，T3301 tick703。

真实1280×720渲染在512ms和1200ms的FNV1a64为6e148429b600aa96/e1acd37472a48605，完整像素vector不等断言通过。全部phase id保持首次根wait.id0且can_checkpoint=true；tick125..<313有191次phase观察，313..<500有187次；新T2323后无旧phase。观察次数含同tick多个调度点，不当作独立帧数。

相关三个ignored CPU测试通过，补充id/能力断言后的新phase测试再次通过。证据见本机round111-real-phase-cpu.log与round111-real-phase-fixture-audit.md。以上不是Android冷读验收。

导出目录D:/codex/analysis/round111-e6-fixtures：round111-e6-phase-timer-opening.arc SHA256 f6964841f0a5e17eee134ea501beaaf34e295dafe4cdfb020e6d2f8f2a49d04c；calls.arc SHA256 05d8e3862c85f0061ac90da2584ff4ffc016b1bf519a02064beabd3d170558c5。商业夹具不入库。

## Android相位验收

最终APK SHA256 476691ac14a59db6c8d5ef1915037eea2aa32829f16f9def1b8c337ef1195cf1。仅LD index10 advhd-runtime-qa-20261111 / emulator-5574 / ro.serialno005e2fff。prepare和cold_a/b/c/d共5阶段、4次外部force-stop冷读通过；候选9ee的同类结果独立归档，不计作最终包验收。

最终实际保存相位相对于根T分别为592、3712、6208、9424ms。第一点PNA仍在播放；第二点在原P4保存页暂停内提交请求，处于nested计时等待；第三点nested时长已过但旧ec等待仍未完；第四点旧等待完成后保存请求和正文点击同轮提交，响应后只消费一次输入。保存页异步完成后刷新槽位内容。相位采样在下一共享调度边界，不承诺按钮手势的精确墙钟时刻。

Android核对各P终点精确J7、1280×720冻结RGBA、JPEG缩略图、剩余等待和后续CO_01 T2323/3301；冷读不重复写入前序保存槽，也不重复输入。主代理独立读取JSON和无损PNG，4对完整J7及RGBA逐像素相同，elapsed逐项一致，592ms图像与3712ms图像确实不同。后两点图像虽相同，等待阶段和journal不同，不能仅凭图像hash验证状态。对应round111-independent-audit.json及round111-screens。

本轮未额外进行“P冷读后再保存新P、再次冷读”的完整设备循环；历史多个P决策在后续P冷读时均被重放且不重复写槽，native也有多P端点回归，但两类证据不混称。

## 软件回归与修复

最终工作区471通过/0失败/100默认忽略；全部真实资源callback套件19项通过（子集不重复加到471）。fmt、workspace all-target Clippy和ARM native Clippy通过。新增中间相位CPU渲染、J7/P端点与旧版本拒绝、quiet呈现和journal容量边界回归。

审查实际复现容量边界：phase-save或P记录可能恰好使journal超过MAX_EVENTS或MAX_DECODED_BYTES，原新路径随后snapshot.expect会panic。已改为在渲染前向accepted请求发PX及unavailable S，不退回旧T也不产生不完整存档；定向测试分别覆盖两处/两种限额。另将拒绝后排队点击绑定原wait id，避免落到后续正文。候选通过后仍重建476691最终包并全量重跑新5阶段。

## 保留范围

当前中间相位保存限于已发布E6根正文、共享PNA/timer/callback状态和已跟踪窗口状态。活动场景震动或宿主异步转场合成时明确拒绝相位请求，记录根script/PC/wait id/ordinal及原因；不会静默保存底图或降级为T。没有根正文的纯演出保存、准确音频游标、原商业格式互通、其它版本/真机，以及未证实的剩余交叉等待仍未完成。回想继续跳过。


## 旧档与既有功能回归

原round110两份J6存档直接冷读通过：slot95活动E6根T及slot97 callback根T，沿用原XML，不在新包重新prepare或重存。主代理独立比对原轮次冻结PNG/JSON与本次恢复，2对完整J6和1280×720 RGBA相同，后续剧情输入通过。缺失的测试私有hash/PNG sidecar从原轮次证据重建，未改变商业资源或存档XML。证据round111-independent-old-j6-audit.json。

原slot103开场、自动/快速各六次写入并只保留最新五条完整记录也通过，其它存档不变。最终总计9次instrumentation（新5、原J6直接冷读2、slot103及轮转各1），其中6次外部force-stop冷读。


## 原数据恢复与隔离

本轮开始前player_settings.xml的gallery_flags_v1已与round110不同，当前SHA为147e269d9646b465b40b44851f7081c91d1afb3e7f316a78b5b0aea50feaab35；按本轮实际捕获字节恢复，没有回退用户当前鉴赏进度。原存档XML仍dc3d4a375ac9eb2ae7a7e41688bc3b0cb0d90d60154c2093e5185321c2de436b。跨轮差异单独记录在round111-baseline-vs-round110.json。

验收后两个XML逐字节恢复，私有files恢复空目录、测试包卸载、本轮临时文件零残留；原18资源的SHA/名称/大小/日期/权限、13原截图、外部清单和指纹一致。原cache/proc_auxv从备份恢复并核对内容，私有目录及prefs修改时间因测试恢复变化，不宣称元数据全部未动。保留476691最终APK，Neko未触碰。完整设备汇总和清理证据为本机round111-android-qa-summary.json、round111-final-cleanup.json及round111-cache-restore.json。
