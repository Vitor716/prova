# prova

Prova as regras de negócio de uma história **por fora da aplicação**: abre a tela, chama a API e compara o resultado com o que o documento de entendimento pede. Não lê o código, então serve para qualquer linguagem. É um programa só, em Rust, que conversa direto com o Chrome ou o Edge já instalado.

A IA escreve os cenários uma vez. Rodar de novo não gasta token.

![Painel da prova com os defeitos encontrados em projetos públicos](docs/painel.png)

## Se você é um agente de IA

Leia esta parte e mais nada, a não ser que ela mande.

**Para que serve:** decidir se uma regra `RN-xx` está implementada, com evidência. Você escreve o cenário; a ferramenta roda, compara e diz `✓` ou o que falhou.

**As três ferramentas MCP, nesta ordem:**

| Ferramenta | Quando | Devolve |
|---|---|---|
| `regras {entendimento}` | Sempre primeiro | As regras sem cenário e o formato dos cenários |
| `tela {entendimento, passos}` | Só se não souber um rótulo | Campos, botões e opções, no máximo 40 linhas |
| `provar {entendimento, cenarios?, regra?, quais?}` | Com cenários novos, ou para rodar de novo | Só o que falhou e uma linha de resumo |

`entendimento` é o caminho do documento, o código da história (`LOJA-7`) ou, em `provar`, o nome do projeto. `quais` é `todos`, `novos` (criados ou mudados hoje) ou `falhas`.

**Um cenário é um JSON em que cada chave é um passo, na ordem em que foi escrita:**

```json
{
  "regra": "RN-02",
  "cenario": "placa repetida pela tela",
  "dados": { "placa": "@@@#@##" },
  "dado": { "POST /api/carros": { "placa": "{{placa}}", "modelo": "Onix" } },
  "quando": {
    "abrir": "/carros/novo",
    "Placa": "{{placa}}",
    "Cor": "Preto",
    "clicar": "Salvar"
  },
  "entao": {
    "ver": "Placa já cadastrada",
    "GET /api/carros?placa={{placa}}": { "quantidade": 1, "modelo": "Onix" }
  }
}
```

Uma chave com método (`"POST /rota"`) é uma chamada; `abrir`, `clicar` e `ver` fazem o que dizem; qualquer outra chave é o rótulo de um campo da tela. Em `entao`, `"status": 409` confere a última chamada de `quando`. A lista completa está em `regras`. Mande vários em `provar {entendimento, cenarios: [...]}`.

Se o seu cliente MCP ordena as chaves, mande `quando` como lista, um passo por item: `[{"abrir":"/carros/novo"},{"Placa":"X"},{"clicar":"Salvar"}]`. A prova percebe e avisa.

**Como ler a resposta:**

| Veio | Faça |
|---|---|
| `✓ 4 de 4 provadas` | Pronto. Copie a linha no seu resumo |
| `[aceitou o que devia barrar]`, `[erro interno]`, `[resultado diferente]`… | Defeito da aplicação. Corrija o código, não o cenário |
| `REGREDIU (passava desde …)` | Algo que funcionava quebrou. Resolva antes de seguir |
| `[falha intermitente]` | Falhou e depois passou. Avise o usuário; não rode até ficar verde |
| `Confira se a recusa foi pelo motivo da regra` | Acrescente `contem` com a mensagem esperada |
| `aparece duas vezes`, `ordem alfabética` | Use uma lista de passos `[{…},{…}]` |
| `não achei "X" na tela` | Use `tela` para ver os rótulos e corrija o cenário |
| `este documento não é de um projeto cadastrado` | Peça ao usuário os endereços do ambiente de **teste** e rode o comando que ela mostrou |
| `a aplicação não respondeu` | Peça para subir o ambiente. Não é falha da regra |
| `1 cenário alterado` | Um cenário mudou desde a última vez. Diga ao usuário qual e por quê |

**Regras que não se negociam:**

1. O esperado sai do documento, nunca do código.
2. Não afrouxe um cenário para ele passar. Regra ambígua: pergunte ao usuário.
3. Se a regra grava ou impede gravar, confirme com outra consulta.
4. Não abra os prints, o `-provas.md` nem o painel. São para o usuário e gastam o seu contexto.
5. Não marque as caixas de conferência por ele e não edite `prova-baseline.json`.

Sem MCP, o mesmo pelo terminal: `prova regras <doc>`, `prova tela <doc> '[{"abrir":"/rota"}]'`, `prova rodar <doc> --cenarios novos.json`. Saída `0` é provado, `1` é falta prova, `2` é uso errado.

Mais detalhes, só se precisar: [formato dos cenários](docs/cenarios.md) · [prova.yaml](docs/configuracao.md) · [módulos](docs/modulos.md). Para mexer no código da própria prova: [AGENTS.md](AGENTS.md).

## Instalar

Precisa do Chrome ou do Edge já instalado. Nenhum navegador é baixado.

Com o Rust 1.95 ou mais novo, na pasta do projeto:

```powershell
cargo build --release
```

O programa fica em `target/release/prova`. Para usá-lo em qualquer pasta, ponha esse lugar no PATH. Se o Windows reclamar de caminho longo demais, clone em uma pasta curta, como `C:\prova`.

### Conectar na sua IA

| Cliente | Como |
|---|---|
| Claude Code | `prova integrar claude` mostra o comando |
| Codex | `prova integrar codex` mostra o trecho do `config.toml` |
| Antigravity (`agy`) | `prova integrar antigravity` mostra o comando e a opção por repositório |
| Outro cliente MCP | Servidor stdio: comando `prova`, argumento `mcp`. Dê a ele 10 minutos de limite por chamada |

### Fazer os agentes seguirem o fluxo

Sem isto, cada agente decide sozinho se usa a ferramenta. Este comando põe as instruções no `AGENTS.md` do seu repositório, que Codex e Antigravity leem, e liga o `CLAUDE.md` a ele:

```powershell
prova contexto --gravar C:\repos\loja
```

Só o trecho entre as marcas `prova:inicio` e `prova:fim` é da ferramenta; o resto do arquivo fica como você escreveu. Rode de novo para atualizar. Sem `--gravar`, ele só mostra o texto.

## Como funciona

```mermaid
flowchart TD
    A["1. Documento de entendimento<br>regras RN-01, RN-02…"] --> B
    B["2. regras<br>a IA recebe só as regras e o formato"] --> C
    C["3. A IA escreve os cenários<br>uma vez"] --> D
    D{{"4. provar<br>valida, salva e roda sem IA"}}
    D --> E["Tela<br>Chrome ou Edge"]
    D --> F["API<br>HTTP"]
    D --> G["Módulos<br>stress, responsivo, os seus"]
    E & F & G --> H["5. Compara o esperado com o que veio<br>e diz o tipo do defeito"]
    H -->|falhou| I["Roda mais uma vez<br>separa falha certa de intermitente"]
    H -->|passou| J
    I --> J["6. Baseline, documento com prints e painel"]
    J --> K["7. Você confere e marca"]
    J -.->|"só o que falhou"| C
```

## Projetos e baseline

Cada repositório vira um projeto dentro da pasta `projetos/`. O repositório em si não recebe nenhum arquivo.

```powershell
prova projeto loja C:\repos\loja --tela http://localhost:3000 --api http://localhost:8080
```

```text
projetos/loja/
├── prova.yaml              endereços, login e opções
├── prova-baseline.json     o que já passou, desde quando e em que commit
├── prova-painel.html       erros e ganhos do projeto
└── historias/
    ├── LOJA-7-entendimento.md   cópia que acompanha a do repositório
    ├── LOJA-7-cenarios.json     um passo por linha; dá para editar à mão
    ├── LOJA-7-provas.md         o documento que você valida
    └── LOJA-7-provas/           prints, resultado e histórico
```

A baseline cresce sozinha: cada cenário que passa entra nela. Se um deles falhar depois sem ter mudado, sai como `REGREDIU`. Mandar cenários novos **soma**: o de mesmo nome é trocado, e `{regra, cenario, apagar: true}` tira um.

Os seus projetos ficam fora do git por padrão, porque costumam ter endereço interno e print com dado. Só o `projetos/exemplo` é publicado. A pasta é procurada nesta ordem: variável `PROVA_PROJETOS`, ao lado do programa, no código da prova, e por fim `~/.prova/projetos`.

## Rodar tudo ou só uma parte

| Comando | O que roda |
|---|---|
| `prova rodar` | Todos os projetos, ao mesmo tempo |
| `prova rodar loja` | Um projeto |
| `prova rodar loja/LOJA-7` | Uma história |
| `prova rodar LOJA-7 RN-02` | Uma regra |
| `prova rodar loja --novos` | Só o que foi criado ou mudado hoje |
| `prova rodar loja --desde 3d` | O mesmo, desde três dias atrás ou uma data |
| `prova rodar loja --falhas` | Só o que falhou ou ainda não rodou |

Sai com `0`, `1` ou `2`, então serve para o CI. Uma falha que você decidiu aceitar por enquanto deixa de reprovar com `prova baseline loja RN-03 --aceitar`; ela continua aparecendo como conhecida.

## O que você recebe

- **`LOJA-7-provas.md`**: para cada regra, o que foi pedido, o que foi conferido, o passo a passo e os prints. Você marca o que conferiu; a marca some se a regra ou o cenário mudar.
- **`prova-painel.html`**: o que está errado agora, o que já foi corrigido, a carga e as telas, sem IA. `prova painel` junta todos os projetos. Um ponto só conta como corrigido se o **mesmo** cenário falhou e depois passou.
- **`prova relatos`**: o que deu errado na própria ferramenta (cenário que parou, falha intermitente, lentidão, defeito interno), agrupado. Serve para melhorar a prova depois. Fica só na sua máquina. Para anotar algo: `prova relatar "o que aconteceu"`.

## Velocidade

Medido em um Windows 11 com 16 núcleos. "Antes" é a versão 0.3, em Node com Playwright.

| Execução | Antes | Agora |
|---|---|---|
| 1 regra de API | 528 ms | 74 ms |
| 1 regra de tela, abrindo o navegador | 1,5 s | 0,6 s |
| PetClinic inteiro, 12 cenários | 8,7 a 9,7 s | 3,6 a 4,1 s |
| 10.000 cenários de API em 100 histórias | não medido | 5 a 6 s |
| 100 cenários de tela, um por vez | não medido | 19 s |

No MCP o navegador fica aberto entre as chamadas: uma prova de tela leva cerca de 0,17 s e uma de API com 10 cenários, 0,02 s. Oito clientes ao mesmo tempo e 1.000 provas seguidas rodaram sem erro, com 17 MB de memória. Para repetir: `cargo test --release --test estresse -- --ignored --nocapture --test-threads 1`.

## Experimentar

```powershell
prova exemplo
```

Em outro terminal:

```powershell
prova rodar exemplo
```

A RN-03 falha de propósito: a aplicação de exemplo tem um defeito.

## Validada em projetos públicos

A prova foi conferida contra json-server, httpbin, Spring PetClinic e OWASP Juice Shop: 46 cenários com a resposta certa definida por fora, todos iguais ao gabarito. Veja o método e como repetir em [`validacao/`](validacao/README.md).

## Segurança

- **Aponte só para ambiente de teste.** Os cenários gravam dados de verdade.
- Senha e token vêm de variável de ambiente (`${NOME}`) e saem como `•••` nos documentos. Prints mostram a tela como ela é: use dados fictícios.
- O `stress` só roda em `localhost` e rede privada. Outro endereço precisa ser liberado por você no `prova.yaml`.
- Módulo seu é programa que roda na sua máquina. Não rode o `prova.yaml` de alguém em quem você não confia.
- Nada sai da sua máquina além das chamadas à aplicação que você configurou.

## Limites

- **Só prova o que se vê por fora.** Se nenhuma tela ou API mostra o dado, a regra fica como `manual`.
- **Cenário fraco passa.** Compare "o que foi pedido" com "o que foi conferido" antes de marcar.
- **Job ou fila** só se o efeito aparecer numa consulta. Use `ate: 30` para esperar.
- **Não confere aparência.** O `responsivo` vê o que sai da tela, some ou é pequeno demais. Alinhamento e cor você vê no print.
- **O `stress` é simples.** Acha erro sob uso simultâneo; não mede a capacidade da produção.
- Não abre uma segunda aba e não entra em iframe de outro domínio.
- Upload de arquivo (`<input type="file">`) só aceita arquivos dentro da pasta do projeto ou do repositório.
- Uma chamada de API espera no máximo 30 segundos.

## Licença

[MIT](LICENSE)
