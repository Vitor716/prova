// Servidor MCP por stdio: uma mensagem JSON-RPC por linha.
import { createInterface } from "node:readline";
import { ErroDeUso } from "./documento.mjs";
import { provar, regras, tela } from "./prova.mjs";

const texto = { type: "string" };
const lista = { type: "array", items: { type: "object" } };
const ferramenta = (name, description, properties, required) => ({ name, description, inputSchema: { type: "object", properties, required } });

export const FERRAMENTAS = [
  ferramenta("regras", "Regras do documento de entendimento e o formato dos cenários. Comece por aqui; não leia o documento inteiro.", { entendimento: { ...texto, description: "caminho do .md" } }, ["entendimento"]),
  ferramenta("tela", "Lista os campos e botões de uma tela depois dos passos. Use só se não souber os rótulos.", { entendimento: texto, passos: lista }, ["entendimento", "passos"]),
  ferramenta("provar", "Salva cenários (opcional), roda e gera o documento com evidências e o painel. Devolve só o que falhou.", { entendimento: texto, cenarios: lista, regra: { ...texto, description: "roda só esta" } }, ["entendimento"]),
];

async function chamar(nome, a = {}) {
  if (nome === "regras") return regras(a.entendimento ?? "");
  if (nome === "tela") return tela(a.entendimento ?? "", a.passos);
  if (nome === "provar") return (await provar(a.entendimento ?? "", a)).texto;
  throw new ErroDeUso(`ferramenta ${nome} não existe`);
}

async function tratar({ method, params }) {
  if (method === "initialize") {
    return {
      protocolVersion: params?.protocolVersion ?? "2025-06-18",
      capabilities: { tools: {} },
      serverInfo: { name: "prova", version: "0.3.0" },
      instructions: "Prova regras de negócio por fora, sem ler código. Ordem: regras, tela se precisar, provar. Os prints são para o usuário: não os abra.",
    };
  }
  if (method === "ping") return {};
  if (method === "tools/list") return { tools: FERRAMENTAS };
  if (method === "tools/call") {
    try {
      return { content: [{ type: "text", text: await chamar(params.name, params.arguments) }] };
    } catch (e) {
      if (!(e instanceof ErroDeUso)) console.error(e);
      return { content: [{ type: "text", text: e.message.split("\n").slice(0, 4).join("\n") }], isError: true };
    }
  }
  return null;
}

export async function servir() {
  const enviar = (m) => process.stdout.write(`${JSON.stringify({ jsonrpc: "2.0", ...m })}\n`);
  for await (const linha of createInterface({ input: process.stdin })) {
    if (!linha.trim()) continue;
    let m;
    try {
      m = JSON.parse(linha);
    } catch {
      enviar({ id: null, error: { code: -32700, message: "JSON inválido" } });
      continue;
    }
    if (m.id === undefined) continue; // notificação não tem resposta
    const result = await tratar(m);
    enviar(result ? { id: m.id, result } : { id: m.id, error: { code: -32601, message: `método ${m.method} não existe` } });
  }
}
