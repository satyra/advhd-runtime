# 自有音频测试夹具

这两个文件由本项目合成，**不含游戏资源**。OGG 使用 Python soundfile/libsndfile
独立编码；PCM 是同一独立库回读的有符号小端 16 位交错采样参考。
1024 帧、44100 Hz、双声道，输入公式（n=0..1023，f32）：

```python
left = 0.25 * sin(n * 0.1)
right = 0.125 * cos(n * 0.07)
soundfile.write(path, stereo, 44100, format="OGG", subtype="VORBIS")
```

Vorbis 是有损编码，回归比较固定参考 PCM，不直接与编码前正弦值比较。
允许与 lewton 解码最大 2 个 i16 量化单位差异。真实游戏 OGG/PCM 留在外部样本目录，
不随仓库分发。
