//! WebView2를 받는 동안 보여 주는 작은 진행 창.
//!
//! WebView2가 아직 없을 때 쓰므로 Tauri 창 대신 Win32 창(제목 + 글자 한 칸)을 직접 만든다.
//! 작업은 다른 스레드에서 하고, 이 스레드는 창 메시지를 처리한다. 창을 닫으면 취소를 요청한다.

use std::{
    ffi::OsStr,
    os::windows::ffi::OsStrExt,
    ptr,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Mutex,
    },
};

use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::{GetStockObject, COLOR_BTNFACE, DEFAULT_GUI_FONT, HBRUSH},
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetMessageW, GetSystemMetrics,
        LoadCursorW, PostMessageW, PostQuitMessage, RegisterClassW, SendMessageW, SetForegroundWindow,
        SetWindowTextW, TranslateMessage, IDC_ARROW, MSG, SM_CXSCREEN, SM_CYSCREEN, WM_APP,
        WM_CLOSE, WM_DESTROY, WM_SETFONT, WNDCLASSW, WS_CAPTION, WS_CHILD, WS_EX_TOPMOST, WS_OVERLAPPED,
        WS_SYSMENU, WS_VISIBLE,
    },
};

/// STATIC 컨트롤 가운데 정렬(SS_CENTER). windows-sys에서는 SystemServices에 있어 직접 둔다.
const SS_CENTER: u32 = 1;

/// 작업 스레드가 끝났음을 창에 알리는 메시지.
const WM_WORK_DONE: u32 = WM_APP + 1;

/// 진행 창은 한 번에 하나만 띄우므로 창 프로시저가 쓸 값은 전역에 둔다.
static CANCEL: AtomicBool = AtomicBool::new(false);
static STATUS: AtomicUsize = AtomicUsize::new(0);

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

/// 작업 스레드가 진행 문구를 바꿀 때 쓴다.
#[derive(Clone, Copy)]
pub struct Reporter {
    status: usize,
}

/// 사용자가 진행 창을 닫아 취소를 요청했는지.
pub fn cancel_requested() -> bool {
    CANCEL.load(Ordering::SeqCst)
}

impl Reporter {
    pub fn set(&self, text: &str) {
        // 취소를 요청한 뒤에는 "취소하는 중..." 문구를 덮어쓰지 않는다.
        if self.status != 0 && !cancel_requested() {
            let text = wide(text);
            unsafe { SetWindowTextW(self.status as HWND, text.as_ptr()) };
        }
    }
}

/// 창을 띄우고 work를 다른 스레드에서 실행한 뒤 결과를 돌려준다.
/// work는 문구를 바꾸는 Reporter와, 사용자가 창을 닫으면 켜지는 취소 플래그를 받는다.
/// 창을 만들지 못하면 창 없이 실행한다.
pub fn run<T, F>(title: &str, text: &str, work: F) -> T
where
    T: Send + 'static,
    F: FnOnce(Reporter, &'static AtomicBool) -> T + Send + 'static,
{
    CANCEL.store(false, Ordering::SeqCst);
    let Some(window) = create_window(title, text) else {
        return work(Reporter { status: 0 }, &CANCEL);
    };
    let reporter = Reporter { status: STATUS.load(Ordering::SeqCst) };

    let result: Arc<Mutex<Option<T>>> = Arc::new(Mutex::new(None));
    let slot = Arc::clone(&result);
    let window_id = window as usize;
    let worker = std::thread::spawn(move || {
        /// 작업이 패닉으로 끝나도(디버그 빌드) 창이 닫히도록 끝날 때 반드시 알린다.
        struct NotifyDone(usize);
        impl Drop for NotifyDone {
            fn drop(&mut self) {
                unsafe { PostMessageW(self.0 as HWND, WM_WORK_DONE, 0, 0) };
            }
        }
        let _notify = NotifyDone(window_id);
        let value = work(reporter, &CANCEL);
        *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(value);
    });

    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    let _ = worker.join();
    STATUS.store(0, Ordering::SeqCst);
    let value = result.lock().unwrap_or_else(|e| e.into_inner()).take();
    value.expect("진행 창 작업이 결과 없이 끝났습니다")
}

fn create_window(title: &str, text: &str) -> Option<HWND> {
    const WIDTH: i32 = 480;
    const HEIGHT: i32 = 190;
    const MARGIN: i32 = 16;
    let class = wide("poe2-launcher-progress");
    let title = wide(title);
    let text = wide(text);
    let static_class = wide("STATIC");
    unsafe {
        let instance = GetModuleHandleW(ptr::null());
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(window_proc);
        wc.hInstance = instance;
        wc.lpszClassName = class.as_ptr();
        wc.hCursor = LoadCursorW(ptr::null_mut(), IDC_ARROW);
        wc.hbrBackground = (COLOR_BTNFACE + 1) as usize as HBRUSH;
        // 두 번째 호출이면 이미 등록되어 있어 실패하지만 그대로 쓰면 된다.
        RegisterClassW(&wc);

        let x = (GetSystemMetrics(SM_CXSCREEN) - WIDTH) / 2;
        let y = (GetSystemMetrics(SM_CYSCREEN) - HEIGHT) / 2;
        let window = CreateWindowExW(
            WS_EX_TOPMOST,
            class.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            x.max(0),
            y.max(0),
            WIDTH,
            HEIGHT,
            ptr::null_mut(),
            ptr::null_mut(),
            instance,
            ptr::null(),
        );
        if window.is_null() {
            return None;
        }
        // 제목 표시줄과 테두리 크기는 DPI와 Wine 테마에 따라 달라지므로 실제 안쪽 영역에 맞춘다.
        let mut client: RECT = std::mem::zeroed();
        GetClientRect(window, &mut client);
        let status = CreateWindowExW(
            0,
            static_class.as_ptr(),
            text.as_ptr(),
            WS_CHILD | WS_VISIBLE | SS_CENTER,
            MARGIN,
            MARGIN,
            (client.right - 2 * MARGIN).max(1),
            (client.bottom - 2 * MARGIN).max(1),
            window,
            ptr::null_mut(),
            instance,
            ptr::null(),
        );
        if !status.is_null() {
            let font = GetStockObject(DEFAULT_GUI_FONT);
            SendMessageW(status, WM_SETFONT, font as WPARAM, 1);
            STATUS.store(status as usize, Ordering::SeqCst);
        }
        SetForegroundWindow(window);
        Some(window)
    }
}

unsafe extern "system" fn window_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        // 닫기 단추: 바로 닫지 않고 작업에 취소를 요청한다. 작업이 끝나면 WM_WORK_DONE으로 닫힌다.
        WM_CLOSE => {
            if !CANCEL.swap(true, Ordering::SeqCst) {
                let status = STATUS.load(Ordering::SeqCst);
                if status != 0 {
                    let text = wide("취소하는 중...");
                    SetWindowTextW(status as HWND, text.as_ptr());
                }
            }
            0
        }
        WM_WORK_DONE => {
            DestroyWindow(window);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(window, message, wparam, lparam),
    }
}
