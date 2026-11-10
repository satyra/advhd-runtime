# 少女之剑 WS2 第三十二轮：PNA 创建与关键帧注册

日期：2026-11-10。基线 `0bdcf03`。

同一 Rust VM 从真实 co_01 的 PC0 连续到 **PC635 的 52**。
本轮新增 34 类型 2 图层、会话命名字符串展开、ANA039A.ws2 的调用/返回、
嵌套 LAYER_ORDER 及四条 51。真实 PNA 的四张 PNG 全部解码并保留。
具体证据和未知边界见 [PNA 规格](../WS2_PNA_ANIMATION.md)。

影响范围：advhd-script 新增独立 51 参数解析；advhd-image 暴露画布尺寸；
advhd-vm 区分标准/PNA 类型并保存关键帧，复用时保留、替换时清空；
advhd-cli 扩展真实资源状态回归。平台边界不变，没有增加桌面或 Android 宿主。

普通工作区测试 **188 通过、0 失败、20 默认忽略**；既有真实开场短路径及新增连续路径均执行回归。
本轮真实开场 9 项通过；Clippy workspace/all-targets、fmt、diff 检查及
Android ARM64 advhd-vm/advhd-audio 类型检查通过。

窗口/捕获仍是显式测试事件，转场仍使用已说明的资源准备夹具。
没有 GPU 绘制、声卡输出或 Android APK；没有到首个文本等待点。
继续处理 52 的播放时钟与类型 10 完成/恢复，再处理后续实际阻塞。
