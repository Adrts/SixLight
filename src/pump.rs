//! Windows 消息泵。
//!
//! 托盘图标与原生菜单依赖线程消息循环分发事件。主循环用
//! `MsgWaitForMultipleObjectsEx` 同时等待窗口消息与后台线程的唤醒事件，
//! 空闲时不占用 CPU，有事件时立即返回。

use std::mem::zeroed;
use std::ptr;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_FAILED};
use windows_sys::Win32::System::Threading::{CreateEventW, INFINITE, SetEvent};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, MB_ICONERROR, MSG, MWMO_INPUTAVAILABLE, MessageBoxW,
    MsgWaitForMultipleObjectsEx, PM_REMOVE, PeekMessageW, QS_ALLINPUT, TranslateMessage,
};

/// 在创建任何窗口或菜单前声明 Per-Monitor V2，避免高缩放下菜单被位图拉伸。
pub fn enable_per_monitor_v2() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

/// 启动阶段致命错误时弹出原生错误对话框，避免窗口子系统下静默退出。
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

/// 可跨线程触发的唤醒句柄（自动复位事件）。
pub struct Waker {
    handle: usize,
}

impl Waker {
    pub fn new() -> Option<Self> {
        let handle = unsafe { CreateEventW(ptr::null(), 0, 0, ptr::null()) };
        if handle.is_null() {
            None
        } else {
            Some(Self {
                handle: handle as usize,
            })
        }
    }

    pub fn wake(&self) {
        unsafe {
            SetEvent(self.handle as HANDLE);
        }
    }
}

impl Drop for Waker {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.handle as HANDLE);
        }
    }
}

/// 分发当前线程已排队的窗口消息。
pub fn dispatch_pending() {
    let mut msg: MSG = unsafe { zeroed() };
    while unsafe { PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_REMOVE) } != 0 {
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

/// 阻塞直到有新窗口消息或 `Waker` 被触发；失败时返回 `false`。
pub fn wait(waker: &Waker) -> bool {
    let handle = waker.handle as HANDLE;
    let result = unsafe {
        MsgWaitForMultipleObjectsEx(1, &handle, INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
    };
    result != WAIT_FAILED
}
