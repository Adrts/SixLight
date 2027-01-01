# SixLight（六灯）· IPv6 连通指示器

双击运行，托盘上的一个灯告诉你现在 IPv6 能不能上外网；右键退出。

- 绿圆点「IPv6 可上外网」/ 红圆点「IPv6 不可上外网」/ 灰圆点「IPv6 正在检测…」
- 右键菜单仅有「立即检测」和「退出」；左键单击等同「立即检测」
- 每 30 秒自动检测，连续 2 次失败才变红；成功立即变绿
- 探测内置的 IPv6 字面地址，不依赖 DNS，也不走系统代理

## 使用

复制 `sixlight.exe` 运行即可，无需安装，删除即卸载。

- 图标可能被 Windows 折叠进托盘溢出区，拖到任务栏可见区域后系统会记住。
- 需要开机自启时，自行把快捷方式放进 `shell:startup` 文件夹（程序本身不写注册表、不产生任何文件）。
- 不做单实例控制：重复启动会出现多个托盘图标，退出其中一个即可。
- 绿色只代表「IPv6 能完成对外 TCP 连接」，不判断是否为校园网原生通道。

## 构建

需要 Rust stable（目标平台 Windows 10/11 x64）。构建脚本通过 Cargo 构建依赖 `winresource` 将 `assets/app-icon.ico` 嵌入 exe 应用图标：GNU 工具链使用 `windres`（需在 PATH 中，或用 `WINDRES` 环境变量指定路径），MSVC 工具链使用 Windows SDK 的 `rc.exe`：

```sh
cargo build --release
```

产物位于 `target/release/sixlight.exe`（内嵌「链节互连」应用图标；托盘运行时的绿/红/灰圆点图标不变）。

## 许可证

MIT，见 [LICENSE](LICENSE)。
