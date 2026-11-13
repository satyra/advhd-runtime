# AFTER 长程执行与恢复验证（round104）

本轮接续round103的五入口与安娜14页验收，目标是原剧情正常结束、返回标题及保存实际产生的完成记录。回想不在本轮范围。原资源、完整正文、图片与商业程序留本机。

## 原脚本边界

对既有原WS2完整扫描按指令边界统计：安娜4516指令/467条0x14，伊予4242/480，克莱尔3928/379，莉莉3892/408，GRAND1849/186。这是静态数量，不等于实际路径经过页数。五份正文仅调用LAYER_ORDER。前四份结尾均有受flag127及回想编号控制的EVRET分支，正常AFTER应绕过该分支，执行清层、转场、定时器并转入TITLE。

正常尾跳TITLE的原PC分别为ANNA_1_12 89003、IYO_14 86002、CLAIRE_13 77643、RIRI_16 78545、GRAND_1_15 37605。前四份正常结束写入完成旗标分别为0x0B@88868→1103、@85867→1107、@77508→1113、@78435→1117，值均为true；GRAND没有同样的末尾旗标写入，不能按编号臆造。输入仅种原角色解锁位，不预种这些完成位。

本机逐字段证据：round104-static-after-boundaries.json、round104-anna-tail-parameters.json、round104-after-completion-flags.json。已有指令语义不因增加测试而重新解释；发现新组合时另核对原处理器。

## 执行与验收契约

新原资源Rust测试取消文本页数限额，逐页记录script/from/resume，只有收到唯一一次原TitleMenu请求才算自然结束。单纯返回true、到文件尾或固定页数均不合格。正文提供继续输入，动画等待不注入提前点击；异步正文按已有can_auto_advance契约处理。未知选项立即报告，不自动任选。Rust测试不调用惰性render，因此不代替Android画面和播放验收。

Android长程需要完整原文摘要核对、中途保存与外部force-stop恢复、自然结束后的完成位持久化。测试种子解锁不代表五条角色主线真实通关。原有共通线中文存档和鉴赏仍须回归。设备限AdvHD独立实例，原用户资源不改。

## 实测结果

以下仅记录实际完成的验证，CPU执行、Android显示与冷恢复分别列出。

### 长篇执行预算阻塞

首轮完整安娜运行在第424页后、PC80175操作码0x15耗尽dispatch预算。旧计算从入口MAINMENU的有限前缀构造约四千次额度，只有有界transferred_text_limit才额外计入资源规模；取消页数限制反而沿用短入口额度。已有idle等待continue在dispatch计数之前，所以根因不是把空闲帧当指令。

修复策略限定在无页数上限的转移剧情：VM实际消费文本等待并发布TextPageConsumed后，重置连续dispatch计数。有界探针仍保留原全程预算，脚本跳转本身不重置，避免无文本跨脚本循环绕过保护。不无限增加额度，不把到第424页记为故事结束。首轮快速输入与后续自然动画等待运行分开保留证据。

### 安娜 ARM 自然执行

修复前快速输入和自然动画两版均在424页PC80175触发预算保护；分别约92.75/92.74秒。修复后原资源ARM测试实际执行467页，最后正文from88620/resume88686，唯一一次TitleMenu、91个AnimationWait、100个parallel poll，完成位1103确实由原脚本产生，耗时103.13秒。日志round104-arm-anna-natural.log；修复前自然失败另存round104-arm-anna-natural-budget-failure.log。此结果没有请求惰性render，不宣称已逐帧检查全部动画。

代码复核确认StillWaiting分支先消费并移除真实正文等待，再登记新token；非文本输入返回Retained或Ignored时不续预算。故不是通过任意点击重置保护。

修复APK SHA256 `d19528c26d9562801d33807176537ed8849676b0b7b624a729a8f38197338e49`。默认workspace448通过、0失败、92外部用例ignored；workspace及ARM lua-menu all-target Clippy -D warnings通过。新增五长程原资源用例在lua-menu feature下显式ignored，需设备实际运行，不计入默认测试通过数。

## 可复现的正文校验

`tests/compatibility/generate_after_unicode_fixture.py` 接受本机合法Rio1.arc、已构建advhd-cli和输出JSON路径，按原脚本SHA门控，严格CP932解码并仅处理本样本已见文本控制符。输出467页的script、from/resume、line_id、UTF8摘要与短姓名，不输出对白或原资源；临时提取目录退出后删除。Android通过测试私有目录的round104-anna-unicode-fixture.json读取，并逐页核对文本摘要、姓名及连续line_id，未覆盖的页明确失败。

运行方式：`python tests/compatibility/generate_after_unicode_fixture.py <合法Rio1.arc路径> <advhd-cli可执行文件> <本机输出JSON>`。生成的原文派生fixture留本机；不要把游戏封包或提取脚本提交仓库。

生成工具的独立合成回归3项通过：损坏ARC头/索引/未终止名称/越界payload均明确拒绝，非目标脚本SHA拒绝，控制符剥离保持换行并拒绝未知控制符。可运行 `python -B -m unittest discover -s tests/compatibility -p test_generate_after_unicode_fixture.py -v`，不需要商业资源。实际467行生成结果另与本机独立fixture逐项一致。

### 其余 ARM 长程

克莱尔实际379页，末页77076→77180，TitleMenu一次、85次动画等待、72次parallel poll，原完成位1113真实产生。GRAND实际186页，末页37274→37334，TitleMenu一次、39次动画等待、96次parallel poll；本例completion_flag=None，不据角色编号推造1123或其他完成位。功能测试与Android同时运行的部分不用于性能或帧率结论。日志round104-arm-other-four-natural.log。

### 安娜 Android 全篇与中途冷恢复

d195候选在专用模拟器实际完成全部467页，逐页对照独立原文摘要、姓名及连续line_id，未跳页或重页。第200页PC39293保存槽91并外部force-stop；冷读后推进到第400页PC75973再次保存并冷读；最终467页自然返回标题，非预种的完成位1103新增，外部force-stop后仍保留。两处存档entry均保持`S1:after:1:1008`，没有把运行中发现的旗标反写进启动快照。此轮使用最快文本/演出设置做功能验收，不据此声称原速所有动画或帧率已验证。

日志round104-after-anna_full_prepare/middle/end/title_cold.log与对应logcat；本机保留200/400页存档XML及摘要轨迹。图片、正文与存档都不入Git。

### 莉莉第8号转场阻塞

其余四线首轮3通过1失败：莉莉第二页后的0x65@1021返回started=false/batch_end=true，被宿主原断言拒绝。原字段为effect8/style0/primary1秒/secondary0/mode2/空资源，不是允许忽略的空动画。根因是宿主effect_available缺8号对象；放宽断言会漏掉实际演出与等待，不能作为修复。现按原0x5173A0采样实现反向横条揭示，完整参数、处理器及像素证据见 [EFFECT8_TRANSITION](EFFECT8_TRANSITION.md)。最终候选APK为`807a6ee266b6a0f5d7d232dc9e865e86bf487d95640cc18d61a55ced3507e7bc`，其设备结果另补。

伊予原资源ARM实际480页，末页85609→85685，TitleMenu一次，79次动画等待、57次parallel poll，原完成位1107观察通过。莉莉失败记录保留于round104-arm-other-four-natural.log，不能将该轮四线标为全通过。

最终候选更新为 `1825448710b93c1eab1941e4ee1b08c7f098dfecfb8b361f6310a2c278b85597`：效果8无条件选择真实合成类型，再由既有上下文检查拒绝未验证的并行/非场景组合，避免落回普通Picture；没有修改效果7的旧分支。最终workspace449通过、0失败、92 ignored，workspace与ARM all-target Clippy通过；Python边界3项通过。完整日志round104-workspace-final.log、round104-clippy-final.log及round104-effect8-boundary-clippy.log。

设备仪器的两次失败单独保留：测试源文件曾被Windows Python默认GBK写出，使中文status匹配错误；改为显式UTF8和Unicode转义。随后反射误取派生Drawable没有声明的bitmap字段，改为既有BitmapDrawable.getBitmap()接口采样。两项均是测试修正，不作为生产引擎故障，也不以降低中间帧数量要求掩盖失败。

最终1825候选从保留的400页存档再次冷读至467页自然标题、完成位1103再次冷启动保留通过。旧Opening原槽103中文摘要、原鉴赏CG/BGM冷进程持久及六次自动/快速档各保留五份回归均通过。安娜1–400页的完整逐页验证来自同轮d195，其后生产增量仅新增效果8与其受测外上下文拒绝；安娜尾段在最终包复验，不混称全程均以最终APK重新运行。

### 最终莉莉与全部五篇边界

最终ARM莉莉完整408页，末页78138→78228，唯一TitleMenu、86次动画等待、51次parallel poll，原完成位1117真实观察；90.92秒，round104-arm-riri-final.log。至此五篇分别467/480/379/408/186页均实际自然结束。此为共享核心整篇执行证据，不是五篇完整Android画面/音频人工验收。

最终1825 Android莉莉0x65@1021采到17个不同已应用CPU画面；主代理复核底部条带揭开方向。转场不提前点击，完成后原正文PC1224及后续至2454前8页摘要与姓名通过。UiAutomation完成态在等待两次postOnAnimation后截取，主代理确认PC1224、正文、姓名、房间背景及消息窗正确；此前一帧滞后的截图不冒充完成态。

## 最终设备与资源清理

仅LD index10 advhd-runtime-qa-20261111 / emulator-5574 / 005e2fff。两prefs及普通存档恢复为初始字节（opening_checkpoint_v1 SHA dc3d4a375ac9eb2ae7a7e41688bc3b0cb0d90d60154c2093e5185321c2de436b；player_settings SHA ff56725254bc349db01f1c659a0a155253308e0d63f278fcda9a0f9d94797a8f）。私有files为空，隔离root/fixture/ARM二进制/测试包与50个新增外置产物删除，既有外置截图保留。最终APK回读SHA与1825一致。

用户原18封包未改，真实root指纹缓存172d74dc2852cec6365fe9d0c2e473bfd6a02df166032e8b169b9303832c49e3保留；Neko未触碰。原目录仍缺Rio1.arc、Chip8.arc、Graphic.arc，本轮使用隔离合法原档验收，不表示缺档目录可直接运行后日谈。完整清理证据本机round104-final-cleanup.json。

下一步仍是其余四篇Android长程显示/音频/冷恢复覆盖，以及更多原版演出组合和真机验证。回想未接入，未宣称稳定帧率或其他引擎版本兼容。


round105接续：上述“其余四篇Android长程”缺口已完成，四篇1453页、8处中途冷读及自然标题通过，并修复克莱尔跨页动画轨迹遗漏。范围和新包证据见[四篇Android全程验收](AFTER_ANDROID_FULL_VALIDATION.md)。本页round104结果作为历史基线保留。
