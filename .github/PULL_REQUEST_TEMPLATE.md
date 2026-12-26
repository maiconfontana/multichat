# Pull Request

## O que este PR faz

<!-- Descreva a mudança em uma ou duas frases. -->

Closes #<!-- número da issue, se houver -->

## Tipo de mudança

- [ ] `fix` — correção de bug
- [ ] `feat` — novo recurso
- [ ] `docs` — documentação
- [ ] `refactor` — mudança interna sem alterar comportamento
- [ ] `perf` — desempenho
- [ ] `test` — testes
- [ ] `build` / `ci` — build, dependências ou integração contínua
- [ ] `chore` — manutenção

## Como foi testado

<!-- Comandos rodados, cenários verificados, plataformas. -->

```
npm run check
npm test
```

- [ ] `npm run check` passa
- [ ] `npm test` passa
- [ ] Testei a interface com `npm run test:ui` e o app com `npm run test:native` quando aplicável

## Plataformas verificadas

- [ ] Linux
- [ ] Windows
- [ ] macOS

<!-- Se não testou em alguma, diga qual e por quê. -->

## Checklist

- [ ] A mudança resolve **um** problema e o escopo está descrito acima
- [ ] Código novo relevante tem testes em Rust, Node, Playwright ou na aplicação nativa
- [ ] O `README.md` foi atualizado se a mudança afeta uso, flags ou estrutura de arquivos
- [ ] Nenhum segredo, chave de API, `.env` ou dado pessoal no diff
- [ ] Preservei o isolamento dos perfis e a separação entre comandos locais e páginas remotas
- [ ] Nenhum recurso de interface passou a ser carregado por CDN
- [ ] Dependências novas foram justificadas abaixo

## Dependências novas

<!-- Liste e justifique, ou escreva "nenhuma". -->

## Notas para quem revisa

<!-- Decisões de implementação, pontos de atenção, alternativas descartadas. -->
