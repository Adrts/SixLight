#![windows_subsystem = "windows"]

mod icons;
mod probe;
mod pump;
mod state;

use crossbeam_channel::{RecvTimeoutError, Sender, select, unbounded};
use state::Status;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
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

static BUSY: AtomicBool = AtomicBool::new(true);

enum Event {
    Status(Status),
    Menu(MenuId),
    LeftClick,
}

fn main() {
    if let Err(err) = run() {
        pump::show_fatal_error(&format!("SixLight 启动失败：\n{err}"));
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    pump::enable_per_monitor_v2();

    let menu = Menu::new();
    let recheck = MenuItem::new(MENU_RECHECK, true, None);
    let quit = MenuItem::new(MENU_QUIT, true, None);
    menu.append_items(&[&recheck, &PredefinedMenuItem::separator(), &quit])?;

    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .with_tooltip(TIP_CHECKING)
        .with_icon(icons::unknown())
        .build()?;

    let (status_tx, status_rx) = unbounded();
    let (check_tx, check_rx) = unbounded::<()>();

    // 工作线程：串行执行检测轮次，两轮之间等待 30 秒，可被手动检测立即唤醒。
    thread::spawn(move || {
        let mut machine = state::Machine::new(FAILURES_TO_RED);
        loop {
            BUSY.store(true, Ordering::Relaxed);
            let ok = probe::probe_round(
                TARGETS,
                Duration::from_millis(PER_TARGET_TIMEOUT_MS),
                Duration::from_millis(ROUND_BUDGET_MS),
                MAX_ADDRS,
            );
            let status = machine.on_result(ok);
            let _ = status_tx.send(status);
            BUSY.store(false, Ordering::Relaxed);

            match check_rx.recv_timeout(Duration::from_secs(CHECK_INTERVAL_SECS)) {
                Ok(()) | Err(RecvTimeoutError::Timeout) => continue,
                Err(_) => break,
            }
        }
    });

    // 路由线程：把探测结果、菜单事件、左键点击汇入队列并唤醒主线程。
    let queue: Arc<Mutex<VecDeque<Event>>> = Arc::new(Mutex::new(VecDeque::new()));
    let waker = Arc::new(pump::Waker::new().ok_or("failed to create wake event")?);

    {
        let queue = Arc::clone(&queue);
        let waker = Arc::clone(&waker);
        let menu_rx = MenuEvent::receiver().clone();
        let tray_rx = TrayIconEvent::receiver().clone();
        thread::spawn(move || {
            let push = |event: Event| {
                queue.lock().unwrap().push_back(event);
                waker.wake();
            };
            loop {
                select! {
                    recv(status_rx) -> msg => match msg {
                        Ok(status) => push(Event::Status(status)),
                        Err(_) => break,
                    },
                    recv(menu_rx) -> msg => match msg {
                        Ok(event) => push(Event::Menu(event.id)),
                        Err(_) => break,
                    },
                    recv(tray_rx) -> msg => match msg {
                        Ok(TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        }) => push(Event::LeftClick),
                        Ok(_) => {}
                        Err(_) => break,
                    },
                }
            }
        });
    }

    // 主线程：永不阻塞于网络操作，负责消息泵、托盘与菜单事件。
    loop {
        pump::dispatch_pending();

        let mut quit_requested = false;
        while let Some(event) = queue.lock().unwrap().pop_front() {
            match event {
                Event::Status(status) => show_status(&tray, status),
                Event::Menu(id) if id == *recheck.id() => request_check(&tray, &check_tx),
                Event::Menu(id) if id == *quit.id() => {
                    quit_requested = true;
                    break;
                }
                Event::LeftClick => request_check(&tray, &check_tx),
                Event::Menu(_) => {}
            }
        }
        if quit_requested {
            break;
        }
        if !pump::wait(&waker) {
            return Err("Windows 消息循环失败".into());
        }
    }

    Ok(())
}

fn show_status(tray: &TrayIcon, status: Status) {
    let (icon, tip) = match status {
        Status::Ok => (icons::ok(), TIP_OK),
        Status::Fail => (icons::fail(), TIP_FAIL),
        Status::Unknown => (icons::unknown(), TIP_CHECKING),
    };
    let _ = tray.set_icon(Some(icon));
    let _ = tray.set_tooltip(Some(tip));
}

fn request_check(tray: &TrayIcon, tx: &Sender<()>) {
    if BUSY.swap(true, Ordering::Relaxed) {
        return;
    }
    let _ = tray.set_icon(Some(icons::unknown()));
    let _ = tray.set_tooltip(Some(TIP_CHECKING));
    let _ = tx.send(());
}
