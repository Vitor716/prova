# Mudanças

## 1.0.0

Reescrita em Rust. Não precisa mais de Node nem de Playwright.

### Novo
- Pasta `projetos/`, um projeto por repositório, com baseline que cresce a cada cenário e acusa regressão.
- Rodar por partes: projeto, história, regra, `--novos`, `--falhas` e `--desde`. Projetos diferentes rodam ao mesmo tempo.
- `prova relatos` junta o que deu errado na própria ferramenta.
- `prova contexto --gravar` ensina os agentes de IA de um repositório a usar a prova.
- Uso completo pelo terminal, para agentes sem MCP: `prova tela` e `prova rodar --cenarios`.
- Módulo seu pode ser um programa em qualquer linguagem.
- `tela` mostra as opções dos campos de escolha.

### Mudou
- Mandar cenários agora **soma** aos da regra; antes trocava todos. Para tirar um, use `apagar: true`.
- `modulos` no `prova.yaml` passou de lista de arquivos `.mjs` para `nome: {comando, guia}`.
- A resposta do MCP tem tamanho máximo.

### Corrigido antes de publicar, na revisão do código
Casos em que a prova ficaria verde sem ter provado:
- `nao_contem` passava quando a API devolvia erro ou quando o caminho em `em` não existia.
- `responsivo` aprovava uma página de erro.
- Uma parte `manual` escondia a falha de um cenário da mesma regra.
- Regra inexistente em um projeto inteiro saía com 0.
- Um defeito interno no meio de um projeto sumia do resumo.

Outros:
- Bloco que chama a si mesmo derrubava o servidor MCP.
- Baseline com conflito de git era tratada como vazia e apagada.
- Histórias de mesmo nome em pastas diferentes dividiam a mesma baseline.
- `stress` aceitava endereço de fora que começasse como IP interno, por exemplo `10.empresa.com`.

## 0.3.0

Primeira versão pública, em Node com Playwright.
