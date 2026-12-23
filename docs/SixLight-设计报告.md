# SixLight（六灯）· IPv6 连通指示器

**实现级设计规格 v1.0** ｜ 2026-12-24 ｜ 目标平台：Windows 10/11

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

- 图标字形的细微差别、抗锯齿方式。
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
| 通 | 绿底白「6」 | `IPv6 可上外网` | 至少一个目标 TCP 握手成功 |
| 不通 | 红底白「6」 | `IPv6 不可上外网` | 本轮所有目标失败 |
| 检测中 | 灰底白「6」 | `IPv6 正在检测…` | 启动后首次检测、手动检测期间 |

- 提示文案只有一行，**不带时间戳**。
- 不使用动画、闪烁或声音。

### 2.2 托盘图标

- 主图 32×32 RGBA，透明背景，由 Shell 缩放到实际尺寸。
- 主体为 28×28 的圆角方块（圆角半径 6），四周留 2px 透明边距。
- 圆角方块填充状态色；中心是白色数字「6」。
- 所有几何使用偶数坐标，保证在 100% DPI 下 32→16 是精确 2:1 缩放。
- 参考位图（6×8，白色，放大 1 倍用于 16px、2 倍用于 32px）：

```
011110
100000
100000
111110
100010
100010
100010
011110
```

> 字形允许 1px 级别差异，但必须是清晰可辨的粗体「6」，不能换成文字标签或其他图案。

**颜色（必须一致）：**

| 状态 | 填充色 |
| --- | --- |
| 通 | `#16A34A` |
| 不通 | `#DC2626` |
| 检测中 | `#6B7280` |

数字「6」为 `#FFFFFF`。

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

1. 把每个目标解析为 `SocketAddr::V6`（字面地址，不触发 DNS）。
2. 去重；最多保留 4 个地址（`MAX_ADDRS`）。
3. 如果没有任何 IPv6 地址 → 本轮失败。
4. 每个地址启动一次 `TcpStream::connect_timeout`，超时 2 秒。
5. 最多等待 3 秒：
   - 任一返回成功 → 本轮成功，立即返回；
   - 全部失败或预算耗尽 → 本轮失败。
6. 成功或超时的连接随线程结束而关闭，不发送任何数据。

目标都是字面地址，不经过 `getaddrinfo`，因此不存在解析器卡住的问题。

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
| 线程间通信 | `crossbeam-channel`（与 tray-icon 的事件通道一致） |
| 权限 | 普通用户；无管理员、无服务、无驱动、不监听端口 |

### 4.2 依赖清单

不锁定具体版本号，使用当时的稳定版并提交 `Cargo.lock`：

- `tray-icon`
- `muda`
- `png`
- `crossbeam-channel`

全部用标准库完成其余逻辑。**不要**引入 tokio、reqwest、serde、日志框架、UI 框架。

### 4.3 模块划分

```
sixlight/
├── Cargo.toml
├── Cargo.lock
├── assets/
│   ├── icon-ok-32.png
│   ├── icon-fail-32.png
│   └── icon-unknown-32.png
└── src/
    ├── main.rs      // 常量、托盘、菜单、事件循环
    ├── icons.rs     // 嵌入并解码 PNG
    ├── probe.rs     // 字面地址解析 + TCP 竞速
    └── state.rs     // 防抖状态机
```

- `main.rs`：约 150 行。
- `probe.rs`：约 70 行。
- `state.rs`：约 40 行。
- `icons.rs`：约 30 行。

### 4.4 线程与消息

```
主线程                         工作线程                 短命连接线程
  │                               │                          │
  │ 托盘/菜单事件                  │                          │
  ├──────────────────────────────►│ 收到手动检测请求          │
  │                               ├── 解析字面地址 ──────────►│
  │                               ├── 每个地址一个 connect ──►│
  │                               │◄── 成功/失败/超时 ────────┤
  │◄── 状态结果 (channel) ─────────┤                          │
  │ 更新图标 + tooltip             │                          │
  │                               ├── 等待 30s 或手动请求     │
```

- 主线程：`crossbeam_channel::select!` 同时等待菜单事件、托盘事件、探测结果，以及可选的定时逻辑；**永远不做网络操作**。
- 工作线程：串行执行检测轮次；两轮之间用 `recv_timeout(30s)` 等待，可被手动检测立即唤醒。
- 连接线程：每轮最多 4 个，2 秒内必然结束。
- 一个 `AtomicBool BUSY` 标记是否正在检测，用于忽略检测期间的手动请求。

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

- 使用 `asInvoker` 清单（不请求管理员权限）。
- 不注册开机自启；需要的用户在 `shell:startup` 里自行放快捷方式（仅在 README 说明）。
- 无安装程序：复制 exe 即用，删除即卸载。

### 4.7 无持久化约束（验收时用 Process Monitor 检查）

运行期间，应用进程：

- 文件写入：**0 次**（系统自身的 Prefetch、图标缓存等不计）。
- 注册表写入：**0 次**。
- 不创建目录、不读写 `%APPDATA%` / `%LOCALAPPDATA%`。
- 只读取自身 exe 与系统 DLL。

### 4.8 参考实现

**状态机 `state.rs`：**

```rust
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Status { Unknown, Ok, Fail }

pub struct Machine {
    logical: Status,
    failures: u8,
}

impl Machine {
    pub fn new() -> Self {
        Self { logical: Status::Unknown, failures: 0 }
    }

    pub fn on_result(&mut self, ok: bool) -> Status {
        if ok {
            self.failures = 0;
            self.logical = Status::Ok;
        } else {
            self.failures = self.failures.saturating_add(1);
            if self.logical == Status::Unknown || self.failures >= 2 {
                self.logical = Status::Fail;
            }
        }
        self.logical
    }
}
```

**探测 `probe.rs`：**

```rust
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

const PER_TARGET_TIMEOUT: Duration = Duration::from_secs(2);
const ROUND_BUDGET: Duration = Duration::from_secs(3);
const MAX_ADDRS: usize = 4;

pub fn probe_round(targets: &[&str]) -> bool {
    let addrs = collect_v6(targets);
    if addrs.is_empty() {
        return false;
    }

    let (tx, rx) = mpsc::channel::<bool>();
    for addr in addrs {
        let tx = tx.clone();
        thread::spawn(move || {
            let ok = TcpStream::connect_timeout(&addr, PER_TARGET_TIMEOUT).is_ok();
            let _ = tx.send(ok);
        });
    }
    drop(tx);

    let deadline = Instant::now() + ROUND_BUDGET;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return false;
        }
        match rx.recv_timeout(left) {
            Ok(true) => return true,
            Ok(false) => continue,
            Err(_) => return false,
        }
    }
}

fn collect_v6(targets: &[&str]) -> Vec<SocketAddr> {
    let mut out = Vec::new();
    for t in targets {
        if let Ok(iter) = t.to_socket_addrs() {
            for a in iter {
                if a.is_ipv6() && !out.contains(&a) {
                    out.push(a);
                    if out.len() == MAX_ADDRS {
                        return out;
                    }
                }
            }
        }
    }
    out
}
```

**主循环 `main.rs`（骨架）：**

```rust
#![windows_subsystem = "windows"]

mod icons;
mod probe;
mod state;

use crossbeam_channel::{select, unbounded, RecvTimeoutError};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, TrayIconBuilder, TrayIconEvent};
use state::Status;

static BUSY: AtomicBool = AtomicBool::new(false);

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let menu = Menu::new();
    let recheck = MenuItem::new("立即检测", true, None);
    let quit = MenuItem::new("退出", true, None);
    menu.append_items(&[&recheck, &PredefinedMenuItem::separator(), &quit])?;

    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .with_tooltip("IPv6 正在检测…")
        .with_icon(icons::unknown())
        .build()?;

    let (status_tx, status_rx) = unbounded();
    let (check_tx, check_rx) = unbounded::<()>();

    thread::spawn(move || {
        let mut machine = state::Machine::new();
        loop {
            BUSY.store(true, Ordering::Relaxed);
            let ok = probe::probe_round(&[
                "[2400:3200::1]:53",
                "[2400:3200:baba::1]:53",
                "[2402:f000:1:400::2]:443",
            ]);
            BUSY.store(false, Ordering::Relaxed);

            let status = machine.on_result(ok);
            let _ = status_tx.send(status);

            match check_rx.recv_timeout(Duration::from_secs(30)) {
                Ok(()) | Err(RecvTimeoutError::Timeout) => continue,
                Err(_) => break,
            }
        }
    });

    loop {
        select! {
            recv(status_rx) -> s => {
                if let Ok(status) = s {
                    let (icon, tip) = match status {
                        Status::Ok => (icons::ok(), "IPv6 可上外网"),
                        Status::Fail => (icons::fail(), "IPv6 不可上外网"),
                        Status::Unknown => (icons::unknown(), "IPv6 正在检测…"),
                    };
                    let _ = tray.set_icon(Some(icon));
                    let _ = tray.set_tooltip(Some(tip));
                }
            }
            recv(MenuEvent::receiver()) -> e => {
                if let Ok(e) = e {
                    if e.id == *recheck.id() {
                        request_check(&tray, &check_tx);
                    } else if e.id == *quit.id() {
                        break;
                    }
                }
            }
            recv(TrayIconEvent::receiver()) -> e => {
                if let Ok(TrayIconEvent::Click { button: MouseButton::Left, .. }) = e {
                    request_check(&tray, &check_tx);
                }
            }
        }
    }
    Ok(())
}

fn request_check(tray: &tray_icon::TrayIcon, tx: &crossbeam_channel::Sender<()>) {
    if BUSY.load(Ordering::Relaxed) {
        return;
    }
    let _ = tray.set_icon(Some(icons::unknown()));
    let _ = tray.set_tooltip(Some("IPv6 正在检测…"));
    let _ = tx.send(());
}
```

> 以上代码是行为参考；具体 API 以 `Cargo.lock` 锁定的 crate 版本为准，保持第 2–3 节的行为不变即可。

---

## 5. 视觉资产规格

### 5.1 32×32 主图

```
(0,0) ────────────────────────────── (31,31)
       ┌──────────────────────┐
       │  2px 透明边距         │
       │  ┌────────────────┐  │
       │  │ 28×28 圆角方块  │  │  ← 状态色, 圆角 6
       │  │                │  │
       │  │      6         │  │  ← 白色 6×8 位图 ×2
       │  │                │  │
       │  └────────────────┘  │
       └──────────────────────┘
```

- 方块：`x=2, y=2, w=28, h=28, r=6`。
- 「6」：6×8 位图放大 2 倍（12×16），位于 `x=10, y=8`（水平居中 `(32-12)/2`，垂直居中 `(32-16)/2`）。
- 所有坐标均为偶数 → 16px 下精确减半：方块 14×14、圆角 3、字形 6×8 位于 `(5,4)`。

### 5.2 三张资源

| 文件 | 填充色 |
| --- | --- |
| `icon-ok-32.png` | `#16A34A` |
| `icon-fail-32.png` | `#DC2626` |
| `icon-unknown-32.png` | `#6B7280` |

要求：PNG，RGBA8，32×32，透明背景，白色字形。

### 5.3 可读性

- 三种底色在浅色和深色任务栏上都能与背景区分。
- 白色「6」与三种底色的对比度均 ≥ 3:1（图形元素标准）。
- 不依赖颜色区分状态时，tooltip 提供文字兜底。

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

### 6.2 测试矩阵

| 编号 | 场景 | 操作 | 期望 |
| --- | --- | --- | --- |
| T1 | 正常 IPv6 | 默认网络 | 3 秒内绿色，tooltip 正确 |
| T2 | 无 IPv6 | 网卡禁用 IPv6 / IPv4-only 网络 | 首次结果即红（不经过绿） |
| T3 | 有地址无出口 | 测试构建指向不可达地址，或防火墙阻断出站 | 连续 2 轮失败后红（≤60s） |
| T4 | DNS 故障 | 设置无效 DNS | 不受影响，仍为绿（不解析域名） |
| T5 | 防抖 | 单轮失败后恢复 | 保持绿，不闪红 |
| T6 | 手动检测 | 左键 | 立即变灰，≤3s 出结果 |
| T7 | 忙碌时点击 | 连续快速左键 | 第二次被忽略，不崩溃 |
| T8 | 菜单 | 右键 | 仅「立即检测」「退出」 |
| T9 | 退出 | 菜单退出 | 进程结束，图标消失 |
| T10 | 重复启动 | 运行两次 exe | 两个图标，互不影响 |
| T11 | 无持久化 | Process Monitor 过滤进程名 | 无文件写入、无注册表写入 |
| T12 | 权限与端口 | 普通用户运行；`netstat -ano` | 无监听端口，无防火墙弹窗 |
| T13 | DPI | 100% / 125% / 150% / 200% | 图标清晰可辨 |
| T14 | 深浅任务栏 | 切换 Windows 主题 | 图标均可见 |
| T15 | 长稳 | 连续运行 24 小时 | 内存增长 <1MB，CPU 达标 |
| T16 | 睡眠唤醒 | 睡眠 1 分钟后唤醒 | 30 秒内更新状态 |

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
