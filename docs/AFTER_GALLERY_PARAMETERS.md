# AFTER 后日谈菜单：原版参数与接入边界

本页针对当前原版样本的 AFTER（后日谈），不包含 Replay 回想。主体保留round102的原参数、Lua行为和当时接入边界；round103已接故事入口，最新验收见末节及 [AFTER_RUNTIME_ENTRY](AFTER_RUNTIME_ENTRY.md)。菜单解析与结构扫描本身仍不能替代实际播放验证。

## 样本与可复现证据

- `Script.arc/LegacyGame.lua`：SHA256 `9bbe3bc337e2f403787a4b674b121386e7780805da20f500ede54af400ed54ba`。`root.135` 是 GalleryTitle，`root.140` 是 `openCharSelect`，其三个子原型分别为结束回调、按钮回调、初始化。
- `Rio.arc/mainmenu.ws2` 原始文件：1631 字节，SHA256 `e8c77b9914d2a4352f13c083485ca82846a7f833ba329b45e175a1eff4cc0945`。恢复正文1623字节，footer `[0,0]`。以下 PC 为恢复正文偏移。
- 原 Lua 可运行 oracle：本机 `D:/codex/analysis/round102-after-oracle.py`、`.txt`。执行原 root.140 整体，不使用重写回调。32 种解锁组合全部验证；覆盖音乐参数0/1、进入前菜单打开/关闭、LU/RU、DISABLEDATA true/false、结束回调。
- 原 EXE 重置处理器：`D:/codex/analysis/round102-after-reset-handler.txt`；脚本全文结构扫描与前400字节逐指令原值：`round102-after-scripts.py`、`.txt` 及各 `round102-*.ws2.scan.txt`。
- 原档案路由：执行原 `Script.arc/ArcFileName.lua` 的 `getGraphicsArcFileName('CharSelect','Sys_AfterSelect.pna')` 返回 `SysGraphic.arc`；`getRioArcFileName` 对五个 AFTER 脚本均返回 `Rio1.arc`，对 `mainmenu` 返回 `Rio.arc`。

原始资源和商业程序仅留本机。新增模块对 Legacy、mainmenu 和选中的故事脚本分别 SHA 门控，遇到其他样本直接报错。

## GalleryTitle 入口

原 GalleryTitle 五个按钮中 Aft 的 action 为4；`root.135.2` 将其置为禁用态2，再检查 flag1008、1009、1010、1011、1012，任意一个为 true 即设置活动态0。其他 CG/Replay/BGM/Ret 按钮与本条门控无关。

`root.135.1` 的 `LU` action4 写数字变量103=4。mainmenu 在0x19f比较数字变量103是否为4，匹配后0x1af跳到0x4f8。该处 `0x1C` 完整参数为函数名 `openCharSelect\0`、空文本参数 `\0`、数值参数 `u16=0`、参数类别 `u8=0`。因此此入口的音乐参数为0，不重播标题音乐。

## openCharSelect 与八个按钮

`openCharSelect` 参数数量2；当前脚本提供 `(空字符串,0)`，第一个参数未被此原型使用，第二个传入 `CharSelectInit`。初始化菜单 SetName=`CharSelect`，图层 key=`CharSel01`，资源=`Sys_AfterSelect.pna`；`initSubLayer('CharSelect','CharSel01',1,1)` 与同形参数 child45 显示底图。

`MenuButtonSet` 的全部字段按原定义为 `table,key,kind,layer,hit,def,on,act,dis,left_action,right_action,priority`。末两个0是右键action和优先级，不是坐标。位置来自原 PNA record，本模块 offset `[0,0]`；不替换为任意 PNG 坐标。

| key | kind | layer | hit/def | on | act | dis | left_action | right_action | priority | 解锁flag |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| CharSelect1 | 0 | CharSel01 | 25 | 24 | -1 | 23 | 1 | 0 | 0 | 1008 |
| CharSelect2 | 0 | CharSel01 | 20 | 19 | -1 | 18 | 2 | 0 | 0 | 1009 |
| CharSelect3 | 0 | CharSel01 | 15 | 14 | -1 | 13 | 3 | 0 | 0 | 1010 |
| CharSelect4 | 0 | CharSel01 | 10 | 9 | -1 | 8 | 4 | 0 | 0 | 1011 |
| CharSelect5 | 0 | CharSel01 | 5 | 4 | -1 | 3 | 5 | 0 | 0 | 1012 |
| Ret | 1 | CharSel01 | 32 | 31 | -1 | 30 | -1 | 0 | 0 | 无 |
| Title | 1 | CharSel01 | 37 | 36 | -1 | 35 | -2 | 0 | 0 | 无 |
| Quit | 1 | CharSel01 | 42 | 41 | -1 | 40 | 999 | 0 | 0 | 无 |

每个角色独立检查对应 flag，true调用 `bt_SetActive(0)`，false调用 `bt_SetActive(2)`。原Lua的kind0使用alpha hit阈值0.01，kind1使用矩形；本模块只交付原hit索引，不自行将kind0退化为矩形。本机 `round102-after-hit-alpha.py/.json/.txt` 从原SysGraphic.arc逐一核查：五个角色hit均220×467，x分别71/301/531/761/991，y111；每个都有274个完全透明像素、290个低于0.01阈值像素，**不能套用旧gallery五十五个按钮的全矩形等价结论**。Ret/Title/Quit为94×64，y629，x分别1137/1037/937；它们kind1，仍按原矩形命中，不按透明像素裁剪。

音乐参数非0时原初始化调用 `BgmPlay('systembgm','Bgm.arc','BGMOPInst.ogg',getSoundVolume('BGM'))`，随后写数字变量120=20；参数0完全跳过这条分支。本模块 metadata 固定执行已观察到的入口参数0。

初始化最后写数字变量99=-1、MenuInf.effect=true、enabled=true，调用 `NeedProcess(GAME_PAUSED,0)`，设置 `g_menuExecute=true`。原全局枚举传入原生处理器；oracle用哨兵记录枚举身份，不宣称哨兵数值是原生枚举值。

进入前 `g_menuExecute=false` 时先 `setSnap('system',true)`、`copySnap('CharSelect','system')`，`MenuEffectStart(300,0,0)`；原值为true时只copySnap，`MenuEffectStart(300,0,1)`。300为毫秒。本模块保留transition_mode，不能丢弃此分支。

## 原按钮回调和结束等待

按钮回调参数 `(self,action,event)`；事件原字符串为 `LU`/`RU`。前端应只对已启用且命中的按钮派发；Lua回调本身不再次检查永久解锁flag。

- LU action0：不更改变量与菜单状态。
- LU action999：仅调用 `openConfirm(LUA_CONFIRM_QUIT)` 并return；不写99、不关闭菜单，不等同直接退出应用。
- LU action1..5：`removeSnap('system')`；写变量99=action；`MenuEffectEnd(0)`；再次removeSnap；查询DISABLEDATA，只有为true时调用单参数 `SetGameState(DISABLEDATA)`；`BgmStop('systembgm',500)`；`g_menuExecute=false`；enabled=false，effect=true。
- LU action-1/-2：removeSnap、写99、`MenuEffectEnd(0)`；`rtSnap('system')`；enabled=false，effect=true；保留g_menuExecute与BGM。
- RU仅在 `GetMenuMouseEnable()` 为true且action0时：`SystemSePlay(g_SysSEName.cancel)`（样本 `SYS02.ogg`）、removeSnap、rtSnap、写99=-1、enabled=false、effect=true。**原回调此分支没有调用MenuEffectEnd**，故模块close_transition_ms为None，不能填造为0。RU其他按钮action或mouse disabled均无关闭动作。

结束回调 `root.140.0` 在enabled=true时恢复鼠标按钮焦点；enabled=false时移除CharSelect图层，若g_menuExecute=false再removeSnap，调用 `NeedProcess(GAME_UNPAUSED,0)`，清空MenuInf.ButtonLayer/ButtonPna。恢复VM应发生在结束回调阶段，不能把点击瞬间、500ms声音淡出与菜单结束混成同一等待。

## mainmenu 返回与后日谈启动

菜单返回后0x50c比较数字变量99=-1，经0x51c跳0x16c重新打开GalleryTitle；0x521比较99=-2，经0x531跳0x14打开GameTitle。0x536/0x546只允许1..5，其余到0x651返回GameTitle；Rust API对未验证action直接报告错误，不暴露这个静默兜底为通用支持。

合法选择先执行同一段原前导（模块保留 `mainmenu[0x556..0x583]`）：

| PC | opcode | 完整operands原值 | 已证实含义 |
| --- | --- | --- | --- |
| 0x556 | 0x37 | `2a 00` | clear layer selector `*` |
| 0x559 | 0x33 | `62 67 30 31 00 57 48 49 54 45 2e 50 4e 47 00 01 01` | bg01 / WHITE.PNG / 两个原参数01 01 |
| 0x56b | 0xfd | 空 | 保留原指令，不丢弃该边界 |
| 0x56c | 0x1f | `62 67 6d 00 00 00 00 00` | stop `bgm`，原i32时长0 |
| 0x575 | 0x65 | `00 00 00 00 00 80 3f 00 00 00 00 02 00` | effect_index0,style0,primary1.0,secondary0.0,mode2,空resource |

之后每条分支再次比较99，命中时执行两条原重置指令，再用opcode07尾跳目标。需要在清数字之前保存选择，因为变量99本身也会清零。

| 选择 | 重置flags PC | 重置numbers PC | 尾跳PC | Rio1.arc资源 | archive index | 原字节数/footer |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | 0x593 | 0x599 | 0x5a2 | anna_1_12.ws2 | 11 | 89019 / [467,0] |
| 2 | 0x5bd | 0x5c3 | 0x5cc | iyo_14.ws2 | 66 | 86018 / [480,0] |
| 3 | 0x5e4 | 0x5ea | 0x5f3 | claire_13.ws2 | 24 | 77659 / [379,0] |
| 4 | 0x60e | 0x614 | 0x61d | riri_16.ws2 | 82 | 78561 / [408,0] |
| 5 | 0x636 | 0x63c | 0x645 | grand_1_15.ws2 | 52 | 37621 / [186,0] |

两条完整字节为 `0e 00 00 e8 03 00` 和 `0d 00 00 c8 00 00 00 00 00`。0x0E布局为i16起点0、i16计数1000、u8值0，设置flags `[0,1000)` false；0x0D布局为i16起点0、i16计数200、f32值0.0，设置numbers `[0,200)` 0.0。永久flag1008..1012保持原值；不可全量清除解锁状态。

原EXE构造表0x455953将0x456da0写入 `[esi+0x1af4]`，即base0x1ac0+0x0d*4。0x456da0读取两个16位整数及浮点参数；0x456df1..0x456e1c按count次将value写入全局0x5e47a8数字表。0x0E处理器0x456e50对应清flag的位表循环。此处不是根据操作码名称猜测语义。

## 目标脚本开头及Replay隔离

五份正文均成功通过AdvHd19910Candidate结构扫描。四位角色脚本最前先检查flag127，再检查数字变量110与各自回想段编号；只有flag127=true且编号相等才跳回想内部位置：ANNA编号4→0x248a，IYO编号8→0x439f，CLAIRE编号14→0x0a68，RIRI编号18→0x269d。AFTER的两条清零保证从PC0正常进入完整后日谈开头，不得套用Replay的变量状态。GRAND没有这组开头条件，直接从PC0执行0x16参数0000。

四位角色普通开头0x25依次为0x16参数0000、0x64参数00、0x37 `*`、0x33 `st10/EF_WHITE.PNG/01/01`、0x04调用LAYER_ORDER、0x46初始化st10、0x65转场、创建timer01时长0.5、等待timer01参数1与空callback。GRAND没有开头的0x25字节条件前缀，从0x0执行相同的0x16/0x64/clear*/st10白屏/转场/timer01操作，0x6c开始加载bg01/BG01FAM.PNG。随后各脚本加载自身背景、CG和人物。原资源、PC和各参数逐字节见本机scan；结构通过不等同整段运行已验收。

目标原始SHA256：

- anna_1_12：`04c395f97f3d7e57be4003fe69ace84998c755cda7bdd2f27db68b082b47f42c`
- iyo_14：`8a2038d5eaa17c6d5784e8aa01d5e7f6f81f2fa02da65c6be07454cf62dd6c5f`
- claire_13：`7ee17eba318401e288cfaab0403f70f6202b695ea4c82a4be1ff144e7347d5a9`
- riri_16：`f87c904eaa9c4047f5be1463ce418cb1d2ac1fd23e12232717f8e75db1818470`
- grand_1_15：`c9efd9d40c6c4f2bed72d518079ae160b76f1c8a1bc7b66ff41a2fd522f2f4a8`

## Rust API 与 round102 调查边界

- `after_gallery_metadata(root,[flag1008,..flag1012],menu_already_open)`：执行原root.140初始化，返回原八按钮、启用action、可见children、完整转场参数和变量99初值。
- `after_gallery_action(root,action,input,mouse_enabled,disable_data)`：执行原root.140.1，返回原变量写入、菜单/BGM/snapshot/取消音/确认退出操作及结束后unpause约定；不直接修改活跃VM。
- `after_gallery_launch_plan(root,selection)`：校验原样本，返回目标archive/resource/PC0、重置区间、重置指令原字节和前导原字节；不启动故事，不改VM。
- ignored原资源测试覆盖32种flag门控、五目的地及对应资源SHA、LU启动状态、RU返回、退出确认和mouse disabled。原Lua oracle额外覆盖真实结束回调及初始化音乐分支。

现有Android故事入口仍与CO_01开场probe、固定前缀断言、重放与存档起点耦合。后续实际接通须让共享Rust Runtime执行mainmenu前导及重置、以选中脚本为entry继续运行、记录可恢复的真实起点，并在AdvHD专用模拟器验证五条启动/返回/重开链。当前没有把选择界面、脚本扫描或启动计划当作已播放成功。

## round103 接入更新

原 AFTER 菜单、透明命中、回调与共享故事入口现已接入 Android。五角色首文本及安娜连续14页、语音、冷启动读档已在专用模拟器验证；不等于五篇完整通关。上节“未接通”描述保留为round102历史边界，当前入口、资源要求和恢复契约以 [AFTER_RUNTIME_ENTRY](AFTER_RUNTIME_ENTRY.md) 为准。
