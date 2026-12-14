# Formato dos cenários

Os cenários ficam em `HISTORIA-cenarios.yaml`. A IA manda o mesmo conteúdo em JSON pela ferramenta `provar`.

```yaml
- regra: RN-01                      # precisa existir no documento
  cenario: dados completos          # nome único dentro da regra
  dados: { placa: "@@@#@##" }       # valor novo a cada execução; use {{placa}}
  dado:                             # preparo; qualquer erro aqui para o cenário
    - abrir: /carros/novo
  quando:
    - preencher: { Placa: "{{placa}}", Modelo: Onix }
    - escolher: { Cor: Preto }
    - clicar: Salvar
  entao:
    - ver: Carro cadastrado
    - api: GET /api/carros?placa={{placa}}
      quantidade: 1
      contem: { modelo: Onix }

- regra: RN-04
  manual: só aparece depois de 5 anos   # regra que não dá para ver por fora
```

Uma regra pode ter vários cenários e, ao mesmo tempo, uma parte `manual`. Se um cenário falhar, a regra falha; a parte manual não esconde isso.

## Regras no documento

```md
### RN-02 — Não repetir placa
- Dado um Onix já cadastrado
- Quando cadastro um Gol com a mesma placa
- Então vejo "Placa já cadastrada" e só o Onix continua gravado
```

Também aceita `### LOJA-7-RN-02 — …`, `RNF-01` e regras em lista ou tabela. `- Gravidade: alta` põe a regra no topo do painel. Nunca renumere uma regra depois de aprovada.

## Passos

| Passo | O que faz |
|---|---|
| `abrir: /rota` | Abre a tela |
| `clicar: Salvar` | Clica pelo texto do botão ou link |
| `preencher: { Rótulo: valor }` | Escreve no campo. Data no formato `2026-12-31` |
| `escolher: { Rótulo: opção }` | Escolhe em uma lista |
| `marcar: Rótulo` | Marca a caixa |
| `api: POST /rota` | Chama a API, com `corpo` ou `formulario` e, se quiser, `cabecalhos`. `null` tira um cabeçalho |
| `guardar: { id: dados.id }` | Guarda um valor da última resposta para usar como `{{id}}` |
| `usar: bloco` | Roda um preparo do `prova.yaml`. Com `como: B`, os nomes ganham `B` no fim |

Elemento sem rótulo: `css=#id`. Outra API do projeto: `POST usuario:/auth`. Texto em `corpo` vai byte a byte, para dar de propósito um JSON quebrado.

## Conferências, só em `entao`

| Conferência | Passa quando |
|---|---|
| `ver: texto` / `nao_ver: texto` | O texto aparece, ou não aparece. `nao_ver` sozinho não é aceito |
| `valor: { Nome: Ana }` | O campo tem esse valor |
| `barrado: Data` | O próprio navegador não deixou enviar por causa desse campo |
| `resposta: {…}` | A última chamada de API veio como pedido |
| `api: GET /rota` + conferência | Uma nova consulta confirma. `ate: 30` espera até 30 segundos |

Em `resposta` e `api`:

| Campo | Exemplo |
|---|---|
| `status` | `409` ou `[400, 409]` |
| `contem`, `nao_contem` | `texto` ou `{ status: ABERTO }` |
| `todos` | `{ uf: PE }`: todos os itens da lista. Lista vazia não passa |
| `ordem` | `nome` ou `-valor` |
| `quantidade` | `3` |
| `cabecalhos_recebidos` | `{ Location: /carros }`; `null` confere que não veio |
| `em` | `dados.itens`, o caminho da lista. Se não existir, falha |

No lugar de um valor, `<texto>`, `<numero>`, `<data>` e `<uuid>` conferem só o tipo.

Sem `status`, uma resposta de erro não prova nada: com 500 a conferência sempre falha, e com 400 a 499 ela só passa se `contem` bater.

## Dados gerados

`@` vira letra, `#` vira número. `<cpf>`, `<cnpj>`, `<cpf-mascara>` e `<cnpj-mascara>` geram documentos fictícios com dígito certo. `<hoje>`, `<hoje+3>`, `<hoje-1>` e `<mes>` geram datas.

## Quando a prova desconfia

- **Recusou, mas por quê?** Se o cenário só confere o status, ela mostra a mensagem da aplicação. Um 400 por outro motivo não prova a regra.
- **Deu erro e ninguém conferiu.** Uma chamada do `quando` que falha sem o cenário esperar aparece como a causa.
- **Falhou só uma vez.** Ela roda de novo; se passar, sai como falha intermitente. Aceitar o que devia barrar não se repete: uma vez já é defeito.
- **O cenário mudou.** Aparece como alterado, para ninguém afrouxar uma conferência em silêncio.

## Tipos de falha

Do mais grave para o menos: mostrou o que não devia · aceitou o que devia barrar · barrou o que devia aceitar · erro interno · não aguentou a carga · falha intermitente · ficou lento · quebrou a tela · resultado diferente.
