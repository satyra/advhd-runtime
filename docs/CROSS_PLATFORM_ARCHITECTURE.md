# AdvHD Cross-Platform Runtime 架构提案

日期：2026-11-06。状态：用户已批准最小迁移。本文的“当前实物”指迁移前审计快照；执行情况见 [迁移记录](MIGRATION_EXECUTION.md)。范围为 AdvHD，不包含 NekoPack。

## 1. 决策摘要

采用同一套 Rust AdvHD Runtime，Android 首发，Android MVP 成功后先交付 Windows 宿主，再推进 Linux/Steam Deck 和 macOS。各平台共享 ARC/PNA、WS2 解析与执行、游戏状态、场景、存档语义；宿主承担窗口、输入来源、文件权限、设备和生命周期适配。

现有两个解析 crate 已与平台无关，不重写。首个最小调整是把 `advhd-core` 的本机目录扫描职责移到宿主侧；其余接口在对应功能落地时引入，不立即建立所有空 crate。跨平台是依赖边界要求，不是当前已经验证的运行能力。

## 2. 调整前后对照

**当前实物：** `advhd-cli → advhd-archive / advhd-image / advhd-core`。CLI 读取普通文件，ARC/PNA 接受字节切片；core 实际只有基于 `std::fs` 的候选扫描。没有 VM、Renderer、Audio、Save、Android 工程或 APK。详见 [依赖审计](PLATFORM_DEPENDENCY_AUDIT.md)。

**原规划：** Android Kotlin/JNI 优先，Rust 模块化，未来桌面支持，但操作系统访问与核心之间的强制边界尚未落实。

**新规划：** 核心永远不接受 Kotlin/Java 对象、窗口句柄、Android URI 或 Windows 路径；宿主把它们映射成资源句柄、逻辑输入及生命周期事件。Windows 开发机上的 CLI 仍是测试工具，不算已经交付 Windows 游戏宿主。

**格式兼容：** 保留独立版本 profile，不将不同年代 WS2 或 ARC 变体统一成未经验证的字节布局。平台选择与引擎 profile 相互独立。

## 3. 模块与依赖方向

以下为目标职责，不代表当前都存在：

- `advhd-archive`：版本明确的 ARC 索引和条目访问；保留既有 `WillV2Archive::parse(&[u8])`，不知道文件来自 SAF 还是本地磁盘。
- `advhd-image`：PNA 容器、已确认的像素格式解码，显式像素色彩/alpha 约定。当前只有 PNAP 元数据与原始 payload。
- `advhd-script`：按 profile 解码 WS2，保留原始 PC、操作数及未知字段；不调用渲染或平台服务。
- `advhd-vm`：AdvHD 专属控制流、变量、调用和等待；产生有序语义命令，不操作设备。
- `advhd-core`：会话组合根、GameState、SceneManager、逻辑调度；场景和状态初期可为内部模块，无需立刻再拆 crate。
- `advhd-resource`：逻辑资源标识、挂载清单、缓存、按已验证规则选择资源；不以操作系统目录排序决定补丁优先级。
- `advhd-renderer`：统一场景提交与 wgpu 绘制逻辑；不解析 WS2，也不自行决定剧情进度。
- `advhd-audio`：统一通道、混音、循环、淡变及同步语义，依赖可替换设备后端。
- `advhd-save`：平台无关的版本化快照编码/解码；存储提交由适配器完成。
- `advhd-platform`：仅在确有多个消费者时放置窄接口和事件数据类型。它不持有 OS 实现，不成为全项目共享杂物模块。初期 trait 可放在使用它的 crate 中。
- `platforms/android`：Kotlin UI/SAF/生命周期，JNI 桥，窗口和音频设备适配。
- `platforms/desktop`：以后复用 Rust 桌面事件循环与宿主逻辑；只有真实差异出现时，再分 `windows`、`linux`、`macos` 子模块。不预建三个独立引擎工程。
- `advhd-cli`：开发检查工具与桌面文件适配消费者，保留现有命令行为。

```mermaid
flowchart TD
    A[Android Kotlin + JNI Adapter] --> C[advhd-core / GameState / SceneManager]
    D[Desktop Rust Host Adapter] --> C
    C --> V[advhd-vm / AdvHD semantics]
    V --> S[advhd-script / versioned WS2]
    C --> R[advhd-resource]
    R --> P[ARC / PNA parsers]
    R --> F[ResourceSource trait]
    A -. implements .-> F
    D -. implements .-> F
    C --> G[Renderer interface / shared wgpu drawing]
    C --> U[Audio Engine / Audio Backend interface]
    C --> K[Save codec / SaveStore interface]
```

图中的 Adapter→接口实现表示依赖注入；核心不反向引用宿主。平台条件编译只允许出现在适配、构建和设备后端处，不能用 `cfg(android)` 改写 WS2 指令语义。

## 4. 关键接口契约

### 4.1 文件与资源

建议以 `ResourceSource` 暴露枚举、长度与按偏移读取能力，资源使用不透明标识而非绝对 PathBuf。读取必须有预算与明确错误，不把“不支持 seek”伪装为 EOF。具体签名在真实样本和 SAF 原型后冻结；不一次实现完整虚拟文件系统。

现有内存切片解析器保持纯函数式入口。适配器负责取得字节并维持生命周期；大 ARC 的流式/随机读取扩展应新增元数据读取路径，与已有解析器差分测试，不能把平台 API 塞进解析 crate。

Android SAF 提供文档 URI 与授权访问，不保证它是普通路径。可随机访问时交付受管理的读取句柄；无法随机访问时，明确缓存原版文件到应用私有目录或报告不支持。缓存不改变资源格式。权限被撤销必须向会话报告。[Android SAF 官方说明](https://developer.android.com/training/data-storage/shared/documents-files)。

资源名称编码、大小写、斜杠、重名及 patch 覆盖由已验证的 AdvHD profile 决定；不借用 Windows、Linux 或 macOS 的名称比较默认值。日志展示路径与逻辑资源身份分离。

### 4.2 Renderer 与 Scene

SceneManager 保留游戏逻辑坐标、层级、文字和转场进度。Renderer 接收只读场景快照或有序增量；窗口像素尺寸由宿主提供，视口映射保留纵横比。输入使用同一逆变换。游戏逻辑分辨率来自已验证配置/profile，而非硬编码 Android 屏幕。

优先评估 wgpu：Android/Linux/Steam Deck 使用 Vulkan 候选，Windows 使用 DX12 或 Vulkan，macOS 使用 Metal。官方后端覆盖支持这一方向，但不代表本项目已经在这些设备上通过验证。[wgpu 后端文档](https://wgpu.rs/doc/wgpu/struct.Backends.html)。

同一绘制实现负责纹理、混合、文本和特效；宿主适配层负责窗口句柄、Surface 生命周期、后端选择和设备创建，向绘制实现交付设备上下文。设备丢失只重建 GPU 资源，不重置 VM。VM 不持有 wgpu 类型。

引入前用 Android 验证 Surface 重建、纹理/alpha、文本、shader、内存和耗电；版本、最低 API 与设备能力届时按实测锁定，不因 API 支持列表承诺全机型兼容。当前不同时维护原生 Vulkan 渲染器。

### 4.3 Audio

Audio Engine 在 Rust 中统一游戏通道、混音与时间语义；`AudioBackend` 仅负责打开设备、消费 PCM、报告实际采样率/延迟/断开等。完成事件携带逻辑 token，不能因设备回调次数不同而改变剧情。

Android 可评估 Oboe，经 C ABI 桥输出 PCM；Oboe 是 Android C++ 库，不进入 VM 或公共设备接口。桌面后端在 Windows 阶段评估并锁定库，不预先引入多个尚无用途的音频库。[Oboe 官方仓库](https://github.com/google/oboe)。

解码和 IO 在工作线程执行；实时回调不做文件访问、分配、JNI 或阻塞等待。语音打断、循环点、音量曲线等是 AdvHD 行为，需样本验证，不能交给各平台自行解释。

### 4.4 Input、时钟和生命周期

统一事件区分指针移动/按下/抬起、按键/文本、逻辑动作、焦点和暂停恢复。事件携带会话内顺序与逻辑时间，指针可携带设备 ID；触摸不直接假装所有鼠标动作。OS 手势识别、坐标/DPI 转换与手柄映射属于宿主。

输入到“前进、回退、菜单、选择”的行为映射是统一规则，可配置而非平台分支。Linux/Steam Deck 后续添加手柄和 Steam Input 适配，不产生独立 VM。

Rust 会话在单一逻辑执行序列上推进；输入及异步完成事件排队注入，暂停冻结逻辑时间。Surface 重建、后台恢复和音频焦点以显式事件处理。JNI 只转交消息和资源句柄，异常/panic 不跨 FFI 边界。

### 4.5 Save

存档采用明示版本、端序和固定宽度字段的编码，不直接转储 Rust 内存、`usize`、指针或平台路径。保存 profile 标识/规格版本、资源指纹、PC/调用状态、变量、Scene、等待和音频逻辑位置；保存的是逻辑状态，不是 GPU/音频设备对象。

`SaveStore` 提供槽位读写和提交契约；宿主在自己的存储上实现临时写入、校验和替换，不能假设所有 provider 都有相同 rename 语义。首次仅承诺 Runtime 自有存档的跨平台恢复；原版存档互通另需逆向。

跨平台读档必须同时匹配存档 schema、profile 和游戏资源构建。运行中时钟、浮点位模式和随机状态应显式处理；相同输入回放比对逻辑轨迹，不能要求不同 GPU 无条件逐像素完全相同。

## 5. 引擎版本隔离与共享边界

profile 分别记录 ARC 变体、PNA 变体、WS2 布局/编码、字节变换与已验证行为差异。EXE 版本、发行年代和语言只是线索，不能用单一浮点版本号推导全部规则。

先按 profile 完成解码，再映射到有证据的公共语义；不同版本含义不同的字段必须保留差异，未知指令/语义携 PC 和字节上下文停止执行。当前只有显式 `WillV2Archive` 和 PNAP，不声称已有完整兼容层。

WS2 VM 与 AdvHD 演出系统保持本项目专属。未来可能共享通用输入类型、GPU 绘制工具、PCM 输出或存储接口，但要等两个实际实现出现稳定共同需求再抽取。不得复用 NekoPack VM、DAT/MNG 假设或其测试结果证明 AdvHD 兼容。

## 6. 许可证与实施门槛

当前仅使用 Rust 标准库和项目内 crate。未来 wgpu/音频/编解码器的版本、features、传递依赖和许可证必须在引入时登记，遵守原有调查的来源要求；公开源码不等于可任意复制。禁止私有运行时依赖。[wgpu 项目及许可证入口](https://github.com/gfx-rs/wgpu)。

批准后按 [迁移计划](MIGRATION_PLAN.md) 逐步执行。当前不创建上述未实现模块，不修改现有解析行为，不承诺五平台已可运行。
