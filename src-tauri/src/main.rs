// POE2 카카오 런처 시제품.
// 카카오 POE2 홈페이지를 띄우고, 게임 시작 버튼이 여는 kakaogamesstarter:// 링크를
// 가로채 그 내용을 로그에 남긴다. 게임은 아직 실행하지 않는다.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::{
    fs::{File, OpenOptions},
    io::Write,
    path::Path,
    sync::{Mutex, OnceLock},
    time::{SystemTime, UNIX_EPOCH},
};

use tauri::{AppHandle, Manager, Url, WebviewUrl, WebviewWindowBuilder};

const START_URL: &str = "https://pathofexile2.kakaogames.com/main";
const STARTER_SCHEME: &str = "kakaogamesstarter";
const FIELD_NAMES: [&str; 5] = ["gameCode", "gameStatus", "execute", "token", "userCode"];
const SECRET_FIELDS: [&str; 2] = ["token", "userCode"];

// on_navigation은 현재 창의 이동만 받는다. 페이지가 새 창(window.open, target=_blank)으로
// 스타터 링크를 열면 놓치므로, 그 경우를 현재 창 이동으로 바꾼다.
const INIT_SCRIPT: &str = r#"
(() => {
  const isStarter = (url) =>
    typeof url === 'string' && url.trim().toLowerCase().startsWith('kakaogamesstarter:');
  const open = window.open;
  window.open = function (url, ...rest) {
    if (isStarter(url)) {
      window.location.href = url;
      return null;
    }
    return open.call(window, url, ...rest);
  };
  document.addEventListener('click', (event) => {
    const link = event.target instanceof Element ? event.target.closest('a[href]') : null;
    if (link && isStarter(link.getAttribute('href'))) {
      event.preventDefault();
      window.location.href = link.getAttribute('href');
    }
  }, true);
})();
"#;

static LOG: OnceLock<Mutex<File>> = OnceLock::new();

fn log(message: &str) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let line = format!("[{secs}] {message}");
    println!("{line}");
    if let Some(file) = LOG.get() {
        if let Ok(mut file) = file.lock() {
            let _ = writeln!(file, "{line}");
        }
    }
}

fn open_log(path: &Path) -> std::io::Result<()> {
    let file = OpenOptions::new().create(true).append(true).open(path)?;
    let _ = LOG.set(Mutex::new(file));
    Ok(())
}

/// 토큰처럼 로그인 권한이 되는 값은 길이와 앞 두 글자만 남긴다.
fn mask(value: &str) -> String {
    let head: String = value.chars().take(2).collect();
    format!("<{}자, {head}…>", value.chars().count())
}

/// kakaogamesstarter://gameCode|gameStatus|execute|token|userCode 를 필드별로 풀어 쓴다.
fn describe_starter_link(raw: &str) -> String {
    let body = raw.split_once("://").map(|(_, rest)| rest).unwrap_or(raw);
    let decoded = percent_encoding::percent_decode_str(body).decode_utf8_lossy();
    let fields: Vec<&str> = decoded.trim_end_matches('/').split('|').collect();

    let mut lines = vec![format!("필드 {}개", fields.len())];
    for (index, value) in fields.iter().enumerate() {
        let name = FIELD_NAMES.get(index).copied().unwrap_or("(추가 필드)");
        // 이름을 모르는 추가 필드도 비밀일 수 있으니 가린다.
        let shown = if SECRET_FIELDS.contains(&name) || index >= FIELD_NAMES.len() {
            mask(value)
        } else {
            value.to_string()
        };
        lines.push(format!("  [{index}] {name} = {shown}"));
    }
    lines.join("\n")
}

fn on_navigation(app: &AppHandle, url: &Url) -> bool {
    if url.scheme().eq_ignore_ascii_case(STARTER_SCHEME) {
        log(&format!("스타터 링크를 가로챘습니다.\n{}", describe_starter_link(url.as_str())));
        let app = app.clone();
        // 이동 처리 콜백 안에서 창을 직접 바꾸지 않고 다른 스레드에 맡긴다.
        std::thread::spawn(move || {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_title("POE2 런처 시제품 - 스타터 링크 수신됨 (로그 확인)");
            }
        });
        return false;
    }
    // 쿼리에 로그인 정보가 실릴 수 있으므로 주소의 호스트와 경로만 남긴다.
    log(&format!(
        "이동: {}://{}{}",
        url.scheme(),
        url.host_str().unwrap_or(""),
        url.path()
    ));
    true
}

/// 스팀덱(Proton) 시험 때 어떤 환경에서 돌았는지 알 수 있게 남긴다.
fn log_environment(app: &AppHandle) {
    let wine_vars: Vec<&str> = ["WINEPREFIX", "WINELOADER", "STEAM_COMPAT_DATA_PATH", "SteamDeck"]
        .into_iter()
        .filter(|name| std::env::var_os(name).is_some())
        .collect();
    log(&format!(
        "시작: 버전 {}, WebView2 {}, Wine 환경변수 {:?}, Z:\\proc 존재 {}",
        env!("CARGO_PKG_VERSION"),
        tauri::webview_version().unwrap_or_else(|e| format!("확인 실패({e})")),
        wine_vars,
        Path::new("Z:\\proc\\version").exists(),
    ));
    if let Ok(dir) = app.path().app_local_data_dir() {
        log(&format!("WebView 데이터 폴더: {}", dir.display()));
    }
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let log_dir = app.path().app_log_dir()?;
            std::fs::create_dir_all(&log_dir)?;
            open_log(&log_dir.join("poc.log"))?;
            log_environment(app.handle());

            let handle = app.handle().clone();
            WebviewWindowBuilder::new(app, "main", WebviewUrl::External(START_URL.parse()?))
                .title("POE2 런처 시제품")
                .inner_size(1280.0, 800.0)
                .initialization_script(INIT_SCRIPT)
                .on_navigation(move |url| on_navigation(&handle, url))
                .build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("Tauri 앱을 실행하지 못했습니다");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_secret_fields() {
        let text = describe_starter_link(
            "kakaogamesstarter://POE2%7CLIVE%7CPathOfExile_x64_KG.exe%7Cabcdef123%7Cuser42",
        );
        assert!(text.contains("필드 5개"));
        assert!(text.contains("execute = PathOfExile_x64_KG.exe"));
        assert!(!text.contains("abcdef123"));
        assert!(!text.contains("user42"));
        assert!(text.contains("token = <9자, ab…>"));
    }

    #[test]
    fn masks_unknown_extra_fields() {
        let text = describe_starter_link("kakaogamesstarter://a|b|c|d|e|secret");
        assert!(!text.contains("secret"));
    }
}
