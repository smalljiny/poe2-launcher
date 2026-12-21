//! 스타터 링크를 받아 카카오 스타터 대신 POE2 런처를 실행한다.
//!
//! 실제 카카오 스타터는 `KakaogamesStarter://poe2|live|POE2_Launcher.exe|<token>|<userCode>|<id>/`
//! 를 받아 `POE2_Launcher.exe -env=live --kakao <token> <userCode>` 를 실행한다(2026-12-21 확인).
//! POE2_Launcher.exe가 패치 확인 후 게임(PathOfExile_KG.exe)을 띄우므로, 같은 인자로 실행하면 된다.

use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq)]
pub struct StarterLink {
    pub game_code: String,
    pub game_status: String,
    pub execute: String,
    pub token: String,
    pub user_code: String,
}

impl StarterLink {
    pub fn parse(raw: &str) -> Result<Self, String> {
        let body = raw.split_once("://").map(|(_, rest)| rest).unwrap_or(raw);
        let decoded = percent_encoding::percent_decode_str(body).decode_utf8_lossy();
        let fields: Vec<&str> = decoded.trim().trim_end_matches('/').split('|').collect();
        if fields.len() < 5 {
            return Err(format!("필드가 {}개뿐입니다(5개 이상 필요)", fields.len()));
        }
        let link = Self {
            game_code: fields[0].to_string(),
            game_status: fields[1].to_string(),
            execute: fields[2].to_string(),
            token: fields[3].to_string(),
            user_code: fields[4].to_string(),
        };
        link.validate()?;
        Ok(link)
    }

    /// 링크 값이 명령줄에 그대로 들어가므로 예상한 모양만 받는다.
    fn validate(&self) -> Result<(), String> {
        let plain = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
        if !plain(&self.game_code) || !plain(&self.game_status) {
            return Err("gameCode 또는 gameStatus 모양이 예상과 다릅니다".into());
        }
        if !plain(&self.execute)
            || !self.execute.to_ascii_lowercase().ends_with(".exe")
            || self.execute.contains("..")
        {
            return Err("execute가 실행 파일 이름이 아닙니다".into());
        }
        let token_ok = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_graphic() && c != '"');
        if !token_ok(&self.token) || !token_ok(&self.user_code) {
            return Err("token 또는 userCode 모양이 예상과 다릅니다".into());
        }
        Ok(())
    }

    /// POE2_Launcher.exe에 넘길 인자. 공백과 따옴표가 없음을 validate에서 확인했다.
    pub fn launcher_args(&self) -> String {
        format!("-env={} --kakao {} {}", self.game_status, self.token, self.user_code)
    }
}

const DEFAULT_INSTALL_DIR: &str = r"C:\Daum Games\Path of Exile2";

/// 게임 폴더를 찾는다. 카카오 설치 프로그램이 남기는 레지스트리 값을 먼저 보고, 없으면 기본 경로.
pub fn find_install_dir(execute: &str) -> Option<PathBuf> {
    let candidates = [
        registry::read_string(registry::Hive::CurrentUser, r"Software\DaumGames\POE2", "InstallPath"),
        registry::read_string(
            registry::Hive::LocalMachine,
            r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\Path Of Exile2",
            "InstallLocation",
        ),
        Some(DEFAULT_INSTALL_DIR.to_string()),
    ];
    candidates
        .into_iter()
        .flatten()
        .map(PathBuf::from)
        .find(|dir| dir.join(execute).is_file())
}

/// 카카오게임즈 공식 POE2 설치 프로그램(Kakao Games Corp. 서명, 약 7MB). 게임 본체는 설치 후 POE2_Launcher가 받는다.
pub const SETUP_URL: &str = "https://patch.poe2.kakaogames.com/kg_live/Game/poe2/Install/PathOfExile2_Setup.exe";

/// 예/아니요 확인 창. 예를 누르면 true.
pub fn ask_yes_no(title: &str, text: &str) -> bool {
    use std::{ffi::OsStr, os::windows::ffi::OsStrExt, ptr};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, IDYES, MB_ICONQUESTION, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO,
    };
    let wide = |s: &str| OsStr::new(s).encode_wide().chain(Some(0)).collect::<Vec<u16>>();
    let (text, title) = (wide(text), wide(title));
    unsafe {
        MessageBoxW(
            ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_YESNO | MB_ICONQUESTION | MB_TOPMOST | MB_SETFOREGROUND,
        ) == IDYES
    }
}

/// 알림 창.
pub fn show_info(title: &str, text: &str) {
    use std::{ffi::OsStr, os::windows::ffi::OsStrExt, ptr};
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND, MB_TOPMOST};
    let wide = |s: &str| OsStr::new(s).encode_wide().chain(Some(0)).collect::<Vec<u16>>();
    let (text, title) = (wide(text), wide(title));
    unsafe {
        MessageBoxW(ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONINFORMATION | MB_TOPMOST | MB_SETFOREGROUND);
    }
}

/// 오류 안내 창.
pub fn show_error(title: &str, text: &str) {
    use std::{ffi::OsStr, os::windows::ffi::OsStrExt, ptr};
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MB_TOPMOST};
    let wide = |s: &str| OsStr::new(s).encode_wide().chain(Some(0)).collect::<Vec<u16>>();
    let (text, title) = (wide(text), wide(title));
    unsafe {
        MessageBoxW(ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR | MB_TOPMOST | MB_SETFOREGROUND);
    }
}

/// 설치 프로그램을 임시 폴더에 받는다.
pub fn download_setup() -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join("poe2-launcher");
    std::fs::create_dir_all(&dir).map_err(|err| format!("임시 폴더를 만들지 못했습니다: {err}"))?;
    let target = dir.join("PathOfExile2_Setup.exe");
    download_file(SETUP_URL, &target, &|_, _| {}, &std::sync::atomic::AtomicBool::new(false))?;
    Ok(target)
}

/// 주소의 파일을 target에 받는다(Windows와 Wine 모두에 있는 WinINet 사용).
/// 받은 바이트와 전체 크기(알 수 있으면)를 progress로 알리고, cancel이 켜지면 멈춘다.
/// 큰 파일이 인터넷 캐시에 한 벌 더 남지 않도록 캐시에 쓰지 않는다.
pub fn download_file(
    url: &str,
    target: &Path,
    progress: &dyn Fn(u64, Option<u64>),
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<(), String> {
    use std::{ffi::OsStr, io::Write, os::windows::ffi::OsStrExt, ptr, sync::atomic::Ordering};
    use windows_sys::Win32::Networking::WinInet::{
        HttpQueryInfoW, InternetCloseHandle, InternetOpenUrlW, InternetOpenW, InternetReadFile, InternetSetOptionW,
        HTTP_QUERY_CONTENT_LENGTH, HTTP_QUERY_FLAG_NUMBER, HTTP_QUERY_FLAG_NUMBER64, HTTP_QUERY_STATUS_CODE,
        INTERNET_FLAG_NO_CACHE_WRITE, INTERNET_FLAG_NO_UI, INTERNET_FLAG_RELOAD, INTERNET_OPEN_TYPE_PRECONFIG,
        INTERNET_OPTION_CONNECT_TIMEOUT, INTERNET_OPTION_RECEIVE_TIMEOUT,
    };

    /// 함수가 어떻게 끝나든 WinINet 핸들을 닫는다.
    struct Handle(*mut core::ffi::c_void);
    impl Drop for Handle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { InternetCloseHandle(self.0) };
            }
        }
    }
    let last_error = || std::io::Error::last_os_error();
    let wide = |s: &str| OsStr::new(s).encode_wide().chain(Some(0)).collect::<Vec<u16>>();

    let agent = wide(concat!("poe2-launcher/", env!("CARGO_PKG_VERSION")));
    let session = Handle(unsafe {
        InternetOpenW(agent.as_ptr(), INTERNET_OPEN_TYPE_PRECONFIG, ptr::null(), ptr::null(), 0)
    });
    if session.0.is_null() {
        return Err(format!("인터넷 연결을 준비하지 못했습니다({})", last_error()));
    }
    // 응답이 멈추면 기본값(분 단위)까지 기다리지 않고 끝낸다. 취소도 읽기 한 번이 끝나야 반영되므로 짧게 둔다.
    const TIMEOUT_MS: u32 = 15_000;
    for option in [INTERNET_OPTION_CONNECT_TIMEOUT, INTERNET_OPTION_RECEIVE_TIMEOUT] {
        unsafe { InternetSetOptionW(session.0, option, (&TIMEOUT_MS as *const u32).cast(), 4) };
    }
    let url_w = wide(url);
    let flags = INTERNET_FLAG_RELOAD | INTERNET_FLAG_NO_CACHE_WRITE | INTERNET_FLAG_NO_UI;
    let request = Handle(unsafe { InternetOpenUrlW(session.0, url_w.as_ptr(), ptr::null(), 0, flags, 0) });
    if request.0.is_null() {
        return Err(format!("서버에 연결하지 못했습니다({})", last_error()));
    }

    let query_number = |level: u32, wide: bool| -> Option<u64> {
        let mut value = 0u64;
        let mut size: u32 = if wide { 8 } else { 4 };
        let flag = if wide { HTTP_QUERY_FLAG_NUMBER64 } else { HTTP_QUERY_FLAG_NUMBER };
        let ok = unsafe {
            HttpQueryInfoW(request.0, level | flag, (&mut value as *mut u64).cast(), &mut size, ptr::null_mut())
        };
        (ok != 0).then_some(value)
    };
    let status = query_number(HTTP_QUERY_STATUS_CODE, false).unwrap_or(0);
    if status != 200 {
        return Err(format!("서버 응답이 정상이 아닙니다(HTTP {status})"));
    }
    // Wine의 WinINet은 64비트 숫자 질의를 지원하지 않을 수 있어 32비트로도 묻는다.
    let total = query_number(HTTP_QUERY_CONTENT_LENGTH, true)
        .or_else(|| query_number(HTTP_QUERY_CONTENT_LENGTH, false))
        .filter(|&n| n > 0);

    /// 끝까지 받지 못하면(오류, 취소) 받던 파일을 지운다. file보다 먼저 만들어 file이 먼저 닫히게 한다.
    struct RemoveUnlessDone<'a> {
        path: &'a Path,
        done: bool,
    }
    impl Drop for RemoveUnlessDone<'_> {
        fn drop(&mut self) {
            if !self.done {
                let _ = std::fs::remove_file(self.path);
            }
        }
    }
    let _ = std::fs::remove_file(target);
    let mut cleanup = RemoveUnlessDone { path: target, done: false };
    let mut file = std::fs::File::create(target).map_err(|e| format!("파일을 만들지 못했습니다: {e}"))?;
    let mut buf = vec![0u8; 256 * 1024];
    let mut received = 0u64;
    progress(0, total);
    loop {
        if cancel.load(Ordering::SeqCst) {
            return Err("내려받기를 취소했습니다".into());
        }
        let mut read = 0u32;
        let ok = unsafe { InternetReadFile(request.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut read) };
        if ok == 0 {
            return Err(format!("내려받는 중 연결이 끊겼습니다({})", last_error()));
        }
        if read == 0 {
            break;
        }
        file.write_all(&buf[..read as usize]).map_err(|e| format!("파일에 쓰지 못했습니다: {e}"))?;
        received += u64::from(read);
        progress(received, total);
    }
    file.flush().map_err(|e| format!("파일에 쓰지 못했습니다: {e}"))?;
    if let Some(total) = total {
        if received != total {
            return Err(format!("파일을 끝까지 받지 못했습니다({received}/{total}바이트)"));
        }
    }
    if received < 1_000_000 {
        return Err(format!("받은 파일이 너무 작습니다({received}바이트)"));
    }
    cleanup.done = true;
    Ok(())
}

/// .cab 압축을 dest 아래에 푼다(setupapi 사용, Wine에도 있음). 푼 파일 수를 돌려준다.
/// cancel이 켜지면 다음 파일로 넘어가기 전에 멈춘다.
pub fn extract_cab(cab: &Path, dest: &Path, cancel: &std::sync::atomic::AtomicBool) -> Result<usize, String> {
    use std::{
        ffi::{c_void, OsStr, OsString},
        os::windows::ffi::{OsStrExt, OsStringExt},
    };
    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
        SetupIterateCabinetW, FILEOP_ABORT, FILEOP_DOIT, FILEOP_SKIP, FILE_IN_CABINET_INFO_W,
        SPFILENOTIFY_FILEEXTRACTED, SPFILENOTIFY_FILEINCABINET,
    };

    struct State {
        dest: PathBuf,
        cancel: *const std::sync::atomic::AtomicBool,
        count: usize,
        error: Option<String>,
    }

    unsafe fn wide_to_string(mut p: *const u16) -> OsString {
        let mut units = Vec::new();
        while *p != 0 {
            units.push(*p);
            p = p.add(1);
        }
        OsString::from_wide(&units)
    }

    unsafe extern "system" fn callback(context: *const c_void, notification: u32, param1: usize, _param2: usize) -> u32 {
        let state = &mut *(context as *mut State);
        match notification {
            SPFILENOTIFY_FILEINCABINET => {
                if (*state.cancel).load(std::sync::atomic::Ordering::SeqCst) {
                    state.error = Some("압축 풀기를 취소했습니다".into());
                    return FILEOP_ABORT;
                }
                let info = &mut *(param1 as *mut FILE_IN_CABINET_INFO_W);
                let name = PathBuf::from(wide_to_string(info.NameInCabinet));
                // 압축 안 경로가 dest 밖을 가리키지 못하게 한다.
                if name.is_absolute() || name.components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
                    state.error = Some(format!("압축 안 경로가 이상합니다: {}", name.display()));
                    return FILEOP_SKIP;
                }
                let target = state.dest.join(&name);
                if let Some(parent) = target.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let wide: Vec<u16> = target.as_os_str().encode_wide().collect();
                if wide.len() >= info.FullTargetName.len() {
                    state.error = Some(format!("경로가 너무 깁니다: {}", target.display()));
                    return FILEOP_SKIP;
                }
                info.FullTargetName[..wide.len()].copy_from_slice(&wide);
                info.FullTargetName[wide.len()] = 0;
                FILEOP_DOIT
            }
            SPFILENOTIFY_FILEEXTRACTED => {
                state.count += 1;
                0 // NO_ERROR
            }
            _ => 0,
        }
    }

    std::fs::create_dir_all(dest).map_err(|e| format!("폴더를 만들지 못했습니다: {e}"))?;
    let cab_w: Vec<u16> = OsStr::new(cab.as_os_str()).encode_wide().chain(Some(0)).collect();
    let mut state = State { dest: dest.to_path_buf(), cancel, count: 0, error: None };
    let ok = unsafe {
        SetupIterateCabinetW(cab_w.as_ptr(), 0, Some(callback), &mut state as *mut State as *const c_void)
    };
    if let Some(err) = state.error {
        return Err(err);
    }
    if ok == 0 {
        return Err(format!("압축 풀기 실패(오류 {})", std::io::Error::last_os_error()));
    }
    Ok(state.count)
}

/// 탐색기에서 실행하듯 실행한다. POE2_Launcher.exe는 관리자 권한 실행으로 설정되어 있어
/// 일반 프로세스 생성은 실패(740)하므로, 셸 실행으로 UAC 확인을 거치게 한다.
pub fn shell_execute(exe: &Path, args: &str, dir: &Path) -> Result<(), String> {
    use std::{ffi::OsStr, os::windows::ffi::OsStrExt, ptr};
    use windows_sys::Win32::{
        Foundation::GetLastError,
        System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE},
        UI::{
            Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW},
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    };

    let wide = |s: &OsStr| s.encode_wide().chain(Some(0)).collect::<Vec<u16>>();
    let file = wide(exe.as_os_str());
    let params = wide(OsStr::new(args));
    let directory = wide(dir.as_os_str());

    unsafe {
        // 셸 실행은 COM을 쓸 수 있으므로 이 스레드를 STA로 초기화한다(이미 되어 있으면 무시).
        CoInitializeEx(ptr::null(), (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32);
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOASYNC;
        info.lpFile = file.as_ptr();
        info.lpParameters = params.as_ptr();
        info.lpDirectory = directory.as_ptr();
        info.nShow = SW_SHOWNORMAL;
        if ShellExecuteExW(&mut info) == 0 {
            let code = GetLastError();
            return Err(match code {
                1223 => "UAC 확인 창에서 취소했습니다(1223)".into(),
                _ => format!("실행 실패(오류 {code})"),
            });
        }
    }
    Ok(())
}

pub mod registry {
    use std::{ffi::OsStr, os::windows::ffi::OsStrExt, ptr};
    use windows_sys::Win32::System::Registry::{
        RegGetValueW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ,
    };

    pub enum Hive {
        CurrentUser,
        LocalMachine,
    }

    pub fn read_string(hive: Hive, key: &str, value: &str) -> Option<String> {
        let wide = |s: &str| OsStr::new(s).encode_wide().chain(Some(0)).collect::<Vec<u16>>();
        let root: HKEY = match hive {
            Hive::CurrentUser => HKEY_CURRENT_USER,
            Hive::LocalMachine => HKEY_LOCAL_MACHINE,
        };
        let (key, value) = (wide(key), wide(value));
        let mut buf = vec![0u16; 1024];
        let mut size = (buf.len() * 2) as u32;
        let status = unsafe {
            RegGetValueW(
                root,
                key.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_SZ,
                ptr::null_mut(),
                buf.as_mut_ptr().cast(),
                &mut size,
            )
        };
        if status != 0 {
            return None;
        }
        let len = (size as usize / 2).saturating_sub(1);
        let text = String::from_utf16_lossy(&buf[..len]);
        (!text.trim().is_empty()).then(|| text.trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINK: &str = "KakaogamesStarter://poe2%7Clive%7CPOE2_Launcher.exe%7CeyJhbGc.iOi-J9_x%7C87654321%7C0123456789abcdef0123456789abcdef/";

    #[test]
    fn parses_link_and_builds_launcher_args() {
        let link = StarterLink::parse(LINK).unwrap();
        assert_eq!(link.execute, "POE2_Launcher.exe");
        assert_eq!(link.launcher_args(), "-env=live --kakao eyJhbGc.iOi-J9_x 87654321");
    }

    /// 이 PC의 설치 상태에 따라 달라지므로 직접 실행할 때만: cargo test -- --ignored --nocapture
    #[test]
    #[ignore]
    fn finds_local_install_dir() {
        let dir = find_install_dir("POE2_Launcher.exe");
        println!("게임 폴더: {dir:?}");
        assert!(dir.is_some());
    }

    #[test]
    #[ignore = "인터넷에서 설치 프로그램(약 7MB)을 받는다"]
    fn downloads_game_setup() {
        let path = download_setup().expect("내려받기");
        println!("설치 프로그램: {}", path.display());
    }

    #[test]
    fn rejects_paths_and_injection() {
        let bad_exe = LINK.replace("POE2_Launcher.exe", "..%5Cevil.exe");
        assert!(StarterLink::parse(&bad_exe).is_err());
        let bad_token = LINK.replace("eyJhbGc.iOi-J9_x", "a%20--evil");
        assert!(StarterLink::parse(&bad_token).is_err());
        assert!(StarterLink::parse("KakaogamesStarter://poe2|live").is_err());
    }
}
