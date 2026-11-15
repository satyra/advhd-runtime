# AFTER Runtime 真实入口与可恢复起点

本轮把原 AFTER 启动计划接到共享 Rust 场景执行器。这里记录原样本证据和 CPU/ARM 测试边界；Android实际验收见末节；完整五篇仍未验收。结构可解码、实际执行到正文、整段播放完成是不同的验证层级。

## 入口与存档契约

`advhd_probe::StoryEntry` 有 `Opening` 与 `After { selection: u8, permanent_flags: Vec<u16> }`。`parse` / `encode` 使用版本 token：`S1:opening`，或 `S1:after:<1..5>:<升序逗号分隔的永久旗标>`。After 的旗标必须唯一且在1000..4000内，并包含所选角色解锁位1007+selection。token保存的是启动前完整永久旗标快照；后续发现不能反写这个历史起点，否则重放不是同一次初始状态。缺失旧存档起点由宿主明确解释为 Opening；Rust不把空串当合法token。

`run_scene_probe_with_lazy_frames(files, scope, entry, ...)` 是共享入口。旧 `run_opening_scene_probe_with_lazy_frames` 原签名保留并包装 Opening。CO_01专有线性扫描、PNA固定帧断言和截断探针仍留在明确Opening分支，不给After套用。

After先执行 `after_gallery_launch_plan` 对原LegacyGame.lua、mainmenu.ws2和选定目标SHA门控。VM读取原Rio.arc/mainmenu.ws2完整正文，从PC0x556开始，数字变量99为selection，flags低1000全false，永久区来自快照。原白屏前导、0xFD、分支比较、0x0E清flags[0,1000)、0x0D清numbers[0,200)及0x07尾跳均真实执行，没有拼造替代脚本。尾跳前额外核对FD已经过、目标正确、两个低区确实清零以及永久快照保留。五目标的名称、SHA与原参数详见[AFTER_GALLERY_PARAMETERS](AFTER_GALLERY_PARAMETERS.md)。

故事root脚本使用Rio1.arc；TITLE、MAINMENU、EVRET仍使用Rio.arc；子程序/回调使用原Rio.arc。补丁图像仍使用AdvHD.cmv，不能把Rio1.arc当图像补丁档。未知指令保持原错误，原标题请求按既有TitleMenu事件返回。

## 数字系统区与FD原处理器

原 `VariableSize.lua` 的布局为flags 1000+3000、numbers 200+100。数字高区不是根据“清前200”猜成0。原EXE `46C8EE..46C900` 将数字总数传给全局vector5E47A8的 `486CB0`；从空vector增长进入 `40F240`，`40F294..40F2A0` 对新增全部字节调用memset0，再拷贝旧元素。因此冷启动的300个f32（含200..299）全部为0。原增长但容量足够的分支 `486CF2..486CFB` 同样显式memset0。After从此确定的冷启动初态复原，再执行原MAINMENU低区清零；没有导入原版二进制存档的数字高区。

本机证据 `D:/codex/analysis/round103-numeric-init.txt`；`round103-numeric-init-oracle.py/.json` 通过Unicorn执行原486CB0及40F240等机器码，边界桩只提供allocator/memset/memcpy。allocator故意预填AB，实际结果300个浮点字节全零，包括系统区200..299。

0xFD原处理器是 `46BEA0`，没有参数：清全局state17（5E47F8），清engine+1A90的C++string长度与首字节；仅scene+20组件的vtable+0x0C返回true时清scene+1C。原函数没有释放捕获图像。`round103-fd-handler.txt` 与 `round103-fd-oracle.py/.json` 覆盖SSO/heap字符串及capture存在/不存在四组合。VM仅在MAINMENU源支持该组合，发出 `NativeSnapshotResetRequested`，由Host显式处理，保留scene_snapshot图像与图层，存在capture时调用现有clear_captured_layer，并记录NATIVE_SNAPSHOT_RESET日志。此入口没有执行会启用state17/string的0xFA；0xFA/0xFB仍不在支持范围，不是通用snapshot实现。round120复核原注册表与原函数执行纠正了此前的操作码误记：启用state17/string的是0xFA→46BD60；0xFB→46BD80读取布尔写engine+E0，不触state17，详见[SCENE_REPLAY_PARAMETERS](SCENE_REPLAY_PARAMETERS.md)。FD之后原65遇到capture=false时返回started=false、batch_end=false，按原VM语义直接推进，不启动动画或注册等待；After分支记录完整源PC和转场参数，不注入假捕获来满足Opening的started=true断言。

## 图像路由与永久旗标边界

执行原Script.arc/ArcFileName.lua对五After实际273个0x33资源逐项求值，路由证据保存在 `D:/codex/analysis/round103-after-graphic-routes.json`。IYO CG在Chip8.arc，RIRI CG在Chip9.arc，ANNA/CLAIRE仍走Chip6/Chip7；背景Chip3、立绘Chip4、通用演出Chip2。原mainmenu前导的 `bg01/WHITE.PNG` 单独求值得到Graphic.arc，不能与Chip2.arc中的EF_WHITE.PNG混淆。已按该原结果补Host，保留真实前导。

SceneUpdate::GalleryFlags现在采集全部1000..3999永久位，包含1008..1012路线完成状态；宿主继续把GAL状态观察排除在输入journal之外。本机对AdvHD.cmv、Rio1.arc、Rio.arc全部286个WS2按真实指令边界扫描，286全部结构通过，永久区0B/0E写共11252处，无负/间接目标。AdvHD.cmv与Rio1.arc中11248处全为置true；**Rio.arc/start.ws2 PC0x14存在明确例外：0x0E将1020..1029清false**。不能宣称原游戏所有永久位永远单调。

当前Opening/After可达的脚本转移没有START目标：逐指令检查286脚本0x04/0x07，命名START的目标为0处。鉴赏发现union只限定此已验证入口profile；若未来接入原START、任意原版load或其他可清永久位的入口，必须重新审查精确状态与鉴赏累计的分离。完整证据为本机 `round103-permanent-flag-scan.py` 与 `round103-permanent-flag-writes.json`；原资源仅留本机。

## 测试与尚待验收

默认 `cargo test -p advhd-probe`：38通过，原资源/性能用例按既有条件ignored。新增token回归覆盖版本、selection、解锁位、旗标范围、顺序与去重。永久旗标采集回归覆盖1008及3999，仍验证999不进入永久观察。

`cargo test -p advhd-vm native_snapshot_reset` 两项通过：仅MAINMENU允许FD；每条时间线推进一次；推进前后clone各自独立；pending文本、转场、捕获请求都阻止FD越过等待。

新增ignored原资源测试 `after_story_tests::original_five_after_starts_execute_mainmenu_then_story_text`。它实际走原MAINMENU启动五条After，每线到前两条正文，核对script、首条line_id0及首PC（ANNA0x2F3、IYO0x21B、CLAIRE0x3FB、RIRI0x208、GRAND0x1EA），检查所有初始永久位含3999保留。因此可检出错误跳入Replay内部、CO_01或丢失永久旗标。ARM lua-menu测试可用NDK交叉编译；Windows Lua工具链缺gcc/dlltool，不能把交叉编译当作实际执行通过。设备结果待补。

0x0D控制VM语义按原456DA0处理器接入：i16起点、i16计数、f32值，count<=0无写入；正计数在整个范围合法后一次性填充，负起点与越界范围在写入前报错。`numeric_range_reset`测试使用原MAINMENU两条重置完整字节，验证低区清零而数字200..299及永久flags不变，并覆盖无部分写入、非正计数及负起点边界。

原资源ARM执行初次连续暴露三个实际阻塞：MAINMENU0x559的WHITE.PNG误按默认Chip2路由、0x575无capture转场误套Opening started=true断言、0x599的0x0D尚无VM语义。依次以原ArcFileName返回Graphic.arc、原65无capture推进规则、原456DA0数字范围写处理器修正，始终保留原前导。此前结构扫描和ARM编译成功均没有被记为正文执行成功。最终设备结果须在这三个修复后的实际binary上重新取得。

修复后三项阻塞的ARM测试binary已在AdvHD专用模拟器实际执行，`original_five_after_starts_execute_mainmenu_then_story_text` 1/1通过，约11.56秒；这一个用例内部覆盖全部五角色的前两条正文及首PC/永久位断言。日志本机 `D:/codex/analysis/round103-arm-after_story_tests-original_five_after_starts_execute_mainmenu_then_story_text.log`。这只证明真实菜单前导到各线开头可执行，不代表五篇完整播放和Android存档重开链完成。

## round103 Android 实际验收

中间APK SHA256 `51850bee8fd75edfb4eba43fdacb7ad924494a16e2b13ca2d6f1dba6d0b5aab3bb1`。仅使用LDPlayer index10 `advhd-runtime-qa-20261111` / `emulator-5574` / `005e2fff`。用户原game缺Rio1.arc、Chip8.arc、Graphic.arc，本次在私有隔离root链接原18封包并复制合法本机的三份缺失档，原game未改。缺资源时在关闭菜单前明确报错，不宣称用户原目录已有后日谈全部资源。

原菜单测试确认空解锁禁用AFTER、仅1008只开放安娜、五角色透明角点不启动、锁定角色拒绝启动、返回鉴赏及标题。空解锁夹具显式移除旧真实安娜完成记录，避免把正确的旧完成记录迁移误判为门控错误。五角色测试使用明确的全解锁种子，各自真实启动到第一正文并返回标题。指令from与UI恢复PC分别为755→813、539→609、1019→1117、520→598、490→542。最初仪器误拿from比较resume超时，修正测试契约后通过，并非生产脚本停住。

安娜14个UI恢复PC依次为813、906、1009、1114、1217、1308、1417、1524、1627、2288、2377、2484、2898、3026。实际语音ANN_ANN_1422的charHIN MediaPlayer位置推进250ms；槽90保存`S1:after:1:1008`后force-stop冷启恢复3026，返回标题重开到813。上述AFTER日志没有CO_01文本。五篇完整后日谈及其他版本仍未验证，种子解锁不代表真实五线通关。

存档新增entry起点及AFTER完整资源指纹；读取旧存档缺entry时仍走Opening，不改旧journal格式。新入口将起点加入journal身份，恢复前校验原资源内容指纹。入口永久位快照不随后续GAL发现改变；快速/自动轮转和历史回退携带同一起点。首次未命中指纹缓存仍需读取完整封包，这不是取消资源校验。

最终默认workspace448通过、0失败、92外部测试默认忽略；workspace与ARM lua-menu all-target Clippy `-D warnings`通过。原资源ARM五入口测试实际执行通过；新增0x0D/FD测试区分原参数及宿主操作。测试夹具、画面和原资源仅保留本机analysis，未入Git。

## 文本编码复核：原日文与汉化补丁的来源边界

随后Android截图暴露正文乱码，推翻了“首PC/两文本通过即可作为可读正文验收”的充分性。原五条Rio1脚本为CP932日文，旧MessageHost与NameFixture固定按GBK解码，即使字节能严格解码也会产生无替换符的乱码。来源不能由“解码成功”推断，更不能默认UTF-8。此前首文本测试仅证明控制流，不证明文字正确。

共享Runtime现按 `vm.active_program()` 对应的真实脚本档案选择严格解码：AdvHD.cmv汉化补丁root使用GBK；Rio1.arc原故事root、Rio.arc子程序、回调及TITLE/MAINMENU/EVRET系统root使用CP932。进入子程序和返回时各按当前程序来源选择，不把整个After会话永久设置成一个编码，也不根据字节内容尝试多个编码。正文与姓名共用同一decoder；非法编码报错，不替换或回退。选择标签沿用先前已独立验证的CP932契约。

例如原ANNA_1_12的0x15@0xB1A姓名字段字节254C4388C793DE按CP932是%LC杏奈，0x15@0xB96字段254C43977A8DD8是%LC陽菜；GBK误读会破坏姓名。原文与完整字节证据保存在本机，仓库原资源测试只保存独立计算的UTF8 SHA256。`round103-original-unicode-fixture.json` 由QA独立Python CP932解码，剥离已验证控制符后生成五线首句及ANNA前14页摘要。Rust五线首文本用例已追加各首句Unicode摘要断言；Android验收还需核对正文及上述两个姓名。合成单元测试验证GBK中文、CP932日文和非法前导字节拒绝，不拿字体显示正常替代编码一致性。

修复编码后的最终APK SHA256 `82cd35a7adb127f0e0138241742267faa394cedf5178195d0c2618cfdb911de1`。最终workspace测试日志 `round103-workspace-final.log`，78组结果共448通过、0失败、92 ignored；workspace及ARM all-target Clippy均通过，日志 `round103-clippy-final.log` / `round103-arm-clippy-final.log`。

最终编码包五角色首句、安娜14页完整UTF8摘要与杏奈/陽菜姓名均已在Android通过；真实语音、保存后冷启动3026和重开813再次通过。主代理复核最终page0/page13截图，正文、背景、角色立绘及姓名正常；乱码中间证据另存 `round103-after-before-encoding-screens`，不覆盖。测试源码只保留摘要和短姓名，不含完整商业对白。

最终包旧Opening槽103在原用户root恢复，中文正文UTF8摘要通过；真实CO_01推进取得CG1500/1632和BGM09解锁后冷启动，鉴赏入口、CG差分/页1及8/锁定输入、BGM09播放位置推进与停止、返回标题再次通过。最新ARM五入口Unicode摘要用例1/1通过（19.89秒）；此前同轮gallery_runtime原资源用例2/2通过。六次自动/快速写入各保留五份完整记录通过。相关日志均位于本机round103-after-*、round103-gallery-*、round103-arm-*。

最终设备8个阶段全部通过，原资源Rust独立用例共5项通过。原两份prefs与普通存档逐字节恢复，私有files为空，测试root/二进制/测试包及46个外置测试产物清理；本机证据保留。18个原封包名称、大小、日期与权限未变，真实root新指纹缓存保留（SHA256 172d74dc2852cec6365fe9d0c2e473bfd6a02df166032e8b169b9303832c49e3），最终82cd APK保留；Neko未触碰。清理证据：D:/codex/analysis/round103-final-cleanup.json。

## round104 后续验证

本页round103的“安娜仅14页”是当时验收边界。round104已完整执行安娜467页并在Android验证200/400页冷恢复、自然标题和完成记录；增加原第8号转场及页间执行预算保护。最新长程、其余角色和最终APK范围以 [AFTER_LONG_RUN_VALIDATION](AFTER_LONG_RUN_VALIDATION.md) 为准，不追改历史失败证据。
