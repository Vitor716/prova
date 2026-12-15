# Módulos

Um módulo entra no lugar do `quando`. Dois já vêm prontos.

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

O `stress` vai até 200 pessoas, 60 segundos ou 5.000 chamadas. Sem `abrir`, o `responsivo` mede a tela em que os passos de `dado` pararam. Uma página que devolve erro não é medida: o cenário falha.

## Criar o seu, em qualquer linguagem

Um módulo é um programa. Ele recebe um JSON na entrada e escreve um JSON por linha na saída. Registre no `prova.yaml`:

```yaml
modulos:
  cabecalhos:
    comando: python cabecalhos.py            # roda na pasta do prova.yaml; aceita lista
    guia: 'cabecalhos: "/rota". Confere os cabeçalhos de segurança.'   # o que a IA lê
    segundos: 60                             # limite; padrão 60
```

Entrada: `{"valor": "/rota", "tela": "http://…", "api": "http://…", "dados": {…}, "cabecalhos": {…}}`. Os cabeçalhos já vêm com o login.

| Saída | Para quê |
|---|---|
| `{"conferir": "texto", "problema": null}` | Uma conferência. Com `problema`, falhou; `tipo` é opcional |
| `{"passo": "texto", "detalhe": "…"}` | Uma linha no passo a passo |
| `{"medidas": {…}}` | Números para guardar com o resultado |

```python
import json, sys, urllib.request
e = json.load(sys.stdin)
r = urllib.request.urlopen(urllib.request.Request(e["api"] + e["valor"], headers=e["cabecalhos"]))
veio = r.headers.get("X-Content-Type-Options")
print(json.dumps({"passo": f"Chamar {e['valor']}", "detalhe": f"HTTP {r.status}"}))
print(json.dumps({"conferir": "Tem X-Content-Type-Options", "problema": None if veio else "não veio", "tipo": "configuração insegura"}))
```

Sair com erro ou não conferir nada faz o cenário falhar. Em Rust, dentro da prova, um módulo é um arquivo em `src/modulos/` que implementa o trait `Modulo`.
