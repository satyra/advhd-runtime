# 第三方依赖登记

## WS2 格式参考（非运行时依赖）

新增 WS2 结构解码器参考 `DarthFly/advhd_ws2_tools` 固定提交 `d30d48c809b7c809fde21ab920aa5dd548a31d28` 的 1.9 模式中十二个操作码读取规则；以 Rust 独立实现边界检查与借用字节 API，不引入 PHP 或该工具为运行时依赖。来源文件和样本偏移见 [WS2 规格](WS2_DECODE_SPEC.md)。保留上游 [MIT 许可全文](licenses/advhd_ws2_tools-MIT.txt)及原有版权行；不将该许可误用于商业游戏资源。[上游 LICENSE](https://github.com/DarthFly/advhd_ws2_tools/blob/d30d48c809b7c809fde21ab920aa5dd548a31d28/LICENSE)。

## PNG 解码依赖

日期为 2026-11-09。`advhd-image` 使用 `png` 解码静态 PNG，并复用其依赖树中的 `flate2` 验证完整的 IDAT zlib 流。版本与校验值见工作区 [Cargo.lock](../Cargo.lock)。下列许可证表达式取自已锁定发布包的 Cargo manifest，许可证文件也随发布包提供。

## 参与构建的依赖

- `png` 0.18.1，直接依赖，`MIT OR Apache-2.0`。`advhd-image` 设置 `default-features = false`。[发布包](https://docs.rs/crate/png/0.18.1/source/Cargo.toml)
- `bitflags` 2.13.2，`MIT OR Apache-2.0`。[发布包](https://docs.rs/crate/bitflags/2.13.2/source/Cargo.toml)
- `crc32fast` 1.5.4，`MIT OR Apache-2.0`。[发布包](https://docs.rs/crate/crc32fast/1.5.4/source/Cargo.toml)
- `cfg-if` 1.0.5，`MIT OR Apache-2.0`。[发布包](https://docs.rs/crate/cfg-if/1.0.5/source/Cargo.toml)
- `fdeflate` 0.3.7，`MIT OR Apache-2.0`。[发布包](https://docs.rs/crate/fdeflate/0.3.7/source/Cargo.toml)
- `flate2` 1.1.10，直接依赖，也由 `png` 引入，`MIT OR Apache-2.0`。`advhd-image` 显式选用 `rust_backend`。[发布包](https://docs.rs/crate/flate2/1.1.10/source/Cargo.toml)
- `miniz_oxide` 0.8.9 和 0.9.1，均为 `MIT OR Zlib OR Apache-2.0`，分别由 `png` 与 `flate2` 引入。[0.8.9 发布包](https://docs.rs/crate/miniz_oxide/0.8.9/source/Cargo.toml) [0.9.1 发布包](https://docs.rs/crate/miniz_oxide/0.9.1/source/Cargo.toml)
- `adler2` 2.0.1，`0BSD OR MIT OR Apache-2.0`。[发布包](https://docs.rs/crate/adler2/2.0.1/source/Cargo.toml)
- `simd-adler32` 0.3.10，`MIT`。[发布包](https://docs.rs/crate/simd-adler32/0.3.10/source/Cargo.toml)

`zlib-rs` 0.6.8 记录在锁文件中，许可证为 `Zlib`。这是 `flate2` 的可选后端，在本轮 Windows GNU 和 Android ARM64 构建的依赖树中未启用。[发布包](https://docs.rs/crate/zlib-rs/0.6.8/source/Cargo.toml)

## 构建与分发边界

Windows GNU 与 Android ARM64 解析到相同的正常和构建依赖图。`flate2` 启用默认的 `rust_backend` 与 `runtime_detection`，压缩后端为 `miniz_oxide`。`crc32fast` 的 Rust 构建脚本查询编译器版本并配置 CPU 指令路径。该依赖图没有 C zlib 链接、Android 专属 crate 或额外系统库。[crc32fast 构建脚本](https://docs.rs/crate/crc32fast/1.5.4/source/build.rs)

可以用 `cargo metadata --locked --format-version 1` 核对发布包 manifest 与许可证，用 `cargo tree --locked -p advhd-image --target aarch64-linux-android -e normal,build,features` 核对 Android 实际启用的依赖。发布二进制前，根据实际分发依赖整理对应许可证文本与版权声明。变更依赖版本或 features 时复核本登记。


## Vorbis 解码依赖（2026-11-10）

`advhd-audio` 只引入标准编码解码库，不引入其他 AdvHD 运行时。音频状态和 WS2 调度由本项目实现。
实际锁定发布包 manifest 已核查：

- lewton 0.10.2，MIT OR Apache-2.0，禁用默认特性、显式启用 ogg。
- ogg 0.8.0，BSD-3-Clause，直接用于校验完整单逻辑流和 EOS。
- byteorder 1.5.0，Unlicense OR MIT。
- tinyvec 1.13.3，Zlib OR Apache-2.0 OR MIT。

来源：[lewton](https://github.com/RustAudio/lewton)、[ogg](https://github.com/RustAudio/ogg)。
均为纯 Rust，无 Android/Windows 设备 API。以 Cargo.lock 和发布包许可证为准；
分发二进制仍须携带对应版权/许可证。Python soundfile/libsndfile 只用于外部独立对照和自有夹具生成，
不是 Runtime 依赖。自有合成 OGG/PCM 的来源见 tests/fixtures/audio/README.md。


## 真实文本测试的编码依赖（2026-11-10）

`advhd-cli` 的 dev-dependency `encoding_rs` 0.8.35 用于真实样本 GBK 解码，
使用无替换字符的严格接口。已核对本地锁定发布包 manifest：
许可证表达式 `(Apache-2.0 OR MIT) AND BSD-3-Clause`；许可证随发布包提供。
Cargo.lock 记录版本和校验值。该依赖是纯 Rust，目前只参与测试，
未放入 VM 或 Android 宿主；其他游戏编码必须由宿主显式选择，不能默认全部 GBK。
分发包含该依赖的产物时仍须携带发布包要求的版权与许可证文本。


## Android 字幕探针依赖（2026-11-10）

jni 0.21.1（MIT/Apache-2.0）仅用于Android适配层；jni-sys 0.3.1/0.4.1、jni-sys-macros
0.4.1为MIT OR Apache-2.0。cesu8 1.1.0为Apache-2.0/MIT，combine 4.6.9和bytes 1.12.1为MIT，
memchr 2.8.3为Unlicense OR MIT，log 0.4.35、thiserror 1.0.69为MIT OR Apache-2.0。
过程宏工具链proc-macro2/quote/syn为MIT OR Apache-2.0，unicode-ident还要求Unicode-3.0。
以上表达式核对自锁定manifest；完整版本/依赖关系以Cargo.lock为准。
Android适配层不将JNI依赖传回VM。advhd-probe开发宿主复用原有编码/资源/音频库。

Kotlin标准库1.9.24使用Apache-2.0，许可全文来自固定版本
[上游LICENSE](https://github.com/JetBrains/kotlin/blob/v1.9.24/license/LICENSE.txt)，
存于platforms/android/licenses。构建脚本从锁定Android依赖图收集各包发布时提供的
LICENSE/COPYING/COPYRIGHT/NOTICE文件，连同Kotlin许可写入APK资产THIRD_PARTY_NOTICES.txt。
只用于构建的JDK/NDK/Gradle不打包进APK。Android系统字体不作为文件分发。
