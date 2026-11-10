# 少女之剑 WS2 第四十二轮：首个文本等待已到达

日期2026-11-10，基线 `953749c`。

## 结果

同一套 Rust VM 从真实 CO_01 入口 PC0 执行实际开场及其调用脚本，执行
`0x14@2220` 后停在 **PC2278**。真实样本测试建立了文本输入等待，保留已读位、
历史条目和实际内存检查点；恢复 VM 副本后仍等待，不会越过该点执行后续指令。
本次完成“首个文本等待”的无图形核心执行里程碑。

没有按PC跳过指令或按游戏剧情写入结果。测试中的PC和opcode序列用于断言；
实际指令参数、调用正文、图片和音频均来自用户本地资源。

## 实现与证据

- 新增 TextHost / TextState / TextWait 与 step_text，连接原版已验证的普通未翻译、
  无语音、空姓名、flag=0、K/P文本分支；其他分支显式拒绝。
- 核心先暂存副作用，宿主提交/捕获成功后才提交 PC、已读位和历史。
  泛型历史 checkpoint 可以保留真实类型化内存状态，默认 Vec<u8> 类型保留。
- 真实适配器保留 VM、场景、音频、文本/姓名、已读表、待归档历史、捕获层和转场状态。
  不把归档历史递归装入每条检查点；来源空检查点与实际归档快照明确区分。
- 所有 NativeScriptVm 专用指令入口检查文本等待；普通 runner 返回 WaitingForText。
- 本地原版 PC2278 现场再次核对：mode=0、metadata_count=0、来源/previous检查点长度0、
  历史数量1。原版等待队列此前验证为 kind0/context0/%Message%。详细依据见
  [文本规格](../WS2_TEXT.md)，原始探针和商业资源不进入仓库。
- encoding_rs 0.8.35 仅加入 CLI 测试依赖，用于严格 GBK 解码。
  核心仍通过 TextHost 获取编码，没有平台 API 或固定游戏编码。

## 验证

- 工作区：**225通过、0失败、28默认忽略**（真实资源测试需显式环境）。
- 真实开场：**17通过、0失败**，包括新增从入口到首句等待测试。
- Clippy 全工作区全部 targets 且 -D warnings、fmt、git diff --check 通过。
- Android ARM64：advhd-vm / advhd-audio 离线 cargo check 通过；不是 APK 或设备验证。
- 日志：`D:/codex/analysis/round42-tests.log`、`round42-real-tests.log`。

关键输出：

```text
OPENING_TEXT_WAIT from_pc=0 text_pc=2220 waiting_pc=2278 read_id=0 history_records=1 checkpoint=retained_cpu_state restored_wait=true input_completion=false rendered=false device_output=false
```

复现方法：设置与此前开场测试相同的 ADVHD_ARCHIVE_PATH（AdvHD.cmv）、
ADVHD_GRAPHICS_ARCHIVE_PATH（Chip2.arc）、ADVHD_NEXT_GRAPHICS_ARCHIVE_PATH（Chip7.arc）、
ADVHD_CALL_ARCHIVE_PATH（Rio.arc）、ADVHD_BGM_ARCHIVE_PATH（Bgm.arc）、
ADVHD_SE_ARCHIVE_PATH（Se.arc）、ADVHD_REFERENCE_ENTRY（co_01.ws2），执行：

```text
cargo test -p advhd-cli --test real_ws2 real_opening --offline -- --ignored --nocapture
```

## 影响与限制

影响为新增文本调度、统一等待门控及历史 checkpoint 类型参数；原有资源解析、
图层创建/替换、动画、音频算法保持，既有16项真实开场测试全部保留并通过。
输入门控停止在等待点，没有无条件确认输入或假冒点击恢复。

窗口/捕获完成事件、消息配置及部分宿主回调由显式 CPU 夹具提供；图片已解码、
PCM已读取，但没有 GPU 显示或设备播放。因此尚不是可玩的游戏客户端。
原版存档二进制、非空姓名、语音文本、翻译/自动/跳过、其他文本控制、点击恢复与
打字机效果仍待实现。此里程碑不代表其他引擎版本或整部游戏已经兼容。
下一阶段可在保持这一回归基线的基础上连接真实 Renderer/音频/输入及 Android 宿主，
继续使用同一 Rust VM，不另建平台专属解析器或桌面宿主。
