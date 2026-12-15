// Roda dentro da página, num mundo separado do código da aplicação.
// Acha os elementos como uma pessoa acharia: pelo rótulo, pelo nome do botão e pelo texto.
// A espera acontece aqui dentro, sem ida e volta com o navegador a cada tentativa.
(() => {
  const norma = (s) => (s ?? "").replace(/[​­]/g, "").replace(/\s+/g, " ").trim();
  const dorme = (ms) => new Promise((r) => setTimeout(r, ms));
  const quadro = () => new Promise((r) => { const t = setTimeout(r, 40); requestAnimationFrame(() => { clearTimeout(t); r(); }); });
  const docDe = (e) => { if (e.tagName !== "IFRAME") return null; try { return e.contentDocument; } catch { return null; } };
  const estilo = (e) => (e.ownerDocument?.defaultView ?? window).getComputedStyle(e);
  const filhos = (e) => {
    const d = docDe(e);
    if (d?.body) return [d.body];
    return e.shadowRoot ? [...e.shadowRoot.children, ...e.children] : [...e.children];
  };
  const todos = () => {
    const saida = [];
    const anda = (raiz) => {
      for (const e of raiz.querySelectorAll("*")) {
        saida.push(e);
        if (e.shadowRoot) anda(e.shadowRoot);
        const d = docDe(e);
        if (d) anda(d);
      }
    };
    anda(document);
    return saida;
  };
  const visivel = (e) => {
    if (!e.isConnected) return false;
    const f = e.ownerDocument?.defaultView?.frameElement;
    if (f && !visivel(f)) return false;
    const s = estilo(e);
    if (s.display === "contents") return filhos(e).some(visivel) || !!norma(e.textContent);
    if (!e.checkVisibility() || s.visibility !== "visible") return false;
    const r = e.getBoundingClientRect();
    return r.width > 0 && r.height > 0;
  };

  const MUDOS = new Set(["SCRIPT", "STYLE", "NOSCRIPT", "TEMPLATE", "HEAD"]);
  const textoDe = (e, memoria) => {
    if (memoria.has(e)) return memoria.get(e);
    let t = "";
    if (!MUDOS.has(e.tagName)) {
      const s = estilo(e);
      if (s.display !== "none") {
        if (e.tagName === "IFRAME") t = docDe(e)?.body ? textoDe(docDe(e).body, memoria) : "";
        else if (e.tagName === "INPUT" && /^(submit|button|reset)$/.test(e.type)) t = s.visibility === "visible" ? e.value : "";
        else {
          const v = s.visibility === "visible";
          for (const raiz of [e.shadowRoot, e]) for (const n of raiz?.childNodes ?? []) t += n.nodeType === 3 ? (v ? n.data : "") : n.nodeType === 1 ? textoDe(n, memoria) : "";
        }
      }
    }
    memoria.set(e, t);
    return t;
  };
  // O menor elemento que tem o texto, e não a página inteira em volta dele.
  const porTexto = (v, exato) => {
    const alvo = norma(v);
    const solto = alvo.toLowerCase();
    const memoria = new Map();
    const saida = [];
    const anda = (e) => {
      const t = norma(textoDe(e, memoria));
      if (!t.toLowerCase().includes(solto)) return false;
      let achou = false;
      for (const f of filhos(e)) achou = anda(f) || achou;
      if (!achou && (!exato || t === alvo)) { saida.push(e); achou = true; }
      return achou;
    };
    if (document.body) anda(document.body);
    return saida;
  };

  const CAMPO = "input:not([type=hidden],[type=submit],[type=button],[type=reset],[type=image]),textarea,select,[contenteditable=''],[contenteditable=true],[role=textbox],[role=combobox],[role=searchbox],[role=spinbutton],[role=checkbox],[role=radio],[role=switch],[role=listbox],[role=slider]";
  const referidos = (e) => norma(e.getAttribute("aria-labelledby")).split(" ").filter(Boolean).map((id) => e.getRootNode().getElementById?.(id)).filter(Boolean);
  const semCampos = (e) => {
    let t = "";
    for (const n of e.childNodes) {
      if (n.nodeType === 3) t += n.data;
      else if (n.nodeType === 1 && !MUDOS.has(n.tagName) && !n.matches(CAMPO) && n.tagName !== "BUTTON") t += ` ${semCampos(n)} `;
    }
    return t;
  };
  const rotulos = (e) => {
    const r = referidos(e);
    return [r.length ? r.map(semCampos).join(" ") : "", e.getAttribute("aria-label"), ...[...(e.labels ?? [])].map(semCampos)].map(norma).filter(Boolean);
  };
  // "Placa *" e "Placa:" são o rótulo Placa.
  const limpo = (s) => s.replace(/[\s*:]+$/, "").replace(/^[\s*]+/, "");

  const conteudo = (e) => {
    let t = "";
    for (const raiz of [e.shadowRoot, e]) {
      for (const n of raiz?.childNodes ?? []) {
        if (n.nodeType === 3) t += n.data;
        else if (n.nodeType === 1 && !MUDOS.has(n.tagName)) {
          const s = estilo(n);
          if (n.getAttribute("aria-hidden") === "true" || s.display === "none" || s.visibility === "hidden") continue;
          const dentro = n.getAttribute("aria-label") ?? (n.tagName === "IMG" ? n.alt : n.tagName === "svg" ? n.querySelector("title")?.textContent ?? "" : conteudo(n));
          t += s.display === "inline" ? dentro : ` ${dentro} `;
        }
      }
    }
    return t;
  };
  const nomeDe = (e) => {
    const r = referidos(e);
    if (r.length) return norma(r.map(conteudo).join(" "));
    const a = norma(e.getAttribute("aria-label"));
    if (a) return a;
    if (e.matches(CAMPO)) return rotulos(e)[0] ?? norma(e.placeholder || e.title);
    if (e.tagName === "INPUT") return norma(e.type === "image" ? e.alt : e.value || { submit: "Enviar", reset: "Limpar" }[e.type]);
    return norma(conteudo(e)) || norma(e.title);
  };
  const papelDe = (e) => {
    const p = e.getAttribute("role")?.split(" ")[0];
    if (p) return p;
    const t = e.tagName;
    if (t === "BUTTON" || t === "SUMMARY") return "button";
    if ((t === "A" || t === "AREA") && e.hasAttribute("href")) return "link";
    if (t === "INPUT") return { submit: "button", button: "button", reset: "button", image: "button", checkbox: "checkbox", radio: "radio", number: "spinbutton", search: "searchbox", hidden: "" }[e.type] ?? (e.list ? "combobox" : "textbox");
    if (t === "SELECT") return e.multiple || e.size > 1 ? "listbox" : "combobox";
    if (t === "TEXTAREA" || e.isContentEditable && e.matches("[contenteditable]")) return "textbox";
    if (t === "OPTION") return "option";
    return /^H[1-6]$/.test(t) ? "heading" : "";
  };

  const CLICAVEIS = ["button", "link", "tab", "menuitem", "option"];
  // Do jeito mais específico para o mais solto. A primeira lista com alguém visível decide.
  function* candidatos(tipo, nome) {
    const lista = todos();
    if (nome.startsWith("css=")) return yield lista.filter((e) => e.matches(nome.slice(4)));
    const alvo = norma(nome);
    const solto = alvo.toLowerCase();
    if (tipo === "campo") {
      const campos = lista.filter((e) => e.matches(CAMPO)).map((e) => [e, rotulos(e)]);
      yield campos.filter(([, l]) => l.some((r) => r === alvo || limpo(r) === limpo(alvo))).map(([e]) => e);
      yield campos.filter(([, l]) => l.some((r) => r.toLowerCase().includes(solto))).map(([e]) => e);
      yield campos.filter(([e]) => norma(e.getAttribute("placeholder")) === alvo).map(([e]) => e);
      return;
    }
    const papeis = tipo === "opcao" ? ["option"] : CLICAVEIS;
    const com = lista.map((e) => [e, papelDe(e)]).filter(([e, p]) => papeis.includes(p) && visivel(e)).map(([e, p]) => [e, p, nomeDe(e)]);
    for (const p of papeis) yield com.filter(([, q, n]) => q === p && n === alvo).map(([e]) => e);
    if (tipo === "opcao") return;
    // O texto que a pessoa lê no botão vale mais que um pedaço do nome de outro botão.
    const escritos = porTexto(nome, true);
    yield com.filter(([e, p]) => p !== "option" && escritos.some((x) => e === x || e.contains(x))).map(([e]) => e);
    for (const p of papeis) yield com.filter(([, q, n]) => q === p && n.toLowerCase().includes(solto)).map(([e]) => e);
    yield escritos;
  }
  // Caixa de marcar escondida por estilo: quem recebe o clique é o rótulo dela.
  const caixa = (e) => (visivel(e) ? e : /^(checkbox|radio)$/.test(e.type) ? [...(e.labels ?? [])].find(visivel) : null);
  const tentar = (tipo, nome) => {
    for (const c of candidatos(tipo, nome)) {
      const v = c.filter((e) => (tipo === "campo" ? caixa(e) : visivel(e)));
      if (v.length) return v;
    }
    return [];
  };

  // Repete até dar certo ou acabar o tempo. `passo` devolve o resultado ou nada.
  const insistir = async (ms, passo) => {
    const fim = performance.now() + ms;
    for (let pausa = 10; ; pausa = Math.min(pausa * 1.5, 100)) {
      const r = await passo(performance.now() > fim);
      if (r !== undefined) return r;
      await dorme(pausa);
    }
  };
  const achar = (tipo, nome, ms) => {
    const inicio = performance.now();
    return insistir(ms, (acabou) => {
      const v = tentar(tipo, nome);
      if (v.length === 1) return { e: v[0] };
      // Uma lista que ainda está trocando pode mostrar dois por um instante.
      if (v.length > 1 && (acabou || performance.now() - inicio > 400)) return { erro: "varios", n: v.length };
      if (acabou) return { erro: "nada" };
    });
  };
  const desabilitado = (e) => e.matches(":disabled") || !!e.closest("[aria-disabled=true],[inert]");
  const dentro = (pai, e) => { for (let n = e; n; n = n.parentNode ?? n.host) if (n === pai) return true; return false; };
  const deslocamento = (e) => {
    let x = 0, y = 0;
    for (let w = e.ownerDocument?.defaultView; w && w !== window; w = w.parent) {
      const f = w.frameElement;
      if (!f) break;
      const r = f.getBoundingClientRect();
      x += r.left; y += r.top;
    }
    return { x, y };
  };
  const noPonto = (x, y) => {
    let ox = 0, oy = 0, e = document.elementFromPoint(x, y);
    while (e) {
      if (e.shadowRoot) {
        const f = e.shadowRoot.elementFromPoint(x - ox, y - oy);
        if (f && f !== e) { e = f; continue; }
      }
      const d = docDe(e);
      if (d) {
        const r = e.getBoundingClientRect();
        ox += r.left; oy += r.top;
        const f = d.elementFromPoint(x - ox, y - oy);
        if (f && f !== e) { e = f; continue; }
      }
      break;
    }
    return e;
  };
  const ativo = () => {
    let e = document.activeElement;
    while (e && docDe(e)?.activeElement) e = docDe(e).activeElement;
    return e;
  };
  const rotuloCurto = (e) => `<${e.tagName.toLowerCase()}${e.id ? ` id="${e.id}"` : ""}${typeof e.className === "string" && e.className.trim() ? ` class="${e.className.trim().slice(0, 50)}"` : ""}>`;
  const mudou = (e, ...eventos) => eventos.forEach((n) => e.dispatchEvent(new Event(n, { bubbles: true, composed: true })));
  let atual = null;

  globalThis.__prova = {
    atual: () => atual,
    // Onde clicar: visível, parado, habilitado e sem nada na frente.
    async alvo(tipo, nome, ms) {
      const t0 = performance.now();
      const a = await achar(tipo, nome, ms);
      if (a.erro) return a;
      let e = a.e;
      return insistir(Math.max(0, ms - (performance.now() - t0)), async (acabou) => {
        if (!e.isConnected) { const v = tentar(tipo, nome); if (v.length !== 1) return acabou ? { erro: "nada" } : undefined; e = v[0]; }
        if (desabilitado(e)) return acabou ? { erro: "desabilitado" } : undefined;
        const q = caixa(e) ?? e;
        const onde = () => {
          const d = deslocamento(q);
          const l = [...q.getClientRects()].filter((r) => r.width > 0 && r.height > 0);
          const b = l[0] ?? q.getBoundingClientRect();
          return { x: b.x + d.x, y: b.y + d.y, left: b.left + d.x, top: b.top + d.y, right: b.right + d.x, bottom: b.bottom + d.y, width: b.width, height: b.height };
        };
        const rolar = () => {
          for (let w = q.ownerDocument?.defaultView; w && w !== window; w = w.parent) w.frameElement?.scrollIntoView({ block: "center", inline: "center", behavior: "instant" });
          q.scrollIntoView({ block: "center", inline: "center", behavior: "instant" });
        };
        let r = onde();
        if (r.top < 0 || r.left < 0 || r.bottom > innerHeight || r.right > innerWidth) { rolar(); r = onde(); }
        await quadro();
        const s = onde();
        if (Math.abs(r.x - s.x) + Math.abs(r.y - s.y) + Math.abs(r.width - s.width) > 1) return acabou ? { erro: "mexendo" } : undefined;
        const x = (Math.max(s.left, 0) + Math.min(s.right, innerWidth)) / 2;
        const y = (Math.max(s.top, 0) + Math.min(s.bottom, innerHeight)) / 2;
        const topo = noPonto(x, y);
        if (!topo || !(dentro(q, topo) || [...(e.labels ?? [])].some((l) => dentro(l, topo)))) {
          rolar();
          return acabou ? { erro: "frente", quem: topo ? rotuloCurto(topo) : "" } : undefined;
        }
        atual = e;
        const nomes = nome.startsWith("css=") ? [nome] : [e.getAttribute("aria-label"), e.innerText, typeof e.value === "string" ? e.value : null, textoDe(e, new Map())].map(norma).filter(Boolean);
        return { x, y, nomes, marcado: e.checked ?? e.getAttribute("aria-checked") === "true", select: e.tagName === "SELECT" };
      });
    },
    marcado: () => atual?.checked ?? atual?.getAttribute("aria-checked") === "true",

    async preencher(nome, valor, ms) {
      const t0 = performance.now();
      const a = await achar("campo", nome, ms);
      if (a.erro) return a;
      let e = a.e;
      const pronto = await insistir(Math.max(0, ms - (performance.now() - t0)), (acabou) => {
        if (!e.isConnected) { const v = tentar("campo", nome); if (v.length !== 1) return acabou ? "nada" : undefined; e = v[0]; }
        return !desabilitado(e) && !e.readOnly ? true : acabou ? "desabilitado" : undefined;
      });
      if (pronto !== true) return { erro: pronto };
      if (/^(checkbox|radio)$/.test(e.type) || e.tagName === "SELECT") return { erro: "use", acao: e.tagName === "SELECT" ? "escolher" : "marcar" };
      // Lista feita com div: também se escolhe, não se digita.
      if (/^(combobox|listbox)$/.test(papelDe(e)) && !/^(INPUT|TEXTAREA)$/.test(e.tagName) && !e.isContentEditable) return { erro: "use", acao: "escolher" };
      if (e.type === "file") {
        atual = e;
        e.scrollIntoView({ block: "nearest", inline: "nearest", behavior: "instant" });
        return { arquivo: true };
      }
      atual = e;
      e.scrollIntoView({ block: "nearest", inline: "nearest", behavior: "instant" });
      e.focus();
      if (/^(date|time|datetime-local|month|week|color|range)$/.test(e.type)) {
        const igual = e.type === "color" ? (a, b) => a.toLowerCase() === b.toLowerCase() : (a, b) => a === b;
        e.value = valor;
        if (!igual(e.value, valor)) return { erro: "formato", tipo: e.type };
        mudou(e, "input", "change");
        return {};
      }
      if (e.select) e.select();
      else (e.ownerDocument?.defaultView ?? window).getSelection().selectAllChildren(e);
      return { digitar: true, senha: e.type === "password", vazio: !(e.value ?? e.textContent) };
    },

    async escolher(nome, opcao, ms) {
      const t0 = performance.now();
      const a = await achar("campo", nome, ms);
      if (a.erro) return a;
      let e = (atual = a.e);
      if (e.tagName !== "SELECT") return { abrir: true };
      return insistir(Math.max(0, ms - (performance.now() - t0)), (acabou) => {
        if (!e.isConnected) { const v = tentar("campo", nome); if (v.length !== 1) return acabou ? { erro: "nada" } : undefined; e = atual = v[0]; if (e.tagName !== "SELECT") return { abrir: true }; }
        if (desabilitado(e)) return acabou ? { erro: "desabilitado" } : undefined;
        const l = [...e.options];
        const o = l.find((x) => norma(x.label || x.text) === norma(opcao)) ?? l.find((x) => x.value === opcao);
        if (!o || o.disabled) return acabou ? { erro: "opcao", tem: l.map((x) => norma(x.label || x.text)).filter(Boolean).slice(0, 6) } : undefined;
        e.focus();
        if (e.multiple) o.selected = true;
        else e.selectedIndex = o.index;
        mudou(e, "input", "change");
        return {};
      });
    },

    ver: (texto, ms) => insistir(ms, (acabou) => {
      const e = porTexto(texto, false).find(visivel);
      if (e) { atual = e; return true; }
      if (acabou) return false;
    }),
    some: (texto) => !porTexto(texto, false).some(visivel),

    async valor(nome, esperado, ms) {
      const t0 = performance.now();
      const a = await achar("campo", nome, ms);
      if (a.erro) return a;
      let e = (atual = a.e);
      const ler = (el) => {
        if (el.tagName === "SELECT") return [el.value, norma(el.selectedOptions[0]?.label)];
        if (/^(checkbox|radio)$/.test(el.type) || /^(checkbox|radio|switch)$/.test(papelDe(el))) {
          return [String(el.checked ?? el.getAttribute("aria-checked") === "true")];
        }
        return [el.value ?? norma(el.innerText)];
      };
      return insistir(Math.max(0, ms - (performance.now() - t0)), (acabou) => {
        if (!e.isConnected) { const v = tentar("campo", nome); if (v.length !== 1) return acabou ? { erro: "nada" } : undefined; e = atual = v[0]; }
        const l = ler(e);
        if (l.includes(esperado)) return {};
        if (acabou) return { veio: l.at(-1) };
      });
    },

    // Depois de um envio barrado, o navegador põe o foco no primeiro campo inválido.
    invalido() {
      const e = ativo();
      return e?.form && !e.form.noValidate && e.validity?.valid === false ? `${rotulos(e)[0] ?? e.name}, ${e.validationMessage}` : null;
    },
    async barrado(nome, ms) {
      const a = await achar("campo", nome, ms);
      if (a.erro) return a;
      atual = a.e;
      return { ok: !!this.invalido() && a.e === ativo() };
    },
    avisos: () => todos().filter((e) => e.matches("[role=alert],[role=status],h1") && visivel(e)).map((e) => norma(e.innerText)).filter(Boolean).join(" / "),
    destacar() {
      if (!atual?.isConnected) return;
      atual.scrollIntoView({ block: "nearest", behavior: "instant" });
      atual.style.outline = "3px solid #e11d48";
      atual.style.outlineOffset = "3px";
    },
    guardados: () => { try { return { origem: location.origin, local: { ...localStorage }, sessao: { ...sessionStorage } }; } catch { return null; } },

    tela(maximo) {
      const PAPEIS = new Set(["heading", "button", "link", "textbox", "searchbox", "spinbutton", "combobox", "checkbox", "radio", "switch", "tab", "menuitem", "alert", "status"]);
      const itens = new Set();
      const sem = new Set();
      for (const e of todos()) {
        const p = papelDe(e);
        if (!PAPEIS.has(p) || !(caixa(e) ?? (visivel(e) && e))) continue;
        const nome = (p === "alert" || p === "status" ? norma(e.innerText) : nomeDe(e)).replace(/\p{Co}\s*/gu, "").trim();
        // As opções de uma lista evitam que a IA chute um valor que não existe.
        const ops = e.tagName === "SELECT" ? [...e.options].map((o) => norma(o.label || o.text)).filter(Boolean) : [];
        const tem = ops.length ? ` [${ops.slice(0, 8).map((o) => o.slice(0, 30)).join(", ")}${ops.length > 8 ? `, +${ops.length - 8}` : ""}]` : "";
        if (nome) itens.add(`${p} "${nome.length > 78 ? `${nome.slice(0, 78)}…` : nome}"${tem}`);
        else if (e.matches(CAMPO)) { const c = e.id ? `#${CSS.escape(e.id)}` : e.name ? `[name="${e.name}"]` : null; if (c) sem.add(`sem rótulo: css=${c}`); }
      }
      const l = [...itens, ...sem];
      return [...l.slice(0, maximo), ...(l.length > maximo ? [`+${l.length - maximo} ocultos`] : [])].join("\n");
    },
  };
})();
