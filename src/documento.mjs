// Lê o documento de entendimento e os arquivos que ficam ao lado dele.
import { createHash } from "node:crypto";
import { existsSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { basename, dirname, join, resolve } from "node:path";
import { parse, stringify } from "yaml";

export class ErroDeUso extends Error {}

const TITULO = /^#+\s+\**(?:[A-Z][A-Z0-9]*-\d+-)?(RNF?-?\d+)\**\s*[:—–|-]?\s*(.*)$/;
const ITEM = /^\s*(?:[-*]\s+|\|\s*)\**(?:[A-Z][A-Z0-9]*-\d+-)?(RNF?-?\d+)\**\s*[:—–|-]\s*(.*)$/;

export function lerRegras(texto) {
  const linhas = texto.split(/\r?\n/);
  const padrao = linhas.some((l) => TITULO.test(l)) ? TITULO : ITEM;
  const regras = [];
  let atual = null;
  for (const linha of linhas) {
    const m = linha.match(padrao);
    if (m) {
      const nome = m[2].replace(/\*\*/g, "").replace(/\s*\|\s*$/, "").replace(/\s*\|\s*/g, "; ").trim();
      atual = { id: m[1], nome, pedido: [] };
      regras.push(atual);
    } else if (/^#+\s/.test(linha)) atual = null;
    else if (atual && linha.trim()) atual.pedido.push(linha.trimEnd());
  }
  const repetida = regras.find((r, i) => regras.findIndex((x) => x.id === r.id) !== i);
  if (repetida) throw new ErroDeUso(`${repetida.id} aparece mais de uma vez no documento`);
  return regras;
}

export function abrir(caminho) {
  const arquivo = resolve(caminho);
  if (!existsSync(arquivo)) throw new ErroDeUso(`não encontrei ${caminho}`);
  const regras = lerRegras(readFileSync(arquivo, "utf8"));
  if (!regras.length) throw new ErroDeUso('nenhuma regra no documento. Use títulos como "### RN-01 — nome da regra"');
  const nome = basename(arquivo, ".md").replace(/-entendimento$/, "");
  const base = join(dirname(arquivo), nome);
  return { nome, regras, pasta: dirname(arquivo), cenarios: `${base}-cenarios.yaml`, provas: `${base}-provas`, relatorio: `${base}-provas.md` };
}

// Todos os documentos de regras de uma pasta e das pastas dentro dela.
export function acharEntendimentos(pasta, nivel = 0) {
  if (nivel > 6) return [];
  return readdirSync(pasta, { withFileTypes: true }).sort((a, b) => a.name.localeCompare(b.name)).flatMap((e) => {
    if (e.isDirectory()) return /^(\.|node_modules$)|-provas$/.test(e.name) ? [] : acharEntendimentos(join(pasta, e.name), nivel + 1);
    return e.name.endsWith("-entendimento.md") ? [join(pasta, e.name)] : [];
  });
}

export function lerCenarios(doc) {
  if (!existsSync(doc.cenarios)) return [];
  try {
    return parse(readFileSync(doc.cenarios, "utf8")) ?? [];
  } catch (e) {
    throw new ErroDeUso(`${basename(doc.cenarios)}: ${e.message.split("\n")[0]}`);
  }
}

// Troca só os cenários das regras enviadas; os das outras regras ficam como estão.
export function salvarCenarios(doc, novos) {
  const trocadas = new Set(novos.map((c) => c.regra));
  const todos = [...lerCenarios(doc).filter((c) => !trocadas.has(c.regra)), ...novos];
  const ordem = doc.regras.map((r) => r.id);
  todos.sort((a, b) => ordem.indexOf(a.regra) - ordem.indexOf(b.regra));
  writeFileSync(doc.cenarios, stringify(todos, { lineWidth: 0 }));
}

// Muda quando a regra ou os cenários dela mudam.
export const assinatura = (regra, cenarios) =>
  createHash("sha256").update(JSON.stringify([regra, cenarios.filter((c) => c.regra === regra.id)])).digest("hex").slice(0, 12);

const MODELO = "tela: http://localhost:3000\napi: http://localhost:8080";

function acharConfig(pasta) {
  let dir = resolve(pasta);
  while (!existsSync(join(dir, "prova.yaml"))) {
    if (dirname(dir) === dir) throw new ErroDeUso(`falta o prova.yaml na pasta do documento ou acima dela. Peça ao usuário os endereços do ambiente de teste. Modelo:\n${MODELO}`);
    dir = dirname(dir);
  }
  return dir;
}

// O painel só precisa do nome, então não exige as variáveis de ambiente.
export function nomeDoProjeto(pasta) {
  const dir = acharConfig(pasta);
  return parse(readFileSync(join(dir, "prova.yaml"), "utf8"))?.nome ?? basename(dir);
}

export function lerConfig(pasta) {
  const dir = acharConfig(pasta);
  const segredos = [];
  const texto = readFileSync(join(dir, "prova.yaml"), "utf8");
  const cfg = resolverAmbiente(parse(texto) ?? {}, segredos);
  if (!cfg.tela && !cfg.api) throw new ErroDeUso("prova.yaml precisa de `tela` ou `api`");
  return { espera: 5, api: cfg.tela, ...cfg, pasta: dir, segredos, ocultar: ["senha", "password", "token", "access_token", "refresh_token", "accessToken", "refreshToken", "secret", ...(cfg.ocultar ?? [])] };
}

// ${VARIAVEL} só vale no prova.yaml, que é escrito por uma pessoa.
function resolverAmbiente(v, segredos) {
  if (typeof v === "string") {
    return v.replace(/\$\{(\w+)\}/g, (_, nome) => {
      const valor = process.env[nome];
      if (!valor) throw new ErroDeUso(`prova.yaml usa \${${nome}}, mas essa variável de ambiente não existe`);
      segredos.push(valor);
      return valor;
    });
  }
  if (Array.isArray(v)) return v.map((x) => resolverAmbiente(x, segredos));
  if (v && typeof v === "object") return Object.fromEntries(Object.entries(v).map(([k, x]) => [k, resolverAmbiente(x, segredos)]));
  return v;
}
