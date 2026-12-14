import "@fontsource-variable/inter";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Menu, type MenuOptions } from "@tauri-apps/api/menu";
import { LogicalPosition } from "@tauri-apps/api/dpi";
import {
  createElement,
  ArrowUp,
  Bell,
  BellOff,
  Check,
  ChevronDown,
  ChevronRight,
  ChevronsRight,
  Clock,
  Copy,
  Cpu,
  Download,
  FolderOpen,
  Ellipsis,
  ExternalLink,
  Focus,
  Gamepad2,
  House,
  Globe,
  GripVertical,
  Info,
  Keyboard,
  AppWindow,
  LayoutGrid,
  LayoutTemplate,
  MemoryStick,
  Minus,
  Moon,
  PanelLeft,
  PanelLeftClose,
  PanelLeftOpen,
  PanelRight,
  Pause,
  Power,
  PowerOff,
  Radio,
  Play,
  Plus,
  RefreshCw,
  RotateCw,
  Settings as SettingsIcon,
  SlidersHorizontal,
  Smartphone,
  Sparkles,
  Square,
  TriangleExclamationPoint,
  Upload,
  User,
  Volume2,
  WifiOff,
  VolumeX,
  X,
} from "lucide";

type Account = {
  id: string;
  name: string;
  url: string;
  muted: boolean;
  zoom: number;
  reload_hours: number;
  paused: boolean;
  /** "" (esperar o ↻), "4h" ou "23:30". */
  retake: string;
  /** Recarregar acima de tantos MB (0 = sem limite). */
  reload_mem_mb: number;
  /** Pausa programada: "" ou "23:00-07:00". */
  pause_at: string;
  /** Fora de vista, no máximo tantos quadros/s (0 = rodar normal). */
  economia: number;
  /** Id da aba ("" ou aba que não existe mais = primeira aba). */
  aba: string;
  /** Live: fechar a página com o canal offline. */
  offline_fechar: boolean;
  /** A página está fechada porque o canal ficou offline. */
  offline_pausada: boolean;
  /** A página está fechada porque o grupo (aba) foi desativado. */
  grupo_pausada: boolean;
  /** Pausada por um horário (da conta ou do grupo). */
  auto_paused: boolean;
  /** Live: canais em ordem de prioridade (ausente: só o canal do endereço). */
  fila?: string[];
};
/** Ao vivo ou offline (null: ainda não conferiu) e pontos do canal. */
type Live = { id: string; site: "Twitch" | "Kick"; ao_vivo: boolean | null; pontos: string; /** Canal que a página mostra. */ canal: string };
type Aba = { id: string; nome: string; desativada?: boolean; /** "" ou "23:00-07:00". */ pause_at?: string };
type Settings = {
  notifications: boolean;
  layout: string;
  celular: string;
  resumo_hora: string;
  /** Vazia: só existe a aba "Contas". */
  abas: Aba[];
  /** Aba aberta. */
  aba: string;
  lateral_recolhida: boolean;
  /** Avisar quando uma live começa. */
  aviso_live: boolean;
};

/** Níveis de zoom oferecidos pelos botões − e +. */
const ZOOM_STEPS = [0.25, 0.33, 0.5, 0.67, 0.75, 0.8, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2];
type Status =
  | "loading"
  | "ok"
  | "retrying"
  | "crashed"
  | "frozen"
  | "waiting"
  | "taken"
  | "blocked"
  | "login"
  | "paused";
type StatusEvent = { id: string; status: Status; detail: string | null };
/** Memória (bytes) e CPU (% de um núcleo) de uma conta; só vem no Linux. */
type Usage = { id: string; mem: number; cpu: number | null };

const STATUS_LABEL: Record<Status, string> = {
  loading: "Carregando",
  ok: "Rodando",
  retrying: "Sem conexão, tentando de novo",
  crashed: "Caiu, recarregando",
  frozen: "Travou, recarregando",
  waiting: "O jogo está esperando",
  taken: "Aberta em outro lugar",
  blocked: "Parada por um aviso do jogo",
  login: "Precisa entrar na conta",
  paused: "Pausada (página fechada, sem gastar memória)",
};
/** Cor do texto do status no cartão. */
const STATUS_TONE: Partial<Record<Status, "bad" | "warn">> = {
  taken: "bad",
  blocked: "bad",
  login: "bad",
  retrying: "warn",
  crashed: "warn",
  frozen: "warn",
  waiting: "warn",
};

// ------------------------------------------------------------ ícones

const ICONS = {
  "arrow-up": ArrowUp,
  bell: Bell,
  "bell-off": BellOff,
  check: Check,
  "chevron-down": ChevronDown,
  "chevron-right": ChevronRight,
  "chevrons-right": ChevronsRight,
  clock: Clock,
  copy: Copy,
  cpu: Cpu,
  download: Download,
  folder: FolderOpen,
  ellipsis: Ellipsis,
  "external-link": ExternalLink,
  globe: Globe,
  focus: Focus,
  "gamepad-2": Gamepad2,
  house: House,
  "grip-vertical": GripVertical,
  info: Info,
  keyboard: Keyboard,
  "app-window": AppWindow,
  "layout-grid": LayoutGrid,
  "layout-template": LayoutTemplate,
  "memory-stick": MemoryStick,
  minus: Minus,
  moon: Moon,
  "panel-left": PanelLeft,
  "panel-left-close": PanelLeftClose,
  "panel-left-open": PanelLeftOpen,
  "panel-right": PanelRight,
  pause: Pause,
  power: Power,
  "power-off": PowerOff,
  radio: Radio,
  play: Play,
  plus: Plus,
  "refresh-cw": RefreshCw,
  "rotate-cw": RotateCw,
  settings: SettingsIcon,
  "sliders-horizontal": SlidersHorizontal,
  smartphone: Smartphone,
  sparkles: Sparkles,
  square: Square,
  "triangle-alert": TriangleExclamationPoint,
  upload: Upload,
  user: User,
  "volume-2": Volume2,
  "wifi-off": WifiOff,
  "volume-x": VolumeX,
  x: X,
};
type IconName = keyof typeof ICONS;

function icon(name: IconName, size = 14): SVGElement {
  return createElement(ICONS[name], { width: size, height: size, "stroke-width": 1.5, class: "lucide" });
}

// Ícones fixos do HTML: <i data-icon="nome" data-size="16">.
for (const el of document.querySelectorAll<HTMLElement>("i[data-icon]")) {
  const svg = icon(el.dataset.icon as IconName, Number(el.dataset.size) || 14);
  for (const c of el.classList) svg.classList.add(c);
  el.replaceWith(svg);
}

// Dicas dos campos dos painéis: viram um ⓘ ao lado do rótulo.
for (const rotulo of document.querySelectorAll<HTMLElement>(".campo .rotulo")) {
  const campo = rotulo.closest<HTMLElement>(".campo")!;
  const dica = rotulo.dataset.ajuda ?? campo.title;
  if (!dica) continue;
  campo.removeAttribute("title");
  const i = document.createElement("span");
  i.className = "ajuda-i";
  i.title = dica;
  i.append(icon("info", 12));
  rotulo.append(i);
}

// ------------------------------------------------------------ elementos

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const cardsEl = $<HTMLDivElement>("chips");
const lateralEl = $<HTMLElement>("lateral");
const painelEl = $<HTMLElement>("painel");
const barraEl = $<HTMLElement>("barra");
const topoEl = $<HTMLElement>("topo");
const abasEl = $<HTMLDivElement>("abas");
const trilhoEl = $<HTMLDivElement>("trilho");
const lateralBtn = $<HTMLButtonElement>("lateral-btn");
const abaVaziaEl = $<HTMLElement>("aba-vazia");
const editAba = $<HTMLSelectElement>("edit-aba");
const editAbaField = $<HTMLDivElement>("edit-aba-field");
const editOffline = $<HTMLSelectElement>("edit-offline");
const editOfflineField = $<HTMLDivElement>("edit-offline-field");
const editFilaField = $<HTMLDivElement>("edit-fila-field");
const editNameField = $<HTMLLabelElement>("edit-name-field");
const editRetakeField = $<HTMLDivElement>("edit-retake-field");
const configForm = $<HTMLFormElement>("config-form");
const contasQtd = $<HTMLSpanElement>("contas-qtd");
const resumoContas = $<HTMLSpanElement>("resumo-contas");
const form = $<HTMLFormElement>("add-form");
const nameInput = $<HTMLInputElement>("add-name");
const nameField = $<HTMLLabelElement>("add-name-field");
const urlInput = $<HTMLInputElement>("add-url");
const urlField = $<HTMLLabelElement>("add-url-field");
const canalField = $<HTMLDivElement>("add-canal-field");
const addDica = $<HTMLParagraphElement>("add-dica");
const addDicaTexto = $<HTMLSpanElement>("add-dica-texto");
const addBtn = $<HTMLButtonElement>("add-btn");
const editForm = $<HTMLFormElement>("edit-form");
const editName = $<HTMLInputElement>("edit-name");
const editReload = $<HTMLSelectElement>("edit-reload");
const editRetake = $<HTMLSelectElement>("edit-retake");
const editRetakeAt = $<HTMLInputElement>("edit-retake-at");
const editMem = $<HTMLSelectElement>("edit-mem");
const editEconomia = $<HTMLSelectElement>("edit-economia");
const editPause = $<HTMLSelectElement>("edit-pause");
const editPauseTimes = $<HTMLSpanElement>("edit-pause-times");
const editPauseDe = $<HTMLInputElement>("edit-pause-de");
const editPauseAte = $<HTMLInputElement>("edit-pause-ate");
const editTitle = $<HTMLHeadingElement>("edit-title");
const editQuedas = $<HTMLOListElement>("edit-quedas");
const editDispTexto = $<HTMLSpanElement>("edit-disp-texto");
const editDispFaixa = $<HTMLDivElement>("edit-disp-faixa");
const notifyBtn = $<HTMLButtonElement>("notify-btn");
const avisosForm = $<HTMLFormElement>("avisos-form");
const avisosPc = $<HTMLInputElement>("avisos-pc");
const avisosCelular = $<HTMLInputElement>("avisos-celular");
const avisosTestar = $<HTMLButtonElement>("avisos-testar");
const avisosResultado = $<HTMLSpanElement>("avisos-resultado");
const avisosResumo = $<HTMLSelectElement>("avisos-resumo");
const avisosResumoHora = $<HTMLInputElement>("avisos-resumo-hora");
const avisosResumoAgora = $<HTMLButtonElement>("avisos-resumo-agora");
const avisosLive = $<HTMLInputElement>("avisos-live");
const grupoForm = $<HTMLFormElement>("grupo-form");
const grupoTitulo = $<HTMLHeadingElement>("grupo-titulo");
const grupoNome = $<HTMLInputElement>("grupo-nome");
const grupoPausa = $<HTMLSelectElement>("grupo-pausa");
const grupoPausaTimes = $<HTMLSpanElement>("grupo-pausa-times");
const grupoPausaDe = $<HTMLInputElement>("grupo-pausa-de");
const grupoPausaAte = $<HTMLInputElement>("grupo-pausa-ate");
const grupoAtivo = $<HTMLInputElement>("grupo-ativo");
const muteAllBtn = $<HTMLButtonElement>("mute-all-btn");
const reloadAllBtn = $<HTMLButtonElement>("reload-all-btn");
const updateBtn = $<HTMLButtonElement>("update-btn");
const modosEl = $<HTMLDivElement>("modos");
const modoBtns = [...modosEl.querySelectorAll<HTMLButtonElement>("button[data-modo]")];
const totalEl = $<HTMLSpanElement>("total");
const totalMem = $<HTMLSpanElement>("total-mem");
const totalCpu = $<HTMLSpanElement>("total-cpu");
const totalSep = $<HTMLSpanElement>("total-sep");
const errorEl = $<HTMLParagraphElement>("error");
const emptyEl = $<HTMLElement>("empty");
const grupoBtn = $<HTMLButtonElement>("grupo-btn");
const grupoDesativadoEl = $<HTMLElement>("grupo-desativado");

let accounts: Account[] = [];
const statuses = new Map<string, StatusEvent>();
const lives = new Map<string, Live>();
const usage = new Map<string, Usage>();
let focused: string | null = null;
let confirmingRemove: string | null = null;
let errorTimer: number | undefined;
let settings: Settings = {
  notifications: true,
  layout: "auto",
  celular: "",
  resumo_hora: "",
  abas: [],
  aba: "",
  lateral_recolhida: false,
  aviso_live: true,
};
type Painel = "conta" | "edit" | "avisos" | "config" | "add" | "grupo";
/** Painel aberto à direita (um por vez). */
let painel: Painel | null = null;
/** Conta sendo editada no painel. */
let editing: Account | null = null;
/** Conta selecionada (clique no cartão): mostrada no painel "conta". */
let selecionada: string | null = null;
/** Grupo (aba) sendo editado no painel. */
let grupoEditando: string | null = null;

// ------------------------------------------------------------ atalhos (barra lateral)

const isMac = /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent);
const MOD = isMac ? "⌘" : "Ctrl";
for (const el of document.querySelectorAll<HTMLElement>("kbd.mod")) el.textContent = MOD;
reloadAllBtn.title = `Recarregar todas (${MOD}+Shift+R)`;

// ------------------------------------------------------------ utilidades

function showError(msg: string) {
  errorEl.textContent = "⚠ " + msg;
  errorEl.title = msg + "\n(clique para fechar)";
  errorEl.hidden = false;
  clearTimeout(errorTimer);
  errorTimer = window.setTimeout(() => (errorEl.hidden = true), 5000);
}
errorEl.addEventListener("click", () => (errorEl.hidden = true));

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T | undefined> {
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    showError(String(e));
    return undefined;
  }
}

function button(content: string | Node, title: string, onClick: () => void, cls = "") {
  const b = document.createElement("button");
  b.type = "button";
  b.append(content);
  b.title = title;
  if (cls) b.className = cls;
  b.addEventListener("click", onClick);
  return b;
}

/** Próximo nível de zoom na direção `dir` (-1 ou +1). */
function stepZoom(current: number, dir: -1 | 1): number {
  if (dir > 0) return ZOOM_STEPS.find((z) => z > current + 0.001) ?? ZOOM_STEPS.at(-1)!;
  return [...ZOOM_STEPS].reverse().find((z) => z < current - 0.001) ?? ZOOM_STEPS[0];
}

async function setZoom(acc: Account, zoom: number) {
  const applied = await call<number>("set_zoom", { id: acc.id, zoom });
  if (applied !== undefined) {
    acc.zoom = applied;
    render();
  }
}

function renderNotifyBtn() {
  const celular = settings.celular !== "";
  notifyBtn.replaceChildren(icon(settings.notifications ? "bell" : "bell-off", 15));
  if (celular) {
    const cel = icon("smartphone", 13);
    cel.classList.add("celular");
    notifyBtn.append(cel);
  }
  notifyBtn.classList.toggle("off", !settings.notifications && !celular);
  notifyBtn.title =
    (settings.notifications ? "Notificações ligadas neste computador" : "Notificações desligadas neste computador") +
    (celular ? "\nAvisos também no celular" : "") +
    (celular && settings.resumo_hora ? `\nResumo diário às ${settings.resumo_hora}` : "") +
    "\nClique para configurar os avisos";
}

async function setFocus(id: string | null) {
  focused = id;
  await call("set_focus_account", { id });
  render();
}

// ------------------------------------------------------------ lives (Twitch e Kick)

/**
 * "Twitch" ou "Kick" se a conta é desses sites (o login é do site). Quem sabe
 * é o Rust (`live-status`); antes da primeira checagem vale o endereço.
 */
function siteDe(acc: Account): "Twitch" | "Kick" | null {
  const live = lives.get(acc.id);
  if (live) return live.site;
  try {
    const h = new URL(acc.url).hostname.toLowerCase();
    const e = (d: string) => h === d || h.endsWith("." + d);
    return e("twitch.tv") ? "Twitch" : e("kick.com") ? "Kick" : null;
  } catch {
    return null;
  }
}
/** Nome do canal no endereço da live ("" se não é a página de um canal). */
function canalDe(acc: Account) {
  try {
    const partes = new URL(acc.url).pathname.split("/").filter(Boolean);
    return partes.length === 1 ? partes[0].toLowerCase() : "";
  } catch {
    return "";
  }
}

/** A conta é a página de um canal (uma live)? */
function ehLive(acc: Account) {
  if (lives.has(acc.id)) return true;
  if (!siteDe(acc)) return false;
  try {
    return new URL(acc.url).pathname.split("/").filter(Boolean).length === 1;
  } catch {
    return false;
  }
}

function retakeLabel(retake: string) {
  if (retake.includes(":")) return `às ${retake}`;
  const h = parseInt(retake);
  return `após ${h} ${h === 1 ? "hora" : "horas"}`;
}

// ------------------------------------------------------------ espaço das contas

/**
 * Conta ao Rust quanto da janela a interface ocupa (barra de cima, barra
 * lateral, painel aberto e barra de baixo); as contas ficam no que sobra.
 */
let chromeAtual = "";
function syncChrome() {
  const chrome = {
    top: topoEl.offsetHeight,
    left: lateralEl.offsetWidth,
    right: painelEl.hidden ? 0 : painelEl.offsetWidth,
    bottom: barraEl.offsetHeight,
  };
  const chave = JSON.stringify(chrome);
  if (chave === chromeAtual) return;
  chromeAtual = chave;
  call("set_chrome", chrome).then((r) => {
    if (r === undefined) chromeAtual = ""; // tenta de novo no próximo render
  });
}
window.addEventListener("resize", syncChrome);

// ------------------------------------------------------------ painel à direita

function abrirPainel(p: Painel) {
  if (p !== "edit") editing = null;
  if (p !== "grupo") grupoEditando = null;
  // Os ajustes da conta selecionada voltam para o painel dela ao fechar.
  if (p !== "conta" && !(p === "edit" && editing?.id === selecionada)) selecionada = null;
  painel = p;
  render();
}

function fecharPainel() {
  const voltar = painel === "edit" && selecionada !== null && editing?.id === selecionada;
  painel = voltar ? "conta" : null;
  if (!voltar) selecionada = null;
  editing = null;
  grupoEditando = null;
  removendoNoPainel = false;
  render();
  if (voltar) carregarConta();
}

for (const b of painelEl.querySelectorAll<HTMLButtonElement>(".fechar:not(.ajustes)")) b.addEventListener("click", fecharPainel);
window.addEventListener("keydown", (e) => {
  if (e.key === "Escape" && painel && !renomeando) fecharPainel();
  else if (e.key === "Escape" && regrasAberta) fecharRegras();
});

// ------------------------------------------------------------ editar conta

editPause.addEventListener("change", () => {
  editPauseTimes.hidden = editPause.value !== "on";
  if (!editPauseTimes.hidden) editPauseDe.focus();
});

editRetake.addEventListener("change", () => {
  editRetakeAt.hidden = editRetake.value !== "at";
  if (!editRetakeAt.hidden) editRetakeAt.focus();
});

type Queda = { inicio: number; fim: number | null; status: Status; detalhe: string | null };
/** Quedas de cada conta nas últimas 24 h (para a dica do nome). */
let quedas24 = new Map<string, number>();
/** Fração do tempo no ar nas últimas 24 h (para a dica do nome). */
let noAr24 = new Map<string, number>();
let quedasTimer: number | undefined;

function refreshQuedas() {
  clearTimeout(quedasTimer);
  quedasTimer = window.setTimeout(async () => {
    const [q, d] = await Promise.all([
      call<Record<string, number>>("quedas_24h"),
      call<Record<string, number>>("disponibilidade_24h"),
    ]);
    quedas24 = new Map(Object.entries(q ?? {}));
    noAr24 = new Map(Object.entries(d ?? {}));
    render();
    if (painel === "conta") carregarConta();
  }, 1000);
}
// A disponibilidade muda com o tempo, mesmo sem mudança de status.
setInterval(refreshQuedas, 60_000);

/** "99,3%": nunca arredonda para 100% se houve tempo fora. */
function formatNoAr(fracao: number) {
  if (fracao >= 1) return "100%";
  const v = Math.min(99.9, Math.floor(fracao * 1000) / 10);
  return `${v.toLocaleString("pt-BR", { maximumFractionDigits: 1 })}%`;
}

type Hora = { h: number; ligada: number; fora: number };
type Disp = { horas: Hora[]; ligada_24h: number; fora_24h: number; ligada_7d: number; fora_7d: number };

async function loadDisponibilidade(acc: Account) {
  const d = await call<Disp>("disponibilidade", { id: acc.id });
  if (!d || editing?.id !== acc.id) return;
  const trecho = (ligada: number, fora: number, quando: string) =>
    `${formatNoAr(1 - fora / ligada)} ${quando}` + (fora ? ` (fora ${formatDur(fora * 1000)})` : "");
  editDispTexto.textContent =
    d.ligada_7d === 0
      ? "Ainda sem dados: mede enquanto a conta está aberta."
      : [
          d.ligada_24h ? trecho(d.ligada_24h, d.fora_24h, "nas últimas 24 h") : null,
          d.ligada_7d > d.ligada_24h ? trecho(d.ligada_7d, d.fora_7d, "em 7 dias") : null,
        ]
          .filter(Boolean)
          .join(" · ");
  editDispFaixa.replaceChildren(...faixaCelulas(d.horas));
}

/** A faixa das últimas 24 h: um quadradinho por hora (verde, amarelo, vermelho ou fechada). */
function faixaCelulas(horas: Hora[]) {
  return horas.map((x) => {
      const cel = document.createElement("span");
      const de = new Date(x.h * 3600_000).toLocaleTimeString("pt-BR", { hour: "2-digit", minute: "2-digit" });
      const fracao = x.ligada ? x.fora / x.ligada : 0;
      cel.className = !x.ligada ? "sem" : x.fora === 0 ? "ok" : fracao < 0.1 ? "pouco" : "muito";
      cel.title = !x.ligada
        ? `${de}: conta fechada`
        : `${de}: aberta ${formatDur(x.ligada * 1000)}` + (x.fora ? `, fora ${formatDur(x.fora * 1000)}` : ", sem quedas");
      return cel;
  });
}

/** "99,3%" e quanto tempo ficou fora. */
function noArTexto(ligada: number, fora: number) {
  return {
    pct: formatNoAr(1 - fora / ligada),
    title: `aberta ${formatDur(ligada * 1000)}` + (fora ? `, fora ${formatDur(fora * 1000)}` : ", sem quedas"),
  };
}

function formatDur(ms: number) {
  const s = Math.round(ms / 1000);
  if (s < 60) return `${s} s`;
  const m = Math.round(s / 60);
  if (m < 60) return `${m} min`;
  const h = Math.floor(m / 60);
  return m % 60 ? `${h} h ${m % 60} min` : `${h} h`;
}

function formatQuando(ms: number) {
  const d = new Date(ms);
  const hm = d.toLocaleTimeString("pt-BR", { hour: "2-digit", minute: "2-digit" });
  const hoje = new Date();
  if (d.toDateString() === hoje.toDateString()) return `hoje ${hm}`;
  const ontem = new Date(hoje.getTime() - 86400000);
  if (d.toDateString() === ontem.toDateString()) return `ontem ${hm}`;
  return `${d.toLocaleDateString("pt-BR", { day: "2-digit", month: "2-digit" })} ${hm}`;
}

async function loadHistorico(acc: Account) {
  const list = (await call<Queda[]>("historico", { id: acc.id })) ?? [];
  if (editing?.id !== acc.id) return;
  if (list.length === 0) {
    const li = document.createElement("li");
    li.className = "vazio";
    li.textContent = "Nenhuma queda registrada.";
    editQuedas.replaceChildren(li);
  } else {
    editQuedas.replaceChildren(
      ...list.map((q) => {
        const li = document.createElement("li");
        const dot = document.createElement("span");
        dot.className = "dot " + q.status;
        const quando = document.createElement("span");
        quando.className = "quando";
        quando.textContent = formatQuando(q.inicio);
        const motivo = document.createElement("span");
        motivo.className = "motivo";
        motivo.textContent = (STATUS_LABEL[q.status] ?? q.status) + (q.detalhe ? `: ${q.detalhe}` : "");
        motivo.title = motivo.textContent;
        const dur = document.createElement("span");
        dur.className = "dur";
        dur.textContent = q.fim === null ? "ainda fora" : formatDur(q.fim - q.inicio);
        li.append(dot, quando, motivo, dur);
        return li;
      }),
    );
  }
}

function openEditor(acc: Account) {
  resetSair();
  editing = acc;
  editName.value = acc.name;
  editReload.value = String(acc.reload_hours ?? 0);
  const retake = acc.retake ?? "";
  const at = retake.includes(":");
  editRetake.value = at ? "at" : retake;
  editRetakeAt.value = at ? retake : "07:00";
  editRetakeAt.hidden = !at;
  editMem.value = String(acc.reload_mem_mb ?? 0);
  editEconomia.value = String(acc.economia ?? 0);
  const [de, ate] = (acc.pause_at ?? "").split("-");
  editPause.value = ate ? "on" : "";
  editPauseDe.value = de && ate ? de : "23:00";
  editPauseAte.value = ate ?? "07:00";
  editPauseTimes.hidden = !ate;
  const abas = listaAbas();
  editAbaField.hidden = abas.length < 2;
  editAba.replaceChildren(
    ...abas.map((a) => {
      const o = document.createElement("option");
      o.value = a.id;
      o.textContent = a.nome;
      return o;
    }),
  );
  editAba.value = abaDe(acc.aba);
  const live = ehLive(acc);
  editOfflineField.hidden = !live;
  editOffline.value = acc.offline_fechar ? "fechar" : "manter";
  // Live não tem nome próprio: é o do canal que está passando.
  editNameField.hidden = live;
  editName.required = !live;
  editFilaField.hidden = !live;
  // Sem fila, começa pelo canal da conta: é só pôr os próximos embaixo.
  if (live) editCanais.preencher(siteDe(acc) === "Kick" ? "kick" : "twitch", acc.fila?.length ? acc.fila : [canalDe(acc)]);
  editRetakeField.hidden = live;
  const site = siteDe(acc);
  sairBtn.title = site
    ? `Sai da ${site} (o login é um só para todas as lives da ${site}: todas saem juntas) e abre a página de novo, para entrar com outro usuário`
    : SAIR_TITLE;
  editQuedas.replaceChildren();
  editDispTexto.textContent = "";
  editDispFaixa.replaceChildren();
  loadHistorico(acc);
  loadDisponibilidade(acc);
  abrirPainel("edit");
  editForm.querySelector(".conteudo")!.scrollTop = 0;
  if (live) editCanais.focar();
  else {
    editName.focus();
    editName.select();
  }
}

// ------------------------------------------------------------ painel da conta selecionada

const contaPainel = $<HTMLElement>("conta-painel");
const contaGrupo = $<HTMLSpanElement>("conta-grupo");
const contaAvatar = $<HTMLDivElement>("conta-avatar");
const contaIniciais = $<HTMLSpanElement>("conta-iniciais");
const contaDot = $<HTMLSpanElement>("conta-dot");
const contaNome = $<HTMLHeadingElement>("conta-nome");
const contaSub = $<HTMLSpanElement>("conta-sub");
const contaChips = $<HTMLDivElement>("conta-chips");
const contaAcoes = $<HTMLDivElement>("conta-acoes");
const contaInicio = $<HTMLButtonElement>("conta-inicio");
const contaRecarregar = $<HTMLButtonElement>("conta-recarregar");
const contaSom = $<HTMLButtonElement>("conta-som");
const contaJanela = $<HTMLButtonElement>("conta-janela");
const contaZoomLinha = $<HTMLDivElement>("conta-zoom-linha");
const contaZoom = $<HTMLSpanElement>("conta-zoom");
const contaUso = $<HTMLElement>("conta-uso");
const contaMem = $<HTMLElement>("conta-mem");
const contaMemGraf = document.getElementById("conta-mem-graf") as unknown as SVGSVGElement;
const contaCpuBox = $<HTMLDivElement>("conta-cpu-box");
const contaCpu = $<HTMLElement>("conta-cpu");
const contaCpuGraf = document.getElementById("conta-cpu-graf") as unknown as SVGSVGElement;
const contaOtimizar = $<HTMLElement>("conta-otimizar");
const contaAuto = $<HTMLInputElement>("conta-auto");
const contaAutoTexto = $<HTMLSpanElement>("conta-auto-texto");
const contaHist = $<HTMLOListElement>("conta-hist");
const contaHistQtd = $<HTMLSpanElement>("conta-hist-qtd");
const contaNoAr = $<HTMLElement>("conta-noar");
const contaSite = $<HTMLSpanElement>("conta-site");
const contaAtalho = $<HTMLSpanElement>("conta-atalho");
const contaNoArPct = $<HTMLElement>("conta-noar-pct");
const contaNoArSub = $<HTMLSpanElement>("conta-noar-sub");
const contaNoAr7d = $<HTMLSpanElement>("conta-noar-7d");
const contaNoArFaixa = $<HTMLDivElement>("conta-noar-faixa");
const contaFoco = $<HTMLButtonElement>("conta-foco");
const contaDesligar = $<HTMLButtonElement>("conta-desligar");
const contaMais = $<HTMLButtonElement>("conta-mais");

/** Contas numa janela própria ("pop out"; ver `soltas.rs`). */
let soltas = new Set<string>();
/** Leva a conta para uma janela própria (ou traz a janela dela para a frente). */
const soltar = (id: string) => call("soltar_conta", { id });

/** Últimas leituras de uso de cada conta (uma a cada 5 s: 12 = o último minuto). */
const usoHist = new Map<string, Usage[]>();
const USO_PONTOS = 12;
/** Desde quando cada conta está aberta (a primeira vez que foi vista aberta). */
const abertaDesde = new Map<string, number>();
/** Quedas e tempo aberta hoje da conta selecionada. */
let contaQuedas: Queda[] = [];
let contaHoje: number | null = null;
/** No ar da conta do painel (24 h e 7 dias). */
let contaDisp: Disp | null = null;
/** "Remover conta" do ⋯ esperando a confirmação no rodapé. */
let removendoNoPainel = false;
let removendoTimer: number | undefined;

/** As lives de um site dividem os processos (no Linux): o uso vem como "site-twitch". */
function usoId(acc: Account) {
  if (usage.has(acc.id) || usoHist.has(acc.id)) return acc.id;
  const site = siteDe(acc);
  return site ? `site-${site.toLowerCase()}` : acc.id;
}

function marcarAbertas() {
  for (const a of accounts) {
    if (a.paused) abertaDesde.delete(a.id);
    else if (!abertaDesde.has(a.id)) abertaDesde.set(a.id, accounts === primeiraLista ? performance.timeOrigin : Date.now());
  }
}
/** A primeira lista vem com o app abrindo: as contas abertas abriram com ele. */
let primeiraLista: Account[] | null = null;

/**
 * Clique num cartão (ou no trilho) seleciona a conta e abre o painel dela; dois
 * cliques expandem. O cartão é refeito entre os cliques, então o `dblclick` do
 * navegador não funciona: conta na mão.
 */
let ultimoClique: { id: string; t: number } | null = null;
function cliqueNaConta(acc: Account) {
  const agora = Date.now();
  if (ultimoClique?.id === acc.id && agora - ultimoClique.t < 400) {
    ultimoClique = null;
    if (selecionada !== acc.id || painel !== "conta") selecionar(acc.id);
    if (!acc.paused) setFocus(focused === acc.id ? null : acc.id);
    return;
  }
  ultimoClique = { id: acc.id, t: agora };
  selecionar(acc.id);
}

function selecionar(id: string) {
  if (painel === "conta" && selecionada === id) {
    fecharPainel();
    return;
  }
  selecionada = id;
  removendoNoPainel = false;
  contaQuedas = [];
  contaHoje = null;
  contaDisp = null;
  abrirPainel("conta");
  contaPainel.querySelector(".conteudo")!.scrollTop = 0;
  carregarConta();
}

async function carregarConta() {
  const id = selecionada;
  if (!id) return;
  const [q, d] = await Promise.all([call<Queda[]>("historico", { id }), call<Disp>("disponibilidade", { id })]);
  if (selecionada !== id) return;
  contaQuedas = q ?? [];
  contaDisp = d ?? null;
  if (d) {
    const meiaNoite = new Date();
    meiaNoite.setHours(0, 0, 0, 0);
    contaHoje = d.horas.filter((x) => x.h * 3600_000 >= meiaNoite.getTime()).reduce((t, x) => t + x.ligada, 0);
  }
  if (painel === "conta") renderConta();
}

/** "pokeidle.io" (sem "www."); live: "twitch.tv/canal". */
function enderecoCurto(acc: Account) {
  try {
    const u = new URL(acc.url);
    const host = u.hostname.replace(/^www\./, "");
    const caminho = siteDe(acc) ? u.pathname.replace(/\/+$/, "") : "";
    return host + caminho;
  } catch {
    return "";
  }
}

function iniciais(nome: string) {
  const partes = nome.trim().split(/\s+/).filter(Boolean);
  const s = partes.length > 1 ? partes[0][0] + partes[1][0] : (partes[0] ?? "?").slice(0, 2);
  return s.toUpperCase();
}

/** Cor do avatar: sempre a mesma para a mesma conta. */
function corDe(id: string) {
  let h = 0;
  for (const c of id) h = (h * 31 + c.charCodeAt(0)) % 360;
  return `hsl(${h} 38% 30%)`;
}

function chip(ic: IconName, texto: string, title = "") {
  const c = document.createElement("span");
  c.className = "chip";
  c.append(icon(ic, 12), texto);
  if (title) c.title = title;
  return c;
}

function zoomControles(acc: Account) {
  const zoom = acc.zoom ?? 1;
  const level = button(`${Math.round(zoom * 100)}%`, "Zoom da página (clique para voltar a 100%)", () => setZoom(acc, 1));
  level.classList.add("level");
  return [
    button(icon("minus", 13), "Diminuir zoom", () => setZoom(acc, stepZoom(zoom, -1))),
    level,
    button(icon("plus", 13), "Aumentar zoom", () => setZoom(acc, stepZoom(zoom, 1))),
  ];
}

function renderConta() {
  const acc = accounts.find((a) => a.id === selecionada);
  if (!acc) return;
  const st = statuses.get(acc.id);
  const live = lives.get(acc.id);
  const abas = listaAbas();
  const site = siteDe(acc);

  contaGrupo.replaceChildren(icon(site ? "radio" : "gamepad-2", 13), abas.find((a) => a.id === abaDe(acc.aba))!.nome);
  contaIniciais.textContent = iniciais(acc.name);
  contaAvatar.style.background = corDe(acc.id);
  contaDot.className = "dot " + (acc.paused ? "paused" : (st?.status ?? ""));
  contaNome.textContent = acc.name;
  contaNome.title = acc.url;
  const estado = acc.paused
    ? acc.grupo_pausada
      ? "Fechada · grupo desativado"
      : acc.offline_pausada
        ? "Offline · abre quando a live começar"
        : "Pausada"
    : st
      ? STATUS_LABEL[st.status]
      : "Iniciando";
  const desde = abertaDesde.get(acc.id);
  contaSub.textContent = estado + (!acc.paused && desde ? ` · aberta há ${formatDur(Date.now() - desde)}` : "");
  contaSub.className = !acc.paused && st ? (STATUS_TONE[st.status] ?? "") : "";
  contaSub.title = st?.detail ? `${STATUS_LABEL[st.status]}: ${st.detail}` : "";
  const endereco = enderecoCurto(acc);
  contaSite.replaceChildren(...(endereco ? [icon("globe", 12), endereco] : []));
  contaSite.title = acc.url;

  // Ctrl+N: a posição da conta na aba (só as 9 primeiras têm atalho).
  const n = contasDaAba().findIndex((a) => a.id === acc.id) + 1;
  contaAtalho.hidden = acc.paused || n < 1 || n > 9;
  if (!contaAtalho.hidden) {
    const tecla = (t: string) => {
      const k = document.createElement("kbd");
      k.textContent = t;
      return k;
    };
    contaAtalho.replaceChildren(tecla(MOD), tecla(String(n)));
    contaAtalho.title = `${MOD}+${n} expande esta conta`;
  }

  const chips: HTMLElement[] = [];
  if (contaHoje !== null && contaHoje > 0)
    chips.push(chip("clock", `${formatDur(contaHoje * 1000)} hoje`, "Tempo com a conta aberta desde a meia-noite"));
  const u = usage.get(usoId(acc));
  if (!acc.paused && u) {
    const c = chip("memory-stick", formatMem(u.mem), "Memória agora");
    c.id = "conta-chip-mem";
    chips.push(c);
  }
  if (live?.pontos) chips.push(chip("radio", `${live.pontos} pontos`, "Pontos do canal"));
  if (soltas.has(acc.id)) chips.push(chip("external-link", "em janela própria", "Feche a janela dela para trazer de volta"));
  if (acc.reload_hours && !acc.paused) chips.push(chip("rotate-cw", `recarrega a cada ${acc.reload_hours} h`));
  if (acc.pause_at) chips.push(chip("moon", `dorme ${acc.pause_at.replace("-", "–")}`));
  contaChips.replaceChildren(...chips);
  contaChips.hidden = chips.length === 0;

  contaAcoes.classList.toggle("desligada", acc.paused);
  for (const b of [contaInicio, contaRecarregar, contaSom, contaJanela]) b.disabled = acc.paused;
  const solta = soltas.has(acc.id);
  contaJanela.replaceChildren(icon("external-link", 16), solta ? "Trazer" : "Janela");
  contaJanela.title = solta
    ? "Está numa janela própria: clique para trazer de volta para cá"
    : "Abrir numa janela própria (o jogo continua de onde está, sem recarregar)";
  contaJanela.classList.toggle("ativo", solta);
  contaSom.replaceChildren(icon(acc.muted ? "volume-x" : "volume-2", 16), "Som");
  contaSom.title = acc.muted ? "Sem som: clique para ativar" : "Com som: clique para silenciar";
  contaSom.classList.toggle("ativo", !acc.muted);
  contaZoomLinha.hidden = acc.paused;
  contaZoom.replaceChildren(...zoomControles(acc));

  renderContaUso();

  contaAuto.checked = acc.reload_mem_mb > 0;
  contaAutoTexto.textContent = acc.reload_mem_mb
    ? `recarrega acima de ${formatMem(acc.reload_mem_mb * 1024 * 1024)}`
    : "desligado";

  renderContaNoAr();

  const ultimas = contaQuedas.slice(0, 6);
  contaHistQtd.textContent = contaQuedas.length > ultimas.length ? `${ultimas.length} de ${contaQuedas.length}` : "";
  if (ultimas.length === 0) {
    const li = document.createElement("li");
    li.className = "vazio";
    li.textContent = "Nenhuma queda registrada.";
    contaHist.replaceChildren(li);
  } else {
    contaHist.replaceChildren(
      ...ultimas.map((q) => {
        const li = document.createElement("li");
        const tom = STATUS_TONE[q.status] ?? "warn";
        const ic = icon("triangle-alert", 13);
        ic.classList.add(tom);
        const motivo = document.createElement("span");
        motivo.className = "motivo";
        motivo.textContent = q.detalhe ?? STATUS_LABEL[q.status] ?? q.status;
        motivo.title = (STATUS_LABEL[q.status] ?? q.status) + (q.detalhe ? `: ${q.detalhe}` : "");
        const quando = document.createElement("span");
        quando.className = "dur";
        quando.textContent = formatQuando(q.inicio);
        quando.title = q.fim === null ? "ainda fora" : `fora ${formatDur(q.fim - q.inicio)}`;
        li.append(ic, motivo, quando);
        return li;
      }),
    );
  }

  const emFoco = focused === acc.id;
  contaFoco.replaceChildren(
    icon(solta ? "external-link" : emFoco ? "layout-grid" : "focus", 15),
    solta ? "Mostrar janela" : emFoco ? "Sair do foco" : "Foco",
  );
  contaFoco.title = solta
    ? "Traz a janela da conta para a frente"
    : emFoco
      ? `Voltar para as outras contas (${MOD}+0)`
      : "Expandir a conta na janela (as outras continuam rodando)";
  contaFoco.disabled = acc.paused;
  const rodape = contaFoco.parentElement!;
  rodape.classList.toggle("removendo", removendoNoPainel);
  if (removendoNoPainel) {
    contaDesligar.replaceChildren(icon("x", 15), "Remover a conta e apagar o login");
    contaDesligar.title = "Clique para confirmar";
  } else {
    contaDesligar.replaceChildren(icon(acc.paused ? "play" : "power", 15), acc.paused ? "Ligar" : "Desligar");
    contaDesligar.title = acc.paused
      ? "Abrir a página de novo (já logada)"
      : "Fechar a página e liberar a memória (o login continua salvo)";
  }
  contaDesligar.classList.toggle("ligar", acc.paused && !removendoNoPainel);
}

/** Quanto tempo a conta ficou no ar: 24 h (e 7 dias) e a faixa hora a hora. */
function renderContaNoAr() {
  const d = contaDisp;
  contaNoAr.hidden = !d;
  if (!d) return;
  contaNoArFaixa.replaceChildren(...faixaCelulas(d.horas));
  contaNoAr7d.textContent = "";
  contaNoAr7d.title = "";
  if (d.ligada_7d === 0) {
    contaNoArPct.textContent = "";
    contaNoArSub.textContent = "Ainda sem dados: mede enquanto a conta está aberta.";
    return;
  }
  // Fechada nas últimas 24 h: vale a semana.
  const dia = d.ligada_24h > 0;
  const t = dia ? noArTexto(d.ligada_24h, d.fora_24h) : noArTexto(d.ligada_7d, d.fora_7d);
  contaNoArPct.textContent = t.pct;
  contaNoArPct.title = t.title;
  contaNoArSub.textContent = dia ? "nas últimas 24 h" : "em 7 dias";
  if (dia && d.ligada_7d > d.ligada_24h) {
    const s = noArTexto(d.ligada_7d, d.fora_7d);
    contaNoAr7d.textContent = `${s.pct} em 7 dias`;
    contaNoAr7d.title = s.title;
  }
}

/** Desenha a linha do gráfico (valores de 0 a `max`). */
function grafico(svg: SVGSVGElement, valores: number[], max: number) {
  const ns = "http://www.w3.org/2000/svg";
  svg.replaceChildren();
  if (valores.length < 2 || max <= 0) return;
  const passo = 100 / (USO_PONTOS - 1);
  const x0 = 100 - passo * (valores.length - 1);
  const pts = valores.map((v, i) => `${(x0 + i * passo).toFixed(1)},${(22 - (v / max) * 20).toFixed(1)}`);
  const area = document.createElementNS(ns, "polygon");
  area.setAttribute("points", `${x0.toFixed(1)},24 ${pts.join(" ")} 100,24`);
  area.setAttribute("class", "area");
  const linha = document.createElementNS(ns, "polyline");
  linha.setAttribute("points", pts.join(" "));
  linha.setAttribute("class", "linha");
  svg.append(area, linha);
}

/** Só o uso do painel (vem a cada 5 s; não refaz o resto). */
function renderContaUso() {
  const acc = painel === "conta" ? accounts.find((a) => a.id === selecionada) : undefined;
  if (!acc) return;
  const hist = usoHist.get(usoId(acc)) ?? [];
  const u = usage.get(usoId(acc));
  const medido = usage.size > 0 || usoHist.size > 0;
  contaUso.hidden = acc.paused || !u;
  contaOtimizar.hidden = acc.paused || !medido;
  if (!u) return;
  contaMem.textContent = formatMem(u.mem);
  document.getElementById("conta-chip-mem")?.lastChild?.replaceWith(formatMem(u.mem));
  const mems = hist.map((h) => h.mem);
  grafico(contaMemGraf, mems, Math.max(...mems) * 1.15);
  contaCpuBox.hidden = u.cpu === null && hist.every((h) => h.cpu === null);
  contaCpu.textContent = u.cpu === null ? "…" : formatCpu(u.cpu);
  const cpus = hist.map((h) => h.cpu ?? 0);
  grafico(contaCpuGraf, cpus, Math.max(5, ...cpus) * 1.15);
}

contaPainel.addEventListener("click", (e) => {
  // Clique fora do rodapé desfaz o "remover?".
  if (removendoNoPainel && !(e.target as HTMLElement).closest(".conta-rodape")) {
    removendoNoPainel = false;
    renderConta();
  }
});

$<HTMLButtonElement>("conta-ajustes").addEventListener("click", () => {
  const acc = accounts.find((a) => a.id === selecionada);
  if (acc) openEditor(acc);
});
contaInicio.addEventListener("click", () => selecionada && call("inicio_conta", { id: selecionada }));
contaRecarregar.addEventListener("click", () => selecionada && call("reload_account", { id: selecionada }));
$<HTMLButtonElement>("conta-otimizar-agora").addEventListener(
  "click",
  () => selecionada && call("reload_account", { id: selecionada }),
);
contaSom.addEventListener("click", async () => {
  const acc = accounts.find((a) => a.id === selecionada);
  if (!acc) return;
  const muted = !acc.muted;
  if ((await call("set_muted", { id: acc.id, muted })) !== undefined) {
    acc.muted = muted;
    render();
  }
});
contaAuto.addEventListener("change", async () => {
  const acc = accounts.find((a) => a.id === selecionada);
  if (!acc) return;
  const updated = await call<Account>("update_account", {
    id: acc.id,
    edit: {
      name: acc.name,
      reloadHours: acc.reload_hours,
      retake: acc.retake,
      reloadMemMb: contaAuto.checked ? 1024 : 0,
      pauseAt: acc.pause_at,
      economia: acc.economia,
      offlineFechar: acc.offline_fechar,
    },
  });
  if (!updated) contaAuto.checked = !contaAuto.checked;
  await refresh();
});
contaFoco.addEventListener("click", () => {
  if (!selecionada) return;
  if (soltas.has(selecionada)) soltar(selecionada);
  else setFocus(focused === selecionada ? null : selecionada);
});
contaJanela.addEventListener("click", () => {
  if (!selecionada) return;
  if (soltas.has(selecionada)) call("juntar_conta", { id: selecionada });
  else soltar(selecionada);
});
listen<string[]>("soltas-changed", ({ payload }) => {
  soltas = new Set(payload);
  render();
});
call<string[]>("contas_soltas").then((l) => {
  soltas = new Set(l ?? []);
  render();
});
contaDesligar.addEventListener("click", async () => {
  const acc = accounts.find((a) => a.id === selecionada);
  if (!acc) return;
  if (removendoNoPainel) {
    removendoNoPainel = false;
    clearTimeout(removendoTimer);
    await call("remove_account", { id: acc.id });
    if (focused === acc.id) focused = null;
    selecionada = null;
    painel = null;
    await loadSettings();
    refresh();
    return;
  }
  const paused = !acc.paused;
  contaDesligar.disabled = true;
  if ((await call("set_paused", { id: acc.id, paused })) !== undefined) {
    acc.paused = paused;
    if (paused && focused === acc.id) focused = null;
  }
  contaDesligar.disabled = false;
  render();
});
contaMais.addEventListener("click", async () => {
  const acc = accounts.find((a) => a.id === selecionada);
  if (!acc) return;
  const abas = listaAbas();
  const outras = abas.filter((a) => a.id !== abaDe(acc.aba));
  const itens: NonNullable<MenuOptions["items"]> = [
    { id: "ajustes", text: "Ajustes da conta…", action: () => openEditor(acc) },
  ];
  if (outras.length)
    itens.push({
      text: "Mover para a aba",
      items: outras.map((a) => ({
        id: `mover-${a.id}`,
        text: a.nome,
        action: async () => {
          await call("mover_para_aba", { conta: acc.id, aba: a.id });
          await loadSettings();
          refresh();
        },
      })),
    });
  itens.push(
    { id: "copiar", text: "Copiar o endereço", action: () => navigator.clipboard?.writeText(acc.url) },
    { item: "Separator" },
    {
      id: "remover",
      text: "Remover conta…",
      action: () => {
        removendoNoPainel = true;
        renderConta();
        clearTimeout(removendoTimer);
        removendoTimer = window.setTimeout(() => {
          removendoNoPainel = false;
          if (painel === "conta") renderConta();
        }, 4000);
      },
    },
  );
  const r = contaMais.getBoundingClientRect();
  abrirMenu(itens, r.left, r.bottom + 4);
});
// "aberta há" anda sozinho.
setInterval(() => painel === "conta" && renderConta(), 30_000);

// ------------------------------------------------------------ regras das contas

const regrasEl = $<HTMLElement>("regras");
const regrasBtn = $<HTMLButtonElement>("regras-btn");
const regrasAplicar = $<HTMLButtonElement>("regras-aplicar");
const regrasLinhas = $<HTMLTableSectionElement>("regras-linhas");
const regrasTodas = $<HTMLInputElement>("regras-todas");
const regrasResumo = $<HTMLDivElement>("regras-resumo");
const regrasAgora = $<HTMLDivElement>("regras-agora");
const rReloadOn = $<HTMLInputElement>("r-reload-on");
const rReload = $<HTMLSelectElement>("r-reload");
const rMemOn = $<HTMLInputElement>("r-mem-on");
const rMem = $<HTMLSelectElement>("r-mem");
const rEconomiaOn = $<HTMLInputElement>("r-economia-on");
const rEconomia = $<HTMLSelectElement>("r-economia");
const rPausaOn = $<HTMLInputElement>("r-pausa-on");
const rPausa = $<HTMLSelectElement>("r-pausa");
const rPausaTimes = $<HTMLSpanElement>("r-pausa-times");
const rPausaDe = $<HTMLInputElement>("r-pausa-de");
const rPausaAte = $<HTMLInputElement>("r-pausa-ate");
const rRetakeOn = $<HTMLInputElement>("r-retake-on");
const rRetake = $<HTMLSelectElement>("r-retake");
const rRetakeAt = $<HTMLInputElement>("r-retake-at");

let regrasAberta = false;
/** Contas marcadas na tabela (recebem as regras). */
let regrasSel = new Set<string>();

// As opções são as mesmas dos ajustes de cada conta.
for (const [de, para] of [
  [editReload, rReload],
  [editMem, rMem],
  [editEconomia, rEconomia],
  [editRetake, rRetake],
] as const)
  para.replaceChildren(...[...de.options].map((o) => o.cloneNode(true)));

/** Os valores que as regras mexem (os nomes são os do `Account`). */
type Valores = Pick<Account, "reload_hours" | "reload_mem_mb" | "economia" | "pause_at" | "retake">;
const CAMPOS: (keyof Valores)[] = ["reload_hours", "reload_mem_mb", "economia", "pause_at", "retake"];

function textoCampo(campo: keyof Valores, v: Valores[keyof Valores]): string {
  switch (campo) {
    case "reload_hours":
      return v ? `a cada ${v} h` : "desligada";
    case "reload_mem_mb":
      return v ? formatMem(Number(v) * 1024 * 1024) : "sem limite";
    case "economia":
      return v === 10 ? "economizar" : v === 1 ? "economizar muito" : "rodar normal";
    case "pause_at":
      return v ? String(v).replace("-", "–") : "desligada";
    case "retake":
      return !v ? "esperar o ↻" : String(v).includes(":") ? `às ${v}` : `em ${parseInt(String(v))} h`;
  }
}

/** O que a conta fica valendo com as regras marcadas. */
function comRegras(acc: Account): Valores {
  const v: Valores = {
    reload_hours: acc.reload_hours,
    reload_mem_mb: acc.reload_mem_mb,
    economia: acc.economia,
    pause_at: acc.pause_at,
    retake: acc.retake,
  };
  if (rReloadOn.checked) v.reload_hours = Number(rReload.value);
  if (rMemOn.checked) v.reload_mem_mb = Number(rMem.value);
  if (rEconomiaOn.checked) v.economia = Number(rEconomia.value);
  if (rPausaOn.checked) v.pause_at = rPausa.value === "on" ? `${rPausaDe.value}-${rPausaAte.value}` : "";
  // Nas lives o "tomada" não existe: o login é do site.
  if (rRetakeOn.checked && !ehLive(acc)) v.retake = rRetake.value === "at" ? rRetakeAt.value : rRetake.value;
  return v;
}

function mudancas(acc: Account): (keyof Valores)[] {
  if (!regrasSel.has(acc.id)) return [];
  const novo = comRegras(acc);
  return CAMPOS.filter((c) => novo[c] !== acc[c]);
}

/** O valor mais comum entre as contas (para começar as regras perto do que já existe). */
function maisComum<T>(valores: T[], padrao: T): T {
  const conta = new Map<T, number>();
  for (const v of valores) conta.set(v, (conta.get(v) ?? 0) + 1);
  let melhor = padrao;
  let n = 0;
  for (const [v, k] of conta) if (k > n) [melhor, n] = [v, k];
  return melhor;
}

function abrirRegras() {
  // A tela precisa da largura toda: fecha o painel da direita.
  painel = null;
  editing = null;
  selecionada = null;
  grupoEditando = null;
  regrasAberta = true;
  regrasSel = new Set(accounts.map((a) => a.id));
  for (const c of [rReloadOn, rMemOn, rEconomiaOn, rPausaOn, rRetakeOn]) c.checked = false;
  rReload.value = String(maisComum(accounts.map((a) => a.reload_hours), 0));
  rMem.value = String(maisComum(accounts.map((a) => a.reload_mem_mb), 0));
  rEconomia.value = String(maisComum(accounts.map((a) => a.economia), 0));
  const pausa = maisComum(accounts.map((a) => a.pause_at), "");
  rPausa.value = pausa ? "on" : "";
  const [de, ate] = pausa.split("-");
  rPausaDe.value = ate ? de : "23:00";
  rPausaAte.value = ate ?? "07:00";
  const retake = maisComum(accounts.filter((a) => !ehLive(a)).map((a) => a.retake), "");
  rRetake.value = retake.includes(":") ? "at" : retake;
  rRetakeAt.value = retake.includes(":") ? retake : "07:00";
  regrasEl.scrollTop = 0;
  call("set_regras", { aberta: true });
  render();
}

function fecharRegras() {
  regrasAberta = false;
  call("set_regras", { aberta: false });
  render();
}

function renderRegras() {
  for (const [on, ...campos] of [
    [rReloadOn, rReload],
    [rMemOn, rMem],
    [rEconomiaOn, rEconomia],
    [rPausaOn, rPausa, rPausaDe, rPausaAte],
    [rRetakeOn, rRetake, rRetakeAt],
  ] as const)
    for (const c of campos) c.disabled = !on.checked;
  rPausaTimes.hidden = rPausa.value !== "on";
  rRetakeAt.hidden = rRetake.value !== "at";

  const abas = listaAbas();
  let total = 0;
  let contasMudando = 0;
  regrasLinhas.replaceChildren(
    ...accounts.map((acc) => {
      const tr = document.createElement("tr");
      const marcada = regrasSel.has(acc.id);
      tr.classList.toggle("desmarcada", !marcada);
      const sel = document.createElement("td");
      sel.className = "sel";
      const cb = document.createElement("input");
      cb.type = "checkbox";
      cb.checked = marcada;
      cb.addEventListener("change", () => {
        if (cb.checked) regrasSel.add(acc.id);
        else regrasSel.delete(acc.id);
        renderRegras();
      });
      sel.append(cb);

      const conta = document.createElement("td");
      conta.className = "conta";
      const st = statuses.get(acc.id);
      const dot = document.createElement("span");
      dot.className = "dot " + (acc.paused ? "paused" : (st?.status ?? ""));
      const nome = document.createElement("span");
      nome.className = "nome";
      nome.textContent = acc.name;
      const sub = document.createElement("span");
      sub.className = "sub";
      const u = usage.get(usoId(acc));
      sub.textContent = [
        abas.length > 1 ? abas.find((a) => a.id === abaDe(acc.aba))!.nome : null,
        acc.paused ? "pausada" : u ? formatMem(u.mem) + (u.cpu !== null ? ` · ${formatCpu(u.cpu)}` : "") : null,
      ]
        .filter(Boolean)
        .join(" · ");
      const txt = document.createElement("span");
      txt.className = "txt";
      txt.append(nome, sub);
      conta.append(dot, txt);
      tr.append(sel, conta);

      const muda = mudancas(acc);
      total += muda.length;
      if (muda.length) contasMudando++;
      const novo = comRegras(acc);
      for (const campo of CAMPOS) {
        const td = document.createElement("td");
        if (campo === "retake" && ehLive(acc)) {
          td.textContent = "—";
          td.title = "Lives: o login é do site";
          td.className = "dim";
        } else if (muda.includes(campo)) {
          const antes = document.createElement("span");
          antes.className = "antes";
          antes.textContent = textoCampo(campo, acc[campo]);
          const depois = document.createElement("span");
          depois.className = "depois";
          depois.textContent = textoCampo(campo, novo[campo]);
          td.append(antes, icon("chevron-right", 12), depois);
        } else {
          td.textContent = textoCampo(campo, acc[campo]);
        }
        tr.append(td);
      }
      return tr;
    }),
  );
  regrasTodas.checked = regrasSel.size === accounts.length && accounts.length > 0;
  regrasTodas.indeterminate = regrasSel.size > 0 && regrasSel.size < accounts.length;
  const sel = accounts.filter((a) => regrasSel.has(a.id)).length;
  regrasResumo.textContent =
    `${sel} de ${accounts.length} ${accounts.length === 1 ? "conta selecionada" : "contas selecionadas"}` +
    ` · ${total ? `${total} ${total === 1 ? "mudança" : "mudanças"}` : "nada muda ainda: marque uma regra lá em cima"}`;
  regrasAplicar.replaceChildren(
    icon("check", 15),
    contasMudando ? `Aplicar a ${contasMudando} ${contasMudando === 1 ? "conta" : "contas"}` : "Aplicar",
  );
  regrasAplicar.disabled = contasMudando === 0;
  renderRegrasAgora();
}

/** Quadro "Agora": quanto as contas abertas gastam (atualiza com o uso, a cada 5 s). */
function renderRegrasAgora() {
  const abertas = accounts.filter((a) => !a.paused);
  const ids = new Set(abertas.map(usoId));
  const usos = [...usage.values()].filter((u) => ids.has(u.id));
  regrasAgora.hidden = usos.length === 0;
  if (!usos.length) return;
  const mem = usos.reduce((t, u) => t + u.mem, 0);
  const temCpu = usos.every((u) => u.cpu !== null);
  const cpu = usos.reduce((t, u) => t + (u.cpu ?? 0), 0);
  $<HTMLElement>("regras-agora-total").textContent = formatMem(mem) + (temCpu ? ` · ${formatCpu(cpu)} de CPU` : "");
  const pesadas = abertas.filter((a) => (usage.get(usoId(a))?.cpu ?? 0) >= 50).map((a) => a.name);
  $<HTMLElement>("regras-agora-det").textContent =
    `em ${abertas.length} ${abertas.length === 1 ? "conta aberta" : "contas abertas"}` +
    (pesadas.length ? ` · ${pesadas.join(", ")} ${pesadas.length === 1 ? "passa" : "passam"} de 50%` : "");
}

regrasBtn.addEventListener("click", () => (regrasAberta ? fecharRegras() : abrirRegras()));
$<HTMLButtonElement>("regras-cancelar").addEventListener("click", fecharRegras);
regrasTodas.addEventListener("change", () => {
  regrasSel = regrasTodas.checked ? new Set(accounts.map((a) => a.id)) : new Set();
  renderRegras();
});
// Mexer num valor já marca a regra dele.
for (const [on, ...campos] of [
  [rReloadOn, rReload],
  [rMemOn, rMem],
  [rEconomiaOn, rEconomia],
  [rPausaOn, rPausa, rPausaDe, rPausaAte],
  [rRetakeOn, rRetake, rRetakeAt],
] as const) {
  on.addEventListener("change", renderRegras);
  for (const c of campos)
    c.addEventListener("change", () => {
      on.checked = true;
      renderRegras();
    });
}

regrasAplicar.addEventListener("click", async () => {
  const alvo = accounts.filter((a) => mudancas(a).length > 0);
  regrasAplicar.disabled = true;
  for (const acc of alvo) {
    const v = comRegras(acc);
    const ok = await call<Account>("update_account", {
      id: acc.id,
      edit: {
        name: acc.name,
        reloadHours: v.reload_hours,
        retake: v.retake,
        reloadMemMb: v.reload_mem_mb,
        pauseAt: v.pause_at,
        economia: v.economia,
        offlineFechar: acc.offline_fechar,
      },
    });
    if (!ok) {
      // O erro já aparece embaixo; as que já foram ficam aplicadas.
      await refresh();
      return;
    }
  }
  await refresh();
  fecharRegras();
});

// ------------------------------------------------------------ cabeçalho e aviso de cada conta na tela

/** Onde cada conta está na janela (o Rust manda a cada arrumação). */
type Celula = { id: string; x: number; y: number; w: number; h: number; aviso: boolean };
let celulas: Celula[] = [];
const celulasEl = $<HTMLDivElement>("celulas");

listen<Celula[]>("celulas", ({ payload }) => {
  celulas = payload;
  renderCelulas();
});
call<Celula[]>("list_celulas").then((c) => {
  celulas = c ?? [];
  renderCelulas();
});

/** Texto de baixo do aviso, tirado do detalhe do status. */
function avisoTexto(st: StatusEvent | undefined): string {
  const d = st?.detail ?? "";
  if (st?.status === "taken") {
    if (d.includes("retomando")) return "Retomando a conta aqui…";
    const volta = /volta sozinha (.+)$/.exec(d);
    return volta ? `Volta sozinha ${volta[1]}` : "Fica parada até você retomar";
  }
  const em = /nova tentativa em (\d+)\s*s/.exec(d);
  if (em) return `Nova tentativa em ${em[1]} s`;
  if (d.includes("recarregando")) return d.charAt(0).toUpperCase() + d.slice(1);
  return "O app tenta de novo sozinho";
}

function renderAviso(acc: Account, st: StatusEvent | undefined) {
  const tomada = st?.status === "taken";
  const box = document.createElement("div");
  box.className = "aviso-conta";
  const ic = document.createElement("span");
  ic.className = "ic " + (tomada ? "bad" : "warn");
  ic.append(icon(tomada ? "triangle-alert" : "wifi-off", 20));
  const tit = document.createElement("strong");
  tit.textContent = tomada ? "Aberta em outro lugar" : "Sem conexão";
  const sub = document.createElement("span");
  sub.textContent = avisoTexto(st);
  sub.title = st?.detail ?? "";
  const acoes = document.createElement("div");
  acoes.className = "acoes-aviso";
  const rotulo = document.createDocumentFragment();
  rotulo.append(icon("rotate-cw", 14), tomada ? "Retomar agora" : "Tentar agora");
  acoes.append(
    button(
      rotulo,
      tomada ? "Recarrega a página: o jogo entra de novo neste aparelho" : "Recarrega a página agora",
      () => call("reload_account", { id: acc.id }),
      "principal",
    ),
    button("Mostrar a página", "Mostra a página do jogo mesmo assim (até o status mudar)", () =>
      call("mostrar_pagina", { id: acc.id }),
    ),
  );
  box.append(ic, tit, sub, acoes);
  if (tomada) {
    const nota = document.createElement("span");
    nota.className = "nota";
    nota.textContent = "Retomar derruba o outro aparelho";
    box.append(nota);
  }
  return box;
}

function renderCabecalho(acc: Account, cel: Celula) {
  const st = statuses.get(acc.id);
  const cab = document.createElement("div");
  cab.className = "cab";
  const dot = document.createElement("span");
  dot.className = "dot " + (st?.status ?? "");
  const nome = document.createElement("span");
  nome.className = "nome";
  nome.textContent = acc.name;
  nome.title = `${acc.url}\nClique para ver os detalhes; dois cliques para expandir`;
  nome.addEventListener("click", () => cliqueNaConta(acc));
  cab.append(dot, nome);
  if (acc.reload_hours) {
    const t = document.createElement("span");
    t.className = "chip-cab";
    t.append(icon("clock", 11), `${acc.reload_hours} h`);
    t.title = `Recarrega a cada ${acc.reload_hours} ${acc.reload_hours === 1 ? "hora" : "horas"}`;
    cab.append(t);
  }
  const live = lives.get(acc.id);
  if (live?.ao_vivo !== undefined && live.ao_vivo !== null) {
    const selo = document.createElement("span");
    selo.className = "selo-live" + (live.ao_vivo ? " ao-vivo" : "");
    selo.textContent = live.ao_vivo ? "ao vivo" : "offline";
    cab.append(selo);
  }
  if (st && st.status !== "ok") {
    const t = document.createElement("span");
    t.className = "status-cab " + (STATUS_TONE[st.status] ?? "");
    t.textContent = STATUS_LABEL[st.status];
    t.title = st.detail ? `${STATUS_LABEL[st.status]}: ${st.detail}` : STATUS_LABEL[st.status];
    cab.append(t);
  }
  const esp = document.createElement("span");
  esp.className = "esp";
  cab.append(esp);

  const zoom = document.createElement("span");
  zoom.className = "zoom";
  zoom.append(...zoomControles(acc));
  const mute = button(icon(acc.muted ? "volume-x" : "volume-2", 14), acc.muted ? "Ativar som" : "Silenciar", async () => {
    if ((await call("set_muted", { id: acc.id, muted: !acc.muted })) !== undefined) {
      acc.muted = !acc.muted;
      render();
    }
  });
  mute.className = "icone" + (acc.muted ? " ativo" : "");
  const recarregar = button(icon("rotate-cw", 13), "Recarregar (F5 com o foco na conta)", () =>
    call("reload_account", { id: acc.id }),
  );
  recarregar.className = "icone";
  const pausar = button(icon("pause", 13), "Pausar a conta (fecha a página e libera a memória)", async () => {
    if ((await call("set_paused", { id: acc.id, paused: true })) !== undefined) {
      acc.paused = true;
      if (focused === acc.id) focused = null;
      render();
    }
  });
  pausar.className = "icone";
  cab.append(zoom, mute, recarregar, pausar);
  // Célula estreita: só o essencial.
  cab.classList.toggle("estreita", cel.w < 380);
  cab.classList.toggle("minima", cel.w < 240);
  return cab;
}

function renderCelulas() {
  celulasEl.replaceChildren(
    ...celulas.flatMap((cel) => {
      const acc = accounts.find((a) => a.id === cel.id);
      if (!acc || acc.paused) return [];
      const st = statuses.get(acc.id);
      const m = document.createElement("div");
      m.className =
        "moldura" +
        (selecionada === acc.id || (painel === "edit" && editing?.id === acc.id) ? " selecionada" : "") +
        (st && STATUS_TONE[st.status] === "bad" ? " ruim" : "");
      m.style.left = `${cel.x}px`;
      m.style.top = `${cel.y}px`;
      m.style.width = `${cel.w}px`;
      m.style.height = `${cel.h}px`;
      m.append(renderCabecalho(acc, cel));
      if (cel.aviso) m.append(renderAviso(acc, st));
      return [m];
    }),
  );
}

// ------------------------------------------------------------ arrastar cartões

/** Cartão sendo arrastado para mudar a ordem das contas. */
let drag: { id: string; startY: number; card: HTMLElement; moved: boolean; pointerId: number } | null = null;
/** O clique que vem logo depois de soltar não deve expandir a conta. */
let suppressClick = false;
/** Aba embaixo do cartão sendo arrastado (soltar move a conta para ela). */
let dropAba: string | null = null;

function startDrag(e: PointerEvent, card: HTMLElement, id: string) {
  if (e.button !== 0 || (e.target as HTMLElement).closest("button")) return;
  drag = { id, startY: e.clientY, card, moved: false, pointerId: e.pointerId };
  e.preventDefault(); // não começa seleção de texto (o clique continua funcionando)
}

// Na janela: o cartão muda de lugar no DOM (perde a captura do ponteiro) e
// pode ser levado até as abas, fora da lista.
window.addEventListener("pointermove", (e) => {
  if (!drag || e.pointerId !== drag.pointerId) return;
  if (!(e.buttons & 1)) {
    drag = null; // o botão foi solto sem a gente ver
    return;
  }
  if (!drag.moved) {
    if (Math.abs(e.clientY - drag.startY) < 6) return; // ainda é um clique
    drag.moved = true;
    drag.card.classList.add("dragging");
    // Só captura agora: capturar no pointerdown mandaria o clique para o cartão
    // em vez do nome, e clicar no nome deixaria de expandir a conta.
    drag.card.setPointerCapture(e.pointerId);
  }
  // Solto em cima de outra aba: a conta vai para ela.
  const alvo = (document.elementFromPoint(e.clientX, e.clientY) as HTMLElement | null)?.closest<HTMLElement>(".aba");
  const novoAlvo = alvo && alvo.dataset.aba !== abaAtiva() ? alvo.dataset.aba! : null;
  if (novoAlvo !== dropAba) {
    dropAba = novoAlvo;
    for (const el of abasEl.querySelectorAll<HTMLElement>(".aba")) el.classList.toggle("alvo", el.dataset.aba === dropAba);
    drag.card.classList.toggle("saindo", dropAba !== null);
  }
  if (dropAba) return;
  const dragged = drag.card;
  const others = [...cardsEl.querySelectorAll<HTMLElement>(".cartao")].filter((c) => c !== dragged);
  const before = others.find((c) => {
    const r = c.getBoundingClientRect();
    return e.clientY < r.top + r.height / 2;
  });
  if ((before ?? null) !== dragged.nextElementSibling) cardsEl.insertBefore(dragged, before ?? null);
});

function endDrag(e: PointerEvent) {
  if (!drag || e.pointerId !== drag.pointerId) return;
  const d = drag;
  drag = null;
  if (!d.moved) return;
  d.card.classList.remove("dragging");
  window.getSelection()?.removeAllRanges();
  suppressClick = true;
  setTimeout(() => (suppressClick = false), 0);
  const destino = dropAba;
  dropAba = null;
  if (destino) {
    // O Rust avisa (abas-changed) e a lista é relida.
    const acc = accounts.find((a) => a.id === d.id);
    if (acc) acc.aba = destino;
    call("mover_para_aba", { conta: d.id, aba: destino }).then((r) => {
      if (r === undefined) refresh();
    });
    render();
    return;
  }
  // Os cartões são só os da aba aberta: eles trocam de lugar entre si, e as
  // contas das outras abas ficam onde estavam na lista.
  const idsAba = [...cardsEl.querySelectorAll<HTMLElement>(".cartao")].map((c) => c.dataset.id!);
  const byId = new Map(accounts.map((a) => [a.id, a]));
  const naAba = new Set(idsAba);
  let k = 0;
  const nova = accounts.map((a) => (naAba.has(a.id) ? byId.get(idsAba[k++])! : a));
  const ids = nova.map((a) => a.id);
  if (ids.join() !== accounts.map((a) => a.id).join()) {
    accounts = nova;
    call("reorder_accounts", { ids }).then((r) => {
      if (r === undefined) refresh(); // falhou: volta para a ordem salva
    });
  }
  render(); // inclui o que chegou durante o arraste (ex.: status de conta)
}

// Na janela: o botão pode ser solto fora da lista de cartões.
window.addEventListener("pointerup", endDrag);
window.addEventListener("pointercancel", endDrag);

// ------------------------------------------------------------ desenho

function render() {
  // Durante o arraste o DOM dos cartões não pode ser refeito; endDrag renderiza.
  if (drag?.moved) return;

  if (painel === "edit" && !editing) painel = null;
  if (painel === "grupo" && !listaAbas().some((a) => a.id === grupoEditando)) painel = null;
  painelEl.hidden = painel === null;
  editForm.hidden = painel !== "edit";
  avisosForm.hidden = painel !== "avisos";
  form.hidden = painel !== "add";
  configForm.hidden = painel !== "config";
  grupoForm.hidden = painel !== "grupo";
  // A conta selecionada saiu da aba aberta (ou foi removida): fecha o painel dela.
  if (selecionada && !contasDaAba().some((a) => a.id === selecionada)) {
    selecionada = null;
    if (painel === "conta") painel = null;
    painelEl.hidden = painel === null;
  }
  contaPainel.hidden = painel !== "conta";
  renderCelulas();
  if (regrasAberta) renderRegras();
  if (painel === "conta") renderConta();
  if (editing) editTitle.textContent = `Editar “${editing.name}”`;

  const recolhida = settings.lateral_recolhida;
  document.body.classList.toggle("recolhida", recolhida);
  lateralBtn.replaceChildren(icon(recolhida ? "panel-left-open" : "panel-left-close", 16));
  lateralBtn.title = recolhida ? "Mostrar a barra lateral" : "Recolher a barra lateral";

  const n = accounts.length;
  const daAba = contasDaAba();
  const nAba = daAba.length;
  const abertasAba = daAba.filter((a) => !a.paused).length;
  contasQtd.textContent = !nAba ? "nenhuma" : abertasAba < nAba ? `${abertasAba} de ${nAba} abertas` : String(nAba);
  const abertas = accounts.filter((a) => !a.paused).length;
  resumoContas.textContent = n ? `${n} ${n === 1 ? "conta" : "contas"} · ${abertas} ${abertas === 1 ? "aberta" : "abertas"}` : "";
  resumoContas.title = "Em todas as abas";
  regrasEl.hidden = !regrasAberta;
  regrasBtn.hidden = n === 0;
  regrasBtn.classList.toggle("ativo", regrasAberta);
  emptyEl.hidden = n > 0 || regrasAberta;
  abaVaziaEl.hidden = n === 0 || nAba > 0 || regrasAberta;
  cardsEl.hidden = nAba === 0;
  const abaAtual = listaAbas().find((a) => a.id === abaAtiva())!;
  const desativado = !!abaAtual.desativada;
  grupoDesativadoEl.hidden = !desativado || nAba === 0 || daAba.some((a) => !a.paused) || regrasAberta;
  grupoBtn.hidden = nAba === 0 && !desativado;
  grupoBtn.classList.toggle("desligado", desativado);
  // Só troca o ícone quando muda: refazer a cada status pode engolir um clique.
  if (grupoBtn.dataset.desativado !== String(desativado)) {
    grupoBtn.dataset.desativado = String(desativado);
    grupoBtn.replaceChildren(icon(desativado ? "power-off" : "power", 14));
  }
  grupoBtn.title = desativado
    ? `Ativar o grupo “${abaAtual.nome}” (abre as contas que ele fechou)`
    : `Desativar o grupo “${abaAtual.nome}”: fecha as contas desta aba (não gastam memória nem CPU) até ativar de novo`;
  renderModos(daAba);
  muteAllBtn.hidden = reloadAllBtn.hidden = n < 2;
  const allMuted = accounts.every((a) => a.muted);
  muteAllBtn.replaceChildren(icon(allMuted ? "volume-2" : "volume-x", 16));
  muteAllBtn.title = allMuted ? "Ativar o som de todas (em todas as abas)" : "Silenciar todas (em todas as abas)";

  cardsEl.replaceChildren(...daAba.map(renderCard));
  renderTrilho(daAba);
  renderAbas();
  renderUsage();
  syncChrome();
}

// ------------------------------------------------------------ abas

const ABA_PADRAO: Aba = { id: "contas", nome: "Contas" };
/** As abas de verdade (nunca vazia; igual ao `abas::lista` do Rust). */
const listaAbas = (): Aba[] => (settings.abas?.length ? settings.abas : [ABA_PADRAO]);
/** Aba de uma conta (a primeira, se a dela não existe mais). */
function abaDe(id: string | undefined): string {
  const abas = listaAbas();
  return (abas.find((a) => a.id === id) ?? abas[0]).id;
}
const abaAtiva = () => abaDe(settings.aba);
const contasDaAba = (aba = abaAtiva()) => accounts.filter((a) => abaDe(a.aba) === aba);

/** Aba sendo renomeada (campo de texto no lugar do nome). */
let renomeando: string | null = null;
/** Aba esperando o segundo clique no ✕. */
let removendoAba: string | null = null;

/** O pior status entre as contas da aba (para a bolinha na aba). */
function piorStatus(contas: Account[]): "bad" | "warn" | null {
  let pior: "warn" | null = null;
  for (const c of contas) {
    const st = statuses.get(c.id)?.status;
    if (c.paused || !st) continue;
    const tom = STATUS_TONE[st];
    if (tom === "bad") return "bad";
    if (tom === "warn") pior = "warn";
  }
  return pior;
}

function renderAbas() {
  // Não refaz enquanto o nome está sendo digitado ou a aba está sendo
  // arrastada (status chegam o tempo todo).
  if (renomeando && abasEl.querySelector("input")) return;
  if (arrasteAba?.moved) return;
  const abas = listaAbas();
  const ativa = abaAtiva();
  const nova = button(icon("plus", 15), "Nova aba (por exemplo, uma para cada jogo)", criarAba, "nova-aba icone");
  abasEl.replaceChildren(...abas.map((a) => renderAba(a, a.id === ativa, abas)), nova);
  const input = abasEl.querySelector("input");
  if (input) {
    input.focus();
    input.select();
  }
}

function renderAba(aba: Aba, ativa: boolean, abas: Aba[]) {
  const el = document.createElement("div");
  el.className =
    "aba" + (ativa ? " ativa" : "") + (dropAba === aba.id ? " alvo" : "") + (aba.desativada ? " desativada" : "");
  el.dataset.aba = aba.id;
  const contas = contasDaAba(aba.id);

  if (renomeando === aba.id) {
    const input = document.createElement("input");
    input.value = aba.nome;
    input.maxLength = 30;
    input.spellcheck = false;
    let feito = false;
    const terminar = (salvar: boolean) => {
      if (feito) return;
      feito = true;
      renomeando = null;
      const nome = input.value.trim();
      if (salvar && nome && nome !== aba.nome) {
        aba.nome = nome;
        call("renomear_aba", { id: aba.id, nome });
      }
      render();
    };
    input.addEventListener("keydown", (e) => {
      e.stopPropagation();
      if (e.key === "Enter") terminar(true);
      if (e.key === "Escape") terminar(false);
    });
    input.addEventListener("blur", () => terminar(true));
    el.classList.add("renomeando");
    el.append(input);
    return el;
  }

  const pior = aba.desativada ? null : piorStatus(contas);
  if (aba.desativada) el.append(icon("power-off", 12));
  else if (aba.pause_at) el.append(icon("moon", 12));
  if (pior) {
    const dot = document.createElement("span");
    dot.className = "dot " + pior;
    el.append(dot);
  }
  const nome = document.createElement("span");
  nome.className = "nome";
  nome.textContent = aba.nome;
  el.append(nome);
  if (contas.length) {
    const qtd = document.createElement("span");
    qtd.className = "qtd";
    qtd.textContent = String(contas.length);
    el.append(qtd);
  }
  el.title =
    `${aba.nome}: ${contas.length === 0 ? "nenhuma conta" : contas.length === 1 ? "1 conta" : `${contas.length} contas`}` +
    (aba.desativada ? " · grupo desativado" : "") +
    (aba.pause_at ? `\nO grupo dorme das ${aba.pause_at.replace("-", " às ")}` : "") +
    (pior === "bad" ? "\nUma conta precisa de você" : pior === "warn" ? "\nUma conta está com problema" : "") +
    "\nDois cliques para renomear, arraste para mudar a ordem, botão direito para mais opções";

  el.addEventListener("pointerdown", (e) => {
    if (e.button !== 0 || abas.length < 2 || (e.target as HTMLElement).closest("button")) return;
    arrasteAba = { el, startX: e.clientX, moved: false, pointerId: e.pointerId };
  });
  el.addEventListener("click", () => {
    if (cliqueDepoisDeArrastar) return;
    if (ativa) return;
    settings.aba = aba.id;
    removendoAba = null;
    render();
    call("set_aba", { id: aba.id });
  });
  el.addEventListener("dblclick", (e) => {
    if ((e.target as HTMLElement).closest("button")) return;
    renomeando = aba.id;
    removendoAba = null;
    render();
  });
  el.addEventListener("contextmenu", (e) => {
    e.preventDefault();
    menuDaAba(aba, e);
  });

  if (abas.length > 1) {
    const removendo = removendoAba === aba.id;
    const destino = abas.find((a) => a.id !== aba.id)!;
    const fechar = button(
      removendo ? "Remover?" : icon("x", 13),
      removendo
        ? `Clique de novo para remover a aba` + (contas.length ? ` (as contas vão para “${destino.nome}”)` : "")
        : "Remover a aba" + (contas.length ? ` (as contas vão para “${destino.nome}”, nada é apagado)` : ""),
      (e?: Event) => {
        e?.stopPropagation();
        if (!removendo) {
          removendoAba = aba.id;
          render();
          setTimeout(() => {
            if (removendoAba === aba.id) {
              removendoAba = null;
              render();
            }
          }, 3000);
          return;
        }
        removendoAba = null;
        call("remover_aba", { id: aba.id });
      },
      "fechar" + (removendo ? " confirmar" : ""),
    );
    el.append(fechar);
  }
  return el;
}

/** Desativar um grupo fecha as contas abertas dele; ativar reabre só essas. */
async function ativarAba(aba: Aba, ativa: boolean) {
  aba.desativada = !ativa;
  render();
  await call("ativar_aba", { id: aba.id, ativa });
  await loadSettings();
  refresh();
}

/** Menu nativo (por cima das contas, coisa que o HTML não consegue). */
let menuAberto: Menu | null = null;
async function abrirMenu(items: NonNullable<MenuOptions["items"]>, x: number, y: number) {
  const antigo = menuAberto;
  menuAberto = null;
  antigo?.close().catch(() => {});
  try {
    const menu = await Menu.new({ items });
    menuAberto = menu;
    await menu.popup(new LogicalPosition(x, y));
  } catch (e) {
    console.error("menu", e);
  }
}

function menuDaAba(aba: Aba, e: MouseEvent) {
  const abas = listaAbas();
  const contas = contasDaAba(aba.id);
  const destino = abas.find((a) => a.id !== aba.id);
  abrirMenu(
    [
      { id: "editar", text: "Editar grupo (nome, horário de dormir)…", action: () => abrirGrupo(aba) },
      {
        id: "renomear",
        text: "Renomear",
        action: () => {
          renomeando = aba.id;
          removendoAba = null;
          render();
        },
      },
      {
        id: "grupo",
        text: aba.desativada ? "Ativar o grupo" : "Desativar o grupo (fecha as contas dele)",
        action: () => ativarAba(aba, !!aba.desativada),
      },
      { item: "Separator" },
      {
        id: "remover",
        text: "Remover a aba" + (contas.length && destino ? ` (as contas vão para “${destino.nome}”)` : ""),
        enabled: abas.length > 1,
        action: () => {
          removendoAba = null;
          call("remover_aba", { id: aba.id });
        },
      },
    ],
    e.clientX,
    e.clientY,
  );
}

/** Painel do grupo: nome, pausa programada e ativo. */
function abrirGrupo(aba: Aba) {
  grupoEditando = aba.id;
  grupoTitulo.textContent = `Grupo “${aba.nome}”`;
  grupoNome.value = aba.nome;
  const [de, ate] = (aba.pause_at ?? "").split("-");
  grupoPausa.value = ate ? "on" : "";
  grupoPausaDe.value = de && ate ? de : "00:00";
  grupoPausaAte.value = ate ?? "08:00";
  grupoPausaTimes.hidden = !ate;
  grupoAtivo.checked = !aba.desativada;
  abrirPainel("grupo");
  grupoNome.focus();
}

grupoPausa.addEventListener("change", () => {
  grupoPausaTimes.hidden = grupoPausa.value !== "on";
  if (!grupoPausaTimes.hidden) grupoPausaDe.focus();
});
$<HTMLButtonElement>("grupo-cancel").addEventListener("click", fecharPainel);

grupoForm.addEventListener("submit", async (e) => {
  e.preventDefault();
  const aba = listaAbas().find((a) => a.id === grupoEditando);
  if (!aba) return fecharPainel();
  const pauseAt = grupoPausa.value === "on" ? `${grupoPausaDe.value}-${grupoPausaAte.value}` : "";
  if (pauseAt && grupoPausaDe.value === grupoPausaAte.value) {
    alertaCampo(grupoPausaAte, "O fim tem que ser diferente do começo");
    return;
  }
  const nome = grupoNome.value.trim();
  if (nome !== aba.nome && (await call("renomear_aba", { id: aba.id, nome })) === undefined) return;
  if (pauseAt !== (aba.pause_at ?? "") && (await call("set_aba_pausa", { id: aba.id, pauseAt })) === undefined) return;
  fecharPainel();
  if (grupoAtivo.checked === !!aba.desativada) await ativarAba(aba, grupoAtivo.checked);
  else {
    await loadSettings();
    refresh();
  }
});

/** Mensagem de erro presa a um campo (a dica nativa do navegador). */
function alertaCampo(el: HTMLInputElement, msg: string) {
  el.setCustomValidity(msg);
  el.reportValidity();
  el.addEventListener("input", () => el.setCustomValidity(""), { once: true });
}

grupoBtn.addEventListener("click", () => {
  const aba = listaAbas().find((a) => a.id === abaAtiva())!;
  ativarAba(aba, !!aba.desativada);
});
$<HTMLButtonElement>("grupo-ativar").addEventListener("click", () => {
  const aba = listaAbas().find((a) => a.id === abaAtiva())!;
  ativarAba(aba, true);
});

// ------------------------------------------------------------ arrastar abas

/** Aba sendo arrastada para mudar a ordem. */
let arrasteAba: { el: HTMLElement; startX: number; moved: boolean; pointerId: number } | null = null;
/** O clique que vem logo depois de soltar não troca de aba. */
let cliqueDepoisDeArrastar = false;

window.addEventListener("pointermove", (e) => {
  const a = arrasteAba;
  if (!a || e.pointerId !== a.pointerId) return;
  if (!(e.buttons & 1)) {
    arrasteAba = null;
    return;
  }
  if (!a.moved) {
    if (Math.abs(e.clientX - a.startX) < 6) return; // ainda é um clique
    a.moved = true;
    a.el.classList.add("arrastando");
    document.body.classList.add("arrastando-aba");
  }
  // Troca de lugar com a aba cujo meio o ponteiro passou (o botão + fica no fim).
  const outras = [...abasEl.querySelectorAll<HTMLElement>(".aba")].filter((x) => x !== a.el);
  const antes = outras.find((x) => {
    const r = x.getBoundingClientRect();
    return e.clientX < r.left + r.width / 2;
  });
  const ref = antes ?? abasEl.querySelector(".nova-aba");
  if (ref !== a.el.nextElementSibling) abasEl.insertBefore(a.el, ref);
});

function soltarAba(e: PointerEvent) {
  const a = arrasteAba;
  if (!a || e.pointerId !== a.pointerId) return;
  arrasteAba = null;
  if (!a.moved) return;
  a.el.classList.remove("arrastando");
  document.body.classList.remove("arrastando-aba");
  cliqueDepoisDeArrastar = true;
  setTimeout(() => (cliqueDepoisDeArrastar = false), 0);
  const ids = [...abasEl.querySelectorAll<HTMLElement>(".aba")].map((x) => x.dataset.aba!);
  if (ids.join() !== listaAbas().map((x) => x.id).join()) {
    // Mostra já na ordem nova; o Rust avisa (abas-changed) e a lista é relida.
    const porId = new Map(listaAbas().map((x) => [x.id, x]));
    settings.aba = abaAtiva();
    settings.abas = ids.map((id) => porId.get(id)!);
    call("ordenar_abas", { ids }).then((r) => {
      if (r === undefined) loadSettings().then(refresh); // falhou: volta para a ordem salva
    });
  }
  render();
}
window.addEventListener("pointerup", soltarAba);
window.addEventListener("pointercancel", soltarAba);

async function criarAba() {
  const nomes = new Set(listaAbas().map((a) => a.nome.toLowerCase()));
  let i = listaAbas().length + 1;
  while (nomes.has(`aba ${i}`)) i++;
  const aba = await call<Aba>("criar_aba", { nome: `Aba ${i}` });
  if (!aba) return;
  await loadSettings();
  renomeando = aba.id;
  render();
}

// ------------------------------------------------------------ barra lateral recolhida

lateralBtn.addEventListener("click", () => {
  settings.lateral_recolhida = !settings.lateral_recolhida;
  render();
  call("set_lateral", { recolhida: settings.lateral_recolhida });
});

function renderTrilho(contas: Account[]) {
  trilhoEl.replaceChildren(
    ...contas.map((acc, i) => {
      const st = statuses.get(acc.id);
      const b = document.createElement("button");
      b.type = "button";
      b.className =
        "conta" + (focused === acc.id || selecionada === acc.id ? " selecionado" : "") + (acc.paused ? " paused" : "");
      const n = document.createElement("span");
      n.textContent = i < 9 ? String(i + 1) : "·";
      const dot = document.createElement("span");
      dot.className = "dot " + (acc.paused ? "paused" : (st?.status ?? ""));
      b.append(n, dot);
      const estado = acc.paused ? "Pausada" : st ? STATUS_LABEL[st.status] : "Iniciando";
      b.title =
        `${acc.name}: ${estado}` +
        "\nClique para ver os detalhes" +
        (acc.paused ? "" : `; dois cliques para expandir` + (i < 9 ? ` (${MOD}+${i + 1})` : ""));
      b.addEventListener("click", () => cliqueNaConta(acc));
      return b;
    }),
  );
}

function renderCard(acc: Account, i: number) {
  const st = statuses.get(acc.id);
  const editando = painel === "edit" && editing?.id === acc.id;
  const card = document.createElement("div");
  card.className =
    "cartao" +
    (focused === acc.id || editando || selecionada === acc.id ? " selecionado" : "") +
    (acc.paused ? " paused" : "");
  card.dataset.id = acc.id;
  card.addEventListener("pointerdown", (e) => startDrag(e, card, acc.id));
  card.addEventListener("click", (e) => {
    if (suppressClick || (e.target as HTMLElement).closest("button")) return;
    cliqueNaConta(acc);
  });

  // Linha 1: número (vira a alça de arrastar), status, nome, recarga, uso.
  const l1 = document.createElement("div");
  l1.className = "l1";
  const num = document.createElement("span");
  num.className = "num" + (i < 9 ? "" : " vazio");
  num.title = "Arraste para mudar a ordem";
  const n = document.createElement("span");
  n.className = "n";
  n.textContent = i < 9 ? String(i + 1) : "";
  num.append(n, icon("grip-vertical", 12));

  const dot = document.createElement("span");
  const statusText = acc.paused
    ? STATUS_LABEL.paused
    : st
      ? STATUS_LABEL[st.status] + (st.detail ? `: ${st.detail}` : "")
      : "Iniciando";
  dot.className = "dot " + (acc.paused ? "paused" : (st?.status ?? ""));
  dot.title = statusText;

  const name = document.createElement("span");
  name.className = "name";
  name.textContent = acc.name;
  const hours = acc.reload_hours ?? 0;
  name.title = acc.paused
    ? `${acc.url}\nPausada: clique em ▶ para acordar`
    : `${acc.url}\nClique para ver os detalhes; dois cliques para expandir` +
      (i < 9 ? ` (${MOD}+${i + 1})` : "") +
      (hours ? `\nRecarrega a cada ${hours} ${hours === 1 ? "hora" : "horas"}` : "") +
      (acc.retake ? `\nSe for aberta em outro lugar, volta ${retakeLabel(acc.retake)}` : "") +
      (acc.reload_mem_mb ? `\nRecarrega se passar de ${formatMem(acc.reload_mem_mb * 1024 * 1024)}` : "") +
      (acc.economia ? `\nFora de vista: ${acc.economia} ${acc.economia === 1 ? "quadro" : "quadros"}/s` : "") +
      (acc.pause_at ? `\nDorme das ${acc.pause_at.replace("-", " às ")}` : "") +
      (noAr24.has(acc.id) ? `\nNo ar ${formatNoAr(noAr24.get(acc.id)!)} nas últimas 24 h` : "") +
      (quedas24.get(acc.id)
        ? `\n${quedas24.get(acc.id)} ${quedas24.get(acc.id) === 1 ? "queda" : "quedas"} nas últimas 24 h (veja no ⚙)`
        : "");

  l1.append(num, dot, name);
  if (soltas.has(acc.id)) {
    const s = document.createElement("span");
    s.className = "solta";
    s.title = "Numa janela própria (feche a janela dela para trazer de volta)";
    s.append(icon("external-link", 12));
    l1.append(s);
  }
  const live = lives.get(acc.id);
  const aoVivo = live?.ao_vivo ?? null;
  if (aoVivo !== null) {
    const selo = document.createElement("span");
    selo.className = "selo-live" + (aoVivo ? " ao-vivo" : "");
    selo.textContent = aoVivo ? "ao vivo" : "offline";
    selo.title = aoVivo ? "O canal está ao vivo" : "O canal está offline (confere a cada 2 minutos)";
    l1.append(selo);
  }
  if (hours && !acc.paused) {
    const timer = document.createElement("span");
    timer.className = "timer";
    timer.append(icon("clock", 11), `${hours}h`);
    timer.title = `Recarrega a cada ${hours} ${hours === 1 ? "hora" : "horas"}`;
    l1.append(timer);
  }
  if (!acc.paused) {
    const use = document.createElement("span");
    use.className = "usage";
    l1.append(use);
  }

  // Linha 2: o status por extenso.
  const l2 = document.createElement("div");
  l2.className = "l2";
  if (acc.paused && acc.grupo_pausada) {
    l2.textContent = "Fechada · grupo desativado";
  } else if (acc.paused && acc.offline_pausada) {
    l2.textContent = "Offline · abre sozinha quando a live começar";
  } else if (acc.paused) {
    const doGrupo = listaAbas().find((a) => a.id === abaDe(acc.aba))?.pause_at;
    l2.textContent = acc.pause_at
      ? `Pausada · dorme das ${acc.pause_at.replace("-", " às ")}`
      : acc.auto_paused && doGrupo
        ? `Pausada · o grupo dorme das ${doGrupo.replace("-", " às ")}`
        : STATUS_LABEL.paused;
  } else if (aoVivo === false && (!st || st.status === "ok")) {
    const quem = acc.fila?.length ? "Nenhum canal da fila ao vivo" : "Offline";
    l2.textContent = acc.offline_fechar ? `${quem} · a página fecha na próxima live que acabar` : `${quem} · página aberta`;
  } else if (acc.fila?.length && aoVivo && (!st || st.status === "ok")) {
    // Fila: qual canal está passando e a posição dele.
    const canal = live?.canal || canalDe(acc);
    const pos = acc.fila.indexOf(canal) + 1;
    l2.textContent = `Assistindo ${canal}${pos ? ` (${pos}º da fila)` : ""}${live?.pontos ? ` · ${live.pontos} pontos` : ""}`;
    l2.title = `Fila: ${acc.fila.join(" → ")}`;
  } else if (live?.pontos && (!st || st.status === "ok")) {
    l2.textContent = `Assistindo · ${live.pontos} pontos`;
    l2.title = "Pontos do canal (lidos da página a cada minuto)";
  } else {
    l2.textContent = st ? STATUS_LABEL[st.status] : "Iniciando";
    const tone = st && STATUS_TONE[st.status];
    if (tone) l2.classList.add(tone);
  }
  l2.title ||= statusText;

  // Linha 3: zoom e ações.
  const l3 = document.createElement("div");
  l3.className = "l3" + (acc.paused ? " pausada" : "");

  const removing = confirmingRemove === acc.id;
  const removeBtn = button(
    removing ? "Remover?" : icon("x", 15),
    removing ? "Clique de novo para remover a conta e apagar o login" : "Remover conta",
    async () => {
      if (!removing) {
        confirmingRemove = acc.id;
        render();
        setTimeout(() => {
          if (confirmingRemove === acc.id) {
            confirmingRemove = null;
            render();
          }
        }, 3000);
        return;
      }
      confirmingRemove = null;
      await call("remove_account", { id: acc.id });
      if (focused === acc.id) focused = null;
      if (editing?.id === acc.id) fecharPainel();
      await loadSettings();
      refresh();
    },
    removing ? "remover" : "",
  );

  const settingsBtn = button(
    icon("settings", 15),
    "Editar conta (nome, recargas, pausa programada…)",
    () => openEditor(acc),
    editando ? "ativo" : "",
  );
  const pauseBtn = button(
    icon(acc.paused ? "play" : "pause", 15),
    acc.paused && acc.offline_pausada
      ? "Abrir agora (o canal está offline; a página fica aberta até a próxima live acabar)"
      : acc.paused
      ? "Acordar a conta (abre a página de novo, já logada)"
      : "Pausar a conta (fecha a página e libera a memória; o login continua salvo)",
    async () => {
      const paused = !acc.paused;
      pauseBtn.disabled = true;
      if ((await call("set_paused", { id: acc.id, paused })) !== undefined) {
        acc.paused = paused;
        if (paused && focused === acc.id) focused = null;
      }
      render();
    },
    acc.paused ? "play" : "",
  );

  if (acc.paused) {
    l3.append(pauseBtn, settingsBtn, removeBtn);
  } else {
    const zoom = acc.zoom ?? 1;
    const zoomEl = document.createElement("span");
    zoomEl.className = "zoom";
    const level = button(`${Math.round(zoom * 100)}%`, "Zoom da página (clique para voltar a 100%)", () =>
      setZoom(acc, 1),
    );
    level.classList.add("level");
    zoomEl.append(
      button(icon("minus", 13), "Diminuir zoom", () => setZoom(acc, stepZoom(zoom, -1))),
      level,
      button(icon("plus", 13), "Aumentar zoom", () => setZoom(acc, stepZoom(zoom, 1))),
    );

    const muteBtn = button(
      icon(acc.muted ? "volume-x" : "volume-2", 15),
      acc.muted ? "Ativar som" : "Silenciar",
      async () => {
        const muted = !acc.muted;
        // Comandos sem retorno resolvem com null; undefined indica erro.
        if ((await call("set_muted", { id: acc.id, muted })) !== undefined) {
          acc.muted = muted;
          render();
        }
      },
      acc.muted ? "ativo" : "",
    );
    const reloadBtn = button(icon("rotate-cw", 14), "Recarregar (F5 com o foco na conta)", () =>
      call("reload_account", { id: acc.id }),
    );
    l3.append(zoomEl, muteBtn, reloadBtn, pauseBtn, settingsBtn, removeBtn);
  }

  card.append(l1, l2, l3);
  return card;
}

function formatMem(bytes: number) {
  const mb = bytes / 1024 / 1024;
  if (mb < 1000) return `${Math.round(mb)} MB`;
  return `${(mb / 1024).toLocaleString("pt-BR", { maximumFractionDigits: 1 })} GB`;
}

const formatCpu = (cpu: number) =>
  `${cpu < 10 ? cpu.toLocaleString("pt-BR", { maximumFractionDigits: 1 }) : Math.round(cpu)}%`;

function cpuSpan(cpu: number, texto: string) {
  const s = document.createElement("span");
  s.textContent = texto;
  s.classList.toggle("busy", cpu >= 50);
  return s;
}

/** Atualiza só o uso (cartões e total), sem refazer os cartões (não fecha dicas abertas). */
function renderUsage() {
  renderContaUso();
  if (regrasAberta) renderRegrasAgora();
  // No Linux as lives de um site dividem os processos: o uso vem junto, como "site-twitch".
  const sessaoDe = (a: Account) => (siteDe(a) ? `site-${siteDe(a)!.toLowerCase()}` : a.id);
  const all = [...usage.values()].filter((u) => accounts.some((a) => (a.id === u.id || sessaoDe(a) === u.id) && !a.paused));
  const temCpu = all.every((u) => u.cpu !== null);
  const somaMem = all.reduce((s, u) => s + u.mem, 0);
  const somaCpu = all.reduce((s, u) => s + (u.cpu ?? 0), 0);
  const total =
    all.length > 1
      ? `\nTodas as contas: ${formatMem(somaMem)}` + (temCpu ? `, ${formatCpu(somaCpu)} de CPU` : "")
      : "";
  for (const el of cardsEl.querySelectorAll<HTMLElement>(".usage")) {
    const u = usage.get(el.closest<HTMLElement>(".cartao")!.dataset.id!);
    el.hidden = !u;
    if (!u) continue;
    el.replaceChildren(formatMem(u.mem));
    if (u.cpu !== null) el.append(" · ", cpuSpan(u.cpu, formatCpu(u.cpu)));
    el.title =
      `Memória: ${formatMem(u.mem)}` +
      (u.cpu === null ? "" : `\nCPU: ${formatCpu(u.cpu)} de um núcleo`) +
      total +
      "\n(atualiza a cada 5 segundos)";
  }

  // Total na barra de baixo.
  totalEl.hidden = all.length < 2;
  if (!totalEl.hidden) {
    totalMem.textContent = formatMem(somaMem);
    const cpuIcon = totalCpu.previousElementSibling as SVGElement | null;
    totalCpu.hidden = !temCpu;
    if (cpuIcon) cpuIcon.style.display = temCpu ? "" : "none";
    if (temCpu) {
      totalCpu.textContent = `${formatCpu(somaCpu)} de CPU`;
      totalCpu.classList.toggle("busy", all.some((u) => (u.cpu ?? 0) >= 50));
    }
    totalEl.title =
      `Todas as contas abertas: ${formatMem(somaMem)} de memória` +
      (temCpu ? `, ${formatCpu(somaCpu)} de CPU (100% = um núcleo)` : "") +
      "\n(atualiza a cada 5 segundos)";
  }
  totalSep.hidden = totalEl.hidden || muteAllBtn.hidden;
}

// ------------------------------------------------------------ avisos (🔔)

function resultado(msg: string, cls: "" | "ok" | "erro") {
  avisosResultado.textContent = msg;
  avisosResultado.className = "resultado " + cls;
  avisosResultado.hidden = msg === "";
}

notifyBtn.addEventListener("click", () => {
  avisosPc.checked = settings.notifications;
  avisosLive.checked = settings.aviso_live;
  avisosCelular.value = settings.celular;
  avisosResumo.value = settings.resumo_hora ? "on" : "";
  avisosResumoHora.value = settings.resumo_hora || "08:00";
  avisosResumoHora.hidden = !settings.resumo_hora;
  resultado("", "");
  abrirPainel("avisos");
  avisosForm.querySelector(".conteudo")!.scrollTop = 0;
  avisosCelular.focus();
});

/** Manda algo para o link digitado (ainda não salvo) e mostra se deu certo. */
async function mandarTeste(btn: HTMLButtonElement, cmd: string, enviando: string, ok: string) {
  btn.disabled = true;
  resultado(enviando, "");
  try {
    await invoke(cmd, { celular: avisosCelular.value });
    resultado(ok, "ok");
  } catch (e) {
    resultado(String(e), "erro");
  } finally {
    btn.disabled = false;
  }
}

avisosTestar.addEventListener("click", () =>
  mandarTeste(
    avisosTestar,
    "testar_celular",
    "Mandando uma mensagem de teste…",
    "✓ Mandei uma mensagem de teste. Se chegou no celular, é só salvar.",
  ),
);
avisosResumoAgora.addEventListener("click", () =>
  mandarTeste(avisosResumoAgora, "testar_resumo", "Mandando o resumo…", "✓ Mandei o resumo das contas para o link."),
);
avisosResumo.addEventListener("change", () => {
  avisosResumoHora.hidden = avisosResumo.value !== "on";
  if (!avisosResumoHora.hidden) avisosResumoHora.focus();
});

avisosForm.addEventListener("submit", async (e) => {
  e.preventDefault();
  const resumo = avisosResumo.value === "on" ? avisosResumoHora.value : "";
  if (resumo && !avisosCelular.value.trim()) {
    resultado("O resumo diário vai para o celular: cole o link acima primeiro.", "erro");
    return;
  }
  const novo = {
    notifications: avisosPc.checked,
    celular: avisosCelular.value.trim(),
    resumo_hora: resumo,
    aviso_live: avisosLive.checked,
  };
  try {
    await invoke("set_avisos", {
      notifications: novo.notifications,
      celular: novo.celular,
      resumo,
      avisoLive: novo.aviso_live,
    });
  } catch (err) {
    resultado(String(err), "erro");
    return;
  }
  settings = { ...settings, ...novo };
  renderNotifyBtn();
  fecharPainel();
});

$<HTMLButtonElement>("avisos-cancel").addEventListener("click", fecharPainel);

async function loadSettings() {
  settings = (await call<Settings>("get_settings")) ?? settings;
  renderNotifyBtn();
  render();
}

// ------------------------------------------------------------ arrumação (barra de baixo)

/**
 * Dashboard, Grade e Destaque são o layout salvo; Foco é uma conta expandida
 * ocupando a janela (o mesmo que Ctrl+1…9). Layouts antigos (lado a lado,
 * colunas) continuam valendo até escolher outro: nenhum botão fica marcado.
 */
type Modo = "dashboard" | "auto" | "destaque" | "foco";
const MODO_TITULO: Record<Modo, string> = {
  dashboard: "Dashboard: a primeira conta grande em cima, as outras embaixo",
  auto: "Grade: todas do mesmo tamanho",
  destaque: "Destaque: a primeira conta grande à esquerda, as outras empilhadas à direita",
  foco: `Foco: uma conta ocupa a janela (${MOD}+1…9 escolhe qual; ${MOD}+0 volta)`,
};
/** A última conta em foco, para o botão Foco voltar nela. */
let ultimoFoco: string | null = null;

function modoAtual(): Modo | null {
  if (focused !== null) return "foco";
  const l = settings.layout;
  return l === "dashboard" || l === "auto" || l === "destaque" ? l : null;
}

function contaParaFoco(daAba: Account[]): Account | undefined {
  const abertas = daAba.filter((a) => !a.paused && !soltas.has(a.id));
  return abertas.find((a) => a.id === ultimoFoco) ?? abertas[0];
}

function renderModos(daAba: Account[]) {
  if (focused !== null) ultimoFoco = focused;
  modosEl.hidden = daAba.length < 2 && focused === null;
  const atual = modoAtual();
  for (const b of modoBtns) {
    const modo = b.dataset.modo as Modo;
    b.classList.toggle("ativo", modo === atual);
    b.setAttribute("aria-pressed", String(modo === atual));
    b.disabled = modo === "foco" && atual !== "foco" && !contaParaFoco(daAba);
    b.title = MODO_TITULO[modo] + (b.disabled ? " (não há conta aberta nesta aba)" : "");
  }
}

for (const b of modoBtns) {
  b.addEventListener("click", async () => {
    const modo = b.dataset.modo as Modo;
    if (modo === "foco") {
      const acc = focused === null ? contaParaFoco(contasDaAba()) : undefined;
      if (acc) await setFocus(acc.id);
      return;
    }
    if (settings.layout !== modo) {
      if ((await call("set_layout", { layout: modo })) === undefined) return;
      settings.layout = modo;
    }
    if (focused !== null) await setFocus(null);
    else render();
  });
}

async function refresh() {
  accounts = (await call<Account[]>("list_accounts")) ?? [];
  primeiraLista ??= accounts;
  marcarAbertas();
  if (editing) editing = accounts.find((a) => a.id === editing!.id) ?? null;
  render();
}

// ------------------------------------------------------------ configurações (⚙)

const configAvisos = $<HTMLSpanElement>("config-avisos");
const configAutostart = $<HTMLInputElement>("config-autostart");
const configAtualizar = $<HTMLButtonElement>("config-atualizar");
const configResultado = $<HTMLSpanElement>("config-atualizar-resultado");

function abrirConfig() {
  if (painel === "config") {
    fecharPainel();
    return;
  }
  configAvisos.textContent =
    (settings.notifications ? "Notificações ligadas neste computador" : "Notificações desligadas neste computador") +
    (settings.celular ? " e no celular" : "") +
    (settings.celular && settings.resumo_hora ? `, com resumo diário às ${settings.resumo_hora}` : "") +
    ".";
  configResultado.hidden = true;
  call<boolean>("abrir_com_sistema", { ligar: null }).then((v) => {
    if (v !== undefined) configAutostart.checked = v;
  });
  abrirPainel("config");
}
$<HTMLButtonElement>("config-btn").addEventListener("click", abrirConfig);
$<HTMLButtonElement>("trilho-config").addEventListener("click", abrirConfig);
$<HTMLButtonElement>("config-fechar").addEventListener("click", fecharPainel);
$<HTMLButtonElement>("config-avisos-btn").addEventListener("click", () => notifyBtn.click());
$<HTMLButtonElement>("config-exportar").addEventListener("click", () => call("exportar_contas"));
$<HTMLButtonElement>("config-importar").addEventListener("click", () => call("importar_contas"));
configForm.addEventListener("submit", (e) => e.preventDefault());

configAutostart.addEventListener("change", async () => {
  const ligar = configAutostart.checked;
  configAutostart.disabled = true;
  const v = await call<boolean>("abrir_com_sistema", { ligar });
  configAutostart.checked = v ?? !ligar;
  configAutostart.disabled = false;
});

call<string>("versao").then((v) => {
  if (!v) return;
  $<HTMLSpanElement>("config-versao").textContent = `Versão ${v}`;
  $<HTMLSpanElement>("versao").textContent = `v${v}`;
});

configAtualizar.addEventListener("click", async () => {
  configAtualizar.disabled = true;
  configResultado.className = "resultado";
  configResultado.textContent = "Procurando…";
  configResultado.hidden = false;
  try {
    const nova = await invoke<string | null>("procurar_atualizacao");
    configResultado.textContent = nova
      ? `✓ A versão ${nova} está disponível: clique em ⬆ ${nova} na barra de baixo para atualizar.`
      : "✓ Você já está na versão mais nova.";
    configResultado.classList.add("ok");
  } catch (e) {
    configResultado.textContent = `Não consegui procurar: ${e}`;
    configResultado.classList.add("erro");
  } finally {
    configAtualizar.disabled = false;
  }
});

$<HTMLButtonElement>("config-registros").addEventListener("click", () => {
  invoke("abrir_registros").catch((e) => console.error("abrir registros:", e));
});

// ------------------------------------------------------------ janela (barra de título própria)

const janela = getCurrentWindow();
type Botoes = { plataforma: "linux" | "windows" | "macos"; esquerda: string[]; direita: string[] };
const controlesEsq = $<HTMLDivElement>("controles-esq");
const controlesDir = $<HTMLDivElement>("controles-dir");
let maximizada = false;

async function acaoJanela(f: () => Promise<void>) {
  try {
    await f();
  } catch (e) {
    showError(String(e));
  }
}

function botaoJanela(tipo: string): HTMLButtonElement | null {
  if (tipo === "minimize") return button(icon("minus", 16), "Minimizar", () => acaoJanela(() => janela.minimize()), "janela minimize");
  if (tipo === "maximize") return button("", "", () => acaoJanela(() => janela.toggleMaximize()), "janela maximize");
  if (tipo === "close")
    return button(icon("x", 16), "Fechar (as contas continuam rodando na bandeja)", () => acaoJanela(() => janela.close()), "janela close");
  return null;
}

function renderMaximizar() {
  for (const b of document.querySelectorAll<HTMLButtonElement>("button.janela.maximize")) {
    b.replaceChildren(icon(maximizada ? "copy" : "square", maximizada ? 14 : 13));
    b.title = maximizada ? "Restaurar" : "Maximizar";
  }
}

async function estadoJanela() {
  try {
    const [max, cheia] = await Promise.all([janela.isMaximized(), janela.isFullscreen()]);
    maximizada = max;
    document.body.classList.toggle("maximizada", max);
    document.body.classList.toggle("tela-cheia", cheia);
    renderMaximizar();
  } catch {
    // sem permissão ou janela sumindo: fica como está
  }
}

call<Botoes>("janela_botoes").then((b) => {
  if (!b) return;
  document.body.classList.add("so-" + b.plataforma);
  const montar = (lista: string[]) => lista.map(botaoJanela).filter((x): x is HTMLButtonElement => x !== null);
  controlesEsq.replaceChildren(...montar(b.esquerda));
  controlesDir.replaceChildren(...montar(b.direita));
  renderMaximizar();
  syncChrome();
});
janela.onResized(estadoJanela);
estadoJanela();

// Arrastar a barra de cima move a janela; dois cliques maximizam. Só começa a
// arrastar depois de mexer o mouse, senão o duplo clique se perde no Linux.
let arrasteJanela: { x: number; y: number } | null = null;
const naoArrasta = (t: EventTarget | null) => !!(t as HTMLElement).closest("button, input, select, .aba");
topoEl.addEventListener("mousedown", (e) => {
  arrasteJanela = e.button === 0 && !naoArrasta(e.target) ? { x: e.clientX, y: e.clientY } : null;
});
topoEl.addEventListener("mousemove", (e) => {
  if (!arrasteJanela || !(e.buttons & 1)) return;
  if (Math.abs(e.clientX - arrasteJanela.x) + Math.abs(e.clientY - arrasteJanela.y) < 3) return;
  arrasteJanela = null;
  acaoJanela(() => janela.startDragging());
});
window.addEventListener("mouseup", () => (arrasteJanela = null));
topoEl.addEventListener("dblclick", (e) => {
  if (naoArrasta(e.target) || document.body.classList.contains("so-macos")) return;
  acaoJanela(() => janela.toggleMaximize());
});

// Bordas para redimensionar (sem a moldura do sistema, quem faz é a interface).
const BORDAS = {
  n: "North",
  s: "South",
  e: "East",
  w: "West",
  ne: "NorthEast",
  nw: "NorthWest",
  se: "SouthEast",
  sw: "SouthWest",
} as const;
for (const [lado, direcao] of Object.entries(BORDAS)) {
  const el = document.createElement("div");
  el.className = "borda " + lado;
  el.addEventListener("mousedown", (e) => {
    if (e.button === 0) acaoJanela(() => janela.startResizeDragging(direcao));
  });
  document.body.append(el);
}

// ------------------------------------------------------------ + Conta

type Tipo = "jogo" | "twitch" | "kick";
let tipo: Tipo = "jogo";
const SITES = { twitch: "twitch.tv/", kick: "kick.com/" } as const;

/** Twitch/Kick pelo endereço (com ou sem https://, www., m.). */
function tipoDaUrl(url: string): Tipo {
  const host = /^(?:[a-z]+:\/\/)?([^/?#]+)/i.exec(url.trim())?.[1]?.toLowerCase() ?? "";
  const h = host.replace(/^(www|m)\./, "");
  return h === "twitch.tv" ? "twitch" : h === "kick.com" ? "kick" : "jogo";
}

/** Aceita "canal", "@canal" ou o link colado inteiro. */
function limparCanal(texto: string): string {
  let t = texto.trim();
  if (tipoDaUrl(t) !== "jogo") t = t.replace(/^(?:[a-z]+:\/\/)?[^/]+/i, "");
  return t.replace(/^[/@]+/, "").split(/[/?#]/)[0];
}

const MAX_CANAIS = 20;
type Site = keyof typeof SITES;

/** Um campo por canal, na ordem da fila (o de cima é o mais importante), com o começo do endereço fixo. */
function listaDeCanais(caixa: HTMLElement, outroSite?: (t: Site) => void) {
  let site: Site = "twitch";
  const mais = document.createElement("button");
  mais.type = "button";
  mais.className = "mais-canal";
  mais.title = "Entra na fila embaixo dos outros: a página passa para ele quando os de cima estiverem offline";
  mais.append(icon("plus", 13), "Outro canal");
  mais.addEventListener("click", () => {
    const c = linha();
    arrumar();
    c.focus();
  });
  const campos = () => [...caixa.querySelectorAll<HTMLInputElement>(".canal input")];

  function arrumar() {
    const cs = campos();
    cs.forEach((c, i) => {
      c.placeholder = i === 0 ? "nome do canal" : "próximo, se os de cima estiverem offline";
      c.closest(".canal")!.querySelector<HTMLButtonElement>(".tirar")!.hidden = cs.length < 2;
    });
    for (const s of caixa.querySelectorAll(".site")) s.textContent = SITES[site];
    mais.hidden = cs.length >= MAX_CANAIS;
  }

  /** Link colado: fica só o nome. False se é de outro site e não dá para trocar (a fila é de um site só). */
  function limpar(input: HTMLInputElement, texto: string): boolean {
    const t = tipoDaUrl(texto);
    if (t !== "jogo" && t !== site) {
      if (!outroSite) {
        input.setCustomValidity(`Esse canal é da ${t === "twitch" ? "Twitch" : "Kick"}: a fila é toda de um site só`);
        input.reportValidity();
        return false;
      }
      outroSite(t);
    }
    input.value = limparCanal(texto);
    return true;
  }

  function linha(valor = "", depois?: Element): HTMLInputElement {
    const div = document.createElement("div");
    div.className = "canal";
    const prefixo = document.createElement("span");
    prefixo.className = "prefixo";
    const s = document.createElement("span");
    s.className = "site";
    const input = document.createElement("input");
    input.spellcheck = false;
    input.maxLength = 100;
    input.value = valor;
    input.addEventListener("input", () => {
      for (const c of campos()) c.setCustomValidity("");
      if (tipoDaUrl(input.value) !== "jogo" && /\.[a-z]+\/[^/?#]/i.test(input.value)) limpar(input, input.value);
    });
    // Colou uma lista (um por linha ou separados por vírgula): um campo para cada.
    input.addEventListener("paste", (e) => {
      const partes = (e.clipboardData?.getData("text") ?? "").split(/[\n,;]+/).map((p) => p.trim()).filter(Boolean);
      if (partes.length < 2) return;
      e.preventDefault();
      if (!limpar(input, partes[0])) return;
      let ultimo: Element = div;
      for (const p of partes.slice(1, MAX_CANAIS - campos().length + 1)) {
        const c = linha("", ultimo);
        limpar(c, p);
        ultimo = c.closest(".canal")!;
      }
      arrumar();
      ultimo.querySelector("input")!.focus();
    });
    const tirar = document.createElement("button");
    tirar.type = "button";
    tirar.className = "tirar";
    tirar.title = "Tirar da fila";
    tirar.append(icon("x", 13));
    tirar.addEventListener("click", () => {
      const vizinho = (div.nextElementSibling ?? div.previousElementSibling)?.querySelector("input");
      div.remove();
      arrumar();
      (vizinho ?? campos()[0])?.focus();
    });
    prefixo.append(s, input);
    div.append(prefixo, tirar);
    if (depois) depois.after(div);
    else mais.before(div);
    return input;
  }

  return {
    preencher(s: Site, canais: string[]) {
      site = s;
      caixa.replaceChildren(mais);
      for (const c of canais.filter(Boolean).slice(0, MAX_CANAIS)) linha(c);
      if (!campos().length) linha();
      arrumar();
    },
    trocarSite(s: Site) {
      site = s;
      arrumar();
    },
    focar() {
      campos()[0]?.focus();
    },
    /** Os canais na ordem, só o nome; null (com o campo marcado) se algum não serve. */
    ler(): string[] | null {
      const nomes: string[] = [];
      for (const c of campos()) {
        if (!limpar(c, c.value)) return null;
        if (!c.value) continue;
        if (!/^[A-Za-z0-9_-]{1,40}$/.test(c.value)) {
          c.setCustomValidity("Só o nome do canal: letras, números, _ e -");
          c.reportValidity();
          return null;
        }
        nomes.push(c.value);
      }
      if (!nomes.length) {
        campos()[0].setCustomValidity("Escreva o nome do canal");
        campos()[0].reportValidity();
        return null;
      }
      return nomes;
    },
  };
}

const addCanais = listaDeCanais($("add-canais"), (t) => setTipo(t));
const editCanais = listaDeCanais($("edit-canais"));

function setTipo(t: Tipo) {
  tipo = t;
  for (const b of document.querySelectorAll<HTMLButtonElement>("#add-tipos button")) {
    b.classList.toggle("ativo", b.dataset.tipo === t);
    b.setAttribute("aria-pressed", String(b.dataset.tipo === t));
  }
  const live = t !== "jogo";
  urlField.hidden = live;
  canalField.hidden = !live;
  // Live não tem nome próprio: é o do canal que está passando.
  nameField.hidden = live;
  urlInput.required = !live;
  if (live) addCanais.trocarSite(t);
  addDica.querySelector("svg")?.replaceWith(icon(live ? "radio" : "user"));
  addDicaTexto.textContent = live
    ? "Um canal por campo, do mais importante para o menos: quando a live acaba ou cai, a página passa para o próximo. " +
      `O login na ${t === "twitch" ? "Twitch" : "Kick"} é um só para todas as lives dela, o vídeo fica na menor qualidade ` +
      "e a página fecha sozinha enquanto nenhum canal está ao vivo (dá para mudar depois)."
    : "Para usar várias contas do mesmo jogo, adicione a mesma URL mais de uma vez. Cada conta tem sua própria sessão.";
}

for (const b of document.querySelectorAll<HTMLButtonElement>("#add-tipos button")) {
  b.addEventListener("click", () => {
    setTipo(b.dataset.tipo as Tipo);
    if (tipo === "jogo") urlInput.focus();
    else addCanais.focar();
  });
}

// Colou o link de uma live no campo do jogo: muda para o tipo certo.
urlInput.addEventListener("input", () => {
  const t = tipoDaUrl(urlInput.value);
  if (t === "jogo" || !/[a-z]\.[a-z]+\/./i.test(urlInput.value)) return;
  addCanais.preencher(t, [limparCanal(urlInput.value)]);
  urlInput.value = "";
  setTipo(t);
  addCanais.focar();
});

function abrirAdicionar() {
  nameInput.value = "";
  // Na aba de um jogo, a URL provável é a das contas dela (e numa aba de lives, outra live).
  const ultima = contasDaAba().at(-1) ?? accounts.at(-1);
  const site = ultima && ehLive(ultima) ? siteDe(ultima) : null;
  const t: Tipo = site === "Twitch" ? "twitch" : site === "Kick" ? "kick" : "jogo";
  urlInput.value = t === "jogo" ? (ultima?.url ?? "") : "";
  addCanais.preencher(t === "jogo" ? "twitch" : t, []);
  setTipo(t);
  abrirPainel("add");
  if (t !== "jogo") addCanais.focar();
  else (urlInput.value ? nameInput : urlInput).focus();
}
addBtn.addEventListener("click", abrirAdicionar);
$<HTMLButtonElement>("trilho-add").addEventListener("click", abrirAdicionar);

$<HTMLButtonElement>("add-cancel").addEventListener("click", fecharPainel);

form.addEventListener("submit", async (e) => {
  e.preventDefault();
  let url = urlInput.value;
  let name = nameInput.value;
  let fila: string[] | undefined;
  if (tipo !== "jogo") {
    fila = addCanais.ler() ?? undefined;
    if (!fila) return;
    const canal = fila[0].toLowerCase();
    url = tipo === "twitch" ? `https://www.twitch.tv/${canal}` : `https://kick.com/${canal}`;
    name = fila[0];
  }
  const acc = await call<Account>("add_account", { name, url, fila });
  if (!acc) return;
  painel = null;
  focused = null;
  await loadSettings();
  refresh();
});

// ------------------------------------------------------------ barra de baixo

$<HTMLButtonElement>("import-btn").addEventListener("click", () => call("importar_contas"));

muteAllBtn.addEventListener("click", async () => {
  const muted = !accounts.every((a) => a.muted);
  if ((await call("set_all_muted", { muted })) !== undefined) {
    for (const a of accounts) a.muted = muted;
    render();
  }
});

reloadAllBtn.addEventListener("click", () => call("reload_all_accounts"));

// Atalhos de teclado: um menu que abre em cima do botão (e ainda executa o atalho).
const atalhosBtn = $<HTMLButtonElement>("atalhos-btn");
// No Linux o GTK só mostra a tecla de menus presos à janela: lá ela vai no texto.
const teclaNoTexto = /Linux/.test(navigator.userAgent) && !/Android/.test(navigator.userAgent);
atalhosBtn.addEventListener("click", () => {
  const atalho = (id: string, text: string, teclas: string, enabled = true) => ({
    id,
    text: teclaNoTexto ? `${text}\t${teclas}` : text,
    accelerator: teclaNoTexto ? undefined : teclas.replace("Ctrl+", "CmdOrCtrl+"),
    enabled,
    action: () => call("shortcut", { action: id }),
  });
  const contas = contasDaAba().slice(0, 9);
  const r = atalhosBtn.getBoundingClientRect();
  abrirMenu(
    [
      ...(contas.length
        ? contas.map((a, i) =>
            atalho(`conta-${i + 1}`, `Expandir “${a.name}”` + (a.paused ? " (pausada)" : ""), `Ctrl+${i + 1}`, !a.paused),
          )
        : [{ id: "sem-contas", text: "Ctrl+1 … Ctrl+9: expandir uma conta da aba", enabled: false }]),
      { item: "Separator" as const },
      atalho("grade", "Voltar para a grade", "Ctrl+0", focused !== null),
      atalho("recarregar", "Recarregar a conta expandida", "F5", focused !== null),
      atalho("recarregar-todas", "Recarregar todas", "Ctrl+Shift+R", accounts.length > 0),
      atalho("tela-cheia", "Tela cheia", "F11"),
      { item: "Separator" as const },
      { id: "dica-arraste", text: "Arraste um cartão para mudar a ordem ou levar a outra aba", enabled: false },
    ],
    r.left,
    r.top,
  );
});

// Atalhos com o foco na interface (com o foco no jogo, quem cuida é o atalhos.js).
function shortcutFor(e: KeyboardEvent): string | null {
  if (e.isComposing) return null;
  const mod = e.ctrlKey || e.metaKey;
  // F5 e F11 sozinhos (Alt é ignorado: alguns teclados virtuais mandam junto).
  if (!mod && !e.shiftKey) {
    if (e.key === "F11") return "tela-cheia";
    if (e.key === "F5") return "recarregar";
    return null;
  }
  if (!mod || e.altKey) return null;
  if (e.code === "KeyR") return e.shiftKey ? "recarregar-todas" : "recarregar";
  if (e.shiftKey) return null;
  const digit = /^Digit([0-9])$/.exec(e.code);
  if (!digit) return null;
  return digit[1] === "0" ? "grade" : "conta-" + digit[1];
}

window.addEventListener(
  "keydown",
  (e) => {
    const action = shortcutFor(e);
    if (!action) return;
    e.preventDefault();
    if (!e.repeat) call("shortcut", { action });
  },
  true,
);

// ------------------------------------------------------------ atualização

type UpdateInfo = { version: string; notes: string | null };
let update: UpdateInfo | null = null;
let updateState: "idle" | "confirm" | "installing" = "idle";
let updatePercent: number | null = null;

function renderUpdate() {
  updateBtn.hidden = update === null;
  if (!update) return;
  updateBtn.disabled = updateState === "installing";
  updateBtn.classList.toggle("confirmar", updateState === "confirm");
  if (updateState === "installing") {
    updateBtn.replaceChildren(icon("download", 14), updatePercent === null ? "Baixando…" : `${updatePercent}%`);
    updateBtn.title = `Baixando a versão ${update.version}`;
  } else if (updateState === "confirm") {
    updateBtn.replaceChildren("Reiniciar e atualizar?");
    updateBtn.title = "Clique de novo: o app baixa a versão nova e reinicia (as contas recarregam)";
  } else {
    updateBtn.replaceChildren(icon("arrow-up", 14), update.version);
    updateBtn.title =
      `Atualizar para a versão ${update.version} (o app reinicia)` + (update.notes ? `\n\n${update.notes}` : "");
  }
}

updateBtn.addEventListener("click", async () => {
  if (updateState === "idle") {
    updateState = "confirm";
    renderUpdate();
    setTimeout(() => {
      if (updateState === "confirm") {
        updateState = "idle";
        renderUpdate();
      }
    }, 4000);
    return;
  }
  if (updateState !== "confirm") return;
  updateState = "installing";
  updatePercent = null;
  renderUpdate();
  // Se der certo o app reinicia e esta página some; se voltar, falhou.
  await call("install_update");
  updateState = "idle";
  renderUpdate();
});

listen<UpdateInfo | null>("update-available", ({ payload }) => {
  update = payload;
  renderUpdate();
});
listen<{ percent: number | null }>("update-progress", ({ payload }) => {
  updatePercent = payload.percent;
  renderUpdate();
});
call<UpdateInfo | null>("get_update").then((info) => {
  update = info ?? null;
  renderUpdate();
});

// Foco mudado por atalho apertado dentro de uma conta.
listen<string | null>("focus-changed", ({ payload }) => {
  focused = payload;
  render();
});

// ------------------------------------------------------------ salvar a edição

editForm.addEventListener("submit", async (e) => {
  e.preventDefault();
  if (!editing) return;
  const fila = editFilaField.hidden ? [] : editCanais.ler();
  if (!fila) return;
  const updated = await call<Account>("update_account", {
    id: editing.id,
    edit: {
      name: editName.value,
      reloadHours: Number(editReload.value),
      retake: editRetake.value === "at" ? editRetakeAt.value : editRetake.value,
      reloadMemMb: Number(editMem.value),
      pauseAt: editPause.value === "on" ? `${editPauseDe.value}-${editPauseAte.value}` : "",
      economia: Number(editEconomia.value),
      offlineFechar: editOffline.value === "fechar",
      fila,
    },
  });
  if (!updated) return;
  if (!editAbaField.hidden && editAba.value !== abaDe(editing.aba)) {
    await call("mover_para_aba", { conta: editing.id, aba: editAba.value });
  }
  // Veio do painel da conta: volta para ele.
  const voltar = selecionada === editing.id;
  editing = null;
  painel = voltar ? "conta" : null;
  if (!voltar) selecionada = null;
  await refresh();
});

$<HTMLButtonElement>("edit-cancel").addEventListener("click", fecharPainel);

// Sair da conta: o segundo clique (em até 4 s) confirma.
const sairBtn = $<HTMLButtonElement>("edit-sair");
const SAIR_TITLE = sairBtn.title;
let sairTimer: number | undefined;
function resetSair() {
  clearTimeout(sairTimer);
  sairBtn.textContent = "Sair da conta…";
  sairBtn.classList.remove("danger");
  sairBtn.parentElement!.classList.remove("confirmando");
}
sairBtn.addEventListener("click", async () => {
  if (!editing) return;
  if (!sairBtn.classList.contains("danger")) {
    const site = editing ? siteDe(editing) : null;
    sairBtn.textContent = site
      ? `Sair da ${site} em todas as lives da ${site}?`
      : "Apagar o login e os dados salvos desta conta?";
    sairBtn.classList.add("danger");
    sairBtn.parentElement!.classList.add("confirmando");
    sairTimer = window.setTimeout(resetSair, 4000);
    return;
  }
  resetSair();
  const id = editing.id;
  if ((await call("sair_da_conta", { id })) === undefined) return;
  fecharPainel();
});

// ------------------------------------------------------------ eventos do Rust

// A pausa programada pausou ou acordou uma conta.
listen("accounts-changed", () => refresh());
// Live ficou ao vivo ou offline, ou os pontos mudaram.
listen<Live>("live-status", ({ payload }) => {
  lives.set(payload.id, payload);
  render();
});
call<Live[]>("lives_estado").then((l) => {
  for (const x of l ?? []) lives.set(x.id, x);
  render();
});
// Aba criada, renomeada, removida, trocada ou conta movida de aba.
listen("abas-changed", async () => {
  await loadSettings();
  refresh();
});

listen<StatusEvent>("account-status", ({ payload }) => {
  statuses.set(payload.id, payload);
  refreshQuedas();
  render();
});

listen<Usage[]>("account-usage", ({ payload }) => receberUso(payload));
function receberUso(payload: Usage[]) {
  usage.clear();
  for (const u of payload) {
    usage.set(u.id, u);
    const h = usoHist.get(u.id) ?? [];
    h.push(u);
    if (h.length > USO_PONTOS) h.shift();
    usoHist.set(u.id, h);
  }
  for (const id of usoHist.keys()) if (!usage.has(id)) usoHist.delete(id);
  // O limite de memória só aparece onde a medição funciona de verdade.
  const memField = $<HTMLDivElement>("edit-mem-field");
  if (payload.length > 0 && memField.hidden) memField.hidden = false;
  renderUsage();
}

// Status emitidos antes de a interface carregar (os que chegaram depois já valem).
call<StatusEvent[]>("list_statuses").then((list) => {
  for (const st of list ?? []) if (!statuses.has(st.id)) statuses.set(st.id, st);
  render();
});

renderNotifyBtn();
loadSettings();
refresh();
refreshQuedas();
