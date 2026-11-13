# 其余四篇 AFTER Android 全程验收（round105）

接续round104安娜全篇Android和五篇共享ARM执行证据。本轮针对伊予、克莱尔、莉莉、GRAND的Android完整剧情与中途存读档、外部force-stop冷恢复；回想继续跳过。不把核心测试通过写成设备全程通过。

## 基线与验收约定

代码基线565c090，设备初始APK SHA256为1825448710b93c1eab1941e4ee1b08c7f098dfecfb8b361f6310a2c278b85597。仅使用LDPlayer index10 advhd-runtime-qa-20261111 / emulator-5574 / 005e2fff，备份原prefs、普通存档、安装包、既有外置文件及18份原资源元数据。原用户目录缺Rio1.arc/Chip8.arc/Graphic.arc，使用隔离合法资源root，不覆盖用户原档。

四篇原脚本及数量：IYO_14 480页、CLAIRE_13 379页、RIRI_16 408页、GRAND_1_15 186页。逐页核对独立CP932解码生成的UTF8摘要、姓名、line_id和resume PC；不提交原正文与资源。每篇约三分之一、三分之二处存档后从外部强制停止应用，再冷启动恢复并继续到原TITLE。检查entry永久旗标起点快照不被运行中新增旗标反写、资源指纹不变、恢复的正文/背景/缩略图与音频状态。

角色解锁位属于明确种子的UI夹具。伊予1107、克莱尔1113、莉莉1117完成位必须原剧情实际写出并在冷启动后保留；GRAND未证实有同样末尾完成位，不按编号臆造。最终统计区分全文核对、画面抽样、音频播放抽样和性能；最快文本/演出设置下功能通过不代表原速所有演出或稳定帧率。

## 实际执行记录

以下四篇均在最终d43f APK从首正文开始完整运行。16个阶段（每篇prepare/middle/end/title）通过；所有1453页的正文UTF8摘要、姓名、line_id顺序与独立原字节fixture一致，无跳页或重复；每阶段logcat未进入CO_01正文。

- 伊予：480页；第160/320页PC30388/56094保存并外部force-stop冷读，J4分别52354/91948字节，发布画面hash1718201759/661741341。自然TITLE及完成位1107再次冷启保留；实际音频进度抽样17次。
- 克莱尔：379页；第126/252页PC24969/50205，J4分别40500/83961字节，画面hash356355523/1190609657。自然TITLE及1113冷启保留；音频抽样15次。
- 莉莉：408页；第136/272页PC25512/51435，J4分别38261/81511字节，画面hash−1075500620/−1546507811。自然TITLE及1117冷启保留；音频抽样16次。
- GRAND：186页；第62/124页PC12589/24446，J4分别23426/46434字节，画面hash−1807478122/−1823094216。自然TITLE及再次冷启通过；音频抽样9次。没有为此篇制造完成位。

8处冷读的完整CPU边界图hash均与存前一致，保存JPEG缩略图逐字节核对。克莱尔两点保留hash/J4/XML/JPEG证据，之后伊予、莉莉、GRAND的6对另保存无损PNG，并独立逐像素核对1280×720 RGBA完全一致。克莱尔126页额外验证保存及冷读后live motion继续变化。entry种子快照及完整资源指纹跨冷读保持不变。

本机证据：round105-android-validation-summary.json、round105-offline-audit.json、主代理另行生成的round105-independent-final-audit.json，以及各阶段round105-after-*日志、XML与截图。音频共57次抽样确认MediaPlayer播放位置实际递增，逐页记录在播槽和时长；不据此宣称每条语音完整听验或精确音画同步。旧包的初轮结果及克莱尔失败单独归档，最终四篇结果均来自d43f，不混用旧包通过项。

### 克莱尔跨页动画存档修复

旧包在CLAIRE_13第126页PC24969的冷恢复暴露真实差异：首次发布T的CPU画面hash，现场1371508556，冷恢复−141416710。原0x47@0x5FDE设置st10的18秒位置动画（effect01、group1、curve0、indirect_mask0xC0，前两值引用变量5/6，repeat0、delay0）；0x48@0x600B的override0/mode0/flag0/空callback非阻塞播放，0x57@0x601F处理同层。它跨越正文页，不能把它误写成循环PNA动画。原字段审计见本机round105-claire-core-evidence.json。

旧存档仅保存PC，未保留前页停留时钟，因此连目标页首次T画面也无法重建。修复在既有ParallelTextVisible事件标记时间轨迹必需，沿用J4保存此前idle tick及输入事件；Android已有S事件路径保存发布T的冻结画面和缩略图。屏幕上的动画继续播放，不通过暂停动画或移动测试存档点规避问题。J1–J4事件身份及格式保持不变；旧档缺失的时钟历史不能凭空补回。

本轮生产改动仅bridge.rs和replay_journal.rs；不改变WS2语义、设备API或指纹门控。新包SHA256：d43fc974093e6207bcb1996e92434a33ee306d2eca7fe39b765329940596a4de。克莱尔126页新J4保存40500字节，目标T:CLAIRE_13:24969:125，存前及冷读冻结帧hash均356355523；保存和冷读后均观察到live motion画面变化。缩略图逐字节匹配发布边界图；之后继续到252页第二次存档、冷读并自然完成379页。

检查点断言等待T后的S快照及恢复结束O，避免只看到正文T就过早比较。验证仍限发布T/W/B边界，不宣称任意点击时刻动画相位或音频游标精确恢复。

## 独立原文与字段校验

生成器新增显式`--script`选择五个受测原SHA profile，默认Anna旧CLI保持兼容。原字节审计确认各正文0x14包含u32le连续line_id、NUL语音槽`char`、严格CP932正文、尾flag0；每个正文前一条均为相邻0x15（空姓名或%LC前缀，尾flag0）。因此姓名取自本页局部字段，不跨分支猜测继承。四篇全部控制符已覆盖：%K、%P与字面\n，伊予另有%XS21/%XE；未知控制符或非相邻姓名明确拒绝。

所有原WS2的SHA门控来自既有原参数规格；生成fixture只含哈希、短姓名和位置，不包含完整对白。原文仍需Android实际执行逐页比对，不能将静态扫描当运行通过。合成工具测试5项通过，包含ARC越界、SHA拒绝、语音槽/姓名/尾flag/页序/footer/控制符边界；原Anna467行再生与round104 fixture逐项一致。本机证据round105-after-fixture-field-audit.json及round105-fixture-unit-tests-final.log。


## 回归与剩余边界

最终同包旧回归通过：安娜前14页及冷读；未改变用户root的原开场槽103；原CO_01实际解锁CG1500/1632、BGM09旗标1038后再次冷启，EXTRA点击、锁定入口、CG浏览、BGM09实际播放/进度/停止及返回标题；自动和快速各写6次，只保留最新5份且其它档未改。CG附加差分和BGM01仍明确使用种子夹具，不冒称自然解锁。本机round105-after-anna_prepare/anna_cold/old_opening.log、round105-gallery-prepare/cold.log及round105-save-rotation.log保存结果。

本轮工作区450通过、0失败、92项因外部样本要求默认忽略；`cargo fmt --all -- --check`及工作区all-target Clippy通过。native轨迹测试17项通过，新增覆盖时间相关正文、前页idle重放、J1–J4事件串兼容及后续静态页仍需轨迹；ARM all-target Clippy和含影片ARM64 APK构建通过。Python独立字段工具5项通过。默认忽略的真实资源测试不能计为此次通过。

新轨迹要求针对已有指纹门控下的时间相关正文；AFTER入口具有完整资源指纹。本轮没有移动普通开场的首次指纹门控，不扩大到尚未可靠建立轨迹的路径。没有迁移旧PC-only存档中不存在的时钟历史，也没有增加任意时刻完整状态快照或音频游标保存。

回想继续跳过，其他角色主线、其他引擎版本和Android真机性能仍未因此验收。用户原18包目录缺失的三包仍需补齐；隔离测试目录不是补丁，也不会把原资源提交Git。


## 最终设备恢复

round105-final-cleanup.json确认：两prefs及普通存档恢复原字节，opening_checkpoint_v1 SHA256 dc3d4a375ac9eb2ae7a7e41688bc3b0cb0d90d60154c2093e5185321c2de436b，player_settings SHA256 ff56725254bc349db01f1c659a0a155253308e0d63f278fcda9a0f9d94797a8f。私有files恢复为空，隔离root、4份fixture、测试包及102个新增外置产物已移除，原13张截图hash未变。

原18资源的名称/尺寸/日期/权限和全部SHA不变，用户root指纹缓存SHA256 172d74dc2852cec6365fe9d0c2e473bfd6a02df166032e8b169b9303832c49e3保留。最终安装主APK回读SHA与d43f完整摘要一致；Neko未触碰。原测试证据留在本机analysis，Git只提交运行时修复、测试工具及文档。
