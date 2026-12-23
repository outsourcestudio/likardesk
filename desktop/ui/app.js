(() => {
  const tauri = window.__TAURI__;
  const invoke = tauri?.core?.invoke;
  const listen = tauri?.event?.listen;
  const dialogPlugin = tauri?.dialog;
  const openerPlugin = tauri?.opener;

  const state = {
    overview: null,
    documents: [],
  };

  const $ = (id) => document.getElementById(id);

  function showBanner(text, kind = "warn") {
    const el = $("global-banner");
    el.textContent = text;
    el.className = `banner ${kind === "ok" ? "banner-ok" : kind === "error" ? "banner-error" : ""}`;
    el.hidden = false;
  }

  function clearBanner() {
    $("global-banner").hidden = true;
  }

  function escapeHtml(s) {
    return String(s ?? "")
      .replaceAll("&", "&amp;")
      .replaceAll("<", "&lt;")
      .replaceAll(">", "&gt;")
      .replaceAll('"', "&quot;");
  }

  // Fallback light-dismiss for WebKit where <dialog closedby="any"> is not yet native
  function setupDialogLightDismiss() {
    if ("closedBy" in HTMLDialogElement.prototype) return;
    const isOutside = (e, dlg) => {
      const r = dlg.getBoundingClientRect();
      return e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom;
    };
    document.querySelectorAll('dialog[closedby="any"]').forEach((dlg) => {
      let pressedOutside = false;
      dlg.addEventListener("pointerdown", (e) => {
        pressedOutside = isOutside(e, dlg);
      });
      dlg.addEventListener("pointerup", (e) => {
        if (pressedOutside && isOutside(e, dlg)) dlg.close();
      });
    });
  }

  function setupTabs() {
    const buttons = document.querySelectorAll(".tab-btn");
    const panels = document.querySelectorAll(".tab-panel");
    buttons.forEach((btn) => {
      btn.addEventListener("click", () => {
        const target = btn.dataset.tab;
        buttons.forEach((b) => {
          const active = b.dataset.tab === target;
          b.classList.toggle("active", active);
          b.setAttribute("aria-selected", String(active));
        });
        panels.forEach((p) => {
          const active = p.id === `panel-${target}`;
          p.hidden = !active;
          p.classList.toggle("active", active);
        });
      });
    });
  }

  function renderOverview() {
    const ov = state.overview;
    if (!ov) return;

    const eng = ov.engine;
    const pillEng = $("pill-engine");
    pillEng.textContent = eng.engine_running
      ? `Рушій: ${eng.engine_mode === "embedded" ? "вбудований" : "локальний"}`
      : "Рушій: зупинено";
    pillEng.className = `pill ${eng.engine_running ? "pill-ok" : "pill-warn"}`;

    const pillEmbed = $("pill-embed");
    pillEmbed.textContent = eng.biomed_available ? "EmbeddingGemma: готово" : "EmbeddingGemma: не завантажено";
    pillEmbed.className = `pill ${eng.biomed_available ? "pill-ok" : "pill-warn"}`;

    const pillGen = $("pill-gen");
    pillGen.textContent = eng.medgemma2_available ? "MedGemma 2: готово" : "MedGemma 2: опціонально";
    pillGen.className = `pill ${eng.medgemma2_available ? "pill-ok" : "pill-muted"}`;

    $("pill-docs").textContent = `${ov.stats.total_docs} док. (${ov.stats.total_chunks} фр.)`;

    $("badge-biomed").textContent = eng.biomed_available ? "Встановлено" : "Не встановлено";
    $("badge-biomed").className = `pill ${eng.biomed_available ? "pill-ok" : "pill-warn"}`;
    $("badge-medgemma2").textContent = eng.medgemma2_available ? "Встановлено" : "Опціонально";
    $("badge-medgemma2").className = `pill ${eng.medgemma2_available ? "pill-ok" : "pill-muted"}`;

    // Hardware diagnostics
    const hw = ov.hardware;
    $("hardware-box").innerHTML = `
      <div class="info-box">
        <div class="muted-small">Система та пам'ять</div>
        <strong>${escapeHtml(hw.os)} (${escapeHtml(hw.arch)}) · ${hw.total_ram_gb} ГБ RAM · ${hw.cpu_cores} ядер</strong>
        <span class="muted-small">${escapeHtml(hw.recommendation_reason)}</span>
      </div>
      <div class="info-box">
        <div class="muted-small">Статус локального AI-рушія</div>
        <strong>${eng.engine_running ? "Активний (100% локально)" : "Не запущено"}</strong>
        <span class="muted-small">${escapeHtml(eng.message)}</span>
      </div>
    `;

    // Scope dropdown options
    const scopeSel = $("filter-scope");
    const prevScope = scopeSel.value;
    scopeSel.innerHTML = `
      <option value="all">Уся локальна бібліотека (${ov.stats.total_docs})</option>
      <option value="__user__">Тільки мої завантажені PDF / файли (${ov.stats.user_docs})</option>
    `;
    ov.packs.forEach((p) => {
      const cnt = ov.stats.installed_packs[p.pack_id] || 0;
      if (cnt > 0) {
        const opt = document.createElement("option");
        opt.value = p.pack_id;
        opt.textContent = `Пресет: ${p.specialty_uk} (${cnt})`;
        scopeSel.appendChild(opt);
      }
    });
    if ([...scopeSel.options].some((o) => o.value === prevScope)) {
      scopeSel.value = prevScope;
    }

    // Presets cards
    const grid = $("presets-grid");
    grid.innerHTML = "";
    ov.packs.forEach((p) => {
      const installedCount = ov.stats.installed_packs[p.pack_id] || 0;
      const licSummary = Object.entries(p.licenses)
        .map(([k, v]) => `${v}× ${k}`)
        .join(" · ");

      const card = document.createElement("article");
      card.className = "preset-card";
      card.innerHTML = `
        <div>
          <div class="model-head">
            <h3>${escapeHtml(p.specialty_uk)}</h3>
            <span class="pill ${installedCount > 0 ? "pill-ok" : "pill-muted"}">
              ${installedCount > 0 ? `Встановлено: ${installedCount}/${p.doc_count}` : `${p.doc_count} протоколів`}
            </span>
          </div>
          <p class="muted-small" style="margin:6px 0 0;">${escapeHtml(p.specialty_en)}</p>
          <p class="muted-small" style="margin:6px 0 0;">Ліцензії: ${escapeHtml(licSummary)}</p>
        </div>
        <div class="preset-actions">
          <button type="button" class="btn btn-primary btn-sm btn-install-pack" data-pack="${escapeHtml(p.pack_id)}">
            ${installedCount >= p.doc_count ? "Оновити / перевірити" : installedCount > 0 ? "Докачати решту" : "Встановити пресет"}
          </button>
          ${installedCount > 0 ? `<button type="button" class="btn btn-danger btn-sm btn-remove-pack" data-pack="${escapeHtml(p.pack_id)}">Видалити пресет</button>` : ""}
        </div>
      `;
      grid.appendChild(card);
    });

    grid.querySelectorAll(".btn-install-pack").forEach((btn) => {
      btn.addEventListener("click", () => handleInstallPack(btn.dataset.pack));
    });
    grid.querySelectorAll(".btn-remove-pack").forEach((btn) => {
      btn.addEventListener("click", () => handleRemovePack(btn.dataset.pack));
    });

    // HAI-DEF onboarding modal on first launch
    const dlg = $("dialog-haidef");
    if (!ov.hai_def_accepted && !dlg.open) {
      dlg.showModal();
    }
  }

  function renderDocuments() {
    const tbody = $("docs-tbody");
    $("docs-count-label").textContent = `Усього: ${state.documents.length}`;
    if (!state.documents.length) {
      tbody.innerHTML = '<tr><td colspan="5" class="muted-small">Поки немає проіндексованих документів. Додайте власний PDF вище або встановіть готовий пресет.</td></tr>';
      return;
    }
    tbody.innerHTML = "";
    state.documents.forEach((doc) => {
      const tr = document.createElement("tr");
      const badge = doc.source_type === "preset"
        ? `Пресет (${escapeHtml(doc.pack_id || "")})`
        : "Особистий файл";
      tr.innerHTML = `
        <td>
          <strong>${escapeHtml(doc.short)}</strong>${doc.year ? ` (${doc.year})` : ""}
          <div class="muted-small">${escapeHtml(doc.title)}</div>
        </td>
        <td><span class="pill ${doc.source_type === "preset" ? "pill-muted" : "pill-accent"}">${badge}</span></td>
        <td class="muted-small">${escapeHtml(doc.license || "—")}</td>
        <td>${doc.n_chunks}</td>
        <td>
          <div class="preset-actions">
            <button type="button" class="btn btn-secondary btn-sm btn-open-doc" data-id="${escapeHtml(doc.doc_id)}">Читати</button>
            <button type="button" class="btn btn-danger btn-sm btn-del-doc" data-id="${escapeHtml(doc.doc_id)}">Видалити</button>
          </div>
        </td>
      `;
      tbody.appendChild(tr);
    });

    tbody.querySelectorAll(".btn-open-doc").forEach((b) => {
      b.addEventListener("click", () => openDocumentReader(b.dataset.id));
    });
    tbody.querySelectorAll(".btn-del-doc").forEach((b) => {
      b.addEventListener("click", () => handleDeleteDoc(b.dataset.id));
    });
  }

  async function refreshAll() {
    if (!invoke) {
      showBanner("Запустіть програму через Tauri (npm run dev / .dmg / .msi) для роботи локального рушія.", "warn");
      return;
    }
    try {
      state.overview = await invoke("get_overview");
      state.documents = await invoke("list_documents");
      renderOverview();
      renderDocuments();
    } catch (err) {
      showBanner(`Помилка ініціалізації: ${err}`, "error");
    }
  }

  async function openDocumentReader(docId) {
    try {
      const detail = await invoke("get_document", { docId });
      $("reader-title").textContent = detail.summary.short;
      $("reader-body").innerHTML = detail.full_html;
      $("dialog-reader").showModal();
    } catch (err) {
      showBanner(`Не вдалося відкрити документ: ${err}`, "error");
    }
  }

  async function handleDeleteDoc(docId) {
    try {
      await invoke("delete_document", { docId });
      await refreshAll();
    } catch (err) {
      showBanner(`Помилка видалення: ${err}`, "error");
    }
  }

  async function handleInstallPack(packId) {
    clearBanner();
    const box = $("pack-progress-box");
    box.hidden = false;
    $("pack-progress-title").textContent = `Завантаження пресету ${packId}…`;
    $("pack-progress-bar").value = 0;
    $("pack-progress-count").textContent = "підготовка…";
    $("pack-progress-detail").textContent = "Завантаження відкритих XML напряму з Europe PMC…";

    try {
      await invoke("install_pack", { packId, skipExisting: true });
      await refreshAll();
      showBanner("Пресет успішно проіндексовано — тепер пошук по ньому працює 100% офлайн!", "ok");
    } catch (err) {
      showBanner(String(err), "error");
    }
  }

  async function handleRemovePack(packId) {
    try {
      await invoke("remove_pack", { packId });
      await refreshAll();
      showBanner("Пресет видалено з локальної бази.", "ok");
    } catch (err) {
      showBanner(`Помилка видалення пресету: ${err}`, "error");
    }
  }

  async function handleImportPaths(paths) {
    if (!paths || !paths.length) return;
    clearBanner();
    const statusBox = $("import-status");
    statusBox.hidden = false;
    statusBox.textContent = `Індексація ${paths.length} файл(ів) локально…`;
    try {
      const results = await invoke("import_local_files", { paths });
      const okCount = results.filter((r) => r.ok).length;
      const lines = results.map((r) => {
        if (r.ok) {
          return `✓ ${r.file_name} — ${r.chunks} фрагментів${r.warning ? ` (Увага: ${r.warning})` : ""}`;
        }
        return `✕ ${r.file_name} — ${r.error}`;
      });
      statusBox.textContent = lines.join("\n");
      await refreshAll();
      if (okCount > 0) {
        showBanner(`Додано документів: ${okCount} із ${results.length}. Пошук по них доступний одразу офлайн.`, "ok");
      }
    } catch (err) {
      statusBox.textContent = `Помилка: ${err}`;
      showBanner(String(err), "error");
    }
  }

  function renderHits(hits) {
    const container = $("search-results");
    if (!hits.length) {
      container.innerHTML = '<div class="empty-state">За запитом нічого не знайдено. Перевірте, чи додані документи або пресети на вкладці «Бібліотека та пресети».</div>';
      return;
    }
    container.innerHTML = "";
    hits.forEach((h, idx) => {
      const card = document.createElement("article");
      card.className = "hit-card";
      const loc = h.page_num ? `Стор. ${h.page_num}` : h.section;
      card.innerHTML = `
        <div class="hit-head">
          <div class="hit-title">#${idx + 1} · ${escapeHtml(h.short)}${h.year ? ` (${h.year})` : ""} — ${escapeHtml(loc)}</div>
          <div class="hit-badges">
            <span class="pill pill-accent">cos ${h.score.toFixed(3)}</span>
            ${h.license ? `<span class="pill pill-muted">${escapeHtml(h.license)}</span>` : ""}
            <button type="button" class="btn btn-secondary btn-sm btn-hit-read" data-id="${escapeHtml(h.doc_id)}">Відкрити документ</button>
          </div>
        </div>
        <p class="hit-text">${escapeHtml(h.text)}</p>
      `;
      container.appendChild(card);
    });
    container.querySelectorAll(".btn-hit-read").forEach((b) => {
      b.addEventListener("click", () => openDocumentReader(b.dataset.id));
    });
  }

  async function runSearch(e) {
    if (e) e.preventDefault();
    clearBanner();
    const query = $("search-input").value.trim();
    if (!query) return;

    $("btn-search").disabled = true;
    $("rag-card").hidden = true;
    $("search-meta").textContent = "Пошук у локальному векторному індексі…";

    try {
      const res = await invoke("search_library", {
        query,
        prefixKey: $("filter-prefix").value,
        mrlDim: Number($("filter-mrl").value),
        topK: 8,
        packFilter: $("filter-scope").value,
      });
      $("search-meta").textContent = `Знайдено ${res.hits.length} фрагментів за ${res.elapsed_ms} мс (100% офлайн).`;
      renderHits(res.hits);
    } catch (err) {
      $("search-meta").textContent = "Помилка пошуку";
      showBanner(String(err), "error");
    } finally {
      $("btn-search").disabled = false;
    }
  }

  async function runRag() {
    clearBanner();
    const query = $("search-input").value.trim();
    if (!query) {
      $("search-input").focus();
      return;
    }

    $("btn-rag").disabled = true;
    $("rag-card").hidden = false;
    $("rag-output").textContent = "MedGemma 2 аналізує знайдені фрагменти локально (зачекайте)…";
    $("rag-meta").textContent = "";

    try {
      const res = await invoke("synthesize_rag", {
        query,
        prefixKey: $("filter-prefix").value,
        mrlDim: Number($("filter-mrl").value),
        topK: 6,
        packFilter: $("filter-scope").value,
        lang: $("filter-lang").value,
      });
      $("rag-output").textContent = res.answer;
      $("rag-meta").textContent = `${(res.elapsed_ms / 1000).toFixed(1)} с · ${res.hits.length} джерел`;
      renderHits(res.hits);
    } catch (err) {
      $("rag-card").hidden = true;
      showBanner(String(err), "error");
    } finally {
      $("btn-rag").disabled = false;
    }
  }

  // Deterministic Pediatric Palliative Nutrition Calculator (zero LLM arithmetic)
  function schofieldBmr(ageYears, sex, weightKg, heightCm) {
    const hM = heightCm / 100.0;
    if (ageYears < 3) {
      return sex === "m"
        ? 0.167 * weightKg + 1517.4 * hM - 617.6
        : 16.252 * weightKg + 1023.2 * hM - 413.5;
    }
    if (ageYears < 10) {
      return sex === "m"
        ? 19.59 * weightKg + 130.3 * hM + 414.9
        : 16.969 * weightKg + 161.8 * hM + 371.2;
    }
    return sex === "m"
      ? 16.25 * weightKg + 137.2 * hM + 515.5
      : 8.365 * weightKg + 465.0 * hM + 200.0;
  }

  function hollidaySegarFluid(weightKg) {
    if (weightKg <= 10) return weightKg * 100;
    if (weightKg <= 20) return 1000 + (weightKg - 10) * 50;
    return 1500 + (weightKg - 20) * 20;
  }

  function runNutritionCalc(e) {
    if (e) e.preventDefault();
    const age = Number($("calc-age").value);
    const sex = $("calc-sex").value;
    const weight = Number($("calc-weight").value);
    const rawHeight = Number($("calc-height").value);
    const tibia = Number($("calc-tibia").value);
    const gmfcs = $("calc-gmfcs").value;
    const toneFactor = Number($("calc-tone").value);
    const density = Number($("calc-density").value);
    const boluses = Number($("calc-boluses").value);

    // Stevenson formula for height from tibial length when contractures prevent standing height
    const usedStevenson = (!rawHeight || rawHeight <= 0) && tibia > 0;
    const height = usedStevenson ? (3.26 * tibia + 30.8) : rawHeight;

    if (!age || !weight || !height) {
      showBanner("Вкажіть вік, масу тіла та зріст (або довжину гомілки за Stevenson).", "warn");
      return;
    }

    const bmr = schofieldBmr(age, sex, weight, height);
    const typicalTee = bmr * (age < 3 ? 1.45 : 1.55);

    // ESPGHAN adjustment for mobility / GMFCS
    const [lowMult, highMult] =
      gmfcs === "non_ambulatory" ? [0.60, 0.70] :
      gmfcs === "wheelchair" ? [0.70, 0.85] : [0.90, 1.10];

    const espghanLow = Math.round(typicalTee * lowMult);
    const espghanHigh = Math.round(typicalTee * highMult);
    const espghanMid = Math.round((espghanLow + espghanHigh) / 2);

    // Krick equation for cerebral palsy
    const activityFactor =
      gmfcs === "non_ambulatory" ? 1.1 :
      gmfcs === "wheelchair" ? 1.2 : 1.3;
    const krickMaintenance = Math.round(bmr * toneFactor * activityFactor);

    // Height-based guideline (kcal/cm)
    const [cmLow, cmHigh] =
      gmfcs === "non_ambulatory" ? [7, 10] :
      gmfcs === "wheelchair" ? [9, 11] : [11, 14];
    const kcalPerCmLow = Math.round(height * cmLow);
    const kcalPerCmHigh = Math.round(height * cmHigh);

    // Protein & fluids
    const proteinLow = (weight * 1.0).toFixed(1);
    const proteinHigh = (weight * 1.5).toFixed(1);
    const fluidMl = Math.round(hollidaySegarFluid(weight));

    // Formula volume based on ESPGHAN midpoint
    const formulaMlDay = Math.round(espghanMid / density);
    const perBolusMl = Math.round(formulaMlDay / Math.max(1, boluses));
    const pumpMlHr = (formulaMlDay / 20).toFixed(1);

    const out = $("calc-results");
    out.hidden = false;
    out.innerHTML = `
      <div class="calc-metric">
        <div class="muted-small">Базовий обмін (Schofield BMR)</div>
        <div class="val">${Math.round(bmr)} ккал/добу</div>
        <div class="muted-small">${usedStevenson ? `Зріст за Stevenson: ${height.toFixed(1)} см (гомілка ${tibia} см)` : `Зріст: ${height.toFixed(1)} см`}</div>
      </div>
      <div class="calc-metric">
        <div class="muted-small">Орієнтир ESPGHAN (${Math.round(lowMult * 100)}–${Math.round(highMult * 100)}% норми)</div>
        <div class="val">${espghanLow}–${espghanHigh} ккал/добу</div>
        <div class="muted-small">Середнє: ${espghanMid} ккал/добу (${(espghanMid / weight).toFixed(1)} ккал/кг)</div>
      </div>
      <div class="calc-metric">
        <div class="muted-small">Формула Krick (підтримання, без доганяючого росту)</div>
        <div class="val">${krickMaintenance} ккал/добу</div>
        <div class="muted-small">BMR × тонус (${toneFactor}) × активність (${activityFactor})</div>
      </div>
      <div class="calc-metric">
        <div class="muted-small">Ростовий орієнтир (${cmLow}–${cmHigh} ккал/см)</div>
        <div class="val">${kcalPerCmLow}–${kcalPerCmHigh} ккал/добу</div>
        <div class="muted-small">Корисний при дефіциті маси тіла</div>
      </div>
      <div class="calc-metric">
        <div class="muted-small">Об'єм суміші (${density} ккал/мл на ${espghanMid} ккал)</div>
        <div class="val">${formulaMlDay} мл/добу</div>
        <div class="muted-small">${boluses} болюсів по ~${perBolusMl} мл · або помпа ~${pumpMlHr} мл/год (20 год)</div>
      </div>
      <div class="calc-metric">
        <div class="muted-small">Білок та базова рідина (Holliday-Segar)</div>
        <div class="val">${proteinLow}–${proteinHigh} г білка · ${fluidMl} мл</div>
        <div class="muted-small">У термінальній фазі рідину обмежують для профілактики набряків і хрипів</div>
      </div>
      <div class="calc-warning">
        <strong>Клінічні запобіжники (ESPGHAN / паліатив):</strong>
        1) При зниженому калоражі (&lt;75% DRI) перевіряйте покриття <strong>заліза, вітаміну D, кальцію та цинку</strong> — за потреби обирайте суміш 0.75 ккал/мл з повним мікронутрієнтним профілем.
        2) У тяжко виснажених дітей стартуйте обережно (ризик <strong>синдрому рефідингу</strong> — контроль фосфору, калію, магнію).
      </div>
    `;
  }

  async function initEvents() {
    setupDialogLightDismiss();
    setupTabs();

    // Open external https:// links in the user's system browser via tauri-plugin-opener
    document.addEventListener("click", (e) => {
      const a = e.target.closest?.('a[href^="http"]');
      if (a && openerPlugin?.openUrl) {
        e.preventDefault();
        openerPlugin.openUrl(a.href).catch(() => {});
      }
    });

    $("haidef-form").addEventListener("submit", async (e) => {
      e.preventDefault();
      if (!$("haidef-check").checked) return;
      try {
        await invoke("accept_hai_def");
        $("dialog-haidef").close();
        await refreshAll();
      } catch (err) {
        showBanner(String(err), "error");
      }
    });

    $("search-form").addEventListener("submit", runSearch);
    $("search-input").addEventListener("keydown", (e) => {
      if (e.isComposing) return;
    });
    $("btn-rag").addEventListener("click", runRag);
    $("calc-form").addEventListener("submit", runNutritionCalc);

    $("btn-start-engine").addEventListener("click", async () => {
      clearBanner();
      $("btn-start-engine").disabled = true;
      try {
        await invoke("start_engine");
        await refreshAll();
      } catch (err) {
        showBanner(String(err), "error");
      } finally {
        $("btn-start-engine").disabled = false;
      }
    });

    document.querySelectorAll(".btn-pull-model").forEach((btn) => {
      btn.addEventListener("click", async () => {
        clearBanner();
        const modelName = btn.dataset.model;
        btn.disabled = true;
        $("model-pull-box").hidden = false;
        $("model-pull-title").textContent = `Завантаження ${modelName}…`;
        $("model-pull-bar").value = 0;
        $("model-pull-pct").textContent = "0%";
        try {
          await invoke("pull_model", { modelName });
          await refreshAll();
          showBanner(`Модель ${modelName} успішно завантажена — можна працювати офлайн!`, "ok");
        } catch (err) {
          showBanner(String(err), "error");
        } finally {
          btn.disabled = false;
        }
      });
    });

    const pickFiles = async () => {
      if (!dialogPlugin?.open) {
        showBanner("Системний вибір файлів доступний у десктопному вікні Tauri.", "warn");
        return;
      }
      const selected = await dialogPlugin.open({
        multiple: true,
        filters: [{ name: "Документи", extensions: ["pdf", "txt", "md"] }],
      });
      if (!selected) return;
      const paths = Array.isArray(selected) ? selected : [selected];
      await handleImportPaths(paths);
    };

    $("btn-pick-files").addEventListener("click", pickFiles);
    $("dropzone").addEventListener("click", pickFiles);
    $("dropzone").addEventListener("keydown", (e) => {
      if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        pickFiles();
      }
    });

    if (listen) {
      await listen("model-pull-progress", ({ payload }) => {
        $("model-pull-box").hidden = false;
        $("model-pull-title").textContent = `Завантаження ${payload.model}`;
        $("model-pull-bar").value = payload.percent;
        $("model-pull-pct").textContent = `${Math.round(payload.percent)}%`;
        $("model-pull-status").textContent = payload.status;
      });

      await listen("pack-install-progress", ({ payload }) => {
        $("pack-progress-box").hidden = false;
        const pct = payload.total > 0 ? Math.round((payload.current / payload.total) * 100) : 0;
        $("pack-progress-bar").value = pct;
        $("pack-progress-count").textContent = `${payload.current} / ${payload.total}`;
        $("pack-progress-detail").textContent = payload.doc_short
          ? `${payload.doc_short}: ${payload.status}`
          : payload.status;
      });

      await listen("pdf-import-progress", ({ payload }) => {
        const statusBox = $("import-status");
        statusBox.hidden = false;
        statusBox.textContent = `[${payload.current}/${payload.total}] ${payload.file_name}: ${payload.status}`;
      });

      await listen("tauri://drag-drop", ({ payload }) => {
        $("dropzone").classList.remove("drag-over");
        if (payload?.paths?.length) {
          handleImportPaths(payload.paths);
        }
      });

      await listen("tauri://drag-enter", () => {
        $("dropzone").classList.add("drag-over");
      });

      await listen("tauri://drag-leave", () => {
        $("dropzone").classList.remove("drag-over");
      });
    }

    runNutritionCalc();
    await refreshAll();
  }

  document.addEventListener("DOMContentLoaded", initEvents);
})();
