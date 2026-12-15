# LOJA-7 — Entendimento

## Resumo
Texto longo do entendimento, que a ferramenta não devolve para a IA.

## Critérios de aceite

### RN-01 — Cadastrar carro
- Dado que a placa não está cadastrada
- Quando preencho placa, modelo e cor e salvo
- Então vejo "Carro cadastrado" e o carro fica gravado

### RN-02 — Não repetir placa
- Dado um Onix já cadastrado
- Quando cadastro um Gol com a mesma placa
- Então vejo "Placa já cadastrada" e só o Onix continua gravado

### RN-03 — Recusar placa inválida
- Quando envio a placa "12" pela API
- Então recebo 422 e nada é gravado

### RN-04 — Guardar o histórico por 5 anos
- Então o registro não pode ser apagado antes de 5 anos

## Riscos
Nenhum.
