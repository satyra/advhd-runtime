# PNG 原始像素解码规格

## 接口

`advhd_image::decode_png_rgba8(bytes: &[u8], limits: PngDecodeLimits)` 接收单张 PNG 的完整字节，返回 `Result<DecodedImage, PngDecodeError>`。`DecodedImage` 提供 PNG IHDR 的 `width()`、`height()` 和只读的 `rgba()`。像素按从上到下、每行从左到右的顺序紧密排列，每像素四个字节，顺序为 R、G、B、A。

`advhd_image::decode_embedded_png_rgba8(bytes: &[u8], limits: PngDecodeLimits)` 解码从嵌入载荷起始处开始的一张 PNG，返回像素与 IEND 后的原始借用切片。真实样本的块边界调查发现 162 张 PNG 在 IEND 后有 1 至 7 字节，部分字节非零。对其中 Chip2 和 Chip9 的全部 14 张非零尾随 PNG，分别用 D3DX9 43 从内存解码完整条目和 IEND 截止数据。两者的 A8R8G8B8 全图摘要逐张相同。样本 ARC 加载路径接受 8 字节对齐条目的 1 至 7 字节填充，仍拒绝越界长度和损坏 PNG。填充值的来源未知。

`Pna::parse` 解析 PNAP 元数据与 payload 范围。调用方可显式传入非空记录的 `payload()`，容器仍保留空记录。PNG 尺寸取自 IHDR，PNAP 记录尺寸与坐标独立保留，调用方可以比较两者。

## 像素与格式

- 支持合法的 1、2、4、8 位静态 PNG 颜色类型和 Adam7 隔行。灰度复制到 RGB，低位深灰度扩展到 8 位，索引色按调色板展开，`tRNS` 提供透明度。其余缺少 alpha 的像素用 `255` 补齐。
- 保留 8 位样本值和透明像素中的颜色值。像素不应用 gAMA、sRGB 或 ICC 颜色转换，也不执行 alpha 预乘或反预乘。PNG 字节中的颜色和 alpha 独立返回，PNAP 像素的游戏渲染语义仍需验证。
- 16 位 PNG 和 APNG 返回明确的错误。两个入口都验证 PNG 块 CRC 并读取至完整的 IEND。`decode_png_rgba8` 拒绝 IEND 后的字节，`decode_embedded_png_rgba8` 原样返回这些字节。
- IDAT 必须组成一个完整的 zlib 流，Adler-32 正确，解压长度与 PNG 滤波扫描行总长度一致。`png` 0.18.1 可能在像素行解码完成后跳过位于后续 IDAT 的 Adler-32。为覆盖这一情况，解码器额外进行一次流式解压校验，使用固定大小的缓冲区，无需拼接 IDAT 或保存第二份像素。

## 字节预算

`PngDecodeLimits` 的 `max_input_bytes`、`max_output_bytes`、`max_decoder_bytes` 分别限制输入切片、RGBA8 输出和 PNG 库内部的受控分配。三个预算默认均为 64 MiB，可按调用配置。输入长度在解析前检查，覆盖包括尾随字节在内的整个切片。输出字节数使用有溢出检查的 `width × height × 4` 运算，在分配像素前检查。内部预算沿用 `png::Limits` 的尽力约束，进程峰值内存还受调用方持有的数据、解码器其他分配与并发影响。

真实样本头部调查中，最大 PNG 的 RGBA8 输出约为 93 MiB。桌面样本测试可显式提高预算，移动端的大图解码和缓存策略待定。

## 验收

- 用合成 PNG 核对颜色类型展开、透明度和逐像素顺序，包括 alpha 为零时保留 RGB 值。
- 覆盖输入、输出和解码器预算，以及截断、校验失败、APNG 和 16 位拒绝路径。
- 使用本地真实样本小规模核对 PNG 解码、尺寸和 alpha。样本结果仅记录观察值，PNAP 的渲染语义需要另行验证。
