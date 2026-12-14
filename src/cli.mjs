#!/usr/bin/env node
// Sai com 0 se tudo passou, 1 se falta prova e 2 se o uso está errado.
import { existsSync, statSync } from "node:fs";
import { ErroDeUso } from "./documento.mjs";

const USO = `uso:
  prova mcp                                conecta na IA
  prova regras <entendimento.md>           lista as regras e o formato dos cenários
  prova rodar  <entendimento.md | pasta> [RN-01]
  prova painel <pasta>                     junta todos os projetos da pasta em uma página`;

const [comando, alvo, regra] = process.argv.slice(2);
try {
  const pasta = alvo && existsSync(alvo) && statSync(alvo).isDirectory();
  if (comando === "mcp") await (await import("./mcp.mjs")).servir();
  else if (comando === "regras" && alvo) console.log(await (await import("./prova.mjs")).regras(alvo));
  else if (comando === "painel" && pasta) console.log((await import("./painel.mjs")).gerarPainel(alvo).arquivo);
  else if (comando === "rodar" && alvo) {
    const { provar, provarPasta } = await import("./prova.mjs");
    const r = pasta ? await provarPasta(alvo) : await provar(alvo, { regra });
    console.log(process.stdout.isTTY ? r.texto.replace(/^✗.*$/gm, "\x1b[31m$&\x1b[0m").replace(/^✓.*$/gm, "\x1b[32m$&\x1b[0m").replace(/\[[^\]]+\]/g, "\x1b[33m$&\x1b[0m") : r.texto);
    process.exitCode = r.ok ? 0 : 1;
  } else throw new ErroDeUso(USO);
} catch (e) {
  console.error(e instanceof ErroDeUso ? e.message : e);
  process.exitCode = 2;
}
