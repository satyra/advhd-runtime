# Android 专用实例 QA

`device_qa.py` 用于专用 LDPlayer 实例，要求 Python 3.11+、ADB、LDconsole，以及可用 `run-as` 访问的调试应用。导入模块仅定义接口。配置和本地证据可以放在仓库外，原版资源与商业夹具保存在本机。

复制 `config.example.json` 并填写实际路径、实例、包名和轮次。`evidence_dir` 相对配置文件所在目录解析。每轮使用新的证据目录和 `run_prefix`。索引与实例名必须同时匹配 LDconsole 的唯一运行实例，LDconsole 和指定 ADB serial 读取的 `ro.serialno` 必须同时等于配置。

`ldconsole_encoding` 指定 LDconsole 列表的字符编码。省略时 Windows 使用系统 ANSI 编码 `mbcs`，其它平台使用 `utf-8`。例如简体中文 Windows 的输出可显式设置为 `gbk`，便于跨平台重放。列表严格解码，中文实例名按完整原文匹配。编码错误会直接报错，可根据 LDconsole 实际输出调整配置。

```powershell
python platforms/android/qa/device_qa.py --config C:/qa/round-config.json guard
python platforms/android/qa/device_qa.py --config C:/qa/round-config.json backup
```

`backup` 要求证据目录尚不存在，保存偏好文件、私有目录与缓存 TAR、原 APK、资源摘要与元数据清单。捕获前、TAR 内和捕获后的偏好字节必须一致。基线记录设备身份、包名、证据路径、轮次及随机 run ID。设备身份、轮次或证据路径变动后，原备份会拒绝写操作。稳定捕获前请停止其它会修改应用数据的操作。

## 文件归属

`claim` 只登记基线中不存在的直接子路径。首领用时，目标也必须在当前设备上不存在。重复领用需要同轮 run ID 和精确目标路径的收据。私有路径以 `files` 为根，外部文件以应用的外部私有目录为根，临时文件以 `/data/local/tmp` 为根。外部和临时文件名必须以 `run_prefix` 开头。先登记测试将写入的每个顶层文件或私有夹具目录。

```powershell
python platforms/android/qa/device_qa.py --config C:/qa/round-config.json claim private round-example-fixture
python platforms/android/qa/device_qa.py --config C:/qa/round-config.json claim external round-example-case.json
python platforms/android/qa/device_qa.py --config C:/qa/round-config.json push C:/qa/input.bin
```

`push` 使用内容摘要生成本轮临时文件名，并核对远端 SHA-256。`claim` 返回的路径尚未创建，夹具准备程序负责创建目录和写入内容。工具管理顶层归属目录下的全部内容，目录应只用于同一项已授权测试。

## 安装与执行

```powershell
python platforms/android/qa/device_qa.py --config C:/qa/round-config.json install C:/qa/app-debug.apk --sha256 <SHA256>
python platforms/android/qa/device_qa.py --config C:/qa/round-config.json install C:/qa/app-debug-androidTest.apk --test --sha256 <SHA256>
python platforms/android/qa/device_qa.py --config C:/qa/round-config.json phase round-example-storage --args-json C:/qa/args.json --marker STORAGE_ATOMICITY
```

参数文件直接包含 instrumentation 参数对象，例如 `{"storage_atomicity":"contract"}`。`phase` 先停止目标包，使用 `am instrument -w -r`，保留原始输出、logcat、偏好快照、已登记且名称匹配 phase label 的外部证据，以及 `result.json`。预先登记的其它名称仍由测试自行收集，或用 ADB 读取到本地核验。未登记的测试输出会在最终清单检查中暴露。

成功必须同时满足 ADB 正常退出、指定 marker、`INSTRUMENTATION_CODE: -1` 和输出中无明确失败。包含 `failed`、`failure`、instrumentation error 字段、崩溃或无结束代码都会失败。对于有意触发的回归失败，显式添加 `--expected-failure`，要求已诊断的失败输出和 `INSTRUMENTATION_CODE: 0`。进程崩溃和 instrumentation 启动失败持续判为错误。意外成功同样不符合预期失败模式。

安装前核对当前包属于原始基线或同轮安装收据，安装后重新读取 APK 路径及摘要。基线中已有测试包时，工具拒绝替换该测试包。安装回执和归属收据均绑定当前 run ID。

## 恢复与验收

```powershell
python platforms/android/qa/device_qa.py --config C:/qa/round-config.json restore
python platforms/android/qa/device_qa.py --config C:/qa/round-config.json check
python platforms/android/qa/device_qa.py --config C:/qa/round-config.json cleanup
```

`restore` 校验本地备份摘要，停止目标包并恢复原偏好及缓存。偏好文件集合发生变化、出现基线外缓存文件、缓存符号链接或不安全 TAR 条目时直接报错。恢复缓存只提取核验过的基线缓存 TAR。调用者须对测试新增文件另行建立归属。

`cleanup` 先核验全部删除收据，再恢复数据和删除本轮领用内容。它只卸载有同轮安装收据且当前摘要匹配的测试 APK。生产 APK 留在当前已登记版本。最后核查资源、私有与外部数据、缓存、偏好、临时文件和 APK。原版资源修改与资源缓存特殊恢复需要对应实验的独立授权流程。

旧版本本地 QA 基线可以使用 `check --legacy-read-only` 做只读设备比对，并将结果写入本地证据目录。该模式核验旧基线的设备身份与包路径，不接纳旧基线进行 claim、安装、恢复或清理。它不会迁移旧收据。

## 离线回归与证据核验

```powershell
python -m unittest discover -s platforms/android/qa -p "test_*.py"
python platforms/android/qa/verify_evidence.py --root C:/qa/evidence --manifest C:/qa/manifest.json
```

`test_device_qa.py` 将所有 subprocess 调用替换为模拟返回，覆盖身份冲突、既有文件、跨轮基线、路径越界、安装收据与 instrumentation 失败识别。

`verify_evidence.py` 读取清单核对证据摘要、可选字节数、文本条件和精确 JSON 字段。清单形式如下。

```json
{
  "version": 1,
  "reference": "可选的人工来源说明",
  "artifacts": [
    {
      "path": "case/result.json",
      "sha256": "填写64位小写十六进制摘要",
      "size": 42,
      "json": [{"path": ["passed"], "equals": true}]
    }
  ]
}
```

每件证据必须指定安全相对路径和 SHA-256。`size`、`reference`、`text` 和 `json` 可选。文本条件使用 `{"contains":["PASS"],"excludes":["FAIL"]}`。JSON 路径可以包含对象键和数组索引，空路径表示整个值。整数、小数、布尔、对象和数组精确比较。路径只能使用 `/` 分隔且须留在证据根目录内。核验成功退出 0，失败退出 1，参数错误退出 2。工具执行只读核验，来源备注需要对应的人工证据支持。
