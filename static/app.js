/* Offline Evidence-Based Analytical Search — Ukrainian UI (zero CDN deps, zero patient PHI) */

const PALETTE = [
  "#3b82f6", "#10b981", "#f59e0b", "#ef4444",
  "#8b5cf6", "#06b6d4", "#ec4899", "#eab308"
];

const D1_PRESETS = [
  {
    label: "TA-TMA (консенсус 2025)",
    prefix: "diagnosis_workup",
    text: "Критерії відповіді та оцінки трансплантат-асоційованої тромботичної мікроангіопатії (TA-TMA) за консенсусом ASTCT/CIBMTR/EBMT/APBMT 2025"
  },
  {
    label: "PTCy vs ATG при РТПХ",
    prefix: "treatment_plan",
    text: "Порівняння посттрансплантаційного циклофосфаміду (PTCy) та антитимоцитарного глобуліну (ATG) у профілактиці РТПХ після алогенної ТГСК"
  },
  {
    label: "ECIL 2025: протигрибкова профілактика",
    prefix: "treatment_plan",
    text: "Первинна протигрибкова профілактика та лікування інвазивного аспергільозу при ГМЛ та після алогенної ТГСК за оновленими рекомендаціями ECIL"
  },
  {
    label: "ELN 2025: фітнес при ГМЛ",
    prefix: "diagnosis_workup",
    text: "Критерії оцінки фітнесу при гострому мієлоїдному лейкозі (вік, PS, коморбідності, HCT-CI, CGA) перед вибором інтенсивності терапії"
  },
  {
    label: "ELN: MRD методом проточної цитометрії",
    prefix: "diagnosis_workup",
    text: "Методологічні вимоги та порогові значення визначення мінімальної залишкової хвороби (MRD) при ГМЛ методом проточної цитометрії"
  },
  {
    label: "Превентивна DLI при ГМЛ/МДС",
    prefix: "clinical_guideline",
    text: "Доказова база та показання до профілактичної і превентивної інфузії донорських лімфоцитів (DLI) при зниженні химеризму або MRD+ у ГМЛ/МДС"
  },
  {
    label: "VOD / SOS печінки та дефібротид",
    prefix: "diagnosis_workup",
    text: "Класифікація тяжкості синдрому синусоїдальної обструкції печінки (VOD/SOS) та доказова база терапії дефібротидом після алло-ТГСК"
  },
  {
    label: "CMV та фебрильна нейтропенія",
    prefix: "treatment_plan",
    text: "Сучасні підходи до профілактики та моніторингу цитомегаловірусної інфекції (CMV, летермовір) і емпіричної антибактеріальної терапії фебрильної нейтропенії"
  },
  {
    label: "Множинна мієлома (EHA-ESMO)",
    prefix: "clinical_guideline",
    text: "Сучасні рекомендації EHA-ESMO щодо діагностики, ролі аутологічної ТГСК, вакцинації та тромбопрофілактики при множинній мієломі"
  }
];

const D2_PRESETS = {
  cxr: [
    { label: "Пневмонія / інфільтрат", text: "chest x-ray showing bacterial or fungal pneumonia pulmonary infiltrate consolidation" },
    { label: "Нормальні легені", text: "normal clear chest radiograph lungs without infiltrate or opacity" }
  ],
  blood: [
    { label: "Нейтрофіл", text: "neutrophil with multilobed segmented nucleus in peripheral blood smear" },
    { label: "Лімфоцит", text: "small mature lymphocyte with dense round purple nucleus and scant cytoplasm" },
    { label: "Еритробласт", text: "erythroblast nucleated red blood cell precursor" },
    { label: "Тромбоцити", text: "platelet small purple fragment among red blood cells" }
  ],
  derma: [
    { label: "Меланома", text: "dermoscopy of malignant melanoma irregular pigmented asymmetric skin lesion" },
    { label: "Судинне ураження", text: "vascular erythematous red skin lesion dermoscopy" },
    { label: "Базальноклітинна карцинома", text: "basal cell carcinoma dermoscopy skin lesion" }
  ]
};

const D3_PRESETS = [
  { label: "🇺🇦 B-лімфоцити (MS4A1/CD79A)", text: "B-лімфоцит периферичної крові з експресією генів MS4A1 та CD79A" },
  { label: "NK-клітини (GNLY/NKG7)", text: "natural killer NK cell expressing GNLY NKG7 KLRD1 PRF1" },
  { label: "CD14+ моноцити (LYZ/S100A8)", text: "CD14 classical monocyte expressing LYZ S100A8 S100A9 VCAN" },
  { label: "CD8+ Т-клітини (CD8A/CCL5)", text: "CD8 cytotoxic T lymphocyte expressing CD8A CD8B CD3D CCL5 GZMK" },
  { label: "Мегакаріоцити (PPBP/PF4)", text: "megakaryocyte platelet expressing PPBP PF4 GNG11 SDPR" }
];

const state = {
  status: null,
  mode: "pair", // "embed" | "medgemma" | "pair"
  chatTurns: [], // [{question, answer, meta}]
  chatSources: [],
  chatMode: null,
  selectedPdfFile: null,
  pmcCandidates: [],
  d2Modality: "cxr",
  d2Data: {},
  d2SelectedId: null,
  d2PointsScreen: [],
  d3Cells: [],
  d3Panels: {},
  d3Scores: null,
  d3SelectedIdx: null,
  d3PointsScreen: []
};

function esc(str) {
  return String(str ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

async function api(path, opts = {}) {
  const r = await fetch(path, opts);
  if (!r.ok) {
    let msg = await r.text();
    try { msg = JSON.parse(msg).detail || msg; } catch {}
    throw new Error(`${r.status}: ${msg}`);
  }
  return r.json();
}

/* ==================== Tabs ==================== */
function initTabs() {
  const tabs = Array.from(document.querySelectorAll('[role="tab"]'));
  const panels = Array.from(document.querySelectorAll('[role="tabpanel"]'));

  function activate(idx) {
    tabs.forEach((t, i) => {
      const sel = i === idx;
      t.setAttribute("aria-selected", sel ? "true" : "false");
      t.tabIndex = sel ? 0 : -1;
      panels[i].hidden = !sel;
    });
    if (idx === 1) renderLibraryTable();
    if (idx === 2) ensureDemo3Loaded();
  }

  tabs.forEach((t, i) => {
    t.addEventListener("click", () => activate(i));
    t.addEventListener("keydown", (e) => {
      if (e.key === "ArrowRight") { e.preventDefault(); const n = (i + 1) % tabs.length; activate(n); tabs[n].focus(); }
      if (e.key === "ArrowLeft") { e.preventDefault(); const n = (i - 1 + tabs.length) % tabs.length; activate(n); tabs[n].focus(); }
    });
  });

  // Sub-tabs inside Research tab
  const bSc = document.getElementById("resSubSc");
  const bImg = document.getElementById("resSubImg");
  bSc.addEventListener("click", () => {
    bSc.classList.add("active"); bImg.classList.remove("active");
    document.getElementById("researchScBox").hidden = false;
    document.getElementById("researchImgBox").hidden = true;
    ensureDemo3Loaded();
  });
  bImg.addEventListener("click", () => {
    bImg.classList.add("active"); bSc.classList.remove("active");
    document.getElementById("researchScBox").hidden = true;
    document.getElementById("researchImgBox").hidden = false;
    ensureDemo2Loaded();
  });
}

/* ==================== Status & Library Refresh ==================== */
async function loadStatus() {
  try {
    const st = await api("/api/status");
    state.status = st;
    const dot = document.getElementById("ollamaDot");
    const lbl = document.getElementById("ollamaLabel");
    if (st.ollama.ollama_running && st.ollama.biomed_available) {
      dot.className = "dot";
      lbl.textContent = st.ollama.medgemma2_available
        ? "Ollama Local • EmbeddingGemma + MedGemma 2 E4B (100% Офлайн)"
        : "Ollama Local • EmbeddingGemma (100% Офлайн)";
    } else {
      dot.className = "dot err";
      lbl.textContent = "Ollama не запущено або модель не знайдено";
    }
    const g = st.demos.guidelines;
    document.getElementById("statsPill").textContent =
      `Бібліотека: ${g.n_guidelines} джерел (${g.n_chunks} розд.)`;

    // If medgemma2 isn't available on this PC, default cleanly to mode="embed"
    if (!st.ollama.medgemma2_available && (state.mode === "pair" || state.mode === "medgemma")) {
      setMode("embed");
    }

    // Populate source dropdown
    const sel = document.getElementById("d1SourceFilter");
    const prevVal = sel.value;
    sel.innerHTML = `<option value="">Усі документи (${g.n_guidelines})</option>`;
    (g.manifest || []).forEach(m => {
      const opt = document.createElement("option");
      opt.value = m.short;
      opt.textContent = `${m.short} (${m.year})`;
      sel.appendChild(opt);
    });
    sel.value = prevVal;

    // Show BGE-M3 toggle only in pure embed mode & when baseline exists
    updateModeControls();

    // Modality buttons for research tab
    const mBox = document.getElementById("d2ModalityBtns");
    mBox.innerHTML = "";
    (st.demos.images.modalities || []).forEach(m => {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "btn-ghost" + (m.key === state.d2Modality ? " active" : "");
      btn.dataset.mod = m.key;
      btn.textContent = `${m.title_ru} (${m.n_images})`;
      btn.addEventListener("click", () => switchModality(m.key));
      mBox.appendChild(btn);
    });

    renderLibraryTable();
  } catch (e) {
    document.getElementById("ollamaDot").className = "dot err";
    document.getElementById("ollamaLabel").textContent = "Помилка API: " + e.message;
  }
}

/* ==================== TAB 1: 3 ANALYTICAL MODES ==================== */
function setMode(mode) {
  state.mode = mode;
  document.querySelectorAll("#modeSelector .mode-btn").forEach(b => {
    b.classList.toggle("active", b.dataset.mode === mode);
  });
  updateModeControls();
}

function updateModeControls() {
  const btn = document.getElementById("d1RunBtn");
  const hasBase = !!state.status?.demos?.guidelines?.has_baseline;
  const cmpWrap = document.getElementById("d1CompareWrap");
  const isDirect = state.mode === "medgemma";

  ["d1YearFrom", "d1SourceFilter", "d1SourceType", "d1Prefix", "d1Dim"].forEach(id => {
    const el = document.getElementById(id);
    if (el) el.disabled = isDirect;
  });
  cmpWrap.style.display = state.mode === "embed" && hasBase ? "inline-flex" : "none";

  if (state.mode === "embed") {
    btn.className = "btn";
    btn.textContent = "Знайти точні цитати (EmbeddingGemma)";
  } else if (state.mode === "medgemma") {
    btn.className = "btn";
    btn.textContent = "Запитати MedGemma 2 (довідковий огляд)";
  } else {
    btn.className = "btn-ok";
    btn.textContent = "✨ Виконати аналітичний RAG (у парі)";
  }
}

function initDemo1() {
  document.querySelectorAll("#modeSelector .mode-btn").forEach(b => {
    b.addEventListener("click", () => setMode(b.dataset.mode));
  });

  const pBox = document.getElementById("d1Presets");
  D1_PRESETS.forEach(p => {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "btn-ghost";
    b.textContent = p.label;
    b.addEventListener("click", () => {
      document.getElementById("d1Query").value = p.text;
      document.getElementById("d1Prefix").value = p.prefix;
      runActiveMode();
    });
    pBox.appendChild(b);
  });

  document.getElementById("d1RunBtn").addEventListener("click", runActiveMode);
  document.getElementById("d1Query").value = D1_PRESETS[0].text;
  setMode("pair");
}

function copyTextWithFeedback(text, btnEl, okLabel = "✓ Скопійовано") {
  navigator.clipboard?.writeText(text).then(() => {
    const prev = btnEl.textContent;
    btnEl.textContent = okLabel;
    setTimeout(() => { btnEl.textContent = prev; }, 1600);
  });
}

function copyCitation(item, btnEl) {
  const loc = item.page ? `стор. ${item.page}` : item.heading;
  const txt = `${item.short} (${item.year}) — ${item.title}\nРозділ: ${loc} (${item.pmcid})\n«${item.body}»\nДжерело: ${item.url}`;
  copyTextWithFeedback(txt, btnEl);
}

function renderGuidelineCard(item, rank) {
  const isPdf = item.source_type === "user_pdf";
  const locBadge = item.page ? `Стор. ${item.page}` : "";
  const typeTag = isPdf
    ? `<span class="badge ok">Мій PDF</span>`
    : (item.source_type === "pmc_import" ? `<span class="badge warn">PMC імпорт</span>` : "");
  const origLink = isPdf
    ? `<a href="${esc(item.url)}" target="_blank" rel="noopener">Відкрити PDF (${locBadge}) ↗</a>`
    : `<a href="${esc(item.url)}" target="_blank" rel="noopener">PubMed Central (${esc(item.pmcid)}) ↗</a>`;

  return `<div class="result-item">
    <div class="result-head">
      <div>
        <span class="badge">[${rank}] ${esc(item.short)} (${item.year})</span>
        ${typeTag}
        <span class="muted">${esc(item.condition)}</span>
      </div>
      <div class="row" style="gap:6px;">
        <span class="score-badge">cos = ${item.score.toFixed(4)}</span>
        <button type="button" class="btn-ghost copy-btn" data-copy-idx="${rank - 1}" style="padding:2px 8px;font-size:0.74rem;">📋 Копіювати цитату</button>
      </div>
    </div>
    <div class="result-heading">${esc(item.heading)}</div>
    <div class="result-body">${esc(item.body)}</div>
    <div class="result-foot">
      <span>${esc(item.title)}</span>
      <span>
        <a href="/article/${esc(item.pmcid)}?highlight=${encodeURIComponent(item.id)}#${encodeURIComponent(item.id)}" target="_blank" rel="noopener">Читати повний текст (офлайн)</a>
        &nbsp;·&nbsp;
        ${origLink}
      </span>
    </div>
  </div>`;
}

function wireCopyButtons(container, items) {
  container.querySelectorAll(".copy-btn").forEach(btn => {
    const idx = parseInt(btn.dataset.copyIdx, 10);
    if (!Number.isNaN(idx) && items[idx]) {
      btn.addEventListener("click", () => copyCitation(items[idx], btn));
    }
  });
}

function formatInlineMd(s) {
  return esc(s)
    .replace(/\*\*(.+?)\*\*/g, "<strong>$1</strong>")
    .replace(/\[(\d+(?:\s*,\s*\d+)*)\]/g, `<span class="badge">[$1]</span>`);
}

function formatRichAnswer(text) {
  const lines = String(text || "").split(/\r?\n/);
  const htmlParts = [];
  let inList = false;
  let tableRows = [];

  function flushTable() {
    if (!tableRows.length) return;
    const header = tableRows[0];
    const body = tableRows.slice(1).filter(r => !r.every(c => /^[:\-\s]+$/.test(c)));
    htmlParts.push(
      `<table><thead><tr>${header.map(c => `<th>${formatInlineMd(c)}</th>`).join("")}</tr></thead>` +
      `<tbody>${body.map(r => `<tr>${r.map(c => `<td>${formatInlineMd(c)}</td>`).join("")}</tr>`).join("")}</tbody></table>`
    );
    tableRows = [];
  }

  for (const raw of lines) {
    const line = raw.trim();
    if (!line) {
      if (inList) { htmlParts.push("</ul>"); inList = false; }
      flushTable();
      continue;
    }
    if (line.startsWith("|") && line.endsWith("|")) {
      if (inList) { htmlParts.push("</ul>"); inList = false; }
      const cells = line.slice(1, -1).split("|").map(c => c.trim());
      tableRows.push(cells);
      continue;
    } else {
      flushTable();
    }
    const hMatch = line.match(/^(#{1,4})\s+(.+)$/);
    if (hMatch) {
      if (inList) { htmlParts.push("</ul>"); inList = false; }
      const lvl = Math.min(4, Math.max(2, hMatch[1].length));
      htmlParts.push(`<h${lvl}>${formatInlineMd(hMatch[2])}</h${lvl}>`);
      continue;
    }
    const liMatch = line.match(/^[\*\-•]\s+(.+)$/);
    if (liMatch) {
      if (!inList) { htmlParts.push("<ul>"); inList = true; }
      htmlParts.push(`<li>${formatInlineMd(liMatch[1])}</li>`);
      continue;
    }
    if (inList) { htmlParts.push("</ul>"); inList = false; }
    htmlParts.push(`<p>${formatInlineMd(line)}</p>`);
  }
  if (inList) htmlParts.push("</ul>");
  flushTable();
  return htmlParts.join("\n");
}

function buildApiHistory() {
  const hist = [];
  for (const t of state.chatTurns) {
    hist.push({ role: "user", content: t.question });
    hist.push({ role: "assistant", content: t.answer });
  }
  return hist;
}

function renderChatThread(loadingQuestion = null) {
  const out = document.getElementById("d1Results");
  const isPair = state.chatMode === "pair";
  const cardCls = isPair ? "rag-card" : "rag-card direct";
  const badgeHtml = isPair
    ? `<span class="badge ok">Режим 3 • У парі (Аналітичний RAG)</span> <strong style="margin-left:6px;">Діалог по знайдених доказових джерелах</strong>`
    : `<span class="badge">Режим 2 • Тільки MedGemma 2 E4B</span> <strong style="margin-left:6px;">Офлайн-діалог (без прив'язки до локальних PDF)</strong>`;

  const turnsHtml = state.chatTurns.map((t, idx) => `
    <div class="chat-turn-user"><strong>Питання ${idx + 1}:</strong> ${esc(t.question)}</div>
    <div class="chat-turn-assistant">
      <div class="result-head" style="margin-bottom:8px;">
        <span class="score-badge">${esc(t.meta)}</span>
        <button type="button" class="btn-ghost copy-turn-btn" data-turn-idx="${idx}" style="padding:2px 9px;font-size:0.76rem;">📋 Копіювати відповідь</button>
      </div>
      <div class="rag-answer">${formatRichAnswer(t.answer)}</div>
    </div>
  `).join("");

  const loadingHtml = loadingQuestion ? `
    <div class="chat-turn-user"><strong>Уточнення:</strong> ${esc(loadingQuestion)}</div>
    <div class="chat-turn-assistant"><p class="muted" style="margin:0;">${isPair ? "Шукаю додаткові цитати через EmbeddingGemma та формую відповідь у MedGemma 2 E4B (15–40 с)..." : "MedGemma 2 E4B формує відповідь офлайн (10–30 с)..."}</p></div>
  ` : "";

  const followupPresets = isPair
    ? [
        "Зведи ключові критерії та порівняння у коротку таблицю",
        "Які конкретні порогові значення чи рівні доказовості (LoE/GoR) згадуються в цих джерелах?",
        "Яких даних бракує або де є прогалини у знайдених протоколах?"
      ]
    : [
        "Зведи це у стислу таблицю",
        "Які основні обмеження та відкриті питання в сучасній літературі?"
      ];

  const followupHtml = loadingQuestion ? "" : `
    <div class="followup-bar">
      <div class="presets" style="width:100%;margin:0 0 4px;">
        ${followupPresets.map((fp, i) => `<button type="button" class="btn-ghost fp-btn" data-fp="${i}">${esc(fp)}</button>`).join("")}
      </div>
      <input type="text" id="followupInput" placeholder="Поставте уточнювальне питання до цього огляду...">
      <button type="button" class="${isPair ? "btn-ok" : "btn"}" id="followupSendBtn">Надіслати уточнення</button>
      <button type="button" class="btn-ghost" id="copyAllDialogBtn">📋 Копіювати весь діалог</button>
      <button type="button" class="btn-ghost" id="resetDialogBtn">↺ Нова тема</button>
    </div>`;

  const sourcesHtml = isPair && state.chatSources.length ? `
    <div class="card" id="ragSourcesCol">
      <h3>Першоджерела у цьому діалозі (${state.chatSources.length} розділів, знайдено EmbeddingGemma)</h3>
      ${state.chatSources.map((x, i) => renderGuidelineCard(x, i + 1)).join("")}
    </div>` : "";

  out.innerHTML = `
    <div class="${cardCls}">
      <div class="result-head" style="margin-bottom:6px;">
        <div>${badgeHtml}</div>
        <span class="muted" style="font-size:0.78rem;">Повідомлень у діалозі: ${state.chatTurns.length}</span>
      </div>
      ${turnsHtml}
      ${loadingHtml}
      ${followupHtml}
      <p class="muted" style="margin:10px 0 0;font-size:0.77rem;">
        ${isPair ? "Усі відповіді побудовані строго за фрагментами [1]–[" + state.chatSources.length + "] нижче. Не є індивідуальним призначенням для пацієнта." : "Загальний довідковий огляд без перевірки по локальних PDF. Для перевірених цитат використовуйте Режим 1 або Режим 3."}
      </p>
    </div>
    ${sourcesHtml}`;

  // Wire buttons
  out.querySelectorAll(".copy-turn-btn").forEach(b => {
    const idx = parseInt(b.dataset.turnIdx, 10);
    b.addEventListener("click", () => {
      const t = state.chatTurns[idx];
      let payload = t.answer;
      if (isPair && state.chatSources.length) {
        const srcList = state.chatSources.map((s, i) => `[${i + 1}] ${s.short} (${s.year}) — ${s.heading} (${s.pmcid})`).join("\n");
        payload += `\n\nДжерела:\n${srcList}`;
      }
      copyTextWithFeedback(payload, b);
    });
  });

  out.querySelectorAll(".fp-btn").forEach(b => {
    const txt = followupPresets[parseInt(b.dataset.fp, 10)];
    b.addEventListener("click", () => {
      document.getElementById("followupInput").value = txt;
      sendFollowup();
    });
  });

  document.getElementById("followupSendBtn")?.addEventListener("click", sendFollowup);
  document.getElementById("followupInput")?.addEventListener("keydown", (e) => {
    if (e.key === "Enter") sendFollowup();
  });
  document.getElementById("resetDialogBtn")?.addEventListener("click", () => {
    state.chatTurns = [];
    state.chatSources = [];
    document.getElementById("d1Results").innerHTML = "";
    document.getElementById("d1Query").focus();
  });
  document.getElementById("copyAllDialogBtn")?.addEventListener("click", (e) => {
    const body = state.chatTurns.map((t, i) => `Питання ${i + 1}: ${t.question}\n\n${t.answer}`).join("\n\n---\n\n");
    const srcList = isPair && state.chatSources.length
      ? "\n\nДжерела:\n" + state.chatSources.map((s, i) => `[${i + 1}] ${s.short} (${s.year}) — ${s.heading} (${s.pmcid})`).join("\n")
      : "";
    copyTextWithFeedback(body + srcList, e.currentTarget);
  });

  if (isPair && state.chatSources.length) {
    wireCopyButtons(document.getElementById("ragSourcesCol"), state.chatSources);
  }
}

async function sendFollowup() {
  const inp = document.getElementById("followupInput");
  const q = (inp?.value || "").trim();
  if (!q) return;
  await executeChatTurn(q, false);
}

async function executeChatTurn(query, resetFirst) {
  const btn = document.getElementById("d1RunBtn");
  const yearVal = document.getElementById("d1YearFrom").value;
  if (resetFirst) {
    state.chatTurns = [];
    state.chatSources = [];
    state.chatMode = state.mode;
  }
  btn.disabled = true;
  renderChatThread(query);

  try {
    if (state.chatMode === "medgemma") {
      const res = await api("/api/demo1/medgemma_direct", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ query, history: buildApiHistory() })
      });
      state.chatTurns.push({
        question: query,
        answer: res.answer,
        meta: `генерація: ${(res.generate_ms / 1000).toFixed(1)} с`
      });
      renderChatThread(null);
    } else {
      const res = await api("/api/demo1/rag", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          query,
          prefix_key: document.getElementById("d1Prefix").value,
          top_k: 6,
          dim: parseInt(document.getElementById("d1Dim").value, 10),
          source_filter: document.getElementById("d1SourceFilter").value || null,
          year_from: yearVal ? parseInt(yearVal, 10) : null,
          source_type: document.getElementById("d1SourceType").value || null,
          history: buildApiHistory(),
          existing_source_ids: state.chatSources.map(s => s.id)
        })
      });
      state.chatSources = res.sources;
      const addedNote = !resetFirst && res.added_new_sources > 0 ? ` • +${res.added_new_sources} нов. цитат` : "";
      state.chatTurns.push({
        question: query,
        answer: res.answer,
        meta: `пошук: ${res.retrieve_ms} мс • аналіз: ${(res.generate_ms / 1000).toFixed(1)} с${addedNote}`
      });
      renderChatThread(null);
    }
  } catch (e) {
    document.getElementById("d1Results").innerHTML = `<div class="card"><p style="color:var(--danger);">Помилка: ${esc(e.message)}</p></div>`;
  } finally {
    btn.disabled = false;
  }
}

async function runActiveMode() {
  const query = document.getElementById("d1Query").value.trim();
  if (!query) return;

  if (state.mode === "medgemma" || state.mode === "pair") {
    await executeChatTurn(query, true);
    return;
  }

  const btn = document.getElementById("d1RunBtn");
  const out = document.getElementById("d1Results");
  const yearVal = document.getElementById("d1YearFrom").value;
  const commonFilters = {
    query,
    prefix_key: document.getElementById("d1Prefix").value,
    dim: parseInt(document.getElementById("d1Dim").value, 10),
    source_filter: document.getElementById("d1SourceFilter").value || null,
    year_from: yearVal ? parseInt(yearVal, 10) : null,
    source_type: document.getElementById("d1SourceType").value || null
  };

  btn.disabled = true;
  try {
    out.innerHTML = `<div class="card"><p class="muted">Виконую локальний пошук цитат через EmbeddingGemma...</p></div>`;
    const res = await api("/api/demo1/search", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        ...commonFilters,
        top_k: 6,
        compare_baseline: document.getElementById("d1Compare").checked
      })
    });
    if (!res.biomed_results.length) {
      out.innerHTML = `<div class="card"><p class="muted">За обраними фільтрами документів не знайдено. Спробуйте скинути фільтр року або джерела.</p></div>`;
      return;
    }
    if (res.baseline_results) {
      out.innerHTML = `<div class="grid-2">
        <div class="card" id="biomedCol">
          <h3>EmbeddingGemma for Biomedicine (${res.dim}d) <span class="score-badge">${res.biomed_ms} мс</span></h3>
          ${res.biomed_results.map((x, i) => renderGuidelineCard(x, i + 1)).join("")}
        </div>
        <div class="card" id="baseCol">
          <h3>BGE-M3 (універсальна модель) <span class="score-badge">${res.baseline_ms} мс</span></h3>
          ${res.baseline_results.map((x, i) => renderGuidelineCard(x, i + 1)).join("")}
        </div>
      </div>`;
      wireCopyButtons(document.getElementById("biomedCol"), res.biomed_results);
      wireCopyButtons(document.getElementById("baseCol"), res.baseline_results);
    } else {
      out.innerHTML = `<div class="card" id="biomedCol">
        <h3>Режим 1 • EmbeddingGemma for Biomedicine (${res.dim}d) <span class="score-badge">${res.biomed_ms} мс</span></h3>
        <p class="muted" style="margin:0 0 10px;">Дослівні цитати з локальної бібліотеки без генерації тексту (0% галюцинацій).</p>
        ${res.biomed_results.map((x, i) => renderGuidelineCard(x, i + 1)).join("")}
      </div>`;
      wireCopyButtons(document.getElementById("biomedCol"), res.biomed_results);
    }
  } catch (e) {
    out.innerHTML = `<div class="card"><p style="color:var(--danger);">Помилка: ${esc(e.message)}</p></div>`;
  } finally {
    btn.disabled = false;
  }
}

/* ==================== TAB 2: LIBRARY MANAGER (+PDF & PMC) ==================== */
function initLibraryManager() {
  const dz = document.getElementById("pdfDropzone");
  const fi = document.getElementById("pdfFileInput");
  const lbl = document.getElementById("pdfFileLabel");

  function pickFile(f) {
    if (!f) return;
    state.selectedPdfFile = f;
    lbl.textContent = `Обрано: ${f.name} (${(f.size / 1024).toFixed(0)} КБ)`;
    if (!document.getElementById("pdfShortName").value.trim()) {
      document.getElementById("pdfShortName").value = f.name.replace(/\.pdf$/i, "").slice(0, 32);
    }
  }

  dz.addEventListener("click", () => fi.click());
  fi.addEventListener("change", (e) => pickFile(e.target.files?.[0]));
  dz.addEventListener("dragover", (e) => { e.preventDefault(); dz.classList.add("over"); });
  dz.addEventListener("dragleave", () => dz.classList.remove("over"));
  dz.addEventListener("drop", (e) => {
    e.preventDefault();
    dz.classList.remove("over");
    pickFile(e.dataTransfer.files?.[0]);
  });

  document.getElementById("pdfUploadBtn").addEventListener("click", uploadUserPdf);
  document.getElementById("pmcSearchBtn").addEventListener("click", searchPmc);
  document.getElementById("pmcTopic").addEventListener("keydown", (e) => {
    if (e.key === "Enter") searchPmc();
  });
  document.getElementById("libFilterInput").addEventListener("input", renderLibraryTable);
}

async function uploadUserPdf() {
  const statusEl = document.getElementById("pdfUploadStatus");
  if (!state.selectedPdfFile) {
    statusEl.innerHTML = `<span style="color:var(--warn);">Спочатку оберіть PDF-файл.</span>`;
    return;
  }
  const btn = document.getElementById("pdfUploadBtn");
  btn.disabled = true;
  statusEl.innerHTML = `<span class="muted">Витягую текст по сторінках та кодую через локальну EmbeddingGemma...</span>`;
  try {
    const fd = new FormData();
    fd.append("file", state.selectedPdfFile);
    fd.append("short_name", document.getElementById("pdfShortName").value.trim());
    fd.append("year", document.getElementById("pdfYear").value || "2026");
    fd.append("condition", document.getElementById("pdfCondition").value.trim() || "Clinical Guideline / Paper");
    const res = await api("/api/library/upload_pdf", { method: "POST", body: fd });
    statusEl.innerHTML = `<div style="color:var(--ok);font-weight:600;">✓ Додано «${esc(res.doc.short)}»: ${res.n_pages} стор., ${res.n_chunks} фрагментів проіндексовано за ${(res.index_ms / 1000).toFixed(1)} с!</div>`;
    state.selectedPdfFile = null;
    document.getElementById("pdfFileInput").value = "";
    document.getElementById("pdfFileLabel").textContent = "Файл не обрано";
    document.getElementById("pdfShortName").value = "";
    await loadStatus();
  } catch (e) {
    statusEl.innerHTML = `<span style="color:var(--danger);">Помилка: ${esc(e.message)}</span>`;
  } finally {
    btn.disabled = false;
  }
}

async function searchPmc() {
  const topic = document.getElementById("pmcTopic").value.trim();
  const out = document.getElementById("pmcSearchOut");
  if (!topic) return;
  const btn = document.getElementById("pmcSearchBtn");
  btn.disabled = true;
  out.innerHTML = `<span class="muted">Шукаю відкриті повнотекстові публікації в Europe PMC...</span>`;
  try {
    const res = await api("/api/library/pmc_search", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        topic,
        evidence_only: document.getElementById("pmcEvidenceOnly").checked,
        year_from: parseInt(document.getElementById("pmcYearFrom").value || "2021", 10),
        limit: 10
      })
    });
    state.pmcCandidates = res.results || [];
    if (!state.pmcCandidates.length) {
      out.innerHTML = `<span class="muted">Відкритих статей не знайдено. Спробуйте спростити запит (англійською) або зняти галочку «Лише гайдлайни».</span>`;
      return;
    }
    out.innerHTML = `
      <div style="max-height:260px;overflow-y:auto;border:1px solid var(--border);border-radius:10px;padding:8px;margin-bottom:8px;">
        ${state.pmcCandidates.map((it, idx) => `
          <label style="display:flex;gap:8px;align-items:flex-start;padding:6px 4px;border-bottom:1px solid var(--border);font-size:0.81rem;">
            <input type="checkbox" class="pmc-chk" value="${idx}" ${it.already_indexed ? "disabled" : ""}>
            <div>
              <strong>${esc(it.title)}</strong>
              <div class="muted">${esc(it.journal)} (${it.year}) • цитувань: ${it.cited_by} • <span class="mono">${esc(it.pmcid)}</span>
              ${it.already_indexed ? `<span class="badge ok">Вже у базі</span>` : ""}</div>
            </div>
          </label>
        `).join("")}
      </div>
      <div class="row">
        <button type="button" class="btn-ok" id="pmcImportBtn">Імпортувати обрані в офлайн-бібліотеку</button>
        <span id="pmcImportStatus" class="muted"></span>
      </div>`;
    document.getElementById("pmcImportBtn").addEventListener("click", importSelectedPmc);
  } catch (e) {
    out.innerHTML = `<span style="color:var(--danger);">${esc(e.message)}</span>`;
  } finally {
    btn.disabled = false;
  }
}

async function importSelectedPmc() {
  const checked = Array.from(document.querySelectorAll(".pmc-chk:checked")).map(el => state.pmcCandidates[parseInt(el.value, 10)]);
  const stEl = document.getElementById("pmcImportStatus");
  if (!checked.length) {
    stEl.textContent = "Оберіть хоча б одну статтю.";
    return;
  }
  const btn = document.getElementById("pmcImportBtn");
  btn.disabled = true;
  stEl.textContent = `Завантажую та індексую ${checked.length} публ. локально...`;
  try {
    const topic = document.getElementById("pmcTopic").value.trim();
    const payload = checked.map(c => ({
      pmcid: c.pmcid,
      year: c.year,
      short: `${(c.journal || "PMC").split(" ")[0]} ${c.year} (${c.pmcid.slice(-4)})`,
      condition: topic
    }));
    const res = await api("/api/library/pmc_import", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ items: payload })
    });
    const okN = res.imported.length;
    const errTxt = res.errors.length ? ` | Помилки: ${res.errors.join("; ")}` : "";
    stEl.innerHTML = `<span style="color:var(--ok);font-weight:600;">✓ Додано ${okN} публ. у локальну офлайн-базу!</span>${esc(errTxt)}`;
    await loadStatus();
  } catch (e) {
    stEl.innerHTML = `<span style="color:var(--danger);">${esc(e.message)}</span>`;
  } finally {
    btn.disabled = false;
  }
}

function renderLibraryTable() {
  const manifest = state.status?.demos?.guidelines?.manifest || [];
  const q = (document.getElementById("libFilterInput")?.value || "").trim().toLowerCase();
  const filtered = manifest.filter(m =>
    !q ||
    (m.short || "").toLowerCase().includes(q) ||
    (m.title || "").toLowerCase().includes(q) ||
    (m.condition || "").toLowerCase().includes(q)
  );
  document.getElementById("libTableTitle").textContent =
    `Локальна бібліотека доказових джерел (${manifest.length} документів, ${state.status?.demos?.guidelines?.n_chunks || 0} розділів)`;
  const tbody = document.getElementById("libTableBody");
  tbody.innerHTML = filtered.map(m => {
    const id = m.doc_id || m.pmcid;
    const stype = m.source_type || "built_in";
    const typeBadge = stype === "user_pdf"
      ? `<span class="badge ok">Мій PDF</span>`
      : (stype === "pmc_import" ? `<span class="badge warn">PMC імпорт</span>` : `<span class="badge">Протокол</span>`);
    return `<tr>
      <td><strong>${esc(m.short)}</strong><div class="mono muted">${esc(id)}</div></td>
      <td>${esc(m.title)}<div class="muted">${esc(m.condition)}</div></td>
      <td class="mono">${m.year}</td>
      <td class="mono">${m.n_chunks}</td>
      <td>${typeBadge}</td>
      <td style="white-space:nowrap;">
        <a href="/article/${esc(id)}" target="_blank" rel="noopener" style="margin-right:8px;">Читати</a>
        <button type="button" class="btn-danger del-doc-btn" data-doc-id="${esc(id)}">Видалити</button>
      </td>
    </tr>`;
  }).join("");

  tbody.querySelectorAll(".del-doc-btn").forEach(btn => {
    btn.addEventListener("click", async () => {
      const docId = btn.dataset.docId;
      if (!confirm(`Видалити документ ${docId} із локального індексу?`)) return;
      btn.disabled = true;
      await api(`/api/library/doc/${encodeURIComponent(docId)}`, { method: "DELETE" });
      await loadStatus();
    });
  });
}

/* ==================== TAB 3: RESEARCH MODULES ==================== */
function initResearchModules() {
  document.getElementById("d2TextSearchBtn").addEventListener("click", runDemo2TextSearch);
  document.getElementById("d2FewBtn").addEventListener("click", runDemo2FewShot);
  document.getElementById("d2Canvas").addEventListener("click", onD2CanvasClick);

  const pBox = document.getElementById("d3Presets");
  D3_PRESETS.forEach(p => {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "btn-ghost";
    b.textContent = p.label;
    b.addEventListener("click", () => {
      document.getElementById("d3Query").value = p.text;
      runDemo3Search();
    });
    pBox.appendChild(b);
  });
  document.getElementById("d3Query").value = D3_PRESETS[0].text;
  document.getElementById("d3SearchBtn").addEventListener("click", runDemo3Search);
  document.getElementById("d3ResetBtn").addEventListener("click", () => {
    state.d3Scores = null;
    document.getElementById("d3SearchStatus").textContent = "";
    drawD3Umap();
  });
  document.getElementById("d3ProbeBtn").addEventListener("click", runDemo3Probe);
  document.getElementById("d3Canvas").addEventListener("click", onD3CanvasClick);
}

async function ensureDemo2Loaded() { await switchModality(state.d2Modality); }

async function switchModality(mod) {
  state.d2Modality = mod;
  state.d2SelectedId = null;
  document.querySelectorAll("#d2ModalityBtns button").forEach(b => b.classList.toggle("active", b.dataset.mod === mod));
  const pBox = document.getElementById("d2TextPresets");
  pBox.innerHTML = "";
  (D2_PRESETS[mod] || []).forEach(p => {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "btn-ghost";
    b.textContent = p.label;
    b.addEventListener("click", () => { document.getElementById("d2TextQuery").value = p.text; runDemo2TextSearch(); });
    pBox.appendChild(b);
  });
  if ((D2_PRESETS[mod] || []).length) document.getElementById("d2TextQuery").value = D2_PRESETS[mod][0].text;
  if (!state.d2Data[mod]) state.d2Data[mod] = await api(`/api/demo2/modality/${mod}`);
  const data = state.d2Data[mod];
  document.getElementById("d2SelectedBanner").innerHTML = "";
  const byClass = {};
  data.items.forEach(it => { (byClass[it.label_id] ||= []).push(it); });
  const sample = [];
  const per = Math.max(2, Math.floor(20 / Object.keys(byClass).length));
  Object.values(byClass).forEach(arr => sample.push(...arr.slice(0, per)));
  renderD2Gallery(sample);
  drawD2Umap();
  runDemo2FewShot();
}

function renderD2Gallery(items, showScore = false) {
  const gal = document.getElementById("d2Gallery");
  gal.innerHTML = items.map(it => `
    <div class="img-card ${it.id === state.d2SelectedId ? "selected" : ""}" data-id="${esc(it.id)}">
      <img src="/api/images/${esc(it.rel_path)}" alt="${esc(it.label_ru)}" loading="lazy">
      <div class="img-cap">
        <div style="font-weight:600;">${esc(it.label_ru)}</div>
        ${showScore && it.score != null ? `<div class="mono" style="color:var(--accent);">cos = ${it.score.toFixed(4)}</div>` : `<div class="muted">${esc(it.id)}</div>`}
      </div>
    </div>`).join("");
  gal.querySelectorAll(".img-card").forEach(card => card.addEventListener("click", () => runDemo2Similar(card.dataset.id)));
}

async function runDemo2Similar(imageId) {
  state.d2SelectedId = imageId;
  const res = await api("/api/demo2/search_similar", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ modality: state.d2Modality, image_id: imageId, top_k: 12, dim: parseInt(document.getElementById("d2FewDim").value, 10) })
  });
  const q = res.query_item;
  const mgReady = !!state.status?.ollama?.medgemma2_available;
  document.getElementById("d2SelectedBanner").innerHTML = `
    <div style="padding:10px;border-radius:10px;background:var(--surface2);border:1px solid var(--accent);">
      <div class="row" style="justify-content:space-between;">
        <div class="row">
          <img src="/api/images/${esc(q.rel_path)}" style="width:64px;height:64px;border-radius:8px;object-fit:cover;">
          <div>
            <div class="badge">${esc(q.id)}</div>
            <div style="font-weight:700;margin-top:3px;">${esc(q.label_ru)}</div>
          </div>
        </div>
        <button type="button" class="btn-ok" id="d2DescribeBtn" ${mgReady ? "" : "disabled"}>✨ Описати (MedGemma 2)</button>
      </div>
      <div id="d2DescribeOut" style="margin-top:8px;"></div>
    </div>`;
  document.getElementById("d2DescribeBtn")?.addEventListener("click", () => runDemo2Describe(q.id));
  renderD2Gallery(res.results, true);
  drawD2Umap();
}

async function runDemo2Describe(imageId) {
  const btn = document.getElementById("d2DescribeBtn");
  const out = document.getElementById("d2DescribeOut");
  btn.disabled = true;
  out.innerHTML = `<div class="muted">MedGemma 2 аналізує зображення...</div>`;
  try {
    const res = await api("/api/demo2/describe_image", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ modality: state.d2Modality, image_id: imageId })
    });
    out.innerHTML = `<div style="padding:9px 11px;border-radius:8px;background:var(--surface);border:1px solid var(--ok);">
      <div class="result-head" style="margin-bottom:4px;">
        <span class="badge ok">MedGemma 2 E4B</span>
        <div class="row" style="gap:6px;">
          <span class="score-badge">${(res.ms / 1000).toFixed(1)} с</span>
          <button type="button" class="btn-ghost" id="copyImgDescBtn" style="padding:2px 8px;font-size:0.74rem;">📋 Копіювати</button>
        </div>
      </div>
      <div class="rag-answer">${formatRichAnswer(res.description)}</div>
    </div>`;
    document.getElementById("copyImgDescBtn")?.addEventListener("click", (e) => {
      copyTextWithFeedback(res.description, e.currentTarget);
    });
  } finally { btn.disabled = false; }
}

async function runDemo2TextSearch() {
  const query = document.getElementById("d2TextQuery").value.trim();
  if (!query) return;
  const res = await api("/api/demo2/search_text", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ modality: state.d2Modality, query, top_k: 12, dim: parseInt(document.getElementById("d2FewDim").value, 10) })
  });
  state.d2SelectedId = null;
  document.getElementById("d2SelectedBanner").innerHTML = `<div class="muted">Text → Image (${res.ms} мс): <strong>${esc(query)}</strong></div>`;
  renderD2Gallery(res.results, true);
}

async function runDemo2FewShot() {
  const res = await api("/api/demo2/few_shot", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ modality: state.d2Modality, k_per_class: parseInt(document.getElementById("d2FewK").value, 10), dim: parseInt(document.getElementById("d2FewDim").value, 10) })
  });
  document.getElementById("d2FewOutput").innerHTML = `
    <div class="kpi-row">
      <div class="kpi"><div class="val">${(res.accuracy * 100).toFixed(1)}%</div><div class="lbl">Accuracy (тест: ${res.n_test})</div></div>
      <div class="kpi"><div class="val">${(res.macro_f1 * 100).toFixed(1)}%</div><div class="lbl">Macro-F1</div></div>
      <div class="kpi"><div class="val">${res.train_ms} мс</div><div class="lbl">Навчання (${res.n_train} фото)</div></div>
    </div>`;
}

function drawScatter(canvas, points, getColor, selectedIdx, highlightFn) {
  const dpr = window.devicePixelRatio || 1;
  const rect = canvas.getBoundingClientRect();
  const w = Math.max(320, Math.floor(rect.width));
  const h = Math.max(300, Math.floor(rect.height));
  canvas.width = w * dpr; canvas.height = h * dpr;
  const ctx = canvas.getContext("2d");
  ctx.scale(dpr, dpr);
  ctx.clearRect(0, 0, w, h);
  if (!points.length) return [];
  let minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity;
  for (const p of points) {
    if (p.umap_x < minX) minX = p.umap_x; if (p.umap_x > maxX) maxX = p.umap_x;
    if (p.umap_y < minY) minY = p.umap_y; if (p.umap_y > maxY) maxY = p.umap_y;
  }
  const pad = 26;
  const sx = (w - 2 * pad) / Math.max(maxX - minX, 1e-6);
  const sy = (h - 2 * pad) / Math.max(maxY - minY, 1e-6);
  const screenPts = [];
  points.forEach((p, idx) => {
    const x = pad + (p.umap_x - minX) * sx;
    const y = h - (pad + (p.umap_y - minY) * sy);
    screenPts.push({ x, y, idx });
    const r = idx === selectedIdx ? 7.5 : (highlightFn ? highlightFn(idx).r : 4.5);
    ctx.beginPath(); ctx.arc(x, y, r, 0, Math.PI * 2);
    ctx.fillStyle = getColor(p, idx);
    ctx.globalAlpha = highlightFn ? highlightFn(idx).alpha : 0.88;
    ctx.fill();
    if (idx === selectedIdx) { ctx.globalAlpha = 1; ctx.lineWidth = 2.5; ctx.strokeStyle = "#fff"; ctx.stroke(); }
  });
  ctx.globalAlpha = 1;
  return screenPts;
}

function drawD2Umap() {
  const data = state.d2Data[state.d2Modality];
  if (!data) return;
  const selIdx = data.items.findIndex(x => x.id === state.d2SelectedId);
  state.d2PointsScreen = drawScatter(document.getElementById("d2Canvas"), data.items, it => PALETTE[it.label_id % PALETTE.length], selIdx, null);
  document.getElementById("d2Legend").innerHTML = data.summary.classes.map(c =>
    `<span class="legend-item"><span class="swatch" style="background:${PALETTE[c.id % PALETTE.length]}"></span>${esc(c.label_ru)}</span>`
  ).join("");
}

function onD2CanvasClick(ev) {
  const rect = ev.target.getBoundingClientRect();
  const mx = ev.clientX - rect.left, my = ev.clientY - rect.top;
  let best = null, bestD = 324;
  for (const pt of state.d2PointsScreen) { const d = (pt.x - mx) ** 2 + (pt.y - my) ** 2; if (d < bestD) { bestD = d; best = pt.idx; } }
  if (best != null) runDemo2Similar(state.d2Data[state.d2Modality].items[best].id);
}

async function ensureDemo3Loaded() {
  if (state.d3Cells.length) { drawD3Umap(); return; }
  const data = await api("/api/demo3/cells");
  state.d3Cells = data.cells;
  state.d3Panels = data.panels;
  drawD3Umap();
  runDemo3Probe();
}

function scoreToHeatColor(norm) {
  const t = Math.max(0, Math.min(1, norm));
  if (t < 0.35) return "#334155";
  if (t < 0.65) return "#0ea5e9";
  if (t < 0.85) return "#f59e0b";
  return "#ef4444";
}

function drawD3Umap() {
  const cells = state.d3Cells;
  if (!cells.length) return;
  let minS = 0, maxS = 1;
  if (state.d3Scores) { minS = Math.min(...state.d3Scores); maxS = Math.max(...state.d3Scores); }
  const span = Math.max(maxS - minS, 1e-6);
  state.d3PointsScreen = drawScatter(
    document.getElementById("d3Canvas"),
    cells,
    (c, idx) => state.d3Scores ? scoreToHeatColor((state.d3Scores[idx] - minS) / span) : c.color,
    state.d3SelectedIdx,
    state.d3Scores ? (idx => { const n = (state.d3Scores[idx] - minS) / span; return { r: n > 0.78 ? 6 : 3.8, alpha: n > 0.65 ? 0.96 : 0.32 }; }) : null
  );
  const leg = document.getElementById("d3Legend");
  if (!state.d3Scores) {
    const counts = {}; cells.forEach(c => { counts[c.cell_type] = (counts[c.cell_type] || 0) + 1; });
    leg.innerHTML = Object.entries(state.d3Panels).filter(([ct]) => counts[ct]).map(([ct, cfg]) =>
      `<span class="legend-item"><span class="swatch" style="background:${cfg.color}"></span>${esc(cfg.ru)} (${counts[ct]})</span>`).join("");
  } else {
    leg.innerHTML = `<span class="legend-item"><span class="swatch" style="background:#334155"></span>Низька (${minS.toFixed(3)})</span>
      <span class="legend-item"><span class="swatch" style="background:#ef4444"></span>Максимальний збіг (${maxS.toFixed(3)})</span>`;
  }
}

function onD3CanvasClick(ev) {
  const rect = ev.target.getBoundingClientRect();
  const mx = ev.clientX - rect.left, my = ev.clientY - rect.top;
  let best = null, bestD = 256;
  for (const pt of state.d3PointsScreen) { const d = (pt.x - mx) ** 2 + (pt.y - my) ** 2; if (d < bestD) { bestD = d; best = pt.idx; } }
  if (best != null) { state.d3SelectedIdx = best; drawD3Umap(); inspectCell(state.d3Cells[best]); }
}

function inspectCell(cell) {
  document.getElementById("d3RightPanel").innerHTML = `
    <h3>Інспектор клітини <span class="mono">${esc(cell.barcode)}</span></h3>
    <div style="margin-bottom:8px;"><span class="swatch" style="background:${cell.color};margin-right:6px;"></span><strong>${esc(cell.cell_type_ru)}</strong> • UMI: ${cell.total_umi}</div>
    <div class="mono" style="margin-bottom:8px;">Топ-гени: ${esc(cell.top_genes.join(", "))}</div>
    <div class="code-box">${esc(cell.text_preview)}</div>`;
}

async function runDemo3Search() {
  const query = document.getElementById("d3Query").value.trim();
  if (!query) return;
  const res = await api("/api/demo3/search_text", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ query, top_k: 12, dim: parseInt(document.getElementById("d3ProbeDim").value, 10) })
  });
  state.d3Scores = res.scores;
  document.getElementById("d3SearchStatus").textContent = `${res.ms} мс • #1: ${res.lineage_ranking[0].cell_type_ru}`;
  drawD3Umap();
  const minM = Math.min(...res.lineage_ranking.map(x => x.mean_score));
  const maxM = Math.max(...res.lineage_ranking.map(x => x.mean_score));
  const span = Math.max(maxM - minM, 1e-6);
  document.getElementById("d3RightPanel").innerHTML = `
    <h3>Ранжування популяцій</h3>
    ${res.lineage_ranking.map(r => {
      const pct = Math.max(8, Math.round(((r.mean_score - minM) / span) * 100));
      return `<div class="bar-row"><div><span class="swatch" style="background:${r.color};margin-right:6px;"></span>${esc(r.cell_type_ru)}</div>
        <div class="bar-track"><div class="bar-fill" style="width:${pct}%;background:${r.color}"></div></div>
        <div class="mono">${r.mean_score.toFixed(4)}</div></div>`;
    }).join("")}`;
}

async function runDemo3Probe() {
  const res = await api("/api/demo3/linear_probe", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ k_per_class: parseInt(document.getElementById("d3ProbeK").value, 10), dim: parseInt(document.getElementById("d3ProbeDim").value, 10) })
  });
  document.getElementById("d3ProbeOutput").innerHTML = `
    <div class="kpi-row">
      <div class="kpi"><div class="val">${(res.accuracy * 100).toFixed(1)}%</div><div class="lbl">Accuracy (тест: ${res.n_test})</div></div>
      <div class="kpi"><div class="val">${(res.macro_f1 * 100).toFixed(1)}%</div><div class="lbl">Macro-F1</div></div>
      <div class="kpi"><div class="val">${res.train_ms} мс</div><div class="lbl">Навчання (${res.n_train})</div></div>
    </div>`;
}

document.addEventListener("DOMContentLoaded", async () => {
  initTabs();
  initDemo1();
  initLibraryManager();
  initResearchModules();
  await loadStatus();
});
