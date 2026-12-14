// Cada teste aqui nasceu de um erro da própria ferramenta, visto ao rodá-la em projetos públicos.
import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import http from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, before, test } from "node:test";
import { gerarDados } from "../src/cenario.mjs";
import { pontos } from "../src/historico.mjs";
import { provar, provarPasta, tela } from "../src/prova.mjs";

let app, endereco, vezes = 0;
const cadastrados = new Set();
before(async () => {
  app = http.createServer(async (req, res) => {
    let corpo = "";
    for await (const x of req) corpo += x;
    const json = (status, o, h = {}) => res.writeHead(status, { "content-type": "application/json", ...h }).end(JSON.stringify(o));
    if (req.url === "/tela") {
      return res.writeHead(200, { "content-type": "text/html; charset=utf-8" }).end(`<button aria-label="fechar cookies" onclick="r.textContent='cookies'">x</button>
        <button aria-label="Fechar janela de boas-vindas" onclick="r.textContent='janela'"><i>*</i><span>Fechar</span></button>
        <form onsubmit="r.textContent='enviou';return false"><label>Data<input type=date min=2030-01-01 name=d></label><button>Salvar</button></form>
        <div style="position:relative"><button id=b>Coberto</button><div class=aviso style="position:absolute;inset:0">aviso</div></div>
        <a href=#><i></i> Início</a><a href=#></a><p id=r></p>`);
    }
    if (req.url === "/eco") {
      try { JSON.parse(corpo); } catch { return json(500, { message: "JSON inválido" }); }
      return json(200, { ok: true });
    }
    if (req.url === "/form") return json(200, { tipo: req.headers["content-type"], corpo });
    if (req.url === "/instavel") return json(vezes++ % 2 ? 200 : 503, {});
    if (req.url === "/lista") return json(200, [{ id: 1, n: 3, uf: "PE" }, { id: "b", n: 2, uf: "SP" }, { id: "c", n: 5, uf: "PE" }], { "x-total": "3" });
    if (req.url === "/nome") return res.writeHead(200, { "content-type": "application/json" }).end('{"nome":"Jos\\u00e9"}');
    if (req.url === "/cadastro") {
      if (cadastrados.has(corpo)) return json(400, { message: "Validation error", errors: [{ field: "email", message: "email must be unique" }] });
      cadastrados.add(corpo);
      return json(201, {});
    }
    json(404, { message: "não existe" });
  });
  await new Promise((r) => app.listen(0, "127.0.0.1", r));
  endereco = `http://127.0.0.1:${app.address().port}`;
});
after(() => app.close());

function projeto() {
  const dir = mkdtempSync(join(tmpdir(), "prova-"));
  writeFileSync(join(dir, "prova.yaml"), `tela: ${endereco}\nespera: 1\n`);
  const arquivo = join(dir, "X-entendimento.md");
  writeFileSync(arquivo, "### RN-01 — a\n- Então b\n");
  return { dir, arquivo, ler: () => readFileSync(join(dir, "X-provas.md"), "utf8") };
}
const um = async (c, p = projeto()) => ({ ...(await provar(p.arquivo, { cenarios: [{ regra: "RN-01", cenario: "x", ...c }] })), doc: p.ler() });

test("JSON quebrado vai quebrado", async () => {
  const r = await um({ quando: [{ api: "POST /eco", corpo: "{quebrado", cabecalhos: { "content-type": "application/json" } }], entao: [{ resposta: { status: 400 } }] });
  assert.match(r.texto, /\[erro interno\].*status 500 \("JSON inválido"\)/);
});

test("formulário vai como formulário", async () => {
  const r = await um({ quando: [{ api: "POST /form", formulario: { a: "1" } }], entao: [{ resposta: { contem: { tipo: "application/x-www-form-urlencoded", corpo: "a=1" } } }] });
  assert.ok(r.ok, r.texto);
});

test("o @ do e-mail não vira letra", () => {
  assert.match(gerarDados({ e: "ana-##@lab.test" }).e, /^ana-\d\d@lab\.test$/);
  assert.match(gerarDados({ p: "@@@#@##" }).p, /^[A-Z]{3}\d[A-Z]\d\d$/);
});

test("clica no botão pelo texto escrito, não por um pedaço do nome de outro", async () => {
  const r = await um({ quando: [{ abrir: "/tela" }, { clicar: "Fechar" }], entao: [{ ver: "janela" }] });
  assert.ok(r.ok, r.texto);
});

test("diz que outro elemento está na frente", async () => {
  const r = await um({ quando: [{ abrir: "/tela" }, { clicar: "Coberto" }], entao: [{ ver: "janela" }] });
  assert.match(r.texto, /clicar "Coberto": outro elemento está na frente \(<div class="aviso">/);
});

test("reconhece o campo que o navegador não deixou enviar", async () => {
  const quando = [{ abrir: "/tela" }, { preencher: { Data: "2020-01-01" } }, { clicar: "Salvar" }];
  assert.ok((await um({ quando, entao: [{ barrado: "Data" }] })).ok);
  assert.match((await um({ quando, entao: [{ ver: "Data inválida" }] })).texto, /o navegador não deixou enviar: Data, /);
  const livre = await um({ quando: [{ abrir: "/tela" }, { preencher: { Data: "2031-01-01" } }, { clicar: "Salvar" }], entao: [{ barrado: "Data" }] });
  assert.match(livre.texto, /\[aceitou o que devia barrar\].*deixou enviar/);
});

test("erro que o cenário não confere aparece como causa", async () => {
  const r = await um({ quando: [{ api: "DELETE /nada" }], entao: [{ api: "GET /nada", status: 404 }] });
  assert.match(r.texto, /\[barrou o que devia aceitar\] DELETE \/nada: aceito: status 404 \("não existe"\)/);
});

test("avisa quando a recusa pode ter sido por outro motivo", async () => {
  const c = { quando: [{ api: "POST /cadastro", corpo: { email: "" } }], entao: [{ resposta: { status: 400 } }] };
  assert.match((await um(c)).texto, /\[aceitou o que devia barrar\].*status 201$/m); // não vira intermitente
  const r = await um(c);
  assert.match(r.texto, /^Confira se a recusa foi pelo motivo da regra: RN-01 400 \("Validation error: email must be unique"\)/);
  assert.match(r.doc, /recusou com 400/);
});

test("falha que vai e volta sai como intermitente", async () => {
  vezes = 0;
  const r = await um({ quando: [{ api: "GET /instavel" }], entao: [{ resposta: { status: 200 } }] });
  assert.match(r.texto, /\[falha intermitente\].*status 503; na segunda vez passou/);
  assert.equal(r.ok, false);
});

test("confere tipo, todos os itens, ordem e cabeçalho", async () => {
  const lista = (resposta) => um({ quando: [{ api: "GET /lista" }], entao: [{ resposta }] });
  assert.ok((await lista({ todos: { n: "<numero>", uf: "<texto>" }, cabecalhos_recebidos: { "X-Total": "3" } })).ok);
  assert.match((await lista({ todos: { id: "<texto>" } })).texto, /1 de 3 diferentes, como id = 1/);
  assert.match((await lista({ todos: { uf: "PE" } })).texto, /1 de 3 diferentes, como uf = "SP"/);
  assert.match((await lista({ ordem: "n" })).texto, /3 veio antes de 2/);
  assert.match((await lista({ cabecalhos_recebidos: { "x-total": null } })).texto, /cabeçalho x-total = 3/);
  assert.ok((await um({ quando: [{ api: "GET /nome" }], entao: [{ resposta: { contem: "José" } }] })).ok);
});

test("a lista da tela vem sem ícone e sem item sem nome", async () => {
  const t = await tela(projeto().arquivo, [{ abrir: "/tela" }]);
  assert.match(t, /^link "Início"$/m);
  assert.doesNotMatch(t, /^link$/m);
});

test("um projeto com problema não impede os outros", async () => {
  const a = projeto(), b = projeto();
  await um({ quando: [{ api: "GET /lista" }], entao: [{ resposta: { status: 200 } }] }, a);
  const raiz = mkdtempSync(join(tmpdir(), "prova-"));
  const { cpSync } = await import("node:fs");
  cpSync(a.dir, join(raiz, "b"), { recursive: true });
  cpSync(b.dir, join(raiz, "a"), { recursive: true });
  writeFileSync(join(raiz, "a", "X-cenarios.yaml"), "- {quebrado");
  const r = await provarPasta(raiz);
  assert.match(r.texto, /✗ não rodou: X-cenarios\.yaml[\s\S]*✓ 1 de 1 provadas/);
});

test("falha intermitente só conta como corrigida depois de passar três vezes", () => {
  const rodada = (falhas) => ({ quando: "2026-01-01", regras: [{ id: "RN-01", assinatura: "a", ok: !falhas.length, parou: [], falhas }] });
  const falha = rodada([{ cenario: "x", chave: "entao", tipo: "falha intermitente" }]);
  const ok = rodada([]);
  assert.equal(pontos([falha, ok, ok])[0].situacao, "aberto");
  assert.equal(pontos([falha, ok, ok, falha, ok])[0].situacao, "aberto");
  assert.equal(pontos([falha, ok, ok, ok])[0].situacao, "corrigido");
});
