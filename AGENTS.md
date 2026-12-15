# AGENTS.md

Instruções para agentes que vão **mexer no código da prova**. Para só usar a ferramenta, leia "Se você é um agente de IA" no [README](README.md).

## O que é

Um programa em Rust, sem código assíncrono, que roda cenários de tela e API e guarda evidência. Código, mensagens e documentação em português; frases curtas, sem jargão, porque quem lê pode não ser programador.

## Comandos

```text
cargo build --release
cargo clippy --all-targets -- -D warnings
cargo test --release                                             # 40 segundos; precisa de Chrome ou Edge
cargo test --release --test estresse -- --ignored --nocapture --test-threads 1
cargo test --release --test gabarito -- --ignored --nocapture    # precisa das aplicações de validacao/ no ar
```

No Windows, use uma pasta curta: caminho longo quebra o ligador (LNK1104).

## Onde está cada coisa

| Arquivo | Faz |
|---|---|
| `main.rs`, `mcp.rs` | Entradas: terminal e servidor MCP por stdio |
| `prova.rs` | As operações: regras, tela, provar, baseline |
| `projeto.rs` | Pasta `projetos`, cópia dos documentos e baseline |
| `simples.rs` | O formato simples: cada chave é um passo. Vira a lista de passos na entrada e volta na gravação |
| `cenario.rs` | O guia que a IA lê, validação e dados gerados |
| `executor.rs` | Roda os cenários, login e repetição |
| `chrome.rs`, `pagina.js` | Navegador pelo protocolo de depuração; o script acha os elementos dentro da página |
| `http.rs`, `conferencia.rs` | Chamadas de API e comparação do esperado com o que veio |
| `modulos/` | stress, responsivo e programas de fora |
| `relatorio.rs`, `historico.rs`, `painel.rs` | Documento, histórico e painel |
| `relatos.rs` | O que deu errado na própria ferramenta |
| `contexto.md` | O trecho que `prova contexto --gravar` põe no repositório dos outros |

## O que não pode quebrar

1. **Nunca verde sem prova.** Na dúvida, falhe. Aprovar o que está errado é o pior defeito desta ferramenta.
2. **Resposta curta.** O que volta pelo MCP fica no contexto da IA. Só falhas, no máximo 6.000 letras; a lista de ferramentas tem limite em teste. Não crie uma quarta ferramenta sem necessidade real.
3. **Nada do usuário se perde.** Marcações, baseline e `AGENTS.md` dele são preservados; gravação troca o arquivo de uma vez (`gravar`).
4. **Segredo não sai em documento.** Todo texto passa por `cfg.ocultar` antes de gravar.
5. **Ler e gravar não muda o cenário.** `simples::fechar` só usa a forma curta quando ela volta exatamente igual; senão grava a lista de passos.
6. **O MCP não cai.** Entrada ruim vira resposta de erro.

## Ao mudar

- Defeito corrigido ganha um teste em `tests/provas.rs` que falhava antes. Os testes rodam o programa de verdade contra um servidor de mentira.
- Passo ou conferência nova: `cenario.rs` (guia e validação), `simples.rs` (forma curta), `executor.rs`, `docs/cenarios.md`.
- Mudou o uso: atualize o README, `contexto.md` e o `CHANGELOG.md`.
- Nunca ponha no git conteúdo de `projetos/` além do exemplo, nem de `relatos/`.
