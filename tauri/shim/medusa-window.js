/**
 * A Medusa (Tauri) — comportamento de janela que o Electron dava de graça.
 *
 * Roda antes da interface em toda janela da Medusa (script de inicialização do WebView2):
 *  • botões minimizar/maximizar/fechar sobre o cabeçalho (no Electron era o "titleBarOverlay");
 *  • arrastar a janela pelas áreas marcadas com -webkit-app-region: drag (e duplo clique maximiza);
 *  • endereços "local:" (arquivos do PC) e "gradient:" (capas geradas) viram endereços que o
 *    Medusa.exe atende (http://local.localhost/… e http://gradient.localhost/… no Windows);
 *  • links que abririam uma nova janela vão para o navegador padrão;
 *  • atalhos do navegador embutido (F5, Ctrl+R, Ctrl+P, zoom…) e o menu de contexto padrão ficam
 *    desligados, como no Electron sem menu.
 */
(function medusaWindow() {
  "use strict";
  if (window.__medusaWindowInstalled) return;
  window.__medusaWindowInstalled = true;

  const config = window.__MEDUSA_WIN__ || {};

  // A ponte do Tauri tenta primeiro um fetch para http://ipc.localhost, que exige o cabeçalho Origin.
  // Com --disable-web-security (necessário para a interface buscar dados da Steam e das fontes) o
  // WebView2 não manda esse cabeçalho e o pedido falha com "missing Origin header". Recusando esse
  // fetch, o próprio Tauri passa a usar o canal postMessage, que não depende do Origin.
  const ipcFetch = window.fetch;
  window.fetch = function fetch(input, init) {
    const url = typeof input === "string" ? input : input && input.url;
    if (typeof url === "string" && (url.startsWith("http://ipc.localhost") || url.startsWith("https://ipc.localhost") || url.startsWith("ipc://"))) {
      return Promise.reject(new TypeError("Medusa: IPC pelo canal postMessage"));
    }
    return ipcFetch.call(this, input, init);
  };

  // Erros da interface vão para o registro do Medusa.exe (dados\logs\medusa-host.txt).
  let reported = 0;
  const report = (text) => {
    if (reported++ > 40) return;
    const t = window.__TAURI_INTERNALS__;
    if (t) t.invoke("js_log", { message: String(text) }).catch(() => undefined);
  };
  window.addEventListener("error", (e) => report(`${e.message} @ ${e.filename}:${e.lineno}:${e.colno}${e.error && e.error.stack ? "\n" + e.error.stack : ""}`));
  window.addEventListener("unhandledrejection", (e) => report(`promessa rejeitada: ${(e.reason && (e.reason.stack || e.reason.message)) || e.reason}`));
  window.addEventListener("error", (e) => {
    const el = e.target;
    if (el && el !== window && (el.src || el.href)) report(`falha ao carregar ${el.tagName} ${el.src || el.href}`);
  }, true);
  report(`script de janela ativo em ${location.href}`);
  const tauri = () => window.__TAURI_INTERNALS__;
  const control = (action, extra) => {
    const t = tauri();
    if (t) return t.invoke("win_control", Object.assign({ action }, extra || {})).catch(() => undefined);
    return Promise.resolve();
  };

  // ---- endereços local: e gradient: ----------------------------------------------------------

  const windowsHost = /Windows/i.test(navigator.userAgent);
  const schemeBase = (scheme) => (windowsHost ? `http://${scheme}.localhost/` : `${scheme}://localhost/`);
  const LOCAL = schemeBase("local");
  const GRADIENT = schemeBase("gradient");

  // Codifica também ( ) ' ! * para o endereço poder ir sem aspas dentro de url(...) no CSS.
  const encodePart = (text) => encodeURIComponent(text).replace(/[!'()*]/g, (c) => "%" + c.charCodeAt(0).toString(16).toUpperCase());

  function rewriteUrl(value) {
    if (typeof value !== "string") return value;
    if (value.startsWith("local:")) return LOCAL + encodePart(value.slice(6));
    if (value.startsWith("gradient:")) return GRADIENT + encodePart(value.slice(9));
    return value;
  }

  function rewriteCss(value) {
    if (typeof value !== "string" || (value.indexOf("local:") < 0 && value.indexOf("gradient:") < 0)) return value;
    return value
      .replace(/url\(\s*(["'])((?:local|gradient):.*?)\1\s*\)/g, (_m, quote, inner) => `url(${quote}${rewriteUrl(inner)}${quote})`)
      .replace(/url\(\s*(local:[^)"'\s]*|gradient:[a-z-]+\([^)]*\))\s*\)/g, (_m, inner) => `url(${rewriteUrl(inner)})`);
  }


  function rewriteSrcset(value) {
    if (typeof value !== "string" || value.indexOf("local:") < 0) return value;
    return value
      .split(",")
      .map((part) => {
        const trimmed = part.trim();
        const space = trimmed.search(/\s/);
        if (space < 0) return rewriteUrl(trimmed);
        return rewriteUrl(trimmed.slice(0, space)) + trimmed.slice(space);
      })
      .join(", ");
  }

  window.__medusaRewriteUrl = rewriteUrl;

  const URL_ATTRS = new Set(["src", "href", "poster", "data"]);
  const nativeSetAttribute = Element.prototype.setAttribute;
  Element.prototype.setAttribute = function setAttribute(name, value) {
    const key = String(name).toLowerCase();
    if (typeof value === "string") {
      if (URL_ATTRS.has(key)) value = rewriteUrl(value);
      else if (key === "style") value = rewriteCss(value);
      else if (key === "srcset") value = rewriteSrcset(value);
    }
    return nativeSetAttribute.call(this, name, value);
  };

  function patchProperty(proto, prop, transform) {
    if (!proto) return;
    const descriptor = Object.getOwnPropertyDescriptor(proto, prop);
    if (!descriptor || typeof descriptor.set !== "function") return;
    Object.defineProperty(proto, prop, {
      configurable: true,
      enumerable: descriptor.enumerable,
      get: descriptor.get,
      set(value) {
        descriptor.set.call(this, transform(value));
      },
    });
  }

  patchProperty(window.HTMLImageElement && HTMLImageElement.prototype, "src", rewriteUrl);
  patchProperty(window.HTMLImageElement && HTMLImageElement.prototype, "srcset", rewriteSrcset);
  patchProperty(window.HTMLSourceElement && HTMLSourceElement.prototype, "src", rewriteUrl);
  patchProperty(window.HTMLSourceElement && HTMLSourceElement.prototype, "srcset", rewriteSrcset);
  patchProperty(window.HTMLMediaElement && HTMLMediaElement.prototype, "src", rewriteUrl);
  patchProperty(window.HTMLVideoElement && HTMLVideoElement.prototype, "poster", rewriteUrl);
  patchProperty(window.HTMLAnchorElement && HTMLAnchorElement.prototype, "href", rewriteUrl);
  patchProperty(window.HTMLLinkElement && HTMLLinkElement.prototype, "href", rewriteUrl);

  const styleProto = window.CSSStyleDeclaration && CSSStyleDeclaration.prototype;
  if (styleProto) {
    const nativeSetProperty = styleProto.setProperty;
    styleProto.setProperty = function setProperty(name, value, priority) {
      return nativeSetProperty.call(this, name, rewriteCss(value), priority);
    };
    for (const prop of ["background", "backgroundImage", "cssText", "content", "listStyleImage", "maskImage", "webkitMaskImage", "borderImage", "borderImageSource"]) {
      patchProperty(styleProto, prop, rewriteCss);
    }
  }

  const nativeFetch = window.fetch;
  window.fetch = function fetch(input, init) {
    if (typeof input === "string") input = rewriteUrl(input);
    return nativeFetch.call(this, input, init);
  };
  const nativeOpen = XMLHttpRequest.prototype.open;
  XMLHttpRequest.prototype.open = function open(method, url, ...rest) {
    return nativeOpen.call(this, method, rewriteUrl(url), ...rest);
  };

  // ---- links para fora ------------------------------------------------------------------------

  function openOutside(url) {
    const t = tauri();
    if (t && url) void t.invoke("win_open_url", { url: String(url) }).catch(() => undefined);
  }

  // window.close() da página (ex.: "Sair do Big Picture") fecha a janela, como no Electron.
  window.close = function close() {
    void control("close");
  };

  // Endereço da própria interface (ex.: http://tauri.localhost/index.html#/game/...): só existe aqui
  // dentro, então nunca vai para o navegador.
  function isOwnPage(href) {
    try {
      return new URL(href, location.href).origin === location.origin;
    } catch {
      return false;
    }
  }

  window.open = function open(url) {
    if (url && !isOwnPage(String(url))) openOutside(String(url));
    return null;
  };

  function onLinkClick(event) {
    if (event.defaultPrevented || event.button > 1) return;
    const anchor = event.target && event.target.closest ? event.target.closest("a[href]") : null;
    if (!anchor) return;
    const href = anchor.href;
    if (!/^(https?:|mailto:)/i.test(href)) return;
    if (!isOwnPage(href)) {
      event.preventDefault();
      openOutside(href);
      return;
    }
    // Link da Medusa com a roda do mouse, Ctrl ou Shift: num navegador abriria outra aba ou janela.
    const newWindow = event.button === 1 || event.ctrlKey || event.metaKey || event.shiftKey || anchor.target === "_blank";
    if (!newWindow) return;
    event.preventDefault();
    // Ctrl/Shift + clique abre aqui mesmo; a roda (usada para rolar a página) não faz nada.
    if (event.button === 0) location.hash = new URL(href).hash;
  }
  document.addEventListener("click", onLinkClick, false);
  document.addEventListener("auxclick", onLinkClick, false);

  // ---- atalhos do navegador embutido e menu de contexto ---------------------------------------

  const isEditable = (el) =>
    !!el && (el.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(el.tagName || ""));

  window.addEventListener(
    "keydown",
    (event) => {
      const key = (event.key || "").toLowerCase();
      const ctrl = event.ctrlKey || event.metaKey;
      const blocked =
        key === "f5" ||
        key === "f3" ||
        key === "f7" ||
        (key === "f12" && !config.devtools) ||
        (ctrl && ["r", "p", "f", "g", "j", "h", "u", "s", "n", "t", "w", "=", "+", "-", "0"].includes(key)) ||
        (event.altKey && (key === "arrowleft" || key === "arrowright")) ||
        key === "browserback" ||
        key === "browserforward";
      if (blocked) event.preventDefault();
    },
    true
  );

  window.addEventListener(
    "wheel",
    (event) => {
      if (event.ctrlKey) event.preventDefault();
    },
    { passive: false, capture: true }
  );

  window.addEventListener("contextmenu", (event) => {
    if (!isEditable(event.target) && !config.devtools) event.preventDefault();
  });

  // Mesmo bloqueio do Electron: soltar um arquivo na janela não abre o arquivo como página.
  window.addEventListener("dragover", (event) => {
    if (event.dataTransfer && [...(event.dataTransfer.types || [])].includes("Files")) event.preventDefault();
  });
  window.addEventListener("drop", (event) => {
    if (event.dataTransfer && [...(event.dataTransfer.types || [])].includes("Files")) event.preventDefault();
  });

  // ---- arrastar a janela -----------------------------------------------------------------------

  const INTERACTIVE = /^(A|BUTTON|INPUT|SELECT|TEXTAREA|LABEL|VIDEO|AUDIO|IFRAME|SUMMARY)$/;
  const FALLBACK_DRAG = ".topnav, .header, .title-bar, [data-tauri-drag-region]";

  function regionOf(el) {
    try {
      const style = getComputedStyle(el);
      const value =
        style.getPropertyValue("app-region") ||
        style.getPropertyValue("-webkit-app-region") ||
        style.webkitAppRegion ||
        style.appRegion ||
        "";
      return String(value).trim();
    } catch {
      return "";
    }
  }

  let appRegionSupported = null;
  function detectAppRegionSupport() {
    if (appRegionSupported !== null) return appRegionSupported;
    try {
      const probe = document.createElement("div");
      probe.style.cssText = "-webkit-app-region: drag; position:absolute; left:-9999px;";
      (document.body || document.documentElement).appendChild(probe);
      appRegionSupported = regionOf(probe) === "drag";
      probe.remove();
    } catch {
      appRegionSupported = false;
    }
    return appRegionSupported;
  }

  function isDragTarget(target) {
    if (!target || target.nodeType !== 1) return false;
    if (target.closest && target.closest("#mds-window-controls")) return false;
    const supported = detectAppRegionSupport();
    for (let el = target; el && el.nodeType === 1; el = el.parentElement) {
      if (supported) {
        const region = regionOf(el);
        if (region === "no-drag") return false;
        if (region === "drag") return true;
      } else if (el.matches && el.matches(FALLBACK_DRAG)) {
        return true;
      }
      if (el !== target && INTERACTIVE.test(el.tagName)) return false;
      if (el === target && (INTERACTIVE.test(el.tagName) || isEditable(el))) return false;
    }
    return false;
  }

  // O Medusa.exe desliga as regiões de arrastar nativas do WebView2 (custavam ~1 s de CPU a cada
  // troca de página; ver native.rs), então o comportamento de barra de título fica todo aqui:
  //  • arrastar: só depois que o mouse anda alguns pixels (um clique simples não "prende" a janela);
  //  • duplo clique: maximizar/restaurar;
  //  • botão direito: menu do sistema (Restaurar, Mover, Tamanho, Minimizar, Maximizar, Fechar).
  const DRAG_THRESHOLD = 3;
  let pressed = null;

  document.addEventListener(
    "mousedown",
    (event) => {
      pressed = null;
      if (event.button !== 0 || !isDragTarget(event.target)) return;
      // Como na barra de título nativa: não seleciona texto nem tira o foco de onde estava.
      event.preventDefault();
      if (event.detail === 2) {
        if (config.resizable !== false && config.maximizable !== false) void control("toggleMaximize");
        return;
      }
      pressed = { x: event.screenX, y: event.screenY };
    },
    true
  );
  document.addEventListener(
    "mousemove",
    (event) => {
      if (!pressed) return;
      if ((event.buttons & 1) === 0) {
        pressed = null;
        return;
      }
      if (Math.max(Math.abs(event.screenX - pressed.x), Math.abs(event.screenY - pressed.y)) < DRAG_THRESHOLD) return;
      pressed = null;
      void control("startDragging");
    },
    true
  );
  document.addEventListener("mouseup", () => (pressed = null), true);
  window.addEventListener("blur", () => (pressed = null));
  document.addEventListener(
    "contextmenu",
    (event) => {
      if (!isDragTarget(event.target)) return;
      event.preventDefault();
      event.stopImmediatePropagation();
      void control("systemMenu");
    },
    true
  );

  // ---- botões da janela ------------------------------------------------------------------------

  const overlay = config.overlay;
  let maximized = !!config.maximized;
  let maximizeButton = null;

  const ICONS = {
    minimize: '<svg width="10" height="10" viewBox="0 0 10 10"><path d="M0 5h10" stroke="currentColor" stroke-width="1"/></svg>',
    maximize: '<svg width="10" height="10" viewBox="0 0 10 10"><rect x="0.5" y="0.5" width="9" height="9" fill="none" stroke="currentColor" stroke-width="1"/></svg>',
    restore:
      '<svg width="10" height="10" viewBox="0 0 10 10"><rect x="0.5" y="2.5" width="7" height="7" fill="none" stroke="currentColor" stroke-width="1"/><path d="M2.5 2.5V0.5h7v7h-2" fill="none" stroke="currentColor" stroke-width="1"/></svg>',
    close: '<svg width="10" height="10" viewBox="0 0 10 10"><path d="M0.5 0.5l9 9M9.5 0.5l-9 9" stroke="currentColor" stroke-width="1.1"/></svg>',
  };

  function installControls() {
    if (!overlay || document.getElementById("mds-window-controls")) return;
    const height = Math.max(24, Number(overlay.height) || 32);
    const symbol = overlay.symbolColor || "#c9d6d1";
    const background = overlay.color || "transparent";
    const style = document.createElement("style");
    style.id = "mds-window-controls-style";
    style.textContent = `
      #mds-window-controls{position:fixed;top:0;right:0;height:${height}px;display:flex;z-index:2147483647;
        background:${background};-webkit-app-region:no-drag;user-select:none;font-size:0}
      #mds-window-controls button{width:46px;height:100%;border:0;margin:0;padding:0;background:transparent;
        color:${symbol};display:flex;align-items:center;justify-content:center;cursor:default;outline:none;
        transition:background-color .1s linear}
      #mds-window-controls button:hover{background:rgba(255,255,255,.09)}
      #mds-window-controls button:active{background:rgba(255,255,255,.16)}
      #mds-window-controls button.mds-close:hover{background:#c42b1c;color:#fff}
      #mds-window-controls button.mds-close:active{background:#a52a1e;color:#fff}
      #mds-window-controls button:disabled{opacity:.35}
      #mds-window-controls button:disabled:hover{background:transparent}`;
    const bar = document.createElement("div");
    bar.id = "mds-window-controls";
    bar.setAttribute("aria-label", tr("Controles da janela"));
    // A interface traduz os textos; ao trocar de idioma, só as dicas mudam.
    const labels = [];
    window.addEventListener("medusa-language", () => {
      bar.setAttribute("aria-label", tr("Controles da janela"));
      for (const [button, text] of labels) button.title = tr(text);
      updateMaximize();
    });
    const make = (name, title, action, disabled) => {
      const button = document.createElement("button");
      button.type = "button";
      button.className = `mds-${name}`;
      button.title = tr(title);
      labels.push([button, title]);
      button.tabIndex = -1;
      button.innerHTML = ICONS[name];
      if (disabled) button.disabled = true;
      button.addEventListener("mousedown", (e) => e.stopPropagation());
      button.addEventListener("click", (e) => {
        e.preventDefault();
        e.stopPropagation();
        void control(action);
      });
      bar.appendChild(button);
      return button;
    };
    make("minimize", "Minimizar", "minimize", config.minimizable === false);
    maximizeButton = make(maximized ? "restore" : "maximize", maximized ? "Restaurar" : "Maximizar", "toggleMaximize", config.maximizable === false || config.resizable === false);
    make("close", "Fechar", "close", false);
    (document.head || document.documentElement).appendChild(style);
    document.documentElement.appendChild(bar);
  }

  function tr(text) {
    return typeof window.__medusaText === "function" ? window.__medusaText(text) : text;
  }

  function updateMaximize() {
    if (!maximizeButton) return;
    maximizeButton.innerHTML = maximized ? ICONS.restore : ICONS.maximize;
    maximizeButton.title = tr(maximized ? "Restaurar" : "Maximizar");
  }

  window.__medusaWinState = (state) => {
    if (!state) return;
    if (typeof state.maximized === "boolean" && state.maximized !== maximized) {
      maximized = state.maximized;
      updateMaximize();
    }
    document.documentElement.classList.toggle("mds-window-maximized", maximized);
    if (typeof state.focused === "boolean") document.documentElement.classList.toggle("mds-window-blurred", !state.focused);
  };

  if (overlay) {
    if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", installControls, { once: true });
    else installControls();
    // A interface pode recriar o <html>/<body>; garante que os botões continuem lá.
    const watch = () => {
      if (!document.documentElement) return;
      new MutationObserver(() => {
        if (!document.getElementById("mds-window-controls")) installControls();
      }).observe(document.documentElement, { childList: true });
    };
    if (document.documentElement) watch();
    else document.addEventListener("DOMContentLoaded", watch, { once: true });
  }
})();
