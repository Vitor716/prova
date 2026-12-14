// Aplicação de demonstração: tela e API de cadastro de carros. Tem um defeito de propósito na RN-03.
import http from "node:http";
const carros = [];
const PAGINA = `<!doctype html><html lang="pt-BR"><meta charset="utf-8"><title>Carros</title>
<style>body{font:16px sans-serif;max-width:480px;margin:40px auto}label{display:block;margin:12px 0}input,select{display:block;width:100%;padding:8px}button{padding:10px 20px}</style>
<h1>Cadastrar carro</h1>
<form><label>Placa<input name="placa"></label><label>Modelo<input name="modelo"></label><label>Cor<select name="cor"><option>Branco</option><option>Preto</option></select></label>
<input id="obs"><button>Salvar</button></form><p role="status"></p>
<script>document.querySelector("form").onsubmit=async e=>{e.preventDefault();
const r=await fetch("/api/carros",{method:"POST",body:JSON.stringify(Object.fromEntries(new FormData(e.target)))});
document.querySelector("[role=status]").textContent=r.ok?"Carro cadastrado":(await r.json()).erro}</script></html>`;
http.createServer(async (req, res) => {
  const url = new URL(req.url, "http://x");
  const json = (status, corpo) => res.writeHead(status, { "content-type": "application/json" }).end(JSON.stringify(corpo));
  if (url.pathname === "/carros/novo") return res.writeHead(200, { "content-type": "text/html" }).end(PAGINA);
  if (url.pathname !== "/api/carros") return json(404, { erro: "não existe" });
  if (req.method === "GET") return json(200, carros.filter((c) => !url.searchParams.has("placa") || c.placa === url.searchParams.get("placa")));
  let corpo = "";
  for await (const p of req) corpo += p;
  const carro = JSON.parse(corpo);
  if (carros.some((c) => c.placa === carro.placa)) return json(409, { erro: "Placa já cadastrada" });
  carros.push({ id: carros.length + 1, ...carro }); // defeito: aceita placa inválida
  json(201, { ...carros.at(-1), token: "abc-secreto" });
}).listen(Number(process.env.PORT ?? 4890), "127.0.0.1");
