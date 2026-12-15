# Formato dos cenários

Um cenário é um JSON em que **cada chave é um passo**, na ordem em que foi escrita. Ficam em `HISTORIA-cenarios.json`, ao lado do documento, e dá para editar à mão.

```json
[
  {
    "regra": "RN-01",
    "cenario": "cadastro pela tela",
    "dados": { "placa": "@@@#@##" },
    "quando": {
      "abrir": "/carros/novo",
      "Placa": "{{placa}}",
      "Modelo": "Onix",
      "Cor": "Preto",
      "Aceito os termos": true,
      "clicar": "Salvar"
    },
    "entao": {
      "ver": "Carro cadastrado",
      "GET /api/carros?placa={{placa}}": { "quantidade": 1, "modelo": "Onix" }
    }
  },
  {
    "regra": "RN-03",
    "cenario": "placa curta",
    "quando": { "POST /api/carros": { "placa": "12", "modelo": "Uno" } },
    "entao": {
      "status": 422,
      "mensagem": "Placa inválida",
      "GET /api/carros?placa=12": { "quantidade": 0 }
    }
  },
  {
    "regra": "RN-04",
    "manual": "só aparece depois de 5 anos"
  }
]
```

| Parte | Para quê |
|---|---|
| `regra` | Precisa existir no documento |
| `cenario` | Nome único dentro da regra |
| `dados` | Valor novo a cada execução; use como `{{placa}}` |
| `dado` | Preparo. Qualquer erro aqui para o cenário |
| `quando` | O que a pessoa faz |
| `entao` | O que tem que acontecer |
| `manual` | Regra que não dá para ver por fora, com o motivo |

Uma regra pode ter vários cenários e uma parte `manual`. Se um cenário falhar, a regra falha.

## Em `dado` e `quando`

| Chave | Faz |
|---|---|
| `"abrir": "/rota"` | Abre a tela |
| `"clicar": "Salvar"` | Clica pelo texto do botão ou link |
| `"Rótulo": "valor"` | Preenche o campo, escolhe na lista ou envia um arquivo (da pasta do projeto ou do repositório) |
| `"Rótulo": true` | Marca a caixa |
| `"POST /rota": { … }` | Chama a API com esse corpo. `"GET /rota": null` chama sem corpo |
| `"guardar": { "id": "dados.id" }` | Guarda um valor da última resposta para usar como `{{id}}` |
| `"usar": "cliente"` | Roda um preparo do `prova.yaml`. `"cliente como B"` põe `B` no fim dos nomes |

Campo sem rótulo: `"css=#email": "ana@lab.test"`. Outra API do projeto: `"POST usuario:/auth"`. Com uma chamada só, `quando` pode ser só o texto: `"quando": "GET /carros"`.

Para cabeçalho ou formulário, a chamada se escreve por extenso:

```json
"quando": { "api": "POST /login", "formulario": { "usuario": "ana" }, "cabecalhos": { "Authorization": null } }
```

`null` tira um cabeçalho que o `prova.yaml` põe em toda chamada. Texto em `corpo` vai byte a byte, para mandar de propósito um JSON quebrado.

## Em `entao`

| Chave | Passa quando |
|---|---|
| `"ver": "texto"` / `"nao_ver": "texto"` | O texto aparece, ou não aparece. `nao_ver` sozinho não é aceito |
| `"barrado": "Data"` | O próprio navegador não deixou enviar por causa desse campo |
| `"status": 409` | A última chamada de `quando` veio com esse status. Aceita lista: `[400, 409]` |
| `"GET /rota": { … }` | Uma nova consulta confirma. `"GET /rota": 404` confere só o status |
| Outra chave | Campo da resposta, se `quando` terminou numa chamada. Campo da tela, se terminou na tela |

`status` e os campos soltos valem sempre para a última chamada de `quando`, mesmo escritos depois de um `GET`.

Na resposta e no `GET`, além dos campos:

| Chave | Exemplo |
|---|---|
| `quantidade` | `3` |
| `contem`, `nao_contem` | `"texto"` ou `{ "status": "ABERTO" }` |
| `todos` | `{ "uf": "PE" }`: todos os itens da lista. Lista vazia não passa |
| `ordem` | `"nome"` ou `"-valor"` |
| `em` | `"dados.itens"`, o caminho da lista. Se não existir, falha |
| `cabecalhos_recebidos` | `{ "Location": "/carros" }`; `null` confere que não veio |
| `ate` | Só no `GET`: espera até tantos segundos, para job ou fila |

Um campo da resposta com um desses nomes vai dentro de `contem`: `"contem": { "quantidade": 2 }`. No lugar de um valor, `<texto>`, `<numero>`, `<data>` e `<uuid>` conferem só o tipo.

Sem `status`, uma resposta de erro não prova nada: com 500 a conferência sempre falha, e com 400 a 499 ela só passa se a mensagem bater.

## Repetir um passo

Um objeto não pode ter a mesma chave duas vezes, e a prova recusa se tiver. Para repetir, use uma lista no valor ou uma lista de passos:

```json
"quando": { "abrir": "/pedido", "clicar": ["Adicionar", "Adicionar", "Fechar pedido"] }
"quando": [{ "Quantidade": "1", "clicar": "Salvar" }, { "Quantidade": "2", "clicar": "Salvar" }]
```

Alguns clientes de IA, como o Antigravity, mandam as chaves em ordem alfabética. Quando isso mudaria a ordem dos passos, a prova avisa e pede a lista.

## Dados gerados

`@` vira letra, `#` vira número. `<cpf>`, `<cnpj>`, `<cpf-mascara>` e `<cnpj-mascara>` geram documentos fictícios com dígito certo. `<hoje>`, `<hoje+3>`, `<hoje-1>` e `<mes>` geram datas.

## Somar, trocar e tirar

Mandar cenários soma aos que já existem. O de mesmo nome na mesma regra é trocado, e aparece como `1 cenário alterado`. Para tirar: `{ "regra": "RN-01", "cenario": "nome", "apagar": true }`.

## O formato antigo

A lista de passos de antes continua valendo, em JSON ou YAML, e um formato vira o outro sem mudar o resultado:

```yaml
- regra: RN-03
  cenario: placa curta
  quando:
    - api: POST /api/carros
      corpo: { placa: "12" }
  entao:
    - resposta: { status: 422 }
```

Quem já tem `HISTORIA-cenarios.yaml` continua nele.

## Quando a prova desconfia

- **Recusou, mas por quê?** Se o cenário só confere o status, ela mostra a mensagem da aplicação. Um 400 por outro motivo não prova a regra.
- **Deu erro e ninguém conferiu.** Uma chamada do `quando` que falha sem o cenário esperar aparece como a causa.
- **Falhou só uma vez.** Ela roda de novo; se passar, sai como falha intermitente. Aceitar o que devia barrar não se repete: uma vez já é defeito.
- **O cenário mudou.** Aparece como alterado, para ninguém afrouxar uma conferência em silêncio.

## Tipos de falha

Do mais grave para o menos: mostrou o que não devia · aceitou o que devia barrar · barrou o que devia aceitar · erro interno · não aguentou a carga · falha intermitente · ficou lento · quebrou a tela · resultado diferente.
