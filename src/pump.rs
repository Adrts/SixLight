//! Windows 消息泵与事件唤醒。
//!
//! 托盘图标与原生菜单依赖主线程消息循环分发事件。主循环用
//! `MsgWaitForMultipleObjectsEx` 同时等待窗口消息、事件唤醒与定时超时，
//! 空闲时不占用 CPU。

use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr;
use std::time::Duration;
use windows_sys::Win32::Foundation::{HANDLE, WAIT_FAILED};
use windows_sys::Win32::System::Threading::{CreateEventW, SetEvent};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, MB_ICONERROR, MSG, MWMO_INPUTAVAILABLE, MessageBoxW,
    MsgWaitForMultipleObjectsEx, PM_REMOVE, PeekMessageW, QS_ALLINPUT, TranslateMessage, WM_CLOSE,
    WM_ENDSESSION, WM_QUIT,
};

// 单批限制分发数量，避免消息持续涌入时内层循环无限排空、饿死检测结果与菜单操作。
const MAX_MESSAGES_PER_BATCH: usize = 64;
// 预留 INFINITE 哨兵，并避免超大 DWORD 超时在系统内部按有符号毫秒解释。
const MAX_WAIT_MS: u128 = 0x7fff_ffff;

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

/// 分发已排队的窗口消息；收到 `WM_QUIT`、`WM_CLOSE` 或会话结束通知时返回 `true`。
///
/// 隐藏托盘窗口由第三方库创建，默认窗口过程不会在 `WM_DESTROY` 后发送 `WM_QUIT`，
/// 因此必须在这里截获退出消息，否则窗口销毁后主线程仍会一直等待。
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
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::PostQuitMessage(0);
        }
        assert!(dispatch_pending());
        assert!(!dispatch_pending());
    }

    #[test]
    fn close_message_to_hidden_window_requests_exit() {
        use windows_sys::Win32::System::Threading::GetCurrentThreadId;
        use windows_sys::Win32::UI::WindowsAndMessaging::PostThreadMessageW;

        let posted = unsafe { PostThreadMessageW(GetCurrentThreadId(), WM_CLOSE, 0, 0) };
        assert_ne!(posted, 0);
        assert!(dispatch_pending());
        assert!(!dispatch_pending());
    }

    #[test]
    fn wake_event_can_signal_and_reset() {
        let event = create_wake_event().expect("create event");
        wake(&event);
        assert!(wait(&event, Duration::from_millis(100)).is_ok());
        assert!(wait(&event, Duration::from_millis(1)).is_ok());
    }
}
