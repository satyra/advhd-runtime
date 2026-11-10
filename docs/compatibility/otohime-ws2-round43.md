# 少女之剑 WS2 第四十三轮：点击恢复与 Android 字幕显示

日期2026-11-10，基线58c8ad6（开始本轮前已推送到origin/main）。

## 已验证

- 原版实时跟踪：首句已完整显示时左键产生kind0/空名称事件；随后执行15至PC2281、
  14至PC2323。kind9事件到达后第二句仍等待。调试寄存器全部恢复、调试器已分离。
- 原版520600隔离执行16种组合：kind0精确名称路径直接消费普通等待；空名称路径
  返回等待索引供472859后的代码删除并执行消息结束处理。kind9不消费该等待。
  数值结果保存在tests/compatibility/ws2-text-match-evidence.txt；未宣称其他mode均支持。
- 472260调用4B1760；P页通过4E8130确认后清除文本，清理关联和点击等待状态，
  通过Lua执行stopClickWaitAnimation。原Lua默认g_clickVoice=true，getVoiceAllKey返回char；
  当前开场没有匹配的语音声部，宿主验证并处理无匹配分支，不影响BGM/SE淡出。
- Rust advance_text通过TextAdvanceHost执行页结束回调，成功后才解除等待。
  TextWait带递增ID，失败保持等待，重复和过期输入不消费后续页面。
- 同一VM连续PC0→2278→一次输入→2323。历史2条、第二句已读、旧输入被忽略。
- ARM64 Android调试APK实际显示首句，点击字幕区后显示第二句；文字来自真实VM，
  Kotlin/JNI没有预置对白。界面明确显示两页验证终点，不假装支持后续所有剧情。

## 结构与影响

原real_ws2大型开场夹具迁移到开发专用advhd-probe，供旧回归和Android字幕探针共用，
没有另写Android VM/解析器。其文件访问和固定样本配置只属于验证宿主，不能当作生产核心API。
VM代码只增加带ID的输入恢复与宿主结束契约，不改变资源、动画或音频算法。

Android宿主为Kotlin + JNI，Rust线程保持程序、VM、场景、音频和历史的实际生命周期；
通过通道发送Unicode页面及等待ID、接收触摸Advance，JNI不保存借用VM指针。
关闭Activity取消会话，不复用旧输入队列。当前一次运行验证两页，没有自动点击。

TextView实现当前字幕显示，不还原原版字体/位置/打字机；无背景演出和设备音频。
窗口/捕获完成事件、部分配置和回调仍为显式CPU夹具，不能把字幕APK称作可玩MVP。
开发宿主断言失败通过JNI边界报告到界面，不静默跳过未知操作码。

## 检查结果

工作区226通过、0失败、29默认忽略；真实开场18通过、0失败。
Windows全targets Clippy -D warnings、Android ARM64 JNI/核心Clippy、fmt/diff检查通过。
ARM64 release库与debug APK构建、安装成功；APK只含一个ARM64库，没有ARC/CMV/WS2/OGG资源。
第三方许可证文本随APK打包。模拟器为LDPlayer9，底层x86_64提供ARM翻译；尚未真机验收。

APK大小4772743字节，SHA-256：
`d8233b51ac7d9a50cf004165c57bb890a6e542d7532289aa6c4a8158a4981740`。

日志保存在仓库外：round43-tests.log、round43-real-tests.log、android-subtitle-final-build.log。
原版探针：trace_text_click.py、emulate_text_match.py、probe_text_click_lua.py、
probe_text_click_default.py、probe_voice_all_key.py，均在D:/codex/analysis。
完整运行方式见[Android字幕调试说明](../../platforms/android/README.md)。

## 后续范围

将验证宿主逐步替换成真实配置与Renderer/Audio适配，增加打字机与输入阶段区分、
SAF目录导入及正式生命周期处理，再扩大场景与文本分支。继续Android优先，不新增桌面宿主。


用户要求与Neko隔离后，新建独立实例advhd-subtitle-qa-20261110（本次索引9、
ADB emulator-5572），按实例名查询ro.serialno与ADB设备一致后才安装和复制资源。
在该独立实例上重新使用上述最终APK完成首句显示和点击第二句，primaryCpuAbi=arm64-v8a，
AndroidRuntime日志无此次崩溃。之后不再操作Neko实例。
隔离要求已写入项目持久规则；索引/序列号每次使用前必须重新核对。
