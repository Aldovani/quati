// Injetado em todas as páginas (e iframes) de cada conta antes dos scripts do jogo.
// Objetivo: o jogo nunca "perceber" que está em segundo plano, para não pausar
// nem desacelerar quando a janela é minimizada, coberta ou perde o foco.
(() => {
  if (window.__quatiKeepAlive) return;
  Object.defineProperty(window, "__quatiKeepAlive", { value: true });

  const D = Document.prototype;
  const hiddenDesc = Object.getOwnPropertyDescriptor(D, "hidden");
  const reallyHidden = () => {
    try {
      return hiddenDesc && hiddenDesc.get ? hiddenDesc.get.call(document) : false;
    } catch {
      return false;
    }
  };

  // 1. A página sempre se declara visível e com foco.
  const fake = (name, value) => {
    try {
      Object.defineProperty(D, name, { configurable: true, get: () => value });
    } catch {}
  };
  fake("hidden", false);
  fake("webkitHidden", false);
  fake("visibilityState", "visible");
  fake("webkitVisibilityState", "visible");
  try {
    D.hasFocus = function hasFocus() {
      return true;
    };
  } catch {}

  // 2. Eventos que fazem jogos pausarem nunca chegam aos scripts da página.
  //    Este listener é registrado primeiro, na fase de captura da window,
  //    então roda antes de qualquer handler do jogo.
  const swallow = (e) => e.stopImmediatePropagation();
  for (const type of ["visibilitychange", "webkitvisibilitychange"]) {
    window.addEventListener(type, swallow, true);
  }
  for (const type of ["blur", "pagehide", "freeze"]) {
    window.addEventListener(
      type,
      (e) => {
        if (e.target === window || e.target === document) swallow(e);
      },
      true,
    );
  }

  // 3. requestAnimationFrame para quando a view está de fato oculta.
  //    Cada pedido de frame também agenda um setTimeout de reserva: o que
  //    disparar primeiro executa o callback, e o outro é cancelado.
  const raf = window.requestAnimationFrame?.bind(window);
  const caf = window.cancelAnimationFrame?.bind(window);
  if (!raf || !caf) return;

  // 4. Economia (opção da conta): fora de vista, no máximo ECONOMIA quadros por
  //    segundo (0 = desligada; o Rust troca o número ao criar a conta).
  //    Fora de vista: janela escondida/minimizada, ou a conta encolhida porque
  //    outra está expandida. Num iframe a página não vê o tamanho da conta, então
  //    pergunta ao IntersectionObserver quanto dela aparece na tela de verdade.
  const ECONOMIA = /*ECONOMIA*/ 0;
  let iframeSumido = false;
  if (ECONOMIA > 0 && window.top !== window && window.IntersectionObserver) {
    const observar = () => {
      if (!document.documentElement) return;
      new IntersectionObserver((es) => (iframeSumido = es.at(-1).intersectionRatio < 0.01), {
        threshold: [0, 0.01, 0.1],
      }).observe(document.documentElement);
    };
    if (document.documentElement) observar();
    else document.addEventListener("DOMContentLoaded", observar, { once: true });
  }
  const foraDeVista = () =>
    reallyHidden() ||
    (window.top === window ? window.innerWidth < 10 || window.innerHeight < 10 : iframeSumido);
  /** Hora do último quadro econômico: o próximo vem um intervalo depois. */
  let ultimoQuadro = 0;

  let nextId = 1;
  const pending = new Map();

  window.requestAnimationFrame = function requestAnimationFrame(cb) {
    const id = nextId++;
    const fire = (ts) => {
      const p = pending.get(id);
      if (!p) return;
      pending.delete(id);
      caf(p.rafId);
      clearTimeout(p.timerId);
      cb(ts);
    };
    if (ECONOMIA > 0 && foraDeVista()) {
      const agora = performance.now();
      const espera = Math.max(0, ultimoQuadro + 1000 / ECONOMIA - agora);
      pending.set(id, {
        rafId: 0,
        timerId: setTimeout(() => fire((ultimoQuadro = performance.now())), espera),
      });
      return id;
    }
    pending.set(id, {
      rafId: raf(fire),
      // ~30 fps quando oculto; com a página visível é só uma reserva.
      timerId: setTimeout(() => fire(performance.now()), reallyHidden() ? 33 : 250),
    });
    return id;
  };

  window.cancelAnimationFrame = function cancelAnimationFrame(id) {
    const p = pending.get(id);
    if (!p) return;
    pending.delete(id);
    caf(p.rafId);
    clearTimeout(p.timerId);
  };
})();
