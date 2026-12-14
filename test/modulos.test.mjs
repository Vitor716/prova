import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import http from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, before, beforeEach, test } from "node:test";
import { gerarDados } from "../src/cenario.mjs";
import { gerarPainel } from "../src/painel.mjs";
import { provar, regras } from "../src/prova.mjs";

let app, endereco, estado;
before(async () => {
  app = http.createServer(async (req, res) => {
    let corpo = "";
    for await (const p of req) corpo += p;
    const json = (s, o) => res.writeHead(s, { "content-type": "application/json" }).end(JSON.stringify(o));
    const pagina = (c, meta = '<meta name="viewport" content="width=device-width">') => res.writeHead(200, { "content-type": "text/html; charset=utf-8" }).end(`<!doctype html><html><head>${meta}</head><body style="margin:0">${c}</body></html>`);
    if (req.url === "/auth") return json(200, { accessToken: `chave-secreta-${JSON.parse(corpo).quem}` });
    if (req.url === "/eu") return req.headers.authorization ? json(200, { quem: req.headers.authorization.split("-").at(-1) }) : json(401, { mensagem: "sem token" });
    if (req.url === "/repetido") return json(estado.corrigido ? 409 : 500, { mensagem: "Já existe" });
    if (req.url === "/reservas" && req.method === "POST") {
      const livre = !estado.reservas.length;
      if (!estado.corrigido) await new Promise((r) => setTimeout(r, 30));
      if (!livre) return json(409, {});
      estado.reservas.push(1);
      return json(201, {});
    }
    if (req.url === "/reservas") return json(200, estado.reservas);
    if (req.url === "/boa") return pagina("<h1>Boa</h1><button style='width:80px;height:40px'>Salvar</button>");
    if (req.url === "/escondida") return pagina("<p><button style='width:10px;height:10px;padding:0'>só</button></p><input style='height:18px'><br><br><br><div style='overflow:hidden'><p id=sumiu style='width:600px'>Texto</p></div><div style='overflow:auto'><p style='width:600px'>Rola</p></div>");
    if (req.url === "/larga") return pagina("<div id=faixa style='width:900px'>Faixa larga</div><button style='width:10px;height:10px;padding:0'>x</button><button style='width:10px;height:10px;padding:0'>y</button>", "");
    json(404, {});
  });
  await new Promise((r) => app.listen(0, "127.0.0.1", r));
  endereco = `http://127.0.0.1:${app.address().port}`;
});
after(() => app.close());
beforeEach(() => { estado = { corrigido: false, reservas: [] }; });

function projeto(doc, config = "") {
  const dir = mkdtempSync(join(tmpdir(), "prova-"));
  writeFileSync(join(dir, "prova.yaml"), `tela: ${endereco}\n${config}`);
  const arquivo = join(dir, "X-entendimento.md");
  writeFileSync(arquivo, doc);
  return { dir, arquivo, painel: () => readFileSync(join(dir, "prova-painel.html"), "utf8"), provas: () => readFileSync(join(dir, "X-provas.md"), "utf8") };
}
const UMA = "### RN-01 — regra\n- Então vale\n";
const REPETIDO = { regra: "RN-01", cenario: "repetido", quando: [{ api: "POST /repetido", corpo: {} }], entao: [{ resposta: { status: 409 } }] };

test("ponto vira corrigido só quando o mesmo cenário passa", async () => {
  const p = projeto(UMA);
  const r = await provar(p.arquivo, { cenarios: [REPETIDO] });
  assert.match(r.texto, /\[erro interno\] POST \/repetido: status 409: status 500 \("Já existe"\)/);
  assert.equal(gerarPainel(p.dir).abertos, 1);
  estado.corrigido = true;
  await provar(p.arquivo);
  assert.deepEqual([gerarPainel(p.dir).abertos, gerarPainel(p.dir).corrigidos], [0, 1]);
  assert.match(p.painel(), /na primeira execução eram 0/);
});

test("mudar o cenário para passar não conta como correção", async () => {
  const p = projeto(UMA);
  await provar(p.arquivo, { cenarios: [REPETIDO] });
  await provar(p.arquivo, { cenarios: [{ ...REPETIDO, entao: [{ resposta: { status: 500 } }] }] });
  assert.deepEqual([gerarPainel(p.dir).abertos, gerarPainel(p.dir).corrigidos], [0, 0]);
});

test("stress mede, pega corrida e recusa endereço de fora", async () => {
  const corrida = { regra: "RN-01", cenario: "corrida", stress: { api: "POST /reservas", corpo: {}, pessoas: 8, vezes: 8, aceita: [201, 409] }, entao: [{ api: "GET /reservas", quantidade: 1 }] };
  const p = projeto(UMA);
  assert.match((await provar(p.arquivo, { cenarios: [corrida] })).texto, /1 na lista: 8 na lista/);
  estado = { corrigido: true, reservas: [] };
  assert.ok((await provar(p.arquivo)).ok);
  assert.match(p.painel(), /Chamadas por segundo/);
  const falha = await provar(p.arquivo, { cenarios: [{ regra: "RN-01", cenario: "falha", stress: { api: "GET /nada", vezes: 5 } }] });
  assert.match(falha.texto, /\[não aguentou a carga\].*5 de 5 chamadas falharam \(404 × 5\)/);
  const fora = projeto(UMA, "api: https://example.com\n");
  assert.match((await provar(fora.arquivo, { cenarios: [{ regra: "RN-01", cenario: "x", stress: { api: "GET /", vezes: 1 } }] })).texto, /carga bloqueada em example\.com/);
});

test("responsivo acha o que sai da tela", async () => {
  const p = projeto(UMA);
  assert.ok((await provar(p.arquivo, { cenarios: [{ regra: "RN-01", cenario: "boa", responsivo: "/boa" }] })).ok);
  const r = await provar(p.arquivo, { cenarios: [{ regra: "RN-01", cenario: "larga", responsivo: { abrir: "/larga", larguras: [360, 1280] } }] });
  assert.match(r.texto, /falta a meta tag viewport/);
  assert.match(r.texto, /360px: nada sai da tela: passa 540px: #faixa "Faixa larga"/);
  assert.match(r.texto, /botões pequenos com espaço em volta: button "x", button "y"/);
  assert.doesNotMatch(r.texto, /1280px: nada/);
  const some = await provar(p.arquivo, { cenarios: [{ regra: "RN-01", cenario: "escondida", responsivo: "/escondida" }] });
  assert.match(some.texto, /360px: nada fica escondido depois da borda: #sumiu "Texto"\n/);
  assert.doesNotMatch(some.texto, /botões pequenos/); // sozinho na tela, a WCAG 2.5.8 aceita
  const depois = await provar(p.arquivo, { cenarios: [{ regra: "RN-01", cenario: "depois dos passos", dado: [{ abrir: "/larga" }], responsivo: { larguras: [360] } }] });
  assert.match(depois.texto, /360px: nada sai da tela: passa 540px/);
});

test("login por token, blocos, outra api e cabeçalho retirado", async () => {
  const config = `apis: { outra: "${endereco}" }\ncabecalhos: { Authorization: "Bearer {{token}}" }\nlogin:\n  - api: POST /auth\n    corpo: { quem: ana }\n  - guardar: { token: accessToken }\nblocos:\n  pessoa:\n    - api: POST outra:/auth\n      corpo: { quem: bia }\n    - guardar: { chave: accessToken }\n`;
  const p = projeto(UMA, config);
  assert.match(await regras(p.arquivo), /\{usar:"pessoa"\} dá \{\{chave\}\}/);
  const r = await provar(p.arquivo, { cenarios: [{ regra: "RN-01", cenario: "quem", dado: [{ usar: "pessoa", como: "B" }], quando: [{ api: "GET /eu" }], entao: [
    { resposta: { contem: { quem: "ana" } } },
    { api: "GET outra:/eu", cabecalhos: { Authorization: "Bearer {{chaveB}}" }, contem: { quem: "bia" } },
    { api: "GET /eu", cabecalhos: { Authorization: null }, status: 401 },
  ] }] });
  assert.equal(r.ok, true, r.texto);
  assert.doesNotMatch(p.provas() + p.painel(), /chave-secreta/);
});

test("módulo de fora entra pelo prova.yaml", async () => {
  const p = projeto(UMA, "modulos: [./ping.mjs]\n");
  writeFileSync(join(p.dir, "ping.mjs"), 'export default { nome: "ping", guia: "ping: rota", async rodar(v, { requisicao, conferir }) { const { url, opcoes } = requisicao({ api: `GET ${v}` }); const r = await fetch(url, opcoes); conferir("responde", r.ok ? null : `status ${r.status}`); } };');
  assert.ok((await provar(p.arquivo, { cenarios: [{ regra: "RN-01", cenario: "ping", ping: "/boa" }] })).ok);
  await assert.rejects(provar(p.arquivo, { cenarios: [{ regra: "RN-01", cenario: "ping", pong: "/boa" }] }), /"pong" não existe. Módulos: stress, responsivo, ping/);
});

test("CPF e CNPJ gerados têm dígito certo", () => {
  const { c } = gerarDados({ c: "<cpf>" });
  const n = [...c].map(Number);
  for (const t of [9, 10]) assert.equal(n[t], ((n.slice(0, t).reduce((s, d, i) => s + d * (t + 1 - i), 0) * 10) % 11) % 10);
  assert.match(gerarDados({ c: "<cnpj>" }).c, /^\d{8}0001\d{2}$/);
});
