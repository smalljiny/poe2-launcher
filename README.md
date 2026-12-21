# POE2 카카오 런처

카카오 스타터와 브라우저 없이 POE2(카카오)를 실행하는 가벼운 Tauri 런처입니다(실행 파일 약 4MB, 게임 중에는 상주하지 않음).
실행하면 로그인과 게임 시작을 자동으로 진행합니다. Windows에서는 UAC 승인만 하면 되고, 스팀덱(Proton)에서도 동작을 확인했습니다.

## 받기

[Releases](https://github.com/smalljiny/poe2-launcher/releases)에서 `poe2-launcher.exe`를 받습니다. 설치 없이 실행 파일 하나로 동작합니다.

- 파일은 GitHub Actions에서 빌드합니다. 릴리스 본문에 SHA-256과 빌드한 실행 기록 링크가 있습니다.
- 받은 파일이 릴리스에 적힌 해시와 같은지 확인하세요.
  - Windows PowerShell: `Get-FileHash .\poe2-launcher.exe -Algorithm SHA256`
  - SteamOS/Linux: `sha256sum poe2-launcher.exe`
- 코드 서명이 없어 처음 실행할 때 Windows SmartScreen 경고가 뜰 수 있습니다.

## 사용법

- `poe2-launcher.exe`: 홈페이지를 열고 게임 시작 버튼을 자동으로 누릅니다.
- `poe2-launcher.exe --manual`: 홈페이지만 엽니다. 게임 시작 버튼은 직접 눌러야 합니다.
- 환경 변수 `POE2_DRY_RUN`을 설정하면 스타터 링크 처리까지만 진행하고 게임은 실행하지 않습니다.
- 처음 한 번은 카카오 로그인 화면에서 직접 로그인해야 합니다. **"간편로그인 정보 저장"**이 선택되어 있어야(자동으로 체크됨) 다음부터 자동으로 로그인됩니다.

## 동작

1. `https://pathofexile2.kakaogames.com/main`을 엽니다. 창 너비가 1600px보다 좁으면(스팀덱 등) 페이지를 축소해 시작 버튼이 있는 PC 화면 배치를 유지합니다.
2. 인트로 팝업을 닫고, 런처 실행당 한 번만 게임 시작 버튼을 누릅니다.
3. 시작 버튼을 눌렀을 때 열리는 팝업(`pubsvc.kakaogames.com/gamestart/poe2.html`)을 같은 WebView2 환경의 새 창으로 엽니다(로그인 쿠키 공유).
4. 로그인이 필요하면 "확인" → 카카오게임즈 "카카오 로그인" → 카카오 간편로그인의 첫 번째 계정을 자동으로 누릅니다.
   아이디/비밀번호 입력, QR 로그인, 보안센터 인증(IP 인증, 카카오톡 게임 시작 인증 등)은 사용자가 직접 진행해야 합니다.
5. `KakaogamesStarter://poe2|live|POE2_Launcher.exe|<token>|<userCode>|<id>/` 링크를 가로채 카카오 스타터와 같은 방식으로
   `POE2_Launcher.exe -env=<gameStatus> --kakao <token> <userCode>`를 실행합니다(셸 실행 → UAC). POE2_Launcher가 패치 후 게임을 띄웁니다.
6. 창을 바로 숨기고 31초 뒤 종료합니다. WebView2는 쿠키를 약 30초마다 디스크에 기록하므로, 바로 종료하면 로그인 유지 쿠키가 사라집니다. 창 닫기(X) 버튼으로 닫을 때도 마찬가지입니다.

- 게임이 설치되어 있지 않으면(스팀덱의 새 Proton 환경 등) 카카오게임즈 공식 설치 프로그램(`PathOfExile2_Setup.exe`)을 내려받아 실행할지 묻습니다. 설치가 끝나면 런처를 다시 실행하면 됩니다.
- 게임 폴더 탐색 순서: `HKCU\Software\DaumGames\POE2\InstallPath` → 제거 정보의 `InstallLocation` → `C:\Daum Games\Path of Exile2`
- 중복 실행 방지: 이미 실행 중이면 기존 창을 앞으로 가져오고, 종료 대기 중이면 종료를 취소하고 다시 시작합니다.

## 로그

`%LOCALAPPDATA%\io.github.smalljiny.poe2-launcher\logs\launcher.log`

시제품(`poe2-launcher-poc`)의 데이터 폴더(`local.poe2-launcher-poc`)가 있으면 처음 실행할 때 새 데이터 폴더로 옮겨 로그인 상태를 이어갑니다.

- 페이지 이동, API 요청, 자동 클릭(`[페이지 auto]`), 스크립트 오류를 기록합니다. 주소는 호스트와 경로만 남깁니다.
- `token`, `userCode`, 알 수 없는 링크 필드, 16자를 넘는 인자 값은 길이와 앞 두 글자만 남깁니다.

## 빌드

필요한 환경: Rust(MSVC 툴체인), Visual Studio Build Tools의 "C++를 사용한 데스크톱 개발", WebView2 런타임.
Node.js와 Tauri CLI는 필요하지 않습니다.

```
cd src-tauri
cargo test
cargo test -- --ignored --nocapture   # 이 PC의 게임 폴더 탐색 확인
cargo run                             # 개발 실행(콘솔에도 로그 출력)
cargo build --release                 # target\release\poe2-launcher.exe
```

### 릴리스

`v*` 태그를 올리면 GitHub Actions가 빌드해서 Release를 만듭니다. 릴리스 본문은 태그 메시지에 SHA-256 표를 붙인 것입니다.
태그 메시지의 `## 제목` 줄이 주석으로 지워지지 않도록 `--cleanup=verbatim`을 붙입니다.

```
git tag -a v0.3.0 --cleanup=verbatim -F notes.md main
git push origin v0.3.0
```

## 스팀덱 (SteamOS, 동작 확인됨)

Proton Experimental에서 로그인부터 게임 실행까지 정상 동작을 확인했습니다.

### 필요한 저장 공간

| 항목 | 내려받는 크기 | 설치 후 크기 | 위치 |
|---|---|---|---|
| 런처 (`poe2-launcher.exe`) | 약 4MB | 약 4MB | 런처를 둔 폴더 |
| WebView2 고정 버전 (로그인 화면 표시용, 처음 한 번) | 약 417MB | 약 940MB | A: Proton 환경 내 앱 데이터 폴더 / B: 설치 폴더의 `webview2` |
| POE2 설치 프로그램 (`PathOfExile2_Setup.exe`) | 약 7MB | — | 임시 폴더 |
| **POE2 게임 본체** | 설치 후 POE2_Launcher가 내려받음 | **약 190GB** (개발 PC 실측, 대부분 `Content.ggpk`) | Proton 환경 내 `C:\Daum Games\Path of Exile2` |

- 저장 공간 대부분은 **게임 본체**가 차지합니다. WebView2는 1GB 미만입니다.
- 게임 본체 크기는 개발 PC에 설치된 폴더의 크기를 잰 값입니다. 패치가 쌓이면 `Content.ggpk`가 커지므로, 새로 설치하면 이보다 작을 수 있습니다.
- WebView2와 게임은 모두 해당 Steam 항목의 Proton 환경(`~/.local/share/Steam/steamapps/compatdata/<appid>/`) 안에 저장됩니다. 이 폴더는 **내장 저장소**에 있으니 여유 공간을 먼저 확인하세요.

설치 방법은 두 가지입니다. 어느 쪽이든 **데스크톱 모드**에서 진행합니다.

| | A. 바이너리를 받아 직접 설정 | B. 설치 스크립트 |
|---|---|---|
| 하는 일 | Release에서 exe를 받고, Steam 등록과 Proton 지정을 직접 함 | 스크립트가 exe를 받고, Steam 등록, Proton 지정, 실행 옵션까지 함 |
| WebView2 | 런처가 처음 실행할 때 내려받음(진행률 창) | 압축 도구가 있으면 스크립트가 미리 받아 둠, 없으면 A와 같이 런처가 받음 |
| Steam 설정 파일 | 건드리지 않음 | `shortcuts.vdf`, `config.vdf`를 백업한 뒤 고침 |
| 알맞은 경우 | Steam 설정 파일을 건드리고 싶지 않을 때 | 한 번에 끝내고 싶을 때 |

### A. 바이너리를 받아 직접 설정

1. 스팀덱 브라우저에서 [Releases](https://github.com/smalljiny/poe2-launcher/releases/latest)의 `poe2-launcher.exe`를 받아, 고정된 위치에 둡니다. 이 문서에서는 `/home/deck/Applications/poe2-launcher-steamdeck/`를 예로 듭니다.
2. 받은 파일의 해시가 릴리스 본문의 SHA-256과 같은지 확인합니다(Konsole).
   ```
   sha256sum ~/Applications/poe2-launcher-steamdeck/poe2-launcher.exe
   ```
3. 파일 관리자에서 exe를 우클릭 → **Add to Steam**으로 비 Steam 게임에 추가합니다. Steam에서 추가된 항목의 속성 → 호환성에서 **Proton Experimental**을 지정합니다.
4. Steam에서 런처를 실행합니다. Proton 환경에는 WebView2가 없으므로 처음 한 번 **WebView2 고정 버전을 내려받을지** 묻습니다.
   "예"를 누르면 Microsoft 공식 고정 버전(약 417MB, 압축 해제 후 약 940MB)을 내려받아 SHA-256을 확인한 뒤 앱 데이터 폴더(`…/AppData/Local/io.github.smalljiny.poe2-launcher/webview2/<버전>`)에 압축을 풉니다. 내려받는 동안 진행률 창이 뜨고, 이 창을 닫으면 내려받기가 취소됩니다. 내려받는 중에 런처를 다시 실행하면 "준비하고 있습니다" 안내만 뜨고 종료됩니다.
5. 로그인합니다. 새 기기이므로 카카오 로그인과 본인 확인이 한 번 필요합니다.
6. 같은 Proton 환경에 게임이 설치되어 있지 않으면 공식 설치 프로그램을 내려받아 실행할지 묻습니다. 기본 경로로 설치하고, 게임 데이터를 내려받은 뒤 런처를 다시 실행합니다.

### B. 설치 스크립트

[`scripts/steamdeck-install.sh`](scripts/steamdeck-install.sh)가 다음을 순서대로 합니다.

1. 최신 릴리스의 `poe2-launcher.exe`를 받아 SHA-256을 확인하고 설치 폴더에 둡니다.
2. WebView2 고정 버전을 받아 SHA-256을 확인하고 설치 폴더의 `webview2`에 풉니다(런처와 같은 주소·해시).
   cab 압축을 풀 도구(`bsdtar`, `cabextract`, `7z`)가 없으면(**SteamOS 기본 상태**) 이 단계는 건너뜁니다. 이때는 런처가 처음 실행할 때 WebView2를 진행률 창과 함께 받아 두고, 5의 실행 옵션은 그 폴더(`C:\users\steamuser\AppData\Local\io.github.smalljiny.poe2-launcher\webview2\<버전>`)를 가리킵니다.
3. Steam 설정 파일(`userdata/<계정>/config/shortcuts.vdf`, `config/config.vdf`)을 `*.poe2-launcher-backup-<시각>`으로 백업합니다.
4. 비 Steam 게임 "POE2 Launcher"로 등록하고 **Proton Experimental**을 지정합니다.
5. 실행 옵션에 `WEBVIEW2_BROWSER_EXECUTABLE_FOLDER`를 넣습니다. 경로는 2의 결과에 맞춰 자동으로 만듭니다. 런처는 이 폴더가 비어 있으면 설정을 무시하고 WebView2를 받습니다.

이미 등록되어 있으면 같은 항목의 경로와 실행 옵션만 갱신하므로, 새 버전으로 올릴 때도 다시 실행하면 됩니다.

**실행 방법 (Konsole)**

1. **Steam을 완전히 종료합니다.** Steam이 켜져 있으면 스크립트가 멈춥니다. 켜져 있는 동안 설정 파일을 고치면 Steam이 종료하면서 덮어쓰기 때문입니다.
   - 데스크톱 모드: Steam 메뉴 → 종료(Exit). 트레이 아이콘 우클릭 → Exit Steam도 됩니다.
   - 게임 모드나 Bazzite처럼 Steam이 항상 떠 있는 환경: Konsole에서 `steam -shutdown`을 실행합니다. `pgrep -x steam`에 아무것도 나오지 않으면 꺼진 것입니다. 끝난 뒤에는 데스크톱 모드에서 Steam을 다시 실행하거나 게임 모드로 돌아갑니다.
2. 스크립트를 받아 **내용을 확인한 뒤** 실행합니다.
   ```
   curl -fsSLO https://raw.githubusercontent.com/smalljiny/poe2-launcher/main/scripts/steamdeck-install.sh
   less steamdeck-install.sh
   bash steamdeck-install.sh
   ```
3. Steam을 다시 실행하면 라이브러리에 "POE2 Launcher"가 보입니다. 실행 후의 과정은 A의 5~6단계와 같습니다.

설정을 바꾸려면 환경 변수를 앞에 붙입니다.
```
POE2_INSTALL_DIR=/home/deck/Games/poe2 POE2_APP_NAME="POE2" bash steamdeck-install.sh
```

| 환경 변수 | 기본값 | 설명 |
|---|---|---|
| `POE2_INSTALL_DIR` | `~/Applications/poe2-launcher-steamdeck` | 설치 폴더 |
| `POE2_APP_NAME` | `POE2 Launcher` | Steam에 보일 이름 |
| `POE2_STEAM_USER` | (자동) | Steam 계정이 여럿일 때 `userdata` 아래 계정 번호 |
| `POE2_PROTON` | `proton_experimental` | 호환성 도구 이름 |

문제가 생기면 Steam을 끈 상태에서 백업 파일을 원래 이름으로 되돌리면 됩니다.
백업은 실행할 때마다 하나씩 생깁니다. 정상 동작을 확인했다면 오래된 백업은 지워도 됩니다.
```
ls ~/.local/share/Steam/config/*.poe2-launcher-backup-* ~/.local/share/Steam/userdata/*/config/*.poe2-launcher-backup-*
rm ~/.local/share/Steam/config/*.poe2-launcher-backup-* ~/.local/share/Steam/userdata/*/config/*.poe2-launcher-backup-*
```

### WebView2를 직접 지정하는 방법 (선택)

자동으로 내려받지 않고 WebView2 고정 버전 폴더를 직접 준비해 지정할 수도 있습니다(B 스크립트가 하는 일과 같습니다). [Microsoft WebView2 다운로드 페이지](https://developer.microsoft.com/microsoft-edge/webview2/)에서 Fixed Version x64 `.cab` 파일을 내려받아 압축을 풀고(`bsdtar -xf <파일>.cab`), `msedgewebview2.exe`가 바로 들어 있는 폴더를 지정합니다.

- **exe 파일 옆에 두기:** exe 파일과 같은 폴더에 `webview2` 폴더를 두면 따로 설정하지 않아도 자동으로 사용합니다.
- **실행 옵션으로 지정:** Steam 항목 속성 → 일반 → 실행 옵션에 아래 내용을 입력합니다.
  ```
  WEBVIEW2_BROWSER_EXECUTABLE_FOLDER='Z:\home\deck\Applications\poe2-launcher-steamdeck\webview2' %command%
  ```
  > **경로는 예시입니다.** `\home\deck\Applications\poe2-launcher-steamdeck\` 부분을 **실제로 런처와 `webview2` 폴더를 둔 경로**로 바꿔야 합니다. 리눅스 경로의 `/`를 `\`로 바꾸고 앞에 `Z:`를 붙입니다.
  > 예) 런처를 `/home/deck/Games/poe2/`에 두었다면 `Z:\home\deck\Games\poe2\webview2`
- 지정한 폴더에 `msedgewebview2.exe`가 없으면(폴더를 지웠거나 경로가 틀린 경우) 런처는 이 설정을 무시하고 자동 내려받기로 넘어갑니다.

WebView2는 다음 순서로 찾습니다: 환경 변수 `WEBVIEW2_BROWSER_EXECUTABLE_FOLDER` → 설치된 런타임 → exe 파일 옆 `webview2` 폴더 → 내려받아 둔 고정 버전 → (없으면) 내려받기.
Windows에서 고정 버전 동작을 시험하려면 환경 변수 `POE2_WEBVIEW2_FIXED`를 설정합니다.

로그: `~/.local/share/Steam/steamapps/compatdata/<appid>/pfx/drive_c/users/steamuser/AppData/Local/io.github.smalljiny.poe2-launcher/logs/launcher.log`

## 참고

- 카카오 화면의 버튼과 입력란 이름(선택자), 로그인 유지 문제의 원인은 [NERDHEAD-lab/POE2-unofficial-launcher](https://github.com/NERDHEAD-lab/POE2-unofficial-launcher)의 조사 내용을 참고했습니다. 코드는 가져오지 않았습니다.
- 스타터 없이 게임을 실행하는 아이디어는 [drsasimi/poe2-kakao-launcher](https://github.com/drsasimi/poe2-kakao-launcher)에서 얻었습니다.

## 라이선스

[MIT](LICENSE)

비공식 도구입니다. Path of Exile은 Grinding Gear Games의 상표이고, 카카오게임즈는 (주)카카오게임즈의 상표입니다. 이 프로젝트는 Grinding Gear Games 및 카카오게임즈와 무관하며, 사용에 따른 책임은 사용자에게 있습니다.
