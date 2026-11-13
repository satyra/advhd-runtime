# 本地真实样本验证

已有 1 个本地真实游戏目录通过 ARC/PNAP 结构验证，见[样本报告](../../docs/compatibility/otohime-20261109.md)。此目录不包含游戏资源。crate 中构造的字节 fixture 只验证结构和错误路径，不能替代这里的测试。

新增手动启用的真实样本测试，命令与预算见 [REAL_SAMPLE_CHECK.md](REAL_SAMPLE_CHECK.md)。常规测试默认跳过该项；桌面真实样本测试允许单包最多 1 GiB，现有 CLI 的 256 MiB 限制不变。通过并不等于 WS2/图像像素/音频或游戏运行通过。

用户提供合法取得的游戏目录后，先在原路径执行只读检查，不拷入仓库：

```powershell
cargo run -p advhd-cli -- inspect-game 'D:/你的游戏目录'
cargo run -p advhd-cli -- inspect-arc 'D:/你的游戏目录/某个.arc'
cargo run -p advhd-cli -- inspect-pna 'D:/你合法提取的资源/某个.pna'
```

命令的参数与读取限制以 `cargo run -p advhd-cli -- --help` 为准。检查工具不执行游戏，发现 ARC/PNA 候选不意味着支持该游戏。资源名称中的用户路径和剧情信息在分享日志前应审查。

## 必须记录的证据

- 样本标识、合法来源与使用范围、语言/地区/发行/补丁版本。
- EXE 文件版本及 SHA-256；参与检查的文件大小及 SHA-256。
- 本项目提交号、工具命令、标准输出/错误和退出码。
- ARC 版本候选、索引项数、名称/长度/偏移对比；WS2 比较前区分原始字节与已解旋字节。
- PNAP 记录总数与非空数、XY/尺寸/未知字节、payload 内容与参考工具的对应结果。
- 每个结论的状态与适用范围：已验证、部分支持、尚未实现、未知。

参考工具只在本地运行；不要提交原版 EXE、资源、原剧情脚本、商业存档或未经许可的截图。先比较原始条目字节，再分析字段；工具之间的相同结果仍可能来自共同假设，需结合原版行为核验。

## 首个增量的验收上限

最初增量验证 WillV2 索引和 PNAP 索引/原始数据访问。后续已新增独立 PNG 像素解码测试，范围见 [PNG 像素报告](../../docs/compatibility/otohime-pixels-20261109.md)。音频解码、WS2/Lua 指令执行、剧情分支、渲染、播放、存读档及 Android 运行仍未实现，不能填写为通过。

若实际样本出现新的索引、错误边界、编码或额外资源格式，先更新带 hash/偏移/来源的规格，再添加失败用例和实现；禁止为了让扫描显示成功而忽略错误。


## AFTER 长程与 Unicode 回归

round104新增 `generate_after_unicode_fixture.py`：输入合法原Rio1.arc、advhd-cli路径和本机输出路径，生成限定原ANNA_1_12样本的467页UTF8摘要、位置及短姓名，不分发完整对白。用法、原SHA门控、Rust五篇自然结束测试与Android分段冷恢复边界见 [AFTER_LONG_RUN_VALIDATION](../../docs/AFTER_LONG_RUN_VALIDATION.md)。

独立外部输入边界回归不需要原资源：`python -B -m unittest discover -s tests/compatibility -p test_generate_after_unicode_fixture.py -v`。上方“首个增量”仅记录早期实现范围，当前实际功能应以相应阶段的设备验收记录为准。


round105扩展到五篇SHA门控profile，默认仍为安娜。其余四篇的生成命令：

```powershell
python -B tests/compatibility/generate_after_unicode_fixture.py <本机Rio1.arc> <advhd-cli.exe> <本机输出.json> --script IYO_14
```

`--script`另支持CLAIRE_13、RIRI_16、GRAND_1_15及ANNA_1_12。独立字段检查包含正文语音槽、CP932控制符、相邻姓名、页序和footer；输出只保留摘要和定位字段。Android `after_full_<1至4>_<prepare|middle|end|title>`分阶段验收，驱动必须在阶段间外部force-stop，并通过`after_round=round105`指定隔离资源目录。每篇两次冷读比较已发布T边界的完整CPU画面与缩略图；时间相关正文保存J4，须等T后的S和恢复结束O，不拿继续运动中的屏幕相位比较。详情及实际结果见[四篇Android验收](../../docs/AFTER_ANDROID_FULL_VALIDATION.md)。
