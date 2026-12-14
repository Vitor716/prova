# json-server — regras lidas do README

Fonte: https://github.com/typicode/json-server (commit 89a34a4). Base: `db.json` com 3 posts e 2 comentários.

### RN-01 — Filtro por condição
- Dado posts com 50, 100 e 200 visualizações
- Quando filtro por `views:gt=100`
- Então só volta o post com mais de 100
- Fonte: README, "Conditions"

### RN-02 — Filtro por lista de valores
- Quando filtro por `id:in=1,3`
- Então voltam os posts 1 e 3
- Fonte: README, "Conditions": `in` included in comma-separated list

### RN-03 — Ordenação decrescente
- Quando peço `_sort=-views`
- Então o mais visto vem primeiro e o menos visto por último
- Fonte: README, "Sort"

### RN-04 — Paginação
- Quando peço a página 1 com 2 por página
- Então voltam 2 itens, com o total e a próxima página
- Fonte: README, "Pagination"

### RN-05 — Página fora do intervalo é ajustada
- Quando peço a página 0 ou a página 99
- Então volta a primeira ou a última página, sem erro
- Fonte: README, "Pagination", Notes

### RN-06 — Trazer os relacionados
- Quando peço `_embed=comments`
- Então cada post vem com os seus comentários
- Fonte: README, "Embed"

### RN-07 — O id é sempre texto
- Quando crio um post sem id
- Então ele recebe um id gerado, do tipo texto, e pode ser consultado
- Fonte: README, "Migration Notes"

### RN-08 — Apagar também os dependentes
- Dado um post com um comentário
- Quando apago com `_dependent=comments`
- Então o post e o comentário somem
- Fonte: README, "Delete dependents"

### RN-09 — JSON inválido é erro de quem enviou
- Quando envio um corpo que não é JSON
- Então a resposta é 400
- Fonte: leitura minha, prática do HTTP (RFC 9110)

### RNF-01 — Aguenta leituras simultâneas
- Quando 20 pessoas leem por 3 segundos
- Então nenhuma chamada falha
- Fonte: leitura minha
