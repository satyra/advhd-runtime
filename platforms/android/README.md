# Android 场景与字幕调试入口

最新范围见[依夜主线覆盖与验收](../../docs/IYO_MAINLINE_VALIDATION.md)及[开发路线](../../docs/DEVELOPMENT_ROADMAP.md)。以下开场记录保留早期实现背景，不代表当前正文上限。

通用引擎呈现、帧传输和双 ABI 构建的 round126 改动及实测边界见[呈现性能验证](../../docs/ENGINE_PRESENTATION_PERFORMANCE.md)。

后续 round127 聚焦渲染和影片流水线，暂停外围功能扩展；最终包的帧率、影片时长及读档测量见[引擎流水线验证](../../docs/ENGINE_PIPELINE_VALIDATION.md)。

早期 round48 开发验证 APK 限定研究样本的开场至第十六句；它不是游戏管理器或通用播放器。
当时 Android/Kotlin 只负责静态帧呈现、文字布局与触摸，Rust 工作线程运行同一 advhd-vm。
`advhd-probe` 从现有 real_ws2 回归中机械抽取，保留真实资源解析、实际调用脚本和断言；
该阶段的 CPU 场景/音频及注入的窗口/捕获事件是明确的测试夹具。
不在 Kotlin、JNI 或界面资源中写入游戏对白，不从 PC2220 直接启动，更不把脚本转换成其他引擎。

## 早期已验证路径

原始 CO_01 PC0 → 14@2220 → 首句PC2278。Rust发送解码后的Unicode文字和等待ID；
TextView完成整页显示；用户点击字幕区后，JNI仅传递该ID，Rust完成页清理及等待解除，
执行15@2278、14@2281 → 第二句PC2323。第二次点击后执行消息窗口关闭、清层、遮罩加载、转场控制器、资源切换与缩放动画，
到达第三句PC3301。继续点击经过新的PNA脚本调用和等待、清层、CG切换及位置动画，
依次到达PC3884、3951、4569、4644、5080、5169。
继续经过alpha/位置/缩放动画、PNA mode1、有限循环震动及双图层等待，切换为Chip3背景和Chip4立绘，
到达PC7281、7326、7389、7478。随后执行 ANA045A_A 的五帧动画等待，到达 PC7864 和 PC7931。
第十五句之后加载 EV_CO01D2L.PNG，执行图层移动等待及音效和震动状态更新，抵达第十六句 PC8334。
宿主检查 getClickVoice=true 的无匹配语音路径，不清除无关SE、BGM或已分离的SE淡出声部。

当前无打字机效果、原版字体/字距还原、逐帧转场/PNA演出、具名语音、SAF游戏目录选择或完整Lua UI。
普通TextView是字幕链路验证适配器，避免在输入语义尚未确认时同时引入GPU与字体图集；
生产Renderer仍需按统一接口评估wgpu，不将Android TextView成为VM依赖。
Android系统布局处理Unicode和换行，显示尺寸跟随容器；VM不使用屏幕像素或Android API。

## 构建

已验证：Rust GNU 1.99.1、aarch64-linux-android标准库、JDK17、NDK r27d、
Gradle8.7、AGP8.5.2、Kotlin1.9.24、Android SDK35。此调试构建显式压制AGP对compileSdk35
的版本提示；targetSdk34，minSdk26。默认构建arm64-v8a，可显式同时构建x86_64，供支持该ABI的设备原生执行。
正式发布前应升级为受支持工具组合。
需要Python3收集锁定依赖的许可证文本。依赖不包含第三方AdvHD运行时。

在已可运行cargo的PowerShell中执行，参数为本机实际工具路径：

```powershell
./platforms/android/Build-Probe.ps1 `
  -JdkHome 'D:/codex/tools/android/jdk-17.0.20.1+1' `
  -AndroidSdk 'D:/codex/tools/android/sdk' `
  -NdkHome 'D:/codex/tools/android/android-ndk-r27d' `
  -GradleBin 'D:/codex/tools/android/gradle-8.7/bin/gradle.bat' `
  -FfmpegSource 'D:/local/ffmpeg-arm64'
```

产物：`app/build/outputs/apk/debug/app-debug.apk`。APK和SO不提交Git。
构建脚本使用Cargo.lock，并将第三方许可写入APK的THIRD_PARTY_NOTICES资源。旧`-FfmpegSource`仅映射ARM64；
双ABI使用`-Abis arm64-v8a,x86_64 -FfmpegSources @{ 'arm64-v8a'='D:/local/ffmpeg-arm64'; 'x86_64'='D:/local/ffmpeg-x86_64' }`。
每个路径必须是对应ABI已完成编译的独立FFmpeg源码目录，不在同一目录交替配置两个架构。
先在Git Bash中运行`movie/configure-ffmpeg.sh <源码目录> <NDK目录> [arm64-v8a|x86_64] [并发数]`，后两个参数默认ARM64和6。
精简shell缺少`ln`时，可显式设置`FFMPEG_LN_S='cp -R -f'`，使FFmpeg复制共享库别名；不改变解码器配置。
所需Rust target分别为`aarch64-linux-android`、`x86_64-linux-android`；FFmpeg保留相同ASF、WMV3/WMA Pro及依赖解码功能。

`Build-Probe.ps1`始终启用完整电影库，每个请求ABI都必须显式提供FFmpeg源码目录，并且每次用对应headers/libs重新编译当前`movie/decoder.c`；
不复用可能过期的电影wrapper。缺源码映射、任一库或ELF架构不匹配均在打包前报错，不会将ARM电影库放入x86_64目录。已有其它ABI产物不删除。
直接Gradle构建用`-PadvhdAbis=arm64-v8a,x86_64 -PadvhdMovie=true`，只检查已预构建的每ABI Rust库、电影wrapper和五个FFmpeg库；
调用者须先完成当前源码的编译，Gradle的ELF校验不证明wrapper源码新旧。
不带`advhdMovie=true`的直接Gradle路径仅用于明确不含电影的诊断包，不能作为完整游戏功能包交付。

## 本地资源与运行

应用包名 `org.advhd.probe`。将合法取得的当前样本原始九个包复制到应用外部私有目录
`/sdcard/Android/data/org.advhd.probe/files/game/`：AdvHD.cmv、Chip1.arc、Chip2.arc、Chip3.arc、Chip4.arc、Chip7.arc、Rio.arc、Bgm.arc、Se.arc。
调试阶段可以通过adb install和adb push部署；应用不请求外部存储全盘权限。
APK不包含任何原版游戏资源，仓库也不保存这些资源。

启动后点“开始游戏”，等首句出现后点击字幕区或“继续剧情”。JNI输入消息带等待ID；重复/过期输入
不解除新等待。关闭Activity发送Cancel，旧会话的接收通道被丢弃；再次启动重新从入口运行。


2026-11-10在LDPlayer 9的Android环境中实际显示首句背景，十二次点击推进到第十三句，切换CG及独立背景/立绘。
当时的APK只有ARM64库，虽该模拟器报告x86_64和ARM64兼容ABI，实际通过ARM翻译支持运行。
双ABI包在x86_64进程中使用原生x86_64库，仍须验证电影完整EOF、音画同步、存读档及逐像素一致性；ABI变化不改游戏脚本规则。
这不是物理ARM64设备验证，不据此宣称真机性能或整部游戏兼容。

参考：[Android JNI说明](https://developer.android.com/training/articles/perf-jni)、
[Android TextView](https://developer.android.com/reference/android/widget/TextView)、
[jni 0.21.1 API](https://docs.rs/jni/0.21.1/jni/struct.JNIEnv.html)。


## 模拟器隔离（用户要求）

AdvHD专用实例：`advhd-subtitle-qa-20261110`。本次建立于LDPlayer索引9，
ADB设备为`emulator-5572`，其ro.serialno与按实例名查询结果一致。
序列号/索引可能变化，后续每次操作前重新核对，所有ADB写操作显式使用`-s`。
Neko使用的实例不可复用，不执行quitall、kill-server或其他影响全部实例的操作。
项目持久规则位于`.cursor/rules/android-emulator-isolation.mdc`。

round46 APK已在上述AdvHD独立实例验证背景、立绘显示及十二次点击到第十三句。
round47 APK 在同一专用实例通过 Android UI 自动化逐页检查字幕和十四次点击。
新增真实脚本回归验证 PC7478 → PC7864 → PC7931，ANA045A_A 五帧依序推进并产生完成事件。
工作区普通测试、Clippy 和 ARM64 APK 构建通过。

round48 的 23 项真实开场回归全部通过。新增测试验证从 PC7931 恢复后抵达 PC8334，且 CG 静态帧发生变化。专用实例 emulator-5572 通过十五次点击，显示第十六句和完成状态。


## 静态帧边界（round44）

`advhd-probe::Frame` 在 Rust 中按实际 SceneState 顺序合成标准 PNG 图层，
支持正缩放、平移、裁切、源 alpha 合成；旋转与 PNA 在呈现点明确拒绝。
JNI 将与文本事件配对的整帧 ARGB 交给 Bitmap/ImageView，保持纵横比。
1280×720 是当前样本夹具的逻辑画布，非 Android 屏幕尺寸；生产宿主仍需从游戏配置提供。
当前是文本等待点静态帧，不展示中间动画；最近邻采样、颜色管理及原版 UI 排版尚未还原。
round46图层RGBA进入核心状态，但此静态渲染器仅接受全1颜色；文本等待中的30秒非阻塞动画尚不逐帧显示。
这条实现不引入 Windows 宿主，也不让 VM 依赖 Bitmap 或 Android API。

Chip1.arc 用于原 Lua 实际路由的 efmsk_ 遮罩。round45检查Chip7中354张PNG后，
样本适配器接受无尾部，或1至7个零将总长度补齐到8字节；不接受其他尾部，通用严格PNG解析器不放宽。
图层变换证据见[round44](../../docs/compatibility/otohime-ws2-round44.md)，
九句推进、前瞻与尾部调查见[round45](../../docs/compatibility/otohime-ws2-round45.md)。
十三句推进、背景/立绘与复合等待见[round46](../../docs/compatibility/otohime-ws2-round46.md)。

### 开场 BGM

WS2 的 0x1E 在 PC404 选择 BGM09.OGG，Rust 验证 Bgm.arc 条目及 Vorbis 数据后，把条目偏移和长度交给 Android MediaPlayer，以循环模式播放。AdvHD 独立模拟器完成十五次字幕点击到第十六句。Android 音频服务确认播放器启动、切到后台暂停、返回前台恢复。

### 开场存读档

存档在文本等待点保存一个本地槽位。读档以原脚本从入口重放到已保存的等待 PC，随后恢复手动推进。槽位记录包文件大小与修改时间，资源记录不匹配时提示错误。此恢复方式限定于当前线性开场，音乐从头播放，尚无通用 VM 快照。

AdvHD 专用模拟器验证：PC3301 保存后结束进程，再启动并读档，画面区域逐像素一致，字幕一致。继续到 PC3884，再推进至第十六句，Android 音频服务确认 BGM 播放。ARM64 APK 构建通过。

点击第十六句后，开场继续执行至 PC8396，并让 BGM 以 500 毫秒渐变退出。AdvHD 专用模拟器验证了第三句重启读档、继续到第十六句时播放器仍在播放，以及执行淡出后播放器离开播放状态。24 项真实开场回归通过。

### 开场音效

当前开场的 14 条非等待音效指令均为单次播放、零延迟、音量档位 10、无关联参数。Rust 将已校验的 Se.arc 条目范围和槽名发送给 Android。设备播放器可与 BGM 并行，槽位重用替换当前声音，已分离的淡出声音继续到期。重放读档时跳过历史音效。指令之间的离线演出时钟与设备播放仍分开运行，尚未验收原版音效时序。

专用模拟器的音频服务记录到开场音效播放器启动。第三句结束进程后读档、推进至第十六句及 BGM 淡出均复测通过，24 项真实开场回归通过。
