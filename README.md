# POE2 카카오 런처 시제품

가벼운 Tauri 런처를 만들 수 있는지 확인하기 위한 시제품입니다.
아래 세 가지를 확인합니다.

1. Tauri(WebView2) 창에서 카카오 POE2 홈페이지 로그인이 정상 동작하는가 — 확인됨
2. 게임 시작 버튼이 여는 `kakaogamesstarter://` 링크를 가로챌 수 있는가 — 확인됨
3. 카카오 스타터 없이 `POE2_Launcher.exe`를 직접 실행해 게임까지 들어갈 수 있는가

환경변수 `POE2_POC_DRY_RUN`을 설정하면 게임을 실행하지 않고 로그만 남깁니다.

## 동작

- 실행하면 `https://pathofexile2.kakaogames.com/main`을 엽니다. 로그인 상태는 WebView 데이터 폴더에 남습니다.
- 페이지 이동은 호스트와 경로만 로그에 남깁니다(쿼리는 남기지 않음).
- 스타터 링크를 받으면 이동을 막고, 카카오 스타터 대신 `POE2_Launcher.exe -env=<gameStatus> --kakao <token> <userCode>`를 실행한 뒤 종료합니다. 링크는 필드별로 나눠 로그에 남기되
  `token`, `userCode`, 이름을 모르는 추가 필드는 길이와 앞 두 글자만 남깁니다. 창 제목도 "스타터 링크 수신됨"으로 바뀝니다.
- 새 창(`window.open`, `target=_blank`)으로 열리는 스타터 링크는 주입 스크립트가 현재 창 이동으로 바꿔서 잡습니다.
- 시작할 때 WebView2 버전과 Wine/Proton 흔적(환경변수, `Z:\proc`)을 로그에 남깁니다.

로그 위치: `%LOCALAPPDATA%\local.poe2-launcher-poc\logs\poc.log`

## 빌드

필요한 것: Rust(MSVC 툴체인), Visual Studio Build Tools의 "C++를 사용한 데스크톱 개발", WebView2 런타임.
Node.js와 Tauri CLI는 필요하지 않습니다.

```
cd src-tauri
cargo test
cargo run              # 개발 실행(콘솔에도 로그 출력)
cargo build --release  # target\release\poe2-launcher-poc.exe
```

## 스팀덱 시험

1. `cargo build --release`로 만든 exe를 스팀덱으로 옮겨 비 Steam 게임으로 추가하고 Proton을 지정합니다.
2. Proton 프리픽스에 WebView2 런타임이 없으면 창이 뜨지 않습니다. 이 경우 로그와 함께 결과를 기록합니다.
3. 로그는 `compatdata/<appid>/pfx/drive_c/users/steamuser/AppData/Local/local.poe2-launcher-poc/logs/poc.log`에 있습니다.
