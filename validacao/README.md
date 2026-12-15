# Validação em projetos públicos

Uma ferramenta de prova pode errar de dois jeitos: acusar o que está certo ou, pior, aprovar o que está errado. Para medir isso, ela roda contra projetos conhecidos e o resultado é comparado com um [gabarito](gabarito.yaml), feito com a documentação e chamadas diretas com `curl` e `fetch`.

| Projeto | Por que foi escolhido | Cenários | Iguais ao gabarito |
|---|---|---|---|
| [json-server](https://github.com/typicode/json-server) `89a34a4` | API REST com filtros, ordem e paginação documentados | 11 | 11 |
| [httpbin](https://github.com/postmanlabs/httpbin) `2c4572b` | Espelho: devolve exatamente o que recebeu | 11 | 11 |
| [Spring PetClinic](https://github.com/spring-projects/spring-petclinic) `3be767b` | Formulários e validação em tela | 12 | 12 |
| [OWASP Juice Shop](https://github.com/juice-shop/juice-shop) 19.2.1 | Vulnerável de propósito, com a lista dos defeitos publicada | 12 | 12 |

Resultado de 14/12/2026 com a versão 1.0, em Rust, no Windows 11. A 0.3, em Node, deu o mesmo.

## O que estava errado na prova e foi corrigido

A primeira rodada, ainda na versão 0.3, teve 5 divergências. As duas primeiras são as graves: a regra passou sem ter sido testada.

| O que aconteceu | Correção |
|---|---|
| JSON quebrado de propósito chegava consertado à aplicação | Texto vai byte a byte |
| "E-mail vazio" foi aprovado, mas a recusa era por e-mail repetido | A prova mostra o motivo da recusa quando o cenário não o confere |
| Clicou em "dismiss cookie message" no lugar de "Dismiss" | O texto escrito no botão vale mais que um pedaço do nome de outro |
| Data barrada pelo próprio navegador aparecia só como "não apareceu" | Conferência `barrado` |
| Falha que vai e volta aparecia como falha comum | Segunda tentativa e o tipo "falha intermitente" |

As rodadas seguintes mostraram mais: o `@` de e-mails virava letra, campo de texto em caixa grande era acusado de pequeno, e link coberto por uma janela entrava na conta.

## O que o gabarito corrigiu em nós

- **Perda de gravação no json-server.** A prova acusou falha intermitente ao apagar um post recém-criado. Um script separado, só com `fetch`, confirmou: depois de um período parado, 14 de 120 posts respondidos com 201 não existiam mais. O gabarito, que dizia "passa", virou "intermitente".
- **Filtro `id:in=1,3` do json-server** devolve lista vazia, embora esteja no README do projeto.

"Falha" aqui é em relação à regra escrita no documento. Algumas regras, como responder 404 em vez de 500, são leitura nossa, e cada uma cita a fonte.

## Repetir

> O Juice Shop é vulnerável de propósito. Rode só na sua máquina, sem expor a porta na rede.

Suba cada projeto do zero, nas portas abaixo, e rode da raiz do repositório:

| Projeto | Porta | Dados |
|---|---|---|
| json-server | 19001 | `db.json` abaixo |
| juice-shop | 19002 | os que já vêm com ele |
| httpbin | 19003 | nenhum |
| petclinic | 19004 | os que já vêm com ele |

```json
{"posts":[{"id":"1","title":"a title","views":100},{"id":"2","title":"another title","views":200},{"id":"3","title":"Hello world","views":50}],"comments":[{"id":"1","text":"a comment about post 1","postId":"1"},{"id":"2","text":"another comment about post 1","postId":"1"}],"profile":{"name":"typicode"}}
```

```powershell
prova rodar validacao
cargo test --release --test gabarito -- --ignored --nocapture
```

O primeiro comando sai com `1`, porque os projetos têm defeitos. O segundo passa se a prova concordou com o gabarito em tudo.
