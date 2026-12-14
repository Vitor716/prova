# httpbin — regras lidas da documentação da API

Fonte: https://github.com/postmanlabs/httpbin (commit 2c4572b). Serve de espelho: devolve exatamente o que a ferramenta enviou.

### RN-01 — O JSON enviado chega inteiro
- Quando envio um JSON com acento, número, lista e vazio
- Então a resposta mostra o mesmo conteúdo
- Fonte: rota `/post`

### RN-02 — Formulário chega como formulário
- Quando envio um formulário
- Então os campos aparecem em `form`
- Fonte: rota `/post`

### RN-03 — Login básico
- Quando acesso sem login
- Então a resposta é 401; com o login certo, é 200
- Fonte: rota `/basic-auth`

### RN-04 — Status pedido é o status devolvido
- Quando peço os status 204, 404 e 503
- Então cada resposta vem com o seu status
- Fonte: rota `/status`

### RN-05 — Redirecionamento
- Quando chamo `/redirect-to`
- Então a resposta é 302 e o cabeçalho Location mostra o destino
- Fonte: rota `/redirect-to`

### RN-06 — ETag igual não baixa de novo
- Quando envio If-None-Match com o mesmo ETag
- Então a resposta é 304
- Fonte: rota `/etag`

### RN-07 — Resposta compactada
- Quando peço `/gzip`, `/deflate` e `/brotli`
- Então o conteúdo chega legível
- Fonte: rotas `/gzip`, `/deflate` e `/brotli`

### RN-08 — Identificador é um UUID novo
- Quando peço `/uuid`
- Então volta um texto no formato UUID
- Fonte: rota `/uuid`

### RN-09 — Resposta lenta não quebra
- Quando a resposta demora 2 segundos
- Então ela ainda chega com status 200
- Fonte: rota `/delay`

### RNF-01 — Limite de tempo é respeitado
- Quando 5 pessoas chamam uma rota que demora 1 segundo
- Então o tempo medido passa de 500 ms e a prova acusa
- Fonte: teste da própria medição (a falha é esperada)
