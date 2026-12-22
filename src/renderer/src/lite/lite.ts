// Medusa — janela do Modo Lite.
// Página sem React nem bibliotecas: só DOM. Lista a biblioteca, pesquisa, abre jogos (com a mesma
// verificação de saves da interface completa, feita no processo principal) e acompanha downloads.
// Nada de animação, imagem grande ou atualização mais de 1x por segundo.
import type { LiteGame } from "@types";
import { fill, isPortuguese, lookup, lookupMessage } from "@shared/l-core";
import type { Dictionary, Vars } from "@shared/l-core";
import "./lite.css";

const api = window.electron;
const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;

const list = $("list");
const search = $<HTMLInputElement>("search");
const empty = $("empty");
const more = $<HTMLButtonElement>("more");
const tabs = { library: $<HTMLButtonElement>("tab-library"), downloads: $<HTMLButtonElement>("tab-downloads") };
const counts = { library: $("count-library"), downloads: $("count-downloads") };

// Tradução sem i18next: só o arquivo do idioma escolhido (e o inglês, como reserva) é carregado.
const dictionaryFiles = import.meta.glob<Dictionary>("../../../locales/medusa/*.json", { import: "default" });
let dictionaries: Dictionary[] = [];
let language = "pt-BR";
const l = (text: string, vars?: Vars) => fill(lookup(text, dictionaries), vars);
const ln = (count: number, one: string, other: string) => l(count === 1 ? one : other, { count });
const msg = (text: string) => text;
const lmsg = (text: string) => lookupMessage(text, dictionaries);
async function loadLanguage(value: string) {
  language = value || "pt-BR";
  document.documentElement.lang = language;
  document.documentElement.dir = /^(ar|fa|he)\b/.test(language) ? "rtl" : "ltr";
  if (isPortuguese(language)) return;
  const read = (name: string) => dictionaryFiles[`../../../locales/medusa/${name}.json`]?.();
  const own = language.startsWith("en") ? undefined : (read(language) ?? read(language.split("-")[0]));
  dictionaries = (await Promise.all([own, read("en")])).filter((item): item is Dictionary => !!item);
  // Textos fixos da página (lite.html).
  for (const node of document.querySelectorAll<HTMLElement>("[data-l]")) node.textContent = l(node.dataset.l!);
  search.placeholder = l("Pesquisar na biblioteca");
  search.setAttribute("aria-label", l("Pesquisar na biblioteca"));
  $("tabs").setAttribute("aria-label", l("Seções"));
  Object.assign(window, { __medusaText: l });
  window.dispatchEvent(new Event("medusa-language"));
}

type Tab = "library" | "downloads";
const PAGE = 80;
let games: LiteGame[] = [];
let tab: Tab = "library";
let limit = PAGE;
let running = new Set<string>();
const launching = new Map<string, string>(); // id -> texto de progresso
const errors = new Map<string, string>();
let progress: { id: string; progress: number; speed: number; eta: number } | null = null;

const STATUS: Record<string, string> = {
  active: msg("Baixando"),
  waiting: msg("Na fila"),
  paused: msg("Pausado"),
  error: msg("Falhou"),
  complete: msg("Concluído"),
  seeding: msg("Semeando"),
  extracting: msg("Extraindo"),
};

const fold = (text: string) => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
const keyOf = (shop: string, objectId: string) => `${shop}:${objectId}`;

function formatBytes(bytes: number) {
  if (!bytes || bytes < 0) return "";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit++;
  }
  return `${value.toFixed(value >= 10 || unit === 0 ? 0 : 1)} ${units[unit]}`;
}

function formatPlaytime(ms: number) {
  const minutes = Math.floor(ms / 60000);
  if (minutes < 1) return "";
  if (minutes < 60) return `${minutes} min`;
  const hours = minutes / 60;
  return `${hours < 10 ? hours.toLocaleString(language, { minimumFractionDigits: 1, maximumFractionDigits: 1 }) : Math.round(hours)} h`;
}

function formatLastPlayed(iso: string | null) {
  if (!iso) return l("Nunca jogado");
  const days = Math.floor((Date.now() - Date.parse(iso)) / 86400000);
  if (days <= 0) return l("Jogado hoje");
  if (days === 1) return l("Jogado ontem");
  if (days < 30) return l("Jogado há {{count}} dias", { count: days });
  const months = Math.floor(days / 30);
  return months < 12 ? ln(months, "Jogado há {{count}} mês", "Jogado há {{count}} meses") : l("Jogado há mais de 1 ano");
}

// Ícone: o mesmo já salvo pela interface completa; sem ele, um quadrado com as iniciais.
function hue(text: string) {
  let h = 0;
  for (const char of text) h = (h * 31 + char.charCodeAt(0)) % 360;
  return h;
}
function initials(title: string) {
  const words = title.replace(/[^\p{L}\p{N} ]/gu, " ").split(/\s+/).filter(Boolean);
  return (words.length > 1 ? words[0][0] + words[1][0] : (words[0] ?? "?").slice(0, 2)).toUpperCase();
}
function iconFor(game: LiteGame) {
  const box = document.createElement("div");
  box.className = "icon";
  const fallback = () => {
    box.textContent = initials(game.title);
    const h = hue(game.title);
    box.style.background = `linear-gradient(135deg, hsl(${h} 55% 38%), hsl(${(h + 40) % 360} 60% 22%))`;
  };
  if (game.iconUrl) {
    const img = document.createElement("img");
    img.src = game.iconUrl;
    img.alt = "";
    img.loading = "lazy";
    img.decoding = "async";
    img.width = 40;
    img.height = 40;
    img.onerror = () => {
      img.remove();
      fallback();
    };
    box.append(img);
  } else fallback();
  return box;
}

function visibleGames() {
  const needle = fold(search.value.trim());
  return games.filter(
    (game) => (tab === "library" || !!game.download) && (!needle || fold(game.title).includes(needle))
  );
}

function subtitleFor(game: LiteGame) {
  if (errors.has(game.id)) return { text: errors.get(game.id)!, tone: "error" };
  if (launching.has(game.id)) return { text: launching.get(game.id)!, tone: "accent" };
  if (running.has(game.id)) return { text: l("Em execução"), tone: "success" };
  const parts = [formatLastPlayed(game.lastTimePlayed), formatPlaytime(game.playTimeInMilliseconds)].filter(Boolean);
  return { text: parts.join(" · "), tone: "" };
}

function downloadLine(game: LiteGame) {
  const d = game.download!;
  const live = progress && progress.id === game.id ? progress : null;
  const value = live ? live.progress : d.progress;
  const status = l(d.extracting ? "Extraindo" : d.queued && d.status !== "active" ? "Na fila" : STATUS[d.status ?? ""] ?? "Aguardando");
  const extra = live && d.status === "active" && live.speed > 0 ? ` · ${formatBytes(live.speed)}/s` : "";
  const size = d.fileSize ? " " + l("de {{tamanho}}", { tamanho: formatBytes(d.fileSize) }) : "";
  return { value, text: `${status} · ${Math.floor(value * 100)}%${size}${extra}` };
}

function actionFor(game: LiteGame): HTMLElement | null {
  const button = document.createElement("button");
  button.className = "button button--small";
  button.dataset.id = game.id;

  if (tab === "downloads" && game.download) {
    const d = game.download;
    if (d.extracting || !["active", "paused", "error", "waiting"].includes(d.status ?? "")) return null;
    const pause = d.status === "active" || d.status === "waiting" || d.queued;
    button.textContent = pause ? l("Pausar") : l("Retomar");
    button.onclick = async () => {
      button.disabled = true;
      try {
        if (pause) await api.pauseGameDownload(game.shop, game.objectId);
        else await api.resumeGameDownload(game.shop, game.objectId, "queueIfActive");
      } catch (error) {
        errors.set(game.id, error instanceof Error ? error.message : String(error));
      }
      await refresh();
    };
    return button;
  }

  const isRunning = running.has(game.id);
  if (isRunning) {
    const badge = document.createElement("span");
    badge.className = "running";
    badge.textContent = l("Aberto");
    return badge;
  }
  if (!game.executablePath) {
    button.textContent = l("Escolher .exe");
    button.onclick = () => void play(game);
    return button;
  }
  button.className = "play";
  button.title = l("Jogar {{jogo}}", { jogo: game.title });
  button.setAttribute("aria-label", l("Jogar {{jogo}}", { jogo: game.title }));
  button.innerHTML = '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M5 3.4v9.2a.6.6 0 0 0 .9.52l7.4-4.6a.6.6 0 0 0 0-1.04L5.9 2.88A.6.6 0 0 0 5 3.4Z"/></svg>';
  button.disabled = launching.has(game.id);
  button.onclick = () => void play(game);
  return button;
}

async function play(game: LiteGame) {
  errors.delete(game.id);
  let executable = game.executablePath ?? "";
  if (!executable) {
    const picked = await api.showOpenDialog({
      properties: ["openFile"],
      filters: [{ name: l("Jogo"), extensions: ["exe", "lnk", "bat"] }],
    });
    executable = picked.canceled ? "" : (picked.filePaths[0] ?? "");
    if (!executable) return;
  }
  launching.set(game.id, l("Abrindo…"));
  render();
  try {
    await api.openGame(game.shop, game.objectId, executable, game.launchOptions);
  } catch (error) {
    errors.set(game.id, error instanceof Error ? error.message.replace(/^Error invoking remote method '[^']+': (Error: )?/, "") : String(error));
  } finally {
    // O processo do jogo leva alguns segundos para aparecer; o texto some quando ele é detectado.
    setTimeout(() => {
      launching.delete(game.id);
      render();
    }, 4000);
    await refresh();
  }
}

function row(game: LiteGame) {
  const item = document.createElement("article");
  item.className = "row";
  item.dataset.id = game.id;
  const info = document.createElement("div");
  info.className = "row__info";
  const title = document.createElement("strong");
  title.textContent = game.title;
  title.title = game.title;
  const sub = document.createElement("small");
  sub.className = "row__sub";
  info.append(title, sub);

  if (tab === "downloads" && game.download) {
    const line = downloadLine(game);
    sub.textContent = line.text;
    const bar = document.createElement("div");
    bar.className = "bar-track";
    const fill = document.createElement("div");
    fill.className = "bar-fill";
    fill.style.width = `${Math.min(100, line.value * 100)}%`;
    bar.append(fill);
    info.append(bar);
  } else {
    const { text, tone } = subtitleFor(game);
    sub.textContent = text;
    if (tone) sub.dataset.tone = tone;
  }

  item.append(iconFor(game), info);
  const action = actionFor(game);
  if (action) item.append(action);
  return item;
}

function render() {
  const rows = visibleGames();
  const fragment = document.createDocumentFragment();
  for (const game of rows.slice(0, limit)) fragment.append(row(game));
  // Sem resultados: a mensagem fica no lugar da lista (e não lá embaixo, perto do rodapé).
  if (!rows.length) fragment.append(empty);
  list.replaceChildren(fragment);
  more.hidden = rows.length <= limit;
  counts.library.textContent = String(games.length);
  const downloads = games.filter((game) => game.download).length;
  counts.downloads.textContent = downloads ? String(downloads) : "";
  empty.hidden = rows.length > 0;
  empty.textContent = search.value.trim()
    ? l("Nenhum jogo encontrado.")
    : tab === "library"
      ? l("Sua biblioteca está vazia. Adicione jogos pela interface completa.")
      : l("Nenhum download em andamento.");
}

let refreshing = 0;
async function refresh() {
  const ticket = ++refreshing;
  const next = await api.getLiteLibrary();
  if (ticket !== refreshing) return;
  games = next;
  render();
}

// Atualização leve do progresso: só o texto e a largura da barra da linha que está baixando, 1x/s.
let pendingFrame = false;
function paintProgress() {
  pendingFrame = false;
  if (tab !== "downloads" || !progress) return;
  const game = games.find((item) => item.id === progress!.id);
  const element = list.querySelector<HTMLElement>(`.row[data-id="${CSS.escape(progress.id)}"]`);
  if (!game?.download || !element) return;
  const line = downloadLine(game);
  const sub = element.querySelector<HTMLElement>(".row__sub");
  const fill = element.querySelector<HTMLElement>(".bar-fill");
  if (sub) sub.textContent = line.text;
  if (fill) fill.style.width = `${Math.min(100, line.value * 100)}%`;
}

function selectTab(next: Tab) {
  tab = next;
  limit = PAGE;
  tabs.library.setAttribute("aria-pressed", String(next === "library"));
  tabs.downloads.setAttribute("aria-pressed", String(next === "downloads"));
  render();
}

tabs.library.onclick = () => selectTab("library");
tabs.downloads.onclick = () => selectTab("downloads");
search.oninput = () => {
  limit = PAGE;
  render();
};
search.onkeydown = (event) => {
  if (event.key !== "Enter") return;
  const first = visibleGames()[0];
  if (first && tab === "library" && !running.has(first.id)) void play(first);
};
document.addEventListener("keydown", (event) => {
  if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "f") {
    event.preventDefault();
    search.focus();
    search.select();
  }
});
more.onclick = () => {
  limit += PAGE;
  render();
};

const fullButton = $<HTMLButtonElement>("full");
fullButton.onclick = async () => {
  fullButton.disabled = true;
  const label = fullButton.querySelector("span")!;
  label.textContent = l("Reiniciando…");
  try {
    const result = await api.switchLiteMode(false);
    if (result.ok) return;
    label.textContent = result.reason === "game-running" ? l("Feche o jogo primeiro") : l("Interface completa");
  } catch {
    label.textContent = l("Interface completa");
  }
  setTimeout(() => {
    label.textContent = l("Interface completa");
    fullButton.disabled = false;
  }, 3000);
};

api.onDownloadsUpdated(() => void refresh());
api.onLibraryBatchComplete(() => void refresh());
api.onGamesRunning((rows) => {
  const next = new Set(rows.map((item) => item.id));
  if (next.size === running.size && [...next].every((id) => running.has(id))) return;
  for (const id of next) launching.delete(id);
  running = next;
  if (tab === "library") render();
});
api.onDownloadProgress((value) => {
  if (!value) {
    progress = null;
    return;
  }
  const id = keyOf(value.download.shop, value.download.objectId);
  const previous = progress;
  progress = { id, progress: value.progress, speed: value.downloadSpeed, eta: value.timeRemaining };
  const game = games.find((item) => item.id === id);
  if (game?.download) game.download.progress = value.progress;
  // Downloads novos ou que mudaram de estado recarregam a lista; o resto só repinta a barra.
  if (!game || previous?.id !== id) void refresh();
  else if (!pendingFrame) {
    pendingFrame = true;
    setTimeout(paintProgress, 1000);
  }
});
api.onLiteLaunchProgress(({ id, status, detail }) => {
  if (status === "cancelled") launching.delete(id);
  else if (status === "launching") launching.set(id, l("Iniciando o jogo…"));
  else if (status === "saves-ready") launching.set(id, (detail && lmsg(detail)) ?? l("Saves em dia"));
  else launching.set(id, (detail && lmsg(detail)) ?? l("Verificando saves…"));
  if (tab === "library") render();
});

void api
  .getLiteInfo()
  .then(async (info) => {
    $("version").textContent = `v${info.version}`;
    await loadLanguage(info.language);
  })
  .catch(() => undefined)
  .finally(() => void refresh());
search.focus();
