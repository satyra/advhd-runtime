# AdvHD 1.9.9.10 图层横向与纵向模糊

证据限于本地 `AdvHD_CN.exe`，SHA-256
`f3826cfc878aec4fee75b624fd8b04245e5bd26b915f6ca78836dfa8ae9c59b1`，
以及该样本的 `Effect.arc`。本页描述效果2与3的参数和单独的渲染步骤。

`CO_01` 的运行时指令体 `runtime-body-2.bin` 包含四条连续指令：

- `[10633,10641)`、`[10641,10649)`：`42 73 74 30 31 00 02 00`，
  图层 `st01`、little-endian i16 `2`，横向模糊。
- `[10649,10657)`、`[10657,10665)`：`42 73 74 30 31 00 03 00`，
  图层 `st01`、little-endian i16 `3`，纵向模糊。

首字段是 NUL 终止字节字符串，末尾是效果编号，没有独立的强度、时长或等待字段。
原45E150查找图层并将编号符号扩展后追加到 `+158` 有序容器，返回0；重复编号
保留。43的45E2A0清空同一容器。绘制时490410逐项提交4DA090，4D9A90按序执行
4D9C80，4DA05E每个pass翻转读写索引。4D92E0为两个中间纹理创建单mip
`D3DFMT_A8R8G8B8`（21）的渲染目标。因此四条指令对应 H、H、V、V，
每一步的RGBA8结果送入下一步；不能合成一次加宽的卷积并只在最后量化。

`5AB270` 资源表索引2对应 `PP_ColorGBlurH.fx`，索引3对应
`PP_ColorGBlurV.fx`。两条目均6532字节，SHA-256依次为：

- `28d8c67c843b62bd435537e89b8f83929473d4dbdb269e820fd4c1594f82e58e`
- `1893f7dfb666c8864728d602cd39864cc5779e7d2d5354d1ca7c36c5ff57b971`

用原D3DX运行时读取这两个已编译效果并反汇编。`PostProcess` 各只有一个像素pass。
反射读取 `PixelKernel`：H为 `(-4,0)…(4,0)`，V为 `(0,-4)…(0,4)`。
`TexelKernel` 由 `ConvertPixelsToTexels` 注释绑定该像素数组；原4D8C30先除
RT宽高，再通过效果接口写入归一化偏移。4D9EF8..4D9F17把 `g_texelScale` 两分量
设成全局 `5DE0C8`，其PE初值为1.0，但渲染缩放可改变它。它不是0x42的脚本参数。
`g_Extent` 为输入UV最大值，4D9910的初值为 `(1,1)`；两个模糊pass均没有
`fScaleX` 或 `fScaleY` 注释，单独运行这组效果时不缩小extent。

每个偏移先乘 `g_texelScale`，再与当前UV相加。像素程序显式把两个UV分量夹到
`[0,g_Extent]`。D3DX BeginPass后设备读取证实AddressU/V为CLAMP，
MinFilter为POINT、MagFilter为LINEAR、MipFilter为LINEAR。
在全extent、scale=1和像素中心一比一映射下，可将其化为沿对应方向夹取边缘像素的
九点卷积。按偏移 `-4…4` 的原f32权重位模式为：

```text
3D1B8BAC 3D84A05E 3DF7C6FC 3E3441FF 3E4C4220 3E3441FF 3DF7C6FC 3D84A05E 3D1B8BAC
```

原shader按 `-3,-4,-2,-1,0,1,2,3,4` 累加，四个分量包含alpha；权重和不另外归一化。
`blur_pass_rgba8` 使用上述累加次序和边缘夹取，将每个结果分量四舍五入到RGBA8。
它只处理已提供的等尺寸源和目标缓冲区，不分配中间图像；调用方按有序效果交替两块缓冲区。
半径4的单位是渲染目标像素，只有素材到目标一比一时才等同素材像素；本函数不承担
缩放、坐标变换或最终合成。两个原效果均保留进入pass前的alpha混合开关，不能据此
推断任意原场景混合状态。下述oracle设置中间pass直接写目标，和最终图层混合是两步。

独立D3D9 HAL oracle用13×9合成RGBA8脉冲、硬边和变化颜色/alpha三种输入，
加载原效果、设置归一化kernel/extent/scale，在两块A8R8G8B8目标上依次运行H、H、V、V，
逐pass读取结果。CPU子集与这12个独立输出的所有5616字节逐项比较，最大绝对差为1。
这验证单pass采样与多pass量化，不是整张原版场景截图的逐像素对照，也不验证缩放时的滤波。
测试只嵌入合成输出字节，仓库不包含原效果文件。

本机复现文件位于 `D:/codex/analysis`：`round57-blur-extract.py` 提取实参和效果，
`round57-blur-xrefs.py` 记录资源表与原函数，`round57-blur-shader.py` 读取效果参数、
汇编和设备状态，`round57-blur-d3d-oracle.py/.json` 保留合成输入及真实逐pass读回，
`round57-blur-cpu-comparison.py/.json` 保留独立数值比较。


## 实际标准图层的混合边界

标准图层绘制 `4900C0` 在效果非空时先绑定同尺寸透明 RGBA8 目标。真实
`bltBasic.fx` pass 0 采样为 CLAMP/POINT，以 tint 乘 RGBA 后使用
SRCALPHA/INVSRCALPHA（无独立 alpha），因此透明目标 RGB 为 `sourceRGB * alpha`，
目标 alpha 为 `alpha²`，再量化。HAL 上确认该效果结束恢复进入时的混合开关；
`4D9C80` 为模糊目标清零但不打开混合，模糊直接写入目标。
`490481` 最终使用同一效果 pass 1、单位 tint、CLAMP/LINEAR 和相同混合因子。

当前 CPU 路径只接入源图正好覆盖逻辑目标、位移 0、缩放 1 的新模糊组合；
先合成到透明目标，按原顺序处理效果，最后混入场景。`BG04BM.PNG` 的 alpha 范围为
225–255，不能用不透明特例替代。先前纯黑白路径保留原有简化实现。


## 泛光和颜色叠加

CO_01 PC15192、15200 对 bg01 依次提交 4 和 5，PC15208、15216 对 st01 提交同样两项。指令只带 NUL 图层名及 i16 效果 ID。4 和 5 分别映射 PP_ColorBloomH/V.fx。原像素程序沿轴采样 -6..6 个目标像素，各通道卷积后乘反射默认 BloomScale=1.5，逐 pass 量化。原归一化纹理偏移由目标宽高决定，CLAMP、MIN POINT、MAG/MIP LINEAR。未观察到脚本提供强度或缩放参数。本地 round59-bloom-oracle.py 对三张合成 RGBA8 图逐 pass 比较，单位缩放下差值最多 1。

效果 11 两次用于 PC11726 和 11734 的 st06，一次用于 PC12534 的 st02。初次图层目标绑定为固定的场景采样，另一个采样初次与它相同，后续取上一 pass 输出。相加 RGB 并保留初次目标 alpha。round59-combine-oracle.py 对三张合成图原 D3D9 执行两次，逐像素等于初次 RGB 的饱和 2 倍、3 倍及相同 alpha。CPU 按原顺序更新 RGBA8，并使用现有的正向无旋转图层取样。

## 整屏模糊序列

0x3D 原处理器 0x45D9A0 将单个 i16 符号扩展后追加至场景 +0x53C。
0x3E 无操作数，原处理器 0x45D9F0 调用 0x498B80 清空该容器。
在本地 Unicorn 执行原处理器，确认 2、2、2、3、3、3 依序保留，
负数符号扩展，清理后容器为空。清理探针仅替换 allocator free。
原 0x4957E0 按序调用 0x4DA090，随后 0x495846 提交同一后处理链。
Rust 独立保留整屏队列，先合成场景，再按原模糊权重逐 pass 处理，
最后叠加头像。只接入当前实参 2、3，未知编号保留 PC 和原编号报错。

## 0x3D 的整屏颜色叠加和反相

CO_01 `0x26AD3` 与 `0x27BE2` 的单个 little-endian i16 分别为
11 和 1。两者进入已验证的场景有序队列，编号表 5AB270 分别指向
PP_ColorCombine.fx 和 PP_ColorInverse.fx。前者把当前 RGB 加初始
场景 RGB 并沿用其 alpha。后者的 ps_2_0 实际计算
`RGB = alpha − RGB`，保持 alpha，写入 RGBA8 时钳制到有效范围。
参考渲染使用同一逐 pass 量化队列，单测覆盖先叠加后反相。


CO_01 的 0x3D@0x300C3 只有一个 i16 参数 0，原字节 00 00。原 45D9A0 将其加入场景队列，4957E0 送入与图层使用相同的 4DA090 表。索引 0 的 PP_ColorMonochrome.fx 系数见图层调查。参考渲染器复用该滤镜，作用于合成后的场景。

## 图层 0x42 的方形泛光

CO_08@0x1AEDF 操作数为 st11、i16 19（13 00），无间接参数、回调或等待。原 45E150 将编号追加到该图层的效果队列。原编号表 5AB270 的 19 项绑定 PP_ColorBloomS.fx。反射与反汇编给出 5×5 取样网格，两轴偏移均为 −6、−3、0、3、6 像素，权重分母 74，默认增益 3.5，四通道统一处理，边缘钳制。D3D9 对冲激、边缘、变化图三组 13×9 RGBA8 样本的最大差分别为 0、0、1。Rust 接入该有序图层效果。
