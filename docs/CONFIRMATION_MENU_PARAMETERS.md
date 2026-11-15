# 原确认菜单参数与共享执行

证据限定当前受测 `LegacyGame.lua`（SHA256 `9bbe3bc337e2f403787a4b674b121386e7780805da20f500ede54af400ed54ba`）、`menu_config.lua`（`3fd9dcc3dae0f85f12b7f7691e620e9f2cf9a9ff3330ecdb7276b3be8090044e`）及原 EXE。原反汇编保留于本机 `D:/codex/analysis/round101-legacy-disasm.txt`；确认设置表及 TITLE/ALBUM 重定向另见 `round120/scene-confirmation-kinds.json`。

## 确认种类与抑制

设置九项依次为 QUIT、TITLE、ALBUM、SELECTLOAD、MEMLOAD、OVERWRITE、LOAD、QUICKLOAD、DELETEGAME。原种类号分别为 6、1、2、9、8、3、4、5、23。普通读档与快速读档分别使用设置位 6/7，不能合并。全局 `g_skipConfirm` 独立抑制全部确认。原 `openConfirm` 首先根据 flag127 把 TITLE 改为 ALBUM，再按最终种类查询抑制表；确认框内勾选也修改对应种类的设置。

共享 `lua_confirm::ConfirmationScreen` 校验原资源摘要，执行原型 `root.101 openConfirm` 取得资源、可见图层、按钮定义、默认焦点、系统语音请求及动画原参数。按钮回调直接执行其原子原型 `root.101.0`。Android 只接收背景/按钮像素、动作及解释后的设置变更，不重新编码普通/快速读档的 UI 资源规则。

## 资源与按钮

普通桌面 UI type=0 使用 `Sys_Dialog.pna`，在当前 `AdvHD.cmv` 与 `SysGraphic.arc` 均有同名资源。原 UI type1/3 选择 `Sys_c_Dialog.pna`，本样本未提供该资源；不能把 Android 平台直接视为原 UI type1。背景按原调用初始化 31、33、34、种类消息图层及 22。普通 LOAD 消息层13、QUICKLOAD 层14；其它消息层由原 Lua 决定。

YES 原参数为 hit/normal/focused=3/3/2，动作1；NO 为7/7/6，动作2。Check_ON 为27/27/26，动作4；Check_OFF 为25/25/24，动作5。checkbox 两个按钮按原 `bt_SetActive` 交替显示。默认设置重置确认没有 checkbox；删除默认焦点 NO，其它已接入种类焦点 YES。按钮透明命中阈值为原 `ui_button` 的0.01，不能把有透明边缘的按钮扩大成全矩形；本样本这些 hit 层恰为 normal 层。

键盘调用原 `root.107 onKeyDownDialog`：LEFT固定选择YES，RIGHT固定选择NO，不是循环切换；ENTER仅执行focusflag=true的YES/NO，SPACE取消。keyup参数true及MenuInf.effect不为false时均不操作。共享 `ConfirmationScreen::key` 执行该原回调，返回新的focus action及可选activate action；宿主只负责当前焦点高亮和入场/退出输入门控。复选框重建按钮后保留仍存在的YES/NO键盘焦点。

NO 的 `se_click` 为 `SYS02.ogg`；其它按钮沿原按钮默认确认音效。界面背景使用 PNA 自有透明像素，不能额外叠加 Android AlertDialog 的系统暗幕或系统按钮。原层34为1280×720、alpha固定102的40%暗幕；层33为(313,233,654,254)、alpha范围0..242；层31为(344,264,592,192)、alpha范围0..255且109184像素完全透明。它们必须作为带alpha的叶片source-over到仍可见的游戏画面。

共享接口 `background_parts: Vec<MenuSprite>` 依原逆记录index返回叶片34、33、31、22、消息层，直接保留原straight alpha。不能调用目标为不透明游戏场景的 `Frame::standard` 把弹窗合成到透明黑底：该渲染路径会输出opaque黑色，覆盖下面的游戏。原资源测试逐项确认全屏叶片alpha102及窗口透明边缘；Android必须逐片绘制并在设备核对弹窗后仍可见原场景。

## 动画与声音

原型101.3先设 COLOR=(1,1,1,0)、SCALE=(1,1,1,0)，登记同名 `DialogDisp` 轨道：opacity 增量+1、250×rate毫秒；scale XY增量+.15、200×rate毫秒，随后-.15、50×rate毫秒。完整 `setEffect` 参数为 x/y/z/alpha/curve/duration/repeat/delay，本组合curve/repeat/delay均为0。线性curve0原处理器依据见 [GALLERY_ANIMATION_PARAMETERS](GALLERY_ANIMATION_PARAMETERS.md)；PNA加载父画布中心640/360依据见 [WS2_PNA_ANIMATION](WS2_PNA_ANIMATION.md)。应由共享解释结果驱动宿主动画，并在入场结束前保留原输入门控。

原型101.5退出先设COLOR alpha1，再登记opacity增量-1、250×rate毫秒；将enabled=false/effect=true。101.2处理完成后清层、请求GAME_UNPAUSED。设置抑制分支不显示动画。

`openConfirm` 逻辑语音请求：LOAD=6、QUICKLOAD=5、QUIT=3、TITLE=11等。不能据编号构造资源名：本样本 `root.126 playSystemVoiceNo` 的九角色资源表仅填kind1品牌语音与kind2标题语音，其后kind3..22为nil，PC131..157直接返回，确认语音不实际调用SndPlay。共享结果保留逻辑请求编号，未虚构确认语音文件。

## 验证边界

`lua_confirm::tests::original_confirmations_render_and_callbacks_preserve_kind` 为本机原资源测试：覆盖九种现有确认及默认重置、普通/快速画面区别、默认焦点、三条入场动画原参数、各独立抑制位、全局抑制、TITLE→ALBUM、checkbox反复切换和YES/NO。测试不替代Android设备布局、动画呈现、输入门控与存读档整条路径验收。

文字颜色相关原根指令201..224同时明确：两种message和name配色均normal=`0x3f3548ff`、normalEdge=`0xffffffff`、already=`0x53447dff`、alreadyEdge=`0xffffffff`；原字体层接收独立正文颜色与描边颜色。Android `setShadowLayer` 的模糊阴影不能自动等同原描边。
