# 2026-11-15 AdvHD 架构复审与修复

round117 复核了基于 `1bca0a3e79eb6bf0a2dcd27c70b48a99b7b5fb19` 的 round116 修复，确认并修复 7 项遗漏，其中 P2 五项、P3 两项。下文区分已取得的定向证据与本轮统一验收。round116 专用模拟器的 51 个已通过阶段仍记录在原报告中。[round116 修复与验收](AUDIT_REPAIRS_20261115.md)

## P2

1. **运行器阻塞震动等待。** 震动未完成或完成事件尚未消费时，通用运行器与场景运行器均以 `RunStop::WaitingForSceneShake` 返回。调用方消费完成事件后可从同一 PC 继续。定向回归检查两个运行入口、PC 与分派步数。[运行器](../crates/advhd-vm/src/runner.rs) · [等待回归](../crates/advhd-vm/tests/dispatch_wait_guards.rs)
2. **能力清单的硬拒绝与漏项。** 静态扫描核对已证实处理器的选择参数、E6 目标顺序和指令边界，以及其他专用操作的参数约束。补录图层效果和已验证的宿主请求。用例对照专用处理器，检查硬拒绝变体和依赖现场状态的变体。[能力清单](../crates/advhd-vm/src/coverage.rs) · [覆盖回归](../crates/advhd-vm/tests/coverage.rs)
3. **E6 空等预算与无节拍取消。** 等待期间的空轮询从脚本分派预算中移出，实际指令分派仍受预算约束。即使该路径没有宿主节拍，每轮也可检查取消。检查取消本身不写入重放日志。真实资源构造脚本覆盖超过旧预算的空等，以及无节拍下的取消。[Probe 调度](../crates/advhd-probe/src/lib.rs) · [构造回归](../crates/advhd-cli/tests/real_audit_regressions.rs)
4. **禁用图层上的阻塞 PNA。** 该路径可已有等待登记但尚未生成首帧。Probe 接受可见帧缺失，继续按实际 PNA 事件和宿主取消状态调度。回归检查取消前无可见帧、无虚构的完成事件，尾段也未提前执行。原版对该禁用状态的持续行为仍待核实。[Probe 播放](../crates/advhd-probe/src/lib.rs) · [构造回归](../crates/advhd-cli/tests/real_audit_regressions.rs)
5. **历史零时长捕获转场的 J10 冷读。** 基线生产 worker 在真实资源构造脚本上生成 `AUDIT_ROOT`、PC 67、wait 1 的 J10 日志，基线 worker 冷读通过。修复前工作树在该旧日志的历史启动记录处失配。修复后只消费匹配的历史记录，正文 `T`、J10 日志字节和 1280×720 全部 ARGB 像素均与基线一致，未发布未启动控制器的 `V`。新日志按实际控制器启动结果记录。来源、摘要和红绿日志见本机 `round117/head-zero-clear-provenance.json`。[Probe 启动判定](../crates/advhd-probe/src/lib.rs) · [重放日志](../platforms/android/native/src/replay_journal.rs)

## P3

6. **绘制诊断指向失效指令。** `option=6` 图层先添加后处理，再加入遮罩并清除后处理时，诊断改为指向仍生效的遮罩指令。遮罩替换后报告当前遮罩的来源。真实资源专项先复现 `effects=[]` 时仍误报 `0x42`，修复后四种组合通过。[Probe 绘制](../crates/advhd-probe/src/lib.rs) · [绘制回归](../crates/advhd-cli/tests/real_layer_draw_diagnostic.rs)
7. **指纹或冷读正常关闭误报。** 指纹进度接收方关闭时按正常停止结束，真正的资源校验错误仍进入错误路径。冷读中宿主主动停止时，允许在到达日志目标前结束，并抑制已取消会话的终态通知。[Android worker](../platforms/android/native/src/bridge.rs)

## 统一验收

- 主机工作区 500 项通过、0 失败、119 项默认忽略。显式运行的授权资源用例 39 项通过，其中审计定向 10 项、绘制诊断 1 项、PNA 回调 26 项、原开场计时器 1 项、鉴赏 1 项。Kotlin 生命周期辅助函数 12 项通过。工作区 Clippy 与 Android ARM64 Clippy 均通过。
- 生产 APK SHA256 为 `d2662d5064c6ba9b9560248675b5c4eee7e3b49aa11e9573f4d4b29bdff96fdb`，测试 APK SHA256 为 `ffcd83de141ddc4d0c88c0f61f305c3b99925964286e242d69592b9a18157744`。
- 专用 LDPlayer 实例 `advhd-runtime-qa-20261111` 通过 43 个 instrumentation 阶段。基线生产 worker 生成的历史 J10 冷读 1 阶段，包含日志和像素核对。新增回归 18 阶段，涵盖零时长转场、子正文、缓存故障、E6 取消、正常与跳过分支、E6 长等、同 tick PNA 完成、无捕获转场的准备和冷读。既有回归 23 阶段，涵盖三组重捕获 12 阶段、五份旧档直接冷读、原开场计时器 2 阶段、slot103、存档轮换和回调 T/W 2 阶段。鉴赏 UI 1 阶段，产出 9 组 PNG 和 JSON，抽查了解锁 CG 页。
- LDPlayer `list2` 一度返回空结果，验收脚本安全停止。重核实例及两个设备序列号后，从已保存的冷读状态续跑，保留此前已通过的阶段。各阶段日志在本机 `round117/device/*/instrumentation.log`。
- 按本机 `round117/device/baseline.json` 核对，原存档与设置、资源、缓存、私有及外部目录清单恢复一致，原临时文件齐全且本轮临时文件零残留。测试 APK 已卸载，设备保留本轮生产 APK。43 个阶段、主机结果及恢复核验汇总见本机 `round117/acceptance-summary.json`。原版资源、本机构造夹具、基线备份及运行日志保留在本机。

## 已排除的回归假设

逐提交核对首个 Android 版本和 J1–J10 后，撤回普通子脚本旧正文档身份失配的假设。这些历史版本均在普通 `04` 子脚本正文发布前因缺少 `origin` 返回 `script identity mismatch`，无法经该路径生成所怀疑的旧档。round116 仍保留普通子脚本实际身份修复。各版本的检查条件及行号见本机 `round117/identity-guard-history.json`，完整排除依据见 `round117/android-review-rejected.md`。
