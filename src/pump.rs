//! Windows 消息泵与事件唤醒。
//!
//! 托盘图标与原生菜单依赖主线程消息循环分发事件。主循环用
//! `MsgWaitForMultipleObjectsEx` 同时等待窗口消息、事件唤醒与定时超时，
//! 空闲时不占用 CPU。

use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr;
use std::time::Duration;
use windows_sys::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, WAIT_FAILED, WPARAM};
use windows_sys::Win32::System::Threading::{CreateEventW, GetCurrentThreadId, SetEvent};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, EndMenu, EnumWindows, GetClassNameW, GetWindowThreadProcessId, IsWindow,
    MB_ICONERROR, MSG, MWMO_INPUTAVAILABLE, MessageBoxW, MsgWaitForMultipleObjectsEx, PM_REMOVE,
    PeekMessageW, PostQuitMessage, QS_ALLINPUT, TranslateMessage, WM_CLOSE, WM_DESTROY,
    WM_ENDSESSION, WM_QUIT,
};
use windows_sys::core::BOOL;

// 单批限制分发数量，避免消息持续涌入时内层循环无限排空、饿死检测结果与菜单操作。
const MAX_MESSAGES_PER_BATCH: usize = 64;
// 预留 INFINITE 哨兵，并避免超大 DWORD 超时在系统内部按有符号毫秒解释。
const MAX_WAIT_MS: u128 = 0x7fff_ffff;
// tray-icon 0.29 不公开隐藏窗口 HWND，按创建线程与该固定窗口类定位。
const TRAY_WINDOW_CLASS: &str = "tray_icon_app";
// 使用高位 ID，避开 muda 菜单子类使用的 200 等低位编号。
const TRAY_SUBCLASS_ID: usize = 0x534c_0001;

pub fn enable_per_monitor_v2() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

pub fn show_fatal_error(message: &str) {
    let text: Vec<u16> = message.encode_utf16().chain(std::iter::once(0)).collect();
    let caption: Vec<u16> = "SixLight"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        MessageBoxW(
            ptr::null_mut(),
            text.as_ptr(),
            caption.as_ptr(),
            MB_ICONERROR,
        );
    }
}

/// 创建自动复位唤醒事件，句柄生命周期交给标准库 `OwnedHandle` 管理。
pub fn create_wake_event() -> io::Result<OwnedHandle> {
    let handle = unsafe { CreateEventW(ptr::null(), 0, 0, ptr::null()) };
    if handle.is_null() {
        Err(io::Error::last_os_error())
    } else {
        Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
    }
}

pub fn wake(event: &OwnedHandle) {
    unsafe {
        SetEvent(event.as_raw_handle());
    }
}

struct TrayWindowSearch {
    thread_id: u32,
    class_name: Vec<u16>,
    hwnd: HWND,
}

unsafe extern "system" fn enum_tray_window_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let search = unsafe { &mut *(lparam as *mut TrayWindowSearch) };
    if !search.hwnd.is_null() {
        return 0;
    }
    let thread_id = unsafe { GetWindowThreadProcessId(hwnd, ptr::null_mut()) };
    if thread_id != 0 && thread_id == search.thread_id {
        let mut class_buf = [0u16; 64];
        let len = unsafe { GetClassNameW(hwnd, class_buf.as_mut_ptr(), class_buf.len() as i32) };
        if len > 0
            && (len as usize) == search.class_name.len()
            && class_buf[..len as usize] == search.class_name[..]
        {
            search.hwnd = hwnd;
            return 0;
        }
    }
    1
}

/// 定位当前线程创建的托盘隐藏窗口；找不到时返回错误，避免未受保护的窗口静默运行。
pub fn find_tray_window() -> io::Result<HWND> {
    let mut search = TrayWindowSearch {
        thread_id: unsafe { GetCurrentThreadId() },
        class_name: TRAY_WINDOW_CLASS.encode_utf16().collect(),
        hwnd: ptr::null_mut(),
    };
    unsafe {
        EnumWindows(
            Some(enum_tray_window_proc),
            (&mut search as *mut TrayWindowSearch) as LPARAM,
        );
    }
    if search.hwnd.is_null() {
        Err(io::Error::new(
            io::ErrorKind::NotFound,
            "找不到托盘消息窗口",
        ))
    } else {
        Ok(search.hwnd)
    }
}

struct SubclassContext {
    on_exit: Box<dyn Fn() + Send + Sync>,
}

/// 在窗口过程层保护隐藏窗口生命周期的 RAII 守卫。
///
/// `SendMessage` 投递的窗口消息不会作为 `MSG` 返回给 `PeekMessageW`，因此仅靠消息泵截获会漏掉
/// 发送式 `WM_CLOSE` 与 `WM_ENDSESSION`。本守卫直接在窗口过程内处理，并在析构时先移除子类再释放上下文。
pub struct TrayWindowGuard {
    hwnd: HWND,
    _context: Box<SubclassContext>,
}

impl TrayWindowGuard {
    pub fn attach<F>(hwnd: HWND, on_exit: F) -> io::Result<Self>
    where
        F: Fn() + Send + Sync + 'static,
    {
        if hwnd.is_null() || unsafe { IsWindow(hwnd) } == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "无效的窗口句柄",
            ));
        }
        let mut context = Box::new(SubclassContext {
            on_exit: Box::new(on_exit),
        });
        let ref_data = (&mut *context as *mut SubclassContext) as usize;
        let installed = unsafe {
            SetWindowSubclass(
                hwnd,
                Some(tray_window_subclass_proc),
                TRAY_SUBCLASS_ID,
                ref_data,
            )
        };
        if installed == 0 {
            return Err(win32_call_error("SetWindowSubclass 失败"));
        }
        Ok(Self {
            hwnd,
            _context: context,
        })
    }
}

impl Drop for TrayWindowGuard {
    fn drop(&mut self) {
        // 窗口已被销毁时，comctl32 的子类链已随窗口销毁清理，不能对失效 HWND 再操作。
        if unsafe { IsWindow(self.hwnd) } != 0 {
            unsafe {
                RemoveWindowSubclass(self.hwnd, Some(tray_window_subclass_proc), TRAY_SUBCLASS_ID);
            }
        }
        // self._context 在 Drop 返回后析构；若窗口仍存活，此时子类已移除，不会再回调到该地址。
    }
}

unsafe fn notify_exit(ref_data: usize, close_active_menu: bool) {
    if ref_data != 0 {
        let context = unsafe { &*(ref_data as *const SubclassContext) };
        (context.on_exit)();
    }
    if close_active_menu {
        // 若右键菜单模态循环正开着，先结束菜单再投 WM_QUIT，避免 WM_QUIT 被菜单循环吞掉导致继续等待用户操作。
        // WM_DESTROY 路径不调用：此时原窗口过程可能已释放内部窗口数据，不再向该窗口派发额外消息。
        unsafe { EndMenu() };
    }
    // 与 UiEvent + SetEvent 互为兜底：确保主循环无论是阻塞在消息等待还是被菜单模态循环拖住，都能收到退出信号。
    unsafe { PostQuitMessage(0) };
}

unsafe extern "system" fn tray_window_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _uid_subclass: usize,
    ref_data: usize,
) -> LRESULT {
    match msg {
        WM_CLOSE => {
            // 不交给 DefWindowProcW 提前 DestroyWindow，保留窗口给 TrayIcon::drop 做完整 NIM_DELETE 清理。
            unsafe { notify_exit(ref_data, true) };
            0
        }
        WM_ENDSESSION if wparam != 0 => {
            let result = unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
            unsafe { notify_exit(ref_data, true) };
            result
        }
        WM_DESTROY => {
            // 先让原窗口过程释放内部数据（如 tray-icon 在 WM_DESTROY 中释放用户数据），再请求退出。
            let result = unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
            unsafe { notify_exit(ref_data, false) };
            result
        }
        _ => unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) },
    }
}

fn win32_call_error(fallback: &str) -> io::Error {
    let err = io::Error::last_os_error();
    if err.raw_os_error().unwrap_or(0) == 0 {
        io::Error::other(fallback.to_owned())
    } else {
        err
    }
}

/// 分发已排队的窗口消息；收到 `WM_QUIT`、队列中的 `WM_CLOSE` 或会话结束通知时返回 `true`。
///
/// 跨线程/跨进程 `SendMessage` 的直接窗口消息不经过这里，由 `TrayWindowGuard` 在窗口过程内处理。
/// 隐藏托盘窗口默认销毁流程不会调用 `PostQuitMessage`，因此线程级退出消息与窗口级子类缺一不可。
pub fn dispatch_pending() -> bool {
    let mut msg = MSG::default();
    for _ in 0..MAX_MESSAGES_PER_BATCH {
        if unsafe { PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_REMOVE) } == 0 {
            break;
        }
        if msg.message == WM_QUIT
            || msg.message == WM_CLOSE
            || (msg.message == WM_ENDSESSION && msg.wParam != 0)
        {
            return true;
        }
        if !msg.hwnd.is_null() {
            unsafe {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
    false
}

/// 阻塞直到事件触发、有窗口消息到达或超时；只有系统调用失败才返回错误。
pub fn wait(waker: &OwnedHandle, timeout: Duration) -> io::Result<()> {
    let handle: HANDLE = waker.as_raw_handle();
    let result = unsafe {
        MsgWaitForMultipleObjectsEx(
            1,
            &handle,
            timeout_millis(timeout),
            QS_ALLINPUT,
            MWMO_INPUTAVAILABLE,
        )
    };
    if result == WAIT_FAILED {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn timeout_millis(timeout: Duration) -> u32 {
    if timeout.is_zero() {
        return 0;
    }
    let ms = timeout.as_nanos().div_ceil(1_000_000).clamp(1, MAX_WAIT_MS);
    u32::try_from(ms).unwrap_or(i32::MAX as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, HWND_MESSAGE, PostMessageW, PostThreadMessageW,
        SMTO_ABORTIFHUNG, SendMessageTimeoutW, SendMessageW, WM_USER, WS_POPUP,
    };

    fn drain_thread_messages() {
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message != WM_QUIT && !msg.hwnd.is_null() {
                    DispatchMessageW(&msg);
                }
            }
        }
    }

    // 使用系统内置 Static 类创建消息专用窗口，不在桌面显示，也不需要注册临时窗口类。
    fn create_message_window() -> HWND {
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                windows_sys::core::w!("Static"),
                ptr::null(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
            )
        };
        assert!(!hwnd.is_null(), "创建测试消息窗口失败");
        hwnd
    }

    fn assert_exit_pumped(limit: Duration) {
        let deadline = Instant::now() + limit;
        loop {
            if dispatch_pending() {
                return;
            }
            assert!(Instant::now() < deadline, "未在限定时间内报告退出");
            thread::sleep(Duration::from_millis(2));
        }
    }

    // 从另一个线程发 SendMessageTimeout，模拟真实的非队列窗口消息；调用方必须在当前（窗口所属）线程泵消息。
    fn send_from_other_thread(hwnd: HWND, msg: u32, wparam: WPARAM) -> thread::JoinHandle<bool> {
        let hwnd_bits = hwnd as usize;
        thread::spawn(move || {
            let mut result: usize = 0;
            let ok = unsafe {
                SendMessageTimeoutW(
                    hwnd_bits as HWND,
                    msg,
                    wparam,
                    0,
                    SMTO_ABORTIFHUNG,
                    2_000,
                    &mut result,
                )
            };
            ok != 0
        })
    }

    fn cleanup_live_window(guard: TrayWindowGuard, hwnd: HWND) {
        drop(guard);
        unsafe {
            if IsWindow(hwnd) != 0 {
                DestroyWindow(hwnd);
            }
        }
        drain_thread_messages();
    }

    #[test]
    fn timeout_millis_rounds_up_and_caps_without_overflow() {
        assert_eq!(timeout_millis(Duration::ZERO), 0);
        assert_eq!(timeout_millis(Duration::from_nanos(1)), 1);
        assert_eq!(timeout_millis(Duration::from_nanos(1_000_000)), 1);
        assert_eq!(timeout_millis(Duration::from_nanos(1_000_001)), 2);
        assert_eq!(timeout_millis(Duration::from_secs(30)), 30_000);
        assert_eq!(timeout_millis(Duration::MAX), 0x7fff_ffff);
    }

    #[test]
    fn quit_message_is_consumed_and_reported() {
        drain_thread_messages();
        unsafe { PostQuitMessage(0) };
        assert!(dispatch_pending());
        assert!(!dispatch_pending());
        drain_thread_messages();
    }

    #[test]
    fn thread_level_close_message_requests_exit() {
        drain_thread_messages();
        let posted = unsafe { PostThreadMessageW(GetCurrentThreadId(), WM_CLOSE, 0, 0) };
        assert_ne!(posted, 0);
        assert!(dispatch_pending());
        assert!(!dispatch_pending());
        drain_thread_messages();
    }

    #[test]
    fn posted_close_to_real_hwnd_requests_exit_without_destroying_it() {
        drain_thread_messages();
        let hwnd = create_message_window();
        let (tx, _rx) = crossbeam_channel::unbounded::<()>();
        let guard = TrayWindowGuard::attach(hwnd, move || {
            let _ = tx.send(());
        })
        .expect("attach subclass");

        assert_ne!(unsafe { PostMessageW(hwnd, WM_CLOSE, 0, 0) }, 0);
        assert_exit_pumped(Duration::from_secs(1));
        assert_ne!(unsafe { IsWindow(hwnd) }, 0, "窗口应由退出清理阶段统一销毁");

        cleanup_live_window(guard, hwnd);
    }

    #[test]
    fn cross_thread_sent_close_is_caught_in_window_proc_without_zombie() {
        drain_thread_messages();
        let hwnd = create_message_window();
        let (tx, rx) = crossbeam_channel::unbounded::<()>();
        let guard = TrayWindowGuard::attach(hwnd, move || {
            let _ = tx.send(());
        })
        .expect("attach subclass");

        let sender = send_from_other_thread(hwnd, WM_CLOSE, 0);
        assert_exit_pumped(Duration::from_secs(3));
        let send_ok = sender.join().expect("send thread should finish");

        assert!(send_ok, "跨线程 SendMessageTimeout(WM_CLOSE) 不应超时");
        assert_eq!(
            rx.try_iter().count(),
            1,
            "窗口过程回调应恰好发出一次退出通知"
        );
        assert_ne!(
            unsafe { IsWindow(hwnd) },
            0,
            "不得先销毁隐藏窗口再等不到退出循环"
        );

        cleanup_live_window(guard, hwnd);
    }

    #[test]
    fn sent_and_posted_end_session_true_request_exit() {
        drain_thread_messages();
        let hwnd = create_message_window();
        let (tx, rx) = crossbeam_channel::unbounded::<()>();
        let guard = TrayWindowGuard::attach(hwnd, move || {
            let _ = tx.send(());
        })
        .expect("attach subclass");

        let sender = send_from_other_thread(hwnd, WM_ENDSESSION, 1);
        assert_exit_pumped(Duration::from_secs(3));
        assert!(sender.join().expect("send thread should finish"));
        assert_eq!(
            rx.try_iter().count(),
            1,
            "发送式 WM_ENDSESSION(TRUE) 必须触发窗口过程退出"
        );

        // 再验证投递到该 HWND 的 WM_ENDSESSION(TRUE)。
        assert_ne!(unsafe { PostMessageW(hwnd, WM_ENDSESSION, 1, 0) }, 0);
        assert_exit_pumped(Duration::from_secs(1));
        assert_ne!(unsafe { IsWindow(hwnd) }, 0);

        cleanup_live_window(guard, hwnd);
    }

    #[test]
    fn cancelled_end_session_does_not_request_exit() {
        drain_thread_messages();
        let hwnd = create_message_window();
        let (tx, rx) = crossbeam_channel::unbounded::<()>();
        let guard = TrayWindowGuard::attach(hwnd, move || {
            let _ = tx.send(());
        })
        .expect("attach subclass");

        let sender = send_from_other_thread(hwnd, WM_ENDSESSION, 0);
        // 跨线程 SendMessage 必须在本线程泵消息时才能送达窗口过程，不能直接阻塞 join。
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut unexpected_exit = false;
        while !sender.is_finished() && Instant::now() < deadline {
            unexpected_exit |= dispatch_pending();
            thread::sleep(Duration::from_millis(2));
        }
        assert!(!unexpected_exit, "wParam=0 不应报告退出");
        assert!(sender.join().expect("send thread should finish"));

        assert_ne!(unsafe { PostMessageW(hwnd, WM_ENDSESSION, 0, 0) }, 0);
        let deadline = Instant::now() + Duration::from_millis(50);
        while Instant::now() < deadline {
            unexpected_exit |= dispatch_pending();
            thread::sleep(Duration::from_millis(2));
        }
        assert!(
            !unexpected_exit && !dispatch_pending(),
            "wParam=0 表示会话结束已取消，不应退出"
        );
        assert!(rx.try_recv().is_err(), "wParam=0 不应触发退出回调");
        unsafe { SendMessageW(hwnd, WM_USER + 77, 0, 0) };

        cleanup_live_window(guard, hwnd);
    }

    #[test]
    fn destroy_window_triggers_exit_and_guard_drop_is_safe() {
        drain_thread_messages();
        let hwnd = create_message_window();
        let (tx, rx) = crossbeam_channel::unbounded::<()>();
        let guard = TrayWindowGuard::attach(hwnd, move || {
            let _ = tx.send(());
        })
        .expect("attach subclass");

        assert_ne!(unsafe { DestroyWindow(hwnd) }, 0);
        assert_eq!(unsafe { IsWindow(hwnd) }, 0, "窗口确实已被销毁");
        assert_eq!(
            rx.try_iter().count(),
            1,
            "WM_DESTROY 兜底必须同步触发退出通知"
        );
        assert_exit_pumped(Duration::from_millis(500));

        // 窗口已不存在，守卫析构仍应安全释放上下文，不重复摘除或重复释放。
        drop(guard);
        drain_thread_messages();
    }

    #[test]
    fn dropping_guard_uninstalls_subclass_before_freeing_context() {
        drain_thread_messages();
        let hwnd = create_message_window();
        let (tx, rx) = crossbeam_channel::unbounded::<()>();
        let guard = TrayWindowGuard::attach(hwnd, move || {
            let _ = tx.send(());
        })
        .expect("attach subclass");

        drop(guard);
        // 解除子类后，WM_CLOSE 走原窗口过程，不得再调用已释放上下文中的回调，也不得 PostQuitMessage。
        unsafe { SendMessageW(hwnd, WM_CLOSE, 0, 0) };
        assert!(rx.try_recv().is_err(), "守卫释放后子类不得再触发回调");
        assert!(!dispatch_pending(), "守卫释放后不得残留退出消息");

        unsafe {
            if IsWindow(hwnd) != 0 {
                DestroyWindow(hwnd);
            }
        }
        drain_thread_messages();
    }

    #[test]
    fn attach_rejects_invalid_hwnd() {
        assert!(TrayWindowGuard::attach(ptr::null_mut(), || {}).is_err());
    }

    #[test]
    fn wake_event_can_signal_and_reset() {
        let event = create_wake_event().expect("create event");
        wake(&event);
        assert!(wait(&event, Duration::from_millis(100)).is_ok());
        assert!(wait(&event, Duration::from_millis(1)).is_ok());
    }
}
