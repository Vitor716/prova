// Registro dos módulos. Um módulo entra no lugar do "quando" de um cenário.
// Contrato (veja o README): { nome, guia, tela?, validar(valor, erro), rodar(valor, ferramentas) }
import { isAbsolute, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { ErroDeUso } from "../documento.mjs";
import responsivo from "./responsivo.mjs";
import stress from "./stress.mjs";

export const EMBUTIDOS = [stress, responsivo];

// Os módulos extras são arquivos que a própria pessoa lista em `modulos:` no prova.yaml.
export async function carregarModulos(cfg) {
  const modulos = [...EMBUTIDOS];
  for (const arquivo of cfg?.modulos ?? []) {
    const caminho = isAbsolute(arquivo) ? arquivo : resolve(cfg.pasta, arquivo);
    let m;
    try {
      m = (await import(pathToFileURL(caminho).href)).default;
    } catch (e) {
      throw new ErroDeUso(`módulo ${arquivo}: ${e.message.split("\n")[0]}`);
    }
    if (!/^[a-z_]+$/.test(m?.nome ?? "") || typeof m.rodar !== "function" || !m.guia) throw new ErroDeUso(`módulo ${arquivo}: precisa exportar { nome, guia, rodar }`);
    if (modulos.some((x) => x.nome === m.nome)) throw new ErroDeUso(`módulo ${m.nome} já existe`);
    modulos.push(m);
  }
  return modulos;
}

export const moduloDe = (cenario, modulos) => modulos.find((m) => m.nome in cenario);
