# POE2 카카오 런처

카카오 스타터와 브라우저 없이 POE2(카카오)를 실행하는 가벼운 Tauri 런처입니다(실행 파일 약 4MB, 게임 중에는 상주하지 않음).
실행하면 로그인과 게임 시작을 자동으로 진행합니다. Windows에서는 UAC 확인만 누르면 되고, 스팀덱(Proton)에서도 동작을 확인했습니다.

## 사용법

- `poe2-launcher.exe`: 홈페이지를 열고 게임 시작 버튼을 자동으로 누릅니다.
- `poe2-launcher.exe --manual`: 홈페이지만 열고 시작 버튼은 직접 누릅니다.
- 환경변수 `POE2_DRY_RUN`을 설정하면 스타터 링크까지만 진행하고 게임은 실행하지 않습니다.
- 처음 한 번은 카카오 로그인 화면에서 직접 로그인해야 합니다. **"간편로그인 정보 저장"**이 켜져 있어야(자동으로 체크함) 다음부터 로그인이 자동으로 진행됩니다.

## 동작

1. `https://pathofexile2.kakaogames.com/main`을 엽니다. 창 너비가 1600px보다 좁으면(스팀덱 등) 페이지를 축소해 시작 버튼이 있는 PC 배치를 유지합니다.
2. 인트로 팝업을 닫고, 실행 한 번에 한 번만 게임 시작 버튼을 누릅니다.
3. 시작 버튼이 여는 팝업(`pubsvc.kakaogames.com/gamestart/poe2.html`)을 같은 WebView2 환경의 새 창으로 엽니다(로그인 쿠키 공유).
4. 로그인이 필요하면 "확인" → 카카오게임즈 "카카오 로그인" → 카카오 간편로그인의 첫 번째 계정을 자동으로 누릅니다.
   아이디/비밀번호, QR, 보안센터 인증(IP 인증, 카카오톡 게임 시작 인증 등)은 사용자가 직접 합니다.
5. `KakaogamesStarter://poe2|live|POE2_Launcher.exe|<token>|<userCode>|<id>/` 링크를 가로채, 카카오 스타터와 같은 방식으로
   `POE2_Launcher.exe -env=<gameStatus> --kakao <token> <userCode>`를 실행합니다(셸 실행 → UAC). POE2_Launcher가 패치 후 게임을 띄웁니다.
6. 창을 바로 숨기고 31초 뒤 종료합니다. WebView2는 쿠키를 약 30초마다 디스크에 기록하므로, 바로 끝내면 로그인 유지 쿠키가 사라집니다. X로 닫을 때도 같습니다.

- 게임이 없으면(스팀덱의 새 Proton 환경 등) 카카오게임즈 공식 설치 프로그램(`PathOfExile2_Setup.exe`)을 받아 실행할지 묻습니다. 설치가 끝나면 런처를 다시 실행합니다.
- 게임 폴더: `HKCU\Software\DaumGames\POE2\InstallPath` → 제거 정보의 `InstallLocation` → `C:\Daum Games\Path of Exile2`
- 중복 실행 방지: 이미 실행 중이면 기존 창을 앞으로 가져오고, 종료 대기 중이면 종료를 취소하고 다시 시작합니다.

## 로그

`%LOCALAPPDATA%\io.github.smalljiny.poe2-launcher\logs\launcher.log`

시제품(`poe2-launcher-poc`)의 데이터 폴더 `local.poe2-launcher-poc`가 있으면 처음 실행할 때 이 폴더로 옮겨 로그인 상태를 이어 갑니다.

- 페이지 이동, API 요청, 자동 클릭(`[페이지 auto]`), 스크립트 오류를 남깁니다. 주소는 호스트와 경로만 남깁니다.
- `token`, `userCode`, 이름을 모르는 링크 필드, 16자 넘는 인자 값은 길이와 앞 두 글자만 남깁니다.

## 빌드

필요한 것: Rust(MSVC 툴체인), Visual Studio Build Tools의 "C++를 사용한 데스크톱 개발", WebView2 런타임.
Node.js와 Tauri CLI는 필요하지 않습니다.

```
cd src-tauri
cargo test
cargo test -- --ignored --nocapture   # 이 PC의 게임 폴더 찾기 확인
cargo run                             # 개발 실행(콘솔에도 로그 출력)
cargo build --release                 # target\release\poe2-launcher.exe
```

## 스팀덱 (SteamOS, 확인됨)

Proton Experimental에서 로그인부터 게임 실행까지 확인했습니다.

### 필요한 저장 공간

| 항목 | 내려받는 크기 | 설치 후 크기 | 위치 |
|---|---|---|---|
| 런처 (`poe2-launcher.exe`) | 약 4MB | 약 4MB | 직접 둔 폴더 |
| WebView2 고정 버전 (로그인 화면 표시용, 처음 한 번) | 약 417MB | 약 940MB | Proton 환경 안 앱 데이터 폴더 |
| POE2 설치 프로그램 (`PathOfExile2_Setup.exe`) | 약 7MB | — | 임시 폴더 |
| **POE2 게임 본체** | 설치 후 POE2_Launcher가 받음 | **약 190GB** (개발 PC 실측, 대부분 `Content.ggpk`) | Proton 환경 안 `C:\Daum Games\Path of Exile2` |

- 저장 공간 대부분은 **게임 본체**가 차지합니다. WebView2는 1GB 안쪽입니다.
- 게임 본체 크기는 개발 PC에 설치된 폴더를 잰 값입니다. 패치가 쌓이면 `Content.ggpk`가 커지므로, 새로 설치하면 이보다 작을 수 있습니다.
- WebView2와 게임은 모두 이 Steam 항목의 Proton 환경(`~/.local/share/Steam/steamapps/compatdata/<appid>/`) 안에 저장됩니다. 이 폴더는 **내장 저장소**에 있으니 여유 공간을 먼저 확인하세요.

### 설치 순서

1. Windows에서 `cargo build --release`로 만든 `poe2-launcher.exe` 하나를 스팀덱의 고정된 위치에 둡니다. 이 문서에서는 `/home/deck/Applications/poe2-launcher-steamdeck/`를 예로 듭니다.
2. 데스크톱 모드에서 exe를 비 Steam 게임으로 추가하고(파일 관리자 우클릭 → Add to Steam), 속성 → 호환성에서 **Proton Experimental**을 지정합니다.
3. 실행합니다. Proton 환경에는 WebView2가 없으므로 처음 한 번 **WebView2 고정 버전을 받을지** 묻습니다.
   "예"를 누르면 Microsoft 공식 고정 버전(약 417MB, 압축 해제 후 약 940MB)을 받아 SHA-256을 확인하고 앱 데이터 폴더(`…/AppData/Local/io.github.smalljiny.poe2-launcher/webview2/<버전>`)에 풉니다. 받는 동안에는 창이 보이지 않습니다.
4. 로그인합니다. 새 기기라 카카오 로그인과 본인 확인이 한 번 필요합니다.
5. 같은 Proton 환경에 게임이 없으면 공식 설치 프로그램을 받아 실행할지 묻습니다. 기본 경로로 설치하고, 게임 데이터를 받은 뒤 런처를 다시 실행합니다.

### WebView2를 직접 지정하는 방법 (선택)

자동으로 받지 않고 WebView2 고정 버전 폴더를 직접 둘 수도 있습니다. [Microsoft WebView2 다운로드 페이지](https://developer.microsoft.com/microsoft-edge/webview2/)에서 Fixed Version x64 `.cab`을 받아 풀고, `msedgewebview2.exe`가 바로 들어 있는 폴더를 지정합니다.

- **exe 옆에 두기:** exe와 같은 폴더에 `webview2` 폴더를 두면 따로 설정하지 않아도 씁니다.
- **실행 옵션으로 지정:** Steam 항목 속성 → 일반 → 실행 옵션에 넣습니다.
  ```
  WEBVIEW2_BROWSER_EXECUTABLE_FOLDER='Z:\home\deck\Applications\poe2-launcher-steamdeck\webview2' %command%
  ```
  > **경로는 예시입니다.** `\home\deck\Applications\poe2-launcher-steamdeck\` 부분을 **실제로 런처와 `webview2` 폴더를 둔 경로**로 바꿔야 합니다. 리눅스 경로의 `/`를 `\`로 바꾸고 앞에 `Z:`를 붙입니다.
  > 예) 런처를 `/home/deck/Games/poe2/`에 두었다면 `Z:\home\deck\Games\poe2\webview2`

WebView2는 이 순서로 찾습니다: 환경변수 `WEBVIEW2_BROWSER_EXECUTABLE_FOLDER` → 설치된 런타임 → exe 옆 `webview2` 폴더 → 받아 둔 고정 버전 → (없으면) 내려받기.
Windows에서 이 경로를 시험하려면 `POE2_WEBVIEW2_FIXED`를 설정합니다.

로그: `~/.local/share/Steam/steamapps/compatdata/<appid>/pfx/drive_c/users/steamuser/AppData/Local/io.github.smalljiny.poe2-launcher/logs/launcher.log`

## 참고

- 카카오 화면의 버튼과 입력란 이름(선택자), 로그인 유지 문제의 원인은 [NERDHEAD-lab/POE2-unofficial-launcher](https://github.com/NERDHEAD-lab/POE2-unofficial-launcher)의 조사를 참고했습니다. 코드는 가져오지 않았습니다.
- 스타터 없이 게임을 실행하는 아이디어는 [drsasimi/poe2-kakao-launcher](https://github.com/drsasimi/poe2-kakao-launcher)에서 얻었습니다.

## 라이선스

[MIT](LICENSE)

비공식 도구입니다. Path of Exile은 Grinding Gear Games의 상표이고, 카카오게임즈는 (주)카카오게임즈의 상표입니다. 이 프로젝트는 Grinding Gear Games, 카카오게임즈와 무관하며, 사용에 따른 책임은 사용자에게 있습니다.
