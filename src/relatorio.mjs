// Situação de cada regra e o documento que a pessoa lê para validar.
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";
import { assinatura } from "./documento.mjs";

const arquivoDe = (doc) => join(doc.provas, "resultados.json");
export const lerResultados = (doc) => (existsSync(arquivoDe(doc)) ? JSON.parse(readFileSync(arquivoDe(doc), "utf8")) : {});

export function guardarResultados(doc, cenarios, execucoes) {
  const todos = lerResultados(doc);
  const quando = new Date().toLocaleString("pt-BR", { dateStyle: "short", timeStyle: "short" });
  for (const id of new Set(execucoes.map((e) => e.regra))) {
    const regra = doc.regras.find((r) => r.id === id);
    todos[id] = { assinatura: assinatura(regra, cenarios), quando, cenarios: execucoes.filter((e) => e.regra === id) };
  }
  writeFileSync(arquivoDe(doc), JSON.stringify(todos, null, 1));
}

export function avaliar(doc, cenarios) {
  const resultados = lerResultados(doc);
  return doc.regras.map((regra) => {
    const meus = cenarios.filter((c) => c.regra === regra.id);
    const base = { ...regra, assinatura: assinatura(regra, cenarios), execucoes: [] };
    if (!meus.length) return { ...base, icone: "❌", situacao: "sem cenário" };
    const manual = meus.find((c) => c.manual);
    if (manual) return { ...base, icone: "👀", situacao: `conferir à mão: ${manual.manual}` };
    const r = resultados[regra.id];
    if (!r) return { ...base, icone: "❌", situacao: "ainda não rodou" };
    if (r.assinatura !== base.assinatura) return { ...base, icone: "❌", situacao: "a regra ou o cenário mudou; rode de novo" };
    const ok = r.cenarios.every((c) => c.ok);
    return { ...base, icone: ok ? "✅" : "❌", situacao: ok ? "provada" : "não passou", provada: ok, quando: r.quando, execucoes: r.cenarios };
  });
}

const CONFIRMAR = "Conferi: o que aconteceu é o que a regra pede";

function secao(doc, l, marcadas) {
  const md = [`## ${l.icone} ${l.id} — ${l.nome}`, "", "**O que foi pedido**", ""];
  md.push(...(l.pedido.length ? l.pedido : [l.nome]), "");
  if (!l.execucoes.length) md.push(`**Sem evidência:** ${l.situacao}.`, "");
  for (const c of l.execucoes) {
    md.push(`### Cenário: ${c.cenario}`, "", "**O que foi conferido**", "");
    for (const x of c.conferencias) md.push(`- ${x.problema ? "❌" : "✅"} ${x.texto}${x.problema ? ` → **${x.tipo}**: ${x.problema}` : x.recusa ? ` (recusou com ${x.recusa})` : ""}`);
    if (c.erro) md.push(`- ❌ Parou em ${c.erro}`);
    md.push("", "**O que aconteceu**", "");
    c.passos.forEach((p, i) => {
      md.push(`${i + 1}. ${p.texto}`);
      if (p.detalhe) md.push("", "````text", p.detalhe, "````", "");
    });
    md.push("");
    for (const p of c.prints) md.push(`${p.legenda}:`, "", `![${l.id}](<${basename(doc.provas)}/${p.arquivo}>)`, "");
  }
  if (l.quando) md.push(`Executado em ${l.quando}.`, "");
  if (l.provada || l.icone === "👀") md.push(`- [${marcadas.has(`${l.id}:${l.assinatura}`) ? "x" : " "}] ${l.provada ? CONFIRMAR : "Conferi à mão"} <!-- ${l.id}:${l.assinatura} -->`, "");
  return md.join("\n");
}

// A marcação da pessoa continua enquanto a regra e os cenários forem os mesmos e a prova passar.
export function escreverRelatorio(doc, linhas) {
  const anterior = existsSync(doc.relatorio) ? readFileSync(doc.relatorio, "utf8") : "";
  const marcadas = new Set([...anterior.matchAll(/^- \[x\] .*<!-- (\S+) -->\s*$/gim)].map((m) => m[1]));
  const provadas = linhas.filter((l) => l.provada).length;
  writeFileSync(doc.relatorio, [
    `# ${doc.nome} — Provas das regras`,
    "",
    `**${provadas} de ${linhas.length} regras provadas.** Compare o que foi pedido com o que aconteceu e marque cada uma.`,
    "",
    "| Regra | O que garante | Situação |",
    "|---|---|---|",
    ...linhas.map((l) => `| ${l.id} | ${l.nome.replaceAll("|", "\\|")} | ${l.icone} ${l.situacao.replaceAll("|", "\\|")} |`),
    "",
    ...linhas.map((l) => secao(doc, l, marcadas)),
  ].join("\n"));
}
