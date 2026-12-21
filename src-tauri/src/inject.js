// 카카오 페이지에 주입하는 스크립트.
// 1) 새 창으로 열리는 스타터 링크를 현재 창 이동으로 바꿔 on_navigation에 잡히게 한다.
// 2) 게임 시작 흐름이 어디서 멈추는지 보도록 주요 단계를 Rust 로그(page_log)로 보낸다.
//    주소는 호스트와 경로만 보내고, 스타터 링크는 Rust 쪽에서 토큰을 가린다.
(() => {
  if (window.__poe2LauncherInstalled) return;
  window.__poe2LauncherInstalled = true;

  const isStarter = (url) =>
    typeof url === 'string' && url.trim().toLowerCase().startsWith('kakaogamesstarter:');

  const report = (kind, detail) => {
    try {
      window.__TAURI_INTERNALS__.invoke('page_log', {
        kind: String(kind),
        detail: String(detail ?? '').slice(0, 2000),
      });
    } catch (_) {
      // IPC가 막힌 페이지에서는 조용히 넘어간다.
    }
  };

  const shortUrl = (value) => {
    if (isStarter(value)) return value; // Rust가 필드별로 가린다
    try {
      const url = new URL(value, location.href);
      return `${url.protocol}//${url.host}${url.pathname}`;
    } catch (_) {
      return String(value).slice(0, 100);
    }
  };

  const frame = window === window.top ? 'top' : 'frame';
  report('page', `${frame} ${shortUrl(location.href)}`);

  window.addEventListener('error', (e) => report('error', `${e.message} @ ${shortUrl(e.filename || '')}:${e.lineno}`));
  window.addEventListener('unhandledrejection', (e) => report('rejection', e.reason && (e.reason.stack || e.reason)));

  for (const name of ['alert', 'confirm']) {
    const original = window[name];
    window[name] = function (message) {
      report(name, message);
      return original.apply(this, arguments);
    };
  }

  const open = window.open;
  window.open = function (url, ...rest) {
    report('window.open', shortUrl(url));
    if (isStarter(url)) {
      window.location.href = url;
      return null;
    }
    return open.call(window, url, ...rest);
  };

  document.addEventListener('click', (event) => {
    const target = event.target instanceof Element ? event.target : null;
    const button = target && target.closest('.btn_start, [onclick*="launch"], a[href]');
    if (button) report('click', `${button.tagName.toLowerCase()}.${button.className} ${shortUrl(button.getAttribute('href') || '')}`);
    const link = target && target.closest('a[href]');
    if (link && isStarter(link.getAttribute('href'))) {
      event.preventDefault();
      window.location.href = link.getAttribute('href');
    }
  }, true);

  // 스타터 링크를 iframe으로 여는 경우를 본다.
  const srcSetter = Object.getOwnPropertyDescriptor(HTMLIFrameElement.prototype, 'src').set;
  Object.defineProperty(HTMLIFrameElement.prototype, 'src', {
    set(value) {
      if (isStarter(value)) report('iframe.src', value);
      return srcSetter.call(this, value);
    },
    get: Object.getOwnPropertyDescriptor(HTMLIFrameElement.prototype, 'src').get,
    configurable: true,
  });

  // 서버 확인 단계에서 멈추는지 보도록 요청 주소와 응답 상태를 남긴다.
  const xhrOpen = XMLHttpRequest.prototype.open;
  XMLHttpRequest.prototype.open = function (method, url) {
    const label = `${method} ${shortUrl(url)}`;
    this.addEventListener('loadend', () => report('xhr', `${label} -> ${this.status}`));
    return xhrOpen.apply(this, arguments);
  };
  const fetchOriginal = window.fetch;
  window.fetch = function (input, init) {
    const url = typeof input === 'string' ? input : input && input.url;
    // Tauri IPC(report 자신)도 fetch를 쓰므로 기록하면 끝없이 반복된다.
    if (/^(https?:\/\/)?ipc\.localhost\//i.test(String(url)) || /^ipc:/i.test(String(url))) {
      return fetchOriginal.apply(this, arguments);
    }
    const label = `${(init && init.method) || 'GET'} ${shortUrl(url)}`;
    return fetchOriginal.apply(this, arguments).then(
      (res) => { report('fetch', `${label} -> ${res.status}`); return res; },
      (err) => { report('fetch', `${label} -> 실패 ${err}`); throw err; },
    );
  };

  // 게임 시작 함수가 실제로 불리는지 본다. 페이지 스크립트가 늦게 정의하므로 로드 후 감싼다.
  const wrap = (owner, key, label) => {
    if (!owner || typeof owner[key] !== 'function' || owner[key].__poe2Wrapped) return;
    const original = owner[key];
    owner[key] = function () {
      // 인자에 토큰이 섞일 수 있으므로 긴 문자열은 길이만 남긴다.
      const hideLong = (_k, v) => (typeof v === 'string' && v.length > 16 ? `<${v.length}자>` : v);
      const args = Array.from(arguments).map((a) => {
        try { return typeof a === 'function' ? 'fn' : JSON.stringify(a, hideLong); } catch (_) { return '?'; }
      });
      report('call', `${label}(${args.join(', ').slice(0, 300)})`);
      return original.apply(this, arguments);
    };
    owner[key].__poe2Wrapped = true;
  };
  const wrapAll = () => {
    wrap(window.kgPoe, 'launch', 'kgPoe.launch');
    const pub = window.kgPubService;
    if (pub) {
      for (const key of Object.keys(pub)) {
        const value = pub[key];
        if (value && typeof value === 'object') {
          for (const fn of Object.keys(value)) wrap(value, fn, `kgPubService.${key}.${fn}`);
        }
      }
    }
  };
  document.addEventListener('DOMContentLoaded', wrapAll);
  window.addEventListener('load', wrapAll);
})();
