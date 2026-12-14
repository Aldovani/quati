# Quati

Navegador multi-conta para jogos idle, para Linux, Windows e macOS (Tauri 2).

- **Uma sessão por conta**: cada conta tem seus próprios cookies, localStorage e IndexedDB, então dá para logar em contas diferentes do mesmo jogo.
- **Lado a lado**: todas as contas numa janela só. A arrumação é escolhida nos 4 botões da barra de baixo: **Dashboard** (a primeira conta grande em cima e as outras lado a lado embaixo), **Grade** (todas do mesmo tamanho), **Destaque** (a primeira grande à esquerda e as outras empilhadas à direita) e **Foco** (uma conta ocupa a janela; volta na última que estava em foco). Cada conta tem um cartão na barra lateral, com status, uso de memória/CPU e os botões dela; **arraste os cartões** para mudar a ordem. Dois cliques num cartão expandem a conta (as outras continuam rodando).
- **Regras das contas**: o botão **Regras** na barra de baixo abre uma tela para mudar várias contas de uma vez: recarga programada, limite de memória, fora de vista, pausa programada e o que fazer se a conta for aberta em outro lugar. Marque só as regras que quer mudar (as outras ficam como cada conta já está); a tabela mostra o antes → depois de cada conta, e dá para desmarcar as que devem ficar como estão. Enquanto a tela está aberta as contas continuam rodando fora de vista.
- **Cabeçalho em cada conta**: em cima de cada jogo na tela fica uma barra com o nome (clique para ver os detalhes, dois cliques para expandir), a recarga programada, o status quando algo está errado, zoom, som, recarregar e pausar. Quando a conta é **aberta em outro lugar** ou fica **sem conexão**, o jogo dá lugar a um aviso com o que vai acontecer ("Volta sozinha às 02:00", "Nova tentativa em 20 s") e os botões **Retomar agora**/**Tentar agora** e **Mostrar a página** (a página continua rodando por trás).
- **Painel da conta**: um clique no cartão abre, à direita, o painel da conta: status e há quanto tempo está aberta, o site do jogo, o atalho (Ctrl+1 a Ctrl+9), tempo aberta hoje, botões **Início** (volta para o endereço salvo), **Recarregar**, **Som** e **Janela** (pop out: a conta vai para uma janela própria sem recarregar; fechar a janela traz de volta. Fica lembrado: ao abrir o app, ou quando a conta acorda de uma pausa, ela volta para a janela dela, no mesmo lugar e do mesmo tamanho), zoom, **uso** de memória e CPU no último minuto (com gráfico), **Otimizar agora** (recarrega e devolve a memória acumulada) e **Otimizar sozinho** (recarrega acima de 1 GB; o limite muda nos ajustes), **No ar** (quanto tempo ficou no ar nas últimas 24 h e em 7 dias, com a faixa hora a hora), o histórico de quedas e, embaixo, **Foco**, **Desligar/Ligar** e **⋯** (ajustes, mover para outra aba, copiar o endereço, remover).
- **Abas**: separe as contas em abas no alto da janela (por exemplo, uma por jogo). O **+** cria uma aba, dois cliques renomeiam, arrastar muda a ordem e o ✕ remove (com confirmação; as contas vão para outra aba, nada é apagado). Para mudar uma conta de aba, arraste o cartão até a aba ou escolha no ⚙ da conta. Só as contas da aba aberta aparecem, mas as das outras abas continuam rodando (e economizam CPU se tiverem "Fora de vista" ligado). Uma bolinha amarela ou vermelha na aba avisa que alguma conta dela está com problema. Ctrl+1…9 expandem as contas da aba aberta. O botão direito na aba abre um menu com renomear, desativar e remover.
- **Desativar um grupo**: o botão ⏻ ao lado de "Contas" (ou o menu da aba) fecha todas as contas abertas da aba, que param de gastar memória e CPU. A aba fica riscada. Ativar de novo reabre só as contas que o grupo fechou (as que você já tinha pausado continuam pausadas). Enquanto o grupo está desativado, nem a pausa programada nem a volta de uma live reabrem as contas dele. Uma conta que entra num grupo desativado (arrastada, adicionada ou importada) fica fechada; uma que sai dele (inclusive ao remover a aba) volta a abrir.
- **Editar grupo**: botão direito na aba → **Editar grupo** abre um painel com o nome, a pausa programada do grupo e se ele está ativo.
- **Lives da Twitch e da Kick** (para ganhar os pontos do canal assistindo): no **+ Conta**, escolha **Twitch** ou **Kick** e digite só o nome do canal (colar o link inteiro também serve, e colar um link de live no campo do jogo troca o tipo sozinho).
  - **Login único**: todas as lives da Twitch usam o mesmo login, e as da Kick outro. Entrou numa, vale para todas (os jogos continuam com uma sessão por conta). "Sair da conta" numa live sai do site em todas as lives dele.
  - O vídeo começa na **menor qualidade** (160p), que gasta bem menos CPU; dá para trocar no player.
  - O cartão mostra **ao vivo** ou **offline** (conferido a cada 2 minutos, sem abrir a página) e o saldo de pontos do canal (na Kick, só logado e se o canal tiver pontos ligados).
  - No ⚙ da live, "Quando o canal estiver offline": **fechar a página e abrir quando a live começar** (padrão; não gasta memória nem CPU) ou **manter a página aberta**. Abrir na mão um canal offline vale até a próxima live acabar.
  - **Fila de canais**: ao adicionar a live (ou depois, no ⚙ dela, em "Canais"), use "Outro canal" para pôr mais campos, um canal em cada, do mais importante para o menos (todos do mesmo site). Colar uma lista de links também funciona: vira um campo por canal. A conta continua sendo uma página só e mostra o primeiro canal da fila que estiver ao vivo: quando a live acaba ou cai, passa para o próximo; quando um canal mais acima entra ao vivo, volta para ele. Com todos offline, vale a opção de offline da conta. Live não tem nome próprio: o nome da conta, na barra lateral e no topo da página, é o do canal que está passando e muda junto com ele. O cartão mostra qual canal está passando (ex.: "Assistindo gaules (2º da fila)"), e no resumo diário os pontos de todos os canais da fila são somados.
  - O baú de bônus da Twitch não é clicado sozinho.
- **Barra lateral recolhível**: o botão no canto de cima recolhe a barra lateral num trilho fino, só com o número e o status de cada conta (clique para expandir).
- **Barra de título própria**: a barra de cima faz o papel da barra de título (arrastar move a janela, dois cliques maximizam), com os botões de minimizar, maximizar e fechar do lado e na ordem que o sistema usa. No macOS ficam os botões coloridos do sistema.
- **Configurações (⚙ no alto)**: avisos, abrir com o sistema, exportar/importar contas e procurar atualização, num painel só (as mesmas opções continuam no menu da bandeja).
- **Roda minimizado**: um script injetado faz a página sempre se declarar visível e com foco, e mantém o `requestAnimationFrame` rodando.
- **Sair da conta**: no ⚙ da conta, "Sair da conta…" (com confirmação) apaga o login, os cookies e os dados salvos do site só daquela conta e abre o jogo de novo, para entrar com outro usuário sem remover e recriar a conta. Atenção: jogos que salvam o progresso só no navegador perdem esse progresso.
- **Pausar contas**: o botão ⏸ fecha a página da conta e libera a memória e a CPU que ela usava; o login continua salvo. O ▶ abre de novo. Contas pausadas continuam pausadas ao reabrir o app.
- **Pausa programada**: no ⚙ da conta, "dormir das 23:00 às 07:00" (pode virar a meia-noite). A conta pausa no começo do horário e acorda sozinha no fim. Acordar na mão vale até o próximo horário, e a conta que você pausou na mão não é acordada pelo horário. O grupo também pode ter um horário (botão direito na aba → **Editar grupo**), que vale para todas as contas dele; a aba ganha uma 🌙. Os dois horários somam: a conta dorme se estiver dentro do dela ou do grupo.
- **Memória e CPU por conta**: cada conta mostra quanto gasta (ex.: `320 MB · 4%`), atualizado a cada 5 s; a dica traz o total de todas. CPU acima de 50% de um núcleo fica em amarelo.
- **Recarga por memória**: no ⚙ da conta, recarregar quando a página passar de 500 MB a 4 GB. No Linux reinicia o processo da página (lá uma recarga simples não devolve a memória); no Windows e no macOS recarrega. Só depois de 15 s acima do limite e no máximo uma vez a cada 10 min.
- **Economia fora de vista**: no ⚙ da conta, "Fora de vista" limita a página a 10 ou 1 quadro por segundo quando ela não aparece (outra conta expandida, janela minimizada ou na bandeja), o que gasta bem menos CPU. Vale também para jogos dentro de iframes. Vem desligada: jogos que contam o progresso por quadro podem render menos, então confira se o jogo continua avançando. Mudar a opção recarrega a conta.
- **Zoom por conta**: botões − / + em cada conta (25% a 200%), salvo junto com a conta. Útil para caber jogos de tamanho fixo na grade.
- **Histórico de quedas**: cada conta guarda quando caiu, por quê e quanto tempo ficou fora (últimas 100). A lista aparece no ⚙ da conta, e a dica do nome mostra quantas quedas houve nas últimas 24 h.
- **Disponibilidade**: o ⚙ da conta mostra quanto ela ficou no ar (ex.: `99,3% nas últimas 24 h · 98% em 7 dias`) e uma faixa com as últimas 24 horas, uma célula por hora: verde sem quedas, amarelo com pouco tempo fora, vermelho com muito, cinza com a conta fechada. Só conta o tempo com a conta aberta. A dica do nome também mostra a porcentagem.
- **Exportar e importar contas**: nas configurações (⚙ no alto), no menu da bandeja e na tela inicial sem contas, para levar a lista para outro PC. Vão nome, URL, as opções e a aba de cada conta (abas que não existem no outro PC são criadas, desativadas se o grupo estava desativado). O login não vai junto: no outro PC é preciso entrar de novo. Importar o mesmo arquivo de novo não duplica contas.
- **Notificações**: aviso do sistema quando uma conta fica mais de 2 minutos fora do ar, quando volta, e quando cai 3 vezes em 10 minutos. Clicar no aviso abre a janela com aquela conta expandida. O sino 🔔 na barra de baixo abre as opções de avisos.
- **Avisos no celular**: no 🔔, cole um link do **ntfy**, **Discord** (webhook do canal), **Telegram** (bot) ou Slack, e os mesmos avisos chegam no celular, mesmo com as notificações do computador desligadas. O botão **Testar** manda uma mensagem na hora; o painel explica como pegar cada link.
- **Aviso de live**: quando uma live da Twitch ou da Kick começa, chega "🔴 Gaules está ao vivo" no computador (se as notificações estiverem ligadas) e no celular (se houver link), dizendo se a página abriu sozinha. Só avisa quando o app viu o canal offline antes, então abrir o app com a live já no ar não avisa. Dá para desligar no 🔔, em "Lives".
- **Resumo diário no celular**: no 🔔, escolha um horário e todo dia chega uma mensagem com como cada conta passou as últimas 24 h (ex.: `🟡 Conta 2: 99,3% no ar, 3 quedas (a maior: 7 min, sem conexão)`) e como está agora. Nas lives, vem também quanto o canal rendeu de pontos no dia (ex.: `≈ +2,9 mil pontos (saldo 15,2 mil)`; acima de mil a Twitch arredonda o saldo, então o número é aproximado; a Kick dá o número exato; gastar pontos não desconta). Manda uma vez por dia; se o app estava fechado no horário, manda ao abrir. "Mandar um agora" mostra como fica.
- **Recarga programada**: cada conta pode recarregar sozinha a cada 1–24 horas (botão ⚙ da conta), para o jogo não ficar lento depois de muitas horas aberto. O ⚙ abre um painel à direita com as opções da conta (nome, recargas, retomada, pausa programada).
- **Bandeja do sistema**: fechar a janela deixa o app rodando na bandeja (as contas continuam ativas). O menu lista cada conta com o status (🟢 no ar, 🟡 tentando voltar sozinha, 🔴 precisa de você, ⏸ pausada), e clicar numa conta abre a janela com ela expandida. Em **Grupos**, cada aba aparece marcada se está ativa: clicar desativa ou ativa o grupo sem abrir a janela. Também tem: mostrar, recarregar todas as contas, abrir com o sistema, exportar/importar, sair. A dica do ícone resume quantas contas estão no ar (onde o sistema mostra dicas na bandeja).
- **Abrir com o sistema**: opção nas configurações (⚙ no alto) e no menu da bandeja. Ao iniciar com o sistema, o app vai direto para a bandeja.
- **Uma instância só**: abrir o app de novo só mostra a janela que já está rodando.
- **Botões para todas as contas** na barra de baixo: silenciar/ativar o som de todas e recarregar todas, ao lado do total de memória e CPU.
- **Atalhos de teclado** (funcionam com o foco na interface ou dentro do jogo; no macOS, Cmd no lugar de Ctrl). O botão ⌨ na barra de baixo mostra a lista num menu, e clicar num item faz a mesma coisa que o atalho:

  | Atalho | Ação |
  |---|---|
  | Ctrl+1 … Ctrl+9 | expande a conta 1 … 9 da aba aberta (de novo: volta para a grade) |
  | Ctrl+0 | volta para a grade |
  | F5 ou Ctrl+R | recarrega a conta (a que tem o foco, ou a expandida) |
  | Ctrl+Shift+R | recarrega todas |
  | F11 | tela cheia |

- **Atualização automática**: o app procura versão nova ao abrir e a cada 6 h. Quando acha, avisa e mostra o botão **⬆** na barra de baixo; só instala quando você clica (o app reinicia). Também dá para procurar nas configurações (⚙ no alto) ou pelo menu da bandeja. No Linux, instalar o `.deb` pede a senha de administrador.
- **Backup da lista de contas**: cópias automáticas do `accounts.json` (uma por hora quando algo muda, e sempre antes de remover uma conta; ficam as 20 últimas). Se o arquivo sumir ou corromper, o app restaura sozinho a cópia mais recente e avisa.
- **Links externos no navegador padrão**: links que abririam uma nova janela para outro site (wiki, Discord, YouTube) abrem no navegador do sistema. Links do próprio jogo e páginas de login (Google, Discord, Steam, OAuth em geral) continuam dentro do app, para o login cair na conta certa.
- **Volta sozinho**:
  - falha de rede ou DNS: nova tentativa em 5s, 10s, 20s... até 2min;
  - processo da página morreu (crash ou falta de memória): recarrega em 2s;
  - página travada por cerca de 60s: o processo é reiniciado e a página recarregada;
  - no **pokeidle.io**, o jogo sem conexão com o servidor por 5 min (com a página no ar): recarrega a página, e depois espera 10, 20, 30 min se continuar fora.
- **Avisa quando precisa de você** (pokeidle.io): conta aberta em outro lugar, aviso do jogo que bloqueia (sessão expirada, ban) ou conta deslogada. A bolinha da conta fica vermelha e, depois de 2 min, chega uma notificação. Nesses casos o app não retoma sozinho, para não ficar brigando com o outro aparelho: o ↻ da conta retoma.
- **Retomar conta tomada**: no ⚙ da conta dá para escolher que a conta aberta em outro lugar volte sozinha depois de 1–12 horas ou num horário (ex.: às 2:00, quando o celular já largou o jogo). Isso derruba o outro aparelho. Se ele tomar de novo, o prazo recomeça (no próximo dia, no caso do horário), então o app nunca fica brigando.

## Plataformas

| | Linux | Windows | macOS (14+) |
|---|---|---|---|
| Navegador interno | WebKitGTK | WebView2 (Edge) | WKWebView (Safari) |
| Sessão por conta | diretório de dados próprio | perfil WebView2 (um navegador compartilhado) | `WKWebsiteDataStore` próprio |
| Não pausar em segundo plano | script injetado | script + flags do Chromium | script + App Nap desligado + `inactiveSchedulingPolicy = none` |
| Sem rede | página "sem conexão" + novas tentativas | igual | igual (detectado por ping) |
| Crash da página | recarrega | recarrega | recarrega (nativo do Tauri) |
| Página travada (~60s) | reinicia o processo da página | recria a view da conta | recria a view da conta |
| Navegador interno fechou | n/a | reinicia o app | n/a |
| Silenciar | API do WebKitGTK | API do WebView2 | API privada do WebKit (`_setPageMuted:`) |
| Memória e CPU por conta | lido do `/proc` (página + rede) | processo da página no WebView2 (precisa de Runtime recente) | processo da página (API privada do WebKit) |

No macOS o app não é assinado por um desenvolvedor Apple. Na primeira vez, abra com **botão direito > Abrir**,
ou rode `xattr -cr "/Applications/Quati.app"`.

## Instaladores

O workflow `.github/workflows/build.yml` gera os instaladores do Windows (`.exe`/`.msi`), do macOS (`.dmg` universal) e do Linux (`.deb`/`.AppImage`).
Ele roda **somente no push para a branch `main`**: o desenvolvimento acontece na `develop`, e o merge na `main` gera os instaladores.

Os instaladores saem num **release** do GitHub (`v<versão>`), junto com o `latest.json` que o app usa para se atualizar. O release só é publicado depois que as 3 plataformas compilam.

**Antes de levar para a `main`, suba a versão** em `src-tauri/tauri.conf.json` (e em `package.json`/`Cargo.toml`). Sem isso, o app instalado não vê a versão nova.

### Chave de assinatura das atualizações

O app só instala atualizações assinadas pela chave do projeto:
- **privada**: `~/.tauri/idle-deck.key`, também guardada no secret `TAURI_SIGNING_PRIVATE_KEY` do GitHub;
- **pública**: fica no `tauri.conf.json`.

> **Guarde uma cópia da chave privada** fora deste computador, por exemplo num gerenciador de senhas. Se ela se perder, as versões já instaladas não aceitam mais nenhuma atualização, e cada pessoa terá que reinstalar o app manualmente.

## Requisitos para compilar no Linux (Ubuntu/Debian)

```bash
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev \
  libjavascriptcoregtk-4.1-dev librsvg2-dev libssl-dev libayatana-appindicator3-dev \
  pkg-config build-essential
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh   # se ainda não tiver Rust
npm install
```

## Rodar

```bash
npm run tauri dev      # desenvolvimento
npm run tauri build    # gera .deb e AppImage em src-tauri/target/release/bundle/
```

O `tauri build` assina os arquivos de atualização, então precisa da chave:

```bash
export TAURI_SIGNING_PRIVATE_KEY="$(cat ~/.tauri/idle-deck.key)" TAURI_SIGNING_PRIVATE_KEY_PASSWORD=""
```

## Onde ficam os dados

As pastas têm o nome do app:

| | Contas e configurações | Dados (sessões, backups, histórico) e logs |
|---|---|---|
| Linux | `~/.config/quati/` | `~/.local/share/quati/` (logs em `logs/`) |
| Windows | `%APPDATA%\Quati\` | `%APPDATA%\Quati\` (navegador em `EBWebView\`, logs em `logs\`) |
| macOS | `~/Library/Application Support/Quati/` | a mesma; logs em `~/Library/Logs/Quati/` |

No Windows o programa fica em `%LOCALAPPDATA%\Quati\` e os dados em `%APPDATA%\Quati\`. Até a 0.1.2 as pastas tinham o nome do identificador (`app.idledeck.desktop`); a primeira abertura de uma versão nova move tudo sozinha, com contas e logins (ver `src-tauri/src/pastas.rs`). Desinstalar no Windows marcando "apagar os dados do app" apaga também `%APPDATA%\Quati`.

- Lista de contas: `accounts.json` (na pasta de contas)
- Preferências: `settings.json` (na pasta de contas)
- Sessões (logins) por conta: `sessions/<id>/` (Linux; no Windows e no macOS são perfis do navegador)
- Backups da lista de contas: `backups/accounts-<data em ms>.json` (na pasta de dados).
  Para voltar uma versão manualmente: feche o app (Sair, na bandeja) e copie o backup por cima do `accounts.json`.
- Histórico de quedas: `historico.json` (na pasta de dados)

Builds de desenvolvimento (`npm run tauri dev`, `cargo build`) usam o identificador `app.idledeck.desktop.dev` e pastas próprias (`quati-dev`, `Quati-dev`), e nunca tocam nas contas do app instalado.

Remover uma conta pelo app apaga também a sessão dela.

## Estrutura

| Arquivo | O que faz |
|---|---|
| `src-tauri/src/lib.rs` | Janela, contas, layout em grade e comandos chamados pela interface |
| `src-tauri/src/pastas.rs` | Pastas de dados com o nome do app e a mudança das pastas antigas (com testes) |
| `src-tauri/src/linux.rs` | Watchdog do WebKitGTK: novas tentativas, crash, travamento e mudo |
| `src-tauri/src/mac.rs` | Watchdog do macOS: App Nap, ping, sem conexão, travamento e mudo |
| `src-tauri/src/win.rs` | Watchdog do WebView2 (Windows): mesmas funções, mais os perfis e as flags do Chromium |
| `src-tauri/src/monitor.rs` | Saúde das contas e notificações (fora do ar, voltou, queda repetida, precisa de você) |
| `src-tauri/src/disponibilidade.rs` | Tempo no ar de cada conta, hora a hora, nos últimos 7 dias |
| `src-tauri/src/resumo.rs` | Resumo diário das contas no celular |
| `src-tauri/src/pontos.rs` | Pontos de canal (Twitch e Kick) nas últimas 24 h, para o resumo (com testes) |
| `src-tauri/src/celular.rs` | Avisos no celular (ntfy, Discord, Telegram, Slack) |
| `src-tauri/src/jogo.rs`, `jogos.js` | Estado dentro do jogo em sites conhecidos (pokeidle.io): sem conexão, conta tomada, login (com testes) |
| `src-tauri/src/schedule.rs` | Recarga programada por conta |
| `src-tauri/src/historico.rs` | Histórico de quedas por conta (com testes) |
| `src-tauri/src/pausa.rs` | Pausa programada por horário (com testes) |
| `src-tauri/src/retomar.rs` | Quando retomar uma conta aberta em outro lugar (com testes) |
| `src-tauri/src/atalhos.rs`, `atalhos.js` | Atalhos de teclado, inclusive com o foco dentro do jogo (com testes) |
| `src-tauri/src/atualizacao.rs` | Atualização automática pelos releases do GitHub |
| `src-tauri/src/soltas.rs` | Conta numa janela própria (pop out), lembrada com posição e tamanho, e a volta para a janela principal |
| `src-tauri/src/layout.rs` | Posição das contas em cada arrumação (com testes) |
| `src-tauri/src/memoria.rs` | Recarga quando a conta passa do limite de memória (com testes) |
| `src-tauri/src/uso_nativo.rs` | Memória e CPU de cada conta no Windows e no macOS |
| `src-tauri/src/uso.rs` | Memória e CPU de cada conta no Linux, pelos processos do WebKit (com testes) |
| `src-tauri/src/backup.rs` | Backup e restauração automática do `accounts.json` (com testes) |
| `src-tauri/src/transferir.rs` | Exportar e importar a lista de contas (com testes) |
| `src-tauri/src/tray.rs` | Ícone na bandeja, menu e abrir com o sistema |
| `src-tauri/src/lives.rs` | Lives da Twitch e da Kick: canal pela URL, sessão por site, ao vivo/offline, fila de canais, menor qualidade e pontos (com testes) |
| `src-tauri/src/abas.rs` | Abas: criar, renomear, remover, trocar e mover conta de aba (com testes) |
| `src-tauri/src/janela.rs` | Botões da barra de título própria, no lado e na ordem do sistema (com testes) |
| `src-tauri/src/links.rs` | Decide se uma nova janela abre no app ou no navegador padrão (com testes) |
| `src-tauri/src/keepalive.js` | Injetado em cada página para o jogo não pausar em segundo plano (e a economia fora de vista) |
| `src/main.ts`, `index.html` | Interface: barra de cima (abas e botões da janela), barra lateral com os cartões das contas (ou o trilho, recolhida), painel à direita (editar, avisos, configurações, + Conta) e barra de baixo |

## Limitações conhecidas

- Login com Google pode ser bloqueado em navegadores embutidos.
- A queda *dentro do jogo* (página no ar, jogo desconectado) só é detectada no pokeidle.io, porque depende de como cada jogo mostra isso. Nos outros sites vale só a recuperação da página.
- Cada conta é um processo WebKit, com uns 150–400 MB de RAM cada.

## Licença

[MIT](LICENSE).
