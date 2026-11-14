# 混合场景相位检查点（round113）

2026-11-14；基线34b90f9。下文分别记录原码研究、共享Runtime实现与实际验收，不将原码切片实验直接当作Android完成证据。EXE为AdvHD_CN.exe 1.9.9.10，SHA256 f3826cfc878aec4fee75b624fd8b04245e5bd26b915f6ca78836dfa8ae9c59b1；商业程序与资源、完整原值、Unicorn脚本及JSON均仅留本机。

> 后续round114纠正：本轮“合成后震动”原码实验使用人工capture.stage2，不能推广到真实64 mode0的stage1路径。真实mode0先stage2震动、再捕获、再stage1转场。J10已按新证据修正，旧J9仅作为旧档契约保留；见[转场中再次捕获](TRANSITION_RECAPTURE_CHECKPOINTS.md)。下文为round113当时的实现与验收记录。

## 可接入的最小组合

证据支持先完成64 mode0捕获且当时无活动震动，再启动type3/stage2震动与effect36/style0的异步转场；两者可同时活动。stage2的顺序是先转场合成，再对该阶段输出施加一次震动，而不是分别为source和target重新采样随机偏移。此处“输出”指场景stage2，不能推广成stage1、stage3或所有窗口/UI也必须震动。

普通group1线性位置动画的48 mode2等待不冻结场景震动、转场或各自完成事件。每一共享调度tick应继续推进三个独立控制器；只有匹配的type5事件解除该动画等待。转场或震动先结束，不能代替动画完成，也不能强制把剩余控制器跑完。

活动震动期间64捕获必须单独记录历史烘焙来源。本轮先完成capture-before-shake三类验证，随后根据原切片补上第四类：没有已有异步转场时，type3/stage2活动震动的捕获。此受限组合的真实资源CPU证据见下文；已经有活动异步转场时再次64仍未证实，明确拒绝相位保存。同类effect覆盖、其它stage及未经验证的交叉输入未因此开放。

## 参数布局与本轮原值

64为一个直接u8。mode0原463970写scene+18=1、scene+1C=0；capture stage1与67的shake stage2是不同字段，不能混为同一阶段编号。FF/FE及其它64参数不在本轮新增范围。

67保持25字节操作数：u8 type、u8 stage、i16额外repeat、f32秒、4×f32幅度、u8等待模式。新组合限定type3、stage2、repeat0、[24,24,0,0]、mode0；24的直接f32位模式为41C00000。双时钟实验覆盖duration8秒/6秒，位置动画交叉实验shake6秒。绘制oracle另保留[20,20,0,0]（41A00000）、[0.5,20,0,0]的随机消费边界，明确区分实际原值。

65保持i16 effect、u8 style、f32 primary、f32 secondary、u8 mode、零终止资源名。本轮最小组合为effect36（LE 24 00）、style0、secondary0、mode0、空资源，primary6秒/8秒，内层动画交叉时为4秒。原绘制函数为51CAA0，对应VerticalCrop；不能借此开放effect5/mode0或其它转场参数。

47/48沿用已验证普通图层动画布局。47的layer/name均零终止，group为LE u16、curve与indirect mask各u8，4个f32值、f32 duration、i16 repeat、f32 delay；本轮原控制器直接参数为group1、curve0、[160,0,0,0]、duration8000ms、repeat0、delay0。48含layer/name、i16 repeat override、u8 mode、u8 flag、零终止callback；实跑为layer old、animation move、repeat override0、mode2、flag0、callback空。这里构造层名用于原码实验，不声称是商业脚本原名。资源查找与WS2参数解码为显式边界替身；原控制器、48处理器和等待登记均实际执行。

## 混合绘制的原码实跑

原499180是完整的阶段合成派发入口。满足capture stage匹配、转场clock有效时，4991DC先调用controller效果表；4991FB随后调用515BB0。主renderer相同stage2路径是495949效果表调用，再49596E震动。效果表索引36的原函数为51CAA0。

round113-mixed-draw-oracle直接执行499180→51CAA0→515BB0/type3，八组覆盖elapsed400/667、duration1000，stage2匹配与stage1不匹配，幅度20/24及一轴小于1。原effect36绘制几何执行后，515BB0从同一个目的surface通过4E38D0拷贝进临时图层，再调用CRT rand，最后以位置变换绘制临时图层并复原位置/scale。较后阶段effect36自身也会复用临时图层保存当前target，但该copy发生在其转场rect绘制之前；之后震动重新copy的是已经完成该阶段转场绘制的surface。

stage2且两轴幅度20或24时，每次最终震动绘制恰消耗两个随机数；effect36本身不消耗rand。stage不匹配为零；幅度0.5的轴trunc为0，不取随机数，另一轴仅取一个。随机公式仍为rand()%trunc(amplitude)-amplitude*0.5f32。GPU copy、rect、virtual draw与尺寸查询为记录sink，随机源为明确序列；CRT sine580933由host math.sin替代。上述是原分支、调用顺序、参数与浮点绘制状态证据，不是GPU逐像素对照。

round113-mixed-repeat-draw-oracle在两clock elapsed均667且完全不推进时，连续执行两次499180。随机序列[0,19,19,0]消耗四次，两个最终震动偏移不同，转场和震动clock均不变。因此保存缩略图/phase render必须复用本次呈现已经采到的transform；不能再次调用draw_frame，不能把随机推进次数等同于tick次数，也不能让source/target各自重新抽样。

## 捕获路径：原64与阶段切片实跑

round113-active-shake-capture-oracle执行原463970 mode0，以及主renderer原4958AD..495AAB切片，type3/stage2/[20,20,0,0]活动。实测scene+18变为1；49596E的stage2震动先完成copy、两个rand和带偏移的终端draw，之后495A15才将同一surface拷入capture。stage1再次调用515BB0因stage不匹配不再消耗随机数。

普通图层绘制4937C0、装饰层4CE170及GPUcopy/draw在这个切片是显式替身。因此直接证实的是原采样顺序与同一surface归属；未生成一张商业像素的真实capture，也未声称完整GUI/历史随机图像已恢复。这一顺序足以说明active-shake capture不能被静默当成“未震动source”，随后第四类CPU样本仅针对没有已有异步转场的活动震动capture作补充，不扩大到活动转场中再次capture。

## 双clock推进与完成顺序

原515AF0先推进controller+5C的震动clock，再推进controller+8指向的转场clock；两者独立使用同一个delta。震动结束发type14/%Quake%，转场结束发type6/%Transition%，不会互相结束或代替对方等待。两者都仅发一次。

round113-dual-clock-oracle用原427EC0/427F10构造转场、明确构造震动标量、每tick16ms执行原515AF0：shake8秒/transition6秒时type6在tick375、type14在500；shake6秒/transition8秒时type14在375、type6在500；均6秒时同tick375按type14再type6投递。事件43F910为记录sink、free为继承分配边界；没有绘制，因此没有随机抽样。不得因为同帧两个完成而把它们合并为一个事件。

## 内层普通位置动画等待

round113-inner-animation-clock-oracle实际执行原490750/423C30建立group1位置控制器，原45F3B0/425080启动并登记48 mode2等待，每tick原424050推进位置动画。随后执行原场景update尾49604E..496067，它调用515AF0并在需要时499060清理结束转场；此调用在原495BA0对象更新之后。这里完整对象枚举未执行，明确以424050加原尾切片复现同一先后顺序，不能写成完整场景update/GUI已跑。

同时活动的三个控制器为位置8秒、震动6秒、转场4秒，每tick16ms。实际type6在250，type14在375，type5 old/move在500；每次事件由原520600匹配删除，并每tick调用原471900检查调度。前两次完成之后位置等待仍阻塞、root PC12345不动、marker未运行；只有500的type5完成才解除48登记并恢复取指。没有注入输入或提前完成。位置、两个clock、队列归属及所有采样原值均在本机JSON。

该实验验证内层48不应冻结shake/transition，也验证其完成事件不应释放48。未测多条动画同时输入选中、同名登记覆盖、callback嵌套/窗口混合、任意camera/special context或其它group；这些不能从本轮自然结束实验推导。

## 证据位置与边界

本机D:/codex/analysis下：round113-mixed-draw-oracle、round113-mixed-repeat-draw-oracle、round113-active-shake-capture-oracle、round113-dual-clock-oracle、round113-inner-animation-clock-oracle均含py/json/log。原调用点与完整反汇编片段在round113-mixed-draw-xrefs、round113-mixed-render-disasm、round113-mixed-slices-disasm、round113-capture-handler-disasm、round113-capture-path-disasm的py/txt。前轮round112及round96字符串/分配/资源/标准math替身按各oracle boundary明确继承。

原phase-save格式仍不能从本轮绘制和时钟实验推出。保存后冷读的source/target图像、同一采样的shake transform、随机序列位置、已消费事件/输入、剩余等待及版本兼容需由自有Runtime journal契约与真实资源、设备冷读共同验证。原商业完整快照、精确音频游标、GPU逐像素以及active-shake capture的完整恢复均没有在本节宣称完成。

## 真实资源 CPU 夹具

四类均采用真实ANA039A PNA的st03/STILL frame3静态图层；构造封包与商业资源只留本机round113-scene-fixtures，完整PC、全部操作数字节、资源SHA、样本时间及图像hash在round113-scene-fixture-manifest.json。J9测试显式启用mixed_scene_phase_checkpoint_enabled、scene_phase_checkpoint_enabled及phase_checkpoint_enabled，旧版本不因此改变契约。

前三类共同序列为64@10269（无震动）→67@10271→46 st03 x80@10297→65@10322。67解析全字段为type3/stage2/repeat0、幅度[24,24,0,0]、mode0；65为effect36/style0/secondary0/mode0/空资源。两根T类的最后06@10336返回2220进入CO_01 T2278；inner则47@10336、48@10378、06@10395，真实无正文B为CO_01:10395/id1。全部参数在测试中从封包重新decode，区分构造指令与商业自然剧情。

transition-first为shake8秒/transition6秒，根T在paced tick0。样本A为tick250（root后4000ms），transition progress0.6666667与shake同时活动；样本B为tick420（6720ms），transition已结束、shake仍活动。1280×720完整像素不同，FNV1a64为3c0f43719f89652b/469b7bba0b86de7b。shake-first为6秒/8秒，A在tick300（4800ms）、progress0.6，B在tick420、progress0.84且shake已结束；图像hash为d05445cad4717dc5/2d07c422e72b5d11。两类根均到tick600才提交正文输入进入T2323，不将某一effect结束当作用户输入。

inner为shake6秒/transition4秒，加st03/MIXED group1、linear、direct [160,0,0,0]、duration8秒、repeat0、delay0及48 mode2、repeat override0、flag0、callback空。B在tick0，未先发布T；A tick150（2400ms，progress0.6）和B tick200（3200ms，progress0.8）两者活动，hash64b1f512bcedf774/9b03138af779db18。tick300检查transition已结束而shake仍活动；tick400两者都结束，48仍持有B，尚无正文。只有位置8秒自然完成的tick500才依次进入CO_01 T2278/2323，未发送动画输入。

活动阶段的render先提供未震动target，测试先按capture/target及effect36进度合成，再执行finish_render。所有样本重复raw render及finish_render均完整像素相同，不额外消费随机数；有两个effect同时活动的样本，实际最终帧与“只先震动target再转场”完整像素不同。该断言区分合成顺序，不能仅凭两个不同截图hash替代。

## 活动震动捕获的成对 CPU 验证

第四类先创建pre timer0.016秒并自然等待，确认实收16ms AnimationTick，使STILL已经选中真实可见帧；该预加载tick不计入后续paced effect tick。实际程序为11@10269、12@10279、67@10286（8秒）、64@10312、46@10314、65@10339（6秒）、06@10353，根仍为CO_01 T2278。全部参数重新decode，不把未预加载时合法的黑capture当成错误。

成对对照只省略quake，保持相同pre timer和资源：未震动源为502607非黑像素，FNVbd0a2a7e24eee19f；活动quake捕获源为500555非黑像素，FNV322918b70762338e，完整像素不同，且重复capture render不改变源。随后root相对tick150/250（2400/4000ms）的转场progress0.4/0.6666667仍有一次新的后置shake；两者均与只震动target的错误顺序不同，图像hashd66ebb897aa7b7e4/0084472dc709c941。最终tick600才输入根正文并到T2323。

这组证据验证的是限定type3/stage2、没有已有async transition的捕获历史，与之前原renderer切片的顺序一致；不是“所有capture都未震动”，也不是原商业格式快照兼容。

## 未证实重复捕获的拒绝回归

单独负向样本在已有effect36异步转场之后、PC10336再次执行64 mode0。实际输出MIXED_CAPTURE_UNVERIFIED，带CO_01/PC/operands=[00]及原因；随后根CO_01 T2278的第一个ParallelPhase仍有活动transition metadata，但can_checkpoint=false。测试在该拒绝点停止，不提交保存或输入，不推导未知后续行为，也不导出设备夹具。此守卫不能因前三类或第四类通过而移除。

最终正向及既有真实资源callback全套23项通过、0失败，日志round113-real-callback-all-final.log；新增负向例随后单独1项通过，日志round113-mixed-recapture-negative.log，未重跑全套，也不把两份日志冒称同一次24项运行。测试文件已经rustfmt。以上CPU和原码证据不代替Android冷读、冻结图/journal逐项比较、旧档回归或原完整GUI验收。

最终四份opening封包SHA256：transition-first为ae6ea0788c9cbd77ea3a23b669a8e323d71f233b9e6ded7ad550d978abafd973；shake-first为6147aec280d695e50aa81851e90f38e4efa51e1435249769324f58d5c7729afe；inner为ca2f171c6ca3430f97d8d6b65218b7e1cd8b972a59f539b3841fad51acf342f6；active-capture为6eb4c3d0ff97abf695924593d3d1d3bce63154db47a322dc7d5aa5581e62b724。四份calls封包相同，均为99938845e90cb5f51df18248533c1066bab73d1ae71788f91918f08c33d4288e。导出前缀为round113-scene-，后缀为-opening.arc/-calls.arc；负向例没有导出。


## J9 实现与旧档边界

新开局默认J9，显式J1–J8完整保留原日志版本及对应分支；无journal、只有PC的旧档仍以J7恢复并在该会话继续保存J7。P/Q终点和宿主epoch协议未改。新mixed_scene_phase_checkpoint_enabled只由J9开启，未将旧J8历史帧/时钟重新解释成新顺序。

共享Rust解释stage2变换并通过finish_render传给native：正常Captured/Masked进度帧、首次T/Z、正文P和无正文Q均先合成转场，再应用缓存变换一次。缓存源/目标保持各自的语义，不把已经finish的目标反写进下一次合成，避免重复震动。保存时的render/finish闭包不调用随机源。新B只有在真实发布分支才采样，callback批次中尚未发布B的旧token不会偷消耗随机数。

J9补齐普通动画内层、并行及占用转场等待中的震动推进，并使相关混合tick按震动完成14、转场完成6的顺序处理。timer/阻塞quake/普通正文在一个tick已经提交转场合成后，不能再提交一张raw shake覆盖它，也不能重复抽随机数。窗口既有Lua时钟继续驱动这两套独立场景时钟。上述修复点不代表所有窗口/并行/输入组合都完成设备验收，实际范围以下方样本为准。

无已有异步转场时，64的实际捕获绘制可采一次stage2震动并保存烘焙源；之后相位保存只复用该源及当前缓存变换。已有异步转场中再捕获仍输出完整位置/操作数诊断并关闭相位保存；新混合保存限已验证活动type3/stage2，不借此开放其它类型/阶段的混合能力。未验证重复捕获的负例保留。

## 首个 Android 候选失败与呈现积压修复

候选生产APK `23446e5884ba394ea7c2248b55a8f7f8d93360c8483b8a1386f99476fc48e54f` 的首个transition-first prepare未通过：A在4016ms；B首次探测5616ms，测试按剩余逻辑差值睡1104ms，下一次真实PF已到11056ms，严格活动区间(0,8000)正确拒绝。此失败不计入最终通过数，证据round113-first-failed-pacing-audit.json和归档原日志/图片留本机。

原日志中pc10322的94个进度帧有93个render超过64ms，render中位108.618ms、最大169.424ms，合计10.321秒；64ms逻辑节拍仍强制绘制，FramePacing工作credit因而积累数秒。转场结束后3.002ms的便宜帧与原IdleMotion跳帧路径使积压集中追赶。不能靠放宽活动上限、捏造保存时钟或只更改测试等待来掩盖。

最终J9仅对非complete的Captured/MaskedProgress应用既有present_idle策略，守卫位于journal处理之后、昂贵target/render/finish之前；完成帧、Capture/Start、首次T/Z以及P/Q保存帧均不丢弃。core的每个计划绘制点仍确定性推进RNG、时钟和journal，宿主只省略可选栅格化/上传。因此相位保存现场合成的是该逻辑状态，不冒称一定等于物理屏幕最后一张已上传帧。旧J1–J8不启用新进度节流。

FramePacing定向模型复现原94次强制109ms呈现产生超过4秒credit、超过250个零等待tick；启用门控后保留全部94次core计划draw，host帧数降低，credit有界且未清空/截断，完成帧仍必达。五项pacing测试通过，原场景finish顺序专项harness与ARM Clippy另有记录；该模型不当作设备帧率实测。最终设备仍须重新验证冷读与后续剧情。


## 软件回归与测试取样约束

最终工作区479项通过、0失败、105项按默认条件忽略；提供本机合法资源后，真实callback全套23项通过，新增未验证重复捕获拒绝负例另行1项通过。这些是默认忽略测试的显式执行，不重复计入479。workspace all-target Clippy及Android ARM native Clippy通过。native实际compose/finish及边界处理函数的专项harness11项通过；其中既有pacing用例在新增五项节流模型中重复执行，不把重复运行加成新功能数量。

设备取样以实际PF journal里的逻辑时钟为准，首次A到B仍按已确认的差值等待，未达到目标后的retry睡眠上限32ms。每次真实PF保留完整journal/elapsed/ordinal、是否被选中及请求wall时刻；未选中的测试Bitmap副本及时释放，最终A/B/再保存仍保存原子冻结帧。活动上限、单调推进、像素差异及冷读一致断言没有放宽。测试不注入时钟，不以修改存档或模拟完成事件换取成功。

## 无正文混合演出结束后的存档契约修复

首个节流修复包11e336f2通过两种根正文组合的八阶段，但inner prepare在Q的A2496ms/B3264ms保存后，自然结束到CO_01 T2278时未通过ready断言。设备确有T与正文帧日志，不能将其描述为剧情未取指；旧测试没有失败瞬间的全部UI字段，保留原日志并在测试增加失败状态记录。

代码路径确认：该场景没有先进入带计时正文，也没有提交动画输入，Journal的requires_replay未置位；Q的PF只暂时设置宿主sessionRequiresJournal。后续T的S快照重新报告false，宿主因而不保留checkpointImage。除测试失败外，这还会使该处保存退回PC-only路径，丢失J9混合演出的重放契约。修复限定J9实际含转场或震动变换的B入口，持续保留journal需求；不改变旧版本自然B完成后无需重放的约定。最终验收必须使用修复后的生产包，前八阶段旧包结果单独留存。

新增mark_mixed_animation只在J9混合AnimationWait/AnimationPhase元数据存在时记录持续重放需求；后一个入口覆盖B发布之后才开始活动的混合状态，不新增日志token或改变时钟。定向native套件41项通过，含J8对照、自然B→T、冷读与再T保持重放需求，ARM Clippy通过。此前479项工作区套件在这项小修复之前执行；不将它冒称修复后的整套重跑。

最终重建生产APK SHA256为b6c4d58dd7341a1df32bbb8bf03f9d4ad8e30784efabdc336f3ba0bc0732059d，测试APK为0471e1a886e82a66e6931dee9e4d88b0ca3a8a11c94e9f9ba96dfebbaabe15ba。失败诊断在Android主线程读取实际字段，包括sessionRequiresJournal/callbackRequiresJournal，不更改ready标准。11e候选的八阶段通过及inner失败另外归档，最终结果仅统计这组新包。

## 最终专用 Android 验收

实例固定为LDPlayer index10 advhd-runtime-qa-20261111，ADB emulator-5574，ro.serialno=005e2fff；安装后核对生产与测试APK远端SHA。只操作org.advhd.probe及其测试包。原资源十八份封包、十三张原截图、设置/存档及缓存基线分别保留，不使用Neko实例。

新包inner四阶段通过：Q CO_01:10395/id1，A2512ms、B3264ms；自然剩余等待要求至少3236ms，实测5138ms后进入T2278并继续T2323。冷读A后从原P4暂停页再保存slot118的Q2960ms，settings_open=true、refresh_calls=1、pending_request_cleared=true；外部停止进程后的再冷读亦通过。保存/冷读均检查完整J9、RGBA与JPEG，不能用只到达PC替代。这组同时验证了自然B结束后的普通T保存能力恢复。

## active-capture 中点黑帧的原码与 CPU 澄清

最终设备独立图像审计曾发现active-capture在cold-a重存的P相位（root elapsed2800ms）全黑，cold-resaved恢复同相位也全黑，部分CO_01 T2323立即续页仍黑。这不是STILL动画自然消失或捕获恢复丢失的证据。对应journal实际转场进度分别为0.5013333559、0.5120000243及0.5226666927；不能只凭“先前A/B可见，中间某个P全黑”判定异常。

round113-midpoint-native-uv-oracle执行原51CAA0、原4280B0/4E99F0，明确设置6000ms转场clock的elapsed为实际journal隐含值。GPUcopy/rect/draw仍为记录sink，CRT sine580933沿用host math.sin替身；直接捕获原rect的f32 UV参数。elapsed3008ms（progress0.5013333559）UV为[0,0.9958111644,1,1]，1280×720目标的y716.984..720；3072ms（0.5120000243）UV top0.9623097181，即y692.863..720；3136ms（0.5226666927）UV top0.9288506508，即y668.772..720。考虑双线性邻行，最早读取行分别为716、692、668。

现有真实资源active-capture CPU测试补充了相同三组进度，未改夹具或生产实现。原始target有470315个非黑像素，最后非黑行实际为652；source捕获图仍有500555个非黑像素。测试直接检查target从716/692/668行起到末尾全黑，随后原样调用VerticalCrop合成及缓存finish_render，三组输出均为零非黑像素。这是采样区只落在目标图黑色底边的结果，不能将预期全黑改判为“图层已消失”。

相邻可见与恢复也保留正向断言：elapsed2752ms（progress0.45866665）仍采烘焙source顶端，当前缓存transform下非黑194395；3200ms（0.53333336）非黑3729；4288ms（0.71466666）非黑510881；进度1的完整target非黑470315。每组都实际重算并断言非黑，原有两个正式保存样本的完整像素不同、后合成shake顺序和重复render稳定断言没有放宽。PNA完成路径保留末key的frame3，没有自动删除或重置，46位置x80亦不自行改变。

设备root elapsed包含正文边界后的时钟，转场还包含原Lua开窗先推进的208ms。因此root2800ms对应转场3008ms，进度恰落在该合法中点黑窗口。J9正文入口不会强制耗完异步转场，立即进入T2323仍可能处在0.512/0.522阶段；后来转场完整推进后可见内容回归。设备后续T3301还包含原剧情的新场景，不能将其单独当成同一STILL对象的持久性证明；本节以真实CPU同一source/target的完整进度重算验证暂时黑区及恢复。

本次仅运行修改后的active-capture定向测试，1项通过、0失败，日志round113-active-midpoint-cpu.log；原码UV全值在round113-midpoint-native-uv-oracle.py/json/log，设备标签/进度/非黑像素核对在round113-active-black-audit.py/json。八个已导出封包及其指纹未变，没有重新导出资源、重跑全套或修改生产行为；此节不替代主代理的最终设备、软件和清理验收统计。

## 最终结果与适用范围

同一最终生产/测试包完成21次instrumentation：四个新J9组合各prepare、cold-a、cold-b、cold-resaved共16；直接使用round112原始存档和资源的J8震动/转场/纯演出三次cold；原slot103 PC-only开场恢复一次；自动/快速存档轮换一次。最后一项分别写入六次，只保留最新五条完整记录，其他档位未改变。测试不是重新生成J9后称为旧档回归。

实际新相位A/B/再保存逻辑时间为：transition-first 4080/6880/4336ms；shake-first 4960/6768/5296ms；inner 2512/3264/2960ms；active-capture 2544/4080/2800ms。三类根正文相位在CO_01:2278/id0，inner无正文在CO_01:10395/id1。所有路径继续到CO_01:3301；inner先自然结束到T2278再点击正文，根正文则按mode0继续推进，不能把转场完成强制变成正文输入。真实设备最终画面已检查，显示背景、正文和游戏内菜单。

主代理另行比较12对新相位与3对原J8档的完整journal字符串、1280×720完整RGBA字节，全部一致；每组A/B画面不同。新相位中的11对非黑；唯一全黑是上述经原UV与真实target验证的active-capture再保存，严格绑定elapsed2800ms、progress位1056986978及完整不透明黑像素，未把任意黑图加入豁免。设备测试另外核对JPEG、输入归属与后续剧情。独立记录为本机round113-independent-audit.json及round113-independent-old-audit.json，流程结果为round113-final-pipeline.json。

本轮解决了两项验收中暴露的实际问题：昂贵中间帧导致时间积压后突追；混合纯演出自然结束后失去后续存档重放需求。软件栅格化单帧仍可能较慢，未宣称达到60fps，也未以目标电脑能力替代本模拟器实测。当前支持仅为上述版本、参数及组合；已有异步转场中重复64捕获仍诊断并拒绝相位保存。其它类型/阶段、任意无边界保存、精确音频游标、商业存档互通及其它引擎版本不在本轮验收内。回想继续跳过。

最终清理于2026-11-14 12:16完成，证据round113-final-cleanup.json：18份原封包的SHA、文件名/大小/时间/权限未变，13张原截图及原资源索引指纹未变；原存档SHA dc3d4a375ac9eb2ae7a7e41688bc3b0cb0d90d60154c2093e5185321c2de436b、设置SHA147e269d9646b465b40b44851f7081c91d1afb3e7f316a78b5b0aea50feaab35逐字节恢复。8个私有测试夹具和本轮设备外部副本已删除，测试包卸载，private files恢复空目录；原cache/proc_auxv SHA8f198127d3702507c0c5b30d6452e59e02c546c9b91824877b8e03a981c0e753保持，cache/code_cache无新增文件，/data/local/tmp无本轮残留，原有条目保留。最终b6c4生产包保留，Neko未操作。本机原始证据、资源和截图不进入Git。
