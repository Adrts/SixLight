# SixLight（六灯）· IPv6 连通指示器

**设计规格 v1.1** ｜ 2026-12-26 ｜ 目标平台：Windows 10/11

> 一句话：双击运行，托盘上的一个灯告诉你现在 IPv6 能不能上外网；右键退出。

---

## 0. 文档说明

### 0.1 目的

这份规格足够详细，任何人（或任何模型）照着实现，都会得到**使用与交互体验基本一致**的产品。它不追求代码完全一样，只锁定影响体验的行为。

### 0.2 必须一致 vs 可以自由实现

**必须一致（体验关键）：**

1. 只有托盘图标：没有窗口、通知、设置页、历史、诊断、悬浮点。
2. 三种状态与对应文案：绿「IPv6 可上外网」、红「IPv6 不可上外网」、灰「IPv6 正在检测…」。
3. 右键菜单只有「立即检测」和「退出」两项（中间一条分隔线）。
4. 检测间隔 30 秒；单目标超时 2 秒；整轮预算 3 秒；连续 2 次失败才变红。
5. 任一目标 TCP 握手成功即为「通」。
6. 不写注册表、不产生任何文件、不管开机自启、不做单实例。
7. 普通用户权限；不监听端口；不弹防火墙。

**可以自由实现：**

- 圆点边缘的抗锯齿方式（不改变圆点尺寸与配色）。
- 代码结构、crate 选择、线程的具体写法（只要 UI 永不阻塞）。
- 内部实现细节，但**运行时不得多出任何可见功能**。

### 0.3 目标平台

- Windows 10 / 11，x64。
- 普通用户权限（`asInvoker`），不需要管理员。
- macOS / Linux 不在本规格范围内。

---

## 1. 产品定义

### 1.1 名称

**SixLight（六灯）**，副标题「IPv6 连通指示器」。

可执行文件：`sixlight.exe`。
开源（许可证待定）。

### 1.2 一句话

托盘里的 IPv6 信号灯：**绿色可上外网，红色不可，灰色检测中。**

### 1.3 解决的痛点

国内高校校园网的 IPv6 通常免计费、免限速，但可用性很不稳定：有时没有地址，有时有地址却出不去，有时 DNS 坏掉。用户不需要知道原因，只需要一个即时答案：

> **现在到底能不能走 IPv6？**

现有方式都不够直接：

| 方式 | 问题 |
| --- | --- |
| 任务栏网络图标 | 通常只反映 IPv4 |
| 设置 → 网络属性 | 要点开很多层，不能持续看 |
| `ipconfig` / `ping -6` | 命令行，每次手动 |
| test-ipv6.com | 要开浏览器，一次性 |
| 路由器后台 | 与终端实际状态可能完全不同 |

### 1.4 用户故事

1. 开机双击 `sixlight.exe`，3 秒内看到绿色或红色。
2. 下载大文件前瞄一眼：绿色就走 IPv6。
3. 网络恢复后，30 秒内自动变绿，不需要任何操作。
4. 不想用了，右键 → 退出，不留任何东西。

### 1.5 非目标（强制）

实现时**不得**增加：

- 设置窗口、配置界面、托盘弹出面板。
- 系统通知、气泡提示、声音。
- 历史记录、图表、诊断详情、日志。
- 开机自启、注册表操作、计划任务、服务。
- 配置文件、缓存、数据库、安装程序。
- 多网卡 / 网关 / DNS 详情展示。
- 测速、流量统计、CLI、更新器、遥测、账号。
- 桌面悬浮点 / 水印。
- 单实例检查。
- 多语言（本版本只做简体中文）。

---

## 2. 用户可见行为（UX 规格）

### 2.1 状态

只有三种显示状态：

| 状态 | 图标 | 提示文案（tooltip） | 含义 |
| --- | --- | --- | --- |
| 通 | 绿色圆点 | `IPv6 可上外网` | 至少一个目标 TCP 握手成功 |
| 不通 | 红色圆点 | `IPv6 不可上外网` | 本轮所有目标失败 |
| 检测中 | 灰色圆点 | `IPv6 正在检测…` | 启动后首次检测、手动检测期间 |

- 提示文案只有一行，**不带时间戳**。
- 不使用动画、闪烁或声音。

### 2.2 托盘图标

- 主图 32×32 RGBA，透明背景，由 Shell 缩放到实际尺寸。
- 主体为居中的实心圆点，直径 28px（圆心 `(16,16)`、半径 14px），四周留 2px 透明边距。
- 圆点仅填充状态色，无描边、无数字或其他内部图案；边缘抗锯齿仅改变透明度，RGB 保持对应状态色。
- 圆点中心与画布中心重合，32→16 缩放后仍居中。

**颜色（必须一致）：**

| 状态 | 填充色 |
| --- | --- |
| 通 | `#16A34A` |
| 不通 | `#DC2626` |
| 检测中 | `#6B7280` |

### 2.3 托盘菜单

右键（或菜单键）弹出原生菜单，内容**只有**：

```
立即检测
────────
退出
```

- 「立即检测」：触发一次手动检测。
- 「退出」：结束进程，托盘图标消失。
- 没有勾选项、没有子菜单、没有「关于」。

### 2.4 交互

| 操作 | 行为 |
| --- | --- |
| 悬停图标 | 显示 tooltip |
| 左键单击 | 等同「立即检测」 |
| 右键单击 | 打开菜单 |
| 双击 | 视为两次左键；正在检测时第二次被忽略 |
| 中键 / 滚轮 | 无反应 |
| 第二次启动 exe | 出现第二个托盘图标，两个实例互不影响 |

### 2.5 手动检测的反馈

- 如果当前**空闲**：
  1. 图标立即变灰，tooltip 变为 `IPv6 正在检测…`；
  2. 发起一轮检测；
  3. 结果到达后（≤3 秒，极端 DNS 卡住除外）变为绿或红。
- 如果当前**正在检测**：忽略这次点击，不改变图标。

### 2.6 自动检测的反馈

- 不闪灰：图标保持上一次的状态，直到新结果出来再更新。
- 每 30 秒一次。

### 2.7 启动与退出

启动：

1. 双击 exe，不出现任何窗口。
2. 托盘立即出现灰色图标，tooltip 为 `IPv6 正在检测…`。
3. 工作线程立即开始第一轮检测，3 秒内给出首个结果。

退出：

- 只有「退出」菜单一种方式（或任务管理器结束进程）。
- 图标随进程结束消失。

### 2.8 重复启动

不做单实例。第二次启动会出现第二个托盘图标；用户退出其中一个即可。这是刻意的取舍：避免任何额外的系统对象与代码。

---

## 3. 连通性判定

### 3.1 「通」的定义

> 对任一目标地址完成 TCP 三次握手，即视为「IPv6 可上外网」。

- **不用 ICMP / ping**：很多网络屏蔽 ICMP，会误报。
- **不发 HTTP 请求**：握手成功就关闭，零应用层流量。
- **只测 IPv6**：所有目标都是 IPv6 字面地址，不做 DNS 查询，也不会回退到 IPv4。
- 没有 IPv6 地址或连接超时，都算「不通」。

### 3.2 探测目标

全部使用**国内 IPv6 字面地址**，不写域名，也不做 DNS 查询：

| 目标 | 端口 | 服务 | 实测（2026-12-24，CERNET 校园网，两轮） |
| --- | --- | --- | --- |
| `[2400:3200::1]` | 53 | AliDNS 公共 DNS | 5–19 ms，稳定 |
| `[2400:3200:baba::1]` | 53 | AliDNS DoH | 6 ms，稳定 |
| `[2402:f000:1:400::2]` | 443 | 清华 TUNA 镜像 | 5–6 ms，稳定 |

**为什么这样选：**

- 只写地址，不写网址：不依赖 DNS，本机 DNS 坏掉也能判断 IPv6 出口是否可用。
- 端口有 53 也有 443：某一类端口被网络策略拦截时，不至于全灭。
- 不用 `[240c::6666]`（114DNS）：两轮结果不一致（一轮通、一轮超时）。
- 不用 `[2402:4e00::]`（腾讯 DNS）和 `[2400:da00::6666]`（百度 DNS）：当前网络两轮均超时。
- 不用域名：实测 `ipv6.baidu.com`、`test-ipv6.com` 在当前网络 AAAA 记录为 0；双栈域名不代表一定有 AAAA。
- 任一成功即为通；全部失败才是红。
- 目标只是默认值，换目标改一行常量重新编译，**不提供配置文件**。

### 3.3 每轮检测的步骤

1. 把每个目标解析为 `SocketAddr::V6`（只接受 `SocketAddr` 字面量，不触发 DNS）。
2. 去重；最多保留 4 个地址（`MAX_ADDRS`，同时不超过系统 `FD_SET` 容量上限）。
3. 如果没有任何 IPv6 地址或单目标/整轮超时参数为 0 → 本轮失败。
4. 对所有地址并发发起非阻塞 TCP 连接（Winsock 套接字 + `select`），单目标超时 2 秒。
5. 在整轮预算（最多 3 秒）内等待：
   - 任一连接可写或异常就绪且 `SO_ERROR == 0` → 本轮成功，立即返回；
   - 全部失败、全部单目标超时或整轮预算耗尽 → 本轮失败。
6. 本轮结束（成功、全部失败或预算耗尽）时立即关闭全部套接字，不发送任何数据，也不遗留后台连接线程。

目标都是字面地址，通过 `str::parse::<SocketAddr>()` 解析，不经过 `ToSocketAddrs` / `getaddrinfo`，因此不存在解析器卡住或 DNS 故障干扰的问题。

### 3.4 状态机与防抖

逻辑状态只有 `Unknown`（灰）、`Ok`（绿）、`Fail`（红）。

| 当前逻辑状态 | 本轮结果 | 连续失败次数 | 新逻辑状态 |
| --- | --- | --- | --- |
| Unknown | 成功 | 0 | Ok |
| Unknown | 失败 | 1 | Fail |
| Ok | 成功 | 0 | Ok |
| Ok | 失败 | 1 | **保持 Ok** |
| Ok | 失败 | 2 | Fail |
| Fail | 失败 | ≥3 | Fail |
| Fail | 成功 | 0 | Ok |

规则总结：

- 成功：立即变绿，失败计数清零。
- 失败：计数 +1；只有「初始状态」或「连续 2 次失败」才变红。
- 手动检测期间的灰色只是**显示覆盖**，不改变逻辑状态与失败计数。

### 3.5 时间参数

| 参数 | 值 | 说明 |
| --- | --- | --- |
| `CHECK_INTERVAL_SECS` | 30 | 两轮之间的等待 |
| `PER_TARGET_TIMEOUT_MS` | 2000 | 单个 TCP 连接 |
| `ROUND_BUDGET_MS` | 3000 | 整轮上限 |
| `FAILURES_TO_RED` | 2 | 连续失败阈值 |
| `MAX_ADDRS` | 4 | 每轮最多尝试的地址数 |

从绿到红的最坏时间：约 60 秒（两轮各 30 秒）。
从红到绿的最坏时间：约 33 秒（一轮 30 秒 + 3 秒预算）。

### 3.5.1 边界情况

| 情况 | 表现 |
| --- | --- |
| 完全没有 IPv6 地址 | 连接立即失败 → 红 |
| 有地址但没有默认路由 | 连接失败 → 红 |
| 有地址、出口故障 | 连接超时 → 红 |
| DNS 故障 | 不受影响：只连字面地址，仍按 IPv6 出口判定 |
| 通过 VPN / Teredo 获得 IPv6 | 可能显示绿。本工具只回答「IPv6 能不能用」，不判断是否校园网原生通道 |
| 系统设置了代理 | 探测是直连 socket，不走代理。若直连 IPv6 不通则显示红，即使浏览器通过代理能上网 |
| 睡眠 / 唤醒 | 不做特殊处理；唤醒后最多 30 秒内更新 |
| 切换 Wi-Fi / 拔网线 | 不做网络事件监听；最多 30 秒内更新 |
| 全部目标长期失效 | 显示红；需要改源码更换目标 |

> 不做电源事件与网络事件监听，是为了保持代码最小。代价是最多 30 秒的延迟，可以接受。

---

## 4. 技术实现规格

### 4.1 技术栈

| 项目 | 选择 |
| --- | --- |
| 语言 | Rust（stable） |
| 产物 | 单个 `sixlight.exe`，无运行时依赖 |
| 托盘 / 菜单 | `tray-icon` + `muda` |
| 图标解码 | `png` |
| 并发与消息唤醒 | `crossbeam-channel`（事件/命令队列）+ Win32 自动复位事件 + `MsgWaitForMultipleObjectsEx` |
| 探测与句柄管理 | Winsock 非阻塞套接字 + `select`；标准库 `OwnedSocket` / `OwnedHandle` 负责 RAII |
| 权限 | 普通用户；无管理员、无服务、无驱动、不监听端口 |

### 4.2 依赖清单

不锁定具体版本号，使用当时的稳定版并提交 `Cargo.lock`：

- `tray-icon`
- `muda`
- `png`
- `crossbeam-channel`
- `windows-sys`（仅开启用到的最小 Win32 / WinSock feature，用于调用系统接口）

优先使用标准库和 Win32 / Winsock 系统接口完成其余逻辑；句柄与套接字生命周期、队列等成熟原语不自行重复实现。**不要**引入 tokio、reqwest、serde、日志框架、UI 框架。

### 4.3 模块划分与职责

```
sixlight/
├── Cargo.toml
├── Cargo.lock
├── build.rs             // 构建期通过 winresource 把 app-icon.ico 嵌入 exe 资源
├── assets/
│   ├── app-icon.ico     // exe 应用图标（链节互连，多尺寸，不作托盘状态标）
│   ├── icon-ok-32.png
│   ├── icon-fail-32.png
│   └── icon-unknown-32.png
└── src/
    ├── main.rs      // 常量、托盘/菜单、主线程状态与消息循环
    ├── icons.rs     // 嵌入 PNG 并在启动时一次解码缓存
    ├── probe.rs     // IPv6 字面地址解析 + 非阻塞并发 TCP 探测
    ├── pump.rs      // Windows 消息泵、唤醒事件与超时等待
    └── state.rs     // 防抖状态机
```

| 模块 | 核心职责 | 关键约束 |
| --- | --- | --- |
| `main.rs` | 组装菜单与托盘、持有 `checking` / 状态机 / 下次自动时间、调度检测轮次 | 永不执行网络操作；手动/自动互斥规则集中在这里 |
| `icons.rs` | 启动时一次解码三张嵌入 PNG 并复用 | 校验 RGBA8、32×32、像素长度；返回 `Result` 而非 panic |
| `probe.rs` | 字面 IPv6 解析、并发非阻塞连接与超时判定 | 不触发 DNS；无临时连接线程；严格不超整轮预算 |
| `pump.rs` | 消息分发与限流、退出消息识别、`OwnedHandle` 事件、超时等待 | 防止 `WM_QUIT` 被吞导致死循环；超时字段不溢出 |
| `state.rs` | 三态防抖状态机 | 纯逻辑，不感知 UI、线程或时间 |

### 4.4 线程与消息

稳态只有两个业务线程：**主线程（UI 与消息泵）**和**唯一的检测工作线程**，探测期间不创建临时连接线程。

```
主线程（UI / 消息泵）                                  检测工作线程（常驻）
  │                                                      │
  │ 菜单/左键库回调：投递 UiEvent + SetEvent（主线程内）   │
  │ 收到 ManualCheck 且 checking == false：               │
  │   置 checking=true，手动时立即变灰                     │
  │   ── try_send(())（bounded(1) 命令通道）─────────────►│ 收到一个检查命令
  │                                                      │ 非阻塞 socket + select
  │   阻塞于 MsgWaitForMultipleObjectsEx                  │ 并发 TCP 握手，受超时与预算约束
  │   （等待 Win32 事件、窗口消息或超时）                   │
  │◄── probe_tx 发送 bool 结果 + SetEvent 唤醒 ───────────┤
  │  checking=false，machine.on_result，更新图标/文案      │
  │  next_auto_at = now + 30s                             │
```

- **状态所有权**：`checking`、防抖状态机和下次自动检测时间只由主线程读写，不使用跨线程 `AtomicBool BUSY`。`checking == false` 时命令队列必为空，任何时刻至多一个请求在队列中或执行中。
- **事件回调**：通过 `TrayIconEvent::set_event_handler` 和 `MenuEvent::set_event_handler` 接收事件。回调在主线程执行，只把识别后的 `UiEvent` 放入 crossbeam 队列并 `SetEvent`；不在窗口过程内直接调用 `set_icon` / `set_tooltip`，避免重入。不依赖 `PostThreadMessageW` 携带业务数据，避免消息在菜单模态循环中被取走丢弃。
- **唤醒与定时**：主线程用 `MsgWaitForMultipleObjectsEx` 同时等待自动复位 Win32 事件、窗口输入与超时。空闲超时取距 `next_auto_at` 的剩余时间；检测期间使用 5 秒有限看门狗超时，确保工作线程异常终止（未触发唤醒信号）时主线程也能在有限时间内发现结果通道断开。超时毫秒数向上取整并夹在 `0x7fff_ffff` 以内，避免与 `INFINITE`（`0xFFFFFFFF`）混淆或按有符号整数解释。
- **异常退出**：结果通道 `probe_tx` 的发送端只由工作线程持有。主线程收到 `TryRecvError::Disconnected` 或命令发送失败时返回 `Err`，由 `main` 弹出原生错误对话框并退出进程，不留下无法操作的托盘图标。窗口句柄 `waker` 通过 `Arc<OwnedHandle>` 共享，保证后台持有期间句柄不会提前关闭。
- **消息泵边界**：单批最多分发 64 条窗口消息，避免输入洪峰让内层排空循环无限执行；剩余消息由 `MWMO_INPUTAVAILABLE` 立即唤醒处理。`PeekMessageW` 只返回队列中的投递消息，跨线程/跨进程 `SendMessage` 会直接调用窗口过程而不进入 `PeekMessageW` 返回队列，因此退出保护分两层：① `dispatch_pending` 把 `WM_QUIT`、队列中的 `WM_CLOSE` 和 `wParam != 0` 的 `WM_ENDSESSION` 识别为退出；② 托盘隐藏窗口上挂接 RAII 窗口子类（`TrayWindowGuard`），在窗口过程层拦截 `WM_CLOSE`（不交给默认过程提前销毁窗口，转为退出请求）、`wParam != 0` 的 `WM_ENDSESSION` 和 `WM_DESTROY`，统一投递 `UiEvent::Quit`、唤醒事件并 `PostQuitMessage`；其中窗口仍存活的 `WM_CLOSE` 与 `WM_ENDSESSION` 会先调用 `EndMenu()` 结束可能开着的右键菜单模态循环再投递 `WM_QUIT`（`WM_DESTROY` 不额外向正在销毁的窗口派发菜单消息）。守卫在 `TrayIcon` 之后声明、先析构，移除子类后再由 `TrayIcon::drop` 在窗口仍有效时执行 `NIM_DELETE` 和销毁；若窗口已被外部销毁则跳过重复摘除，由子类上下文 RAII 释放资源。

### 4.5 常量（全部集中在一处，方便修改）

```rust
// ---- 可调参数 ----
const CHECK_INTERVAL_SECS: u64 = 30;   // 检测间隔（秒）
const PER_TARGET_TIMEOUT_MS: u64 = 2000;
const ROUND_BUDGET_MS: u64 = 3000;
const FAILURES_TO_RED: u8 = 2;
const MAX_ADDRS: usize = 4;

const TARGETS: &[&str] = &[
    "[2400:3200::1]:53",
    "[2400:3200:baba::1]:53",
    "[2402:f000:1:400::2]:443",
];

// ---- 文案 ----
const TIP_CHECKING: &str = "IPv6 正在检测…";
const TIP_OK: &str = "IPv6 可上外网";
const TIP_FAIL: &str = "IPv6 不可上外网";
const MENU_RECHECK: &str = "立即检测";
const MENU_QUIT: &str = "退出";
```

改检测间隔只需要改 `CHECK_INTERVAL_SECS` 一处。

### 4.6 构建配置

`Cargo.toml`：

```toml
[profile.release]
opt-level = "z"
lto = true
codegen-units = 1
panic = "abort"
strip = true
```

`main.rs` 顶部：

```rust
#![windows_subsystem = "windows"]
```

- 不请求管理员权限（x64 普通可执行文件默认 `asInvoker` 执行级别，无 UAC 提升请求）。
- `windows-sys` 启用 `Win32_Networking_WinSock` 等最小系统接口 feature；不新增网络或异步运行时依赖。
- release 配置为 `panic = "abort"`：因此图标解码、工作线程创建、通道发送和消息泵系统调用等可预见错误**必须返回 `Result`**，不得依赖 `expect` / `unwrap` / `assert!` 处理外部或系统失败。
- 不注册开机自启；需要的用户在 `shell:startup` 里自行放快捷方式（仅在 README 说明）。
- 无安装程序：复制 exe 即用，删除即卸载。

### 4.7 无持久化约束（验收时用 Process Monitor 检查）

运行期间，应用进程：

- 文件写入：**0 次**（系统自身的 Prefetch、图标缓存等不计）。
- 注册表写入：**0 次**。
- 不创建目录、不读写 `%APPDATA%` / `%LOCALAPPDATA%`。
- 只读取自身 exe 与系统 DLL。

### 4.8 核心接口契约与算法流程

本节只锁定模块间接口、资源所有权和边界行为，不限定具体代码写法；实现时可调整内部结构，但必须保持第 2–3 节的行为与下列不变量。

#### 4.8.1 状态机 `state::Machine`

- 接口：`Machine::new(failures_to_red: u8)`、`on_result(&mut self, ok: bool) -> Status`。
- `Status` 取值：`Unknown`（灰）、`Ok`（绿）、`Fail`（红）。初始为 `Unknown`、失败计数为 0。
- 迁移规则严格按 3.4 表执行；失败计数使用饱和加法（不因长时间连续失败溢出回绕），成功立即清零。`failures_to_red` 传入 0 时按 1 处理，避免出现“0 次失败也变红”的歧义。
- `main` 构造时传入 `FAILURES_TO_RED = 2`；手动变灰只是主线程的显示覆盖，不调用 `on_result`。

#### 4.8.2 图标 `icons`

- 接口：`icons::load() -> Result<Icons, Box<dyn Error>>`，返回含 `ok` / `fail` / `unknown` 三个 `tray_icon::Icon` 的集合。
- 在创建托盘前一次性解码三张 `include_bytes!` 嵌入 PNG；校验颜色类型为 RGBA8、位深 8、尺寸 32×32、像素字节数为 `32 × 32 × 4`。
- 任一步失败返回 `Err`（由 `main` 走 `show_fatal_error` 原生对话框后退出），不 panic；运行期通过克隆 `Icon`（内部引用计数持有 HICON）切换图标，不重复解码 PNG。
- `tray.set_icon` / `set_tooltip` 的瞬时失败（例如 Shell 重启期间）可忽略并等待下次状态更新，不因此终止进程；`tray-icon` 内部负责在 `TaskbarCreated` 后用当前保存的图标与 tooltip 重新注册。

#### 4.8.3 探测 `probe::probe_round`

接口：

```text
probe_round(targets: &[&str], per_target_timeout: Duration,
            round_budget: Duration, max_addrs: usize) -> bool
```

流程与不变量：

```text
记录 round_started = Instant::now()
若 per_target_timeout == 0 或 round_budget == 0 或 Winsock 初始化失败 -> false
用 str::parse::<SocketAddr>() 解析字面量，仅保留 V6；去重
地址上限 = min(max_addrs, FD_SETSIZE)；若地址列表为空 -> false

对每个地址（严格检查整轮剩余预算，不做裸 Instant + Duration 加法）：
    创建非阻塞 IPv6 TCP 套接字并交给 OwnedSocket 持有，立即 connect：
      - 立即成功 -> return true
      - 返回 WouldBlock / InProgress -> 加入待等待集合 (OwnedSocket, 开始时间)
      - 其他立即失败（如无 IPv6 出口）-> 丢弃该套接字继续下一个

循环直到待等待集合为空：
    按 elapsed / saturating_sub 计算整轮剩余预算与单目标剩余超时
    整轮剩余为 0 -> return false；移除单目标超时套接字；若已空 -> return false
    构造 writefds 与 errorfds，调 select（超时取两类剩余预算的最小值）：
      - 返回 0（超时）或被 EINTR 中断 -> 回到循环顶部按实际时间重新计算
      - 其他 select 错误 -> return false
      - 任一就绪套接字 SO_ERROR == 0 -> return true
      - 将已失败套接字移出待等待集合

return false
```

- `OwnedSocket` 在函数任何出口自动 `closesocket`：提前成功返回时其余未完成连接立即中止，不残留后台线程或未关闭套接字。
- `timeval` 秒字段限制在 `i32::MAX` 以内，微秒字段小于 `1_000_000`，非零微小剩余时间至少给 1 微秒以避免忙转；循环始终用实际 `Instant` 差值校验预算，因此向下取整不会导致提前判失败或无限忙循环。
- Winsock 通过 `OnceLock` 在进程内初始化一次，生命周期覆盖整个进程运行期（退出时由操作系统统一回收），避免与仍在执行的工作线程争用清理。

#### 4.8.4 消息泵 `pump` 与主循环 `main`

`pump` 对外承担五项职责：

1. `create_wake_event() -> io::Result<OwnedHandle>`：创建自动复位、非手动复位的 Win32 事件，标准库 RAII 关闭句柄；`wake(&OwnedHandle)` 调用 `SetEvent`。
2. `dispatch_pending() -> bool`：每批最多分发 64 条已排队窗口消息；遇到 `WM_QUIT`、队列中的 `WM_CLOSE` 或 `wParam != 0` 的 `WM_ENDSESSION` 返回 `true`；其余非空 `hwnd` 消息交 `TranslateMessage` / `DispatchMessageW`。
3. `wait(&OwnedHandle, Duration) -> io::Result<()>`：以 `QS_ALLINPUT | MWMO_INPUTAVAILABLE` 调用 `MsgWaitForMultipleObjectsEx`，`WAIT_FAILED` 返回 `Err(io::Error::last_os_error())`，事件触发、消息到达或超时均视为正常唤醒，由外层循环重新检查状态。
4. `find_tray_window()` 与 `TrayWindowGuard`：按当前线程与 `tray-icon` 隐藏窗口类名定位托盘 `HWND`；`TrayWindowGuard` 用 `SetWindowSubclass`（独立于菜单子类 ID）在窗口过程层拦截 `WM_CLOSE`、`wParam != 0` 的 `WM_ENDSESSION` 与 `WM_DESTROY`，其他消息经 `DefSubclassProc` 交还原子类链和原窗口过程，不改写 `tray-icon` 自用的 `GWL_USERDATA`。子类上下文由守卫内 `Box` 持有，必须先移除子类再释放上下文。
5. `enable_per_monitor_v2` 与 `show_fatal_error`：分别声明 Per-Monitor V2 DPI 和用 `MessageBoxW` 显示致命错误。

`run()` 启动顺序：

1. 设置 DPI → `icons::load()?` → 创建菜单（两项加一条分隔线）与托盘（灰图标、`TIP_CHECKING`）。
2. 创建唤醒事件（`Arc<OwnedHandle>`）与三组通道：UI 事件（无界 `UiEvent`）、检查命令（`bounded(1)` 单元消息）、探测结果（无界 `bool`）；随后立即定位托盘隐藏窗口并挂接 `TrayWindowGuard`（声明在 `tray` 之后，退出作用域时先移除子类再析构 `TrayIcon`），任一失败走启动错误弹框退出。
3. 用 `thread::Builder::spawn`（错误用 `?` 传播）启动唯一工作线程：循环阻塞接收一个命令 → 调 `probe_round` → `probe_tx.send(ok)`（失败则退出）→ `SetEvent` 唤醒。`probe_tx` 仅由工作线程持有。
4. 注册 `MenuEvent` 和 `TrayIconEvent` 回调：菜单只把「立即检测」「退出」映射为 `UiEvent::ManualCheck` / `UiEvent::Quit`，托盘只把左键抬起映射为 `UiEvent::ManualCheck`；投递成功才 `SetEvent`，其他事件忽略。

`start_check(manual)` 契约：

- `checking == true`：立即返回，不改图标、不发命令。
- `checking == false`：先 `check_tx.try_send(())`（失败返回 `Err`），再置 `checking = true`；`manual == true` 时立即显示灰图标与检测中文案，`manual == false`（自动检测）保持上一次图标。

主循环流程：

```text
loop:
    若 dispatch_pending() 返回 true -> break
    排空 ui_rx：
        Quit -> break
        ManualCheck -> start_check(manual = true)
    循环 try_recv probe_rx：
        Ok(ok) 且 checking == true -> checking=false，machine.on_result(ok)，更新图标/tooltip，
                                     next_auto_at = now.checked_add(30s)（失败回退为 now）
        Empty -> 退出本内层循环
        Disconnected -> return Err("检测线程异常退出")
    若 checking == false 且 now >= next_auto_at -> start_check(manual = false)
    wait(waker, timeout = checking ? 5s : next_auto_at - now)，若返回 Err -> 向上传播
正常 break 后返回 Ok(()) -> 栈上 TrayIcon 先析构移除图标，进程正常结束
```

> 上述契约与代码中的常量保持一致；具体第三方 crate API 以 `Cargo.lock` 锁定版本为准。产品体验验收仍以第 2、3、6 节为准。

---

## 5. 视觉资产规格

### 5.1 32×32 主图

- 圆点外接框：`x=2, y=2, w=28, h=28`；圆心 `(16,16)`，半径 `14`。
- 圆内仅使用状态色填充，无描边、白色字形或其他内部图案；圆外及四角透明。
- 圆点与画布同心，缩放到 16×16 时为居中的 14px 直径圆点。

### 5.2 三张资源

| 文件 | 填充色 |
| --- | --- |
| `icon-ok-32.png` | `#16A34A` |
| `icon-fail-32.png` | `#DC2626` |
| `icon-unknown-32.png` | `#6B7280` |

要求：PNG，RGBA8，32×32，透明背景，无描边或内部图案。

### 5.3 可读性

- 三种圆点颜色在浅色和深色任务栏上都能与背景区分。
- 状态主要通过绿、红、灰颜色区分；对颜色不敏感或难以辨色时，可悬停通过 tooltip 获取文字说明。

### 5.4 exe 应用图标（与托盘状态标分离）

- 文件为 `assets/app-icon.ico`：09「链节互连」双色标（深墨 `#0F172A` + 信号蓝 `#2563EB`，透明底），含 16 / 20 / 24 / 32 / 40 / 48 / 64px（32 位 BGRA 帧）与 128 / 256px（PNG 帧）。
- `build.rs` 通过 `[build-dependencies]` 中的 `winresource`（仅构建期依赖，不链接进程序）把图标与版本信息嵌入 `sixlight.exe`（图标组资源 ID 为 `1`；版本信息自动取自 `Cargo.toml` 包版本；GNU 工具链使用 `windres`，MSVC 工具链使用 Windows SDK `rc.exe`）；`build.rs` 显式声明 `cargo:rerun-if-changed=assets/app-icon.ico` 以保证图标替换后自动重嵌。运行时不读取外部文件、不产生任何文件。
- 仅用于 Windows 资源管理器与 exe 文件图标；托盘运行时图标仍严格遵循 2.2 与 5.1–5.3 的纯色圆点规格，`assets/icon-*-32.png` 不变。

---

## 6. 资源预算与测试

### 6.1 资源预算

| 指标 | 目标 |
| --- | --- |
| 空闲内存（RSS） | ≤ 10 MB |
| 空闲 CPU | 0%（每 30 秒一次 TCP 探测） |
| 可执行文件 | ≤ 5 MB |
| 冷启动到首个结果 | ≤ 3 秒 |
| 24 小时内存增长 | < 1 MB |
| 每日 CPU 时间 | < 10 秒 |
| 磁盘写入 | 0 字节 |
| 注册表写入 | 0 条 |

> **实测基线说明（2026-12-26，Windows x64 release）**：当前稳态工作集 RSS 约 **15.56 MB**（改造前多线程/多线程路由版约 16.36 MB），高于上表 10 MB 的目标值；主要占用来自托盘、原生菜单、GDI 等系统 DLL 的共享页，并非连接线程或 PNG 重复解码造成。同环境实测 3 秒空闲 CPU 增量为 0 ms，可执行文件约 **0.49 MB**。10 MB 目标在下表中保留为未达成验收项；若将其设为硬门槛，需评估去除托盘/菜单 crate、直接封装原生 Win32 `Shell_NotifyIconW` + `TrackPopupMenu` 的取舍。

### 6.2 测试矩阵

| 编号 | 场景 | 操作 | 期望 |
| --- | --- | --- | --- |
| T1 | 正常 IPv6 | 默认网络 | 3 秒内绿色，tooltip 正确 |
| T2 | 无 IPv6 | 网卡禁用 IPv6 / IPv4-only 网络 | 首次结果即红（不经过绿） |
| T3 | 有地址无出口 | 测试构建指向不可达地址，或防火墙阻断出站 | 连续 2 轮失败后红（≤60s） |
| T4 | DNS 故障 | 设置无效 DNS | 不受影响，仍为绿（不解析域名） |
| T5 | 防抖 | 单轮失败后恢复 | 保持绿，不闪红 |
| T6 | 手动检测 | 左键 | 立即变灰，≤3s 出结果 |
| T7 | 忙碌时点击 | 连续快速左键 | 第二次被忽略且不改变当前图标，不堆积线程，不崩溃 |
| T8 | 菜单 | 右键 | 仅「立即检测」「退出」 |
| T9 | 退出 | 菜单退出 | 进程结束，图标消失 |
| T10 | 重复启动 | 运行两次 exe | 两个图标，互不影响 |
| T11 | 无持久化 | Process Monitor 过滤进程名 | 无文件写入、无注册表写入 |
| T12 | 权限与端口 | 普通用户运行；`netstat -ano` | 无监听端口，无防火墙弹窗 |
| T13 | DPI | 100% / 125% / 150% / 200% | 图标清晰可辨 |
| T14 | 深浅任务栏 | 切换 Windows 主题 | 图标均可见 |
| T15 | 长稳 | 连续运行 24 小时 | 内存增长 <1MB，CPU 达标 |
| T16 | 睡眠唤醒 | 睡眠 1 分钟后唤醒 | 30 秒内更新状态 |

自动化单元测试（`cargo test --all-targets`）应覆盖：状态迁移表与计数饱和、零阈值边界、超时毫秒向上取整与最大值截断、`timeval` 极值、字面 IPv6 解析/去重/数量上限（含 `max_addrs=0` 和超过 `FD_SETSIZE`）、本地 IPv6 回环连接成功与关闭端口失败返回、超大预算 `Duration::MAX` 不溢出、损坏或非 RGBA8 图标拒绝解码、唤醒事件触发与复位，`WM_QUIT` 被消费并报告退出，以及在真实 `HWND` 上分别验证投递式（`PostMessage`）与跨线程发送式（`SendMessageTimeout`）的 `WM_CLOSE`、`wParam != 0` 与 `wParam == 0` 的 `WM_ENDSESSION`、真实 `DestroyWindow` 触发的 `WM_DESTROY`、守卫析构后子类已移除。GUI 与系统交互项仍按 T1–T16 在真实 Windows 桌面验收。

### 6.3 验收清单

- [ ] 全程无需管理员权限。
- [ ] 不监听端口；不弹防火墙。
- [ ] 无窗口、无通知、无设置界面。
- [ ] 菜单只有两项。
- [ ] tooltip 三句文案与规格完全一致。
- [ ] 30 / 2 / 3 秒参数与常量一致。
- [ ] 连续 2 次失败才变红，成功立即变绿。
- [ ] 运行 24 小时无文件、无注册表写入。
- [ ] 内存 ≤10MB，exe ≤5MB。

---

## 7. 风险

| 风险 | 对策 |
| --- | --- |
| 测试站点不可达导致误报 | 同时探测 2–3 个目标 |
| 网络抖动导致红绿闪烁 | 连续 2 次失败才变红 |
| 托盘图标被折叠进溢出区 | README 提示用户拖到可见区（Windows 会记住） |
| 用户想要开机自启 | README 说明：快捷方式放进 `shell:startup` |
| 重复启动出现两个图标 | 已知取舍；退出一个即可 |
| 用户以为绿色等于「学校不计费」 | README 明确：只代表连通性 |
| 杀软误报 | 无监听端口、无持久化、开源可审计 |

---

## 8. 决策记录

| 项目 | 决定 |
| --- | --- |
| 名称 | SixLight（六灯） |
| 显示位置 | 托盘图标 |
| 检测间隔 | 30 秒，编译期常量 `CHECK_INTERVAL_SECS` |
| 开机自启 | 不处理，用户自行使用启动文件夹 |
| 注册表 / 文件 | 不写、不产生 |
| 单实例 | 不做 |
| 开源 | 是，许可证待定（候选：MIT、Apache-2.0 或双许可） |
