# ARC / PNAP 真实样本检查

WS2 的独立只读扫描见 [WS2 检查](WS2_CHECK.md)。该扫描只检查候选指令布局，不执行游戏。

此测试用现有解析器读取用户提供的本地游戏目录。游戏文件留在原位，测试不执行游戏、不提取资源，也不向游戏目录或仓库写入商业素材。普通 `cargo test --workspace` 跳过此项，不需要游戏样本。

在仓库根目录运行，日志如需留存，写到仓库以外的位置：

```powershell
$env:ADVHD_SAMPLE_DIR = 'D:/你的游戏目录'
cargo test -p advhd-cli --test real_sample -- --ignored --nocapture
```

- 按文件名排序，逐个读取目录直属的普通 `.arc` 文件，扩展名不区分大小写，不递归、不跟随目录条目中的符号链接。每次只在内存保留一个包，单包读取上限为 1 GiB（1,073,741,824 字节）；超限失败。这个上限仅用于桌面样本测试，CLI 的 256 MiB 限制保持不变。
- 用 `WillV2Archive::parse` 检查每个 ARC 的索引和数据边界。用 `Pna::parse` 检查所有原始 payload 以 `PNAP` 开头的条目，不依赖条目扩展名。`.pna` 条目若没有 `PNAP` 签名，计为 `unknown_pna` 并使测试失败；未检查的其他条目计入 `other`，无需识别格式。
- 输出每个包及全目录汇总：字节数、ARC 条目数、已解析的 PNAP 数、记录总数、非空记录数和具有完整 8 字节 PNG 签名的记录数。`ogg_ext` 和 `ws2_ext` 只按条目扩展名统计；这些计数和 `pnap` 可能重叠。输出包名，出错时用包内条目序号和字节偏移定位，不输出包内原名或 payload。
- 目录缺失、读取失败、没有 ARC、没有可解析的 PNAP、ARC 或 PNAP 解析失败、出现 `unknown_pna`，任一情况都使测试失败。不要求样本有固定包数、条目数或记录数。

通过只说明这一目录中的 WillV2 ARC 和 PNAP 能被当前解析器读取。PNG 签名不验证像素数据；测试不解析音频、WS2 指令，也不验证运行时行为或与参考工具的结果一致。

## PNG RGBA 像素扫描

真实图像扫描使用 `decode_embedded_png_rgba8`，显式统计 `trailing_images` 与 `trailing_bytes`，不将 IEND 后数据当作像素，也不猜测尾随用途。严格独立 PNG 入口仍拒绝尾随。

需要逐图执行静态 PNG 解码时，使用独立的 ignored test。它会扫描直接以 PNG 签名开头的 ARC payload（不依赖 `.png` / `.mos` 扩展名）和 PNAP 的每个非空记录 payload。PNG 输入上限 64 MiB，RGBA 输出与解码器分别设为 128 MiB；因此超过预算会作为明确失败报告，不能当作图像损坏结论。单包最多读取 1 GiB。每张图解码完成后释放像素缓存，不缓存全目录图像。

```powershell
$env:ADVHD_SAMPLE_DIR = 'D:/你的游戏目录'
$env:ADVHD_PIXEL_OUTPUT_DIR = 'D:/新建的仓库外目录/rgba-check'
cargo test --release -p advhd-cli --test real_pixels -- --ignored --nocapture
```

如不需要像素差分文件，省略 `ADVHD_PIXEL_OUTPUT_DIR`。若设置，目录必须位于仓库外且为空；测试只写首个直接 PNG 和前两个 PNAP 图像的 `.rgba` 原始 RGBA 字节，以及同编号 JSON 元数据（包名、条目序号、record 序号或 null、宽高、RGBA 文件名）。文件使用独占创建，已存在的文件不会覆盖。可把这些字节与独立工具读取相同 ARC/条目的 Pillow `convert("RGBA")` 结果逐字节比较。目录中不会复制完整资源，也不会 resize 图像。

输出按 ARC 文件名排序，每包行与 `TOTAL` 行中的数字是**累计计数**：PNG 魔数数量、已解码数量、直接 PNG 数量、PNAP 数量、PNAP 非空 payload 数量、PNAP 表尺寸与 PNG 像素尺寸不匹配数，以及导出的 RGBA 样本数。尺寸不匹配只作为证据记录，测试不改尺寸，也不假定它一定是错误。PNG 解码错误会报告包名和条目序号，PNAP 错误还会报告 record 序号；不输出包内资源名或剧情文本。

此测试验证当前 decoder 对所扫描 PNG 的完整解码路径；预算超限、16-bit 或 APNG 明确不支持时会失败。测试通过不代表与其他 PNG 实现或游戏渲染器的像素差分已通过，需由外部工具完成逐字节对比。
