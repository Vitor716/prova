// Roda dentro da página: mede o que sai da tela, o que fica cortado e o que é pequeno demais para o dedo.
(celular) => {
  const nome = (e) => {
    const texto = (e.innerText || e.getAttribute("aria-label") || e.getAttribute("placeholder") || "").trim().replace(/\s+/g, " ").slice(0, 30);
    const css = e.id ? `#${e.id}` : e.tagName.toLowerCase() + (typeof e.className === "string" && e.className.trim() ? `.${e.className.trim().split(/\s+/)[0]}` : "");
    return texto ? `${css} "${texto}"` : css;
  };
  const visivel = (e) => e.checkVisibility?.({ checkOpacity: true, checkVisibilityCSS: true }) ?? true;
  const todos = [...document.body.querySelectorAll("*")].filter(visivel);
  const raiz = document.documentElement;
  const largura = raiz.clientWidth;
  // Passar da borda só não é problema dentro de uma área que rola. Escondido por overflow, a pessoa nunca chega lá.
  const comoSai = (e) => {
    for (let p = e.parentElement; p; p = p.parentElement) {
      const o = getComputedStyle(p).overflowX;
      if (["auto", "scroll"].includes(o) && p !== document.body && p !== raiz) return "rola";
      if (["hidden", "clip"].includes(o)) return "some";
    }
    return "sobra";
  };
  const passando = todos.filter((e) => { const r = e.getBoundingClientRect(); return r.width > 0 && r.left < largura && r.right > largura + 1; });
  const folhas = (l) => l.filter((e) => !l.some((f) => f !== e && e.contains(f)));
  const culpados = raiz.scrollWidth > largura + 1 ? folhas(passando.filter((e) => comoSai(e) === "sobra")) : [];
  const sumidos = folhas(passando.filter((e) => (e.innerText?.trim() || e.matches("input,select,textarea,img")) && comoSai(e) === "some"));
  [...culpados, ...sumidos].forEach((e) => { e.style.outline = "3px solid #e11d48"; });
  const cortados = todos.filter((e) => {
    const s = getComputedStyle(e);
    return [...e.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim()) && ["hidden", "clip"].includes(s.overflowX) && s.textOverflow !== "ellipsis" && e.clientWidth > 1 && e.scrollWidth > e.clientWidth + 1;
  });
  // WCAG 2.5.8: alvo menor que 24px só é problema se outro estiver tão perto que o dedo acerte os dois.
  // Link no meio de um texto não conta. Campo de texto também não: o toque costuma valer na caixa em volta dele.
  const alvos = celular ? todos.filter((e) => e.matches("a[href],button,input:is([type=checkbox],[type=radio],[type=button],[type=submit],[type=reset]),select,[role=button]")).map((e) => {
    const [r, q] = [(e.labels?.[0] ?? e).getBoundingClientRect(), e.getBoundingClientRect()];
    const caixa = r.width * r.height > q.width * q.height ? r : q;
    return { e, caixa, x: caixa.left + caixa.width / 2, y: caixa.top + caixa.height / 2, pequeno: caixa.width < 24 || caixa.height < 24 };
  }).filter((a) => {
    if (!a.caixa.width || !a.caixa.height) return false;
    const topo = document.elementFromPoint(a.x, a.y); // nulo quando está fora da janela
    return !topo || a.e.contains(topo) || topo.contains(a.e) || [...(a.e.labels ?? [])].some((l) => l.contains(topo)); // coberto por uma janela, o dedo não alcança
  }) : [];
  const perto = (a, b) => {
    if (b.pequeno) return Math.hypot(a.x - b.x, a.y - b.y) < 24;
    return Math.hypot(Math.max(b.caixa.left - a.x, 0, a.x - b.caixa.right), Math.max(b.caixa.top - a.y, 0, a.y - b.caixa.bottom)) < 12;
  };
  const pequenos = alvos.filter((a) => a.pequeno && !(a.e.matches("a") && getComputedStyle(a.e).display === "inline")
    && alvos.some((b) => b !== a && !a.e.contains(b.e) && !b.e.contains(a.e) && perto(a, b))).map((a) => a.e);
  return { sobra: raiz.scrollWidth - largura, culpados: culpados.map(nome), sumidos: sumidos.map(nome), cortados: cortados.map(nome), pequenos: pequenos.map(nome), viewport: /width\s*=\s*device-width/.test(document.querySelector("meta[name=viewport]")?.content ?? "") };
}
