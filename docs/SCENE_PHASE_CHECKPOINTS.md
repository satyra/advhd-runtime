# 活动场景与纯演出相位检查点（round112）

后续J9对限定震动/转场混合组合的扩展见[round113记录](MIXED_SCENE_PHASE_CHECKPOINTS.md)；下文的J8限制与历史验收保持原含义。

2026-11-14；调查基线300214b。本节分别记录原处理器证据、自有Runtime支持范围与设备验收，不能将独立codec实验写成原GUI完整存读档。原EXE SHA256仍为f3826cfc878aec4fee75b624fd8b04245e5bd26b915f6ca78836dfa8ae9c59b1。原程序、资源、完整原值记录和Unicorn脚本只留本机。

## 原震动保存：直接实跑

原父保存4816A4调用499470；场景保存4995CB对scene+24调用51D500。此调用链为反汇编证据。51D500/51D590则在本轮直接执行，活动震动往返60字节：一个LE u32活动标志；clock的七个LE u32（剩余repeat、running、elapsed、duration、started、delay、delay elapsed）；type、stage、controller+58三个LE u32；四个原样f32幅度。clock位于controller+5C，controller为scene+24；type/stage在+50/+54，四幅度在+7C。+58在已测处理器路径为0，但不扩大为所有组合的已知含义。非活动分支只写4字节零，不保存陈旧震动参数。

三组人工状态分别为repeat0/elapsed375、repeat2/elapsed975、repeat0/elapsed999，duration均1000，type3/stage2、幅度[20,20,0,0]，+58为0。原codec恢复后用原515AF0推进1、16、608、1000、1、999、1、1000ms，原对象与恢复对象逐步clock字段、完成事件全部相同，各仅发一次(14,%Quake%)。流读写和事件投递为显式sink/source，字符串与分配沿用前轮替身。没有运行原窗口、音频或GPU。

0x67仍沿用既有25字节布局：u8 type、u8 stage、i16额外repeat、f32秒、4×f32、u8 mode；模式0不登记等待，模式1/2登记type14及%Quake%，其中队列field64分别为0/1。0x68为一个直接u8；00只清剩余repeat，保留本周期进度，不直接发完成事件。既有原脚本参数与callback交叉证据见WS2_SCENE_SHAKE.md、CALLBACK_SHAKE_STOP.md；本次codec实验不扩大opcode参数支持范围。

## 异步转场：独立codec实跑与父链限制

独立原4281E0/428130可保存/读取64字节：先保存对象+24的七个clock u32，再原样保存对象+00..+20九个u32。两个直接实验分别覆盖1000ms转场elapsed375和delay300ms已过125ms；恢复后推进1、16、159、450、375、1000ms，原427F70产生的17个对象u32逐步一致。实验对象为构造的控制器，不包含GPU合成输入。

原场景51D500/51D590没有序列化controller+8的活动转场指针，也没有调用上述独立转场codec。不能仅凭独立codec存在，声称原商业父存档保存了活动异步转场；其它图层、快照或缓存路径是否使完整GUI读档重建演出仍未知。自有Runtime若支持此能力，应保存或可确定重放其合成源、目标、mask、几何、时长、elapsed和完成通知归属，不把它归为原商业格式兼容。

## 随机状态和呈现次数

直接执行原515BB0/515EE0，type3、stage2、幅度[20,20,0,0]且clock完全不变，随机替身先给[0,19]得到[-10,9]；再次绘制给[19,0]得到[9,-10]；重置随机位置为[0,19]才回到相同f32位模式。每次符合stage的绘制消耗两个随机数，绘制后临时位置恢复为零。clock相同不足以确定震动画面；原scene codec本身也没有保存CRT随机源。

自有重放必须保持随机状态与实际绘制次数，保存请求不得为缩略图额外采样一次震动。采样、冻结RGBA、journal端点及后续随机状态必须属于同一呈现；quiet重放也应执行产生该状态所需的确定性绘制计算。这个契约是Runtime自有策略，不代表原CRT种子或原逐帧GPU画面已复现。

原clock+1C首tick guard不在七字段codec内。本轮专门设置全局首帧cap为2ms，保存elapsed375且guard1的运行clock，恢复guard自然为0；随后同给16ms，原对象到391、恢复对象到377。此差异是原428830实跑，580B40转换亦为原码。正常往返比较使用高于delta的明确cap，不能把通过结论推广到任意首delta。自有Runtime继续自身确定性时钟轨迹时，应保留或重放自身guard，而不是照搬缺失guard后的商业codec行为。

## 无正文边界

本轮在没有type0正文等待记录、没有E6的人工根对象上执行原4815F4..481640父保存切片，根PC12345、正文对象、调用帧尾指针和等待数均不变，保存根身份与PC成功。这证明该切片的根序列化不依赖已发布正文；没有执行完整481000或GUI菜单，不证明原GUI允许任何纯演出时刻保存。

自有Runtime最小可验证边界应为共享调度循环内的可呈现场景相位，有明确script/PC及单调phase ordinal，不强造根T或虚假输入等待。timer、PNA、阻塞shake和transition需继续真实剩余等待；没有正文时保存不得自动消费输入、强制结束effect、推进到下一正文或借用上一个T的冻结画面。任意Lua/影片、未确认参数和交叉等待不因这项契约被开放。

## 本机证据与待补充范围

本轮原码证据为D:/codex/analysis/round112-scene-codec-oracle.py/json/log、round112-shake-rng-oracle.py/json/log、round112-clock-boundary-oracle.py/log、round112-clock-guard-oracle.json、round112-no-text-save-slice-oracle.json；调用链和codec反汇编为round112-scene-disasm、round112-scene-xrefs、round112-scene-codecs-disasm的py/txt。round111-save-*和round107/108原oracle作为已标明的基础继承。

上述原码实验不等于Runtime或设备验收，也不证明商业完整快照、准确音频游标、其它版本或真机兼容。实现、真实资源与设备结果分别记录如下。


## J8 实现契约

J8 是 Runtime 自有确定性重放格式，不是原商业存档格式。J1–J7 保持原有开关、事件及恢复策略。旧的无journal、仅PC存档通过J7契约恢复并在该会话继续保存J7；重新开局才建立新J8会话，显式J1–J8轨迹不升级或改写。正文相位继续使用 P:script:PC:id:ordinal；纯演出仅对真实已发布的动画输入边界 B 提供 Q:script:PC:id:ordinal，不创建虚假正文或虚假可点击等待。

保存请求在共享调度边界采样。震动使用最近一次实际绘制得到的变换；保存渲染不再调用随机源。J8 修正普通正文等待中类型3震动只推进时钟却未绘制的问题，沿用已验证的类型3偏移公式和现有绘制节拍。独立异步转场纳入正文等待的活动条件，不再依靠其它动画或计时器带动时钟。转场目标相位通过原捕获源、当前目标、已解释的效果与当前进度合成；mask 分支保留同一接口，但设备支持范围以实际测试效果为准。

纯演出冷读呈现 Z→PF→恢复完成，不伪造 T。PF 的冻结无损画面和完整 journal 对应同一采样；只有收到匹配响应才写入槽位。历史保存决策在重放中消费但不重写旧槽。暂停菜单中已排队的请求允许当前已记录 tick 完成到下一个采样点，避免请求先被输入轮询接收后永远等在暂停时钟。旧根正文退出可采样范围时发出无 journal 身份的 PE 能力失效通知，拒绝在途请求，禁止退回陈旧 T 保存。

同时活动的场景震动与异步转场仍明确拒绝相位保存；普通动画内部等待循环与活动震动的联合推进/绘制节拍未经验证，也明确拒绝。无真实 B/T 边界的任意纯演出、精确音频播放游标以及原商业完整存档互通均不在当前已验证范围内。拒绝不等于已实现，未知组合不会保存一张缺少效果的底图冒充成功。

## 已通过的真实资源 CPU 子集

本轮构造夹具保留原资源，商业封包只导出到本机round112-scene-fixtures；最终两个测试覆盖以下三类并全部通过。失败的中间版本另留本机，不计作通过。

ScenePhaseShake复用CrossNewShake；仅在ANA039A子脚本补上既有已验证st03真实PNA load及STILL frame3、fraction0、flag0、duration0/mode0，用以保留静态可见图像；不附加position动画或等待，旧CrossNewShake不改。CO_01根T2278 tick0，源PNA2秒callback在tick125启动type3/stage2/repeat0、duration6秒、振幅[24,24,0,0]、mode2震动；callback PNA等待B55在tick500发布，T79在tick875发布，随后CO_01 T2323。root相位tick200/250（3.2/4.0秒）为真实1280×720非黑图，FNV1a64为44673077b04874f1/7e9ef874229fc20e，完整像素不同；同一phase的render重复调用两次像素完全相同。此范围观察226次活动root相位，含同tick调度点，不当作独立帧数。

纯演出直接复用PnaInputBeforeText的既有已验证参数，CO_01尚未发布任何T。初始CO_01:106和396的B仍在日志中；本次取样目标明确限定实际CALLBACK_TEST:29所发布B的id，不把前置B混称callback。目标B在tick125，旧st03 PNA6秒，新st02 PNA12秒/mode2/callback空；不输入，自然到callback T53 tick875，再返回CO_01 T2278。目标相位tick200/650为B后1200/8400ms，1280×720非黑图FNV1a64为7c1a07907e65ff5f/e71c56970e851b71，完整像素不同，同phase重复render相同；共750次目标相位观察。早期tick200/250同图只是较短取样跨度，不能据此宣称PNA状态不推进；最终宽跨度可见差异已验证。

首轮shake夹具在源PNA结束后是黑底，后轮补真实静态图层。随后CPU发现普通root idle的type3未产生震动变换，本轮主代理已在J8范围修正呈现路径，v12才取得上述不同shake帧；旧版本行为与设备验收由主代理另记。失败尝试、参数组合拒绝和巨大向量断言日志均保留本机，没有当作通过。

三类导出SHA及时间线在round112-scene-fixture-manifest.json。独立effect36/mode0转场曾暴露正文入口强制等完6秒的问题，以下原处理器实验支持对应修复；独立codec本身不足以证明这一行为。

## 原 mode0 后正文派发：新增直接实跑

round112-mode0-text-dispatch-oracle实际执行原463A00，参数为effect36、style0、primary6.0秒、secondary0、mode0、resource空，所有参数槽tag4直接值；处理器不登记转场等待。随后以原427EC0/427F10建立独立同6秒控制器、原427F70推进到elapsed375，分别执行原457860正文处理器和原471900→457860完整派发。两条路径都提交正文并登记唯一type0、%Message%等待；转场对象17个u32前后完全相同，elapsed仍375，未调用515AF0、427F70或428830。

该实验直接证明原处理器和派发器没有在正文入口强制跑完活动转场。场景apply4990A0仍为继承替身，故控制器由原构造器明确另建；参数解码4E0320返回准备好的向量、4715D0 fast-skip禁用，文字renderer4B08B0为waitbits1替身，其内部窗口/GPU行为没有实跑。不能将这组证据写成原完整GUI在正文入口绝无时间流逝或窗口动画。

CPU独立异步夹具真实解码还确认CO_01@2220是原14正文，不含66显式等转场。共享Probe旧adapter在14入口无条件drain活动转场，曾使mode0首T延后到tick375；此为原处理器实验之后按J8限定修正的宿主简化，最终通过证据见下节。

## 最终独立异步转场 CPU 验证

最终round112-scene-phase-cpu-final.log的两个ignored真实资源测试均通过，实际覆盖shake、pure与独立异步转场三类，不把三类重复加成三个Rust测试。前述v12仅部分通过的记录保留为修复过程，最终范围以本段与本轮设备验收为准。

ScenePhaseTransitionAsync不登记PNA、timer或callback等待：CO_01@1256直接跳到原已知指令边界10269；64 capture@10269、46 st03位置x80@10271、65@10296、06返回2220。65完整参数为i16 effect36、u8 style0、f32 primary6.0、f32 secondary0、u8 mode0、空资源字符串；采用已验证VerticalCrop，未开放effect5/mode0组合。补丁终点按原decoder下一指令边界选择并零填充，不能跳到任意非指令PC。ANA039A内复用与shake相同的真实st03 STILL frame3，可见capture与目标图确实不同。

最终根T CO_01:2278在tick0发布；tick200/250相位的progress分别为0.53333336/0.6666667，即root后3200/4000ms。每个相位重复调用target render两次，完整像素相同；用真实capture和目标按VerticalCrop合成的两张1280×720非黑画面完整像素不同。没有其它活动timer/PNA/callback时，转场时钟仍持续前进；到tick400才提交一次根正文输入并进入CO_01 T2323，不靠提前结束演出来获得保存点。

最终三类六个封包SHA、完整本机文件名及时间线在round112-scene-fixture-manifest.json。独立转场opening SHA256为35a551d3a8c8a9360436cc723d621bb395d4fd7cfe58c1c12b132d2d6e7cf4d7、calls为99938845e90cb5f51df18248533c1066bab73d1ae71788f91918f08c33d4288e。该CPU结果不代替Android冷读、旧档兼容或原完整GUI存档验收。


## 软件回归

本轮最终工作区476项通过、0失败、102项按默认条件忽略；显式提供本机合法资源后，完整real_pna_callback套件21项通过（这是被默认忽略的子集，不能重复计入474）。workspace all-target Clippy及ARM Android native Clippy通过。bridge的暂停请求、Text/B同数值id类型冲突及晚到请求隔离共10项本机harness测试通过：直接提取生产函数及同一仓库测试执行；不冒称这些Android条件编译测试由host workspace自动运行。

保存请求竞态在移除修复的同一harness上可复现失败，修复后通过。普通正文根的退出通知PE在quiet重放中过滤，不进入journal；只有匹配Text根才清掉请求和能力，不能误清同数值id的新动画B。转场的初始T通过同一源图、目标和进度先合成再发布，缓存只消费一次，防止先显示raw目标再回到进行中的转场。


## Android 候选包验收与诊断过程

本轮仅使用 LDPlayer index10 `advhd-runtime-qa-20261111`、ADB `emulator-5574`、ro.serialno `005e2fff`。候选应用APK SHA256 `355ffc102d5960209927933d8211d6d08b0141e2429f8920f256ad449b95c799`，震动、纯演出及旧档回归使用测试APK `854083eb31bf2714d1adefd3576894ac7830ed9a0429cd1b5ee1be0185d1cb3e`；转场改为逻辑时钟取样后的测试APK为 `567320491acedaa610f2448489836b39fb43847378dcc405f3b8db426e4c4e6f`，生产应用相同。

候选355f包震动四阶段通过：prepare保存A/B、分别外部force-stop冷读A/B、冷读A后再保存第三槽并再次外部force-stop冷读。实际root相对相位为3248、4016、3632ms，均在活动区间；主代理独立比较三份完整J8与1280×720 RGBA，保存和恢复逐字节/逐像素相同。A/B画面彼此不同；prepare的剩余等待要求至少8484ms，实测10381ms，之后到CALLBACK_TEST:79、CO_01:2323及3301，输入计数通过。

候选620e首个prepare未通过的原因是测试在两相位之间同步编码PNG/截屏导致错过第二采样时间。最终测试仅在PF回调冻结Bitmap、journal和JPEG字符串，等采样与等待/输入断言完成后再集中写证据；不把截图写盘耗时算成演出错误。候选证据独立保留，不计入最终包通过结果。最终屏幕截图标注final-screen，仅作为结束状态；保存时刻凭原子冻结RGBA核对，不能把事后截图冒称PF瞬间。

## 异步转场早期黑帧的精确采样澄清

本轮355f包早期转场prepare两张存档全黑，最初被怀疑为静态PNA、Lua或宿主呈现问题。后续真实夹具CPU精确复算已排除这一结论：64 capture时STILL尚未收到首次PNA tick，捕获源图本来就是纯黑。此前CPU仅断言source与target不同，并在progress超过0.53后验证画面差异，不能据此推断捕获源图非黑。生产Runtime未因这次误判修改。

round112-transition-exact-progress-final-cpu.log直接记录Capture非黑像素数0；Windows默认无Lua窗口的首T原始render也为0。后续目标图非黑像素470315，包围盒为包含端点的(80,2)..(1279,652)。对同一真实source/target按已验证effect36 VerticalCrop重算：progress0、0.4、设备失败A的0.43733335和B的0.51200002都恰为纯黑，FNV1a64均52bda05e66a4a325。此时全黑是合法合成结果，不能据画面相同判定时钟或恢复失败。

同一对source/target在progress0.53333336时出现3729个非黑像素，包围盒(80,0)..(165,78)、FNV1a64为105cdccef10db801；progress0.66666669时出现425080个非黑像素，包围盒(80,0)..(1279,585)、FNV1a64为47d66b84b2e08a23。最终CPU测试显式断言前述早期样本应黑、后半两张应非黑且完整像素不同，并保留同phase重复render一致检查。

设备两次wall等待名义3.2/4.0秒，实际root逻辑elapsed为2416/2864ms；加上原Lua开窗先推进208ms后，转场progress分别是(2416+208)/6000=0.43733335、(2864+208)/6000=0.51200002。设备验收应根据实际journal时钟/转场进度采样，不能把wall sleep直接等同于已推进的逻辑时长。需要视觉不同的两点，应实际到达已验证的后半进度；早期合法黑帧仍可用于精确journal和剩余等待检查。

ARM与真实Lua的附加证据为round112-arm-lua-transition-result.json及stdout：测试ELF SHA65bdf533b224897243fa25a1d6b0137699a04b43a02d42edeb9062084043d3ae在专用LD10、包UID10050实际执行，1项通过、exit0。共享core首T在tick13，回调提供的原始目标render非黑470315像素；root后200/250tick的真实progress为0.568/0.70133334，两张后半相位通过。这里首T回调的render是目标图，尚未经过native的capture/target转场合成；不能将“原始目标非黑”当成“早期native合成T也必须非黑”的证据。该ARM测试没有运行Kotlin存档冷读，也不扩大其验收声明。设备代理已移除测试ELF与临时目录。


候选355f包纯演出四阶段通过，目标始终为真实CALLBACK_TEST:29的Q边界。A/B实际相对B时间1280/8320ms，冷读A后再保存为1808ms；主代理独立核对三对完整J8及1280×720 RGBA完全一致。A/B画面不同，prepare要求自然剩余等待至少2180ms、实测4079ms，之后到CALLBACK_TEST:53、CO_01:2278/2323/3301，未额外消耗动画或正文输入。

其中cold_a在真实原P4页调用保存，PF提交时菜单仍打开，原refreshSettingsData委托回调计数1、pending请求已清空，返回剧情后自然等待与后续文本通过；这份P4内新档也经过再次外部force-stop冷读。单纯编译或harness不替代这项实际菜单验收。

上述采样澄清及原始目标/合成图的区分更新后，对应Rust测试已通过rustfmt，完整真实资源callback套件21项全部通过（0失败、0忽略），日志round112-real-callback-all-current.log；精确进度定向复算另见round112-transition-exact-progress-final-cpu.log，不将子集重复累计。原六个导出封包与指纹未改变。


## 旧 PC-only 存档回归修复

候选355f在原slot103（CO_01:2278、无journal）的实际恢复中报错`phase requires a published root wait`：历史PC seek跳过了动画边界呈现，却进入新的AnimationPhase路径。最终`Journal::new_session`仅对空journal且目标PC大于0的旧seek使用J7，使恢复与该会话后续保存保持同一旧契约；不以忽略缺失root的方式生成不可重放的J8。空新开局仍J8，显式J1–J8版本不变。新增版本选择矩阵及J7快照再次重放测试，native共37项通过，包含在上述workspace总数中。候选355f的成功记录不代替修复后的整包复验。


## 同编号边界的保存请求身份

复核发现真实初始动画B396与后续正文T2278可以同为id0。旧协议只有数值id，晚到的B保存请求可能在T相位被接受，再触发Android请求PC不匹配。生产`wait_scene_tick`的定向反例在修复前失败。宿主协议现在为每次真实T/Z发布分配进程内单调epoch，重复visible通知不重新分配；PS、PF、保存请求及PX均带对应epoch。输入收取及在途请求必须同时匹配id与epoch，拒绝响应也只取消对应请求，排队点击不能越过边界。epoch不进入journal，不改变J1–J8重放身份；冷读由本次重放发布建立新epoch。设备跨边界拒绝与正常保存回归见最终验收，不把helper通过等同于UI实测。


## 最终包的新场景验收

最终应用APK SHA256 `a26f385a9315cfae3cba7143ffba606783252b018d626420e26667a505f969e6`，测试APK `f3dd4aa5474bd1c9dc2c54bcd44069ea4f5f29cc557615c26291e09010994085`。安装后从设备实际包路径核对SHA。355f、30e3候选结果已独立归档，不计入以下结果。

三类场景各prepare、cold-a、cold-b、cold-resaved四阶段，共12阶段通过；三次cold-a均在恢复相位后继续采样第三槽，再外部force-stop冷读第三槽。主代理另行核对9对完整J8日志、端点和1280×720 RGBA逐字节相同，三类各自A/B画面不同且非黑。核对记录为round112-independent-audit.json，设备原始记录在round112-screens，阶段清单round112-device-results.json。

震动实际根正文相对相位A/B/再保存为3264/4032/3632ms；prepare自然剩余等待10032ms，要求下限8468ms，随后CALLBACK_TEST:79、CO_01:2323/3301均通过。cold-a再保存后剩余等待10414ms，要求下限8868ms；其余两次冷读也通过相应等待下限和输入计数。

异步转场实际根正文相对相位3248/4016/3376ms。prepare按照实际PF日志时钟选择取样：A依次2224→2992→3184→3248ms，B为3824→4016ms，只有达到目标的样本用于A/B差异断言，每次中间请求与覆盖均限于测试自有槽并记录在journal。四阶段点击普通正文后到下一句分别197/188/232/252ms，没有错误耗尽活动mode0转场；后续CO_01:2323/3301及输入归属通过。

纯演出真实CALLBACK_TEST:29 B边界的A/B/再保存相对时间1264/8288/1792ms。prepare自然剩余等待4139ms（下限2212），cold-a再保存后10741ms（下限8708）；其余冷读也满足剩余等待，随后CALLBACK_TEST:53、CO_01:2278/2323/3301通过。cold-a在原P4菜单仍打开时完成PF保存，原refreshSettingsData委托调用1次、pending清空；退出菜单继续原等待，这份菜单内新档又经过独立force-stop冷读。无正文时未创建虚假T或额外消耗输入。


## 最终包旧档兼容与轮转

直接注入原round111的J7槽83/86（早期相位及较晚多P轨迹）及原round110的J6槽95/97（活动根正文及callback正文），没有在新版重新prepare替代旧档。四次外部force-stop冷读、后续剧情及不改写旧槽断言均通过；主代理独立比较四对原journal与完整1280×720 RGBA逐字节相同，记录round112-independent-old-final-audit.json。J7宿主epoch能力不进入旧journal，J6保留原PS=false协议。

原用户slot103无journal/无entry的CO_01:2278旧PC-only恢复通过AFTER_OLD_OPENING验收，复验修复了355f实际崩溃；该类恢复会话继续使用J7，不把旧存档伪装升级为J8。自动和快速存档各写6次、各保留最新5槽、其它用户槽不变的轮转回归通过。对应日志round112-after-old_opening、round112-save-rotation；具体文件名见round112-final-pipeline和最终结构化验收清单。


## 最终跨边界验收及总计

第19阶段实际保留CO_01:396动画B0的epoch2，等同进程CO_01:2278正文T0发布epoch3后，经既有nativeSavePhase发送旧epoch保存槽79。既有nativePoll实际返回一条M后精确`PX\t79\t2`，槽79未写、正文身份及输入次数不变。该测试直接观察native通道，未将PX交给Android旧pending请求UI处理，因此不把它扩大成该UI竞态的设备验收；Kotlin已按epoch匹配pending及排队点击，该部分通过编译和代码复核，本轮没有注入UI旧pending的专门设备反例。

同一阶段随后通过正常Android saveCheckpoint以新epoch保存槽80。第20阶段外部force-stop后冷读槽80，完整J8、PNG冻结RGBA及JPEG与保存记录相同，按两次独立点击继续CO_01:2323/3301，未吞入或多消费正文输入。主代理独立核对记录round112-independent-capability-audit.json。

最终结构化清单为本机round112-android-qa-summary.json。同一a26f生产包、f3dd测试包20阶段全部通过：新场景12、原J7/J6直接冷读4、早期slot103和轮转2、跨边界请求及其新档外部冷读2。主代理独立核对的14对完整日志与RGBA为新相位9、旧档4、新epoch档1；这14对是有保存前后精确对照的冷读，不把另外的slot103恢复重复计作像素对照。候选失败及诊断不计入20通过数。最终验收范围仍限本样本已验证组合及专用模拟器，不等于所有参数、所有交叉等待或真机均已支持。


## 设备恢复与提交边界

最终round112-final-cleanup.json核对18个原ARC/CMV的SHA256、文件名/大小/日期/权限全部不变，原资源指纹及外部用户文件不变。原存档XML SHA256 `dc3d4a375ac9eb2ae7a7e41688bc3b0cb0d90d60154c2093e5185321c2de436b`、原设置XML `147e269d9646b465b40b44851f7081c91d1afb3e7f316a78b5b0aea50feaab35`逐字节恢复。8个本轮私有夹具已移除，private files回到原空状态，测试包已卸载；cache/proc_auxv仍为原SHA，未新增或删除原缓存文件，/data/local/tmp本轮前缀残留为0，原有临时项保留。设备保留最终a26f应用，未操作Neko。提交只包含源码、测试和本文档，原程序、游戏资源、夹具封包及截图日志留在本机。
