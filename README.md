# MultiChat 2.0

O MultiChat reúne WhatsApp Web, Microsoft Teams, Telegram, Discord, Slack, [ATP Suite](https://suite.atp.run/) e sites HTTPS em uma janela. Cada conta tem seu próprio perfil de navegação. O aplicativo usa **Rust e Tauri 2** com a WebView do sistema. A interface local usa HTML, CSS e JavaScript. Node.js participa apenas do desenvolvimento, dos testes e da distribuição.

[Versões publicadas](https://github.com/maiconfontana/multichat/releases) · [Relatar problema](https://github.com/maiconfontana/multichat/issues/new/choose) · [Contribuir](CONTRIBUTING.md) · [Segurança](SECURITY.md)

## Instalação e migração

| Sistema | Pacotes | Requisitos |
|---|---|---|
| macOS 14 ou superior | DMG e ZIP para Apple Silicon e Intel | WebKit do sistema. O isolamento persistente por conta usa identificadores de armazenamento do macOS 14. |
| Windows x64 | Instalador NSIS e ZIP | WebView2 Runtime. Mantenha juntos todos os arquivos do ZIP. |
| Linux x86-64 | DEB, AppImage e tar.xz | GTK 3, WebKitGTK 4.1 e plugins de mídia. Para salvar a chave do assistente, use um serviço Secret Service desbloqueado. |

Confira a versão e o SHA-256 em `SHA256SUMS.txt`. O AppImage precisa de permissão de execução. Para o tar.xz, extraia o pacote e abra `squashfs-root/AppRun`. A disponibilidade dos pacotes depende da versão publicada.

### Vindo do MultiChat 1.x

1. Mantenha a versão anterior em outra pasta durante a transição. No Mac, abra o novo aplicativo sem substituir o antigo.
2. Na tela inicial, antes de cadastrar uma conta, escolha **Importar contas da versão anterior** e confirme. O botão aparece quando há um `config.json` do MultiChat no diretório de configurações do sistema, a lista está vazia e a importação ainda não foi feita.
3. Confira os nomes, a ordem, os avatares PNG compatíveis, notificações, hibernação, tema, bandeja, preferências de links e perfis de resposta. Abra cada conta e **faça login novamente**.
4. Em **Preferências → Gateway e perfis de IA**, configure o endereço do provedor, modelo, cabeçalhos e chave se usar o assistente.

A importação lê o cadastro anterior e cria identificadores novos. Cookies, sessões do Chromium, credenciais e configurações de conexão do gateway ficam na versão anterior. Para voltar, feche a nova versão e abra a anterior. As alterações posteriores à importação ficam separadas. O cadastro da 2.0 fica em `com.maiconfontana.multichat.tauri/settings.json` dentro da pasta de configuração do sistema.

### Entrar no ATP Suite pelo navegador do Mac

1. Selecione a conta **ATP Suite** e clique no ícone de chave **Entrar pelo navegador**, na lateral, acima de **…**.
2. Permita que o macOS abra a autenticação. Confira a identidade mostrada pelo ATP Suite. Se for preciso entrar na Conta ATPlus, use **Entrar com chave de segurança** ou as credenciais salvas que o navegador oferecer.
3. Confira o pedido de **MultiChat macOS** e clique em **Autorizar**. Se necessário, clique em **Voltar ao aplicativo**. Mantenha o mesmo perfil selecionado até a conclusão.

O fluxo usa o login nativo do ATP Suite com SSO e PKCE. O MultiChat recebe uma sessão própria para esse perfil. A senha e a chave privada ficam com o navegador e o autenticador. Se o perfil já estiver conectado, saia pelo próprio ATP Suite ou crie outra conta no MultiChat. No Windows e no Linux, use a entrada oferecida pelo site dentro do aplicativo.

## Uso

- Escolha um serviço ou **Adicionar conta**. Para acessar o ATP Suite, selecione **ATP Suite** e salve a conta. O aplicativo abre `https://suite.atp.run/` automaticamente. Clique com o botão direito na conta para editar, silenciar, hibernar ou excluir. Arraste para mudar a ordem. A exclusão remove o perfil local e não apaga a conta no provedor.
- A conta ocupa toda a altura da janela. As ações da conta ficam na lateral. Com a barra recolhida, abra **…** para recarregar ou silenciar.
- Ao reiniciar, só a última conta ativa é reaberta. A hibernação descarrega perfis em segundo plano após 60 minutos por padrão. Ajuste por conta ou defina `MULTICHAT_SUSPEND_MINUTES` entre 0 e 1440 para novos cadastros. Zero desativa o prazo. A captura de mídia detectada impede a hibernação.
- Com a lateral recolhida e sem painéis ou avisos, a interface local ocupa apenas a largura da barra. A página do serviço usa o restante da janela. Para contar mensagens, o MultiChat acompanha o título da página e, quando necessário no WhatsApp, a lista de conversas. O recebimento de avisos é independente dessa contagem.
- No **macOS** e no **Windows**, o MultiChat verifica a cada 10 segundos quais contas passaram ao menos 15 segundos em segundo plano. Isso inclui a conta selecionada quando a janela está minimizada ou na bandeja. A economia preserva a sessão, o prazo de hibernação e os avisos configurados. A conta selecionada continua protegida contra hibernação automática mesmo na bandeja. Contas com captura detectada ficam de fora da redução de memória.
- **macOS** libera a área de desenho do WebKit e a recoloca ao voltar. O aplicativo pede ao [WebKit](https://raw.githubusercontent.com/WebKit/WebKit/main/Source/WebKit/UIProcess/API/Cocoa/WKPreferences.h) que limite a atividade das páginas ociosas em segundo plano onde houver suporte. Em compilações locais, o macOS pode pedir acesso ao item “MultiChat WebCrypto Master Key” no chaveiro ao abrir o WhatsApp. O diálogo pertence ao sistema. A página pode esperar pela resposta antes de exibir as conversas.
- **Windows** informa ao [WebView2 quando a janela fica oculta](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2controller#put_isvisible), pede o [nível de memória baixo](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2_19) e restaura o normal ao voltar. O aplicativo não solicita suspensão. A resposta do motor é adaptativa e a volta pode levar mais tempo. Versões sem essa API seguem com o comportamento padrão.
- **Linux** usa renderização por software apenas na interface local. Mantém a política de aceleração dos serviços, usa o [cache moderado do WebKitGTK](https://webkitgtk.org/reference/webkit2gtk/stable/enum.CacheModel.html) por perfil e desativa o cache de páginas completas de navegações anteriores. Voltar pelo histórico pode carregar o documento de novo. A troca entre contas abertas preserva a página atual.
- Contas hibernadas deixam de processar eventos da página. Contadores, notificações e cliques dependem do que o serviço expõe e das permissões do sistema. Eventos gerados inteiramente em um service worker podem ter comportamento diferente.
- Câmera, microfone, compartilhamento de tela e correção de texto dependem do site, do sistema e do motor web. A versão 2 usa os controles de captura do sistema quando disponíveis. A compatibilidade com login corporativo e chamadas precisa ser verificada no ambiente de uso.
- **Mensagens de voz no Mac**. Use a versão 2.0.1 ou posterior. Ao clicar no microfone do WhatsApp Web, permita o acesso ao MultiChat e confira a origem `web.whatsapp.com` no pedido do site. Se você já negou ao aplicativo, abra **Ajustes do Sistema → Privacidade e Segurança → Microfone**, ative o MultiChat e reabra o aplicativo.
- **Webcam e compartilhamento no Mac**. Use a versão 2.0.2 ou posterior para que a assinatura inclua o acesso à câmera. Confira a origem no pedido do WebKit e autorize o aplicativo no macOS. Para rever uma negativa, consulte **Ajustes do Sistema → Privacidade e Segurança → Câmera**. No compartilhamento, use o botão do próprio site e selecione apenas a janela ou tela desejada no seletor do sistema. Se necessário, confira **Gravação de Tela e Áudio do Sistema** nos ajustes de privacidade.
- O MultiChat acompanha os pedidos de câmera, microfone e tela feitos pelas APIs de mídia da página e de seus frames. No Mac também consulta o estado nativo de câmera e microfone antes de hibernar ou reduzir memória. O WebKit não oferece o mesmo indicador público para tela ou janela. O bloqueio da hibernação depende das capturas que o aplicativo consegue detectar.
- Cada serviço precisa aceitar chamadas no motor instalado (WKWebView no Mac, WebView2 no Windows, WebKitGTK no Linux). O site pode restringir chamadas ou impedir captura em páginas incorporadas. A disponibilidade do seletor, de dispositivos, do áudio da janela ou do sistema varia com o motor, as permissões e o ambiente gráfico. Compartilhar vídeo não garante que o áudio do computador seja incluído.
- Os esquemas `whatsapp://`, `msteams://` e `ms-teams://` estão declarados nos pacotes. Quando o aplicativo recebe um link e há várias contas compatíveis, é possível memorizar a escolha. A associação externa depende da instalação e do sistema.

| Atalho | Ação |
|---|---|
| Ctrl ou ⌘ + N | Adicionar conta |
| Ctrl ou ⌘ + 1 até 9 | Ativar conta pela posição |
| Ctrl + Tab ou Ctrl + Shift + Tab | Próxima ou anterior |
| Ctrl ou ⌘ + R | Recarregar |
| Ctrl ou ⌘ + B | Recolher ou expandir a barra |
| Ctrl ou ⌘ + Shift + A | Assistente do WhatsApp |

Use `--start-in-tray` com a bandeja ativa. As opções `--whats-new-preview` e `--whats-new-reset` abrem as novidades. Para sair com a bandeja ativa, use **Encerrar**.

## Assistente do WhatsApp

Ao pedir uma sugestão, você envia ao gateway configurado o título da conversa, até 30 mensagens visíveis, as instruções do perfil e o pedido. Use um provedor de confiança, com API compatível com Responses ou Chat Completions. A busca web exige Responses e suporte do gateway. O rascunho pode ser copiado ou inserido na conversa de origem. Revise e envie manualmente.

A chave fica no cofre de credenciais do sistema. Os demais campos de configuração, inclusive instruções e cabeçalhos adicionais, são locais e legíveis. Não escreva segredos nesses campos. Alterar o endereço do gateway exige informar novamente a chave. São aceitos endereços HTTPS e HTTP em loopback para serviços locais.

## Desenvolvimento

Use Rust estável a partir de 1.92 com Rustfmt e Clippy, Node.js 24, npm e os [pré-requisitos do Tauri](https://v2.tauri.app/start/prerequisites/) do sistema. Instale as ferramentas do Xcode no Mac e as ferramentas C++ do MSVC e WebView2 no Windows. Em Debian ou Ubuntu com WebKitGTK 4.1, instale também as dependências de compilação e de mídia.

```sh
sudo apt-get install build-essential pkg-config libwebkit2gtk-4.1-dev \
  libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev libdbus-1-dev \
  patchelf gstreamer1.0-plugins-good gstreamer1.0-plugins-bad
```

```sh
npm ci
npm start
```

| Comando | O que verifica |
|---|---|
| `npm run check` | Sintaxe, notas de versão, formatação Rust e Clippy |
| `npm test` | Testes JavaScript e Rust com dependências travadas |
| `npx playwright install chromium webkit` e `npm run test:ui` | Interface e adaptadores em dois motores com comandos simulados |
| `npm run test:native` | Aplicativo Tauri com duas contas temporárias, bandeja, uso de memória, avisos simulados, 12 trocas de conta, perfis isolados, reinício, hibernação, exclusão e gateway local |
| `npm run test:native -- --sites` | Acrescenta a abertura das seis páginas públicas de login, sem credenciais |
| `node scripts/ram-webview.js` | Após o teste nativo no Linux, compara o cache padrão com o otimizado em duas rodadas de ordem alternada e imprime a memória proporcional (PSS) em CSV |
| `node scripts/ram-webview.js --soak` | Acompanha dois perfis de teste por três minutos, alternando a cada 30 segundos e verificando avisos em segundo plano. Rode após o teste nativo no Windows ou Linux. No Mac, gere o pacote de teste indicado abaixo. A execução manual do fluxo CI imprime as amostras em CSV nos três sistemas. |
| `python3 scripts/medir-macos.py --amostras 241 --intervalo 5` | Acompanha o aplicativo local de `dist` e seus auxiliares por cerca de 20 minutos, com saída em CSV e sem coletar conteúdo de conversas |
| `python3 -B -m unittest discover -s test -p 'test_*.py'` | Verifica a identificação dos processos, a soma de memória e as medianas do coletor do Mac, inclusive ao atravessar a meia-noite ou um intervalo sem dados |
| `npm run whats-new:check` | Notas da versão corrente |

O teste nativo precisa de sessão gráfica e deve rodar uma vez por vez. No Linux sem monitor, use `WEBKIT_DISABLE_DMABUF_RENDERER=1 dbus-run-session -- xvfb-run -a npm run test:native`. Os testes sem `--sites` usam dados sintéticos. A sondagem dos serviços depende de rede e pode falhar quando o site altera sua tela de entrada.

O teste de três minutos registra o processo principal e a soma da árvore do aplicativo. No Linux lê a PSS de cada processo em `/proc`. No Windows usa `WorkingSetSize` de [Win32_Process](https://learn.microsoft.com/en-us/windows/win32/cimwin32prov/win32-process). A [memória residente](https://learn.microsoft.com/en-us/windows/win32/procthread/process-working-set) pode contar páginas compartilhadas mais de uma vez. Compare execuções na mesma plataforma e com a mesma carga. O teste verifica a continuidade das duas contas e a coleta dos contadores, sem impor um limite absoluto de RAM.

No Mac, gere o aplicativo de teste em um pacote separado para isolar os processos auxiliares. O ensaio inicializa contas descartáveis e usa apenas páginas locais.

```sh
APPLE_SIGNING_IDENTITY="-" npm run tauri -- build --debug --bundles app --features native-qa \
  --config '{"identifier":"com.maiconfontana.multichat.qa","productName":"MultiChatQA"}'
node scripts/ram-webview.js --soak
```

Para comparar o consumo no Mac, confirme antes que as duas páginas terminaram de carregar. Comece a coleta com a mesma conta em primeiro plano nas duas versões. O coletor soma `ri_phys_footprint` do processo e dos auxiliares do aplicativo, incluindo memória comprimida. Os valores têm definição diferente da PSS no Linux ou da memória residente no Windows. Em uma máquina virtual com emulação de outra arquitetura, os processos também incluem o custo do emulador.

Para acompanhar uma sessão de `dist/MultiChat.app` por cerca de oito horas, use o comando abaixo. O resumo é atualizado a cada leitura. O coletor respeita o repouso do Mac e a hibernação individual. Registre quando alguma conta hibernar ou a atividade mudar para interpretar a série. Uma nova execução do aplicativo exige iniciar outra coleta.

```sh
python3 scripts/medir-macos.py --amostras 961 --intervalo 30 --resumo resumo-mac.md > ram-mac.csv
```

### Organização

- `src-tauri/src/` contém o ciclo de vida, menus, perfis, persistência, filtros de links, assistente e atualizações. A criação de várias WebViews na mesma janela usa a funcionalidade `unstable` do Tauri. Mantenha o `Cargo.lock` nos testes.
- `src-tauri/capabilities/` separa a interface local das páginas externas. O aplicativo identifica o remetente pelo rótulo da WebView. A página de uma conta só pode reportar eventos próprios.
- `ui/` contém a interface empacotada. `src-tauri/src/bridge.js` observa eventos dos mensageiros. `src/whatsapp-assistant-adapter.js` lê o contexto e insere rascunhos sob comando.
- `test/`, `e2e/` e `src-tauri/src/tests.rs` contêm os cenários de validação. O executor em `qa.rs` só é incluído na compilação de depuração com `native-qa`.

## Empacotamento e atualizações

`npm run pack` gera o executável e `npm run dist` gera os pacotes do sistema em `src-tauri/target/release/bundle/`. Os scripts `./build-local.sh` e `.\build-local.ps1` instalam dependências, verificam, testam e compilam. Para gerar os arquivos padronizados de `dist/`, execute `node scripts/release.js <target>` no sistema correspondente. Os destinos estão em [release.yml](.github/workflows/release.yml).

Use `npm run bump -- patch`, edite `src/whats-new.json` e valide com `npm run whats-new:check`. Uma tag `vX.Y.Z` compatível dispara a publicação após os testes. A execução manual do workflow gera artefatos sem publicar a versão.

- Sem chave de atualização, o app consulta a última versão no GitHub e oferece abrir a página de downloads. No Linux, `./update-local.sh --check` verifica a instalação AppImage em `~/.local/bin/multichat`.
- Para atualização integrada, configure a variável `MULTICHAT_UPDATER_PUBKEY` e os segredos `TAURI_SIGNING_PRIVATE_KEY` e `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. O fluxo gera as assinaturas e `latest.json`. A instalação pede confirmação e usa o [atualizador do Tauri](https://v2.tauri.app/plugin/updater/).
- No macOS, a assinatura local ad hoc não inclui notarização. Para publicar com Developer ID, defina `MACOS_DEVELOPER_ID=true` e forneça `MACOS_CSC_LINK` com o certificado em base64, `MACOS_CSC_KEY_PASSWORD`, `MACOS_APPLE_ID`, `MACOS_APPLE_APP_SPECIFIC_PASSWORD` e `MACOS_APPLE_TEAM_ID` nas configurações do repositório.

## Licença e origem

[MIT](LICENSE). Derivado de [whatsapp-electron](https://github.com/dagmoller/whatsapp-electron), fork de [SingleBox](https://github.com/hmami252/whatsapp-desktop-app). Os créditos dos projetos originais permanecem. As marcas e os serviços pertencem aos respectivos fornecedores.
