# prova.yaml

`prova projeto` cria o arquivo com o mínimo. Os passos de `login` e `blocos` se escrevem como nos [cenários](cenarios.md): cada chave é um passo. Um `prova.yaml` em qualquer pasta acima do documento também vale.

```yaml
nome: loja
repositorio: C:\repos\loja
tela: http://localhost:3000
api: http://localhost:8080        # sem ele, usa o mesmo endereço da tela
```

Opcionais:

```yaml
apis:                              # outras APIs: {api: "POST usuario:/auth"}
  usuario: http://localhost:8082
cabecalhos: { Authorization: "Bearer ${PROVA_TOKEN}" }   # vai em toda chamada de api
login:                             # roda uma vez por execução; tela e API usam a mesma sessão
  abrir: /entrar
  Usuário: teste
  Senha: "${PROVA_SENHA}"
  clicar: Entrar
  ver: Início                      # espera a tela de dentro aparecer
ocultar: [cpf, cnpj]               # campos JSON que saem como ••• no documento
espera: 5                          # segundos para algo aparecer na tela
paralelo: 4                        # cenários ao mesmo tempo; padrão 1. Só se eles não dividem dados
repetir: false                     # não roda de novo o que falhou
navegador: msedge                  # ou chrome, chromium, ou o caminho do programa
visivel: true                      # mostra o navegador trabalhando
idioma: en-US                      # padrão pt-BR
permitir_carga: [teste.empresa.com]  # libera stress fora da máquina e da rede privada
modulos:                           # veja docs/modulos.md
  cabecalhos: { comando: python cabecalhos.py, guia: 'cabecalhos: "/rota". Confere os cabeçalhos de segurança.' }
```

Login por token e preparos que se repetem:

```yaml
cabecalhos: { Authorization: "Bearer {{token}}" }
login:
  "POST usuario:/auth": { email: teste@lab.test, senha: "${PROVA_SENHA}" }
  guardar: { token: accessToken }
blocos:                            # no cenário: "usar": "cliente" ou "usar": "cliente como B"
  cliente:
    dados: { cpf: <cpf> }
    passos:
      "POST /clientes": { nome: Teste, cpf: "{{cpf}}" }
      guardar: { cliente: id }
```

`${NOME}` vem de variável de ambiente e só vale neste arquivo. O valor sai como `•••` em todo documento.

## Variáveis de ambiente

| Variável | Para que serve |
|---|---|
| `PROVA_PROJETOS` | Onde fica a pasta de projetos. Os relatos ficam ao lado dela |
| `PROVA_TRACO=1` | Mostra quanto o navegador levou em cada pedido |
| `PROVA_SEM_SANDBOX=1` | Abre o navegador sem isolamento. Só para contêiner de CI que não permite de outro jeito |
