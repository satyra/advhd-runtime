# AdvHD 文件格式与指令调查

调查日期：2026-11-06（Asia/Shanghai）。状态：Phase 0 公开代码调查稿，**不是已通过游戏样本验证的正式规格**。

## 1. 证据与范围

本轮读取公开源码、许可证和作者说明；没有执行原版游戏或用真实游戏数据跑解析器。以下“代码证据”意为该实现这样读取/处理数据，不等同官方定义。“作者报告”不等同本项目复验。“推断”必须通过后续实验才能升格为规格。“未知”不补造含义。

调查范围限定为 Will/WillPlus/AdvHD 相关实现。`.arc`、`.pna` 等后缀并不具有跨引擎唯一性。没有证据将旧 Will 的所有格式、所有游戏归入 AdvHD WS2 兼容范围。

### 1.1 固定源码清单

- **G：GARbro**，`b09ee4570ccb1daf6ac56710ee8934dc0b8baeb0`。核查 `ArcFormats/Will/ArcWILL.cs`、`ArcPulltop.cs`、`ArcPNA.cs`。这些文件均有 MIT 授权头。[源码目录](https://github.com/morkt/GARbro/tree/b09ee4570ccb1daf6ac56710ee8934dc0b8baeb0/ArcFormats/Will)、[LICENSE](https://github.com/morkt/GARbro/blob/b09ee4570ccb1daf6ac56710ee8934dc0b8baeb0/LICENSE)。
- **A：arc_unpacker**，`456834ecf2e5686813802c37efd829310485c57d`。核查 `arc_will_archive_decoder.cc`、`arc_pulltop_archive_decoder.cc`、`pnap_archive_decoder.cc`；相关文件声明 GPL v3 或更新版。[源码目录](https://github.com/vn-tools/arc_unpacker/tree/456834ecf2e5686813802c37efd829310485c57d/src/dec/will)。
- **D：advhd_ws2_tools**，`d30d48c809b7c809fde21ab920aa5dd548a31d28`。核查 Reader、Struct、OpcodesList 和本文指令对应类，以及解旋入口、版本清单；MIT。[源码目录](https://github.com/DarthFly/advhd_ws2_tools/tree/d30d48c809b7c809fde21ab920aa5dd548a31d28)、[LICENSE](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/LICENSE)。
- **L：AdvHD2.1_WS2_Toolkit**，`20ea02b20a5d07b3a1ce91f8473f6170e03081bf`。核查 README 和 `src/disasm_ws2.py` 的操作数表、字符串读取与变换；未发现明确许可证，不能直接复制实现。[源码](https://github.com/Lite0812/AdvHD2.1_WS2_Toolkit/blob/20ea02b20a5d07b3a1ce91f8473f6170e03081bf/src/disasm_ws2.py)。
- **W：WillPlusManager**，`8de6f42cf4b379325e3547207ceb3db7e83c7e83`。核查仓库结构和 README；未发现明确许可证，不作为可复用代码授权来源。[README](https://github.com/marcussacana/WillPlusManager/blob/8de6f42cf4b379325e3547207ceb3db7e83c7e83/README.md)。
- **M：msg-tool**，`0356bb93be7c1f5b11ec22864919200cf7455e33`。核查 `ws2_disasm.rs` 的通用读取和操作数表；根 LICENSE 是 GPL v3，具体文件适用及版本选项引入前再审。[源码](https://github.com/lifegpc/msg-tool/blob/0356bb93be7c1f5b11ec22864919200cf7455e33/src/scripts/will_plus/ws2_disasm.rs)、[LICENSE](https://github.com/lifegpc/msg-tool/blob/0356bb93be7c1f5b11ec22864919200cf7455e33/LICENSE)。

搜索还发现 GalArc、Inori/FuckGalEngine 的 AdvHD 工具线索。GalArc 对应 raw/API 路径本次返回 404，未完成核查；后者未完成许可证与实现核查。均不作为本稿字段规格或可合法复用代码的依据。搜索命中不等于已研究实现。

## 2. ARC：至少区分两种布局

下面偏移均以字节计；多字节整数为代码读取的 little-endian。类型标记描述存储宽度，不能据此推断所有数值域合法。两种实现都没有可依赖的固定魔数签名，检测需要结构校验。

### 2.1 WillV2 / Pulltop ARC（优先目标）

**代码证据 G/A 一致：**

- 文件 `0x00`：4 字节条目数。G 按有符号 int32 读取并校验正数范围，A 使用 u32。
- 文件 `0x04`：u32 `index_size`，不包含开头 8 字节。
- 索引从 `0x08` 开始，数据区起点 `data_base = 8 + index_size`。
- 每条依次为：u32 `size`、u32 `relative_offset`、UTF-16LE 的 NUL 终止文件名；终止符为一个零 code unit，条目长度可变。
- 实际数据地址 `data_base + relative_offset`；不是相对当前条目，也不是文件绝对偏移。
- G 要求读完指定条目后正好到达数据区起点，并检查条目范围落在文件内。

来源：[G ArcPulltop.cs](https://github.com/morkt/GARbro/blob/b09ee4570ccb1daf6ac56710ee8934dc0b8baeb0/ArcFormats/Will/ArcPulltop.cs)、[A arc_pulltop_archive_decoder.cc](https://github.com/vn-tools/arc_unpacker/blob/456834ecf2e5686813802c37efd829310485c57d/src/dec/will/arc_pulltop_archive_decoder.cc)。

**条目变换代码证据：** G 对 WS2 和 JSON 条目逐字节循环右移 2 位；当 ARC 文件名含 `Model` 时走不做此变换的路径。这是工具中的策略，不是已证明适用于全部游戏的命名规则。A 的这个解包器返回原始条目，不替 WS2 做该变换。因此同一 ARC 用不同工具导出可能得到不同字节。

变换表达式（8 位）：`decoded = (encoded >> 2) | ((encoded << 6) & 0xff)`；逆变换是循环左移 2 位。该操作是字节混淆，不据此推断存在密码、压缩或身份认证。

G 对 `.PSP` 还有独立解压路径：先读解压后长度，使用 0x1000 环形窗口和控制位驱动的字面量/回引用，结果作为 PSB 类资源处理。这说明“ARC 一概没有压缩”不成立；也不能反向声称所有 ARC 条目都压缩。PSB 内部结构与运行时用途本轮未知。

**Rust 规格化要求（设计）：**

1. 分开提供原始条目与按 profile 还原的逻辑条目，元数据记录变换来源。不得对已由 GARbro 还原的脚本再次右旋。
2. checked 算术验证索引、相对偏移、长度及 UTF-16 终止符；UTF-16 不合法时保留原始文件名字节并报告错误，不静默替换后错误匹配资源。
3. 对未识别 profile 报告多候选/未知，不以“能读出几句文本”自动确认整个 ARC 或脚本版本。
4. 重名覆盖、大小写比较、patch ARC 优先级、松散文件覆盖顺序均未知，不能自行套用宿主文件系统规则。

### 2.2 旧 Will ARC（相关背景，不等同 WS2）

G/A 实现分类索引：文件起点 u32 扩展类别数，随后每类 12 字节记录：4 字节扩展名区域、u32 类内文件数、u32 该类文件表的绝对偏移。文件记录为定长名称区域（尝试 9 或 13 字节）、u32 数据大小、u32 数据绝对偏移。名称扩展名从类别信息拼接。G 对 SCR/WSC 有脚本字节右旋处理。

来源：[G ArcWILL.cs](https://github.com/morkt/GARbro/blob/b09ee4570ccb1daf6ac56710ee8934dc0b8baeb0/ArcFormats/Will/ArcWILL.cs)、[A arc_will_archive_decoder.cc](https://github.com/vn-tools/arc_unpacker/blob/456834ecf2e5686813802c37efd829310485c57d/src/dec/will/arc_will_archive_decoder.cc)。

注意：两个布局的偏移基准不同；9/13 是这些工具的候选名称宽度，不是已验证的完整版本历史。旧脚本的 VM 不能从 WS2 规则自动导出。首期只实现样本实际需要的布局，旧 Will 扩展范围另行审核。

## 3. PNA / PNAP

### 3.1 容器结构

**代码证据 G/A：** 魔数为 ASCII `PNAP`（字节 `50 4E 41 50`，LE u32 为 `0x50414E50`）。名称常写 PNA；不要将文件后缀直接当魔数字符串。

- `0x00..0x03`：魔数。
- `0x04..0x0F`：12 字节，本次核查的两个解包器没有解释，**含义未知**；不能直接命名为版本/画布宽高。
- `0x10..0x13`：4 字节记录数；G 读取 int32 并校验，A 读取 u32。
- 表起点 `0x14`；每条固定 `0x28`（40）字节。
- 全表之后开始图像数据：`payload_base = 0x14 + count * 0x28`。

G 对每条记录使用如下字段（偏移相对记录首地址）：

- `+0x00..+0x07`：未知。
- `+0x08`：i32，G 命名为 OffsetX。
- `+0x0C`：i32，G 命名为 OffsetY。
- `+0x10`：u32，G 用作 Width。
- `+0x14`：u32，G 用作 Height。
- `+0x18..+0x23`：未知。
- `+0x24`：u32，当前图像数据长度。

数据按记录顺序紧接存放，当前偏移由此前长度累计得到。长度为零时 G/A 不输出图像条目；本项目需要保留该记录及原始序号，防止脚本引用子图编号时因删除空记录而错位。零记录表示占位、禁用、复用还是其他含义，**未知**。

来源：[G ArcPNA.cs](https://github.com/morkt/GARbro/blob/b09ee4570ccb1daf6ac56710ee8934dc0b8baeb0/ArcFormats/Will/ArcPNA.cs)、[A pnap_archive_decoder.cc](https://github.com/vn-tools/arc_unpacker/blob/456834ecf2e5686813802c37efd829310485c57d/src/dec/will/pnap_archive_decoder.cc)。

### 3.2 像素、压缩与 alpha

PNAP 是多图数据容器；A 导出条目并猜测格式，G 通过通用 `ImageFormat.Read` 解码。因此常见 PNG 数据可交由标准 PNG 解码器，但不能宣称所有 PNAP payload 永远是 PNG。若确认是 PNG，其压缩由 PNG 格式处理，不应凭空为 PNA 发明专用压缩算法。

G 在读取像素后对非 0、非 255 的 alpha 执行颜色反预乘：每个 B/G/R 通道按整数 `c * 255 / alpha` 处理，alpha 不变。该代码支持“至少工具预期某些 PNA 像素是预乘颜色”的结论；并不能证明原引擎所有版本、所有图层都采用同一种混合约定。

必须测试透明边缘、alpha=0/1/128/255、色彩空间、截断与尺寸不一致情况。渲染端需声明 straight/premultiplied alpha，避免解码后再次错误预乘或反预乘。最终以原版画面和原始 payload 的像素对照定规则，而非只看导出图是否“像是正确”。[G 像素实现](https://github.com/morkt/GARbro/blob/b09ee4570ccb1daf6ac56710ee8934dc0b8baeb0/ArcFormats/Will/ArcPNA.cs#L100-L131)。

仍未知：全局画布、帧 ID/用途、组合层级、锚点、动画时间、口型/表情关联及上述未解释字段。容器存在多图不自动证明它是按时间连续播放的动画。

## 4. WS2：已有结构成果，尚无完整执行规格

### 4.1 外层与读取模型

D 的 `Struct` 逐次消费一个字节作 opcode，通过指令类按版本读取参数。所读字段包含 u8、LE u16/u32、字符串和 4 字节 float。D 的 float 使用 PHP 原生格式 `f`，这本身不是端序无关规范；Rust 应依据目标平台样本验证后显式读取 LE 浮点位模式，不照搬宿主相关行为。[Struct](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Struct.php)、[Reader](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Reader.php)。

没有发现可据本次资料认定的、所有 WS2 通用的固定文件头/版本字段。D 对特殊起始零字节有处理分支，这不能推广为通用“跳过零字节”规则。字节混淆在解码前按已知 profile 处理。[入口与解旋](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/ws2_decompile.php)。

字符串：D 旧路径按单字节 NUL 终止字节串读取，不证明每个地区版编码都相同；日文 Shift-JIS/CP932 是需用样本区分的候选。D 在版本值大于 2 时切换 UTF-16 读取；L 的 2.1 工具明确读 UTF-16LE 零 code unit 终止串。ARC 文件名 UTF-16LE 与 WS2 对话编码是两个独立问题。

### 4.2 年代与版本证据

D 的 VERSIONS 清单报告：早期 2012 年日文《If My Heart Had Wings》对应 EXE 1.4.1.2/3、脚本标记 1.4；2013 年部分作品对应 1.0.6/1.2.1 EXE、脚本标记 1.06；2019 年 Flight Diary 英文版对应 1.9.3/1.9.4 EXE、脚本 1.9；2026 年 OfficeLove 对应 2.1.1.0 EXE、脚本标记 2.11。**这些日期和版本均为作者报告，不是本项目读取 EXE 所得。** [固定版本清单](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/VERSIONS.md)。

由此只能得出：需要多 profile，EXE 版本和工具的脚本版本标记不可直接互换，年代不保证单调布局演进。尚未建立各年代 ARC/PNA 字段差异的真实样本矩阵；本轮不能声称旧新 PNA 完全一致。

### 4.3 可作为指令登记起点的条目

以下来自 **D 固定提交中的解析行为**。名字是研究工具作者命名，不是官方 opcode 名。`S` 指当前 profile 的终止字符串，长度包含终止符；`B[n]` 为 n 个不解释的字节。除明确宽度外，不把作者变量名当语义证据。全部仍需样本复验。

1. **0x06 / Jump**：`u32 target`，总长 5。D 把 target 与从脚本起点累计的指令位置关联成标签，支持“脚本绝对字节偏移”的结构推断；执行时是否有附带状态变化未知。[Jump.php](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes/Jump.php)。
2. **0xE6 / ConditionalJump**：`u32 target1, u32 target2`，总长 9；条件来源、真/假目标顺序未知。[ConditionalJump.php](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes/ConditionalJump.php)。
3. **0x01 / Condition**：先读 u8 配置；D 对 `[2,128,129,130,192]` 或配置 3 且后续字节属于特定集合时，再读 u16、float、两个 u32 指针。该判别含样本启发式，存在错分边界风险，不可直接升级为通用规格。M 的操作数表则列固定 `B,H,F,A,A`，是需要按 profile 和样本裁决的差异，不能通过“选一个能跑的”掩盖。[Condition.php](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes/Condition.php)、[M 操作数表](https://github.com/lifegpc/msg-tool/blob/0356bb93be7c1f5b11ec22864919200cf7455e33/src/scripts/will_plus/ws2_disasm.rs)。
4. **0x0B / SetFlag**：`u16 id, u8 value`，总长 4；是否布尔、作用域、存档持久性未知。[SetFlag.php](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes/SetFlag.php)。
5. **0x6E / SetVariable**：`S variable, S value`；不据此断定所有变量是字符串，转换/表达式规则未知。[SetVariable.php](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes/SetVariable.php)。
6. **0x04 / RunFile**：终止字符串，继承通用字符串指令；是否 call、是否保存返回地址未知，不实现成臆测的函数调用。[RunFile.php](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes/RunFile.php)。
7. **0x1C / ExecuteFunction**：两个 S，版本 ≤1.0 时 B[2]、>1.0 时 B[3]。函数注册表、参数解释、回调和返回约定未知。[ExecuteFunction.php](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes/ExecuteFunction.php)。
8. **0x0F / ShowChoice**：u8 数量，重复 u16 ID、S 文本、4 个配置字节；最后配置字节为 6 时接 u32 目标，为 7 时接 S，其他值该工具报错。显示条件、选择状态和回调语义未知；作者对数量字段有猜测注释。[ShowChoice.php](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes/ShowChoice.php)。
9. **0x14 / DisplayMessage**：u32 ID、S、S；版本 >1.06 再读 u8，旧版无该字节。D 对非零附加字节报错；排版控制、打字速度、点击/语音等待未知。[DisplayMessage.php](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes/DisplayMessage.php)。
10. **0x11 / SetTimer**：S，版本 >1.4 加 u8，然后 float；工具称该浮点为 seconds，但计时单位/触发时刻/暂停规则未验证。[SetTimer.php](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes/SetTimer.php)。
11. **0x12 / StartTimer**：S 后 B[2]，版本 >2.1 时 B[3]。不是已证实的通用 WAIT 指令。[StartTimer.php](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes/StartTimer.php)。
12. **0x1E / PlayMusic**：两个 S，版本 ≤1.06 时 B[13]，>1.06 时 B[17]。可定位名称/文件引用候选；不能把未知配置字节擅自命名为音量/循环/淡入。[PlayMusic.php](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes/PlayMusic.php)。
13. **0x33 / SetBackground**：D 读取两个 S；L 的 2.1 表列出额外字节操作数，不能跨版本套用 D 此类的长度。命名支持背景资源研究线索，不证明坐标/混合/生效时机。[SetBackground.php](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes/SetBackground.php)、[L 的 OPCODES](https://github.com/Lite0812/AdvHD2.1_WS2_Toolkit/blob/20ea02b20a5d07b3a1ce91f8473f6170e03081bf/src/disasm_ws2.py)。
14. **0x39 / DisplayCharacterImage**：S、B[3]，再按第 3 个配置字节计数读取 u16 数组；ID 是否直接映射 PNA 原始记录序号待验证。[DisplayCharacterImage.php](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes/DisplayCharacterImage.php)。
15. **0xFF / FileEnd**：u32 与 B[4]，总长 9；不可当成单字节文件尾，也不能直接推断为 VM return。[FileEnd.php](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes/FileEnd.php)。

这不是完整 opcode 表。其余指令要逐个登记参数读取路径、版本分支和语义实验；不得按名称或相邻编号补出不存在的算术、栈和返回指令。

### 4.4 已知局限及未知项

- D 有大量 `Unk*` 与原始配置块，说明结构可搬运不等于语义已识别。
- D/M/L 在某些布局和启发式上不一致；不能简单合并表并宣称兼容。
- 回编译字节相同只能证明该样本在该工具转换下可逆，不能证明 VM 的分支、时序和副作用正确。
- 变量的类型/范围、算术/字符串表达式、条件寄存器、调用栈、函数返回和作用域未知。
- 标准入口脚本、配置驱动入口、脚本文件切换与结束语义未知；不硬编码 `title.ws2` 为所有游戏入口。
- 事件注册/注销、原生函数映射、回调重入、异步完成顺序未知。
- 等待/跳过/自动模式对动画、音频和日志的影响未知。
- 原版存档二进制布局、校验、全局已读记录和恢复契约未知。

## 5. 资源引用、演出与音频调查结果

**已获得的代码线索：** D 存在背景、PNA、图层、遮罩、效果、人物图像、电影、音乐和音效等指令类及资源引用 validator。可据此为样本建立“脚本偏移→原始参数→候选资源”的索引；名字不是所有参数含义的证明。[指令目录](https://github.com/DarthFly/advhd_ws2_tools/tree/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/Opcodes)、[FilesValidator](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/Ws2/FilesValidator.php)。

**图形未知项：** 背景切换是否立即提交、人物坐标系/锚点/排序、图层命名作用域、CG 解锁、透明度范围、插值曲线、遮罩阈值、动画帧率、对话框与字体配置、特殊天气效果的时间基准。PNA 未知字段不能直接充当这些答案。

**文本未知项：** 全部编码族、ruby 与控制序列、行宽和禁则、原字体取得/回退、对话与日志是否采用不同处理。不能把所有 WS2 的非零字节简单当 UTF-8。

**音频证据边界：** G 的容器候选列表含 OGG，但不是目标样本的全量格式清单。语音/BGM/SE 是否共用指令、多个通道如何分配、混音增益、播放队列、循环点、暂停/恢复、同步事件均未完成语义核验。后续先识别真实 payload 的魔数/编码参数，再研究控制命令；不以“声音能播”代替兼容性判定。

## 6. 后续独立逆向实验与验收

### 6.1 先建立样本证据

每个样本保存来源与许可依据、游戏构建/地区/语言/补丁、EXE 和资源 SHA-256、工具提交、提取选项及脚本原始/还原状态。通过官方体验版或用户合法购买副本取得；当前样本数为 0。正式规格必须注明适用的精确样本集合。

将原版 Windows 运行作为行为基准：记录输入、时间、脚本位置线索、资源切换与截图/音频事件。需要调试或最小差分实验时在合法使用范围内进行；不提交商业 EXE、资源、含剧情文本的 trace。独立实现保留事实记录与来源，不逐句转译授权不明源码。

### 6.2 ARC/PNA 测试

- ARC：目标样本目录清单和大小一致；比较原始条目 hash。跨工具比较 WS2/JSON 时显式统一解旋状态；PNG/PNA/音频原始数据分别对比。
- 畸形 ARC：截断索引、缺终止符、越界偏移、溢出长度、非法名字、名称冲突；不能因外部输入而无限分配、越界或产生路径逃逸。
- PNA：核查 0/非0 长度记录、负偏移、大尺寸、payload 与元数据尺寸冲突、alpha 边缘；保留原始编号。
- 通过标准 PNG 解码与导出工具比对后仍需对照原版组合结果，避免多个工具共享同一错误假设。

### 6.3 WS2 解码与语义测试

先给每条指令建立登记：`profile、opcode、参数宽度/条件、总长度规则、地址基准、语义、未知字段、源码链接、样本 hash+偏移、测试 ID`。解码与执行证据分别评级。

解码验收：可达代码段没有未知边界；所有已知跳转目标对齐；重编码验证保留位模式；不同工具差异有解释。静态全文件扫描若遇嵌入数据不得强行当 opcode；可达分析也不能掩盖未执行分支。

执行验收：用真实剧情中变量赋值/分支/跨脚本调用片段记录前后状态；研究浮点/整数行为、作用域、返回位置和持久性。选择分支至少覆盖两个结果，不能仅测试默认路线。

等待验收：分别测试输入等待、定时、转场、语音结束，以及暂停后恢复；对同帧多个事件固定输入重复实验。无法识别完成条件的指令不能用固定 sleep 假装完成。

存档验收：在分支前后、文本显示中、音频和动画活动时按允许安全点保存；恢复后比较后续输入下的变量、场景、音频位置和路径。自有格式验收与原版存档互通验收分开。

未知 opcode/未知语义的错误报告包含：游戏/profile 指纹、脚本标识、PC、opcode、有限长度原始字节上下文、上一指令、调用链/等待状态。运行模式立即停止；分析模式可展示残余原始数据但不得猜长度执行。默认本地记录，分享前去除剧情文本和敏感路径。

### 6.4 当前状态

公开研究层：ARC/PNA 为“已有可复用结构成果”；WS2 为“部分结构和版本差异已知”；VM/调度/存档/复杂演出语义为“未知或待验证”。

本项目实现层：目录识别、ARC/PNA 读取、WS2 解码、VM、背景/人物/文本/转场、音频、存档、分支及 Android 客户端全部 **尚未实现**；真实样本验收全部未执行。本轮没有“已验证兼容”的游戏。

## 7. 变更记录

2026-11-06：首次公开资料与固定提交源码调查。输出已知结构、可复用工具授权边界、主要冲突、未知项和验证方案。未添加解析器、VM 或模拟游戏脚本；未执行代码回归测试。进入下一阶段前等待用户审核本稿及配套可行性分析。
