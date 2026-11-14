# 活动转场重捕获检查点：原处理器证据（round114）

2026-11-14；基线230536c。本文件分别记录原处理器证据、共享Runtime实现与最终验收；覆盖范围以各节实测为准。原程序AdvHD_CN.exe 1.9.9.10的SHA256仍为f3826cfc878aec4fee75b624fd8b04245e5bd26b915f6ca78836dfa8ae9c59b1。完整原值、地址轨迹与商业程序只留本机D:/codex/analysis。

## 首要结论：必须区分捕获阶段与震动阶段

原64 mode0设置scene+18=1，后续正常renderer在stage1执行捕获拷贝。原4E38D0尾部4E3E69..4E3E75将第5参数实际写入capture+2A0，因此mode0所得capture.stage为1；不能把它等同于67的shake.stage2。

原主renderer的相应顺序是stage2绘制/震动、stage1捕获拷贝、stage1转场效果、stage1震动。对于本轮type3/stage2的震动及mode0产生的stage1捕获，stage1震动不匹配，不再取随机数。活动转场中执行64，并不是天然“把当前progress已经合成的图像存成新source”；本帧stage1转场效果调用发生在这次copy之后。

此前round113的499180实验将capture.stage人工设为2，实际证明了该阶段内先effect再quake的条件顺序。这一结果有效，但不能直接外推成所有64 mode0场景都采用最终合成后再震动。本轮继续执行了原copy metadata尾，补足stage1条件。原GPUcopy第1参数为device，第4参数才是source surface；此前sink中的source标签只记录第1参数，不能据此将device地址解释成像素源。

## 参数与对象字段

限定64为直接u8 mode0。原处理器463970先调用传入组件的virtual+14边界，随后写scene+18=1、scene+1C=0；原493770/49B5A0遍历图层并标记已知type12字段，不调用转场clock推进或构造器。FF/FE及其它mode不在本轮新增范围。

限定65为i16 effect36、u8 style0、f32 primary正持续秒数、f32 secondary0、u8 mode0、零终止空资源。正数新持续时间不能覆盖已存在的controller。primary0清理分支、其它style/mode/callback不由本轮正数占用实验推导。

限定67为type3、stage2、i16 repeat0、f32秒、四个f32幅度[24,24,0,0]、u8 mode0。stage实验的震动duration8000ms/elapsed2400ms；转场duration6000ms/elapsed2400ms。其余随机边界沿用round113，不扩大到其它类型、stage或repeat。

已观测对象关系：scene+20为capture对象，scene+24为效果索引，scene+28为driver标量，scene+2C为活动转场clock指针，capture+2A0为绘制阶段。scene+18/1C与scene+4B8均保留原字段值和原写入点，不为未知分支填造含义。

## 64与两次呈现的原码实跑

round114-recapture-stage-oracle实际执行原463970及原4958AD..495AB8两次，转场函数51CAA0与震动函数515BB0亦执行原码。GPUcopy本体由显式边界trampoline代替，但该trampoline进入原4E3E69..75执行capture stage字段写入；普通图层4937C0和装饰层4CE170为no-op边界，GPU rect/draw为记录sink，CRT随机序列明确给定，sine采用继承的host math.sin替身。

第一次调用64前后，capture对象指针、活动clock指针及clock全部17个u32一致，elapsed仍2400；scene+18由0变1、scene+1C为0。随后实际轨迹为：515BB0(stage2)→临时图copy→两个rand→震动终端draw→4E38D0向同一个capture对象copy并原码写stage1→51CAA0(effect36，读取该capture)→515BB0(stage1，不匹配)。这次copy发生在旧stage1效果读取capture之前。

正常frame参数+18=0时，原495AAB..495AB7将scene+18清零。第二次呈现不再向capture copy，仍推进一次stage2震动绘制、取两个新随机数，并调用旧stage1 effect读取已更新的capture。两次绘制均不推进转场clock。于是capture历史只更新一次，之后live target可以使用新的震动样本，不能每次phase render再次重捕获source。

该实验直接证明的是原控制流程、对象身份、copy参数、stage metadata与随机调用顺序。GPU像素未实跑；完整主renderer前段、特殊层、透明层与跨frame surface保留策略未执行，不能声称任意source surface绝无历史像素。对于已证普通场景，可以明确排除“本帧先执行该stage1旧转场、再capture”的顺序；不能把未执行的特殊合成默认跳过。

## 再65：正持续时间不重开旧clock

round114-occupied-transition-oracle恢复并执行原4990A0，而不是沿用此前scene apply替身。原463A00参数全部为tag4直接槽，effect36/style0、secondary0、mode0、空资源；两组为旧6000ms/新尝试8000ms与旧8000ms/新尝试6000ms，旧elapsed均2400ms。

原4990A0在scene+2C非零时返回0，不调用分配、427EC0构造或427F10启动。原65 handler仍返回1，结束该批；旧指针、17个clock字段、效果索引保持不变，无新等待登记或完成事件。scene+4B8仍被写为本次末参数0，不能因“启动失败”漏掉这项已观测写入，也不扩大解释其含义。

随后实际执行原515AF0：第一组再过3599ms仍未结束，再1ms才唯一发type6/%Transition%；第二组为5599+1ms。再给10000ms不重复发事件。因而64之后再发正duration65不能被实现成新转场覆盖或从新duration开始倒计时；仍应按旧clock的剩余时间和原完成归属继续。

上述实验没有执行完整GUI、原D3D或商业快照格式。初始转场使用原427EC0/427F10构造，事件43F910是记录sink，字符串/资源/分配/free/标准math沿用明确替身。

## 用户PC10057的输入阻塞：先只解除timer

主模型已从真实资源解码：CO_01@9807为64 00；9905为65 effect0/style0/primary1秒/secondary0/mode0/空资源；9959为47 bg01/effect01、group1、curve0、indirect mask C0、原f32值[5,6,0,0]、duration40秒/repeat0/delay0；10004为48同层同名、repeat override0/mode0/flag0/callback空；10032创建timer01直接1秒，10046等待mode1/空callback，PC10057为15 00 00。5/6为间接值上下文，不能填造其当时解引用结果。

round114-timer-input-transition-oracle实际执行原490750/423C30建立普通40秒属性动画，原45F3B0 mode0启动且不登记动画等待；真实timer pool创建timer01 1000ms，原457380 mode1登记唯一type2输入等待。独立原effect0 mode0 clock同为1000ms。这里属性动画resolved值明确使用合成[160,0,0,0]，不是冒充真实间接变量5/6的值。

三个控制器先推进到200ms，再执行原47283D选择调用者及原472767整次队列消费，空type0手势只删除timer节点和type2登记。转场全部17字段保持elapsed200/phase2，不发type6；属性动画位置和控制器不被finish；next PC仍10057。后续正常更新位置继续前进，转场按原clock自然到999，再1ms才进入finished。

事件43F910仅以ring append替身送入原消费者，场景查找、字符串、资源、分配和标准math为继承边界。实验在原473A6D停止，没有执行随后15处理器或窗口内部。因此直接支持的契约是：此mode1 timer手势不能因活动转场而被一概拒绝，也不能将手势解释成强制完成转场或属性动画；后续15与窗口若自然消耗帧时间应单独按原行为处理。不能据此开放所有timer/PNA/属性动画/正文交叉输入组合。

## 本机证据与后续边界

D:/codex/analysis下round114-recapture-stage-oracle、round114-occupied-transition-oracle、round114-timer-input-transition-oracle均有py/json/log；参数、所有采样字段、原调用点和事件轨迹保留于JSON。round114-recapture-disasm、round114-copy-tail-disasm、round114-copy-field-disasm记录完整相关反汇编。

本轮原码结论应先转换成明确的新Runtime参数/阶段契约，再接Android；不能通过删除未知guard或复用旧抽象默认效果来冒充验证。尤其需保留capture阶段、copy发生点、旧clock剩余时间、一次capture历史与每次live呈现随机样本的区别。旧journal版本的既有呈现契约与已验证冻结图不得在升级时静默改义。真实资源CPU图、设备冷读、准确GPU像素、音频游标及原商业格式互通均不属于本原码章节的已完成范围。

## Runtime J10实现及兼容边界

新开局默认J10，显式J1–J9仍按原契约重放，PC-only仍以J7恢复。新增staged_scene_capture_enabled能力把真实64 mode0的stage1顺序与旧J9实验实现分开：J10先对现场target应用已经采样的stage2震动，再由宿主按旧转场进度合成；J9保留此前的合成后震动，避免已保存图像在升级后漂移。此处是根据新原码证据纠正之前的外推，不把旧J9顺序重新描述为真实mode0的正确实现。

Capture现在携带replace_active_source，J10仅在已验证的活动effect36上启用。核心在实际捕获绘制时采一次stage2变换，提供未经过旧转场合成的源图；native同时更新待用capture和活动转场previous，保留effect、target与mask缓存。捕获不清时钟，不强制完成，不重新开始duration。其它未验证活动转场捕获继续带完整位置/操作数诊断并关闭相位保存；64非零模式没有因本轮开放。

正文T、无正文Z、P/Q相位和正常进度帧使用同一预震动target语义，保存闭包不再次消费RNG。scene_effect_history明确表达B关联的场景演出历史，不再用是否有后置finish回调来猜测；因此J10纯震动B在自然结束后仍保留后续T的完整重放需要。普通无effect自然B不因此被强制改成全历史保存。

代码复核另发现W保留正文等待直接发布裸target的旧旁路。J10在W前复用TextPhaseTransition准备合成图，native消费同一缓存供恢复T和W，缺失才渲染一次；旧1–9保持原路径。该路径有实际helper的单次缓存消费/首次恢复图像一致验证；本轮设备矩阵不单独包含所有W复合场景，不借此声称W交叉存档已全量验收。

## 用户截图阻塞的修复

现场仅只读保全，核实安装包为前轮b6c4，CO_01 PC10057收到id4611686018427387910（1<<62|6）的真实动画输入。native先记录ap:true，VM随后在选择消费者之前因活动transition报UnsupportedInputContext。这是共享VM过宽的上下文拒绝，与宿主epoch或点击坐标无关。

修复只放行非blocking活动转场下的timer-only选择：first consumer必须是Timer，排在它之前的属性动画选择集合必须为空；transition.waiting及PNA、已选择属性动画等未证组合仍保留检查。点击仅移除计时器及其type2登记，不消费转场type6、不finish位置动画、不推进PC；下次调度自然继续到原15和正文。此修复没有改旧合法journal事件序列，旧档续玩也可受益，不要求玩家重开J10才能点击该计时器。

原未经改写的AdvHD.cmv开场已在Rust回归通过：核对9905/10032/10046/10057完整原字节，从真实入口推进，之前B全部自然等待；PC10057等待208ms后提交一次输入，实际进入T10116和T10181。原码实验对间接变量5/6采用显式合成resolved值，而本真实资源回归由Runtime实际解引用，不混为同一证据。

## 真实资源构造场景

本轮三组仅本机导出的资源夹具使用原ANA039A.PNA st03/STILL frame3，原剧情不在仓库分发。完整重解码PC、原值、所有操作数字节在round114-recapture-cpu.log，封包SHA及CPU确认位置在round114-recapture-fixture-manifest.json。构造场景不冒称未经改写的商业剧情。

共同序列为16ms预加载、64捕获、67 type3/stage2/repeat0/8秒/[24,24,0,0]/mode0、46 st03位置80、65 effect36/style0/6秒/secondary0/mode0/空资源，再创建recap直接1.2秒、12 mode0/空callback。1200ms后再64，46位置160，再尝试65同effect36的2秒；原6秒clock仍继续。twice再等recap2直接0.8秒后二次64并再次尝试2秒65。inner则在首次再捕获后添加st03/RECAP group1线性位置[160,0,0,0]、8秒、repeat0/delay0及48 mode2/repeat override0/flag0/空callback。

CPU三组均确认只启动一次转场；第一次再捕获在tick75、progress0.2，twice第二次在tick125、progress0.33333334，源图确实变化且重复render稳定。旧转场统一在tick375即6000ms唯一完成，不按再65的2秒完成。根正文P为CO_01:2278/id0；inner真实Q为CO_01:10474/id1。相对根/B的2400/3200ms两相位中，前两组进度0.6/0.73333335，twice为0.73333335/0.8666667；P/Q完整图像非黑且不同。inner等自己的8秒位置控制器完成后才进入正文，转场完成不能替代该等待。

新增纯震动内层等待定向例不包含65，验证首次Z及后续Q的transition和finish均为None时scene_effect_history仍为true，自然结束再进入正文。它不导出为设备夹具。首次T准备帧/首次Z与同tick首P/Q的完整像素一致另有断言，避免只检查后续相位而漏掉首次呈现。

## 软件回归

最终工作区484项通过、0失败、108项外部样本测试默认忽略（round114-workspace-final.log）；实际启用合法资源的callback套件26项全部通过（round114-real-callback-all-final.log），未经改写的原开场PC10057定向例另1项通过（round114-original-timer-click.log）。VM 104项与native 43项是工作区子集，不重复相加。workspace all-target Clippy、ARM native Clippy及rustfmt通过。

native实际capture/compose/epoch/pacing/W缓存helper的独立harness15项通过，包含J10替换active.previous但保留目标/效果、旧版本None不改源、W预备帧单次消费及恢复T/W同帧；它有重复执行的既有测试，不当作15项新功能。纯震动history及首次T/Z像素断言均已并入真实资源最终26项。

首次全量callback并发运行曾为25通过/1失败，原因是旧fixture目录仅由PID、类型构成，两个并行测试领取同类目录而触发AlreadyExists。测试目录增加进程内原子序号，每个实例独立，不通过串行运行、忽略错误或删除另一测试目录绕过；修复后同样并行全套26项通过。原失败日志保留为round114-real-callback-all.log，未计为通过。

首个候选生产APK SHA256 f451a3843d289f19d3b1df585976d9271e6a150a43a15a2296fe7a9c261d27d2；测试APK SHA256 694e7081606901b2168a5a80b5e0c2627753b249f4637709948c8539b117c965。设备安装后分别核对远端指纹，具体实际验收结果以下文为准。

## 首次设备验收发现的相位发布竞态

首个f451候选在原开场快速点击到T4569/id5时，尚未到目标PC10057即出现Android“相位存档边界与当前等待不匹配”。原生按T→S→PS顺序发送，但宿主收到T后已允许点击；该次点击清除waitId，稍后同一旧边界的PS到达，严格校验误将已消费的通知当作新边界错误。该问题不能通过减慢测试点击或忽略所有不匹配通知绕过。

候选结果为0个完成验收阶段，现场归档round114-f451-diagnostic。保全后授权停止instrumentation，随后报告的Process crashed是这一主动停止的结果，不将其误记成原生程序崩溃原因。测试也补齐“运行失败/输入失败”的即时失败检测，避免只识别Probe failed而等待全程超时。

PS修复记录真实已消费等待的id及当时已知epoch，新T/W/Z或会话清理会清除该退休身份。只有当前wait已空、通知属于这一已消费id且已知epoch匹配时，才忽略迟到能力通知；其他id/epoch不匹配仍报错，不重新启用旧保存能力，也不吞实际Advance。实际生产helper的12项Kotlin生命周期测试覆盖真实T/S/PS窗口、错误通知、同数值id新epoch和重置隔离，完整Kotlin编译通过。原场景点击节奏未放慢。

修复后最终生产APK SHA256 13f5e35f580f781e0ea337467ac203efff8aa97ac4602d2c54f3b39def50da3f，最终测试APK SHA256 2d0764d63dbe5a979ee5e29824628bccf7e3551500221795beb199f440d80b21；f451/694e仅为前述失败候选，不混计最终验收。

第二次候选测试637be已越过PS竞态点，到达B10057，但在B发布、下一次poll尚未收到S时过早读取journal而失败；失败现场随后已显示完整J10，不能误记成生产版本回退。测试把读取移到既有208ms观察之后并在主线程读取，没有增加sleep或减慢先前正文点击。最终测试2d076的原开场prepare/cold两阶段均通过；原始失败证据另存round114-13f5-test637-diagnostic，不计入通过阶段。

原开场最终设备输入为B10057首次观察后232ms墙钟（既有208ms等待加主线程调度开销），此前ap:true为0；唯一计时器点击后到T10116、再单击到T10181。保存时宿主crossfade已清且overlay为空，但40秒位置动画仍活动、phase_available=true，实际通过PF保存P:CO_01:10116:17，并非等全部演出结束再用静态快照掩盖恢复。

本轮用户现场基线settings SHA256为c761c5e1cebd3ea2f690a8aea8d5bdc6060af1a0e1c01e8c11177b435022313a；与上轮147e并非仅XML序列化差异，gallery_flags_v1集合由1项增至8项。旧比较器未读set子项，已纠正说明；备份与恢复始终使用本轮c761原字节，不能回退上轮鉴赏状态。

## 专用 Android 验收

仅使用LDPlayer index10 advhd-runtime-qa-20261111、emulator-5574、ro.serialno=005e2fff。最终安装的生产13f5与测试2d076 APK均核对设备SHA；未操作Neko实例。最终21阶段全部通过：原开场2、三组新构造场景12、旧J9/J8直接冷读5、原slot103与存档轮转2。

三组分别完成prepare、cold-a、cold-b、cold-resaved，外部停止进程后重新读取；inner同时覆盖原P4暂停保存请求、PF发布及清除pending，冷读后自然完成自己的剩余等待再进入正文。主代理独立比对9对完整J10、1280×720 RGBA、时间及终点，均一致，各组A/B画面不同且非黑。实际引擎毫秒（A/B/再存）为text 2496/3360/2752、inner 2448/3344/2944、twice 2464/3360/2656；这是PF实际发布时刻，不把配置2400/3200ms写成设备精确采样时刻。证据为round114-independent-audit.json与round114-screens。已人工查看twice冷读B图和原开场冷读后的画面。

PS生命周期测试可在完成Android Kotlin构建、已缓存项目编译器后运行：`& platforms/android/tests/Test-PhasePublicationLifecycle.ps1 -JavaHome <JDK17目录>`。脚本提取实际生产helper并与测试一起编译，不复制一套测试实现；本轮独立runner执行12项通过，日志round114-phase-publication-runner.log。

旧档验收在前两组J9通过后，ldconsole list2一次未返回唯一目标实例，身份guard在下一阶段操作前中止。保留原driver异常日志（当次失败list2原始输出未落盘，不能进一步断言其内容），重新只读核对index10名称与005e2fff并保存完整返回后续跑余项；没有放宽实例检查、误操作其它模拟器，也不把一次连续运行与恢复后累计通过混为一谈。

旧round113四份J9（transition-first、shake-first、inner、active-capture）及round112 J8 pure-b使用原saved-b直接冷读，均通过；没有重做prepare生成替代档。主代理将这些五对与原开场slot125一对单独比对，完整journal、1280×720 RGBA及非黑检查全部通过，原开场JPEG也一致。与本轮新九对合计15对，记录round114-independent-legacy-original-audit.json；旧档来源、fixture SHA与journal记录在round114-direct-old-provenance.json。

最终累计21阶段于2026-11-14 14:18:22通过；round114-final-pipeline.json明确single_uninterrupted_process=false及身份检查中断的续跑段。原slot103 PC-only冷读通过；自动和快速各写6次均只保留最新5份完整记录，其它存档未改，见round114-save-rotation.log。

最终清理于14:19:31完成：保留已验收13f5生产APK，移除测试APK和十个本轮私有测试目录；原settings c761与save dc3d恢复到本轮开始的完整原字节。18个原版资源封包SHA、名称/大小/时间/权限一致，原外部文件及13张截图的字节和元数据不变，资源指纹缓存不变；cache/proc_auxv原SHA恢复且无新增缓存文件，本轮tmp无残留，原tmp条目保留。详见round114-final-cleanup.json；Neko未触碰。

## 剩余范围

本轮活动重捕获仅开放已证实effect36/style0/mode0/空资源及上述组合；其它效果、遮罩、非零capture模式仍需原处理器证据。截图修复只开放非阻塞转场下选中timer-only的输入，不扩大到未验证的PNA/属性动画交叉选择。W复合等待已修正合成缓存旁路并做软件回归，但未逐组完成Android端验收。原商业存档互通、任意对象全量快照、精确音频游标和其它引擎版本不在本轮完成范围；回想继续跳过。

round115：在同一 AdvHD 专用实例复验原资源构造的 PNA 回调。更新旧测试，等待异步相位存档落盘，并以当前未支持的 J11 检验版本拒绝。正文 T 与清空正文后保留的 W 分别落盘，外部停止进程后冷读，完整 journal 和重新编码的缩略图一致，按预期点击返回原剧情。此例覆盖 J10 回调保留等待，活动转场与 W 同时存在的组合仍需专门验收。测试前的存档和设置按字节恢复，临时夹具和测试 APK 已移除。
