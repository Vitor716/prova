# Spring PetClinic — regras lidas das mensagens e validações

Fonte: https://github.com/spring-projects/spring-petclinic (commit 3be767b).

### RN-01 — Cadastrar dono
- Quando preencho todos os dados e salvo
- Então vejo a confirmação e os dados do dono
- Fonte: `OwnerController`, "New Owner Created"

### RN-02 — Telefone tem 10 números
- Quando informo um telefone com 3 números
- Então vejo o aviso e o dono não é gravado
- Fonte: `messages.properties`, `telephone.invalid`

### RN-03 — Dono que não existe na busca
- Quando busco um sobrenome que ninguém tem
- Então vejo que não foi encontrado
- Fonte: `messages.properties`, `notFound`

### RN-04 — Nome do animal não se repete no mesmo dono
- Dado um dono com um animal
- Quando cadastro outro com o mesmo nome
- Então vejo que o nome já está em uso
- Fonte: `messages.properties`, `duplicate`

### RN-05 — Nascimento não pode ser no futuro
- Quando cadastro um animal que nasce daqui a 10 dias
- Então vejo data inválida
- Fonte: `messages.properties`, `typeMismatch.birthDate`

### RN-06 — Consulta só em data futura
- Quando marco uma consulta para ontem
- Então vejo o aviso e a consulta não é marcada
- Fonte: `messages.properties`, `typeMismatch.visitDate`

### RN-07 — Página de dono inexistente
- Quando abro o dono 999999
- Então a resposta é 404
- Fonte: leitura minha, prática do HTTP (RFC 9110)

### RN-08 — Lista de veterinários
- Quando consulto `/vets`
- Então voltam os 6 veterinários, com especialidades
- Fonte: `VetController` e `data.sql`

### RNF-01 — Telas cabem no celular
- Quando abro as telas em 360, 768 e 1280 px
- Então nada sai da tela
- Fonte: leitura minha
