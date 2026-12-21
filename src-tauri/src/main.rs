// POE2 카카오 런처.
// 카카오 POE2 홈페이지를 띄우고, 게임 시작 버튼이 여는 kakaogamesstarter:// 링크를
// 가로채 카카오 스타터 대신 POE2_Launcher.exe를 직접 실행한 뒤 종료한다.
// 환경변수 POE2_DRY_RUN을 설정하면 실행하지 않고 로그만 남긴다.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod launch;
mod progress;
mod webview2;

use std::{
    fs::{File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        Mutex, OnceLock,
    },
    time::{SystemTime, UNIX_EPOCH},
};

use tauri::{
    webview::{NewWindowFeatures, NewWindowResponse},
    AppHandle, Manager, Url, WebviewUrl, WebviewWindowBuilder, Wry,
};

const START_URL: &str = "https://pathofexile2.kakaogames.com/main";
const STARTER_SCHEME: &str = "kakaogamesstarter";
const FIELD_NAMES: [&str; 5] = ["gameCode", "gameStatus", "execute", "token", "userCode"];
const SECRET_FIELDS: [&str; 2] = ["token", "userCode"];

// 진단(inject.js)과 클릭 자동화(automation.js)를 모든 카카오 창에 함께 주입한다.
const INIT_SCRIPT: &str = concat!(include_str!("inject.js"), "\n", include_str!("automation.js"));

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

fn is_starter_link(value: &str) -> bool {
    value
        .trim()
        .get(..STARTER_SCHEME.len() + 1)
        .is_some_and(|head| head.eq_ignore_ascii_case(&format!("{STARTER_SCHEME}:")))
}

fn starter_link_received(app: &AppHandle, via: &str, raw: &str) {
    log(&format!(
        "스타터 링크를 받았습니다({via}).\n{}",
        describe_starter_link(raw)
    ));
    let link = match launch::StarterLink::parse(raw) {
        Ok(link) => link,
        Err(err) => {
            log(&format!("스타터 링크를 해석하지 못했습니다: {err}"));
            set_main_title(app, "스타터 링크 해석 실패 (로그 확인)");
            return;
        }
    };
    if std::env::var_os("POE2_DRY_RUN").is_some() {
        log("POE2_DRY_RUN이 설정되어 있어 게임을 실행하지 않습니다.");
        set_main_title(app, "스타터 링크 수신됨 - 실행 안 함 (DRY RUN)");
        return;
    }
    // 페이지가 링크를 두 번 열 수 있으므로 한 번만 실행한다.
    if LAUNCHING.swap(true, Ordering::SeqCst) {
        log("이미 실행 중이라 이번 링크는 무시합니다.");
        return;
    }
    let app = app.clone();
    // 이동 처리 콜백을 막지 않도록, 그리고 UAC 확인을 기다리는 동안 다른 스레드에서 실행한다.
    std::thread::spawn(move || {
        set_main_title(&app, "게임 런처를 실행하는 중...");
        let Some(dir) = launch::find_install_dir(&link.execute) else {
            log(&format!("게임 폴더에서 {}을(를) 찾지 못했습니다.", link.execute));
            offer_game_setup(&app);
            LAUNCHING.store(false, Ordering::SeqCst);
            return;
        };
        let exe = dir.join(&link.execute);
        log(&format!("실행: {} -env={} --kakao <가림> <가림>", exe.display(), link.game_status));
        match launch::shell_execute(&exe, &link.launcher_args(), &dir) {
            Ok(()) => {
                log("게임 런처를 실행했습니다.");
                quit_after_cookie_commit(&app);
            }
            Err(err) => {
                log(&format!("게임 런처 실행 실패: {err}"));
                set_main_title(&app, "게임 런처 실행 실패 (로그 확인)");
                LAUNCHING.store(false, Ordering::SeqCst);
            }
        }
    });
}

/// 게임이 설치되어 있지 않으면(스팀덱의 새 Proton 환경 등) 공식 설치 프로그램을 받아 실행할지 묻는다.
/// 설치는 이 런처와 같은 Windows(Proton) 환경에 되므로, 끝나면 런처를 다시 실행하면 된다.
fn offer_game_setup(app: &AppHandle) {
    // 게임 시작 팝업은 실행 결과를 기다리며 로딩 화면에 머무르므로 닫는다.
    for (label, window) in app.webview_windows() {
        if label != "main" {
            let _ = window.destroy();
        }
    }
    set_main_title(app, "게임이 설치되어 있지 않음");
    let ask = "이 환경에 Path of Exile 2(카카오게임즈)가 설치되어 있지 않습니다.\n\n\
               카카오게임즈 공식 설치 프로그램(PathOfExile2_Setup.exe)을 내려받아 실행할까요?\n\
               설치가 끝나면 이 런처를 다시 실행하세요.";
    if !launch::ask_yes_no("POE2 런처", ask) {
        log("게임 설치를 사용자가 취소했습니다.");
        return;
    }
    set_main_title(app, "설치 프로그램을 내려받는 중...");
    log(&format!("설치 프로그램 내려받기: {}", launch::SETUP_URL));
    let setup = match launch::download_setup() {
        Ok(path) => path,
        Err(err) => {
            log(&format!("설치 프로그램 내려받기 실패: {err}"));
            set_main_title(app, "설치 프로그램 내려받기 실패 (로그 확인)");
            return;
        }
    };
    let dir = setup.parent().map(Path::to_path_buf).unwrap_or_default();
    match launch::shell_execute(&setup, "", &dir) {
        Ok(()) => {
            log("설치 프로그램을 실행했습니다.");
            set_main_title(app, "설치가 끝나면 런처를 다시 실행하세요");
        }
        Err(err) => {
            log(&format!("설치 프로그램 실행 실패: {err}"));
            set_main_title(app, "설치 프로그램 실행 실패 (로그 확인)");
        }
    }
}

static LAUNCHING: AtomicBool = AtomicBool::new(false);
static QUITTING: AtomicBool = AtomicBool::new(false);

/// WebView2(Chromium)는 쿠키를 약 30초마다 모아서 디스크에 기록하고, 이를 앞당기는 API가 없다.
/// 로그인 직후 바로 종료하면 "로그인 상태 유지" 쿠키가 사라지므로, 창은 바로 숨기되
/// 프로세스는 기록 주기가 지날 때까지 기다렸다가 끝낸다.
const COOKIE_COMMIT_WAIT: std::time::Duration = std::time::Duration::from_secs(31);

/// 종료 예약마다 번호를 매겨, 취소된 예약의 대기 스레드가 나중에 앱을 끄지 않게 한다.
static QUIT_GENERATION: AtomicU64 = AtomicU64::new(0);

fn quit_after_cookie_commit(app: &AppHandle) {
    if QUITTING.swap(true, Ordering::SeqCst) {
        return;
    }
    let generation = QUIT_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    for window in app.webview_windows().values() {
        let _ = window.hide();
    }
    log(&format!(
        "창을 숨겼습니다. 쿠키가 디스크에 기록되도록 {}초 뒤 종료합니다.",
        COOKIE_COMMIT_WAIT.as_secs()
    ));
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(COOKIE_COMMIT_WAIT);
        if QUITTING.load(Ordering::SeqCst) && QUIT_GENERATION.load(Ordering::SeqCst) == generation {
            log("종료합니다.");
            app.exit(0);
        }
    });
}

/// 런처를 또 실행하면 새 프로세스 대신 이 함수가 불린다(tauri-plugin-single-instance).
/// 창이 떠 있으면 앞으로 가져오고, 게임 실행 뒤 종료를 기다리는 중이면 종료를 취소하고 다시 보여 준다.
fn on_second_instance(app: &AppHandle, args: &[String]) {
    let Some(main) = app.get_webview_window("main") else {
        return;
    };
    if QUITTING.swap(false, Ordering::SeqCst) {
        // 게임을 시작하려고 다시 실행한 것이므로 새로 연 홈페이지에서 한 번 더 자동 시작한다.
        AUTO_START_PENDING.store(!is_manual(args), Ordering::SeqCst);
        QUIT_GENERATION.fetch_add(1, Ordering::SeqCst);
        LAUNCHING.store(false, Ordering::SeqCst);
        log("런처를 다시 실행해서 종료를 취소하고 창을 다시 엽니다.");
        // 숨겨 둔 팝업은 지난 게임 시작 때의 것이므로 닫는다.
        for (label, window) in app.webview_windows() {
            if label != "main" {
                let _ = window.destroy();
            }
        }
        set_main_title(app, "다시 시작");
        if let Ok(url) = START_URL.parse() {
            let _ = main.navigate(url);
        }
    } else {
        log("런처가 이미 실행 중이라 기존 창을 앞으로 가져옵니다.");
    }
    let _ = main.unminimize();
    let _ = main.show();
    let _ = main.set_focus();
}

/// 홈페이지의 게임 시작 버튼을 자동으로 누를 차례인지. 실행 한 번(또는 되살리기 한 번)에 한 번만 참이다.
static AUTO_START_PENDING: AtomicBool = AtomicBool::new(false);

/// `--manual`로 실행하면 시작 버튼을 자동으로 누르지 않는다.
fn is_manual(args: &[String]) -> bool {
    args.iter().any(|arg| arg == "--manual")
}

/// automation.js가 홈페이지에서 부른다. 처음 한 번만 true를 돌려준다.
#[tauri::command]
fn take_autostart(webview: tauri::WebviewWindow) -> bool {
    if webview.label() != "main" {
        return false;
    }
    let take = AUTO_START_PENDING.swap(false, Ordering::SeqCst);
    if take {
        log("게임 시작 버튼을 자동으로 누릅니다.");
    }
    take
}

fn set_main_title(app: &AppHandle, status: &str) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_title(&format!("POE2 런처 - {status}"));
    }
}

/// 주입 스크립트가 보내는 진단 로그. 원격 페이지가 부르므로 길이를 제한하고,
/// 스타터 링크가 섞여 오면 원문 대신 가린 내용을 남긴다.
#[tauri::command]
fn page_log(app: AppHandle, kind: String, detail: String) {
    let kind: String = kind.chars().take(32).collect();
    let detail: String = detail.chars().take(2000).collect();
    if is_starter_link(&detail) {
        starter_link_received(&app, &format!("페이지 {kind}"), &detail);
    } else if detail.to_ascii_lowercase().contains("kakaogamesstarter:") {
        log(&format!("[페이지 {kind}] (스타터 링크가 섞인 값, {}자 - 생략)", detail.len()));
    } else {
        log(&format!("[페이지 {kind}] {detail}"));
    }
}

fn on_navigation(app: &AppHandle, url: &Url) -> bool {
    if url.scheme().eq_ignore_ascii_case(STARTER_SCHEME) {
        starter_link_received(app, "on_navigation", url.as_str());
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

static POPUP_COUNT: AtomicUsize = AtomicUsize::new(0);

/// 메인 창과 팝업 창에 같은 주입 스크립트, 링크 가로채기, 팝업 처리를 건다.
fn kakao_window<'a>(
    app: &'a AppHandle,
    label: &str,
    url: WebviewUrl,
) -> WebviewWindowBuilder<'a, Wry, AppHandle> {
    let nav_app = app.clone();
    let popup_app = app.clone();
    WebviewWindowBuilder::new(app, label, url)
        .initialization_script(INIT_SCRIPT)
        .on_navigation(move |url| on_navigation(&nav_app, url))
        .on_new_window(move |url, features| open_popup(&popup_app, url, features))
}

/// 게임 시작 버튼은 pubsvc.kakaogames.com/gamestart/poe2.html 팝업을 열고,
/// 그 팝업이 스타터 링크를 연다. 기본 설정은 새 창을 막으므로 직접 만들어 준다.
/// 같은 WebView2 환경을 쓰므로 로그인 쿠키를 공유한다.
fn open_popup(app: &AppHandle, url: Url, features: NewWindowFeatures) -> NewWindowResponse<Wry> {
    if is_starter_link(url.as_str()) {
        starter_link_received(app, "on_new_window", url.as_str());
        return NewWindowResponse::Deny;
    }
    log(&format!(
        "새 창: {}://{}{}",
        url.scheme(),
        url.host_str().unwrap_or(""),
        url.path()
    ));
    let label = format!("popup-{}", POPUP_COUNT.fetch_add(1, Ordering::Relaxed));
    let blank = WebviewUrl::External("about:blank".parse().expect("about:blank"));
    match kakao_window(app, &label, blank)
        .title("POE2 런처 - 팝업")
        .window_features(features)
        .build()
    {
        Ok(window) => NewWindowResponse::Create { window },
        Err(err) => {
            log(&format!("새 창을 만들지 못했습니다: {err}"));
            NewWindowResponse::Deny
        }
    }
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

/// 카카오 홈페이지는 화면이 좁으면 게임 시작 버튼이 없는 모바일 배치로 바뀐다.
/// 창 너비가 이보다 좁으면(스팀덱 1280x800 등) 페이지를 축소해 PC 배치를 유지한다.
const DESKTOP_LAYOUT_WIDTH: f64 = 1600.0;

fn fit_zoom(window: &tauri::WebviewWindow) {
    let (Ok(size), Ok(scale)) = (window.inner_size(), window.scale_factor()) else {
        return;
    };
    let width = size.width as f64 / scale;
    if width <= 0.0 {
        return; // 최소화
    }
    let zoom = (width / DESKTOP_LAYOUT_WIDTH).min(1.0);
    let _ = window.set_zoom(zoom);
}

/// 시제품 시절 식별자(local.poe2-launcher-poc)의 데이터 폴더를 새 식별자 폴더로 옮긴다.
/// WebView2 프로필(로그인 쿠키)이 이 안에 있어서, 옮기지 않으면 다시 로그인해야 한다.
const PROTOTYPE_DATA_DIR: &str = "local.poe2-launcher-poc";

fn migrate_prototype_data(data_dir: &Path) -> Option<String> {
    let old = data_dir.parent()?.join(PROTOTYPE_DATA_DIR);
    if data_dir.exists() || !old.is_dir() {
        return None;
    }
    Some(match std::fs::rename(&old, data_dir) {
        Ok(()) => format!("이전 데이터 폴더를 옮겼습니다: {} → {}", old.display(), data_dir.display()),
        Err(err) => format!("이전 데이터 폴더를 옮기지 못했습니다({err}). 다시 로그인해야 할 수 있습니다."),
    })
}

/// Tauri가 쓰는 것과 같은 데이터 폴더(%LOCALAPPDATA%\<식별자>). 창을 만들기 전 준비에 쓴다.
fn local_data_dir(identifier: &str) -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|dir| PathBuf::from(dir).join(identifier))
}

/// 창을 만들기 전에 할 일: 이전 데이터 폴더 옮기기, 로그 열기, WebView2 런타임 준비.
fn prepare(identifier: &str) {
    let Some(data_dir) = local_data_dir(identifier) else {
        return;
    };
    let migrated = migrate_prototype_data(&data_dir);
    let log_dir = data_dir.join("logs");
    if std::fs::create_dir_all(&log_dir).is_ok() {
        let _ = open_log(&log_dir.join("launcher.log"));
    }
    if let Some(result) = migrated {
        log(&result);
    }
    let runtime = match webview2::ensure(&data_dir, log) {
        webview2::Runtime::FromEnv(folder) => format!("환경변수로 지정된 고정 버전({folder})"),
        webview2::Runtime::Installed(version) => format!("설치된 런타임 {version}"),
        webview2::Runtime::Fixed(folder) => format!("고정 버전({})", folder.display()),
        webview2::Runtime::Missing(reason) => format!("없음 - {reason}"),
        webview2::Runtime::Cancelled => {
            log("WebView2가 없어 화면을 띄울 수 없으므로 끝냅니다.");
            std::process::exit(0);
        }
        webview2::Runtime::Busy => {
            log("다른 런처 프로세스가 WebView2를 준비하고 있어 이 프로세스는 끝냅니다.");
            std::process::exit(0);
        }
    };
    log(&format!("WebView2: {runtime}"));
}

fn main() {
    let context: tauri::Context<tauri::Wry> = tauri::generate_context!();
    prepare(&context.config().identifier);
    tauri::Builder::default()
        // 중복 실행 방지. 공식 문서 권장대로 가장 먼저 등록한다.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            on_second_instance(app, &args)
        }))
        .invoke_handler(tauri::generate_handler![page_log, take_autostart])
        .setup(|app| {
            let args: Vec<String> = std::env::args().collect();
            AUTO_START_PENDING.store(!is_manual(&args), Ordering::SeqCst);
            if LOG.get().is_none() {
                let log_dir = app.path().app_log_dir()?;
                std::fs::create_dir_all(&log_dir)?;
                open_log(&log_dir.join("launcher.log"))?;
            }
            log_environment(app.handle());

            let window = kakao_window(app.handle(), "main", WebviewUrl::External(START_URL.parse()?))
                .title("POE2 런처")
                .inner_size(1280.0, 800.0)
                .build()?;
            fit_zoom(&window);
            let main_window = window.clone();
            window.on_window_event(move |event| match event {
                tauri::WindowEvent::Resized(_) => fit_zoom(&main_window),
                // X로 닫을 때도 쿠키 기록을 기다린다(게임 실행 후 종료와 같은 처리).
                tauri::WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    quit_after_cookie_commit(main_window.app_handle());
                }
                _ => {}
            });
            Ok(())
        })
        .run(context)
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
