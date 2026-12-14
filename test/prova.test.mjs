import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import http from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, before, test } from "node:test";
import { lerRegras } from "../src/documento.mjs";
import { provar, regras, tela } from "../src/prova.mjs";

let app, endereco, pedidos = 0;
before(async () => {
  app = http.createServer((req, res) => {
    const html = (c) => res.writeHead(200, { "content-type": "text/html; charset=utf-8" }).end(c);
    if (req.url === "/entrar") return html(`<label>Usuário<input></label><label>Senha<input type=password id=s></label><button onclick="document.cookie='ok='+document.getElementById('s').value;location='/painel'">Entrar</button>`);
    const logado = req.headers.cookie?.includes("ok=segredo123");
    if (req.url === "/painel") return html(logado ? "<h1>Painel</h1><p>senha usada: segredo123</p><button>Sim</button><button>Sim</button>" : "<h1>Negado</h1>");
    if (req.url === "/fila") return res.end(JSON.stringify({ itens: ++pedidos >= 2 ? [{ estado: "pronto", senha: "xpto" }] : [] }));
    res.writeHead(404).end("{}");
  });
  await new Promise((r) => app.listen(0, "127.0.0.1", r));
  endereco = `http://127.0.0.1:${app.address().port}`;
});
after(() => app.close());

const DOC = "# X\n### RN-01 — entrar\n- Então vejo o painel\n### RN-02 — fila\n- Então fica pronto\n";
function projeto(config, doc = DOC) {
  const dir = mkdtempSync(join(tmpdir(), "prova-"));
  writeFileSync(join(dir, "prova.yaml"), config);
  const arquivo = join(dir, "ABC-1-entendimento.md");
  writeFileSync(arquivo, doc);
  return { arquivo, relatorio: join(dir, "ABC-1-provas.md"), ler: () => readFileSync(join(dir, "ABC-1-provas.md"), "utf8") };
}
const PAINEL = { regra: "RN-01", cenario: "painel", quando: [{ abrir: "/painel" }], entao: [{ ver: "Painel" }] };
const FILA = { regra: "RN-02", cenario: "fila", quando: [{ api: "GET /fila" }], entao: [{ api: "GET /fila", em: "itens", contem: { estado: "pronto" }, ate: 5 }] };

test("faz login uma vez, espera o job e não grava segredo", async () => {
  process.env.PROVA_SENHA = "segredo123";
  const p = projeto(`tela: ${endereco}\nlogin:\n  - abrir: /entrar\n  - preencher: { Senha: "\${PROVA_SENHA}" }\n  - clicar: Entrar\n  - ver: Painel\n`);
  const r = await provar(p.arquivo, { cenarios: [PAINEL, FILA] });
  assert.match(r.texto, /^✓ 2 de 2 provadas/);
  assert.ok(!/segredo123|xpto/.test(p.ler()));
});

test("mantém a marcação até a regra mudar", async () => {
  const p = projeto(`tela: ${endereco}\n`);
  await provar(p.arquivo, { cenarios: [{ ...PAINEL, entao: [{ ver: "Negado" }] }, FILA] });
  writeFileSync(p.relatorio, p.ler().replaceAll("- [ ]", "- [x]"));
  await provar(p.arquivo);
  assert.equal(p.ler().match(/- \[x\]/g).length, 2);
  writeFileSync(p.arquivo, DOC.replace("vejo o painel", "vejo outro painel"));
  await provar(p.arquivo, { regra: "RN-02" });
  assert.equal(p.ler().match(/- \[x\]/g).length, 1);
  assert.match(await regras(p.arquivo), /RN-01 a regra ou o cenário mudou/);
});

test("falhas dizem o motivo", async () => {
  const p = projeto(`tela: ${endereco}\nespera: 1\n`);
  const r = await provar(p.arquivo, { cenarios: [{ ...PAINEL, entao: [{ ver: "Sumiu" }] }] });
  assert.match(r.texto, /RN-01 "painel" \[resultado diferente\] Aparece "Sumiu": não apareceu \(na tela: Negado\)/);
  assert.match(r.texto, /RN-02 sem cenário/);
  const fora = projeto("tela: http://127.0.0.1:1\n");
  await assert.rejects(provar(fora.arquivo, { cenarios: [PAINEL] }), /a aplicação não respondeu em http:\/\/127\.0\.0\.1:1/);
  await assert.rejects(tela(p.arquivo, [{ abrir: "/painel" }, { clicar: "Nada" }]), /não achei "Nada"/);
});

test("lê regras em título, lista e tabela", () => {
  assert.deepEqual(lerRegras("### ABC-1-RN-01 — a\n- x\n## Outro\n- RN-02: citação").map((r) => r.id), ["RN-01"]);
  assert.deepEqual(lerRegras("- **RN-01**: a\n- RN-02: b").map((r) => r.nome), ["a", "b"]);
  assert.deepEqual(lerRegras("| ID | Regra |\n|---|---|\n| RN-01 | a | b |").map((r) => r.nome), ["a; b"]);
  assert.throws(() => lerRegras("### RN-01 a\n### RN-01 b"), /mais de uma vez/);
});
