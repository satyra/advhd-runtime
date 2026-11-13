# 回调内 PNA 可输入等待与冷恢复（round106）

## 范围与基线

接续152fde2。Android仍为唯一交付宿主，回想跳过。此次重点是回调内0x52 mode2且空callback的新PNA等待；不将所有未接入演出一次性标为支持。

当前缺口审查：回调入口仍显式拒绝window、capture、等待中transition/shake及parallel交叉；这些路径缺少足够原处理器交叉证据，不能只删除guard。已接受非正文输入之后的0x19自动存档marker还缺journal终点契约。PNA负duration、非零delay、关键帧转场和repeat扩展不属于本次范围。

已存在的mode1回调PNA等待与J4 mode2普通PNA输入共享注册队列；此前callback_active_context额外仅允许mode1，使同样的mode2组合在回调内被拒绝。此次需先复核原scheduler、52处理器和输入派发顺序，再按版本能力接入，不修改J1–J3的既有语义。

## 参数与原处理器证据

原0x52字节布局：NUL layer、NUL animation、LE f32 duration、LE i16 repeats、LE f32 delay、u8 mode、NUL callback；没有间接数值mask或额外flag。名字沿用展开/资源解析契约。此次原码参数使用old/new图层、pna动画、0.24秒（3E75C28F）、repeat0、delay0、mode2、空callback；旧不可点击PNA对照为mode1。准备后的原参数向量每项16字节，值在项内+8。

原EXE SHA256 f3826cfc878aec4fee75b624fd8b04245e5bd26b915f6ca78836dfa8ae9c59b1。新本机round106-callback-pna2-wait-oracle-wstring-v2执行471900调度、460E90处理器、4565C0返回、46C3A0/46C520调用栈、51FFF0/520210登记、5204C0阻塞判断、520600完成匹配及47283D/472767输入选择与消费。wstring长字段采用正确+16长度/+20容量、容量>=8为heap的契约。

边界替身明确保留：scene lookup返回构造PNA层，4D5690只返回播放准备成功，43F910追加到真实消费者队列，正文渲染返回等待位。自然type10是显式注入，仅证明调度和匹配；不是原程序PNA时钟、真实图片或OS输入验证。后续实际PNA播放由Rust真实资源构造及Android补充。

已证实新PNA自然type10只移除自身登记；旧正文/旧PNA仍阻止回调返回。提前输入按可接受登记先后：旧正文或旧mode2优先，旧mode1不接输入则消费新mode2，同时旧mode1仍阻塞。所有阻塞解除后才恢复caller。PNA的repeat与属性动画48的repeat不是同一字段；本轮PNA保持repeat0/delay0，不因混合属性动画重播测试扩大参数支持。

## 实现与验收

生产仅调整共享VM的callback PNA模式约束：mode1继续允许，mode2须已启用PNA输入能力，空callback；mode0/3和新非空callback仍拒绝。J1–J3未启用该能力时继续拒绝，J4使用既有登记、输入和轨迹，不增加格式版本。旧不可输入mode1等待不消耗手势，新mode2解除等待后播放时钟继续。

真实资源构造两种入口：旧正文T2278先登记；或旧st03 PNA mode1先等待。根st02的2秒PNA产生callback，callback中52@0使用st02/st02_ANIME、12秒（LE00004041）、repeat0000、delay00000000、mode02、空串00，下一PC29；其后的正文resume53。所有名字来自既有原ANA039A.PNA图层/帧引用，构造脚本不冒称商业剧情自然使用此组合。参数与4份ARC摘要在本机round106-fixture-manifest.json。

两入口分别自然与提前输入共四条CPU路径通过，旧正文输入优先、新mode2输入跳过旧mode1等待，随后进入callback T53并返回CO_01的2323或2278。此组合没有W:false事件，测试不人为制造W冷读点。Android已覆盖实际旧T、嵌套B、callback T和返回T边界，结果见下文。

首次测试错误把开场57个非callback AnimationTick纳入callback时间基准，导致固定tick断言偏移；改为沿用已有callback测试的Tick/EffectTick计时后通过，未修改生产调度或放宽等待预算。首次错误摘录从工具输出恢复，明确不是完整原日志：round106-initial-test-failures-excerpts.txt。


### Android观测夹具的遮挡问题

首组旧正文+提前输入的5阶段设备验证通过。第二组旧PNA夹具进入callback T53后，左半ROI没有变化；完整失败日志与截图保留，不能把正文推进当作演出通过。独立实读ANA039A的4帧均为1280×720且921600像素全部alpha255；后加载st03按原图层顺序覆盖st02，旧PNA结束后停留的frame3遮住了仍在播放的新PNA。真实帧key配置的bank时钟在2400/6000/9600ms为frame0/2/3且running=true；这项明确是Rust时钟证据，不冒称直接读取原场景内部状态。

只修改新构造夹具：0x46 SET property0、mask0、values[640,0,0,0]将st03右移，露出左半st02；旧mode1等待由3秒改为6秒，根callback仍在2秒发生，便于在真实设备保存后仍在旧等待未结束时点击。0x45是GET，未将其当作设置指令。原round94夹具与生产渲染、PNA时钟不改。新夹具已重新完整验收，失败初稿不混入通过结果。


## 自动回归结果

工作区452通过、0失败、94项外部样本测试默认忽略。VM全套263通过/0失败/1忽略是工作区的子集，不相加。实际启用的真实资源callback套件13项全部通过，其中新增组合用例内部覆盖4条路径，另有原图片不透明度/时钟证据用例；默认ignored不冒称已运行。fmt通过，工作区all-target Clippy通过。首次最终Clippy指出像素alpha检查应使用as_chunks::<4>；按工具建议修改测试迭代写法后Clippy和该真实资源证据用例复跑通过，未改生产行为。

含影片ARM64 APK SHA256 c4e3f6fe7f1f76f02b9ff7d994101a43b1b36013217741764421c0314da26fb1，生产代码在fixture修正前后相同。日志round106-workspace-final.log、round106-clippy-final-fixed.log、round106-real-callback-all-visible-final.log、round106-overlay-final.log及round106-build.log。

测试隔离修复：AnimationCheckpointTestSupport和CallbackInputScenario创建临时资源目录时跳过隐藏文件，避免把用户的.advhd-resource-fingerprint-v1符号链接到内容不同的夹具目录而被重写。新fixture拥有自己的缓存；设备每阶段核对原缓存SHA未变。此项仅修改仪器，不改生产指纹策略。


## 最终专用Android新组合验收

同一c4e3主APK，仅LD index10 advhd-runtime-qa-20261111 / emulator-5574 / ro.serialno005e2fff。旧正文+新PNA、旧mode1 PNA+新mode2分别自然/提前，4场景共18阶段通过；14次外部force-stop独立冷读覆盖旧T（正文场景）、嵌套B29、callback T53、返回T。没有虚构W阶段。

14对存前/冷读J4完整字符串和冻结图hash一致；主代理另行读取14对无损PNG，1280×720 RGBA所有像素一致。各存档JPEG与发布边界图压缩结果逐字节断言通过，直接冷读不改写原记录。证据round106-independent-cold-audit.json及round106-callback-pna-screens各JSON/PNG。

旧正文场景：先一次正文输入，再一次PNA输入；提前后B至callback T约407/461/464ms，自然约10756–11195ms。旧mode1场景：提前输入只移除新mode2，旧等待仍保留；实际输入后至callback T为3287ms（prepare）/3406ms（cold B），不是立即越过旧等待。自然B至T约11647/11915ms。提前路径在callback正文保留时持续4.4秒采样，至少两种可见左半图像，冻结存档图不变，未重新登记输入。

每次返回源正文后等待300ms不自动跳页，单次正文输入只前进一页：旧正文路径2323→3301，无旧正文路径2278→2323。J4中picture决策提前恰一次/自然零次，文本决策按旧正文是否存在分别2/1。检查点仍是已发布边界，不是任意时刻动画相位或音频游标快照。


## 既有存档兼容回归

round99原J4 XML直接注入冷读，没有先保存成新版；混合属性动画48的repeat0/1两组均通过T90/W88/after89的J4字符串、冻结全图与JPEG。最终hash分别1115733386/−1543400927，原语音保留、正文8秒不被误消费、PNA图片继续、两次决策及下一原正文PC2323通过。repeat0源XML SHA256 5100dd9e5e4c08d9c63f7368533746ce6dc0fcd1c34120d3eb17b2e315e7bbf9；repeat1为0296c2fe30b0cd3e247a3abf258c29d4529d3ae23897c68a155e9aa98dd19198，源字节未改。证据round106-legacy-j4-results.json及各仪器/设备日志。

这两组是旧J4事件兼容回归，不将其标成新callback mode2的商业自然剧情证据，也没有扩展52 repeats支持。


最终同包代表回归：安娜前14页与外部force-stop冷读、用户未改root的原开场槽103、6次自动及6次快速写入各只保留最新5份且其它档不变，全部通过。AFTER资源仍使用隔离合法补包，未修改原18包缺档目录。本轮不重复上一轮1453页完整验收，不扩大到全设置/影片/所有主线/真机帧率。

## 后续仍需证据的缺口

- callback与消息窗口、capture、transition、shake及parallel的交叉调度仍未接入；需原处理器实验和统一时钟/等待边界，不能简单移除保护。
- 已接受非正文输入后的0x19自动marker尚无完整journal终点恢复契约；现继续拒存该未验证状态。
- PNA非零delay、负duration、关键帧转场、重复精确AnimationKey等既有限制未在本轮扩展。
- 当前验证的是合法原资源上的构造组合和已有自然剧情代表，不证明本游戏所有自然分支或其它AdvHD版本兼容。回想仍跳过，完整任意时刻快照与商业原版存档格式仍未支持。


## 清理与设备保留

round106-final-cleanup.json已核对原两prefs/普通存档逐字节恢复（SHA分别dc3d4a375ac9eb2ae7a7e41688bc3b0cb0d90d60154c2093e5185321c2de436b、ff56725254bc349db01f1c659a0a155253308e0d63f278fcda9a0f9d94797a8f），私有files为空，测试包/隔离资源/夹具清理，114个新增外置产物移除。原18封包SHA与元数据、原13截图SHA不变，原缓存172d74dc2852cec6365fe9d0c2e473bfd6a02df166032e8b169b9303832c49e3保留。最终主APK回读与c4e3完整SHA一致；Neko未触碰。本机analysis保留证据，原版程序、脚本、资源、商业存档与截图均不入Git。

## round107 后续更新

上述round106缺口现按限定参数推进：callback首批可越过旧transition/shake等待，yield后恢复阻塞；接入16关闭[0,0]/[0,1]、64 capture模式0及已确认65/67组合。非正文输入后的19自动marker新增J5 A终点和原子画面/轨迹绑定，旧J1–J4不改写。原处理器证据、设备冷读与剩余边界统一记录于[交叉等待与自动存档恢复](CROSS_WAIT_AND_AUTOSAVE_RECOVERY.md)。parallel、任意Lua窗口动画时钟、同类effect覆盖、旧effect活动时的输入取消仍未因本次开放。
