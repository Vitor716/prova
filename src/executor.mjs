// Executa os cenários por fora da aplicação: navegador e HTTP, sem ler código.
import { mkdirSync, readdirSync, rmSync } from "node:fs";
import { join } from "node:path";
import { chromium, request } from "playwright-core";
import { acaoDe, gerarDados, lerRota, passosDoBloco, preencherVariaveis, usaTela } from "./cenario.mjs";
import { ErroDeUso } from "./documento.mjs";
import { moduloDe } from "./modulos/index.mjs";

const LIMITE_CORPO = 2000;
const curto = (s, n = 160) => (s.length > n ? `${s.slice(0, n)}…` : s);
const espera = (ms) => new Promise((r) => setTimeout(r, ms));
const caminho = (obj, rota) => (rota ? rota.split(".").reduce((o, k) => o?.[k], obj) : obj);

// Usa o navegador já instalado; nada é baixado.
async function abrirNavegador(cfg) {
  const canais = cfg.navegador ? [cfg.navegador] : ["chrome", "msedge", "chromium"];
  for (const channel of canais) {
    try {
      return await chromium.launch({ channel, headless: cfg.visivel !== true });
    } catch { /* tenta o próximo */ }
  }
  throw new ErroDeUso(`não consegui abrir o navegador (${canais.join(", ")}). Instale o Chrome ou o Edge`);
}

const FORMATOS = {
  "<texto>": (v) => typeof v === "string" && v.trim() !== "",
  "<numero>": (v) => typeof v === "number",
  "<data>": (v) => typeof v === "string" && /^\d{4}-\d\d-\d\d/.test(v) && !Number.isNaN(Date.parse(v)),
  "<uuid>": (v) => typeof v === "string" && /^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i.test(v),
};

function contem(real, esperado) {
  if (Object.hasOwn(FORMATOS, esperado)) return FORMATOS[esperado](real);
  if (esperado === null || typeof esperado !== "object") return real === esperado || (real != null && typeof real !== "object" && String(real) === String(esperado));
  if (Array.isArray(esperado)) return Array.isArray(real) && esperado.every((e) => real.some((r) => contem(r, e)));
  if (Array.isArray(real)) return real.some((r) => contem(r, esperado));
  return real !== null && typeof real === "object" && Object.entries(esperado).every(([k, v]) => k in real && contem(real[k], v));
}

// Mostra só os campos pedidos, do item da lista que mais se parece com o esperado.
function oQueVeio(alvo, esperado) {
  if (Array.isArray(alvo) && !alvo.length) return "a lista veio vazia";
  if (Array.isArray(esperado) && Array.isArray(alvo)) return `faltou ${esperado.filter((x) => !contem(alvo, x)).map((x) => JSON.stringify(x)).join(", ")}`;
  if (esperado === null || typeof esperado !== "object" || Array.isArray(esperado)) return "não está na resposta";
  const chaves = Object.keys(esperado);
  const iguais = (o) => chaves.filter((k) => contem(o?.[k], esperado[k])).length;
  const item = Array.isArray(alvo) ? alvo.reduce((m, o) => (iguais(o) > iguais(m) ? o : m), alvo[0]) : alvo;
  if (!item || typeof item !== "object" || (Array.isArray(alvo) && !iguais(item))) return Array.isArray(alvo) ? `nenhum dos ${alvo.length} itens tem isso` : "não está na resposta";
  return chaves.filter((k) => !contem(item[k], esperado[k])).map((k) => `${k} = ${k in item ? JSON.stringify(item[k]) : "não veio"}`).join(", ");
}

// Só acusa quando a ordem está errada tanto letra a letra quanto pela ordem alfabética do idioma.
const foraDeOrdem = (a, b) => (typeof a === "number" && typeof b === "number" ? a > b : String(a) > String(b) && String(a).localeCompare(String(b), "pt-BR") > 0);

function conferirLista(alvo, pede) {
  if (!Array.isArray(alvo)) return "a resposta não é uma lista; indique o caminho em `em`";
  if ("quantidade" in pede && alvo.length !== pede.quantidade) return `${alvo.length} na lista`;
  if ("todos" in pede) {
    if (!alvo.length) return "a lista veio vazia";
    const ruins = alvo.filter((o) => !contem(o, pede.todos));
    if (ruins.length) return `${ruins.length} de ${alvo.length} diferentes, como ${oQueVeio(ruins[0], pede.todos)}`;
  }
  if ("ordem" in pede) {
    if (alvo.length < 2) return `só ${alvo.length} na lista; não dá para ver a ordem`;
    const campo = pede.ordem.replace(/^-/, "");
    const valores = alvo.map((o) => caminho(o, campo));
    if (valores.some((v) => v === undefined)) return `há item sem ${campo}`;
    const i = valores.findIndex((v, n) => n > 0 && (pede.ordem.startsWith("-") ? foraDeOrdem(v, valores[n - 1]) : foraDeOrdem(valores[n - 1], v)));
    if (i > 0) return `${JSON.stringify(valores[i - 1])} veio antes de ${JSON.stringify(valores[i])}`;
  }
  return null;
}

// Texto como a pessoa lê: sem os códigos que o HTML e o JSON usam para acento e aspas.
const semCodigo = (t) => t.replace(/&#(\d{1,6});/g, (_, n) => String.fromCodePoint(Math.min(n, 0x10ffff))).replace(/&quot;/g, '"').replace(/&amp;/g, "&");
const legivel = (r) => (r.json === undefined ? semCodigo(r.texto) : JSON.stringify(r.json));

function conferirResposta(r, pede) {
  if (!r) return "nenhuma chamada de api antes desta conferência";
  const alvo = caminho(r.json, pede.em);
  const tem = (x) => (typeof x === "string" ? (Object.hasOwn(FORMATOS, x) ? contem(alvo, x) : pede.em ? (JSON.stringify(alvo) ?? "").includes(x) : r.texto.includes(x) || legivel(r).includes(x)) : contem(alvo, x));
  if ("status" in pede && ![pede.status].flat().includes(r.status)) return `status ${r.status}`;
  if ("contem" in pede && !tem(pede.contem)) return oQueVeio(alvo, pede.contem);
  if ("nao_contem" in pede && tem(pede.nao_contem)) return "está na resposta";
  for (const [nome, valor] of Object.entries(pede.cabecalhos_recebidos ?? {})) {
    const veio = r.cabecalhos[nome.toLowerCase()];
    if (valor === null ? veio !== undefined : !veio?.includes(valor)) return `cabeçalho ${nome} = ${veio ?? "não veio"}`;
  }
  return ["quantidade", "todos", "ordem"].some((k) => k in pede) ? conferirLista(alvo, pede) : null;
}

// Diz em palavras simples que tipo de defeito apareceu. Só compara os números; não usa IA.
function tipoDaFalha(r, pede) {
  if (!r || r.status >= 500) return "erro interno";
  const pedido = [pede.status ?? 200].flat()[0];
  if (pedido >= 400 && r.status < 400) return "aceitou o que devia barrar";
  if (pedido < 400 && r.status >= 400) return "barrou o que devia aceitar";
  if ("nao_contem" in pede && !conferirResposta(r, { em: pede.em, contem: pede.nao_contem })) return "mostrou o que não devia";
  return "resultado diferente";
}

// A mensagem que a aplicação deu, para a pessoa não precisar abrir a resposta inteira.
function mensagem(r) {
  if (r?.json === undefined) return semCodigo(/<title[^>]*>([^<]*)/i.exec(r?.texto ?? "")?.[1] ?? (/^\s*</.test(r?.texto ?? "") ? "" : r?.texto ?? "")).trim().replace(/\s+/g, " ");
  const o = Array.isArray(r.json) ? r.json[0] : r.json;
  if (!o || typeof o !== "object") return "";
  const textoDe = (x) => (typeof x === "string" ? x : x && typeof x === "object" ? x.mensagem ?? x.message ?? x.defaultMessage ?? x.detail ?? x.msg : null);
  const geral = textoDe(o) ?? textoDe(o.erro) ?? textoDe(o.error) ?? textoDe(o.title);
  const detalhe = textoDe([o.errors, o.erros, o.detalhes, o.details].flat().find((x) => textoDe(x)));
  return [...new Set([geral, detalhe].filter((x) => typeof x === "string" && x.trim()))].join(": ").trim().replace(/\s+/g, " ");
}
const recado = (r) => { const m = mensagem(r); return m ? ` ("${curto(m, 110)}")` : ""; };

// Troca o erro técnico do navegador por uma frase que diz o que fazer.
function traduzir(e, passo, espera) {
  const acao = acaoDe(passo);
  const alvo = typeof passo[acao] === "string" ? ` "${passo[acao]}"` : "";
  const naFrente = /(<[^>]+>)[^\n]*intercepts pointer events/.exec(e.message)?.[1];
  if (naFrente) return new Error(`${acao}${alvo}: outro elemento está na frente (${curto(naFrente, 80)}); feche o aviso ou a janela antes`);
  if (/element is not enabled/.test(e.message)) return new Error(`${acao}${alvo}: está desabilitado na tela`);
  if (/did not find some options/.test(e.message)) return new Error(`${acao} ${JSON.stringify(passo[acao])}: essa opção não existe na lista`);
  if (/Timeout \d+ms exceeded/.test(e.message)) return new Error(`${acao}${alvo}: não respondeu em ${acao === "abrir" || acao === "api" ? 30 : espera} s`);
  return e;
}

// Depois de um envio barrado, o navegador põe o foco no primeiro campo inválido.
const NO_NAVEGADOR = () => { const e = document.activeElement; return e?.form && !e.form.noValidate && e.validity?.valid === false ? `${e.labels?.[0]?.innerText.trim() ?? e.name}, ${e.validationMessage}` : null; };

class Sessao {
  constructor(cfg, page, http, vars = {}) {
    Object.assign(this, { cfg, page, http, vars: { ...vars }, ultima: null, passos: [], alvo: null });
  }

  ocultar(texto) {
    let t = texto;
    for (const s of this.cfg.segredos) t = t.replaceAll(s, "•••");
    for (const c of this.cfg.ocultar) t = t.replace(new RegExp(`("${c.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}"\\s*:\\s*)("(?:[^"\\\\]|\\\\.)*"|[^,}\\]\\s]+)`, "gi"), '$1"•••"');
    return t;
  }

  registrar(texto, detalhe) {
    this.passos.push({ texto: this.ocultar(texto), detalhe: detalhe && this.ocultar(detalhe) });
  }

  // Espera aparecer exatamente um elemento visível, do jeito mais específico para o mais solto.
  async achar(candidatos, nome) {
    const fim = Date.now() + this.cfg.espera * 1000;
    for (;;) {
      for (const c of candidatos) {
        const visiveis = c.filter({ visible: true });
        const n = await visiveis.count();
        if (n === 1) return visiveis;
        if (n > 1) throw new Error(`"${nome}" aparece ${n} vezes na tela; use um nome mais específico ou css=`);
      }
      if (Date.now() > fim) throw new Error(`não achei "${nome}" na tela${await this.avisos()}`);
      await espera(100);
    }
  }

  async avisos() {
    const textos = await this.page.locator("[role=alert],[role=status],h1").filter({ visible: true }).allInnerTexts().catch(() => []);
    const t = textos.map((x) => x.trim()).filter(Boolean).join(" / ");
    const barrado = await this.page.evaluate(NO_NAVEGADOR).catch(() => null);
    if (barrado) return ` (o navegador não deixou enviar: ${barrado}; use {barrado:"Rótulo"})`;
    return t ? ` (na tela: ${curto(t, 120)})` : "";
  }

  campo(nome) {
    const p = this.page;
    if (nome.startsWith("css=")) return this.achar([p.locator(nome)], nome);
    return this.achar([p.getByLabel(nome, { exact: true }), p.getByLabel(nome), p.getByPlaceholder(nome, { exact: true })], nome);
  }

  clicavel(nome) {
    const p = this.page;
    if (nome.startsWith("css=")) return this.achar([p.locator(nome)], nome);
    const papeis = ["button", "link", "tab", "menuitem", "option"];
    const por = (exact) => papeis.map((r) => p.getByRole(r, { name: nome, exact }));
    // O texto que a pessoa lê no botão vale mais que um pedaço do nome de outro botão.
    const escrito = p.locator("button,a,summary,[role=button],[role=link],[role=tab],[role=menuitem]").filter({ has: p.getByText(nome, { exact: true }) });
    const direto = p.getByText(nome, { exact: true }).and(p.locator("button,a,summary,[role=button],[role=link],[role=tab],[role=menuitem]"));
    return this.achar([...por(true), escrito.or(direto), ...por(false), p.getByText(nome, { exact: true })], nome);
  }

  requisicao({ api, corpo, cabecalhos }) {
    const { metodo, apelido, rota } = lerRota(api);
    const base = apelido ? this.cfg.apis[apelido] : this.cfg.api;
    const headers = {};
    for (const [nome, modelo] of Object.entries({ ...this.cfg.cabecalhos, ...cabecalhos })) {
      if (modelo === null) continue; // null tira o cabeçalho, para provar o acesso sem login
      if (this.entrando && /\{\{/.test(modelo)) continue; // no login, o token ainda não existe
      headers[nome] = String(preencherVariaveis(modelo, this.vars));
    }
    return { url: base.replace(/\/$/, "") + rota, metodo, headers, corpo };
  }

  async chamar(passo) {
    const { url, metodo, headers, corpo } = this.requisicao(passo);
    // Texto vai byte a byte: o Playwright consertaria um JSON quebrado de propósito.
    const envio = passo.formulario ? { form: passo.formulario } : { data: typeof corpo === "string" ? Buffer.from(corpo) : corpo };
    const r = await this.http.fetch(url, { method: metodo, ...envio, headers, failOnStatusCode: false, maxRedirects: 0, timeout: 30000 });
    const texto = await r.text();
    let json;
    try { json = JSON.parse(texto); } catch { /* resposta sem JSON */ }
    this.ultima = { api: passo.api, status: r.status(), texto, json, cabecalhos: r.headers() };
  }

  registrarChamada(passo) {
    const r = this.ultima;
    const corpo = r.json === undefined ? r.texto : JSON.stringify(r.json, null, 2);
    const enviado = passo.formulario ?? passo.corpo;
    const envio = enviado === undefined ? "" : `\n${typeof enviado === "string" ? enviado : JSON.stringify(enviado, null, 2)}`;
    // Oculta antes de cortar, para o corte não deixar metade de um segredo à mostra.
    this.registrar(`Chamar ${passo.api}`, `${passo.api}${envio}\n\nHTTP ${r.status}\n${curto(this.ocultar(corpo), LIMITE_CORPO)}`);
  }

  async agir(modelo, exigirSucesso) {
    const passo = preencherVariaveis(modelo, this.vars);
    try {
      await this.fazer(passo, exigirSucesso);
    } catch (e) {
      throw traduzir(e, passo, this.cfg.espera);
    }
  }

  async fazer(passo, exigirSucesso) {
    const acao = acaoDe(passo);
    const v = passo[acao];
    if (acao === "abrir") {
      await this.page.goto(this.cfg.tela.replace(/\/$/, "") + v, { waitUntil: "load" });
      this.registrar(`Abrir ${v}`);
    } else if (acao === "clicar") {
      const alvo = await this.clicavel(v);
      const nomes = v.startsWith("css=") ? [v] : await alvo.evaluate((e) => [e.getAttribute("aria-label"), e.innerText, e.value]).then((l) => l.filter((x) => typeof x === "string").map((x) => x.replace(/\s+/g, " ").trim()).filter(Boolean)).catch(() => [v]);
      await alvo.click();
      // Se o nome só bateu em parte, o documento mostra em que se clicou de verdade.
      this.registrar(`Clicar em ${v}${nomes.length && !nomes.some((n) => n.toLowerCase().includes(v.toLowerCase())) ? ` (${curto(nomes[0], 60)})` : ""}`);
    } else if (acao === "marcar") {
      await (await this.campo(v)).check();
      this.registrar(`Marcar ${v}`);
    } else if (acao === "preencher") {
      for (const [nome, valor] of Object.entries(v)) {
        const campo = await this.campo(nome);
        await campo.fill(String(valor));
        const senha = (await campo.getAttribute("type")) === "password";
        this.registrar(`Preencher ${nome} com ${senha ? "•••" : valor}`);
      }
    } else if (acao === "escolher") {
      for (const [nome, opcao] of Object.entries(v)) {
        const campo = await this.campo(nome);
        if (await campo.evaluate((e) => e.tagName === "SELECT")) await campo.selectOption({ label: String(opcao) });
        else {
          await campo.click();
          await (await this.achar([this.page.getByRole("option", { name: String(opcao), exact: true })], opcao)).click();
        }
        this.registrar(`Escolher ${opcao} em ${nome}`);
      }
    } else if (acao === "api") {
      await this.chamar(passo);
      this.registrarChamada(passo);
      const problema = conferirResposta(this.ultima, passo);
      if (problema) throw new Error(`${passo.api}: ${problema}${recado(this.ultima)}; esperado ${descrever(passo)}`);
      if (exigirSucesso && !("status" in passo) && this.ultima.status >= 400) throw new Error(`${passo.api} devolveu ${this.ultima.status}${recado(this.ultima)}`);
    } else if (acao === "guardar") {
      for (const [nome, rota] of Object.entries(v)) {
        const valor = caminho(this.ultima?.json, rota);
        if (valor === undefined) throw new Error(`a última resposta (status ${this.ultima?.status ?? "nenhum"}) não tem "${rota}"${recado(this.ultima)}`);
        this.vars[nome] = valor;
        if (/token|senha|password|secret/i.test(nome) && typeof valor === "string" && valor.length >= 8) this.cfg.segredos.push(valor);
      }
    } else if (acao === "usar") await this.usarBloco(v, passo.como ?? "");
  }

  // Roda um preparo do prova.yaml. No documento ele ocupa uma linha só.
  async usarBloco(nome, sufixo) {
    const bloco = this.cfg.blocos?.[nome];
    if (!bloco) throw new Error(`o bloco ${nome} não existe no prova.yaml`);
    const { vars: fora, passos } = this;
    this.vars = { ...fora, ...gerarDados(bloco.dados) };
    this.passos = [];
    try {
      for (const p of passosDoBloco(bloco)) await this.agir(p, true);
    } catch (e) {
      throw new Error(`bloco ${nome}: ${e.message}`);
    } finally {
      const novas = Object.entries(this.vars).filter(([k, x]) => fora[k] !== x);
      this.vars = { ...fora, ...Object.fromEntries(novas.map(([k, x]) => [k + sufixo, x])) };
      this.passos = passos;
      this.ultima = null;
    }
    this.registrar(`Preparar: ${nome}${sufixo && ` (${sufixo})`}`);
  }

  // Devolve { texto, problema }; problema nulo quer dizer que conferiu.
  async conferir(modelo) {
    const passo = preencherVariaveis(modelo, this.vars);
    const acao = acaoDe(passo);
    const v = passo[acao];
    if (acao === "ver") {
      const alvo = this.page.getByText(v).filter({ visible: true }).first();
      const ok = await alvo.waitFor({ timeout: this.cfg.espera * 1000 }).then(() => true, () => false);
      if (ok) this.alvo = alvo;
      return { texto: `Aparece "${v}"`, problema: ok ? null : `não apareceu${await this.avisos()}` };
    }
    if (acao === "nao_ver") {
      const n = await this.page.getByText(v).filter({ visible: true }).count();
      return { texto: `Não aparece "${v}"`, problema: n ? "apareceu" : null };
    }
    if (acao === "valor") {
      const erros = [];
      for (const [nome, esperado] of Object.entries(v)) {
        this.alvo = await this.campo(nome);
        const real = await this.alvo.inputValue();
        if (real !== String(esperado)) erros.push(`${nome} tem "${real}"`);
      }
      return { texto: `Campos: ${Object.entries(v).map(([k, x]) => `${k} = ${x}`).join(", ")}`, problema: erros.join("; ") || null };
    }
    if (acao === "barrado") {
      this.alvo = await this.campo(v);
      const barrou = await this.page.evaluate(NO_NAVEGADOR);
      const focado = await this.alvo.evaluate((e) => e === document.activeElement);
      return { texto: `O navegador não deixa enviar: ${v}`, problema: barrou && focado ? null : "deixou enviar", tipo: "aceitou o que devia barrar" };
    }
    const daResposta = (texto, problema, pede) => ({
      texto,
      problema: problema && problema + recado(this.ultima),
      tipo: problema && tipoDaFalha(this.ultima, pede),
      // Recusou, mas o cenário não disse por quê: pode ter sido por outro motivo.
      recusa: !problema && "status" in pede && [pede.status].flat().every((n) => n >= 400) && !("contem" in pede) ? `${this.ultima.status}${recado(this.ultima)}` : undefined,
    });
    if (acao === "resposta") return daResposta(`${this.ultima?.api ?? "Resposta"}: ${descrever(v)}`, conferirResposta(this.ultima, v), v);
    if (acao === "api") {
      const fim = Date.now() + (passo.ate ?? 0) * 1000;
      let problema;
      for (;;) {
        await this.chamar(passo);
        problema = conferirResposta(this.ultima, passo);
        if (!problema || Date.now() >= fim) break;
        await espera(1000);
      }
      this.registrarChamada(passo);
      return daResposta(`${passo.api}: ${descrever(passo)}`, problema, passo);
    }
    await this.agir(modelo, true);
    return null;
  }

  async fotografar(arquivo, destacar, inteira = false) {
    if (destacar && this.alvo) {
      await this.alvo.scrollIntoViewIfNeeded().catch(() => {});
      await this.alvo.evaluate((e) => { e.style.outline = "3px solid #e11d48"; e.style.outlineOffset = "3px"; }).catch(() => {});
    }
    await this.page.screenshot({ path: arquivo, fullPage: inteira });
  }
}

function descrever(p) {
  const s = [];
  if ("status" in p) s.push(`status ${[p.status].flat().join(" ou ")}`);
  if ("contem" in p) s.push(`contém ${JSON.stringify(p.contem)}`);
  if ("nao_contem" in p) s.push(`não contém ${JSON.stringify(p.nao_contem)}`);
  if ("quantidade" in p) s.push(`${p.quantidade} na lista`);
  if ("todos" in p) s.push(`todos com ${JSON.stringify(p.todos)}`);
  if ("ordem" in p) s.push(`em ordem ${p.ordem.startsWith("-") ? "decrescente" : "crescente"} de ${p.ordem.replace(/^-/, "")}`);
  if ("cabecalhos_recebidos" in p) s.push(`cabeçalhos ${JSON.stringify(p.cabecalhos_recebidos)}`);
  return s.join(", ");
}

const motivo = (e) => curto(e.message.split("\n")[0].replace(/^\w+(\.\w+)*: /, ""), 200);

async function rodarCenario(c, modulo, cfg, abrirSessao, pastaPrints, prefixo) {
  const quando = c.quando ?? [];
  const entao = c.entao ?? [];
  const s = await abrirSessao(modulo?.tela || [...(c.dado ?? []), ...quando, ...entao].some(usaTela));
  const r = { cenario: c.cenario, modulo: modulo?.nome, conferencias: [], prints: [], erro: null };
  const foto = async (nome, legenda, destacar, inteira) => {
    if (!pastaPrints) return;
    const arquivo = `${prefixo}-${nome}.png`;
    await s.fotografar(join(pastaPrints, arquivo), destacar, inteira);
    r.prints.push({ arquivo, legenda });
  };
  const anotar = (texto, problema, tipo, chave = texto, recusa) => r.conferencias.push({ chave, texto: s.ocultar(texto), problema: problema ? s.ocultar(problema) : null, ...(problema && { tipo: tipo ?? "resultado diferente" }), ...(recusa && { recusa: s.ocultar(recusa) }) });
  const naTela = () => s.page && s.page.url() !== "about:blank";
  let etapa = "dado";
  try {
    s.vars = { ...s.vars, ...gerarDados(c.dados) };
    for (const p of c.dado ?? []) await s.agir(p, true);
    etapa = "quando";
    if (modulo) {
      etapa = modulo.nome;
      const cookies = (await s.http.storageState()).cookies;
      await modulo.rodar(c[modulo.nome], {
        cfg,
        pagina: s.page,
        abrir: (rota) => s.agir({ abrir: rota }, true),
        preencher: (v, novas) => preencherVariaveis(v, { ...s.vars, ...novas }),
        // Uma chamada pronta para o fetch do Node, com o login e os cabeçalhos do projeto.
        requisicao: (passo) => {
          const { url, metodo, headers, corpo } = s.requisicao(passo);
          const daqui = cookies.filter((k) => new URL(url).hostname.endsWith(k.domain.replace(/^\./, ""))).map((k) => `${k.name}=${k.value}`).join("; ");
          return { url, opcoes: { method: metodo, headers: { ...(corpo !== undefined && { "content-type": "application/json" }), ...(daqui && { cookie: daqui }), ...headers }, body: corpo === undefined ? undefined : JSON.stringify(corpo) } };
        },
        registrar: (texto, detalhe) => s.registrar(texto, detalhe),
        conferir: anotar,
        medir: (medidas) => { r.medidas = medidas; },
        foto: (nome, legenda) => foto(nome, legenda, false, true),
      });
    }
    const recusadas = [];
    const ultimoClique = quando.findLastIndex((p) => "clicar" in p);
    for (const [i, p] of quando.entries()) {
      if (i === ultimoClique && naTela()) await foto("antes", "Antes de confirmar");
      await s.agir(p, false);
      if (p.api && !("status" in p) && s.ultima.status >= 400) recusadas.push({ i, r: s.ultima });
    }
    etapa = "entao";
    // Um erro que o cenário não confere é a causa do que vem depois, então aparece primeiro.
    const confere = entao.findIndex((p) => "resposta" in p);
    const outraApi = entao.findIndex((p) => "api" in p);
    const conferida = confere >= 0 && (outraApi < 0 || confere < outraApi) ? quando.findLastIndex((p) => "api" in p) : -1;
    for (const x of recusadas) if (x.i !== conferida) anotar(`${x.r.api}: aceito`, `status ${x.r.status}${recado(x.r)}`, tipoDaFalha(x.r, {}), `entao q${x.i}`);
    // O print sai logo após a última conferência de tela, antes que um aviso temporário suma.
    const ultimaTela = entao.findLastIndex(usaTela);
    for (const [i, p] of entao.entries()) {
      const x = await s.conferir(p);
      if (x) anotar(x.texto, x.problema, x.tipo, `entao ${i}`, x.recusa);
      if (i === ultimaTela) await foto("depois", "Resultado", true);
    }
  } catch (e) {
    r.erro = s.ocultar(`${etapa}: ${motivo(e)}`);
    if (naTela()) await foto("erro", "Onde parou").catch(() => {});
  }
  r.passos = s.passos;
  r.ok = !r.erro && r.conferencias.length > 0 && r.conferencias.every((x) => !x.problema);
  await s.fechar();
  return r;
}

async function comAmbiente(cfg, usar) {
  let navegador = null;
  let estado;
  const contexto = async () => {
    navegador ??= await abrirNavegador(cfg);
    const ctx = await navegador.newContext({ viewport: { width: 1280, height: 720 }, locale: cfg.idioma ?? "pt-BR", storageState: estado });
    ctx.setDefaultTimeout(cfg.espera * 1000);
    ctx.setDefaultNavigationTimeout(30000);
    return ctx;
  };
  let logado = {};
  const abrir = async (comTela) => {
    if (comTela && !cfg.tela) throw new ErroDeUso("o cenário usa tela, mas o prova.yaml não tem `tela`");
    const ctx = comTela ? await contexto() : await request.newContext({ storageState: estado });
    const s = new Sessao(cfg, comTela ? await ctx.newPage() : null, comTela ? ctx.request : ctx, logado);
    s.fechar = () => (comTela ? ctx.close() : ctx.dispose());
    return s;
  };
  const abrirSessao = async (comTela) => {
    if (cfg.login && !estado) {
      const s = await abrir(cfg.login.some(usaTela));
      s.entrando = true;
      try {
        for (const p of cfg.login) "ver" in p ? await s.achar([s.page.getByText(p.ver).first()], p.ver) : await s.agir(p, true);
      } catch (e) {
        throw new ErroDeUso(`o login do prova.yaml falhou: ${s.ocultar(motivo(e))}`);
      }
      logado = s.vars;
      estado = await s.http.storageState();
      await s.fechar();
    }
    return abrir(comTela);
  };
  try {
    return await usar(abrirSessao);
  } finally {
    await navegador?.close();
  }
}

// Sem a aplicação no ar, todo cenário falharia pelo mesmo motivo. Melhor dizer isso uma vez só.
async function estaNoAr(cfg) {
  for (const url of new Set([cfg.tela, cfg.api, ...Object.values(cfg.apis ?? {})].filter(Boolean))) {
    try {
      const r = await fetch(url, { redirect: "manual", signal: AbortSignal.timeout(15000) });
      await r.body?.cancel();
    } catch (e) {
      if (e.name === "TimeoutError" || /ECONNREFUSED|ENOTFOUND|EAI_AGAIN|bad port/.test(`${e.cause?.code} ${e.cause?.message}`)) throw new ErroDeUso(`a aplicação não respondeu em ${url}. Suba o ambiente de teste e rode de novo`);
    }
  }
}

export async function rodar(cfg, modulos, cenarios, pastaPrints) {
  await estaNoAr(cfg);
  mkdirSync(pastaPrints, { recursive: true });
  const ids = new Set(cenarios.map((c) => c.regra));
  for (const f of readdirSync(pastaPrints)) if (f.endsWith(".png") && ids.has(f.match(/^(RNF?-?\d+)-/)?.[1])) rmSync(join(pastaPrints, f));
  const conta = {};
  return comAmbiente(cfg, async (abrirSessao) => {
    const saida = [];
    for (const c of cenarios) {
      const n = (conta[c.regra] = (conta[c.regra] ?? 0) + 1);
      const modulo = moduloDe(c, modulos);
      const r = await rodarCenario(c, modulo, cfg, abrirSessao, pastaPrints, `${c.regra}-${n}`);
      // Falhou: roda mais uma vez, sem prints. Se passar, a falha vai e volta, e isso é outro tipo de problema.
      // Aceitar ou mostrar o que não devia uma única vez já é defeito, e repetir com o dado gravado o esconderia.
      const certeza = /^(aceitou|mostrou)/.test(r.conferencias.find((x) => x.problema)?.tipo ?? "");
      if (!r.ok && !modulo && !certeza && cfg.repetir !== false && (await rodarCenario(c, modulo, cfg, abrirSessao, null, "")).ok) {
        r.intermitente = true;
        if (r.erro) { r.conferencias.push({ chave: "entao", texto: "Chega ao fim", problema: r.erro, tipo: "" }); r.erro = null; }
        for (const x of r.conferencias) if (x.problema) Object.assign(x, { tipo: "falha intermitente", problema: `${x.problema}; na segunda vez passou` });
      }
      saida.push({ regra: c.regra, ...r });
    }
    return saida;
  });
}

const PAPEIS = /^\s*- (heading|button|link|textbox|searchbox|spinbutton|combobox|checkbox|radio|tab|menuitem|alert|status)\b/;

// Lista enxuta do que dá para usar na tela; nunca devolve a página nem a imagem.
export function olharTela(cfg, passos, maximo = 40) {
  return comAmbiente(cfg, async (abrirSessao) => {
    const s = await abrirSessao(true);
    try {
      for (const p of passos) await s.agir(p, true);
      await s.page.waitForLoadState("networkidle", { timeout: 3000 }).catch(() => {});
      const arvore = await s.page.locator("body").ariaSnapshot();
      const itens = arvore.split("\n").filter((l) => PAPEIS.test(l))
        .map((l) => curto(l.trim().replace(/^- /, "").replace(/ \[[^\]]*\]/g, "").replace(/\p{Co}\s*/gu, "").replace(/:$/, ""), 90))
        .filter((l) => /"|:/.test(l)); // sem nome, não dá para usar
      const semRotulo = await s.page.locator("input:visible,select:visible,textarea:visible").evaluateAll((es) =>
        es.filter((e) => !e.labels?.length && !e.ariaLabel && !e.getAttribute("aria-labelledby") && !e.placeholder && e.type !== "submit" && e.type !== "button")
          .map((e) => (e.id ? `css=#${CSS.escape(e.id)}` : e.name ? `css=[name="${e.name}"]` : null)).filter(Boolean));
      const todos = [...new Set([...itens, ...semRotulo.map((x) => `sem rótulo: ${x}`)])];
      const resto = todos.length - maximo;
      return s.ocultar([...todos.slice(0, maximo), ...(resto > 0 ? [`+${resto} ocultos`] : [])].join("\n") || "nenhum elemento utilizável");
    } catch (e) {
      throw new ErroDeUso(s.ocultar(motivo(e)));
    } finally {
      await s.fechar();
    }
  });
}
