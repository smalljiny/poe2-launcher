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

mod registry {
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

    const LINK: &str = "KakaogamesStarter://poe2%7Clive%7CPOE2_Launcher.exe%7CeyJhbGc.iOi-J9_x%7C26123456%7Cc1aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/";

    #[test]
    fn parses_link_and_builds_launcher_args() {
        let link = StarterLink::parse(LINK).unwrap();
        assert_eq!(link.execute, "POE2_Launcher.exe");
        assert_eq!(link.launcher_args(), "-env=live --kakao eyJhbGc.iOi-J9_x 26123456");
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
    fn rejects_paths_and_injection() {
        let bad_exe = LINK.replace("POE2_Launcher.exe", "..%5Cevil.exe");
        assert!(StarterLink::parse(&bad_exe).is_err());
        let bad_token = LINK.replace("eyJhbGc.iOi-J9_x", "a%20--evil");
        assert!(StarterLink::parse(&bad_token).is_err());
        assert!(StarterLink::parse("KakaogamesStarter://poe2|live").is_err());
    }
}
