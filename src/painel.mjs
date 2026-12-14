// A página que mostra o que a prova pegou. Tudo sai dos arquivos de resultado; nenhuma IA participa.
import { writeFileSync } from "node:fs";
import { basename, join, relative, resolve, sep } from "node:path";
import { ErroDeUso, abrir, acharEntendimentos, lerCenarios, nomeDoProjeto } from "./documento.mjs";
import { lerHistorico, passavamNoInicio, pontos } from "./historico.mjs";
import { avaliar } from "./relatorio.mjs";

// Do mais grave para o menos grave.
const TIPOS = {
  "mostrou o que não devia": "critico",
  "aceitou o que devia barrar": "critico",
  "barrou o que devia aceitar": "serio",
  "erro interno": "serio",
  "não aguentou a carga": "serio",
  "falha intermitente": "serio",
  "ficou lento": "atencao",
  "quebrou a tela": "atencao",
  "resultado diferente": "atencao",
};
const ICONE = { critico: "⛔", serio: "▲", atencao: "●" };
const gravidade = (t) => TIPOS[t] ?? "atencao";
const ordem = (t) => { const i = Object.keys(TIPOS).indexOf(t); return i < 0 ? 99 : i; };

const h = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
const dia = (iso) => new Date(iso).toLocaleDateString("pt-BR");
const plural = (n, um, varios) => `${n} ${n === 1 ? um : varios}`;
const URGENTE = /^\s*[-*]?\s*gravidade:\s*alta/i;
const urgente = (p) => p.pedido.some((l) => URGENTE.test(l));
// O que a regra promete: da linha do Então em diante, sem a fonte.
const promessa = (pedido) => { const i = pedido.findIndex((l) => /^\s*[-*]?\s*\**ent[aã]o/i.test(l)); return i < 0 ? "" : pedido.slice(i).filter((l) => !/^\s*[-*]?\s*(fonte|gravidade):/i.test(l)).map(limpar).join("; ").replace(/^ent[aã]o,?\s*/i, "").replace(/^./, (c) => c.toUpperCase()); };
const limpar = (md) => md.replace(/^\s*[-*]\s+/, "").replace(/\*\*/g, "");
const etiqueta = (t) => `<span class="tipo ${gravidade(t)}"><i aria-hidden="true">${ICONE[gravidade(t)]}</i>${h(t)}</span>`;

function ler(arquivo, pasta) {
  const doc = abrir(arquivo);
  const historico = lerHistorico(doc);
  let projeto;
  try {
    projeto = nomeDoProjeto(doc.pasta);
  } catch {
    projeto = basename(doc.pasta);
  }
  const link = (para) => relative(pasta, para).split(sep).map(encodeURIComponent).join("/");
  const regras = avaliar(doc, lerCenarios(doc));
  const achados = pontos(historico).map((p) => ({ ...p, projeto, nomeRegra: regras.find((r) => r.id === p.regra)?.nome ?? "", pedido: regras.find((r) => r.id === p.regra)?.pedido ?? [], execucao: regras.find((r) => r.id === p.regra)?.execucoes.find((e) => e.cenario === p.cenario), evidencia: link(doc.relatorio) }));
  return { doc, projeto, regras, achados, historico, antes: passavamNoInicio(historico), prints: (f) => `${link(doc.provas)}/${encodeURIComponent(f)}`, evidencia: link(doc.relatorio) };
}

function passos(execucao) {
  if (!execucao?.passos?.length) return "";
  return `<details><summary>Ver o que aconteceu</summary><ol>${execucao.passos.map((p) => `<li>${h(p.texto)}${p.detalhe ? `<pre>${h(p.detalhe)}</pre>` : ""}</li>`).join("")}</ol></details>`;
}

const cartao = (p) => `<li class="erro ${gravidade(p.tipo)}">
  <p class="topo">${etiqueta(p.tipo)}${p.voltou ? '<span class="voltou">voltou a falhar</span>' : ""}${urgente(p) ? '<span class="voltou">gravidade alta</span>' : ""}<span class="onde">${h(p.projeto)} · ${h(p.regra)}</span></p>
  <h3>${h(p.nomeRegra)}</h3>
  <dl>${promessa(p.pedido) ? `<div><dt>Pedido</dt><dd>${h(promessa(p.pedido))}</dd></div>` : ""}<div><dt>Esperado</dt><dd>${h(p.texto)}</dd></div><div><dt>Veio</dt><dd class="veio">${h(p.problema)}</dd></div>${p.tambem?.length ? `<div><dt>Também</dt><dd>${p.tambem.map(h).join("<br>")}</dd></div>` : ""}</dl>
  <details><summary>Ver a regra</summary><ul>${p.pedido.map((l) => `<li>${h(limpar(l))}</li>`).join("")}</ul></details>
  ${passos(p.execucao)}
  <p class="rodape">Cenário “${h(p.cenario)}” · desde ${dia(p.desde)} · <a href="${p.evidencia}">documento de provas</a></p>
</li>`;

function secaoProjeto(d) {
  const ok = d.regras.filter((r) => r.provada).length;
  const marca = (r) => (r.icone === "✅" ? ["ok", "✓"] : r.icone === "👀" ? ["mao", "◐"] : ["nao", "✕"]);
  return `<section class="projeto"><h3>${h(d.projeto)} <small>${h(d.doc.nome)}</small></h3>
  <p class="medidor"><span style="width:${(ok / d.regras.length) * 100}%"></span></p>
  <p class="sub">${ok} de ${plural(d.regras.length, "regra provada", "regras provadas")}${d.historico.length > 1 ? ` · na primeira execução eram ${d.antes}` : ""} · <a href="${d.evidencia}">documento de provas</a></p>
  <ul class="regras">${d.regras.map((r) => { const [c, i] = marca(r); return `<li class="${c}"><b aria-hidden="true">${i}</b><span><strong>${h(r.id)}</strong> ${h(r.nome)}</span><em>${h(r.situacao)}</em></li>`; }).join("")}</ul></section>`;
}

const CSS = `
:root{color-scheme:light dark;--fundo:#f9f9f9;--papel:#fff;--tinta:#191919;--fraca:#5c5c5c;--linha:#e2e2e2;--critico:#dc3c3d;--serio:#f18a59;--atencao:#fbb315;--bom:#0aac23;--elo:#0b57b7}
@media(prefers-color-scheme:dark){:root{--fundo:#0b0b0b;--papel:#191919;--tinta:#efefef;--fraca:#a6a6a6;--linha:#303030;--elo:#8ab8ff}}
*{box-sizing:border-box}html{-webkit-text-size-adjust:100%}
body{margin:0;background:var(--fundo);color:var(--tinta);font:1rem/1.5 system-ui,"Segoe UI",sans-serif;overflow-wrap:anywhere}
main{max-width:70rem;margin:auto;padding:clamp(1rem,4vw,2.5rem)}
h1{font-size:clamp(1.5rem,5vw,2.25rem);line-height:1.2;margin:0 0 .25rem;text-wrap:balance}h2{font-size:1.25rem;margin:2.5rem 0 .75rem}h3{font-size:1.0625rem;margin:.5rem 0;line-height:1.35}
small{color:var(--fraca);font-weight:400}a{color:var(--elo)}ul,ol{margin:0;padding:0}
.sub,.rodape,footer{color:var(--fraca);font-size:.875rem;margin:.25rem 0}
.numeros{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(9.5rem,100%),1fr));gap:.75rem;margin:1.5rem 0;list-style:none}
.numeros li{background:var(--papel);border:1px solid var(--linha);border-radius:.5rem;padding:.875rem 1rem}
.numeros b{display:block;font-size:2rem;line-height:1.1;font-weight:650}.numeros span{color:var(--fraca);font-size:.875rem}
.resumo{display:flex;flex-wrap:wrap;gap:.5rem 1.25rem;list-style:none}.resumo b{margin-right:.375rem}
.tipo{display:inline-flex;align-items:center;gap:.375rem;font-weight:600;font-size:.875rem}.tipo i{font-style:normal;font-size:.8125rem}
.critico i{color:var(--critico)}.serio i{color:var(--serio)}.atencao i{color:var(--atencao)}
.erros{list-style:none;display:grid;gap:.75rem;grid-template-columns:repeat(auto-fill,minmax(min(26rem,100%),1fr));align-items:start}
.erro{background:var(--papel);border:1px solid var(--linha);border-radius:.5rem;padding:.875rem 1rem;min-width:0}
.topo{display:flex;flex-wrap:wrap;gap:.25rem .75rem;align-items:center;margin:0}.onde{color:var(--fraca);font-size:.875rem}.voltou{font-size:.8125rem;border:1px solid var(--critico);border-radius:.25rem;padding:0 .375rem}
dl{margin:.5rem 0;display:grid;gap:.375rem}dl div{display:grid;grid-template-columns:5rem minmax(0,1fr);gap:.5rem}dt{color:var(--fraca);font-size:.875rem}dd{margin:0}.veio{font-weight:600}
@media(max-width:26rem){dl div{grid-template-columns:1fr;gap:0}}
summary{cursor:pointer;min-height:1.75rem;padding:.25rem 0;color:var(--elo);font-size:.9375rem}details ol,details ul{padding-left:1.25rem;font-size:.9375rem}
pre{white-space:pre-wrap;background:var(--fundo);border:1px solid var(--linha);border-radius:.375rem;padding:.625rem;font-size:.8125rem;max-height:20rem;overflow:auto;margin:.375rem 0}
.projeto{background:var(--papel);border:1px solid var(--linha);border-radius:.5rem;padding:.875rem 1rem;margin:0 0 .75rem;min-width:0}
.medidor{height:.5rem;border-radius:.25rem;background:var(--linha);margin:.5rem 0;overflow:hidden}.medidor span{display:block;height:100%;background:var(--bom)}
.regras{list-style:none}.regras li{display:grid;grid-template-columns:1.25rem minmax(0,1fr) auto;gap:.5rem;padding:.4375rem 0;border-top:1px solid var(--linha)}.regras em{font-style:normal;color:var(--fraca);font-size:.875rem;text-align:right}
.ok b{color:var(--bom)}.nao b{color:var(--critico)}.mao b{color:var(--fraca)}
@media(max-width:34rem){.regras li{grid-template-columns:1.25rem minmax(0,1fr)}.regras em{grid-column:2;text-align:left}}
.cargas{display:grid;gap:.75rem;grid-template-columns:repeat(auto-fill,minmax(min(20rem,100%),1fr));list-style:none}.cargas li{background:var(--papel);border:1px solid var(--linha);border-radius:.5rem;padding:.875rem 1rem}
.cargas dl div{grid-template-columns:minmax(0,1fr) auto}.cargas dd{font-variant-numeric:tabular-nums}
.telas{display:flex;flex-wrap:wrap;gap:.75rem;align-items:flex-start}.telas figure{margin:0;max-width:100%;border:1px solid var(--linha);border-radius:.5rem;padding:.5rem;background:var(--papel)}.telas img{display:block;width:min(13rem,100%);height:15rem;object-fit:cover;object-position:top}figcaption{font-size:.8125rem;color:var(--fraca)}
.simples{list-style:none}.simples li{padding:.5rem 0;border-top:1px solid var(--linha)}footer{margin-top:3rem;border-top:1px solid var(--linha);padding-top:1rem}
@media print{details{display:block}body{background:#fff}}`;

export function gerarPainel(onde) {
  const pasta = resolve(onde);
  const docs = acharEntendimentos(pasta).map((a) => ler(a, pasta)).filter((d) => d.historico.length);
  if (!docs.length) throw new ErroDeUso("nenhuma prova rodou nesta pasta ainda");
  const achados = docs.flatMap((d) => d.achados).sort((a, b) => urgente(b) - urgente(a) || ordem(a.tipo) - ordem(b.tipo));
  const abertos = achados.filter((p) => p.situacao === "aberto");
  const corrigidos = achados.filter((p) => p.situacao === "corrigido");
  const regras = docs.flatMap((d) => d.regras);
  const provadas = regras.filter((r) => r.provada).length;
  const execucoes = docs.flatMap((d) => d.regras.flatMap((r) => r.execucoes.map((e) => ({ ...e, regra: r, d }))));
  const paradas = execucoes.filter((e) => e.erro);
  const cargas = execucoes.filter((e) => e.medidas);
  const telas = execucoes.filter((e) => e.modulo === "responsivo" && e.prints.length);
  const projetos = new Set(docs.map((d) => d.projeto)).size;
  const porTipo = Object.entries(Object.groupBy?.(abertos, (p) => p.tipo) ?? abertos.reduce((o, p) => ((o[p.tipo] ??= []).push(p), o), {}));
  const ultima = docs.flatMap((d) => d.historico.map((x) => x.quando)).sort().at(-1);
  const numero = (n, texto) => `<li><b>${n}</b><span>${texto}</span></li>`;
  const bloco = (titulo, corpo) => (corpo ? `<h2>${titulo}</h2>${corpo}` : "");

  const html = `<!doctype html><html lang="pt-BR"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>O que a prova pegou</title><style>${CSS}</style></head><body><main>
<h1>${achados.length ? `A prova pegou ${plural(achados.length, "ponto", "pontos")}` : "Nenhum ponto pego"}</h1>
<p class="sub">${plural(projetos, "projeto", "projetos")} · última execução em ${h(new Date(ultima).toLocaleString("pt-BR", { dateStyle: "short", timeStyle: "short" }))}</p>
<ul class="numeros">${numero(abertos.length, "abertos agora")}${numero(corrigidos.length, "corrigidos")}${numero(`${provadas}/${regras.length}`, "regras provadas")}${numero(execucoes.length, "cenários na última execução")}</ul>
${porTipo.length ? `<ul class="resumo">${porTipo.map(([t, l]) => `<li><b>${l.length}</b>${etiqueta(t)}</li>`).join("")}</ul>` : ""}
${bloco("O que está errado agora", abertos.length ? `<ul class="erros">${abertos.map(cartao).join("")}</ul>` : "<p>Nada em aberto.</p>")}
${bloco("O que já foi corrigido", corrigidos.length && `<ul class="simples">${corrigidos.map((p) => `<li>${etiqueta(p.tipo)} <strong>${h(p.regra)}</strong> ${h(p.nomeRegra)}<br><small>${h(p.projeto)} · pego em ${dia(p.desde)}, corrigido em ${dia(p.corrigidoEm)}</small></li>`).join("")}</ul>`)}
${bloco("Cenários que não chegaram ao fim", paradas.length && `<p class="sub">Aqui pode ser a aplicação, o ambiente ou o próprio cenário. Por isso não contam como ponto pego.</p><ul class="simples">${paradas.map((e) => `<li><strong>${h(e.regra.id)}</strong> “${h(e.cenario)}” <small>${h(e.d.projeto)}</small><br>${h(e.erro)}${passos(e)}</li>`).join("")}</ul>`)}
${bloco("Carga", cargas.length && `<ul class="cargas">${cargas.map((e) => `<li>${e.ok ? "✓" : "✕"} <strong>${h(e.regra.nome)}</strong><br><small>${h(e.d.projeto)} · ${h(e.cenario)}</small><dl>${[["Pessoas ao mesmo tempo", e.medidas.pessoas], ["Chamadas", e.medidas.chamadas], ["Chamadas por segundo", e.medidas.porSegundo], ["Metade responde em até", `${e.medidas.p50} ms`], ["95% respondem em até", `${e.medidas.p95} ms`], ["Falhas", e.medidas.falhas]].map(([k, v]) => `<div><dt>${k}</dt><dd>${h(v)}</dd></div>`).join("")}</dl></li>`).join("")}</ul>`)}
${bloco("Telas", telas.length && telas.map((e) => `<h3>${h(e.cenario)} <small>${h(e.d.projeto)} · ${h(e.regra.id)}</small></h3><div class="telas">${e.prints.map((p) => `<figure><a href="${e.d.prints(p.arquivo)}"><img loading="lazy" src="${e.d.prints(p.arquivo)}" alt="${h(e.regra.nome)}, ${h(p.legenda)}"></a><figcaption>${h(p.legenda)}</figcaption></figure>`).join("")}</div>`).join(""))}
${bloco("Todas as regras", docs.map(secaoProjeto).join(""))}
<footer>Página montada a partir dos resultados gravados, sem IA. Um ponto só conta como corrigido quando o mesmo cenário passa depois de ter falhado. Dois pontos podem ter a mesma causa.</footer>
</main></body></html>`;
  const arquivo = join(pasta, "prova-painel.html");
  writeFileSync(arquivo, html);
  return { arquivo, abertos: abertos.length, corrigidos: corrigidos.length };
}
