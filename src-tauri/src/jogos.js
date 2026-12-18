// Quati: estado de jogos conhecidos, para detectar queda dentro do jogo
// (página carregada, mas o jogo desconectado ou parado esperando o jogador).
//
// Roda só no frame principal, antes dos scripts da página. Para cada site conhecido
// define `window.__quatiJogo()`, que o Quati consulta a cada 10s e devolve:
//   "jogando"            no jogo, conectado ao servidor
//   "entrando"           tela de login / carregando
//   "tomada"             a conta foi aberta em outro lugar (o jogo parou de reconectar)
//   "bloqueada:<título>" aviso que precisa do jogador (sessão expirou, ban...)
//   "aviso:<título>"     aviso em que o próprio jogo tenta de novo (rede cheia...)
//   "sem-conexao"        no jogo, mas sem conexão com o servidor
// Em sites desconhecidos não define nada.
(() => {
  if (window.top !== window) return;
  const HOSTS = /*QUATI_HOSTS*/ ["pokeidle.io"];
  const host = location.hostname;
  if (!HOSTS.some((h) => host === h || host.endsWith("." + h))) return;

  // ------------------------------------------------------------ pokeidle.io
  // Acompanha os WebSockets da página sem mudar o comportamento deles (Proxy no
  // construtor: `instanceof`, constantes e protótipo continuam os nativos).
  const sockets = new Set();
  // O jogo só abre o WebSocket quando tem login salvo: se tentou, a conta está logada.
  let tentou = false;
  let semConexaoDesde = Date.now();
  const algumAberto = () => {
    for (const s of sockets) if (s.readyState === 1) return true;
    return false;
  };
  const Nativo = window.WebSocket;
  if (typeof Nativo === "function") {
    window.WebSocket = new Proxy(Nativo, {
      construct(alvo, args, novoAlvo) {
        const ws = Reflect.construct(alvo, args, novoAlvo);
        tentou = true;
        sockets.add(ws);
        ws.addEventListener("open", () => {
          semConexaoDesde = 0;
        });
        ws.addEventListener("close", () => {
          sockets.delete(ws);
          if (!algumAberto() && !semConexaoDesde) semConexaoDesde = Date.now();
        });
        return ws;
      },
    });
  }

  const el = (id) => document.getElementById(id);
  const visivel = (e) => !!e && !e.classList.contains("hidden");
  const titulo = () => (el("alerta-conta-titulo")?.textContent || "").trim().slice(0, 120);

  const estado = () => {
    const app = el("app");
    if (!app || !el("portal")) return ""; // página diferente do esperado
    if (visivel(el("sessao-tomada"))) return "tomada";
    const alerta = el("alerta-conta");
    const conectado = algumAberto();
    if (visivel(alerta)) {
      if (alerta.classList.contains("terminal")) return "bloqueada:" + titulo();
      // Aviso sem conexão aberta (ex.: limite de contas na rede): o jogo tenta sozinho.
      // (Na tela de login, avisos são erros de formulário: caem em "entrando".)
      if (!conectado && visivel(app)) return "aviso:" + titulo();
    }
    // Reconexões normais levam 1-3s: só conta como sem conexão depois de 5s.
    const caiu = !conectado && semConexaoDesde && Date.now() - semConexaoDesde > 5000;
    // Fora do jogo: tela de login, ou logado esperando o servidor responder.
    if (!visivel(app)) return tentou && caiu ? "sem-conexao" : "entrando";
    return caiu ? "sem-conexao" : "jogando";
  };

  Object.defineProperty(window, "__quatiJogo", { value: estado });
})();
