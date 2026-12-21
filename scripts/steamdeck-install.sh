#!/usr/bin/env bash
# POE2 카카오 런처 스팀덱(SteamOS) 설치 스크립트.
#
# 1. 최신 릴리스의 poe2-launcher.exe를 받아 SHA-256을 확인하고 설치 폴더에 둔다.
# 2. Microsoft WebView2 고정 버전을 받아 SHA-256을 확인하고 설치 폴더의 webview2에 푼다.
#    cab을 풀 도구(bsdtar, cabextract, 7z)가 없으면(SteamOS 기본 상태) 이 단계를 건너뛰고,
#    런처가 처음 실행할 때 스스로 받아 두는 폴더를 5에서 가리킨다.
# 3. Steam 설정 파일(shortcuts.vdf, config.vdf)을 백업한다.
# 4. 비 Steam 게임으로 등록하고 Proton Experimental을 지정한다.
# 5. 실행 옵션에 WEBVIEW2_BROWSER_EXECUTABLE_FOLDER를 넣는다.
#
# Steam이 꺼진 상태에서 실행해야 한다(켜져 있으면 Steam이 종료할 때 설정을 덮어쓴다).
# 이미 등록되어 있으면 같은 항목의 경로와 실행 옵션만 갱신한다. 여러 번 실행해도 된다.
#
# 바꿀 수 있는 값(환경변수):
#   POE2_INSTALL_DIR  설치 폴더          (기본: ~/Applications/poe2-launcher-steamdeck)
#   POE2_APP_NAME     Steam에 보일 이름   (기본: POE2 Launcher)
#   POE2_STEAM_USER   Steam 계정 폴더 번호(userdata 아래). 계정이 여럿일 때만 필요
#   POE2_PROTON       호환성 도구 이름    (기본: proton_experimental)
#   STEAM_ROOT        Steam 폴더          (기본: ~/.local/share/Steam)
set -euo pipefail

REPO="smalljiny/poe2-launcher"
INSTALL_DIR="${POE2_INSTALL_DIR:-$HOME/Applications/poe2-launcher-steamdeck}"
APP_NAME="${POE2_APP_NAME:-POE2 Launcher}"
PROTON="${POE2_PROTON:-proton_experimental}"
STEAM_ROOT="${STEAM_ROOT:-$HOME/.local/share/Steam}"

# 런처(src-tauri/src/webview2.rs)와 같은 값이어야 한다. 테스트가 둘이 같은지 확인한다.
WEBVIEW2_VERSION="159.0.4402.72"
WEBVIEW2_URL="https://msedge.sf.dl.delivery.mp.microsoft.com/filestreamingservice/files/79919857-ef64-47b5-8809-78bb08e2e537/Microsoft.WebView2.FixedVersionRuntime.159.0.4402.72.x64.cab"
WEBVIEW2_SHA256="6b8a580170cdf6e49d984178564ab298d95069d57165627f623da4b5a2d80192"
# 런처가 WebView2를 스스로 받아 두는 곳(Proton 환경 안, 사용자 이름은 항상 steamuser).
# 런처는 이 폴더가 비어 있으면 실행 옵션을 무시하고 받기부터 하므로, 처음부터 여기를 가리켜도 된다.
LAUNCHER_WEBVIEW2_DIR="C:\\users\\steamuser\\AppData\\Local\\io.github.smalljiny.poe2-launcher\\webview2\\$WEBVIEW2_VERSION"

say() { printf '\n==> %s\n' "$*"; }
fail() { printf '\n오류: %s\n' "$*" >&2; exit 1; }

for cmd in curl sha256sum python3; do
  command -v "$cmd" >/dev/null 2>&1 || fail "$cmd 명령이 없습니다."
done
case "$INSTALL_DIR" in
  /*) ;;
  *) fail "설치 폴더는 절대 경로여야 합니다: $INSTALL_DIR" ;;
esac
case "$INSTALL_DIR" in
  *"'"* | *'"'*) fail "설치 폴더 경로에 따옴표를 쓸 수 없습니다: $INSTALL_DIR" ;;
esac
[ -d "$STEAM_ROOT/userdata" ] || fail "Steam 폴더를 찾지 못했습니다: $STEAM_ROOT (Steam을 한 번 실행해 로그인한 뒤 다시 시도하세요)"
if pgrep -x steam >/dev/null 2>&1; then
  fail "Steam이 실행 중입니다. Steam을 완전히 종료한 뒤 다시 실행하세요(데스크톱 모드의 Steam 메뉴 → 종료, 또는 터미널에서 steam -shutdown)."
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$INSTALL_DIR"

say "1/5 런처 내려받기 (최신 릴리스)"
base="https://github.com/$REPO/releases/latest/download"
curl -fL --progress-bar -o "$work/poe2-launcher.exe" "$base/poe2-launcher.exe"
curl -fsSL -o "$work/poe2-launcher.exe.sha256" "$base/poe2-launcher.exe.sha256"
(cd "$work" && sha256sum --check --quiet poe2-launcher.exe.sha256) || fail "런처 파일의 SHA-256이 릴리스와 다릅니다."
install -m 0755 "$work/poe2-launcher.exe" "$INSTALL_DIR/poe2-launcher.exe"
echo "설치: $INSTALL_DIR/poe2-launcher.exe ($(cut -d' ' -f1 "$work/poe2-launcher.exe.sha256"))"

# cab 압축을 $1(파일)에서 $2(폴더)로 푼다. 쓸 수 있는 도구가 없으면 실패를 돌려준다.
extract_cab() {
  if command -v bsdtar >/dev/null 2>&1; then
    bsdtar -xf "$1" -C "$2"
  elif command -v cabextract >/dev/null 2>&1; then
    # cab 끝에 붙은 서명 때문에 "extra bytes at end of file" 경고가 나오지만 압축은 정상으로 풀린다.
    if ! cabextract -q -d "$2" "$1" 2>"$2.log"; then
      cat "$2.log" >&2
      return 1
    fi
    if grep -qi "extra bytes" "$2.log"; then
      echo "(cabextract가 cab 끝의 서명 데이터를 경고했지만 무시해도 됩니다.)"
    fi
  elif command -v 7z >/dev/null 2>&1; then
    7z x -y -bd -o"$2" "$1" >/dev/null
  else
    return 1
  fi
}
has_cab_tool() {
  command -v bsdtar >/dev/null 2>&1 || command -v cabextract >/dev/null 2>&1 || command -v 7z >/dev/null 2>&1
}

say "2/5 WebView2 고정 버전 $WEBVIEW2_VERSION"
webview_dir="$INSTALL_DIR/webview2"
version_file="$webview_dir/.poe2-launcher-version"
if [ -f "$webview_dir/msedgewebview2.exe" ] && [ "$(cat "$version_file" 2>/dev/null)" = "$WEBVIEW2_VERSION" ]; then
  echo "이미 있습니다: $webview_dir"
  webview_windows="Z:$(printf %s "$webview_dir" | tr / '\\')"
elif ! has_cab_tool; then
  echo "cab 압축을 풀 도구(bsdtar, cabextract, 7z)가 없어 여기서는 받지 않습니다."
  echo "런처를 처음 실행하면 WebView2(약 417MB)를 진행률 창과 함께 받아 아래 폴더에 둡니다."
  webview_windows="$LAUNCHER_WEBVIEW2_DIR"
else
  echo "약 417MB를 내려받습니다(압축을 풀면 약 940MB)."
  curl -fL --progress-bar -o "$work/webview2.cab" "$WEBVIEW2_URL"
  echo "$WEBVIEW2_SHA256  $work/webview2.cab" | sha256sum --check --quiet \
    || fail "WebView2 파일의 SHA-256이 다릅니다."
  mkdir -p "$work/webview2"
  extract_cab "$work/webview2.cab" "$work/webview2" || fail "WebView2 압축을 풀지 못했습니다."
  root="$(dirname "$(find "$work/webview2" -maxdepth 2 -name msedgewebview2.exe -print -quit)")"
  [ -f "$root/msedgewebview2.exe" ] || fail "압축을 풀었지만 msedgewebview2.exe가 없습니다."
  rm -rf "$webview_dir"
  mv "$root" "$webview_dir"
  echo "$WEBVIEW2_VERSION" > "$version_file"
  echo "설치: $webview_dir"
  webview_windows="Z:$(printf %s "$webview_dir" | tr / '\\')"
fi
echo "실행 옵션에 넣을 WebView2 폴더: $webview_windows"

say "3/5 ~ 5/5 Steam 등록, $PROTON 지정, 실행 옵션"
python3 - "$STEAM_ROOT" "$INSTALL_DIR/poe2-launcher.exe" "$webview_windows" "$APP_NAME" "$PROTON" "${POE2_STEAM_USER:-}" <<'PY'
import os
import shutil
import struct
import sys
import time
import zlib

steam_root, exe_path, webview_windows, app_name, proton, wanted_user = sys.argv[1:7]
stamp = time.strftime("%Y%m%d-%H%M%S")


def fail(message):
    print(f"오류: {message}", file=sys.stderr)
    sys.exit(1)


# ---- 텍스트 VDF (config.vdf, loginusers.vdf) ----
# 값은 [(키, 문자열 또는 하위 목록)] 형태로 순서를 지켜 다룬다.

def parse_text_vdf(text):
    pos = 0
    n = len(text)

    def token():
        nonlocal pos
        while pos < n:
            c = text[pos]
            if c.isspace():
                pos += 1
            elif text.startswith("//", pos):
                end = text.find("\n", pos)
                pos = n if end < 0 else end + 1
            else:
                break
        if pos >= n:
            return None
        c = text[pos]
        if c in "{}":
            pos += 1
            return c
        if c == '"':
            pos += 1
            out = []
            while pos < n and text[pos] != '"':
                if text[pos] == "\\" and pos + 1 < n:
                    nxt = text[pos + 1]
                    out.append({"n": "\n", "t": "\t", "\\": "\\", '"': '"'}.get(nxt, "\\" + nxt))
                    pos += 2
                else:
                    out.append(text[pos])
                    pos += 1
            pos += 1
            return ("s", "".join(out))
        start = pos
        while pos < n and not text[pos].isspace() and text[pos] not in '{}"':
            pos += 1
        return ("s", text[start:pos])

    def block(top):
        items = []
        while True:
            t = token()
            if t is None:
                if top:
                    return items
                fail("config.vdf 형식이 올바르지 않습니다(닫는 괄호 없음).")
            if t == "}":
                if top:
                    fail("config.vdf 형식이 올바르지 않습니다(여는 괄호 없음).")
                return items
            if t == "{":
                fail("config.vdf 형식이 올바르지 않습니다(키 없는 블록).")
            key = t[1]
            v = token()
            if v == "{":
                items.append((key, block(False)))
            elif isinstance(v, tuple):
                items.append((key, v[1]))
            else:
                fail("config.vdf 형식이 올바르지 않습니다(값 없음).")

    return block(True)


def write_text_vdf(items):
    out = []

    def esc(s):
        return s.replace("\\", "\\\\").replace('"', '\\"')

    def emit(items, depth):
        ind = "\t" * depth
        for key, value in items:
            if isinstance(value, list):
                out.append(f'{ind}"{esc(key)}"\n{ind}{{\n')
                emit(value, depth + 1)
                out.append(f"{ind}}}\n")
            else:
                out.append(f'{ind}"{esc(key)}"\t\t"{esc(value)}"\n')

    emit(items, 0)
    return "".join(out)


def child(items, key, create=True):
    for k, v in items:
        if k.lower() == key.lower() and isinstance(v, list):
            return v
    if not create:
        return None
    new = []
    items.append((key, new))
    return new


def set_child(items, key, value):
    for i, (k, _) in enumerate(items):
        if k.lower() == key.lower():
            items[i] = (k, value)
            return
    items.append((key, value))


# ---- 바이너리 VDF (shortcuts.vdf) ----
# 항목은 [(키, 형식, 값)]. 형식 0=하위 목록, 1=문자열, 2=int32, 7=uint64, 8=목록 끝.

def parse_binary_vdf(data):
    pos = 0

    def cstr():
        nonlocal pos
        end = data.index(b"\x00", pos)
        s = data[pos:end].decode("utf-8", "surrogateescape")
        pos = end + 1
        return s

    def block():
        nonlocal pos
        items = []
        while True:
            if pos >= len(data):
                fail("shortcuts.vdf가 중간에 끝났습니다.")
            t = data[pos]
            pos += 1
            if t == 0x08:
                return items
            key = cstr()
            if t == 0x00:
                items.append((key, 0, block()))
            elif t == 0x01:
                items.append((key, 1, cstr()))
            elif t == 0x02:
                items.append((key, 2, struct.unpack_from("<i", data, pos)[0]))
                pos += 4
            elif t == 0x07:
                items.append((key, 7, struct.unpack_from("<Q", data, pos)[0]))
                pos += 8
            else:
                fail(f"shortcuts.vdf에 모르는 형식({t})이 있습니다.")

    items = block()
    return items


def write_binary_vdf(items):
    out = bytearray()

    def block(items):
        for key, t, value in items:
            out.append(t)
            out.extend(key.encode("utf-8", "surrogateescape") + b"\x00")
            if t == 0:
                block(value)
            elif t == 1:
                out.extend(value.encode("utf-8", "surrogateescape") + b"\x00")
            elif t == 2:
                out.extend(struct.pack("<i", value))
            elif t == 7:
                out.extend(struct.pack("<Q", value))
        out.append(0x08)

    block(items)
    return bytes(out)


def field(entry, key):
    for i, (k, t, v) in enumerate(entry):
        if k.lower() == key.lower():
            return i, t, v
    return None, None, None


def set_field(entry, key, t, value):
    i, _, _ = field(entry, key)
    if i is None:
        entry.append((key, t, value))
    else:
        entry[i] = (entry[i][0], t, value)


# ---- 파일 쓰기(백업 후 원자적 교체) ----

def backup(path):
    if os.path.exists(path):
        dst = f"{path}.poe2-launcher-backup-{stamp}"
        shutil.copy2(path, dst)
        print(f"백업: {dst}")


def replace(path, data):
    tmp = f"{path}.poe2-launcher-tmp"
    with open(tmp, "wb") as f:
        f.write(data)
    os.replace(tmp, path)


# ---- Steam 계정 고르기 ----
userdata = os.path.join(steam_root, "userdata")
users = sorted(d for d in os.listdir(userdata) if d.isdigit() and d != "0")
if wanted_user:
    if wanted_user not in users:
        fail(f"POE2_STEAM_USER={wanted_user} 폴더가 {userdata}에 없습니다. 있는 계정: {', '.join(users) or '없음'}")
    user = wanted_user
elif len(users) == 1:
    user = users[0]
else:
    user = None
    login_path = os.path.join(steam_root, "config", "loginusers.vdf")
    if os.path.exists(login_path):
        with open(login_path, encoding="utf-8", errors="surrogateescape") as f:
            login = parse_text_vdf(f.read())
        # loginusers.vdf에 있고 userdata에도 폴더가 있는 계정: (계정 번호, MostRecent, Timestamp)
        known = []
        for steamid, info in child(login, "users", create=False) or []:
            if not isinstance(info, list) or not steamid.isdigit():
                continue
            account = str(int(steamid) - 76561197960265728)
            if account not in users:
                continue
            values = {k.lower(): v for k, v in info if isinstance(v, str)}
            stamp_value = values.get("timestamp", "0")
            known.append((
                account,
                values.get("mostrecent") == "1",
                int(stamp_value) if stamp_value.isdigit() else 0,
            ))
        # MostRecent 표시가 없는 Steam도 있으므로(Bazzite 등) 하나뿐이면 그 계정,
        # 여럿이면 마지막으로 로그인한(Timestamp가 가장 큰) 계정을 고른다.
        recent = [a for a, r, _ in known if r]
        if len(recent) == 1:
            user = recent[0]
        elif len(known) == 1:
            user = known[0][0]
        elif known:
            user = max(known, key=lambda k: k[2])[0]
            print(f"Steam 계정이 여럿이라 마지막으로 로그인한 계정을 고릅니다. 다르면 POE2_STEAM_USER로 지정하세요.")
    if user is None:
        fail(f"Steam 계정이 여럿이라 고르지 못했습니다: {', '.join(users) or '없음'}. POE2_STEAM_USER=<번호>로 지정하세요.")
print(f"Steam 계정 폴더: {user}")

# ---- 4. 비 Steam 게임 등록 ----
config_dir = os.path.join(userdata, user, "config")
os.makedirs(config_dir, exist_ok=True)
shortcuts_path = os.path.join(config_dir, "shortcuts.vdf")
if os.path.exists(shortcuts_path) and os.path.getsize(shortcuts_path) > 0:
    with open(shortcuts_path, "rb") as f:
        root = parse_binary_vdf(f.read())
else:
    root = []
shortcuts = None
for k, t, v in root:
    if k.lower() == "shortcuts" and t == 0:
        shortcuts = v
if shortcuts is None:
    shortcuts = []
    root.append(("shortcuts", 0, shortcuts))

exe_quoted = f'"{exe_path}"'
start_dir = f'"{os.path.dirname(exe_path)}/"'
launch_options = f"WEBVIEW2_BROWSER_EXECUTABLE_FOLDER='{webview_windows}' %command%"

entry = None
for _, t, v in shortcuts:
    if t != 0:
        continue
    _, _, exe = field(v, "Exe")
    _, _, name = field(v, "AppName")
    if (exe or "").strip('"') == exe_path or name == app_name:
        entry = v
        break

if entry is None:
    appid = zlib.crc32((exe_quoted + app_name).encode("utf-8")) | 0x80000000
    signed = struct.unpack("<i", struct.pack("<I", appid))[0]
    indexes = [int(k) for k, _, _ in shortcuts if k.isdigit()]
    entry = [
        ("appid", 2, signed),
        ("AppName", 1, app_name),
        ("Exe", 1, exe_quoted),
        ("StartDir", 1, start_dir),
        ("icon", 1, ""),
        ("ShortcutPath", 1, ""),
        ("LaunchOptions", 1, launch_options),
        ("IsHidden", 2, 0),
        ("AllowDesktopConfig", 2, 1),
        ("AllowOverlay", 2, 1),
        ("OpenVR", 2, 0),
        ("Devkit", 2, 0),
        ("DevkitGameID", 1, ""),
        ("DevkitOverrideAppID", 2, 0),
        ("LastPlayTime", 2, 0),
        ("FlatpakAppID", 1, ""),
        ("tags", 0, []),
    ]
    shortcuts.append((str(max(indexes) + 1 if indexes else 0), 0, entry))
    print(f"비 Steam 게임 추가: {app_name}")
else:
    _, _, appid = field(entry, "appid")
    if appid is None:
        appid = zlib.crc32((exe_quoted + app_name).encode("utf-8")) | 0x80000000
        set_field(entry, "appid", 2, struct.unpack("<i", struct.pack("<I", appid))[0])
    set_field(entry, "Exe", 1, exe_quoted)
    set_field(entry, "StartDir", 1, start_dir)
    set_field(entry, "LaunchOptions", 1, launch_options)
    print(f"이미 등록된 항목을 갱신: {field(entry, 'AppName')[2]}")
appid_unsigned = field(entry, "appid")[2] & 0xFFFFFFFF

# ---- 4. Proton 지정 ----
config_path = os.path.join(steam_root, "config", "config.vdf")
if not os.path.exists(config_path):
    fail(f"{config_path}가 없습니다. Steam을 한 번 실행한 뒤 다시 시도하세요.")
with open(config_path, encoding="utf-8", errors="surrogateescape") as f:
    config = parse_text_vdf(f.read())
store = child(config, "InstallConfigStore")
steam = child(child(child(store, "Software"), "Valve"), "Steam")
mapping = child(steam, "CompatToolMapping")
set_child(mapping, str(appid_unsigned), [("name", proton), ("config", ""), ("priority", "250")])

# 둘 다 다시 읽히는지 확인한 뒤에 쓴다.
new_shortcuts = write_binary_vdf(root)
new_config = write_text_vdf(config).encode("utf-8", "surrogateescape")
assert parse_binary_vdf(new_shortcuts) == root
assert parse_text_vdf(new_config.decode("utf-8", "surrogateescape")) == config

backup(shortcuts_path)
backup(config_path)
replace(shortcuts_path, new_shortcuts)
replace(config_path, new_config)
print(f"호환성 도구: {proton} (appid {appid_unsigned})")
print(f"실행 옵션: {launch_options}")
PY

say "완료"
cat <<EOF
Steam을 다시 실행하면 라이브러리에 "$APP_NAME"이(가) 보입니다.
  - 속성 → 호환성: $PROTON
  - 속성 → 실행 옵션: WEBVIEW2_BROWSER_EXECUTABLE_FOLDER=... %command%
처음 실행하면 카카오 로그인과 본인 확인이 한 번 필요하고, 게임이 없으면 설치 프로그램을 받을지 묻습니다.
Steam 설정 파일 백업은 *.poe2-launcher-backup-* 이름으로 원래 파일 옆에 있습니다.
EOF
