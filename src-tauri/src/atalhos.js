// Quati: atalhos de teclado que funcionam com o foco dentro do jogo.
//
// A página da conta não fala direto com o app. No atalho, este script abre um
// endereço interno (https://quati.invalid/atalho/<ação>) que o app intercepta
// e cancela, então nada abre. Roda em todos os frames (jogos em iframe também).
//
//   Ctrl+1..9         expande a conta 1..9 (de novo: volta para a grade)
//   Ctrl+0            volta para a grade
//   F5 / Ctrl+R       recarrega esta conta
//   Ctrl+Shift+R      recarrega todas
//   F11               tela cheia
// (No macOS, Cmd no lugar de Ctrl.)
(() => {
  const abrir = window.open.bind(window); // a página pode trocar window.open depois

  const acao = (e) => {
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
    const digito = /^Digit([0-9])$/.exec(e.code);
    if (!digito) return null;
    return digito[1] === "0" ? "grade" : "conta-" + digito[1];
  };

  window.addEventListener(
    "keydown",
    (e) => {
      const a = acao(e);
      if (!a) return;
      // Captura antes do jogo: o atalho é do Quati.
      e.preventDefault();
      e.stopImmediatePropagation();
      if (!e.repeat) abrir("https://quati.invalid/atalho/" + a, "_blank");
    },
    true,
  );
})();
