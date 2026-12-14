// Formato dos cenários: o guia que a IA lê, a validação e as variáveis.
import { ErroDeUso } from "./documento.mjs";

const GUIA = `Cenário (JSON): {regra, cenario, dados?, dado?, quando, entao}. dado/quando/entao são listas de passos.
Passos: {abrir:"/rota"} {clicar:"Salvar"} {preencher:{"Rótulo":"valor"}} {escolher:{"Rótulo":"opção"}} {marcar:"Rótulo"} {api:"POST /rota",corpo:{} ou formulario:{},cabecalhos?:{Nome:"valor ou null para tirar"}} {guardar:{id:"caminho.no.json"}} {usar:"bloco",como?:"B"}
Só em entao: {ver:"texto"} {nao_ver:"texto"} {valor:{"Rótulo":"valor"}} {barrado:"Rótulo"} (o navegador não deixou enviar) {resposta:{status:409 ou [400,409],contem:"texto ou {campo:valor}"}} (última api) {api:"GET /rota",status?,contem?,nao_contem?,todos?:{campo:valor},ordem?:"-campo",quantidade?,cabecalhos_recebidos?:{},em?:"caminho da lista",ate?:segundos}
No lugar de um valor: <texto> <numero> <data> <uuid> conferem só o tipo.
dados:{placa:"@@@#@##",doc:"<cpf>"} gera valor novo por execução (@ letra, # dígito, <cpf>, <cnpj>, <cpf-mascara>, <cnpj-mascara>, <hoje>, <hoje+3>, <mes>); use com {{placa}}. Elemento sem rótulo: "css=#id".
Regra que não dá para ver por fora: {regra, manual:"motivo"}.
Cubra cada parte do Então. Se a regra grava ou impede gravar, confirme com outra consulta. Se falhar por erro do sistema, não afrouxe o cenário: avise o usuário. Chamada com erro em quando só é aceita se o cenário conferir o status.`;

// O guia que a IA lê, com o que este projeto tem: módulos, outras APIs e blocos prontos.
export function guia(cfg, modulos) {
  const extra = modulos.map((m) => m.guia);
  if (cfg?.apis) extra.push(`Outras APIs: {api:"POST ${Object.keys(cfg.apis)[0]}:/rota"} (${Object.keys(cfg.apis).join(", ")})`);
  for (const [nome, b] of Object.entries(cfg?.blocos ?? {})) extra.push(`{usar:"${nome}"} dá ${variaveisDoBloco(b, cfg.blocos).map((v) => `{{${v}}}`).join(" ")}; com como:"B" os nomes ganham B no fim`);
  return [GUIA, ...extra].join("\n");
}
export const passosDoBloco = (b) => (Array.isArray(b) ? b : b.passos);
const variaveisDoBloco = (b, blocos) => [...new Set([...Object.keys(b.dados ?? {}), ...passosDoBloco(b).flatMap((p) => (p.usar ? variaveisDoBloco(blocos[p.usar], blocos).map((v) => v + (p.como ?? "")) : Object.keys(p.guardar ?? {})))])];

const ACOES = ["abrir", "clicar", "preencher", "escolher", "marcar", "api", "guardar", "usar"];
const CONFERENCIAS = ["ver", "nao_ver", "valor", "barrado", "resposta"];
const CHECA = ["status", "contem", "nao_contem", "todos", "ordem", "quantidade", "cabecalhos_recebidos"];
const DA_API = ["corpo", "formulario", "cabecalhos", "em", "ate", ...CHECA];
const ROTA_API = /^(GET|POST|PUT|PATCH|DELETE) (?:([a-z]\w*):)?(\/(?!\/).*)$/s;

export const acaoDe = (passo) => Object.keys(passo).find((k) => ACOES.includes(k) || CONFERENCIAS.includes(k));
export const usaTela = (passo) => !["api", "guardar", "resposta", "usar"].includes(acaoDe(passo));
export function lerRota(api) {
  const m = ROTA_API.exec(api);
  return m && { metodo: m[1], apelido: m[2], rota: m[3] };
}

export function validarPassos(passos, onde, conferindo = false) {
  if (!Array.isArray(passos)) throw new ErroDeUso(`${onde}: precisa ser uma lista de passos`);
  passos.forEach((p, i) => {
    const local = `${onde} passo ${i + 1}`;
    const acao = p && typeof p === "object" ? acaoDe(p) : null;
    if (!acao) throw new ErroDeUso(`${local}: ação desconhecida. Use ${[...ACOES, ...(conferindo ? CONFERENCIAS : [])].join(", ")}`);
    if (!conferindo && CONFERENCIAS.includes(acao)) throw new ErroDeUso(`${local}: "${acao}" só vale em entao`);
    const sobra = Object.keys(p).find((k) => k !== acao && !(acao === "api" && DA_API.includes(k)) && !(acao === "usar" && k === "como"));
    if (sobra) throw new ErroDeUso(`${local}: "${sobra}" não combina com "${acao}"`);
    if (acao === "abrir" && !/^\/(?!\/)/.test(p.abrir)) throw new ErroDeUso(`${local}: abrir recebe uma rota, como /carros`);
    if (acao === "api") {
      if (!lerRota(p.api)) throw new ErroDeUso(`${local}: api é "METODO /rota"`);
      if (conferindo && !CHECA.some((k) => k in p)) throw new ErroDeUso(`${local}: diga o que conferir (${CHECA.join(", ")})`);
      if ("corpo" in p && "formulario" in p) throw new ErroDeUso(`${local}: use corpo ou formulario, não os dois`);
      if (p.ate && !p.api.startsWith("GET ")) throw new ErroDeUso(`${local}: ate só vale com GET`);
    }
    if (acao === "resposta") {
      const estranho = Object.keys(Object(p.resposta)).find((k) => k !== "em" && !CHECA.includes(k));
      if (estranho) throw new ErroDeUso(`${local}: "${estranho}" não existe em resposta`);
    }
    if (acao === "resposta" && !CHECA.some((k) => k in Object(p.resposta))) throw new ErroDeUso(`${local}: resposta precisa de ${CHECA.join(" ou ")}`);
  });
}

const CAMPOS = ["regra", "cenario", "manual", "dados", "dado", "quando", "entao"];

export function validar(cenarios, regras, modulos, cfg) {
  if (!Array.isArray(cenarios)) throw new ErroDeUso("cenarios precisa ser uma lista");
  for (const c of cenarios) {
    if (!regras.some((r) => r.id === c?.regra)) throw new ErroDeUso(`regra ${c?.regra} não existe no documento`);
    if (c.manual) continue;
    if (!c.cenario) throw new ErroDeUso(`${c.regra}: falta o nome do cenario`);
    const onde = `${c.regra} "${c.cenario}"`;
    const erro = (m) => { throw new ErroDeUso(`${onde}: ${m}`); };
    const sobra = Object.keys(c).find((k) => !CAMPOS.includes(k) && !modulos.some((m) => m.nome === k));
    if (sobra) erro(`"${sobra}" não existe. Módulos: ${modulos.map((m) => m.nome).join(", ")}`);
    const usados = modulos.filter((m) => m.nome in c);
    if (usados.length + ("quando" in c ? 1 : 0) !== 1) erro("use quando ou um módulo, só um dos dois");
    validarPassos(c.dado ?? [], `${onde} dado`);
    if (usados[0]) usados[0].validar?.(c[usados[0].nome], (m) => erro(`${usados[0].nome}: ${m}`));
    else validarPassos(c.quando, `${onde} quando`);
    if (!usados[0] || c.entao) {
      validarPassos(c.entao, `${onde} entao`, true);
      // nao_ver sozinho passaria até com a página em branco.
      if (!c.entao.some((p) => ["ver", "valor", "barrado", "resposta", "api"].includes(acaoDe(p)))) erro("entao precisa conferir algo que aparece, não só nao_ver");
    }
    for (const p of [...(c.dado ?? []), ...(c.quando ?? []), ...(c.entao ?? [])]) {
      if (p.usar && cfg && !cfg.blocos?.[p.usar]) erro(`o bloco ${p.usar} não existe no prova.yaml`);
      const apelido = p.api && lerRota(p.api).apelido;
      if (apelido && cfg && !cfg.apis?.[apelido]) erro(`a api ${apelido} não existe no prova.yaml`);
    }
  }
}

const sortear = (letras) => letras[Math.floor(Math.random() * letras.length)];
// CPF e CNPJ fictícios, com dígito verificador certo.
function documento(base, pesos) {
  const n = base.split("").map(Number);
  for (const p of pesos) {
    const resto = n.reduce((t, d, i) => t + d * p[i], 0) % 11;
    n.push(resto < 2 ? 0 : 11 - resto);
  }
  return n.join("");
}
const CPF = [[10, 9, 8, 7, 6, 5, 4, 3, 2], [11, 10, 9, 8, 7, 6, 5, 4, 3, 2]];
const CNPJ = [[5, 4, 3, 2, 9, 8, 7, 6, 5, 4, 3, 2], [6, 5, 4, 3, 2, 9, 8, 7, 6, 5, 4, 3, 2]];
const digitos = (n) => Array.from({ length: n }, () => sortear("0123456789")).join("");

const data = (dias) => { const d = new Date(Date.now() + dias * 864e5); return new Date(d - d.getTimezoneOffset() * 6e4).toISOString().slice(0, 10); };

// O @ de um e-mail (ana@lab.test) fica como está; os outros viram letra.
export const gerarDados = (dados = {}) =>
  Object.fromEntries(Object.entries(dados).map(([k, v]) => [k, String(v)
    .replace(/<cpf-mascara>/g, () => documento(digitos(9), CPF).replace(/(\d{3})(\d{3})(\d{3})/, "$1.$2.$3-"))
    .replace(/<cnpj-mascara>/g, () => documento(`${digitos(8)}0001`, CNPJ).replace(/(\d{2})(\d{3})(\d{3})(\d{4})/, "$1.$2.$3/$4-"))
    .replace(/<cpf>/g, () => documento(digitos(9), CPF)).replace(/<cnpj>/g, () => documento(`${digitos(8)}0001`, CNPJ))
    .replace(/<hoje([+-]\d+)?>/g, (_, n) => data(Number(n ?? 0))).replace(/<mes>/g, () => data(0).slice(0, 7))
    .replace(/@(?![\w#-]+(\.[\w#-]+)*\.[a-z]{2})/g, () => sortear("ABCDEFGHJKLMNPRSTUVWXYZ")).replace(/#/g, () => sortear("0123456789"))]));

export function preencherVariaveis(v, vars) {
  const valor = (nome) => {
    if (!(nome in vars)) throw new Error(`variável {{${nome}}} não existe`);
    return vars[nome];
  };
  if (typeof v === "string") {
    const inteira = v.match(/^\{\{(\w+)\}\}$/);
    return inteira ? valor(inteira[1]) : v.replace(/\{\{(\w+)\}\}/g, (_, n) => valor(n));
  }
  if (Array.isArray(v)) return v.map((x) => preencherVariaveis(x, vars));
  if (v && typeof v === "object") return Object.fromEntries(Object.entries(v).map(([k, x]) => [preencherVariaveis(k, vars), preencherVariaveis(x, vars)]));
  return v;
}
