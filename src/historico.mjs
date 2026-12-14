// Guarda cada execução e calcula, sem IA, o que foi pego, o que foi corrigido e o que segue aberto.
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { assinatura } from "./documento.mjs";

const MAXIMO = 500;
const arquivoDe = (doc) => join(doc.provas, "historico.json");
export const lerHistorico = (doc) => (existsSync(arquivoDe(doc)) ? JSON.parse(readFileSync(arquivoDe(doc), "utf8")) : []);

// As conferências de um `entao` costumam cair juntas pela mesma causa, então valem um ponto só: o da primeira.
// As de um módulo são independentes (largura, carga, tempo) e contam uma a uma.
function falhasDo({ cenario, conferencias }) {
  const ruins = conferencias.filter((c) => c.problema);
  const doEntao = ruins.filter((c) => c.chave.startsWith("entao "));
  const ponto = ({ chave, texto, problema, tipo }) => ({ cenario, chave, texto, problema, tipo });
  return [...ruins.filter((c) => !doEntao.includes(c)).map(ponto), ...(doEntao.length ? [{ ...ponto(doEntao[0]), chave: "entao", tambem: doEntao.slice(1).map((c) => `${c.texto}: ${c.problema}`) }] : [])];
}

export function registrarExecucao(doc, cenarios, execucoes) {
  const regras = [...new Set(execucoes.map((e) => e.regra))].map((id) => {
    const minhas = execucoes.filter((e) => e.regra === id);
    return {
      id,
      assinatura: assinatura(doc.regras.find((r) => r.id === id), cenarios),
      ok: minhas.every((e) => e.ok),
      parou: minhas.filter((e) => e.erro).map((e) => e.cenario),
      falhas: minhas.flatMap(falhasDo),
    };
  });
  writeFileSync(arquivoDe(doc), JSON.stringify([...lerHistorico(doc), { quando: new Date().toISOString(), regras }].slice(-MAXIMO)));
}

// Um ponto só vira "corrigido" se o MESMO cenário passou depois de ter falhado.
// Se a regra ou o cenário mudou no meio, ele é descartado: não dá para saber se foi a aplicação que melhorou.
export function pontos(historico) {
  const todos = new Map();
  for (const { quando, regras } of historico) {
    for (const r of regras) {
      const agora = new Map(r.falhas.map((f) => [[r.id, r.assinatura, f.cenario, f.chave].join("|"), f]));
      for (const [chave, p] of todos) {
        if (p.regra !== r.id || p.situacao !== "aberto" || agora.has(chave)) continue;
        if (p.assinatura !== r.assinatura) p.situacao = "descartado";
        else if (r.parou.includes(p.cenario)) continue;
        // Falha que vai e volta passa de vez em quando; só vale como corrigida depois de três vezes seguidas.
        else if (p.tipo === "falha intermitente" && (p.passou = (p.passou ?? 0) + 1) < 3) continue;
        else Object.assign(p, { situacao: "corrigido", corrigidoEm: quando });
      }
      for (const [chave, f] of agora) {
        const p = todos.get(chave) ?? { regra: r.id, assinatura: r.assinatura, desde: quando };
        todos.set(chave, { ...p, ...f, passou: 0, voltou: p.voltou || p.situacao === "corrigido", situacao: "aberto", corrigidoEm: undefined });
      }
    }
  }
  return [...todos.values()].filter((p) => p.situacao !== "descartado");
}

// Quantas regras passavam na primeira vez em que cada uma rodou.
export function passavamNoInicio(historico) {
  const primeira = new Map();
  for (const { regras } of historico) for (const r of regras) if (!primeira.has(r.id)) primeira.set(r.id, r.ok);
  return [...primeira.values()].filter(Boolean).length;
}
