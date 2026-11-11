# WS2 姓名参数补充：1.9.9.10

本页补充 [文本入口与历史](WS2_TEXT.md) 的姓名指令证据。调查日期：2026-11-11；仅适用于本地样本 AdvHD_CN.exe，SHA-256 `f3826cfc878aec4fee75b624fd8b04245e5bd26b915f6ca78836dfa8ae9c59b1`。参数结构已解码与宿主渲染完成分别验收，不能互相替代。

## 真实 CO_01 PC9399

`15` 的布局为操作码、NUL 终止的游戏编码姓名、u8 flag。本次指令共10字节，下一PC为9409：姓名原始字节 `25 4C 43 C8 D5 CF F2`，终止字节 `00`，flag原值 `00`。明确使用GBK后得到 `%LC日向`；姓名解码属于游戏适配器，Rust核心保留原参数字节并解释姓名控制符，不默认CP932或UTF-8。

原458620先复制原始UTF-16姓名，再调用408AF0解析其显示内容。真实参数的隔离执行结果为：显示姓名为去掉控制符的两个UTF-16单位，长度2；文本对象+60的u16值为1。47AD10收到name种类1、解析后长度2；4B08B0收到的姓名仍保留原始 `%LC` 控制。全局姓名缓存同样保留原始控制，不能只缓存显示姓名。

## %LC及显示布局

4096F0的控制表索引1为 `%LC`，409896将文本对象+60设为1。43A44D读取该字段为1时执行居中分支：起点为部件left加可用宽度的一半，再减测量文本宽度的一半；可用宽度采用整数右移，测量宽度采用有符号整数除2。字体度量、部件矩形和坐标仍来自实际配置，不能只删除前缀后按默认左对齐显示。

原43A44D至43A512的隔离执行观察：left=100、可用宽200、测量宽40时x=180；宽201、测量宽41时x=180；宽201、测量宽42时x=179。此处验证原布局数学分支，字体测量边界为替身，未宣称执行了原GPU或字体绘制。

非空flag0的宿主顺序为：按显示长度解析姓名部件配置、查找部件、提交文本对象，再查询Lua `isUseNameWindow`；只有查询为真才调用 `nameWindowVisible(true)`。部件不存在时正常前进PC但保持旧姓名缓存。4B08B0输出拒绝标志非零时原处理器返回1，保持旧缓存；Rust宿主错误同样不提交VM姓名与PC。flagFF在原版跳过文本提交和显示查询，只在部件存在时更新缓存，不能与flag0混用。

`SpeakerHost::show_name_component` 分别接收原始姓名、显示姓名和原+60对齐值。当前仅支持无翻译、非空flag0、普通姓名或一个位于开头的 `%LC` 后接普通姓名。其他标志、其他或重复控制符明确拒绝。`TextMarkup` 的正文K/P子集未扩展为通用姓名解析器。

## 空姓名与前瞻

原458620空姓名路径按47AD10取得姓名部件配置，随后455EC0仅解码后续指令，不执行副作用、不跟随调用，也不移动真实PC。扫描维护临时姓名；遇到14时返回临时姓名是否非空；遇到FF/F8/1A/1B/1C/16/17/08/07/06/05/02/01即返回false。Rust支持确定返回false的组合：调用4B0C30清理姓名部件，再调用 `nameWindowVisible(false)`，宿主成功后清空缓存并推进PC。缺部件仍需要隐藏回调。

原机隔离执行的谓词0/1与flag0/FF四组合：谓词0清理并隐藏，谓词1均不清理、不隐藏；两种情况最终均清空姓名并返回0。Rust保留谓词true时的部件内容并清空姓名缓存，拒绝未终止前瞻；不会为未知扫描结果填造默认值。既有测试覆盖中间flag指令不执行、调用不跟随、未来姓名覆盖、窗口及返回指令终止、等待期间不触发宿主。

## 可复核证据与限制

本机证据仅保存在仓库外，不分发原EXE、游戏资源或反汇编：

- `D:/codex/analysis/emulate_named_speaker_lc.py`、`named-speaker-lc-evidence.json`：实际GBK姓名经原408AF0及458620，覆盖显示查询开/关、缺部件、flagFF及提交拒绝。字符串辅助、配置、组件提交和Lua调用边界为明确替身。
- `D:/codex/analysis/emulate_name_center_geometry.py`、`name-center-geometry.json`：原布局数学分支的三个宽度组合。
- `D:/codex/analysis/emulate_empty_speaker.py`、`empty-speaker-evidence.json`：空姓名四组合。
- `D:/codex/analysis/speaker-lookahead.txt`：455EC0扫描分支的本机反汇编证据。

Rust回归 `real_co_01_name_lc_uses_parsed_length_and_center_but_caches_raw_controls` 使用PC9399原参数字节，核对宿主显示单位、长度和对齐值，以及VM原始姓名缓存。此项只验证核心/宿主契约；实际字体渲染和Android显示需单独验收。

## 具名14与历史：姓名窗口分支

非空姓名并不意味着14可以无条件进入原来的无姓名路径。原457951调用 `isUseNameWindow`；返回true时直接进入457B59的普通正文处理。返回false、待归档向量不足一条且缓存姓名非空时，4579CC至457AAB先格式化缓存姓名，把姓名作为kind0对象插入消息部件，flag还取自姓名缓存旁的5DFB88。本轮未实现内联姓名分支，因此非空缓存姓名只在宿主明确报告 `use_name_window() == true` 时放行；配置false仍为明确Unsupported，不能仅删除旧姓名guard。

本地LegacyGame.local.luac的SHA-256为 `9bbe3bc337e2f403787a4b674b121386e7780805da20f500ede54af400ed54ba`。结构解析定位root PC237将 `g_windowID` 初始化为0；root PC406绑定的 `isUseNameWindow` 是child14、文件偏移18140、8条Lua指令，比较当前 `g_windowID` 是否不等于2，默认0对应true。`nameWindowVisible` 是child25，对存在的 `g_MenuMsgWin` 转发同名方法。此项是字节码与默认配置证据；未声称已接入完整Lua执行或所有运行中配置切换。当前姓名窗口是否可见与是否使用姓名窗口是两个状态，宿主不得用临时visibility代替配置查询。

`D:/codex/analysis/emulate_named_text_handler.py` 在原457860中使用原始 `%LC` 姓名缓存、`isUseNameWindow=true`，28组覆盖已读状态、行ID及分页返回值；`named-text-handler-evidence.json` 记录到：正文提交不额外插入姓名对象，正常注册 `%Message%` 等待，K/P路径以keep=1、clear=0归档，处理结束仍保留原始带控制姓名。配置、Lua、声音关联、部件提交和检查点边界仍为替身；声音关联数量为0，不代表已支持有语音关联。

`D:/codex/analysis/emulate_named_text_history.py`、`named-text-history-evidence.json` 对原历史函数的18组执行补查证明：keep=1时归档及previous均保留原始带控制姓名，clear=0保持当前缓存；keep/clear其他组合保持已有历史规格。Rust沿用既有历史结构，不把显示姓名替换进原始缓存。新增具名14回归检查归档、previous、捕获VM的原姓名一致，检查点保留待归档正文，宿主失败时姓名、PC、已读位和历史均不变。


## 道具标题的 14 FF 归档

CO_01 PC14810 的 0x14 记录行号 34、声音匹配键 char、48 字节 NUL 终止前的 GBK 正文和末字节 FF，结构后继为 PC14870。正文含 %P 而无 %K。原 457860 的空姓名、无声音关联、E0=0 和 E0=1 两组隔离探针都写入第 34 位，调用 SetMessageColor、4C6720 和 4C6AD0。原处理器跳过可见文字提交与输入注册，返回 0。原 44B0F0 走空覆盖树清理路径。配置、声音查询与历史调用参数边界为替身，探针使用合成文本，不分发原正文。

## 路线选择前的文本等待

CO_11_SELECT@0x6F 的 0x14 使用直接 u32 行号 0、NUL 结尾语音匹配键 char、NUL 结尾 GBK 正文及末尾 flag 00。正文以 %K 结束且没有 %P，之前 0x15 已清空姓名。原 4096F0 的 %K 分支设置输入等待，分页字段为 0。用同布局合成正文隔离执行 457860，消息组件边界返回等待 1、分页 0 时，原处理器写已读位、提交正文、登记 kind 0 的 %Message%、归档并调用隐藏姓名，返回 1。点击路径 472260 只在 4E8130 查到 %P 时清除文本。Rust 接受此空姓名等待，并在点击后保留提示正文。路线由之后的 0x0F 处理。

ANNA_1_01@0x26 的 0x14 操作数为行号 u32 0、空语音槽、仅含 ASCII %P 的 NUL 结尾正文、flag 00，下一条为 0x30。隔离执行原 457860，组件边界报告分页 1、零字形、无输入等待时，写已读位并注册 kind 8 的 %Message%，没有新增正文历史。原揭示完成分派在 473752 查找这一等待，经 5209D0 消费后调用 472260 清页。Rust 的整页显示宿主直接完成零字形页，保留已读更新并按顺序通知 Android 清除提示；此指令不产生玩家点击点。

Rust 保存归档检查点和已读位，保留上一个可见文本记录，无需点击即可执行 PC14870 的 3 秒计时。Android 将条目纳入回看。正常点击文本的历史、显示和等待行为保留。原版的道具图片转场动画仍需设备渲染接入。


## 对话头像 32

CO_01 PC18968、20074、20380 各带一个 NUL 结束的 ASCII 名称，分别为 FC01_02CA_AA20、FC01_02CA_AA15、FC01_02CA_AA16。PC19093、20205、20497 是空串。没有其他操作数。原 45B5D0 分离路径和基名，非空名称追加 .png，再比较 engine+160 的缓存。相同值跳过回调。47BF20 调用 Lua faceRead，空资源以 .png 标记传入。Rust 支持这组无路径、无扩展名的实际名称和空串，保留独立头像缓存。

LegacyGame.local.luac root PC621 绑定 faceRead 为 child75（偏移 98815）。非空分支调用 getGraphicsArcFileName，插入 system/MsgFace 标准层，按 g_MSWFacePos 设置位置，再调整 Txt01 的顺序。root PC176–179 设置 x=0、y=451。空标记调用 removeLayer。实际执行 ArcFileName.local.lua 得到 Chip5.arc，首条原头像为 227×269 PNG。Rust 用同一坐标把头像绘制在对话文字下面，空串移除，仅支持此处已确认的布局。
