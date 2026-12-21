//! WebView2 런타임 준비.
//!
//! Windows에는 대개 WebView2(Evergreen)가 설치되어 있지만, 스팀덱의 Proton 환경에는 없다.
//! 설치 프로그램은 Wine에서 잘 동작하지 않으므로, Microsoft가 배포하는 고정 버전(Fixed Version)을
//! 받아 이 앱의 데이터 폴더에 풀고 `WEBVIEW2_BROWSER_EXECUTABLE_FOLDER`로 가리킨다.
//! 이 환경변수는 WebView2 로더가 환경을 만들 때 읽으므로, Tauri가 창을 만들기 전에 설정해야 한다.

use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

use sha2::{Digest, Sha256};

use std::{
    cell::Cell,
    sync::atomic::{AtomicBool, Ordering},
};

const CANCELLED: &str = "취소했습니다";

/// 받을 고정 버전. 새 버전으로 바꿀 때는 Microsoft WebView2 다운로드 페이지의 x64 .cab 주소와
/// 그 파일의 SHA-256을 함께 바꾼다(서명이 Microsoft Corporation인지도 확인).
pub const FIXED_VERSION: &str = "159.0.4402.72";
const FIXED_URL: &str = "https://msedge.sf.dl.delivery.mp.microsoft.com/filestreamingservice/files/79919857-ef64-47b5-8809-78bb08e2e537/Microsoft.WebView2.FixedVersionRuntime.159.0.4402.72.x64.cab";
const FIXED_SHA256: &str = "6b8a580170cdf6e49d984178564ab298d95069d57165627f623da4b5a2d80192";
const FIXED_SIZE_MB: u32 = 417;

const ENV_FOLDER: &str = "WEBVIEW2_BROWSER_EXECUTABLE_FOLDER";
const BROWSER_EXE: &str = "msedgewebview2.exe";
/// Evergreen WebView2 런타임의 EdgeUpdate 제품 ID.
const RUNTIME_CLIENT_KEY: &str = r"Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";

/// 어떤 WebView2를 쓰게 되었는지.
pub enum Runtime {
    /// 이미 환경변수로 지정되어 있음(스팀 실행 옵션 등).
    FromEnv(String),
    /// 설치된 Evergreen 런타임.
    Installed(String),
    /// 실행 파일 옆 webview2 폴더, 또는 받아 둔 고정 버전.
    Fixed(PathBuf),
    /// 찾지 못했고 받지도 않음. Tauri가 런타임 없음 오류를 띄운다.
    Missing(String),
    /// 다른 런처 프로세스가 지금 WebView2를 받고 있음. 이 프로세스는 끝낸다.
    Busy,
    /// 사용자가 내려받기를 거절했거나 진행 중에 취소함. 화면을 띄울 수 없으므로 이 프로세스는 끝낸다.
    Cancelled,
}

/// 창을 만들기 전에 부른다. 필요하면 확인을 받아 고정 버전을 받고, 환경변수를 설정한다.
pub fn ensure(data_dir: &Path, log: fn(&str)) -> Runtime {
    if let Some(folder) = std::env::var_os(ENV_FOLDER) {
        // 설치 스크립트나 실행 옵션이 가리키는 폴더가 지워졌으면 무시하고 아래에서 다시 찾거나 받는다.
        if Path::new(&folder).join(BROWSER_EXE).is_file() {
            return Runtime::FromEnv(folder.to_string_lossy().into_owned());
        }
        log(&format!(
            "{ENV_FOLDER}가 가리키는 폴더에 {BROWSER_EXE}가 없어 무시합니다: {}",
            folder.to_string_lossy()
        ));
        std::env::remove_var(ENV_FOLDER);
    }
    // POE2_WEBVIEW2_FIXED: 설치된 런타임이 있어도 고정 버전을 쓴다(Windows에서 스팀덱 경로를 시험할 때).
    let force_fixed = std::env::var_os("POE2_WEBVIEW2_FIXED").is_some();
    if let Some(version) = installed_version().filter(|_| !force_fixed) {
        return Runtime::Installed(version);
    }
    let bundled = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("webview2")));
    let downloaded = runtime_dir(data_dir);
    for candidate in bundled.into_iter().chain(Some(downloaded.clone())) {
        if candidate.join(BROWSER_EXE).is_file() {
            use_folder(&candidate);
            return Runtime::Fixed(candidate);
        }
    }

    // 받기는 한 프로세스만 한다. 중복 실행 방지(single-instance)는 Tauri가 시작된 뒤에야 동작하므로 따로 막는다.
    let Some(_lock) = PrepareLock::acquire() else {
        crate::launch::show_info(
            "POE2 런처",
            "다른 POE2 런처 창이 WebView2를 준비하고 있습니다.\n준비가 끝나면 그 창에서 계속 진행됩니다.",
        );
        return Runtime::Busy;
    };
    // 앞선 확인과 잠금 획득 사이에 다른 프로세스가 받기를 끝냈을 수 있다.
    if downloaded.join(BROWSER_EXE).is_file() {
        use_folder(&downloaded);
        return Runtime::Fixed(downloaded);
    }

    let ask = format!(
        "이 환경에는 화면 표시에 필요한 Microsoft Edge WebView2 런타임이 없습니다.\n\
         (스팀덱 Proton 환경에서는 처음 한 번 필요합니다.)\n\n\
         Microsoft 공식 고정 버전 {FIXED_VERSION}(약 {FIXED_SIZE_MB}MB)을 내려받을까요?\n\
         내려받는 동안 진행 상황 창이 뜹니다. 몇 분 정도 걸립니다."
    );
    if !crate::launch::ask_yes_no("POE2 런처", &ask) {
        log("WebView2 내려받기를 사용자가 거절했습니다.");
        return Runtime::Cancelled;
    }
    log(&format!("WebView2 고정 버전 {FIXED_VERSION} 내려받기 시작"));
    let (work_data, work_target) = (data_dir.to_path_buf(), downloaded.clone());
    let result = crate::progress::run(
        "POE2 런처 - WebView2 준비",
        "WebView2 내려받기를 시작합니다...",
        move |reporter, cancel| download_and_unpack(&work_data, &work_target, log, &|text| reporter.set(text), cancel),
    );
    match result {
        Ok(()) => {
            use_folder(&downloaded);
            Runtime::Fixed(downloaded)
        }
        Err(err) => {
            // 취소하거나 실패하면 받던 파일과 풀던 폴더를 남기지 않는다.
            let _ = std::fs::remove_dir_all(data_dir.join("webview2").join(".download"));
            if crate::progress::cancel_requested() {
                // 사용자가 창을 닫아 취소한 것이므로 오류로 알리지 않는다.
                log(&format!("WebView2 준비를 사용자가 취소했습니다({err})."));
                return Runtime::Cancelled;
            }
            log(&format!("WebView2 준비 실패: {err}"));
            crate::launch::show_error(
                "POE2 런처",
                &format!("WebView2를 준비하지 못했습니다.\n\n{err}\n\n로그를 확인하세요."),
            );
            Runtime::Missing(err)
        }
    }
}

fn runtime_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("webview2").join(FIXED_VERSION)
}

fn use_folder(folder: &Path) {
    // 아직 다른 스레드가 없을 때(창을 만들기 전) 부르므로 안전하다.
    std::env::set_var(ENV_FOLDER, folder);
}

/// 설치된 Evergreen 런타임 버전. 시스템 전체 설치와 사용자 설치를 모두 본다.
fn installed_version() -> Option<String> {
    use crate::launch::registry::{read_string, Hive};
    [
        (Hive::LocalMachine, format!(r"SOFTWARE\WOW6432Node\{RUNTIME_CLIENT_KEY}")),
        (Hive::LocalMachine, format!(r"SOFTWARE\{RUNTIME_CLIENT_KEY}")),
        (Hive::CurrentUser, format!(r"Software\{RUNTIME_CLIENT_KEY}")),
    ]
    .into_iter()
    .filter_map(|(hive, key)| read_string(hive, &key, "pv"))
    .find(|version| !version.is_empty() && version != "0.0.0.0")
}

/// 받는 중 문구. 창을 닫으면 취소된다는 안내를 함께 보여 준다.
fn progress_text(received: u64, total: Option<u64>) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    let done = received as f64 / MB;
    let line = match total {
        Some(total) if total > 0 => {
            format!("{done:.0} / {:.0} MB ({}%)", total as f64 / MB, received * 100 / total)
        }
        _ => format!("{done:.0} MB"),
    };
    format!("Microsoft WebView2 고정 버전 {FIXED_VERSION}을 내려받는 중입니다.\n\n{line}\n\n창을 닫으면 내려받기를 취소합니다.")
}

fn download_and_unpack(
    data_dir: &Path,
    target: &Path,
    log: fn(&str),
    report: &dyn Fn(&str),
    cancel: &AtomicBool,
) -> Result<(), String> {
    let work = data_dir.join("webview2").join(".download");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| format!("작업 폴더를 만들지 못했습니다: {e}"))?;
    let cab = work.join("runtime.cab");

    // 문구는 1%마다, 로그는 10%마다(전체 크기를 모르면 50MB마다) 남긴다.
    let last_percent = Cell::new(u64::MAX);
    let last_logged = Cell::new(u64::MAX);
    crate::launch::download_file(
        FIXED_URL,
        &cab,
        &|received, total| {
            let percent = total.filter(|&t| t > 0).map_or(received >> 20, |t| received * 100 / t);
            if percent != last_percent.get() {
                last_percent.set(percent);
                report(&progress_text(received, total));
            }
            let step = if total.is_some() { percent / 10 } else { (received >> 20) / 50 };
            if step != last_logged.get() {
                last_logged.set(step);
                match total {
                    Some(_) => log(&format!("WebView2 내려받는 중: {percent}% ({} MB)", received >> 20)),
                    None => log(&format!("WebView2 내려받는 중: {} MB", received >> 20)),
                }
            }
        },
        cancel,
    )?;
    report("받은 파일을 확인하는 중입니다(SHA-256)...");
    let hash = sha256_file(&cab, cancel)?;
    if hash != FIXED_SHA256 {
        return Err(format!("받은 파일의 SHA-256이 다릅니다({hash})"));
    }
    log("WebView2 내려받기 완료, SHA-256 일치. 압축을 풉니다.");
    report("압축을 푸는 중입니다...");

    let unpacked = work.join("files");
    let count = crate::launch::extract_cab(&cab, &unpacked, cancel)?;
    // 압축 안에는 Microsoft.WebView2.FixedVersionRuntime.<버전>.x64 폴더가 하나 들어 있다.
    let root = find_browser_root(&unpacked).ok_or("압축을 풀었지만 msedgewebview2.exe가 없습니다")?;
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("폴더를 만들지 못했습니다: {e}"))?;
    }
    // 여기까지 와서 취소하면 받은 런타임을 자리에 두지 않는다.
    if cancel.load(Ordering::SeqCst) {
        return Err(CANCELLED.into());
    }
    let _ = std::fs::remove_dir_all(target);
    std::fs::rename(&root, target).map_err(|e| format!("런타임 폴더를 옮기지 못했습니다: {e}"))?;
    let _ = std::fs::remove_dir_all(&work);
    log(&format!("WebView2 준비 완료: 파일 {count}개 → {}", target.display()));
    Ok(())
}

fn find_browser_root(dir: &Path) -> Option<PathBuf> {
    if dir.join(BROWSER_EXE).is_file() {
        return Some(dir.to_path_buf());
    }
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .find(|path| path.join(BROWSER_EXE).is_file())
}

fn sha256_file(path: &Path, cancel: &AtomicBool) -> Result<String, String> {
    let mut file = File::open(path).map_err(|e| format!("받은 파일을 열지 못했습니다: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        if cancel.load(Ordering::SeqCst) {
            return Err(CANCELLED.into());
        }
        let n = file.read(&mut buf).map_err(|e| format!("받은 파일을 읽지 못했습니다: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_script_pins_the_same_runtime() {
        let script = include_str!("../../scripts/steamdeck-install.sh");
        assert!(script.contains(&format!("WEBVIEW2_VERSION=\"{FIXED_VERSION}\"")), "버전");
        assert!(script.contains(&format!("WEBVIEW2_URL=\"{FIXED_URL}\"")), "주소");
        assert!(script.contains(&format!("WEBVIEW2_SHA256=\"{FIXED_SHA256}\"")), "SHA-256");
        // 스크립트가 가리키는 "런처가 받아 두는 폴더"도 앱 식별자(데이터 폴더 이름)와 같아야 한다.
        let conf = include_str!("../tauri.conf.json");
        let identifier = conf
            .split("\"identifier\":")
            .nth(1)
            .and_then(|rest| rest.split('"').nth(1))
            .expect("tauri.conf.json의 identifier");
        assert!(
            script.contains(&format!(r"AppData\\Local\\{identifier}\\webview2\\")),
            "런처 데이터 폴더({identifier})"
        );
    }

    #[test]
    fn hashes_known_value() {
        let dir = std::env::temp_dir().join("poe2-launcher-test-sha");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("abc.txt");
        std::fs::write(&file, b"abc").unwrap();
        let cancel = AtomicBool::new(false);
        assert_eq!(
            sha256_file(&file, &cancel).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn hashing_stops_when_cancelled() {
        let dir = std::env::temp_dir().join("poe2-launcher-test-sha-cancel");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("abc.txt");
        std::fs::write(&file, b"abc").unwrap();
        let cancel = AtomicBool::new(true);
        assert_eq!(sha256_file(&file, &cancel).unwrap_err(), CANCELLED);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn progress_text_shows_size_and_percent() {
        const MB: u64 = 1024 * 1024;
        assert!(progress_text(208 * MB, Some(416 * MB)).contains("208 / 416 MB (50%)"));
        assert!(progress_text(0, Some(416 * MB)).contains("0 / 416 MB (0%)"));
        // 전체 크기를 모르거나 0이면 받은 크기만 보여 준다.
        assert!(progress_text(100 * MB, None).contains("\n100 MB\n"));
        assert!(progress_text(100 * MB, Some(0)).contains("\n100 MB\n"));
    }

    #[test]
    fn prepare_lock_allows_one_holder_at_a_time() {
        let first = PrepareLock::acquire().expect("처음에는 잡힌다");
        assert!(PrepareLock::acquire().is_none(), "잡혀 있는 동안에는 못 잡는다");
        drop(first);
        assert!(PrepareLock::acquire().is_some(), "놓은 뒤에는 다시 잡힌다");
    }

    #[test]
    #[ignore = "Microsoft에서 WebView2 고정 버전(약 417MB)을 받아 임시 폴더에 푼다"]
    fn downloads_and_unpacks_fixed_runtime() {
        let data = std::env::temp_dir().join("poe2-launcher-test-webview2");
        let target = runtime_dir(&data);
        let cancel = AtomicBool::new(false);
        download_and_unpack(&data, &target, |m| println!("{m}"), &|_| {}, &cancel).expect("준비");
        assert!(target.join(BROWSER_EXE).is_file());
        let _ = std::fs::remove_dir_all(&data);
    }
}

/// WebView2 받기를 한 프로세스만 하도록 잡는 이름 있는 뮤텍스. 놓으면 다른 프로세스가 잡을 수 있다.
struct PrepareLock(windows_sys::Win32::Foundation::HANDLE);

impl PrepareLock {
    const NAME: &str = "poe2-launcher-webview2-prepare";

    fn acquire() -> Option<Self> {
        use windows_sys::Win32::{
            Foundation::{CloseHandle, GetLastError, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS},
            System::Threading::CreateMutexW,
        };
        let name: Vec<u16> = Self::NAME.encode_utf16().chain(Some(0)).collect();
        unsafe {
            let handle = CreateMutexW(std::ptr::null(), 1, name.as_ptr());
            if handle.is_null() {
                // 관리자 권한으로 실행된 다른 런처가 잡고 있으면 열 권한이 없어 실패한다. 이때도 준비 중인 것이다.
                if GetLastError() == ERROR_ACCESS_DENIED {
                    return None;
                }
                // 그 밖의 이유로 못 만들면 막지 않고 진행한다(받기 자체는 할 수 있으므로).
                return Some(Self(handle));
            }
            if GetLastError() == ERROR_ALREADY_EXISTS {
                CloseHandle(handle);
                return None;
            }
            Some(Self(handle))
        }
    }
}

impl Drop for PrepareLock {
    fn drop(&mut self) {
        use windows_sys::Win32::{Foundation::CloseHandle, System::Threading::ReleaseMutex};
        if !self.0.is_null() {
            unsafe {
                ReleaseMutex(self.0);
                CloseHandle(self.0);
            }
        }
    }
}
