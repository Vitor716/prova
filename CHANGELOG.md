# Mudanças

## 1.0.0

Reescrita em Rust. Não precisa mais de Node nem de Playwright.

### Novo
- Formato simples dos cenários: um JSON em que cada chave é um passo, como `{"abrir": "/carros/novo", "Placa": "X", "clicar": "Salvar"}`. O formato antigo, de lista de passos, continua valendo, e um vira o outro sem mudar a assinatura.
- Cenários gravados em `HISTORIA-cenarios.json`, um passo por linha. Quem já tem `.yaml` continua nele.
- Chave repetida no mesmo objeto é recusada, em vez de apagar um passo em silêncio. Chaves que chegam em ordem alfabética, como faz o Antigravity, também.
- Um campo de lista se preenche como um de texto: `"Cor": "Preto"`.
- Pasta `projetos/`, um projeto por repositório, com baseline que cresce a cada cenário e acusa regressão.
- Rodar por partes: projeto, história, regra, `--novos`, `--falhas` e `--desde`. Projetos diferentes rodam ao mesmo tempo.
- `prova relatos` junta o que deu errado na própria ferramenta.
- `prova contexto --gravar` ensina os agentes de IA de um repositório a usar a prova.
- Uso completo pelo terminal, para agentes sem MCP: `prova tela` e `prova rodar --cenarios`.
- Módulo seu pode ser um programa em qualquer linguagem.
- `tela` mostra as opções dos campos de escolha.

### Mudou
- Mandar cenários agora **soma** aos da regra; antes trocava todos. Para tirar um, use `apagar: true`.
- Cenários novos vão para `.json`, não `.yaml`.
- `modulos` no `prova.yaml` passou de lista de arquivos `.mjs` para `nome: {comando, guia}`.
- A resposta do MCP tem tamanho máximo.

### Corrigido antes de publicar, na revisão do código
Casos em que a prova ficaria verde sem ter provado:
- `nao_contem` passava quando a API devolvia erro, quando o caminho em `em` não existia ou quando esperava JSON em uma resposta que não era JSON.
- `responsivo` aprovava uma página de erro (inclusive vinda do `dado`).
- Uma parte `manual` escondia a falha de um cenário da mesma regra.
- Regra inexistente em um projeto inteiro saía com 0.
- Um defeito interno no meio de um projeto sumia do resumo.
- Tipos inválidos em conferências (`cabecalhos_recebidos`, `ordem`, `ate`, etc.) e em `stress` (`p95`, `sucessos`, `aceita`, `erros`) eram ignorados em silêncio.
- Texto dentro de elemento oculto (`display:none` ou `visibility:hidden`) podia passar em `ver`.

Outros:
- Bloco que chama a si mesmo derrubava o servidor MCP.
- Baseline com conflito de git era tratada como vazia e apagada; cache da baseline agora é limpo ao gravar.
- Histórias de mesmo nome em pastas diferentes dividiam a mesma baseline.
- `stress` aceitava endereço de fora que começasse como IP interno (ex. `10.empresa.com`) e não expandia `{{variável}}` na rota sem `corpo`.
- Apagar o último cenário de uma regra agora limpa também baseline, `resultados.json`, prints e pontos em aberto no painel.
- `com_repeticao` checa todas as conferências antes de repetir, `resposta` sem chamada prévia não vira `erro interno`, e login em várias etapas expande cabeçalhos do passo.
- Workflow de publicação agora só cria a release depois que todos os sistemas passam nos testes e no clippy.
- No Linux, a thread auxiliar que mantém o Chrome vivo agora encerra junto com o navegador, sem vazar em sessões longas de MCP.
- O painel HTML diferencia visualmente falhas aceitas (`prova baseline --aceitar`) com a etiqueta `aceita por enquanto`.
- `valor` agora confere caixas de marcar (`true`/`false`), campos de arquivo aceitam arquivos do projeto ou do repositório, e a tela alcança elementos em `iframe` do mesmo domínio.

## 0.3.0

Primeira versão pública, em Node com Playwright.
