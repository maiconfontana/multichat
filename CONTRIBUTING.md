# Guia de Contribuição

Obrigado pelo interesse em contribuir com o **MultiChat**! Este documento descreve como
propor mudanças, o padrão de commits e o que esperamos de um pull request.

Ao participar, você concorda em seguir o nosso [Código de Conduta](CODE_OF_CONDUCT.md).
Para relatos de vulnerabilidade, siga a [Política de Segurança](SECURITY.md) — **não abra issue pública**.

---

## Formas de contribuir

Você não precisa escrever código para ajudar:

| Forma | Como |
|---|---|
| Reportar bug | [Abra uma issue](https://github.com/maiconfontana/multichat/issues/new?template=bug_report.yml) com passos para reproduzir |
| Sugerir recurso | [Abra uma issue](https://github.com/maiconfontana/multichat/issues/new?template=feature_request.yml) descrevendo o problema antes da solução |
| Melhorar a documentação | Pull request direto no `README.md` ou nos arquivos `.github/` |
| Traduzir | Abra uma issue propondo o idioma antes de traduzir o README inteiro |
| Enviar código | Siga o fluxo abaixo |

Antes de começar algo grande, **abra uma issue para alinhar o escopo**. Isso evita
trabalho que não vai ser aceito — e nós avisamos rápido quando a ideia não encaixa no projeto.

## Configuração do ambiente

Prepare o [ambiente de desenvolvimento](README.md#desenvolvimento) com Rust, Node.js 24 e as bibliotecas do Tauri do seu sistema. Depois de clonar seu fork, rode os comandos abaixo na raiz.

```bash
git remote add upstream https://github.com/maiconfontana/multichat.git
npm ci
npm run check
npm test
npm start
```

## Fluxo de trabalho

1. **Sincronize** antes de começar:

   ```bash
   git checkout main
   git pull upstream main
   ```

2. **Crie uma branch** com nome descritivo, usando o padrão `tipo/assunto-curto`:

   ```bash
   git checkout -b fix/cola-ctrl-v-macos
   git checkout -b feat/notificacoes-por-conta
   git checkout -b docs/guia-contribuicao
   ```

3. **Faça commits pequenos e focados.** Um commit, uma mudança lógica.

4. **Verifique localmente antes de enviar** (o CI vai rodar exatamente isto):

   ```bash
   npm run check
   npm test
   ```

5. **Envie para o seu fork e abra o pull request** contra a branch `main`:

   ```bash
   git push origin fix/cola-ctrl-v-macos
   ```

## Padrão de commits

Usamos [Conventional Commits](https://www.conventionalcommits.org/pt-br/). O histórico do
projeto já segue esse padrão.

```
tipo: descrição curta no imperativo
```

| Tipo | Uso |
|---|---|
| `feat` | Novo recurso para o usuário |
| `fix` | Correção de bug |
| `docs` | Somente documentação |
| `refactor` | Mudança de código que não corrige bug nem adiciona recurso |
| `perf` | Melhoria de desempenho |
| `test` | Adição ou correção de testes |
| `build` | Build, empacotamento, dependências |
| `ci` | Configuração de integração contínua |
| `chore` | Manutenção que não se encaixa acima |

Exemplos reais do histórico:

```
fix: recria variável 'instance' acidentalmente removida em setCurrentView
feat: assistente contextual para WhatsApp e política de suspensão configurável
docs: atualiza README completo, CI de release e funding
```

Regras:

- Descrição no **imperativo** e em **minúsculas**: "corrige", não "corrigido" nem "Corrigindo";
- Sem ponto final;
- Use o corpo do commit para explicar **por que** a mudança existe, quando não for óbvio;
- Referencie a issue: `fix: ... (#12)` ou `Closes #12` no corpo.

## O que esperamos de um pull request

- [ ] A mudança resolve **um** problema e está descrita no PR (o template guia o preenchimento);
- [ ] `npm run check` e `npm test` passam localmente;
- [ ] Código novo relevante vem acompanhado de testes em Rust, Node, Playwright ou na aplicação nativa;
- [ ] Nenhum segredo, chave de API, `.env` ou dado pessoal no diff;
- [ ] O `README.md` foi atualizado se a mudança afeta uso, flags ou estrutura de arquivos;
- [ ] A mudança roda em Linux, Windows e macOS, ou o PR diz explicitamente onde não foi testada.

PRs pequenos são revisados muito mais rápido. Se a mudança é grande, prefira quebrá-la
em pull requests encadeados.

### Escopo do projeto

- A lógica do aplicativo fica no Rust em `src-tauri/src/`. A interface em `ui/` e os ícones são locais. Justifique novas dependências no PR.
- Preserve perfis de armazenamento distintos e a separação entre a interface local e os sites. A permissão `allow-report` só aceita eventos da própria conta. Restrinja comandos administrativos à WebView `shell` e valide seus argumentos no Rust.
- Mantenha as chaves no cofre de credenciais do sistema e fora de logs, arquivos de exemplo e configurações. Qualquer envio de contexto para o gateway depende de uma ação do usuário. A pessoa revisa e envia as mensagens.
- Preserve o controle do usuário sobre seus dados. Evite telemetria e coleta de dados sem consentimento explícito e documentado.

## Testes e pacotes

Veja os [comandos de teste](README.md#desenvolvimento) e o [fluxo de distribuição](README.md#empacotamento-e-atualizações). Rode `npm run test:native` para mudanças em perfis, IPC ou ciclo de vida. Para alterações visuais, rode também `npm run test:ui` e inclua capturas com dados fictícios. Indique se a validação usou páginas simuladas, telas públicas de entrada ou uma sessão autenticada.

## Atribuição e licença

O MultiChat é distribuído sob a [licença MIT](LICENSE) e é derivado de
[whatsapp-electron](https://github.com/dagmoller/whatsapp-electron) (fork de
[SingleBox](https://github.com/hmami252/whatsapp-desktop-app)). Ao contribuir, você concorda
que a sua contribuição seja licenciada sob os mesmos termos.

Não remova os créditos de autoria dos projetos originais.

## Dúvidas

Se algo neste guia não ficou claro, abra uma issue com a label `question` — a resposta
provavelmente ajuda a próxima pessoa também.
