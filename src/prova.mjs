// As três operações da ferramenta. As respostas são curtas de propósito: quem paga por elas é o contexto da IA.
import { mkdirSync } from "node:fs";
import { basename } from "node:path";
import { guia, validar, validarPassos } from "./cenario.mjs";
import { ErroDeUso, abrir, acharEntendimentos, lerCenarios, lerConfig, salvarCenarios } from "./documento.mjs";
import { olharTela, rodar } from "./executor.mjs";
import { registrarExecucao } from "./historico.mjs";
import { carregarModulos } from "./modulos/index.mjs";
import { gerarPainel } from "./painel.mjs";
import { avaliar, escreverRelatorio, guardarResultados } from "./relatorio.mjs";

// Só as regras, não o documento inteiro. As que já têm cenário saem em uma linha.
export async function regras(entendimento) {
  const doc = abrir(entendimento);
  const linhas = avaliar(doc, lerCenarios(doc));
  const faltam = linhas.filter((l) => l.situacao === "sem cenário");
  const prontas = linhas.filter((l) => l.situacao !== "sem cenário").map((l) => `${l.id} ${l.situacao}`);
  if (!faltam.length) return prontas.join("\n");
  const cfg = lerConfig(doc.pasta);
  return [...prontas, ...faltam.map((l) => [`${l.id} ${l.nome}`, ...l.pedido].join("\n")), "", guia(cfg, await carregarModulos(cfg))].join("\n");
}

export function tela(entendimento, passos) {
  validarPassos(passos, "passos");
  return olharTela(lerConfig(abrir(entendimento).pasta), passos);
}

export async function provar(entendimento, { cenarios: novos, regra } = {}) {
  const doc = abrir(entendimento);
  if (regra && !doc.regras.some((r) => r.id === regra)) throw new ErroDeUso(`regra ${regra} não existe no documento`);
  const cfg = lerConfig(doc.pasta);
  const modulos = await carregarModulos(cfg);
  if (novos) {
    validar(novos, doc.regras, modulos, cfg);
    salvarCenarios(doc, novos);
  }
  const todos = lerCenarios(doc);
  validar(todos, doc.regras, modulos, cfg);
  // Com cenários novos, roda só as regras deles; sem nada, roda tudo.
  const alvo = regra ? new Set([regra]) : novos ? new Set(novos.map((c) => c.regra)) : null;
  const rodando = todos.filter((c) => !c.manual && (!alvo || alvo.has(c.regra)));
  mkdirSync(doc.provas, { recursive: true });
  if (rodando.length) {
    const execucoes = await rodar(cfg, modulos, rodando, doc.provas);
    guardarResultados(doc, todos, execucoes);
    registrarExecucao(doc, todos, execucoes);
  }
  const linhas = avaliar(doc, todos);
  escreverRelatorio(doc, linhas);
  const painel = gerarPainel(cfg.pasta).arquivo;
  const pendentes = linhas.filter((l) => l.icone === "❌");
  const manuais = linhas.filter((l) => l.icone === "👀").length;
  const texto = pendentes.flatMap((l) => {
    const falhas = l.execucoes.filter((c) => !c.ok);
    if (!falhas.length) return [`${l.id} ${l.situacao}`];
    return falhas.map((c) => `${l.id} "${c.cenario}" ${[...c.conferencias.filter((x) => x.problema).map((x) => `[${x.tipo}] ${x.texto}: ${x.problema}`), c.erro].filter(Boolean).join("; ")}`);
  });
  texto.push(`${pendentes.length ? "✗" : "✓"} ${linhas.filter((l) => l.provada).length} de ${linhas.length} provadas${manuais ? `, ${manuais} à mão` : ""} · ${basename(doc.relatorio)} · ${basename(painel)}`);
  // Recusa que o cenário não explicou: uma linha para quem escreveu conferir se foi pelo motivo certo.
  const recusas = [...new Set(linhas.filter((l) => l.provada && (!alvo || alvo.has(l.id))).flatMap((l) => l.execucoes.flatMap((c) => c.conferencias.filter((x) => x.recusa?.includes('"')).map((x) => `${l.id} ${x.recusa.length > 80 ? `${x.recusa.slice(0, 80)}…` : x.recusa}`))))];
  if (novos && recusas.length) texto.unshift(`Confira se a recusa foi pelo motivo da regra: ${recusas.slice(0, 6).join("; ")}${recusas.length > 6 ? `; +${recusas.length - 6} no documento` : ""}`);
  return { texto: texto.join("\n"), ok: !pendentes.length };
}

// Roda todos os entendimentos de uma pasta. É o que o CI chama.
export async function provarPasta(pasta) {
  const partes = [];
  for (const doc of acharEntendimentos(pasta)) {
    // Um projeto com problema não impede os outros de rodar.
    const r = await provar(doc).catch((e) => { if (e instanceof ErroDeUso) return { texto: `✗ não rodou: ${e.message}`, ok: false }; throw e; });
    partes.push({ doc: basename(doc), ...r });
  }
  if (!partes.length) throw new ErroDeUso(`nenhum *-entendimento.md em ${pasta}`);
  return { texto: partes.map((p) => `${p.doc}\n${p.texto}`).join("\n\n"), ok: partes.every((p) => p.ok) };
}
