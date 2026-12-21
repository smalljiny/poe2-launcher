fn main() {
    // 원격(카카오) 페이지가 앱 명령을 부르려면 명시적인 권한이 필요하다.
    // poc_log, poc_take_autostart에 대해 allow-* 권한을 만들고 capabilities/kakao-remote.json에서 연결한다.
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(&["poc_log", "poc_take_autostart"])),
    )
    .expect("tauri build 설정 실패");
}
