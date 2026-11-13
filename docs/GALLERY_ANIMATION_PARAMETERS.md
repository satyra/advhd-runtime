# 鉴赏 CG/BGM 标签切换

证据范围：本机原 `menu_gallery.lua`，原型 `3.12 initPageGallery`、
`3.11 GalleryTitleLogo`、`3.2 MenuEffect`、`3.5 GetMenuMouseEnable`。
原根初始化将 `g_GalleryPageSlide` 和 `g_GalleryLogoSlide` 都设为 false。
本轮只接入此默认组合的 CG/BGM 标签切换。

## 参数及顺序

切换时先初始化新标签资源并重建按钮，再置 `MenuInf.PageEffect=true`。
旧内容登记 `GalleryPageEff` 的 opacity 增量 -1；新内容先设
COLOR=(1,1,1,0)，再登记同名 opacity 增量 +1。每个登记尾部都是
`(x=0,y=0,z=0,alpha=±1,curve=0,duration=300*getEffectRate(),repeat=0,delay=0)`。
两个内容轨道以 `startEffect(...,0)` 启动，不阻塞 Lua 调用。
`CgThumbnailEffect` 同时对独立缩略图层应用相同 opacity 轨道。

`GalleryBase` 基础层保持不透明。旧标题子层立即隐藏，新标题子层
（CG=1、BGM=3）立即显示、设 alpha=0，再启动 +1 opacity 轨道。
因此旧标题不能随旧内容一同淡出，基础层也不能参与交叉淡化。
标签号和变量 103 在登记动画的同一次 Lua 调用结束前更新。

默认曲线是线性。原程序注册 `setEffect` 到 4FF5D0；Lua 参数10
在 4FF854..4FF877 转整数 curve，参数11转 duration，然后经
4B8320 → 490750 登记。`setSubLayerEffect` 注册到 4FFCF0，经
4B8B20 → 4D4C20 → 490750。共享控制器 4E99F0 的 curve0=t
已有原函数执行证据，见 `WS2_ANIMATION_PARAMETERS.md`。

## 输入与完成

`GetMenuMouseEnable` 仅在 enabled=true，effect/PageEffect/PageEffect2/
GalleryEff 全为 false，且 MenuButton 存在时返回 true。
切换中的点击不能跳过动画。`MenuEffect` 每轮查询
`isEffect('Gallery','GalleryPageEff')`；返回 false 后才删除旧标签层、
清空 beforePage、更新鼠标命中并将 PageEffect 置 false。
因此采样终点表示可以提交完成；实际解锁仍应在完成状态提交后。

CG 内部页码按钮101..115和左右120/121调用 `CGPageInit(page,false)`。
该原型4.13仅更新缩略图、坐标与按钮状态，不登记动画；CG 1→8
不能套用标签切换动画。

## 本地验证

`D:/codex/analysis/round102-gallery-animation-oracle.py` 执行原 Lua，覆盖
CG→BGM/BGM→CG、slide=false/true、rate=1/0.5/0 共12组合；断言
内容增量、曲线、时长、标题可见性顺序，并验证四个输入门控字段。
完整调用记录在同名 JSON。原 binding 反汇编记录在
`D:/codex/analysis/round102-gallery-binding.txt`。

Rust `gallery_animation` 测试覆盖初始/中点/终点、即时旧标题隐藏、
完成前锁定及零时长。主机只需消费分层图片、透明度与时长，不必
逐帧重新合成 Rust 全画面。未宣称与原 GPU 在每一像素的混合舍入一致。
