# 图层采样与开场首句核验

适用原版为 AdvHD_CN.exe 1.9.9.10，SHA-256 `f3826cfc878aec4fee75b624fd8b04245e5bd26b915f6ca78836dfa8ae9c59b1`。原版程序、编译效果与商业图片只留本机。

2026-11-15 在原窗口返回标题并 START，停留 CO_01 首句“在受到最初一击的瞬间，握剑的手微微发麻。”，没有写入游戏存档。只读图层快照确认 st01 使用 Chip7.arc / EV_CO01E2L.PNG，位置为 `(-260, -40.00001525878906)`，XY scale 均为 `1.2000000476837158`，旋转为零；图片中心为 `(1280,720)`，镜头 XY scale 为 `(1,1)`。原版客户端为 1280×720。Rust 同资源、同首句的脸部几何与原版对应，不应通过额外放大图片修复截图中因窗口显示尺度和遮挡形成的观感差异。

原版标准图层绘制链 `4900C0 → 48D210` 在 `48DB2F` 将对象 `+0x70` 直接传给原 effect 的 BeginPass；现场 st01 的该值为 1。原编译 bltBasic.fx 的 P0、P1、P6 已通过 D3DXCreateEffect / BeginPass 后实际调用 D3D9 GetSamplerState：

- P0：ADDRESSU/V=3（CLAMP），MIN/MAG=1（POINT），MIP=0（NONE）。
- P1、P6：ADDRESSU/V=3（CLAMP），MIN/MAG=2（LINEAR），MIP=0（NONE）。

编译 shader SHA-256 为 `e3e856355343fefcba26017735e2f6bb362084ad8b8286c000ac5536441b3521`。P0/P1 的 shader 都将 `g_texelSize * 0.5` 加入纹理坐标；原 D3D9 的光栅像素中心为整数坐标。轴向变换逆映射得到 texel 中心索引 `s=(pixel-left)/scale`；POINT 取 `floor(s+0.5)`，LINEAR 在相邻 texel 间插值，边缘 CLAMP。覆盖范围与纹理 CLAMP 分开，屏幕右／下几何边界不因 CLAMP 扩大。

之前 CPU 无论 draw option 都先 floor 到单个像素，既丢失 P1/P6 的双线性过滤，也把纹理采样中心与覆盖计算混在一起。现在按 option 0、1、6 分别采用已验证的点／线性采样，P6 保留已有加法混合；参数、逻辑画布和图层几何不变。滤镜缓存键包含采样方式。整数位移、单位缩放仍可使用等价的整行快路径。

`tests/compatibility/ws2-layer-sampling-evidence.txt` 保存八组原 GPU 实际绘制的数值结果。输入为自行生成的 16×8 不透明彩色纹理，覆盖 P0/P1/P6、2 倍放大、0.5 倍缩小、分数位移、单位尺度和负轴（包括边缘 CLAMP）；回归逐像素比较完整 RGB，无误差阈值。此证据不包含商业图像，也不是原剧情现场 GPU 抓帧。

非零 roll 保留既有最近邻采样及覆盖路径；本轮没有将轴向过滤公式扩展为旋转完整像素一致声明。额外 90° 构造绘制暴露 GPU 亚像素覆盖与 CPU 边界的差异，尚未确定整套硬件光栅精度，不能以修改期望值或容差掩盖。原有旋转方向回归保留。任意旋转、透明图层插值、蒙版、后处理叠加和不同 GPU 的完整像素一致性均不由上述八组不透明轴向夹具证明。

本机证据在 `D:/codex/analysis/round121/`：`original-pc2278.png`、`original-live-layer-snapshot.json`、`opening-pc2278-comparison.json`、`bltbasic-sampler.py/json`、`layer-sampling-gpu.py/json`、`rust-first-frame-nearest.png`、`rust-first-frame.png` 与 `sampling-test-final.log`。原版完整窗口为 1282×754，客户端裁切矩形为 `(1,31)-(1281,751)`；比较先统一到相同的 1280×720 逻辑坐标，不能用屏幕露出部分的大小推断镜头缩放。

## 半透明边缘与非黑底补充核验

另以同一原编译 P1/P6 在原 D3D9 绘制 16×8 自制纹理：`R=(8x+8y)%256`、`G=(8x+16y)%256`、`B=(16x+8y)%256`，`A=[0,64,192,255][(floor(x/4)+floor(y/2))%4]`；透明 texel 的 RGB 仍非零，背景为 `(40,70,100)`。这样同时检查二维透明边缘及其与有色背景的混合，不能只用不透明 CG 代表角色边缘。

四组严格逐像素比较分别为 P1 的 2 倍放大／位移 `(0.25,0.25)`、0.5 倍缩小／位移 `(0.5,0.5)`、单位尺度／零位移，以及 P6 的 2 倍放大／位移 `(0.25,0.25)`。完整 128 像素中 RGB 不同的数量分别为 **5、2、5、22**，最大单通道差均为 **1**。这是未通过精确一致的观测，不能加容差将其写成通过，也不能声称 alpha 边缘已经原 GPU 全像素一致。

为区分新采样与已有混合，直接编译基线 `90ad6b4` 的原 frame.rs，用相同 unit-scale 纹理和背景输出，其 CPU 原始 ARGB 与当前版本逐字节相等，SHA-256 均为 `e50c30b0ee75e9d1412a5a41ccde35d41d9b4d48987a79bf61c55781cf745bc3`。因此这组 unit-scale 的 5 个 RGB 差异在本轮过滤修复前就存在。

另在 BeginPass 后禁用 GPU blending，直接读取 shader 采样的 8-bit RGBA 输出：P1 的缩小与单位尺度两组整幅完全相等；2 倍放大的 P1/P6 各只有一个 alpha 通道不同，CPU 为 195、GPU 为 194，RGB 全部相等。该像素不在 P1 最终混合结果的 5 个 RGB 差异位置中。这分离了采样后 8-bit 转换与最终混合的误差，但不能据此推定硬件 blend 前的浮点／UNorm 精度，也不足以证明所有组合都没有新增差异。本轮不据此猜测或改写既有生产混合公式。

原 GPU 的 A8R8G8B8 离屏目标 alpha 会随原 SRCALPHA/INVSRCALPHA 混合变化；CPU 最终场景画布既有契约为 opaque。两者的 alpha 表示层次不同，不将该差异记为本轮新回归；上述最终画面比较明确针对 RGB。未混合的采样专项才逐通道比较 RGBA。

本机补充证据：`layer-sampling-alpha-gpu.py/json`、`layer-sampling-alpha-cpu.rs`、`layer-sampling-alpha-comparison.json`、`layer-sampling-alpha-baseline.rs`、`layer-sampling-alpha-unblended-gpu.py/json` 与 `layer-sampling-alpha-isolation.json`。现有八组不透明轴向 GPU 夹具仍是零差通过；补充半透明组明确保留不一致结论。生产 frame.rs 未因补充核验继续改动。
