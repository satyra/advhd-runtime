# WS2 56 / 5C：kind 5 噪声后处理

适用原版：AdvHD 1.9.9.10 候选配置，`AdvHD_CN.exe` SHA-256 `f3826cfc878aec4fee75b624fd8b04245e5bd26b915f6ca78836dfa8ae9c59b1`。目标样本 CO_01 `0x56@9662`，结束 PC 9754；`0x5C@10495`，结束 PC 10503。

`rain01` 是独立特效对象名。kind=5 创建 Noise.fx + FilmTex.fx 程序噪声后处理，不是雨滴粒子，也不加载名为 rain01 的图片。

## 安娜第六章的 kind 0 雨滴

`ANNA_1_06@0x17610` 使用相同的 0x56 参数布局，下一条指令在 `0x17676`。按 opcode 后偏移，原始字段如下：

- `0x00` 名称 `rain01`，`0x07` kind 为 `00`，`0x08` i16 为 `c8 00`（200）。
- `0x0A`、`0x16`、`0x22` 是三个直接 f32 向量，分别为 `[0,0,-10]`、`[0,15,0]`、`[1,1,1]`。
- `0x2E` 透明度位模式 `3F4CCCCD`，`0x32` 基础标量为 0，`0x36` 类型选项为 1，`0x37` 四个 f32 均为 0。
- `0x47` 附着标志为 1，`0x48` 和 `0x54` 的 i16 索引均为 0，`0x4A` 和 `0x56` 均为 `picture00`，字符串以 NUL 终止。
- `0x60` 资源名为空，`0x61` 渐变时间为 0。此指令没有间接变量。

原处理器的 kind 0 分支 `461BCB` 创建独立特效对象并调用 `4DB9B0`，`46227F` 和 `4622CD` 分别登记对象与附着。构造器用前两组向量之差的长度调整数量，基准长度为 10，结果限制为最多 5000。`4DB170` 初始化单个粒子。隔离执行原函数并提供固定随机输入，未预热和预热分别消费 11 和 12 个随机值。`4DBE70` 先按旧速度推进位置，再按加速度推进速度。原函数隔离执行确认粒子下穿地面时，Y 固定为 0.01 并开始按调用次数计数，到期后重新初始化。

将样本的参数输入原构造器，替换分配、容器、粒子初始化和设备边界，记录到 650 次预热初始化。每次收到相同的 22.534695 高度、18.027756 水平范围、-0.1/-0.2 初速端点，以及 0.01 和 0 的粒子常量。

`4DBCF8` 经 IAT `5A4974` 调用 `D3DXCreateLine`，`4DC030` 为绘制入口，`4DB5B0` 对当前处于空中的粒子调用 `DrawTransform`。用原 D3DX 矩阵函数、固定随机输入和替代线段提交接口执行 `4DB5B0`，捕获到投影矩阵和 ARGB，确认模式 1 和 2 以相同距离阈值分别保留两侧。真实场景的附着顺序、光栅化及随机状态仍待验证，Runtime 对 kind 0 继续报未支持。

## 完整参数

以下偏移从 opcode 后第一个 operand 起算；整数 little endian；浮点 IEEE-754 binary32；字符串为原始 NUL 结尾字节，字符串转换沿用 VM 主机已验证规则。解码不假设 UTF-8。全部字段均保留，结构解码不等于对全部 kind 的行为支持。

- 参数0，偏移0..6：名称字节串，`rain01\0`。
- 参数1，偏移7：u8 kind，原值5。
- 参数2，偏移8..9：16位 subtype，原值1；处理器先按无符号读取，再 `cwde` 传入构造函数。
- 参数3..5，偏移10..21：三个float，原值全0；写基础对象+20/+24/+28。
- 参数6..8，偏移22..33：三个float，原值全0；写基础对象+14/+18/+1C。
- 参数9..11，偏移34..45：三个float，原值全1；kind5分支不读取，仍保留。
- 参数12，偏移46..49：float，原值1；无渐变时写基础对象+10，绘制时作为 g_Color 的 alpha。
- 参数13，偏移50..53：float，原值0；基础对象+0C；kind5绘制不读取。
- 参数14，偏移54：u8，原值1；kind5分支不读取，仍保留。
- 参数15，偏移55..58：float，原始位`3F4CCCCD`，约0.8；g_Min。
- 参数16，偏移59..62：float，原始位`3F800000`，1；g_Max。
- 参数17，偏移63..66：float，原始位`43FA0000`，500；g_GranularityX。
- 参数18，偏移67..70：float，原始位`40A00000`，5；g_GranularityY。
- 参数19，偏移71：u8，原值1；以非零归一化写基础对象+2C，并启用第二附着节点。
- 参数20，偏移72..73：16位 index，原值0；写基础对象+60。非负时按参数21图层名解析实际绘制索引。
- 参数21，偏移74..78：字符串，`bg01\0`；首附着图层名，写基础对象+30的字符串对象。
- 参数22，偏移79..80：16位 index，原值0；写基础对象+64。
- 参数23，偏移81..85：字符串，`bg01\0`；第二附着图层名，写基础对象+48的字符串对象。
- 参数24，偏移86：资源字符串，空串；kind5不加载此字符串指定的资源。
- 参数25，偏移87..90：float seconds，原值0；全局特效时间设置>=1时才读取。原处理器会乘1000并应用skip/速度设置；本次仅支持0秒配置，非零拒绝且不推进PC。

`0x5C` 只有名称字符串参数。按名从独立特效管理器删除对象；不存在时无操作；处理器返回0，无等待注册。

## 状态与绘制

处理器入口 0x461830；kind5分支 0x462100 创建0xA0对象，虚表0x5C0844。0x40DBF0初始化基础对象；0x4CF090加载Noise.fx、创建1280×720 A8R8G8B8噪声图。subtype非0选FilmTex.fx，零选NoiseTex.fx；当前执行只接入样本subtype=1。

独立管理器位于scene+0x548。0x4CDC30先调用0x4CDD80删除同名旧对象，再按特效名登记，0x4CE250登记附着数据；与普通图层名表分开。因此清除普通图层不会同时删除这个特效；它保留至5C或整个scene管理器重置。`0x5C`入口0x462BA0，调用0x4CDD80删除。

0x4CE410按实际图层顺序建立附着节点，首节点取参数20/21的索引和参数19 flag；flag非零时另建参数22/23的节点、flag=2。0x4CE170在每层绘制结束后消费当前索引的节点并调用对象虚表+0C。原样本两端同为bg01，因此两个调用使用同一个已提供的场景输入纹理。kind5绘制不读取第7个flag参数，也不读取基础position/rotation，直接画全屏四边形。原样本opacity=1，重复画同一输入会覆盖等价结果；不能把噪声连续乘进已经修改的frame两次，否则会错误平方。

0x4CF370每次scene update从全局0x5DFEB0随机源取两个u32，分别以double除以0xFFFFFFFF后转float，写+88/+8C。没有按时间累计的雨滴位移；这两个随机数是每帧噪声采样的U/V相位。当前核心`update_phase`要求主机提供随机源，不声称与一个任意原版进程的初始seed一致。静态phase=[0,0]可以验证纹理/颜色表达式，不能描述为已接入逐帧动画。

## 独立噪声算法

FilmTex.fx的scalar表达式是：

`((noise(u * granularity_x + v * granularity_y) + 1) * 0.5) * (max - min) + min`

原D3DX纹理表达式求值保留double运算；进入noise函数时转float，输出纹理时再转float。noise primitive是三维经典梯度噪声，scalar时其余两维补0，坐标先加10000，fade为t²(3−2t)，输出乘1.5。

仓库没有原DLL的任意梯度表。Rust独立生成表：CRT LCG seed=1，state=214013*state+2531011（u32回绕），取(state>>16)&32767；三个rand()%512−256组成向量，拒绝长度平方为0或>65536的向量；以float sqrt和float除法归一化，再保留6位十进制。permutation初始0..255、第256项0，i=256,254,...2依次与rand()%256交换，随后复制重复段。全部生成的768个梯度分量和permutation与本机原DLL位相同；32位游戏所用SysWOW64 DLL（SHA-256 `0b28546be22c71834501f7d7185ede5d79742457331c7ee09efc14490dd64f5f`）的完整permutation/gradient数据也与64位oracle逐字节一致；实际Rust只保留scalar切片的256项梯度，不包含数值字面量表。

本机oracle `C:/Windows/System32/d3dx9_43.dll` SHA-256 `84b900dbd7fa978d6e0caee26fc54f2f61d92c9c75d10b35f00e3e82cd1d67b4`；noise函数RVA 0x46580。1019个scalar输入（包括负值、边界及0..505区间随机值）与独立实现float结果位一致。

纹理像素中心为`((x+0.5)/width, (y+0.5)/height)`，先各转float。D3DX输出到A8R8G8B8还执行4×4有序dither，核心复现float乘255与float加dither再截断。完整1280×720灰度纹理921600个像素与原D3DXFillTextureTX完全相同；灰度FNV-1a64为`206933c9e20fb849`，已固化为回归测试。原纹理及Effect.arc仅留本机分析目录，不进入仓库。

## 像素采样

Noise.fx全屏UV输入为0..1；D3D9目标像素中心对应输入t0=(x/width,y/height)。shader先增加half texel：imageUV=t0+(0.5/inputWidth,0.5/inputHeight)，noiseUV=frac(imageUV+phase)。输出为`image * noise * [1,1,1,opacity]`。

已用原编译Noise.fx调用D3DXCreateEffect/BeginPass，并用原D3D9设备GetSamplerState实际查询：sampler0与sampler1的ADDRESSU/V=3（CLAMP），MIN/MAG=2（LINEAR），MIP=0（NONE）。先frac并不意味着邻域采样可用WRAP；纹理边缘仍采用CLAMP。核心`sample_film_texture`使用`uv*dimension−0.5`定位texel，边缘clamp，再双线性插值。

最终显卡像素混合和精度没有声称逐像素跨平台一致。本次样本仅opacity=1、两端同bg01；更广泛的混合模式、不同首尾图层、渐变、其他kind/subtype仍需独立证据及对应接入。

## API与验收

- `NoiseParameters::parse`和`parse_noise_remove`负责完整解码；任何截断/尾部多余字节报错。
- `NoiseEffect::from_parameters`仅接受已核实kind5配置范围，其余报错；`film_texture`独立生成灰度图；`update_phase`由主机每次scene update调用。
- `NativeScriptVm::step_noise`接收独立`BTreeMap<Vec<u16>,NoiseEffect>`和同普通图层的名称转换闭包；遵守所有pending wait，成功才推进PC，56登记/替换，5C按完整名称删除。
- CPU主机在bg01绘制后对输入场景执行一次此后处理，再继续绘制后续层。缓存噪声纹理；每帧只更新phase和采样。
- 回归覆盖完整参数边界、56创建/替换、5C存在/缺失删除、未知配置原子拒绝、scalar原函数数值、完整原噪声纹理与CLAMP双线性中心/边缘。

本机静态/动态证据在`D:/codex/analysis/rain-*`；源商业资源保持本机。
