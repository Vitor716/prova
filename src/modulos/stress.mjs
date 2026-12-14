// Muitas pessoas chamando a mesma API ao mesmo tempo.
import { gerarDados } from "../cenario.mjs";

const MAXIMO = { pessoas: 200, segundos: 60, vezes: 5000 };
const CAMPOS = ["api", "corpo", "dados", "pessoas", "segundos", "vezes", "p95", "erros", "aceita", "sucessos"];
const PRIVADO = /^(localhost|127\.|10\.|192\.168\.|172\.(1[6-9]|2\d|3[01])\.|\[::1\])|\.(localhost|test)$/;

const percentil = (ordenados, p) => ordenados[Math.min(ordenados.length - 1, Math.ceil((p / 100) * ordenados.length) - 1)] ?? 0;

export default {
  nome: "stress",
  guia: 'stress no lugar de quando: {stress:{api:"GET /rota",corpo?,dados?,pessoas:20,segundos:10 | vezes:50,p95?:ms,erros?:% aceito,aceita?:[status],sucessos?:quantas podem dar certo}}. Para provar que nada duplica: vezes:10, sucessos:1 e entao com quantidade.',

  validar(v, erro) {
    const sobra = Object.keys(v).find((k) => !CAMPOS.includes(k));
    if (sobra) erro(`"${sobra}" não existe em stress`);
    if (!v.api) erro("falta a api");
    if (v.segundos && v.vezes) erro("use segundos ou vezes, não os dois");
    for (const [k, max] of Object.entries(MAXIMO)) if (k in v && !(Number.isInteger(v[k]) && v[k] >= 1 && v[k] <= max)) erro(`${k} vai de 1 a ${max}`);
  },

  async rodar(v, { cfg, preencher, requisicao, registrar, conferir, medir }) {
    const { hostname } = new URL(requisicao({ api: v.api }).url);
    // Carga só em máquina local ou rede privada; qualquer outro endereço precisa ser liberado por uma pessoa no prova.yaml.
    if (!PRIVADO.test(hostname) && !(cfg.permitir_carga ?? []).includes(hostname)) throw new Error(`carga bloqueada em ${hostname}. Se for ambiente de teste, inclua em permitir_carga no prova.yaml`);

    const pessoas = v.pessoas ?? 10;
    const fim = v.vezes ? Infinity : Date.now() + (v.segundos ?? 5) * 1000;
    const tempos = [];
    const respostas = {};
    let iniciadas = 0;
    const pessoa = async () => {
      while (Date.now() < fim && (!v.vezes || iniciadas < v.vezes)) {
        iniciadas++;
        const { url, opcoes } = requisicao(preencher({ api: v.api, corpo: v.corpo }, gerarDados(v.dados)));
        const t = performance.now();
        let status;
        try {
          const r = await fetch(url, { ...opcoes, redirect: "manual", signal: AbortSignal.timeout(30000) });
          await r.arrayBuffer();
          status = r.status;
        } catch {
          status = "sem resposta";
        }
        tempos.push(performance.now() - t);
        respostas[status] = (respostas[status] ?? 0) + 1;
      }
    };
    const inicio = performance.now();
    await Promise.all(Array.from({ length: pessoas }, pessoa));
    const duracao = (performance.now() - inicio) / 1000;
    tempos.sort((a, b) => a - b);

    const boa = (s) => (v.aceita ? v.aceita.includes(Number(s)) : Number(s) < 400);
    const ruins = Object.entries(respostas).filter(([s]) => !boa(s));
    const falhas = ruins.reduce((n, [, q]) => n + q, 0);
    const m = { pessoas, chamadas: tempos.length, porSegundo: Math.round(tempos.length / duracao), p50: Math.round(percentil(tempos, 50)), p95: Math.round(percentil(tempos, 95)), maximo: Math.round(tempos.at(-1)), falhas, respostas };
    medir(m);
    registrar(`${pessoas} pessoas ao mesmo tempo em ${v.api}`, [
      `${m.chamadas} chamadas em ${duracao.toFixed(1)} s (${m.porSegundo} por segundo)`,
      `metade respondeu em até ${m.p50} ms; 95% em até ${m.p95} ms; a mais lenta em ${m.maximo} ms`,
      `respostas: ${Object.entries(respostas).map(([s, q]) => `${s} × ${q}`).join(", ")}`,
    ].join("\n"));
    const limite = v.erros ?? 0;
    const taxa = (falhas / tempos.length) * 100;
    conferir(`${pessoas} pessoas ao mesmo tempo, ${limite ? `até ${limite}% de falhas` : "sem falhas"}`, taxa > limite ? `${falhas} de ${m.chamadas} chamadas falharam (${ruins.map(([s, q]) => `${s} × ${q}`).join(", ")})` : null, "não aguentou a carga");
    const certas = Object.entries(respostas).reduce((n, [s, q]) => n + (Number(s) >= 200 && Number(s) < 300 ? q : 0), 0);
    if ("sucessos" in v) conferir(`Só ${v.sucessos} de ${m.chamadas} pode dar certo`, certas === v.sucessos ? null : `${certas} deram certo`, certas > v.sucessos ? "aceitou o que devia barrar" : "barrou o que devia aceitar");
    if (v.p95) conferir(`95% das respostas em até ${v.p95} ms`, m.p95 > v.p95 ? `levou ${m.p95} ms` : null, "ficou lento");
  },
};
