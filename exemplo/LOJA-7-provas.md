# LOJA-7 — Provas das regras

**2 de 4 regras provadas.** Compare o que foi pedido com o que aconteceu e marque cada uma.

| Regra | O que garante | Situação |
|---|---|---|
| RN-01 | Cadastrar carro | ✅ provada |
| RN-02 | Não repetir placa | ✅ provada |
| RN-03 | Recusar placa inválida | ❌ não passou |
| RN-04 | Guardar o histórico por 5 anos | 👀 conferir à mão: só aparece depois de 5 anos |

## ✅ RN-01 — Cadastrar carro

**O que foi pedido**

- Dado que a placa não está cadastrada
- Quando preencho placa, modelo e cor e salvo
- Então vejo "Carro cadastrado" e o carro fica gravado

### Cenário: Cadastro pela tela

**O que foi conferido**

- ✅ Aparece "Carro cadastrado"
- ✅ GET /api/carros?placa=UDR8W95: contém {"modelo":"Onix","cor":"Preto"}, 1 na lista

**O que aconteceu**

1. Abrir /carros/novo
2. Preencher Placa com UDR8W95
3. Preencher Modelo com Onix
4. Escolher Preto em Cor
5. Clicar em Salvar
6. Chamar GET /api/carros?placa=UDR8W95

````text
GET /api/carros?placa=UDR8W95

HTTP 200
[
  {
    "id": 1,
    "placa": "UDR8W95",
    "modelo": "Onix",
    "cor": "Preto"
  }
]
````


Antes de confirmar:

![RN-01](<LOJA-7-provas/RN-01-1-antes.png>)

Resultado:

![RN-01](<LOJA-7-provas/RN-01-1-depois.png>)

Executado em 14/12/2026, 16:30.

- [ ] Conferi: o que aconteceu é o que a regra pede <!-- RN-01:2e17a1e62f56 -->

## ✅ RN-02 — Não repetir placa

**O que foi pedido**

- Dado um Onix já cadastrado
- Quando cadastro um Gol com a mesma placa
- Então vejo "Placa já cadastrada" e só o Onix continua gravado

### Cenário: Mesma placa, outro modelo

**O que foi conferido**

- ✅ Aparece "Placa já cadastrada"
- ✅ GET /api/carros?placa=BBF3F88: contém {"modelo":"Onix"}, não contém {"modelo":"Gol"}, 1 na lista

**O que aconteceu**

1. Chamar POST /api/carros

````text
POST /api/carros
{
  "placa": "BBF3F88",
  "modelo": "Onix"
}

HTTP 201
{
  "id": 2,
  "placa": "BBF3F88",
  "modelo": "Onix",
  "token": "•••"
}
````

2. Abrir /carros/novo
3. Preencher Placa com BBF3F88
4. Preencher Modelo com Gol
5. Clicar em Salvar
6. Chamar GET /api/carros?placa=BBF3F88

````text
GET /api/carros?placa=BBF3F88

HTTP 200
[
  {
    "id": 2,
    "placa": "BBF3F88",
    "modelo": "Onix"
  }
]
````


Antes de confirmar:

![RN-02](<LOJA-7-provas/RN-02-1-antes.png>)

Resultado:

![RN-02](<LOJA-7-provas/RN-02-1-depois.png>)

Executado em 14/12/2026, 16:30.

- [ ] Conferi: o que aconteceu é o que a regra pede <!-- RN-02:9c0a17c734a2 -->

## ❌ RN-03 — Recusar placa inválida

**O que foi pedido**

- Quando envio a placa "12" pela API
- Então recebo 422 e nada é gravado

### Cenário: Placa curta

**O que foi conferido**

- ❌ POST /api/carros: status 422 → **aceitou o que devia barrar**: status 201
- ❌ GET /api/carros?placa=12: 0 na lista → **resultado diferente**: 1 na lista

**O que aconteceu**

1. Chamar POST /api/carros

````text
POST /api/carros
{
  "placa": "12",
  "modelo": "Uno"
}

HTTP 201
{
  "id": 3,
  "placa": "12",
  "modelo": "Uno",
  "token": "•••"
}
````

2. Chamar GET /api/carros?placa=12

````text
GET /api/carros?placa=12

HTTP 200
[
  {
    "id": 3,
    "placa": "12",
    "modelo": "Uno"
  }
]
````


Executado em 14/12/2026, 16:30.

## 👀 RN-04 — Guardar o histórico por 5 anos

**O que foi pedido**

- Então o registro não pode ser apagado antes de 5 anos

**Sem evidência:** conferir à mão: só aparece depois de 5 anos.

- [ ] Conferi à mão <!-- RN-04:cdc9a6030432 -->
