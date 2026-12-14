// Compara o que a prova disse com o gabarito. Uso: node validacao/conferir.mjs [projeto]
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { parse } from "yaml";

const aqui = import.meta.dirname;
const gabarito = parse(readFileSync(join(aqui, "gabarito.yaml"), "utf8"));
let erros = 0;
for (const [projeto, esperado] of Object.entries(gabarito)) {
  if (process.argv[2] && process.argv[2] !== projeto) continue;
  const arquivo = join(aqui, projeto, `${projeto}-provas`, "resultados.json");
  if (!existsSync(arquivo)) { console.log(`- ${projeto}: ainda não rodou`); continue; }
  const deu = Object.entries(JSON.parse(readFileSync(arquivo, "utf8"))).flatMap(([regra, r]) => (r.cenarios ?? []).map((c) => [`${regra} ${c.cenario}`, c]));
  let certos = 0;
  for (const [nome, c] of deu) {
    if (!(nome in esperado)) { console.log(`? ${projeto} ${nome}: sem gabarito (${c.ok ? "passou" : "falhou"})`); continue; }
    // Parar no meio não é acusar a falha: é não ter chegado a conferir.
    const veio = c.intermitente ? "intermitente" : c.erro ? "parou" : c.ok ? "passa" : "falha";
    if (veio === esperado[nome] || (esperado[nome] === "intermitente" && veio === "passa")) certos++;
    else { erros++; console.log(`✗ ${projeto} ${nome}: gabarito ${esperado[nome]}, prova ${veio}${c.erro ? ` (${c.erro})` : ""}`); }
  }
  for (const nome of Object.keys(esperado)) if (!deu.some(([n]) => n === nome)) { erros++; console.log(`✗ ${projeto} ${nome}: não rodou`); }
  console.log(`${projeto}: ${certos} de ${Object.keys(esperado).length} iguais ao gabarito`);
}
process.exitCode = erros ? 1 : 0;
