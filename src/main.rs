#![windows_subsystem = "windows"]

mod icons;
mod probe;
mod pump;
mod state;

use crossbeam_channel::{Sender, TryRecvError, bounded, unbounded};
use icons::Icons;
use state::Status;
use std::error::Error;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

// ---- 可调参数 ----
const CHECK_INTERVAL_SECS: u64 = 30; // 检测间隔（秒）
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

// 正常情况下探测线程完成会立即唤醒主线程；有限超时用于兜底发现工作线程异常退出。
const WORKER_WATCHDOG: Duration = Duration::from_secs(5);

enum UiEvent {
    ManualCheck,
    Quit,
}

fn main() {
    if let Err(err) = run() {
        pump::show_fatal_error(&format!("SixLight 发生错误：\n{err}"));
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    pump::enable_per_monitor_v2();

    // 先解码资源再创建托盘，坏资源通过启动错误对话框报告，而不是 panic 中止进程。
    let icons = icons::load()?;

    let menu = Menu::new();
    let recheck = MenuItem::new(MENU_RECHECK, true, None);
    let quit = MenuItem::new(MENU_QUIT, true, None);
    menu.append_items(&[&recheck, &PredefinedMenuItem::separator(), &quit])?;

    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .with_tooltip(TIP_CHECKING)
        .with_icon(icons.unknown.clone())
        .build()?;

    let waker = Arc::new(pump::create_wake_event()?);
    let (ui_tx, ui_rx) = unbounded::<UiEvent>();
    let (check_tx, check_rx) = bounded::<()>(1);
    let (probe_tx, probe_rx) = unbounded::<bool>();

    // 在窗口过程层截获 SendMessage 形式的关闭/会话结束消息及窗口销毁，防止窗口没了进程仍常驻。
    // 必须在 tray 之后声明：Rust 逆序析构局部变量，确保先移除子类，再由 tray 正常清理图标并销毁窗口。
    let tray_hwnd = pump::find_tray_window()?;
    let quit_tx = ui_tx.clone();
    let quit_waker = Arc::clone(&waker);
    let _window_guard = pump::TrayWindowGuard::attach(tray_hwnd, move || {
        let _ = quit_tx.send(UiEvent::Quit);
        pump::wake(&quit_waker);
    })?;

    // 唯一的检测线程按命令串行执行；发送端只由检测线程持有，断开即代表检测线程退出。
    let worker_waker = Arc::clone(&waker);
    let _worker = thread::Builder::new()
        .name("sixlight-probe".into())
        .spawn(move || {
            while check_rx.recv().is_ok() {
                let ok = probe::probe_round(
                    TARGETS,
                    Duration::from_millis(PER_TARGET_TIMEOUT_MS),
                    Duration::from_millis(ROUND_BUDGET_MS),
                    MAX_ADDRS,
                );
                if probe_tx.send(ok).is_err() {
                    break;
                }
                pump::wake(&worker_waker);
            }
        })?;

    // 库回调在主线程执行；这里只投递轻量消息并唤醒 Win32 事件，不直接改 UI，避免窗口过程重入。
    let recheck_id = recheck.id().clone();
    let quit_id = quit.id().clone();
    let menu_tx = ui_tx.clone();
    let menu_waker = Arc::clone(&waker);
    let menu_handler: Arc<dyn Fn(MenuEvent) + Send + Sync> = Arc::new(move |event: MenuEvent| {
        let next = if event.id == recheck_id {
            UiEvent::ManualCheck
        } else if event.id == quit_id {
            UiEvent::Quit
        } else {
            return;
        };
        if menu_tx.send(next).is_ok() {
            pump::wake(&menu_waker);
        }
    });
    let _ = MenuEvent::set_event_handler(Some(menu_handler));

    TrayIconEvent::set_event_handler(Some({
        let tray_tx = ui_tx;
        let tray_waker = Arc::clone(&waker);
        move |event: TrayIconEvent| {
            if matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) && tray_tx.send(UiEvent::ManualCheck).is_ok()
            {
                pump::wake(&tray_waker);
            }
        }
    }));

    // 主线程独占 checking、状态机和下次自动检测时间，不需要跨线程 BUSY 标志。
    // checking 为 false 时 check_tx 队列必为空，因此每轮至多一个在途请求，不会被重复触发。
    let mut machine = state::Machine::new(FAILURES_TO_RED);
    let mut checking = false;
    let mut next_auto_at = Instant::now();

    'main: loop {
        if pump::dispatch_pending() {
            break;
        }

        for event in ui_rx.try_iter() {
            match event {
                UiEvent::Quit => break 'main,
                UiEvent::ManualCheck => {
                    start_check(&tray, &icons, &check_tx, &mut checking, true)?;
                }
            }
        }

        loop {
            match probe_rx.try_recv() {
                Ok(ok) => {
                    if checking {
                        checking = false;
                        let status = machine.on_result(ok);
                        show_status(&tray, &icons, status);
                        let now = Instant::now();
                        next_auto_at = now
                            .checked_add(Duration::from_secs(CHECK_INTERVAL_SECS))
                            .unwrap_or(now);
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return Err("检测线程异常退出".into()),
            }
        }

        if !checking && Instant::now() >= next_auto_at {
            start_check(&tray, &icons, &check_tx, &mut checking, false)?;
        }

        let timeout = if checking {
            WORKER_WATCHDOG
        } else {
            next_auto_at.saturating_duration_since(Instant::now())
        };
        pump::wait(&waker, timeout)?;
    }

    Ok(())
}

fn start_check(
    tray: &TrayIcon,
    icons: &Icons,
    tx: &Sender<()>,
    checking: &mut bool,
    manual: bool,
) -> Result<(), Box<dyn Error>> {
    if *checking {
        return Ok(());
    }
    tx.try_send(())
        .map_err(|err| std::io::Error::other(format!("无法启动检测：{err}")))?;
    *checking = true;
    if manual {
        show_status(tray, icons, Status::Unknown);
    }
    Ok(())
}

fn show_status(tray: &TrayIcon, icons: &Icons, status: Status) {
    let (icon, tip) = match status {
        Status::Ok => (&icons.ok, TIP_OK),
        Status::Fail => (&icons.fail, TIP_FAIL),
        Status::Unknown => (&icons.unknown, TIP_CHECKING),
    };
    let _ = tray.set_icon(Some(icon.clone()));
    let _ = tray.set_tooltip(Some(tip));
}
