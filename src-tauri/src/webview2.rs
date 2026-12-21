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
}

/// 창을 만들기 전에 부른다. 필요하면 확인을 받아 고정 버전을 받고, 환경변수를 설정한다.
pub fn ensure(data_dir: &Path, log: &dyn Fn(&str)) -> Runtime {
    if let Some(folder) = std::env::var_os(ENV_FOLDER) {
        return Runtime::FromEnv(folder.to_string_lossy().into_owned());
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

    let ask = format!(
        "이 환경에는 화면 표시에 필요한 Microsoft Edge WebView2 런타임이 없습니다.\n\
         (스팀덱 Proton 환경에서는 처음 한 번 필요합니다.)\n\n\
         Microsoft 공식 고정 버전 {FIXED_VERSION}(약 {FIXED_SIZE_MB}MB)을 내려받을까요?\n\
         내려받는 동안 창이 보이지 않을 수 있습니다. 몇 분 정도 걸립니다."
    );
    if !crate::launch::ask_yes_no("POE2 런처", &ask) {
        return Runtime::Missing("사용자가 WebView2 내려받기를 취소했습니다".into());
    }
    log(&format!("WebView2 고정 버전 {FIXED_VERSION} 내려받기 시작"));
    match download_and_unpack(data_dir, &downloaded, log) {
        Ok(()) => {
            use_folder(&downloaded);
            Runtime::Fixed(downloaded)
        }
        Err(err) => {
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

fn download_and_unpack(data_dir: &Path, target: &Path, log: &dyn Fn(&str)) -> Result<(), String> {
    let work = data_dir.join("webview2").join(".download");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| format!("작업 폴더를 만들지 못했습니다: {e}"))?;
    let cab = work.join("runtime.cab");

    crate::launch::download_file(FIXED_URL, &cab)?;
    let hash = sha256_file(&cab)?;
    if hash != FIXED_SHA256 {
        return Err(format!("받은 파일의 SHA-256이 다릅니다({hash})"));
    }
    log("WebView2 내려받기 완료, SHA-256 일치. 압축을 풉니다.");

    let unpacked = work.join("files");
    let count = crate::launch::extract_cab(&cab, &unpacked)?;
    // 압축 안에는 Microsoft.WebView2.FixedVersionRuntime.<버전>.x64 폴더가 하나 들어 있다.
    let root = find_browser_root(&unpacked).ok_or("압축을 풀었지만 msedgewebview2.exe가 없습니다")?;
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("폴더를 만들지 못했습니다: {e}"))?;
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

fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|e| format!("받은 파일을 열지 못했습니다: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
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
    fn hashes_known_value() {
        let dir = std::env::temp_dir().join("poe2-launcher-test-sha");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("abc.txt");
        std::fs::write(&file, b"abc").unwrap();
        assert_eq!(
            sha256_file(&file).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore = "Microsoft에서 WebView2 고정 버전(약 417MB)을 받아 임시 폴더에 푼다"]
    fn downloads_and_unpacks_fixed_runtime() {
        let data = std::env::temp_dir().join("poe2-launcher-test-webview2");
        let target = runtime_dir(&data);
        download_and_unpack(&data, &target, &|m| println!("{m}")).expect("준비");
        assert!(target.join(BROWSER_EXE).is_file());
        let _ = std::fs::remove_dir_all(&data);
    }
}
