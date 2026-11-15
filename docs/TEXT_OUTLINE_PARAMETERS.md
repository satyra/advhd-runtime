# 正文白描边的原参数与像素规则

证据限定当前本机原 EXE（SHA256 `f3826cfc878aec4fee75b624fd8b04245e5bd26b915f6ca78836dfa8ae9c59b1`）及受测游戏 Script.arc。字体模式和字形采样不能外推全部 AdvHD 版本。

## 生效脚本及参数

`LegacyGame.inc` 的第二条为 `include "LegacyGame_utf8"`，证明该字体定义实际属于主脚本的 include 链，不是因为文件名带 UTF8 而推定它生效。inc SHA256 `7ed5dac9c292d0e7574e883821cc8b8819a995636c4df47a51a444c51a596fd6`；`LegacyGame_utf8.lua` SHA256 `62d2ec74c56195425bf54c2c55a10f7717288436499f233c7d53ef62e2391265`。原字节码仅留本机 `D:/codex/analysis/round121-LegacyGame_utf8.lua`。

执行原字体定义后，`g_fontOption0..3` 中 MsgFrame、NameFrame、LogFrame 全为1。`root.39 initFontInformation` 按 getUItype 选择对应字体表，并将 MsgFrame 作为 `CLegacyFontInfo:add` 参数传给 Txt01。正文normal=`0x3f3548ff`、already=`0x53447dff`；normalEdge/alreadyEdge均为`0xffffffff`，由主 LegacyGame.lua 原根指令201..224设置。主脚本摘要同 [CONFIRMATION_MENU_PARAMETERS](CONFIRMATION_MENU_PARAMETERS.md)。

UI mode0/1/2/3的原 MsgSize 分别为20/20/18/14；字体名分别为MS UI Gothic、Noto Serif TC、MS UI Gothic、Noto Sans CJK SC Regular。描边1px在四模式一致，不应根据字体名猜测描边宽度。原 WS2 的 XS等指令及用户设置仍可能更改后续字号，不能以初始 MsgSize 覆盖运行时文本状态。

## 原渲染执行链

`CLegacyFontInfo:add` 的 Lua binding注册于513DBC，目标508A60；其处理后调用453900保存字体记录。字符纹理构造437E60使用 `GetGlyphOutlineW` 格式6获取0..64灰度coverage。438186读取frame，创建宽高各增加 `2*frame` 的第二张alpha纹理；43823D调用436440。

436440接受frame<=4，调用像素处理580F70。580FE0..580FF0把灰度乘4，达到256则饱和为255。581070..58107D对距离表值<=frame的目标像素写入 `max(old,coverage)`；不是把多次描画的alpha累加。距离表的frame1截取为3×3，全元素<=1，所以其效果是原字形alpha四周各扩1像素、取3×3最大值。frame2时四个外角被排除，本轮只接入实际正文参数frame1。

4382E0先调用438380绘第二张描边纹理，再绘正文纹理。438485..4384C0把描边位置减frame并把尺寸增加2*frame。因此宿主需要保留一圈透明padding，并在原正文位置减(1,1)绘白色edge，再在原位置绘正文。

本机 `round121-text-outline-native.py/.json` 用Unicorn执行原580FE0..5810CE，不调用替代膨胀实现。单像素灰度64、16、63在radius1分别生成3×3的255、64、252；radius2的四角保持0，其余为255。该实验验证实际原机器码的coverage转换及邻域形状；未把GDI字体调用、原GPU完整合成或Windows/Android字体字形称为像素一致。

## 共享适配

`lua_text_style::original_text_style` 校验实际include及两份Lua摘要，再执行原初始化取得参数。`outline_alpha_one_pixel` 对宿主8位alpha按已证实邻域取max，返回带padding的结果；输入已经是8位alpha，不能再次乘4。Android应在逻辑分辨率生成字形和描边，再统一缩放至显示viewport。模糊阴影、Paint.STROKE和对同一半透明字形多次叠绘都不自动等于原max规则。

共享测试覆盖半透明单像素、相邻像素max覆盖、透明边界；外部资源测试核对四种UI模式的实际frame与颜色。实际设备还需核对姓名/正文基线、正文切换和字号/已读色设置，不能用参数读取通过代替显示验收。
