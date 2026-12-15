<!-- prova:inicio -->
## Prova das regras de negócio (obrigatório)

Neste repositório, uma história só está pronta quando a ferramenta `prova` confirma as regras `RN-xx` do documento de entendimento, por fora da aplicação (tela e API).

1. Com a aplicação de teste no ar, chame `regras` com o caminho do `*-entendimento.md`. Não leia o documento inteiro: `regras` devolve só o que falta provar e o formato dos cenários.
2. Escreva os cenários a partir da regra, nunca a partir do código. O esperado é o que a regra pede, mesmo que o código faça outra coisa.
3. Use `tela` só se não souber o rótulo de um campo ou botão.
4. Chame `provar` com os cenários novos. Eles se somam aos que já existem.
5. Falhou? Corrija a aplicação, não o cenário. Só mude o cenário se ele contradiz a regra, e diga isso ao usuário. Regra ambígua: pergunte.
6. Antes de entregar, rode `provar` no projeto inteiro. Linha com `REGREDIU` é algo que passava e quebrou: resolva antes de seguir.
7. No resumo final, copie a última linha que `provar` devolveu. Nunca diga que uma regra foi provada sem essa linha.

Não abra os prints, o `-provas.md` nem o painel: são para o usuário e gastam contexto. Não marque as caixas de conferência por ele.

Sem MCP, no terminal: `prova regras <doc>`, `prova tela <doc> '[{"abrir":"/rota"}]'`, `prova rodar <doc> --cenarios novos.json`. Saída 0 = provado, 1 = falta prova, 2 = uso errado.
<!-- prova:fim -->
