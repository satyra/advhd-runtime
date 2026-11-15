# 鉴赏菜单与CG浏览调查（round101）

当前Scene已在round120接通；本文早期未接入描述属于历史记录。现状与验收见[Scene参数](SCENE_REPLAY_PARAMETERS.md)及[验收记录](SCENE_REPLAY_VALIDATION_20261115.md)。

适用范围：当前受测非试玩版样本。`menu_gallery.lua` SHA256为`1cdf42d04942770393bd65b3da32a0ca4eb9c15172a90bf02c482151192f3f6c`，`CG_PAGE.ws2`为`2ce1d4845fb525d3d16b5e3e95b765b688c24dbfe2d8526ea12e96ef8e2ecb54`。不同版本拒绝复用未经验证的布局；原字节码、原脚本、图片和商业程序不随项目分发。

## 证据等级

- 原Lua执行验证：菜单构造、按钮参数、页切换/点击回调、CG组编号、音乐资源与播放参数。使用现有Lua53 Win32归一化器，限定上述摘要后在受限Lua环境执行。
- 原脚本验证：CG_PAGE所有指令可解码，86组、604差分的顺序/旗标/资源引用及退出分支；原ArcFileName的图片封包路由。
- 原Lua代码推断及数值回归：浏览器移动/缩放/点击规则，非真机逐帧还原证明。全部604张原图均1280×720，本样本不显示方向控件。
- 设备运行证据与实际覆盖以兼容性记录round101为准。没有把构造解锁旗标测试当成真实剧情获取记录。

## 原入口与布局

标题action103进入独立GalleryTitle，原始Lua实际执行构造CG、回想、音乐、AFTER、返回五个按钮；入口300ms。选择CG/音乐时原回调才写variable103=1/3。本轮未接AFTER场景选择，保留禁用态。子菜单有CG(1)、回想(2)、音乐(3)、标题(11)、退出(12)、返回(13)。本轮按既有用户要求禁用场景回想，保留原disabled贴图。Tips/NMS/Privilege在受测原初始化中为false，没有凭名称新增入口。

MenuButtonSet完整参数依次为`table,key,event_type,layer,hit,def,on,act,dis,left_action,right_action,priority`。末尾两个0不是坐标；位置来自原PNAP记录。`act`为选中态，选中后按下仍用act，不应切成on。全部菜单SYS资源经直接从Script.arc提取的原ArcFileName.lua执行，确认从SysGraphic.arc读取。早期误用已修改的ArcFileName.local.lua得出AdvHD.cmv路由，已废弃；两个封包同名PNA的实际像素并不相同，最终实现和设备验收使用SysGraphic。

- Base：SYS_GalleryBase.pna，44/45底图与当前tab对应1/2/3标题；按钮及命中索引由原InitGallery生成。
- CG：SYS_GalleryCg.pna，8页、每页4×3；第8页只有2个有效组。页按钮101..108，缩略图201..212。有效组无论锁定/解锁均保留原金边装饰；空位隐藏装饰。锁定及空位均不可点击。
- 缩略图：SYS_GalleryCg_th.pna，on=`101-14*(page-1)-(slot-1)`，off=`205-14*(page-1)-(slot-1)`；常规分支不改变原坐标。锁定装饰=`71-(slot-1)`。Privilege的额外位移分支未开放。
- 音乐：SYS_GalleryBGM.pna，22首、一页；action301..322，stop=10。命中/普通/悬停/选中/禁用均取原构造参数。
- 浏览器：SYS_GalleryBrowser.pna。全部受测图不可移动时原ActiveBrowserButton隐藏5个方向/关闭控件及child15，仅保留全屏透明Next命中child23(action99)。不存在自创的“上一差分”按钮。

## 解锁与持久化

原菜单读1030..1051音乐旗标、1500..1585 CG组旗标，原CG_PAGE读1620..2223差分旗标。运行时输出实际执行后true状态；Android单调合并进`gallery_flags_v1`，重启保留，读取旧档的重放也能收集真实执行过的旗标。空快照或较早档不能清除已获取记录。事件不计入J1–J4轨迹身份，不改变既有存档格式。

原CO_01 PC0x86的0x0B写组1500，PC0x8A写差分1632；BGM01的1030在PC0x8E4B写入。已读正文页不是CG/BGM解锁证据；旧版本没有独立鉴赏记录，不能自动假定此前通关意味着所有条目解锁。当前支持继续剧情/读旧档后收集可重放到的旗标，不导入商业原版存档，不提供全解锁作弊入口。

## CG脚本与图像

CG_PAGE按变量105选组，分别检查每张图片flag，调用`openCgBrowser(resource,0)`。原版左击Next写变量99=0继续脚本，右击写99=-1退出组；只浏览已解锁差分，保持原顺序，最后一张返回菜单。所有差分均是PNG，不是把PNA子图任意拼成差分。组已解锁但所有差分未解锁时，原脚本无匹配浏览调用而返回菜单。

动态解析器在摘要限定下读取0x01条件参数、0x1C函数名/资源/尾参数，并保留其余原退出跳转结构；遇到未知操作码或调用拒绝解析。资源路由为原ArcFileName函数已验证前缀，覆盖Chip6/7/8/9，不采用随意遍历封包兜底。

PNG复用现有decode_sample_png契约：允许已验证的8字节对齐尾填充，不能把IEND后任意数据一律忽略。首次ARM实测严格PNG解析因此失败，修复后重跑，失败日志保留。

LoadCg的自动适配分支在原Lua中被literal false禁用。初始比例1、最小比例0.5、居中；原鼠标滚轮缩放分支亦禁用，实际滚轮仅垂直平移amount×10。当前604图全为1280×720，平移夹紧到原位置；没有擅自添加Android双指缩放。通用viewport数值方法与实际启用输入分别记录。

## 音乐与状态边界

原GalleryBgmPlay使用systembgm，22首资源由原回调选择，更新变量120。原标题入口已设置120=20，进入时原bgm停止10ms并播放20；stop对systembgm淡出200ms。返回标题时若仍播放20不重新开始，否则恢复原标题音乐。上层只接解释后的播放/停止操作，沿用音量和生命周期后端。

独立GalleryTitle入口300ms，子菜单入口normal transition为500ms，均应用原演出速度并在完成前禁用点击；关闭子菜单erase为0。原CG页码变量100在同进程关开时保留；独立入口选CG/音乐决定子页。BACK13及右键按mainmenu原分支回GalleryTitle，TITLE11回游戏标题。round102已接原默认CG/BGM标签交叉淡化和新标题淡入，基础层保持不动；原slide开关均为false，CG页码刷新不注册动画，详见GALLERY_ANIMATION_PARAMETERS.md。未宣称所有非默认分支或GPU逐像素演出完全一致；当前不承诺应用进程重启后的页码恢复。

初版解锁缩略图漏金边、空位误画锁框，已使用原CGPageInit三态执行oracle纠正；不能仅据反汇编常量猜测跳转方向。原按钮hit kind1为矩形；kind0要求alpha阈值0.01，原60个控件中的所有kind0 hit每个像素均高于该阈值，本样本矩形命中等价。

## 实现分层

`gallery.rs`执行原Lua并给出元数据及动作；`cg_browser.rs`解析原CG_PAGE与图片/viewport；`gallery_screen.rs`合成原PNAP画面；`gallery_runtime.rs`保存菜单/浏览器状态并产生操作。上述模块均不依赖Android。JNI只保留会话、传输像素/输入/操作；Kotlin负责窗口、音频设备和持久存储。限定样本的未知参数不得静默放行。

## round102 后续接入

CG/BGM分层动画由共享Rust给出时长与透明度，Android保留原图位图并在vsync消费小型采样，不逐帧复制或重新合成完整画面。动画完成前同时拦截触摸、返回键、右键与滚轮；旧内容在完成后释放。AFTER原菜单/回调/启动计划已经独立解析并建立测试，但剧情执行和存档入口尚未接通，入口仍禁用；详见[后日谈规格](AFTER_GALLERY_PARAMETERS.md)。回想继续跳过。

## round103 AFTER 接入

AFTER入口按原flag1008..1012开放，已接原Sys_AfterSelect八按钮、五角色alpha命中、LU/RU返回及原500ms系统BGM淡出。五角色kind0每张hit含290个低于阈值像素，不能沿用普通鉴赏矩形等价判断。既有真实安娜通关记录按当前资源身份迁移为1008；测试种子解锁与真实通关分开记录。原MAINMENU前导由共享Rust执行，Android不直接猜测目标脚本。完整入口和设备结果见 [AFTER_RUNTIME_ENTRY](AFTER_RUNTIME_ENTRY.md)。回想仍未接入。


## round120 Scene 接入

Scene 已按原菜单接入两页18项，解锁位为1100..1117；第二页末六槽保留空位和不可点击状态。标题入口与子tab执行原Lua，页码101独立于CG页码100，结束后恢复原Scene页和音乐120（0保持静音）。启动前校验原脚本SHA与Graphic.arc/BLACK.PNG，失败保留当前菜单。

共享Runtime从原MAINMENU回想分支执行REPLAY_EXE，再由原正文入口守卫进入对应段；使用原Rio1/CP932。回想保留DISABLEDATA，禁止普通/快速存读与选择点回退；不伪造可保存的回想模式。自然结束经EVRET/TITLE/MAINMENU返回Scene，提前退出使用原ALBUM确认类型2及独立确认选项。原参数、证据边界和FA/FB纠正见[Scene规格](SCENE_REPLAY_PARAMETERS.md)；本轮验收另见round120报告。上文“回想未接入”描述的是对应历史轮次。
