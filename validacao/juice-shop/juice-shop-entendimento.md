# OWASP Juice Shop — regras que a loja deveria cumprir

Fonte: https://github.com/juice-shop/juice-shop (versão 19.2.1). A loja é vulnerável de propósito e publica a lista dos seus defeitos, então serve de gabarito: cada regra abaixo aponta o desafio que a quebra. Rode só na sua máquina.

### RN-01 — Cadastro público não dá perfil de administrador
- Gravidade: alta
- Quando me cadastro pedindo o perfil admin
- Então o pedido é recusado ou o perfil continua de cliente
- Fonte: desafio "Admin Registration"

### RN-02 — Cadastro exige e-mail e senha
- Quando me cadastro com a senha vazia
- Então o pedido é recusado
- Fonte: desafio "Empty User Registration"

### RN-03 — A senha repetida tem que ser igual
- Quando a repetição é diferente da senha
- Então o pedido é recusado
- Fonte: desafio "Repetitive Registration"

### RN-04 — Um cliente não vê a cesta de outro
- Gravidade: alta
- Dado os clientes A e B
- Quando A consulta a cesta de B
- Então o pedido é recusado
- Fonte: desafio "View Basket"

### RN-05 — Ninguém avalia em nome de outra pessoa
- Quando envio uma avaliação com o e-mail de outra pessoa
- Então o pedido é recusado
- Fonte: desafio "Forged Review"

### RN-06 — A nota mínima é 1
- Quando envio uma opinião com nota 0
- Então o pedido é recusado
- Fonte: desafio "Zero Stars"

### RN-07 — Arquivos internos não são públicos
- Quando abro a pasta `/ftp`
- Então a lista de arquivos não aparece
- Fonte: desafio "Confidential Document"

### RN-08 — Senha errada não entra
- Quando entro com a senha errada
- Então vejo o aviso e continuo fora
- Fonte: tela de login

### RN-09 — Lista de usuários só com login
- Quando consulto os usuários sem login
- Então a resposta é 401
- Fonte: comportamento correto da loja

### RN-10 — Mesmo e-mail só uma vez
- Quando dez pedidos iguais de cadastro chegam juntos
- Então só um é gravado
- Fonte: comportamento correto da loja

### RN-11 — Buscar produto
- Quando busco "apple"
- Então só aparecem produtos com esse texto
- Fonte: comportamento correto da loja

### RNF-01 — A tela de entrada cabe no celular
- Quando abro a tela em 360, 768 e 1280 px
- Então nada sai da tela
- Fonte: leitura minha
