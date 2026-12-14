# prova

Prova as regras de negócio de uma história **por fora da aplicação**: abre a tela, chama a API e compara o resultado com o que o documento de entendimento pede. Não lê o código, então serve para qualquer linguagem.

![Painel da prova com os defeitos encontrados em projetos públicos](docs/painel.png)

## Como funciona

```mermaid
flowchart TD
    A["1. Documento de entendimento<br>regras RN-01, RN-02…"] --> B
    B["2. regras<br>a IA recebe só as regras e o formato"] --> C
    C["3. A IA escreve os cenários<br>uma vez, em YAML"] --> D
    D{{"4. provar<br>valida, salva e roda sem IA"}}
    D --> E["Tela<br>Chrome ou Edge"]
    D --> F["API<br>HTTP"]
    D --> G["Módulos<br>stress, responsivo, os seus"]
    E & F & G --> H["5. Compara o esperado com o que veio<br>e diz o tipo do defeito"]
    H -->|falhou| I["Roda mais uma vez<br>separa falha certa de intermitente"]
    H -->|passou| J
    I --> J["6. Documento com prints, histórico e painel"]
    J --> K["7. Você confere e marca"]
    J -.->|"só o que falhou"| C
```

A IA participa dos passos 2 e 3. Do 4 em diante é tudo determinístico: rodar de novo não gasta token.

## Instalar

Precisa de Node 20 ou mais novo e de Chrome ou Edge já instalado. Nenhum navegador é baixado.

```powershell
npm install
```

Conecte ao Claude Code, trocando pelo caminho onde você deixou a pasta:

```powershell
claude mcp add --scope user prova -- node C:\ferramentas\prova\src\cli.mjs mcp
```

No Codex, em `~/.codex/config.toml`:

```toml
[mcp_servers.prova]
command = "node"
args = ['C:\ferramentas\prova\src\cli.mjs', "mcp"]
```

## Configurar

Crie um `prova.yaml` na pasta dos entendimentos, ou em qualquer pasta acima dela:

```yaml
tela: http://localhost:3000
api: http://localhost:8080
```

Opcionais:

```yaml
nome: minha-api          # como o projeto aparece no painel
apis:                    # outras APIs da mesma história: {api: "POST usuario:/auth"}
  usuario: http://localhost:8082
cabecalhos: { Authorization: "Bearer ${PROVA_TOKEN}" }   # vai em toda chamada de api
login:                                                   # roda uma vez por execução
  - abrir: /entrar
  - preencher: { Usuário: teste, Senha: "${PROVA_SENHA}" }
  - clicar: Entrar
  - ver: Início
ocultar: [cpf, cnpj]     # campos JSON que saem como ••• no documento
espera: 5                # segundos para algo aparecer
navegador: msedge        # padrão: chrome, depois msedge
visivel: true            # mostra o navegador trabalhando
idioma: en-US            # idioma do navegador; padrão: pt-BR
repetir: false           # não roda de novo o que falhou
modulos: [./meu-modulo.mjs]          # módulos seus
permitir_carga: [teste.empresa.com]  # libera stress fora da máquina e da rede privada
```

Login por token e preparos que se repetem:

```yaml
cabecalhos: { Authorization: "Bearer {{token}}" }
login:
  - api: POST usuario:/auth
    corpo: { email: teste@lab.test, senha: "${PROVA_SENHA}" }
  - guardar: { token: accessToken }
blocos:                  # no cenário: {usar: cliente} ou {usar: cliente, como: B}
  cliente:
    dados: { cpf: <cpf> }
    passos:
      - api: POST /clientes
        corpo: { nome: Teste, cpf: "{{cpf}}" }
      - guardar: { cliente: id }
```

`${NOME}` vem de variável de ambiente. **Aponte só para ambiente de teste**: os cenários gravam dados de verdade.

## Usar

1. Rode a sua skill de entendimento. As regras precisam estar assim:

   ```md
   ### RN-02 — Não repetir placa
   - Dado um Onix já cadastrado
   - Quando cadastro um Gol com a mesma placa
   - Então vejo "Placa já cadastrada" e só o Onix continua gravado
   ```

   Também aceita `### LOJA-7-RN-02 — ...` e regras em lista ou tabela.

2. Com a aplicação no ar, peça ao Claude:

   ```text
   Use a prova em C:\vault\LOJA-7-entendimento.md
   ```

3. Abra `LOJA-7-provas.md` e marque o que conferiu.

Para rodar de novo sem gastar token nenhum:

```powershell
node C:\ferramentas\prova\src\cli.mjs rodar C:\vault\LOJA-7-entendimento.md
```

Uma pasta no lugar do arquivo roda todos os entendimentos dela. Sai com `0` se tudo passou, `1` se falta prova e `2` se houve erro de uso, então serve para o CI.

## O que dá para conferir

| No `entao` | Passa quando |
|---|---|
| `ver: "texto"` / `nao_ver: "texto"` | O texto aparece, ou não aparece, na tela |
| `valor: { Nome: Ana }` | O campo tem esse valor |
| `barrado: Data` | O próprio navegador não deixou enviar por causa desse campo |
| `resposta: {...}` | A última chamada de API veio como pedido |
| `api: GET /rota` + conferência | Uma nova consulta confirma o resultado |

Em `resposta` e `api`:

| Conferência | Exemplo |
|---|---|
| `status` | `409` ou `[400, 409]` |
| `contem`, `nao_contem` | `"texto"` ou `{ status: ABERTO }` |
| `todos` | `{ uf: PE }`: todos os itens da lista. Lista vazia não passa |
| `ordem` | `nome` ou `-valor` |
| `quantidade` | `3` |
| `cabecalhos_recebidos` | `{ Location: /carros }` |
| `em` | `dados.itens`, o caminho da lista |

No lugar de um valor, `<texto>`, `<numero>`, `<data>` e `<uuid>` conferem só o tipo.

A prova desconfia de si mesma em três casos:

- **Recusou, mas por quê?** Se o cenário só confere o status, ela mostra a mensagem que a aplicação deu. Um 400 por outro motivo não prova a regra.
- **Deu erro e ninguém conferiu.** Uma chamada do `quando` que falha sem o cenário esperar aparece como a causa.
- **Falhou só uma vez.** Ela roda de novo; se passar, sai como **falha intermitente**. Aceitar o que devia barrar não se repete: uma vez já é defeito.

## Ver os erros e os ganhos

Cada execução atualiza o `prova-painel.html`, ao lado do `prova.yaml`. Para juntar vários projetos:

```powershell
node C:\ferramentas\prova\src\cli.mjs painel C:\vault
```

A página funciona do celular ao monitor largo. Ela mostra o que está errado agora, o que já foi corrigido, a carga, as telas e todas as regras. É montada a partir dos arquivos de resultado, sem IA.

- **Ponto pego**: um cenário que chegou ao fim e deu resultado errado. Nos módulos, cada conferência conta.
- **Corrigido**: o mesmo cenário falhou e depois passou. Se a regra ou o cenário mudou no meio, não conta. Falha intermitente precisa passar três vezes seguidas.
- **Não chegou ao fim**: fica separado, porque pode ser o ambiente ou o próprio cenário.
- Para uma regra aparecer primeiro, escreva `- Gravidade: alta` nela.

## Módulos

Um módulo entra no lugar do `quando`. Dois já vêm prontos:

```yaml
- regra: RNF-01
  cenario: 30 pessoas por 10 segundos
  stress: { api: GET /carros, pessoas: 30, segundos: 10, p95: 500 }

- regra: RN-02
  cenario: dez iguais ao mesmo tempo gravam só um
  dados: { placa: "@@@#@##" }
  stress: { api: POST /carros, corpo: { placa: "{{placa}}" }, pessoas: 10, vezes: 10, aceita: [201, 409], sucessos: 1 }
  entao:
    - { api: "GET /carros?placa={{placa}}", quantidade: 1 }

- regra: RNF-02
  cenario: tela de cadastro
  responsivo: { abrir: /carros/novo, larguras: [360, 768, 1280] }
```

Sem `abrir`, o `responsivo` mede a tela em que os passos de `dado` pararam: depois de entrar, fechar um aviso ou abrir um menu.

Para criar outro, escreva um arquivo e liste em `modulos:`. Não precisa mexer na ferramenta:

```js
export default {
  nome: "cabecalhos",                                  // a chave usada no cenário
  guia: 'cabecalhos: "/rota". Confere os cabeçalhos de segurança.', // o que a IA lê
  async rodar(rota, { requisicao, conferir, registrar }) {
    const { url, opcoes } = requisicao({ api: `GET ${rota}` });     // já com login
    const r = await fetch(url, opcoes);
    registrar(`Chamar ${rota}`, `HTTP ${r.status}`);
    conferir("Tem X-Content-Type-Options", r.headers.get("x-content-type-options") ? null : "não veio", "configuração insegura");
  },
};
```

`conferir(texto, problema, tipo)`: sem `problema`, passou. Também há `pagina` e `foto` (com `tela: true`), `medir`, `preencher` e `validar(valor, erro)`. O resultado aparece sozinho no documento e no painel. Módulo é código que roda na sua máquina: liste só arquivos em que você confia.

## O que ela cria, ao lado do entendimento

| Arquivo | Para que serve |
|---|---|
| `LOJA-7-cenarios.yaml` | Os cenários. Dá para ler e editar à mão |
| `LOJA-7-provas.md` | O documento que você valida |
| `LOJA-7-provas/` | Os prints, o último resultado e o histórico |

## Ajuste na skill de entendimento

```text
Cada critério de aceite vira uma regra, neste formato:

### RN-01 — nome curto da regra
- Dado ...
- Quando ...
- Então ...

O Então precisa ser visível por fora: texto na tela, resposta da API ou dado
que uma consulta devolve. Nunca renumere uma regra depois de aprovada.
```

## Por que gasta pouco

- São só 3 ferramentas, com descrições curtas.
- `regras` devolve as regras, não o documento inteiro.
- `tela` devolve só campos e botões, no máximo 40 linhas.
- `provar` devolve só o que falhou. O documento e os prints vão para o disco.
- Corrigir um cenário reenvia só aquela regra.

## Validada em projetos públicos

A prova foi conferida contra json-server, httpbin, Spring PetClinic e OWASP Juice Shop: 46 cenários com a resposta certa definida por fora. Os erros da própria ferramenta que apareceram ali viraram testes em [`test/afinacao.test.mjs`](test/afinacao.test.mjs). Veja o método, os resultados e como repetir em [`validacao/`](validacao/README.md).

## Limites

- **Só prova o que se vê por fora.** Se nenhuma tela ou API mostra o dado, a regra fica como `manual`, para você conferir.
- **Job ou fila** só se o efeito aparecer numa consulta. Use `ate: 30` para esperar.
- **Não confere aparência.** O `responsivo` vê o que sai da tela, fica escondido ou é pequeno demais. Coluna sobreposta, alinhamento e cor você vê no print.
- **O `stress` é simples.** Serve para achar erro sob uso simultâneo na sua máquina, não para medir a capacidade da produção.
- **Cenário fraco passa.** Compare o "foi pedido" com o "foi conferido" antes de marcar.
- **Prints mostram a tela como ela é.** `ocultar` só vale para texto; use dados fictícios.
- Sua marcação some se a regra ou o cenário mudar, ou se a prova deixar de passar.
- Não abre uma segunda aba, não faz upload e não entra em iframe.

## Exemplo

```powershell
node exemplo/app.mjs
```

Em outro terminal:

```powershell
node src/cli.mjs rodar exemplo/LOJA-7-entendimento.md
```

A RN-03 falha de propósito: a aplicação de exemplo tem um defeito.
