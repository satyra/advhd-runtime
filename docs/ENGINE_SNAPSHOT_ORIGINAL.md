# 引擎快照：原版证据与自有格式边界

2026-11-15；调查基线 `0788e76`。本文用于自有 Runtime 的持久快照设计，目标是避免深层档每次从入口重放；不定义、导入或分发原商业存档格式。本轮只读既有源码、反汇编和本机 oracle 报告，没有执行原 GUI、设备或新原码实验。

受测原 EXE SHA256：`f3826cfc878aec4fee75b624fd8b04245e5bd26b915f6ca78836dfa8ae9c59b1`。结论只适用于此已调查样本。原程序、脚本正文、资源、原存档字节及反汇编保留在 `D:/codex/analysis`，不入库。

## 原版实际保存边界

原 `481750` 正文检查点路径调用 `481000`，输出保存在 host+1A78。首句现场 PC2278 时该检查点为3053字节，SHA256 `5c4530103685c5740997f8c1d24a0b2a85f3b5455469e3eb9e8fdab0b38bbf9b`，同时存在 `%Message%` 等待。脚本 PC 是处理正文后、等待输入时的恢复 PC；恢复快照不能再次执行该正文或直接自动消费输入。

普通保存入口 `481BE0` 在 `481C89` 根据全局 `5E47F8` 分支：零值路径 `481CBF..481CD0` 直接调用 `481000`，非零路径从 host+1A90 拷贝缓存。完整 GUI 何时选择现场状态或缓存尚未证实，不能把所有原版保存概括成“正文发布时刻”，也不能把缓存存在解释成“必定保存点击按钮的瞬间”。

原父保存切片 `4815F4..481640` 已实跑有/无 E6 和无正文等待的合成状态：写根正文、根调用帧、E6存在标志及条件子记录；根/子PC均不变，没有执行调度器把E6强制推进到终点。无正文切片成功并不证明原 GUI 允许所有纯演出时刻保存。

证据：`D:/codex/analysis/round110-save-disasm.txt`、`round110-save-audit.md`、`round110-save-e6-codec-oracle.py/json/log`、`round112-clock-boundary-oracle.py/log`；首句现场见 [WS2_TEXT](WS2_TEXT.md)。

## 已证实的记录与继续执行语义

以下明确区分“原机器码合成状态读写/更新通过”和“只追到父调用链”；它们不组成一次原 GUI 完整存读档。

- **根/子脚本身份与调用栈。** `4E10D0` 写 PC、脚本对象+0C未知标量、UTF16单位数及无终止符名字；`4E1150` 读取/构造。`483DB0`/`483E70` 写/读调用帧，保留返回PC、帧+1C未知标量、名字及顺序。+0C与+1C不能猜作“上条PC”。`4557A0`/`455540` 保存/读取 E6：LE u32 phase、force、split、end，再当前活动子正文和独立子栈；内存+8是end、+C是split，文件次序相反。活动正文可已是callback。round111原码实跑非空子栈，70/70/92/92字节全消费，帧顺序一致；合成phase0 callback不等于自然可达组合。
- **等待归属与ready callback。** 父 `481656` 调 `520BB0`；`520BB0`/`51FE90`写、`520C00`读及插入的合成192字节队列实际往返通过。保留顺序、context0根/context1子、事件类型/名、callback正文、动画名及ready。记录还有未知+4/+58/+5C，均须保留而不能赋造含义。只恢复timer、不恢复等待队列会丢失“谁欠什么事件”以及已就绪未派发的callback。
- **timer剩余时间。** 父 `481673→4F7170→4F68E0` 是静态归属；`4F68E0`/`4F6890`原码读写 running/duration/elapsed 三个LE u32（节点+20/+24/+28）。原 `4F6E90`独立双池更新证明已过375/1000ms的恢复计时器，在124、500、1ms后分别到499、999、1000，最后只发一次完成并删除节点；不是重新等待1000ms。
- **PNA共用clock。** `428940`/`4289D0`读写七个LE u32：剩余loop、running、elapsed、duration、已开始、delay、delay elapsed。原`428830`继续更新覆盖delay、loop及结束边界。PNA manager `4D2B81`/`4D14D9`在对象+30调用该codec的归属是静态证据；完整对象另有标量及vector，七字段不等于完整PNA快照。
- **首次恢复clock边界。** clock+1C首tick guard不入该codec。round112受控实验直接得到原391/restored377的差异；首次delta裁剪取决于全局时钟阈值。不能声称原存档在任意长墙钟停顿后无差别继续，也不能因此让自有格式丢掉自己运行时需要的guard。
- **震动与转场。** 原`51D500`/`51D590`及`428940`/`4289D0`等codec原码实验保留中途标量，`515AF0`驱动继续比较；独立转场codec `4281E0`/`428130`保留七clock标量及对象+00..+20。父场景调用链仅静态观察，不能把独立codec成功写成整个父保存肯定纳入所有活动转场。`499180→51CAA0→515BB0`原绘制实跑还证明同clock重复draw可再消耗rand并改变震动偏移；自有快照保存图不能再抽一次随机数。

证据逐项对应本机：

- `checkpoint-script-evidence.json`、`emulate_checkpoint_script.py`；`round111-save-e6-codec-oracle.py/json/log`。
- `round111-save-waits-oracle.py/json`、`round111-save-timer-remaining-oracle.py/json`。
- `round111-save-clock-oracle.py/json`、`round111-save-related-disasm.txt`、`round111-pna-save-disasm.txt`、`round111-save-audit.md`。
- `round112-scene-codec-oracle.py/json`、`round112-clock-boundary-oracle.py/log`、`round112-scene-save-audit.md`；`round113-mixed-repeat-draw-oracle.py/json`与 [MIXED_SCENE_PHASE_CHECKPOINTS](MIXED_SCENE_PHASE_CHECKPOINTS.md)。

oracle边界包括显式流sink/source、字符串/分配、资源构造替身；timer事件43F910为记录sink，震动GPU和rand来源受控。没有把替身当作完整资源加载、GUI或像素渲染验证。

## 变量、文本、图层、音频与全局数据

`4811BF..4811EA`从全局flag存储`5E481C`及数值vector `5E47A8`写出已配置大小，后续遍历命名字符串；这是父函数静态证据，不是完整读档恢复策略验证。变量应按运行时真实布局和f32位保存，不能仅选“看起来影响分支”的低区。原VariableSize.lua的1000+3000 flags、200+100 numbers，以及原冷启动数字全部清零已有独立证据；详情见 [AFTER_RUNTIME_ENTRY](AFTER_RUNTIME_ENTRY.md)。

`48164D→4C7280`文本检查点包含当前mode、姓名和待归档批次。原正文先建立等待/提交文本，再捕获检查点，最后归档历史；首句快照包含待归档项，而现场历史已完成归档。不能在恢复时再次归档同一批次，亦不能将整个历史列表递归复制入每条历史快照。Runtime已有组件clone并非等于持久完整快照，旧证据详见 [WS2_TEXT](WS2_TEXT.md)。

父`4816A4→499470`为场景序列化调用；图层顺序、标准/PNA对象、关联、位置动画队列/累计量、layer事件和capture/转场source属于继续执行所需状态。图像资源可按已核验身份重建，但不能只存最后合成屏幕图替代对象状态。原完整PNA资源对象codec、全部呈现精度尚未验证。

父`4816DF→4EA8E0`为可选音频对象保存调用（由`5E4688`判空），此处没有完整解开全部音频参数与恢复游标。现有Runtime PCM组件clone能保留游标/EOF/剩余重播/淡出，与Android现有冷重放音频策略不是同一承诺。**原商业音频精确游标恢复仍未知**；自有格式应明确保存哪些逻辑音频状态、宿主如何重建，不能凭原地址猜精确游标已支持。

永久旗标不等同于“只增不减”：原START存在清1020..1029的反例。当前Opening/After入口profile允许的鉴赏发现union是已验证入口约束，不能扩展成所有原版load策略。已有entry token是启动前永久旗标的历史快照，后续GAL发现不得反写；读取快照应恢复当前VM的精确变量、并维持已明确的宿主鉴赏累计契约，不能把持久鉴赏数据整体回滚，也不能先把最新解锁并入VM再声称恢复原时间线。原GUI读档对所有永久位/已读/设置的具体合并规则本轮尚未证实。

## 对自有引擎快照的约束

以下是Runtime实现设计约束，不宣称是原文件布局：

1. 快照包含同一调度点的VM（程序身份/PC/帧/变量/事件/各等待/E6与callback）、场景与动画、文本/历史所需非递归状态、已解释音频逻辑和宿主capture/transition状态。若先只支持稳定正文边界，应将活动状态明确拒绝，不能删掉字段后假定静止。
2. 程序与资源引用保存稳定身份及来源/编码，重新用当前已核验资源构造；不保存裸指针、GPU句柄、JNI对象、Android音频设备句柄或线程。重新呈现与音频重建仍是Rust解释后的宿主操作。
3. 恢复后保留等待且不额外advance；已消费事件不能再次投递，ready callback不能丢失；废弃旧时间线通知，分配新宿主epoch。当前PC正确、画面正确、后续一次点击只推进一页须分别验收。
4. 存档schema、引擎/能力版本、资源指纹、story entry、journal版本/端点身份必须匹配。快照是避免前缀重放的可信加速状态，不应改变旧档journal语义。旧PC-only档首次完整重建后可生成自身引擎快照；未成功建立/核验的档继续走既有恢复流程。
5. 以逻辑状态与剩余等待验证，不以单帧hash代替：包括非空调用返回、分支变量、timer临界点、PNA loop/delay、callback/E6返回、冻结图、音频事件及后续输入。不支持的活动组合保留脚本/PC/opcode/参数诊断。

本证据可支持“完整已知Runtime状态可在自身格式中直接恢复”的方向；不能支持“商业格式已逆向完成”“原GUI只存正文”“任意相位原版等价”“精确音频游标”或“只有PC/变量就够了”。本轮没有进行深层slot6性能或设备快照验收，该结果应由实际实现另行记录。


## 本轮 native 续行差异诊断（round122）

这是自有 Runtime 的设备证据，不能替代前述原版语义调查。`D:/codex/analysis/round122/device/round122-state-continuation-{create,hit}` 的首次续行比较在 CO_01 PC20891 报告背景像素不同；不能删除该失败或把不同墙钟点击节奏当成同一逻辑输入轨迹。

两次恢复的目标 CO_01 PC20846 原子帧相同，SHA256 均为 `3d60c46e7ca5dd77abf2bce4e55b93472c140b9e831a7b87ea8142d3e36703bf`，全部文本与历史摘要一致。原生日志显示 create 的 pc20776 IdleMotion 已呈现 logical_ms=16、192 两帧，hit 此处仅16；其后 create 的 pc20849/20894/20973/21022 为352/496/656/816ms，hit为160/304/448/592ms。create 的 CACHE_READY 到实际首击约210ms，hit约11ms。原生仅 IdleMotion 分支给 M 事件携带此 logical_ms；capture/转场合成分支不携带该字段。PC21308 起静态帧重新相同。

因此本组差异有直接的活动动画逻辑相位证据，不能据此修改 capture、动画时钟或补造恢复相位。后续严格像素对照应固定实际输入/tick，或选择静态边界；仅相同 PC 不代表相同动态画面相位。独立汇总为 `D:/codex/analysis/round122/native-continuation-timing-audit.json`，保留原始两组日志、首次失败结果与逐页摘要供复核。本文不将该首次设备失败写成相同节拍的续行通过。

### 已修复的独立宿主同步与重复写入

静态证据：Android `clearOpeningKeeping` 将 windowEffectOpen 重置为false、active重置为false、alphas重置为1；Probe正文入口仅在窗口未open且未active时启动/发布WindowOpacity，已经open的恢复对象可能没有新WF事件。缓存原来只恢复native window_command字段，且历史事件前缀不包含WF；旧PC-only完整seek的legacy_skip也过滤WindowOpacity呈现（但先更新window_command），两条路径在真正目标都缺少journal target分支原有的重发，因而宿主窗口状态可能保持初始化值。最终统一在PC-only T/marker/choice解除seek或既有journal目标发布时，经publish_restore_boundary发送当前已解释的WF原值；移除缓存导入处预先重发，避免重复。定向native测试验证miss/hit目标从不同quiet初态都发布相同原值，journal中途仍quiet，目标才解除。该问题与前述IdleMotion不同逻辑相位不是同一原因。

有效sidecar命中后，当前目标的自动cache写入标志直接设为已完成，避免恢复T后再次同步编码/写入同一个大文件；miss或损坏重建仍生成，新保存仍按新记录身份异步生成。没有更改剧情时钟、输入、render或缓存schema。


### live T 历史投影修复与最终缓存版本

设备 lifecycle 暴露真实遗漏：从缓存首句继续到下一句后新保存，第二次命中背景/正文/窗口均相同，但历史期望2条、实际1条。原因是Android的T分支直接追加dialogueHistory，而宿主前缀原来只记录H事件，遗漏此前实际呈现的live T。QuietEvents现对实际发送的非quiet T严格按Android八字段协议取正文、按当前N姓名拼接，仅向缓存前缀追加等价H；当前UI仍只收到T，不多发H，也不把旧T重放成可见页。quiet T仍由原journal的H/pending历史链处理，避免重复；I同时清历史与投影姓名，并使native current_speaker与Android I契约一致。回归覆盖live T→下一pretext→恢复、正文中的tab/换行、quiet T不重复H及I后的无姓名正文。

最终私有缓存为FORMAT3、magic `ADVHSN03`。本轮未发布的v2候选可能缺少live历史，统一失效重建，不按历史条数猜测可用性，也不补造缺失H。原存档记录不改写，旧候选及失败证据保留在本机审计范围。
