# Scene 场景回想接入与验收（round120）

## 实现与原版依据

本轮接通原鉴赏 Scene 两页18项。原Lua决定入口、按钮、缩略图、flag1100..1117门控和编号；共享Rust校验原样本SHA，执行MAINMENU→REPLAY_EXE→Rio1正文。Android只消费解释后的菜单、音频、渲染与退出操作。入口不会清除原Scene脚本未要求清除的低区变量。

原正文使用Rio1/CP932，与汉化AdvHD.cmv来源区分。18段连续重放的控制流数据流核查覆盖3700次变量读取：36次为每条固定的flag127与number110入口依赖，其余3664次均先写后读。因而本轮已限定回想不需要继承前次遗留局部变量；此结论不推广到其它脚本或未知参数。

自然结束执行EVRET→TITLE清理→MAINMENU原openGallery(2)，恢复Scene页码和音乐120；静音保持静音。提前退出使用原TITLE→ALBUM确认映射和独立skip_confirm_2，清理旧会话、等待、历史、声音后回Scene。保留原DISABLEDATA：普通/快速存读、选择点回退不可用，不添加回想存档语义。

退出清场同时依据既有槽1是否存在恢复读档按钮，避免DISABLEDATA解除后按钮仍残留禁用状态；保存按钮继续只在有效剧情等待点开放。

启动前检查脚本与BLACK.PNG，失败保留菜单。新增的必要Runtime支持均有原证据：BLACK.PNG走Graphic.arc；REPLAY_EXE的FD；29通配正时长淡出与1F精确槽停止的差异；CLAIRE_09异步Mosaic(25/style0/1.5秒/mode0)与角色动画/独立计时器同时推进。FA/FB旧文档误记已纠正，未实现未使用的未知分支。

参数和证据边界见[Scene规格](SCENE_REPLAY_PARAMETERS.md)。商业脚本、资源和原程序仅在本机，未加入仓库。

## 回归

- 工作区：517通过、123忽略；忽略项不计作通过。
- Clippy：工作区所有targets，warnings作为错误，通过。
- 原Lua鉴赏9项通过，覆盖既有CG/BGM/AFTER及Scene；缺少脚本或BLACK.PNG时菜单状态保持不变。
- 原18条分派、入口和退出守卫控制流测试通过。
- 共享Runtime全18段、6527页通过独立原Rio1正文摘要、精确PC、脚本身份、永久位保留和自然返回校验；旧安娜AFTER全文回标题回归通过。
- 音频停止与异步Mosaic针对性回归通过。原机oracle明确标注资源、分配、事件等边界桩，不将其当作完整原GUI运行。

## 专用模拟器

验收仅使用LDPlayer index10 `advhd-runtime-qa-20261111`、ADB `emulator-5574`、设备序列`005e2fff`。round120建立新备份与归属收据，隔离资源根补Rio1、Chip8、Graphic，未改原游戏目录。

- ARM64设备回归187项全部通过：VM 112、音频停止4、转场8、Android native 63。
- Scene全18段共6527页逐页核对独立原文摘要、姓名、PC与脚本身份，全部自然返回Scene；存档Map和XML保持不变。菜单覆盖无解锁、18个单独解锁位、两页、锁定项与空槽。
- 提前退出覆盖音乐20、1与静音0，确认ALBUM独立选项、取消行为、页码和音乐恢复，以及会话、等待、历史清理。
- 既有CG/BGM实际进度准备后冷启动回归通过；安娜AFTER的14页、语音、槽90存档与冷启动恢复通过。
- 保留两个修复前证据：第12段原Mosaic参数被拒绝，修复后全文通过；旧构建返回后读档按钮残留禁用，新构建针对性回归通过。
- 全18段验收随本轮增量修复完成；最终APK另跑第9段完整53页，以及音乐20、1、0三组退出回归，验证最终读档状态修复。未声称最终APK再次全跑18段。

最终APK SHA256：`8a0eaf878e2c450f7563f609ec66c51be880940cbdfd0e9c39c05040b56cfd95`。最终构建包含ArcFileName原样本守卫。

清理已完成：原设置、存档、缓存、资源和文件清单比对无差异，原临时文件无缺失，本轮临时文件无残留；测试APK已卸载，保留最终生产APK。`cleanup.log`记录`differences=[]`、`missing_original_tmp=[]`、`remaining_round_tmp=[]`及设备生产APK摘要。

`evidence-manifest.json`记录本轮证据的SHA256和大小；`validated-device-summary.json`记录18段、6527页实际结果。验证脚本检查全文与独立夹具一致，并核对各阶段结果，修复前失败作为对照证据单独保留。

本机证据根：`D:/codex/analysis/round120`。独立原文夹具由原操作数生成，包含每页SHA、姓名、PC；未使用Runtime实际输出反向构造预期。所有设备解锁种子明确标为测试夹具，不当作自然解锁证据。
