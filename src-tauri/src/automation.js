// 카카오 게임 시작 흐름의 반복 클릭을 대신한다.
// 사용자가 직접 해야 하는 단계(아이디/비밀번호 입력, QR, 보안센터 인증, UAC)는 건드리지 않는다.
// 각 동작은 페이지마다 한 번만 하고, 무엇을 눌렀는지 Rust 로그(poc_log)에 남긴다.
(() => {
  if (window.__poe2AutoInstalled || window !== window.top) return;
  window.__poe2AutoInstalled = true;

  const report = (detail) => {
    try {
      window.__TAURI_INTERNALS__.invoke('poc_log', { kind: 'auto', detail: String(detail) });
    } catch (_) {}
  };

  const host = location.hostname;
  const path = location.pathname.replace(/\/+$/, '');
  const done = new Set();

  const isVisible = (el) =>
    !!el && el.getClientRects().length > 0 && getComputedStyle(el).visibility !== 'hidden';

  const clickOnce = (key, el, label) => {
    if (done.has(key) || !isVisible(el)) return false;
    done.add(key);
    report(label);
    el.click();
    return true;
  };

  const checkOnce = (key, input, label) => {
    if (done.has(key) || !input || input.checked) return false;
    done.add(key);
    // 체크박스는 숨겨 두고 label을 보여 주는 경우가 많아 label을 누른다.
    const label_ = (input.id && document.querySelector(`label[for="${input.id}"]`)) || input.closest('label');
    report(label);
    (label_ || input).click();
    return true;
  };

  const steps = [];

  // 1. POE2 홈페이지: 인트로 팝업이 떠 있으면 "오늘 하루 그만보기"로 닫는다.
  if (host === 'pathofexile2.kakaogames.com') {
    steps.push(() => {
      const intro = document.querySelector('#layerIntro.on');
      if (!intro) return;
      clickOnce('intro', intro.querySelector('.btn_today') || intro.querySelector('.btn_close'), '인트로 팝업 닫기');
    });
  }

  // 1-1. POE2 홈페이지: 게임 시작 버튼. 실행 한 번에 한 번만 누르도록 Rust(poc_take_autostart)에 묻는다.
  //      페이지 스크립트(kgPoe)가 준비되고 버튼이 보일 때까지 기다린다.
  if (host === 'pathofexile2.kakaogames.com' && (path === '' || path === '/main')) {
    steps.push(() => {
      const button = document.querySelector('.btn_start');
      if (done.has('auto-start') || !window.kgPoe || !isVisible(button)) return;
      done.add('auto-start');
      window.__TAURI_INTERNALS__.invoke('poc_take_autostart').then((take) => {
        if (take) {
          report('게임 시작 버튼 자동 클릭');
          button.click();
        }
      }, (e) => report(`자동 시작 확인 실패: ${e}`));
    });
  }

  // 2. 게임 시작 팝업: "로그인이 필요한 서비스입니다" → 확인.
  if (host === 'pubsvc.kakaogames.com' && path.startsWith('/gamestart')) {
    steps.push(() => {
      const text = document.body ? document.body.innerText : '';
      if (!text.includes('로그인이 필요한 서비스')) return;
      clickOnce('login-required', document.querySelector('.popup__link--confirm'), '로그인 필요 안내 → 확인');
    });
  }

  // 3. 카카오게임즈 로그인: "카카오 로그인" 버튼. 로그인 결과(?code=)를 처리하는 중에는 누르지 않는다.
  if (host === 'member.kakaogames.com' && path === '/login' && !new URLSearchParams(location.search).has('code')) {
    steps.push(() => {
      const button =
        document.querySelector('button.btn-common.btn-type--icon.btn-type__emph3') ||
        (document.querySelector('.icon-kakaocapri') || {}).closest?.('button') ||
        Array.from(document.querySelectorAll('button')).find((b) =>
          (b.textContent || '').replace(/\s+/g, ' ').includes('카카오 로그인'));
      clickOnce('kakao-login', button, '카카오게임즈 로그인 → 카카오 로그인');
    });
  }

  // 4. 카카오 간편로그인 목록: 첫 번째 저장 계정을 고른다.
  if (host === 'accounts.kakao.com' && path.endsWith('/login/simple')) {
    steps.push(() => {
      clickOnce('simple-account', document.querySelector(".list_easy li:first-child a[role='button']"),
        '간편로그인 → 첫 번째 계정 선택');
    });
  }

  // 5. 카카오 로그인 화면: 로그인은 사용자가 하고, 다음부터 간편로그인이 되도록 저장만 켠다.
  if (host === 'accounts.kakao.com' && path.endsWith('/login')) {
    steps.push(() => {
      checkOnce('save-signed-in', document.querySelector('input[name="saveSignedIn"]'), '간편로그인 정보 저장 체크');
      checkOnce('stay-signed-in', document.querySelector('input[name="staySignedIn"]'), '로그인 상태 유지 체크');
    });
  }
  if (host === 'accounts.kakao.com' && path.endsWith('/qr_login')) {
    steps.push(() => {
      checkOnce('stay-signed-in', document.querySelector('input[name="staySignedIn"]'), '로그인 상태 유지 체크(QR)');
    });
  }

  if (!steps.length) return;

  // 페이지가 화면을 나중에 그리므로 DOM이 바뀔 때마다 다시 본다. 30초 뒤에는 그만 본다.
  let scheduled = false;
  const runAll = () => {
    scheduled = false;
    for (const step of steps) {
      try { step(); } catch (e) { report(`자동화 오류: ${e && e.message}`); }
    }
  };
  const schedule = () => {
    if (!scheduled) {
      scheduled = true;
      setTimeout(runAll, 150);
    }
  };
  const start = () => {
    schedule();
    const observer = new MutationObserver(schedule);
    observer.observe(document.documentElement, { childList: true, subtree: true, attributes: true });
    setTimeout(() => observer.disconnect(), 30000);
  };
  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', start, { once: true });
  } else {
    start();
  }
})();
