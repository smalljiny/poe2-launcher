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

/// 오류 안내 창.
pub fn show_error(title: &str, text: &str) {
    use std::{ffi::OsStr, os::windows::ffi::OsStrExt, ptr};
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK, MB_TOPMOST};
    let wide = |s: &str| OsStr::new(s).encode_wide().chain(Some(0)).collect::<Vec<u16>>();
    let (text, title) = (wide(text), wide(title));
    unsafe {
        MessageBoxW(ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR | MB_TOPMOST);
    }
}

/// 설치 프로그램을 임시 폴더에 받는다.
pub fn download_setup() -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join("poe2-launcher");
    std::fs::create_dir_all(&dir).map_err(|err| format!("임시 폴더를 만들지 못했습니다: {err}"))?;
    let target = dir.join("PathOfExile2_Setup.exe");
    download_file(SETUP_URL, &target)?;
    Ok(target)
}

/// 주소의 파일을 target에 받는다(Windows와 Wine 모두에 있는 urlmon 사용).
/// urlmon은 받은 파일을 인터넷 캐시에도 남기므로, 큰 파일이 두 번 자리를 차지하지 않게 캐시 항목을 지운다.
pub fn download_file(url: &str, target: &Path) -> Result<(), String> {
    use std::{ffi::OsStr, os::windows::ffi::OsStrExt, ptr};
    use windows_sys::Win32::{
        Networking::WinInet::DeleteUrlCacheEntryW, System::Com::Urlmon::URLDownloadToFileW,
    };
    let _ = std::fs::remove_file(target);
    let wide = |s: &OsStr| s.encode_wide().chain(Some(0)).collect::<Vec<u16>>();
    let url_w = wide(OsStr::new(url));
    let file = wide(target.as_os_str());
    let hr = unsafe { URLDownloadToFileW(ptr::null_mut(), url_w.as_ptr(), file.as_ptr(), 0, ptr::null_mut()) };
    unsafe {
        DeleteUrlCacheEntryW(url_w.as_ptr());
    }
    if hr != 0 {
        return Err(format!("내려받기 실패(HRESULT 0x{:08X})", hr as u32));
    }
    let size = std::fs::metadata(target).map(|m| m.len()).unwrap_or(0);
    if size < 1_000_000 {
        return Err(format!("받은 파일이 너무 작습니다({size}바이트)"));
    }
    Ok(())
}

/// .cab 압축을 dest 아래에 푼다(setupapi 사용, Wine에도 있음). 푼 파일 수를 돌려준다.
pub fn extract_cab(cab: &Path, dest: &Path) -> Result<usize, String> {
    use std::{
        ffi::{c_void, OsStr, OsString},
        os::windows::ffi::{OsStrExt, OsStringExt},
    };
    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
        SetupIterateCabinetW, FILEOP_DOIT, FILEOP_SKIP, FILE_IN_CABINET_INFO_W,
        SPFILENOTIFY_FILEEXTRACTED, SPFILENOTIFY_FILEINCABINET,
    };

    struct State {
        dest: PathBuf,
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
    let mut state = State { dest: dest.to_path_buf(), count: 0, error: None };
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
