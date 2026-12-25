(() => {
  const tauri = window.__TAURI__;
  const invoke = tauri?.core?.invoke;
  const listen = tauri?.event?.listen;
  const dialogPlugin = tauri?.dialog;
  const openerPlugin = tauri?.opener;
  const i18n = window.LikarDeskI18n;

  const state = {
    overview: null,
    documents: [],
    formularies: [],
    pharmSpecialty: "all",
    mode: "combined", // "combined" (default & best) | "search" | "chat"
    obStep: 1,
    selectedSources: new Set(),
    sourcesRestored: false,
    hasCitations: false,
    isPulling: false,
    pullLabelPrefix: "",
    isInstallingPack: false,
  };

  const $ = (id) => document.getElementById(id);

  const SOURCES_KEY = "likardesk.selectedSources";
  const OK_BANNER_MS = 6000;
  let bannerTimer = 0;

  function showBanner(text, kind = "warn") {
    clearTimeout(bannerTimer);
    const el = $("global-banner");
    el.textContent = text;
    el.className = `banner ${kind === "ok" ? "banner-ok" : kind === "error" ? "banner-error" : ""}`;
    el.hidden = false;
    // Success messages are transient; warnings and errors stay until replaced
    if (kind === "ok") bannerTimer = setTimeout(clearBanner, OK_BANNER_MS);
  }

  function clearBanner() {
    clearTimeout(bannerTimer);
    $("global-banner").hidden = true;
  }

  function escapeHtml(s) {
    return String(s ?? "")
      .replaceAll("&", "&amp;")
      .replaceAll("<", "&lt;")
      .replaceAll(">", "&gt;")
      .replaceAll('"', "&quot;");
  }

  function packTitleForLang(p) {
    const lang = i18n.getLang();
    if (lang === "uk") return p.specialty_uk || p.specialty_en;
    return p.specialty_en || p.specialty_uk;
  }

  function packTitleById(packId) {
    const found = state.overview?.packs?.find((p) => p.pack_id === packId);
    return found ? packTitleForLang(found) : packId;
  }

  function switchTab(target) {
    document.querySelectorAll(".tab-btn").forEach((b) => {
      const active = b.dataset.tab === target;
      b.classList.toggle("active", active);
      b.setAttribute("aria-selected", String(active));
    });
    document.querySelectorAll(".tab-panel").forEach((p) => {
      const active = p.id === `panel-${target}`;
      p.hidden = !active;
      p.classList.toggle("active", active);
    });
  }

  function setWorkMode(mode) {
    state.mode = mode;
    const radio = document.querySelector(`input[name="work_mode"][value="${mode}"]`);
    if (radio) radio.checked = true;

    const isChat = mode === "chat";
    $("btn-run-query").textContent = i18n.t(mode === "search" ? "btn_find" : "btn_ask");
    $("mode-desc").textContent = i18n.t(`seg_${{ combined: "answer", search: "quotes", chat: "chat" }[mode]}_desc`);
    $("search-filters-row").hidden = isChat;
    $("citations-card").hidden = isChat || !state.hasCitations;
    $("query-guard-card").hidden = true;
  }

  // Grow the query box with its text, up to the CSS max-height
  function autosizeQuery() {
    const ta = $("search-input");
    ta.style.height = "auto";
    ta.style.height = `${ta.scrollHeight + ta.offsetHeight - ta.clientHeight}px`;
  }

  function setCaseOpen(open) {
    $("case-panel").hidden = !open;
    $("btn-case-toggle").setAttribute("aria-expanded", String(open));
  }

  function setSourcesOpen(open) {
    $("panel-search").classList.toggle("sources-open", open);
    $("btn-sources-summary").setAttribute("aria-expanded", String(open));
  }

  // Move the query box to the top and make room for the answer
  function enterResultsLayout() {
    $("panel-search").classList.add("has-results");
    $("search-input").rows = 1;
    setSourcesOpen(false);
    setCaseOpen(false);
    autosizeQuery();
  }

  function loadSavedSources() {
    try {
      const ids = JSON.parse(localStorage.getItem(SOURCES_KEY) || "[]");
      return Array.isArray(ids) ? ids.filter((id) => typeof id === "string") : [];
    } catch {
      return [];
    }
  }

  function saveSources() {
    try {
      localStorage.setItem(SOURCES_KEY, JSON.stringify([...state.selectedSources]));
    } catch {
      // Storage unavailable: the choice still applies to this session
    }
  }

  function populateLanguageSelectors() {
    for (const selId of ["ui-lang-select", "ob-lang-select"]) {
      const sel = $(selId);
      sel.innerHTML = "";
      i18n.LANGUAGES.forEach((l) => {
        const opt = document.createElement("option");
        opt.value = l.code;
        opt.textContent = l.label;
        sel.appendChild(opt);
      });
      sel.value = i18n.getLang();
    }
  }

  async function applyLanguage(code, persist = true) {
    i18n.setLang(code);
    $("ui-lang-select").value = i18n.getLang();
    $("ob-lang-select").value = i18n.getLang();
    i18n.applyI18nToDom();
    setWorkMode(state.mode);
    renderOverview();
    renderDocuments();
    renderFormulary();
    updateCaseBadge();
    updateWizardStepUi();
    if (persist && invoke) {
      invoke("set_ui_lang", { lang: i18n.getLang() }).catch(() => {});
    }
  }

  function setupDialogLightDismiss() {
    if ("closedBy" in HTMLDialogElement.prototype) return;
    const isOutside = (e, dlg) => {
      const r = dlg.getBoundingClientRect();
      return e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom;
    };
    document.querySelectorAll('dialog[closedby="any"]').forEach((dlg) => {
      let pressedOutside = false;
      dlg.addEventListener("pointerdown", (e) => { pressedOutside = isOutside(e, dlg); });
      dlg.addEventListener("pointerup", (e) => { if (pressedOutside && isOutside(e, dlg)) dlg.close(); });
    });
  }

  function updateWizardStepUi() {
    const step = state.obStep;
    $("ob-step-label").textContent = i18n.t("ob_step_indicator", { step });
    [1, 2, 3].forEach((n) => {
      const sec = $(`ob-step-${n}`);
      sec.hidden = n !== step;
      const pill = $(`ob-pill-${n}`);
      pill.classList.toggle("active", n === step);
      pill.classList.toggle("done", n < step);
      if (n === step) pill.setAttribute("aria-current", "step");
      else pill.removeAttribute("aria-current");
    });

    const ov = state.overview;
    if (ov) {
      $("ob-hw-hint").textContent = `${ov.hardware.os} (${ov.hardware.arch}) · ${ov.hardware.total_ram_gb} GB RAM · ${ov.hardware.cpu_cores} cores`;
      const b1 = $("ob-badge-biomed");
      b1.textContent = ov.engine.biomed_available ? i18n.t("model_installed") : i18n.t("model_not_installed");
      b1.className = `pill ${ov.engine.biomed_available ? "pill-ok" : "pill-warn"}`;

      const b2 = $("ob-badge-gen");
      b2.textContent = ov.engine.active_gen_available ? i18n.t("model_installed") : i18n.t("model_not_installed");
      b2.className = `pill ${ov.engine.active_gen_available ? "pill-ok" : "pill-warn"}`;

      $("ob-s3-embed-warn").hidden = ov.engine.biomed_available;
    }
  }

  function openOnboarding(startStep = 1) {
    state.obStep = startStep;
    if (state.overview?.hai_def_accepted) {
      $("ob-haidef-check").checked = true;
    }
    updateWizardStepUi();
    renderPresetsInto($("ob-presets-grid"), true);
    const dlg = $("dialog-onboarding");
    if (!dlg.open) dlg.showModal();
  }

  function renderMissingModelsBanner() {
    const ov = state.overview;
    const card = $("missing-models-card");
    if (!ov) {
      card.hidden = true;
      return;
    }
    const hasEmbed = ov.engine.biomed_available;
    const hasGen = ov.engine.active_gen_available;

    if (hasEmbed && hasGen) {
      card.hidden = true;
      return;
    }

    card.hidden = false;
    $("missing-models-title").textContent = i18n.t("missing_banner_title");
    if (!hasEmbed && !hasGen) {
      $("missing-models-desc").textContent = i18n.t("missing_banner_both");
      $("btn-banner-switch-search").hidden = true;
    } else if (!hasEmbed) {
      $("missing-models-desc").textContent = i18n.t("missing_banner_embed");
      $("btn-banner-switch-search").hidden = true;
    } else {
      $("missing-models-desc").textContent = i18n.t("missing_banner_gen");
      $("btn-banner-switch-search").hidden = state.mode === "search";
    }
  }

  function renderPresetsInto(gridEl, compact = false) {
    const ov = state.overview;
    if (!ov || !gridEl) return;
    gridEl.innerHTML = "";
    ov.packs.forEach((p) => {
      const installedCount = ov.stats.installed_packs[p.pack_id] || 0;
      const isComplete = p.doc_count > 0 && installedCount >= p.doc_count;
      const isPartial = installedCount > 0 && !isComplete;
      const licSummary = Object.entries(p.licenses).map(([k, v]) => `${v}× ${k}`).join(" · ");
      const badgeText = isComplete
        ? `✓ ${i18n.t("preset_installed_badge", { done: installedCount, total: p.doc_count })}`
        : installedCount > 0
          ? i18n.t("preset_installed_badge", { done: installedCount, total: p.doc_count })
          : i18n.t("preset_count_badge", { total: p.doc_count });
      const badgeClass = isComplete ? "pill-ok" : isPartial ? "pill-warn" : "pill-muted";

      const installLabel = isComplete
        ? i18n.t("btn_update_preset")
        : installedCount > 0
          ? i18n.t("btn_continue_preset")
          : i18n.t("btn_install_preset");
      const btnStyleClass = isComplete ? "btn-secondary" : "btn-primary";
      const disableInstall = !ov.engine.biomed_available || state.isInstallingPack;

      const card = document.createElement("article");
      card.className = "preset-card";
      card.innerHTML = `
        <div>
          <div class="model-head">
            <h3>${escapeHtml(packTitleForLang(p))}</h3>
            <span class="pill ${badgeClass}">${escapeHtml(badgeText)}</span>
          </div>
          ${!compact ? `<p class="muted-small" style="margin:6px 0 0;">${escapeHtml(licSummary)}</p>` : ""}
        </div>
        <div class="preset-actions">
          <button type="button" class="btn ${btnStyleClass} btn-sm btn-install-pack" data-pack="${escapeHtml(p.pack_id)}" ${disableInstall ? "disabled" : ""}>
            ${escapeHtml(installLabel)}
          </button>
          ${!compact && installedCount > 0 ? `<button type="button" class="btn btn-danger btn-sm btn-remove-pack" data-pack="${escapeHtml(p.pack_id)}" ${state.isInstallingPack ? "disabled" : ""}>${escapeHtml(i18n.t("btn_remove_preset"))}</button>` : ""}
        </div>
      `;
      gridEl.appendChild(card);
    });

    gridEl.querySelectorAll(".btn-install-pack").forEach((btn) => {
      btn.addEventListener("click", () => handleInstallPack(btn.dataset.pack));
    });
    gridEl.querySelectorAll(".btn-remove-pack").forEach((btn) => {
      btn.addEventListener("click", () => handleRemovePack(btn.dataset.pack));
    });
  }

  function renderOverview() {
    const ov = state.overview;
    if (!ov) return;

    const eng = ov.engine;
    const pillEng = $("pill-engine");
    pillEng.textContent = eng.engine_running
      ? (eng.engine_mode === "embedded" ? i18n.t("pill_engine_embedded") : i18n.t("pill_engine_local"))
      : i18n.t("pill_engine_stopped");
    pillEng.className = `pill ${eng.engine_running ? "pill-ok" : "pill-warn"}`;

    const pillEmbed = $("pill-embed");
    pillEmbed.textContent = eng.biomed_available ? i18n.t("pill_embed_ready") : i18n.t("pill_embed_missing");
    pillEmbed.className = `pill ${eng.biomed_available ? "pill-ok" : "pill-warn"}`;

    const pillGen = $("pill-gen");
    pillGen.textContent = eng.active_gen_available
      ? `${eng.active_gen_model}: ✓`
      : i18n.t("pill_gen_missing");
    pillGen.className = `pill ${eng.active_gen_available ? "pill-ok" : "pill-warn"}`;

    const ready = eng.engine_running && eng.biomed_available && eng.active_gen_available;
    $("status-summary").textContent = i18n.t(ready ? "status_ready" : "status_attention");
    $("status-summary").className = `status-summary ${ready ? "is-ok" : "is-warn"}`;

    $("pill-docs").textContent = i18n.t("pill_docs", { docs: ov.stats.total_docs, chunks: ov.stats.total_chunks });

    $("badge-biomed").textContent = eng.biomed_available ? i18n.t("model_installed") : i18n.t("model_not_installed");
    $("badge-biomed").className = `pill ${eng.biomed_available ? "pill-ok" : "pill-warn"}`;
    $("btn-pull-biomed").textContent = eng.biomed_available ? i18n.t("btn_update_model") : i18n.t("btn_download_embed");
    $("btn-del-biomed").hidden = !eng.biomed_available;

    $("badge-medgemma2").textContent = eng.active_gen_available
      ? `${eng.active_gen_model} · ${i18n.t("model_installed")}`
      : `${eng.active_gen_model} · ${i18n.t("model_not_installed")}`;
    $("badge-medgemma2").className = `pill ${eng.active_gen_available ? "pill-ok" : "pill-warn"}`;
    $("btn-pull-active-gen").textContent = eng.active_gen_available
      ? `${i18n.t("btn_update_model")} (${eng.active_gen_model})`
      : `${i18n.t("btn_download_gen").split("(")[0].trim()} ${eng.active_gen_model}`;
    $("btn-del-active-gen").hidden = !eng.active_gen_available;

    const genSel = $("gen-model-select");
    if ([...genSel.options].some((o) => o.value === eng.active_gen_model)) {
      genSel.value = eng.active_gen_model;
    } else {
      $("custom-gen-model").value = eng.active_gen_model;
    }

    // Storage folder & free disk space
    $("models-dir-path").textContent = eng.models_dir || "—";
    const diskBadge = $("disk-free-badge");
    diskBadge.textContent = `Free: ${eng.disk_free_gb} GB`;
    diskBadge.className = `pill ${eng.disk_free_gb >= 12 ? "pill-ok" : "pill-warn"}`;
    $("btn-reset-models-dir").hidden = !eng.is_custom_models_dir;
    $("btn-install-engine").hidden = eng.engine_mode !== "missing";
    if (eng.engine_mode === "missing") {
      $("btn-install-engine").textContent = `${i18n.t("btn_install_engine")} (~${eng.engine_download_mb} MB)`;
    }

    const hw = ov.hardware;
    $("hardware-box").innerHTML = `
      <div class="info-box">
        <div class="muted-small">System &amp; RAM</div>
        <strong>${escapeHtml(hw.os)} (${escapeHtml(hw.arch)}) · ${hw.total_ram_gb} GB RAM · ${hw.cpu_cores} cores</strong>
        <span class="muted-small">${escapeHtml(hw.recommendation_reason)}</span>
      </div>
      <div class="info-box">
        <div class="muted-small">Local AI Engine</div>
        <strong>${eng.engine_running ? `Running (${eng.engine_mode})` : eng.engine_mode === "missing" ? "Portable engine auto-install ready" : "Stopped"}</strong>
        <span class="muted-small">${escapeHtml(eng.message)}</span>
      </div>
    `;

    renderInstalledModelsTable();
    renderSourceChips();

    renderMissingModelsBanner();
    renderPresetsInto($("presets-grid"), false);
    if ($("dialog-onboarding").open) {
      updateWizardStepUi();
      renderPresetsInto($("ob-presets-grid"), true);
    }
  }

  function renderInstalledModelsTable() {
    const tbody = $("models-tbody");
    const models = state.overview?.engine?.installed_models || [];
    if (!tbody) return;
    if (!models.length) {
      tbody.innerHTML = `<tr><td colspan="3" class="muted-small">${escapeHtml(i18n.t("model_not_installed"))}</td></tr>`;
      return;
    }
    tbody.innerHTML = "";
    models.forEach((m) => {
      const tr = document.createElement("tr");
      tr.innerHTML = `
        <td><strong>${escapeHtml(m.name)}</strong></td>
        <td>${m.size_gb.toFixed(2)} GB</td>
        <td>
          <div class="preset-actions">
            <button type="button" class="btn btn-secondary btn-sm btn-tbl-update" data-model="${escapeHtml(m.name)}">${escapeHtml(i18n.t("btn_update_model"))}</button>
            <button type="button" class="btn btn-danger btn-sm btn-tbl-del" data-model="${escapeHtml(m.name)}">${escapeHtml(i18n.t("btn_delete_model"))}</button>
          </div>
        </td>
      `;
      tbody.appendChild(tr);
    });
    tbody.querySelectorAll(".btn-tbl-update").forEach((b) => {
      b.addEventListener("click", async () => {
        b.disabled = true;
        await handlePullModel(b.dataset.model);
        b.disabled = false;
      });
    });
    tbody.querySelectorAll(".btn-tbl-del").forEach((b) => {
      b.addEventListener("click", async () => {
        b.disabled = true;
        await handleDeleteModel(b.dataset.model);
        b.disabled = false;
      });
    });
  }

  async function handleDeleteModel(modelName) {
    clearBanner();
    try {
      await invoke("delete_model", { modelName });
      await refreshAll();
      showBanner(`Deleted local model: ${modelName}`, "ok");
    } catch (err) {
      showBanner(String(err), "error");
    }
  }

  function renderSourceChips() {
    const ov = state.overview;
    const bar = $("source-chips");
    if (!ov || !bar) return;

    const available = [];
    ov.packs.forEach((p) => {
      const cnt = ov.stats.installed_packs[p.pack_id] || 0;
      if (cnt > 0) {
        available.push({ id: p.pack_id, label: `${packTitleForLang(p)} (${cnt})`, isPreset: true });
      }
    });
    if (ov.stats.user_docs > 0) {
      available.push({ id: "__user__", label: i18n.t("chip_my_pdfs", { n: ov.stats.user_docs }), isPreset: false });
    }

    // Restore the choice made in a previous session
    if (!state.sourcesRestored) {
      state.sourcesRestored = true;
      loadSavedSources().forEach((id) => state.selectedSources.add(id));
    }

    // Prune stale IDs
    const validIds = new Set(available.map((a) => a.id));
    for (const id of [...state.selectedSources]) {
      if (!validIds.has(id)) state.selectedSources.delete(id);
    }

    // Smart default: select 1 active preset by default (or My PDFs if user only uploaded own files)
    if (state.selectedSources.size === 0 && available.length > 0) {
      const firstPreset = available.find((a) => a.isPreset);
      state.selectedSources.add(firstPreset ? firstPreset.id : available[0].id);
    }

    const chosen = available.filter((a) => state.selectedSources.has(a.id)).map((a) => a.label);
    $("btn-sources-summary").textContent = chosen.length > 1 ? `${chosen[0]} +${chosen.length - 1}` : chosen[0] || i18n.t("empty_docs_row");
    $("btn-sources-summary").title = chosen.join(" · ");
    $("btn-sources-all").hidden = available.length < 2 || chosen.length === available.length;
    $("sources-note").textContent = "";

    bar.innerHTML = "";
    if (!available.length) {
      bar.innerHTML = `<span class="muted-small">${escapeHtml(i18n.t("empty_docs_row"))}</span>`;
      const go = document.createElement("button");
      go.type = "button";
      go.className = "btn btn-secondary btn-sm";
      go.textContent = i18n.t("btn_go_library");
      go.addEventListener("click", () => switchTab("library"));
      bar.appendChild(go);
      return;
    }

    available.forEach((item) => {
      const active = state.selectedSources.has(item.id);
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "source-chip";
      btn.dataset.source = item.id;
      btn.setAttribute("aria-pressed", String(active));
      btn.textContent = `${active ? "✓ " : ""}${item.label}`;
      btn.addEventListener("click", () => {
        if (!state.selectedSources.has(item.id)) {
          state.selectedSources.add(item.id);
        } else if (state.selectedSources.size > 1) {
          state.selectedSources.delete(item.id);
        } else {
          $("sources-note").textContent = i18n.t("sources_min");
          return;
        }
        saveSources();
        renderSourceChips();
        // Chips are rebuilt on render: keep keyboard focus on the same one
        bar.querySelector(`[data-source="${CSS.escape(item.id)}"]`)?.focus();
      });
      bar.appendChild(btn);
    });
  }

  function updateCaseBadge() {
    const txt = ($("case-textarea")?.value || "").trim();
    const badge = $("case-badge");
    if (!badge) return;
    $("btn-case-toggle").textContent = `${txt ? "✓" : "+"} ${i18n.t("btn_case")}`;
    $("btn-case-toggle").classList.toggle("is-attached", Boolean(txt));
    if (!txt) {
      badge.textContent = i18n.t("case_empty_badge");
      badge.className = "pill pill-muted";
    } else {
      badge.textContent = i18n.t("case_attached_badge", { n: txt.length });
      badge.className = "pill pill-accent";
    }
  }

  function scrubCasePii() {
    const ta = $("case-textarea");
    if (!ta || !ta.value.trim()) return;
    let s = ta.value;
    // Mask emails, phone numbers, and 8+ digit IDs/record numbers locally in RAM
    s = s.replace(/[A-Z0-9._%+-]+@[A-Z0-9.-]+\.[A-Z]{2,}/gi, "[EMAIL]");
    s = s.replace(/(?:\+?\d[\d\s\-().]{7,}\d)/g, "[PHONE/ID]");
    s = s.replace(/\b\d{8,}\b/g, "[ID]");
    ta.value = s;
    updateCaseBadge();
  }

  function renderDocuments() {
    const tbody = $("docs-tbody");
    $("docs-count-label").textContent = `${state.documents.length}`;
    if (!state.documents.length) {
      tbody.innerHTML = `<tr><td colspan="5" class="muted-small">${escapeHtml(i18n.t("empty_docs_row"))}</td></tr>`;
      return;
    }
    tbody.innerHTML = "";
    state.documents.forEach((doc) => {
      const tr = document.createElement("tr");
      const badge = doc.source_type === "preset"
        ? escapeHtml(doc.pack_id || "preset")
        : escapeHtml(i18n.t("badge_user_file"));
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
            <button type="button" class="btn btn-secondary btn-sm btn-open-doc" data-id="${escapeHtml(doc.doc_id)}">${escapeHtml(i18n.t("btn_read"))}</button>
            <button type="button" class="btn btn-danger btn-sm btn-del-doc" data-id="${escapeHtml(doc.doc_id)}">${escapeHtml(i18n.t("btn_delete"))}</button>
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

  async function refreshAll(checkOnboarding = false) {
    if (!invoke) return;
    try {
      state.overview = await invoke("get_overview");
      state.documents = await invoke("list_documents");
      if (!state.formularies.length) {
        state.formularies = await invoke("list_formularies").catch(() => []);
      }
      if (checkOnboarding) {
        const savedLang = state.overview.ui_lang;
        const initialLang = savedLang || i18n.detectSystemLang(state.overview.system_langs);
        i18n.setLang(initialLang);
        populateLanguageSelectors();
        i18n.applyI18nToDom();
        setWorkMode(state.mode);
      }
      renderOverview();
      renderDocuments();
      renderFormulary();

      if (checkOnboarding && (!state.overview.hai_def_accepted || !state.overview.onboarding_completed)) {
        openOnboarding(state.overview.hai_def_accepted ? 2 : 1);
      }
    } catch (err) {
      showBanner(`Initialization error: ${err}`, "error");
    }
  }

  async function openDocumentReader(docId) {
    try {
      const detail = await invoke("get_document", { docId });
      $("reader-title").textContent = detail.summary.short;
      $("reader-body").innerHTML = detail.full_html;
      $("dialog-reader").showModal();
    } catch (err) {
      showBanner(String(err), "error");
    }
  }

  async function handleDeleteDoc(docId) {
    try {
      await invoke("delete_document", { docId });
      await refreshAll();
    } catch (err) {
      showBanner(String(err), "error");
    }
  }

  function setPullButtonsDisabled(disabled) {
    document
      .querySelectorAll(".ob-pull-btn, #ob-pull-both, .btn-pull-model, #btn-pull-active-gen, .btn-tbl-update, .btn-tbl-del, #btn-del-biomed, #btn-del-active-gen")
      .forEach((b) => { b.disabled = disabled; });
  }

  async function handlePullModel(modelName, labelPrefix = "") {
    if (state.isPulling) return false;
    state.isPulling = true;
    state.pullLabelPrefix = labelPrefix;
    setPullButtonsDisabled(true);
    clearBanner();
    try {
      if (!state.overview?.hai_def_accepted) {
        await invoke("accept_hai_def");
      }
      const titleText = labelPrefix ? `${labelPrefix} ${modelName}` : modelName;
      for (const [box, title, bar, pctEl, stEl] of [
        ["model-pull-box", "model-pull-title", "model-pull-bar", "model-pull-pct", "model-pull-status"],
        ["ob-pull-box", "ob-pull-title", "ob-pull-bar", "ob-pull-pct", "ob-pull-status"],
      ]) {
        $(box).hidden = false;
        $(title).textContent = titleText;
        $(bar).value = 0;
        $(pctEl).textContent = "0%";
        $(stEl).textContent = "Connecting…";
      }

      await invoke("pull_model", { modelName });
      state.isPulling = false;
      state.pullLabelPrefix = "";
      await refreshAll();
      showBanner(`${modelName}: ${i18n.t("model_installed")}`, "ok");
      return true;
    } catch (err) {
      showBanner(String(err), "error");
      return false;
    } finally {
      state.isPulling = false;
      state.pullLabelPrefix = "";
      setPullButtonsDisabled(false);
    }
  }

  function setPackButtonsDisabled(disabled) {
    const hasEmbed = Boolean(state.overview?.engine?.biomed_available);
    document.querySelectorAll(".btn-install-pack").forEach((b) => {
      b.disabled = disabled || !hasEmbed;
    });
    document.querySelectorAll(".btn-remove-pack").forEach((b) => {
      b.disabled = disabled;
    });
  }

  async function handleInstallPack(packId) {
    if (state.isInstallingPack) return;
    state.isInstallingPack = true;
    setPackButtonsDisabled(true);
    clearBanner();

    const title = packTitleById(packId);
    for (const [box, titleEl, bar, cnt, det] of [
      ["pack-progress-box", "pack-progress-title", "pack-progress-bar", "pack-progress-count", "pack-progress-detail"],
      ["ob-pack-progress", "ob-pack-title", "ob-pack-bar", "ob-pack-count", "ob-pack-detail"],
    ]) {
      $(box).hidden = false;
      $(titleEl).textContent = title;
      $(bar).value = 0;
      $(cnt).textContent = "0 / …";
      $(det).textContent = "Starting…";
    }

    try {
      const res = await invoke("install_pack", { packId, skipExisting: true });
      state.isInstallingPack = false;
      await refreshAll();
      if (res && res.failed === 0) {
        const totalDone = (res.installed_now || 0) + (res.already_present || 0);
        showBanner(`${title}: ready offline (${totalDone} docs)!`, "ok");
      } else if (res && res.failed > 0) {
        const reason = res.errors?.[0] ? ` (${res.errors[0]})` : "";
        showBanner(`${title}: ${res.failed} skipped${reason}`, "warn");
      } else {
        showBanner(`${title}: ready offline!`, "ok");
      }
    } catch (err) {
      showBanner(String(err), "error");
    } finally {
      state.isInstallingPack = false;
      setPackButtonsDisabled(false);
    }
  }

  async function handleRemovePack(packId) {
    try {
      await invoke("remove_pack", { packId });
      await refreshAll();
    } catch (err) {
      showBanner(String(err), "error");
    }
  }

  async function handleImportPaths(paths) {
    if (!paths || !paths.length) return;
    if (!state.overview?.engine?.biomed_available) {
      showBanner(i18n.t("guard_missing_search"), "warn");
      switchTab("system");
      return;
    }
    clearBanner();
    const statusBox = $("import-status");
    statusBox.hidden = false;
    statusBox.textContent = `Indexing ${paths.length} file(s) locally…`;
    try {
      const results = await invoke("import_local_files", { paths });
      const okCount = results.filter((r) => r.ok).length;
      statusBox.textContent = results
        .map((r) => r.ok
          ? `✓ ${r.file_name} (${r.chunks} chunks)${r.warning ? ` — ${r.warning}` : ""}`
          : `✕ ${r.file_name} — ${r.error}`)
        .join("\n");
      await refreshAll();
      if (okCount > 0) showBanner(`Indexed ${okCount}/${results.length} file(s) locally.`, "ok");
    } catch (err) {
      statusBox.textContent = String(err);
      showBanner(String(err), "error");
    }
  }

  function showQueryGuard(title, desc, buttons) {
    const card = $("query-guard-card");
    $("query-guard-title").textContent = title;
    $("query-guard-desc").textContent = desc;
    const actions = $("query-guard-actions");
    actions.innerHTML = "";
    buttons.forEach(({ label, primary, onClick }) => {
      const b = document.createElement("button");
      b.type = "button";
      b.className = `btn btn-sm ${primary ? "btn-primary" : "btn-secondary"}`;
      b.textContent = label;
      b.addEventListener("click", onClick);
      actions.appendChild(b);
    });
    card.hidden = false;
  }

  function renderHits(hits) {
    const container = $("search-results");
    if (!hits.length) {
      container.innerHTML = `<div class="empty-state">${escapeHtml(i18n.t("guard_no_docs"))}</div>`;
      return;
    }
    container.innerHTML = "";
    hits.forEach((h, idx) => {
      const card = document.createElement("article");
      card.className = "hit-card";
      const loc = h.page_num ? `p. ${h.page_num}` : h.section;
      card.innerHTML = `
        <div class="hit-head">
          <div class="hit-title">#${idx + 1} · ${escapeHtml(h.short)}${h.year ? ` (${h.year})` : ""} — ${escapeHtml(loc)}</div>
          <div class="hit-badges">
            <span class="pill pill-accent">cos ${h.score.toFixed(3)}</span>
            ${h.license ? `<span class="pill pill-muted">${escapeHtml(h.license)}</span>` : ""}
            <button type="button" class="btn btn-secondary btn-sm btn-hit-read" data-id="${escapeHtml(h.doc_id)}">${escapeHtml(i18n.t("btn_open_doc"))}</button>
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

  async function handleSubmitQuery(e) {
    if (e) e.preventDefault();
    clearBanner();
    $("query-guard-card").hidden = true;

    const query = $("search-input").value.trim();
    if (!query) {
      $("ask-error").textContent = i18n.t("ask_empty");
      $("search-input").focus();
      return;
    }

    // Refresh model availability before running
    const ov = state.overview;
    const hasEmbed = Boolean(ov?.engine?.biomed_available);
    const hasGen = Boolean(ov?.engine?.active_gen_available);
    const hasDocs = (ov?.stats?.total_docs || 0) > 0;

    // 1. Explicit guard when user tries to query without downloaded models!
    if (state.mode === "combined" && (!hasEmbed || !hasGen)) {
      const btns = [
        { label: i18n.t("btn_go_models"), primary: true, onClick: () => switchTab("system") },
      ];
      if (hasEmbed && !hasGen) {
        btns.push({ label: i18n.t("btn_switch_search"), primary: false, onClick: () => setWorkMode("search") });
      }
      showQueryGuard(i18n.t("guard_missing_title"), i18n.t("guard_missing_combined"), btns);
      return;
    }

    if (state.mode === "search" && !hasEmbed) {
      showQueryGuard(i18n.t("guard_missing_title"), i18n.t("guard_missing_search"), [
        { label: i18n.t("btn_go_models"), primary: true, onClick: () => switchTab("system") },
      ]);
      return;
    }

    if (state.mode === "chat" && !hasGen) {
      showQueryGuard(i18n.t("guard_missing_title"), i18n.t("guard_missing_chat"), [
        { label: i18n.t("btn_go_models"), primary: true, onClick: () => switchTab("system") },
      ]);
      return;
    }

    // 2. Friendly guard when library is empty in Search / Combined mode
    if ((state.mode === "combined" || state.mode === "search") && !hasDocs) {
      showQueryGuard(i18n.t("tab_library"), i18n.t("guard_no_docs"), [
        { label: i18n.t("btn_go_library"), primary: true, onClick: () => switchTab("library") },
      ]);
      return;
    }

    const btn = $("btn-run-query");
    btn.disabled = true;
    enterResultsLayout();

    const selectedSources = state.selectedSources.size > 0
      ? [...state.selectedSources]
      : ["all"];
    const caseContextRaw = ($("case-textarea")?.value || "").trim();
    const caseContext = caseContextRaw.length > 0 ? caseContextRaw : null;

    // Never leave the previous query's citations under a new one
    state.hasCitations = state.mode !== "chat";
    $("citations-card").hidden = !state.hasCitations;
    $("search-results").innerHTML = "";
    $("search-meta").textContent = i18n.t("searching_msg");

    try {
      if (state.mode === "search") {
        $("rag-card").hidden = true;
        const res = await invoke("search_library", {
          query,
          prefixKey: $("filter-prefix").value,
          mrlDim: Number($("filter-mrl").value),
          topK: 8,
          selectedSources,
          caseContext,
        });
        $("search-meta").textContent = i18n.t("found_meta", { n: res.hits.length, ms: res.elapsed_ms });
        renderHits(res.hits);
      } else if (state.mode === "combined") {
        $("rag-card").hidden = false;
        $("rag-card-title").textContent = i18n.t("answer_title_combined");
        $("rag-output").textContent = i18n.t("synthesizing_msg");
        $("rag-meta").textContent = "";
        const res = await invoke("synthesize_rag", {
          query,
          prefixKey: $("filter-prefix").value,
          mrlDim: Number($("filter-mrl").value),
          topK: 6,
          selectedSources,
          caseContext,
          lang: i18n.getLang(),
        });
        $("rag-output").textContent = res.answer;
        $("rag-meta").textContent = `${(res.elapsed_ms / 1000).toFixed(1)} s · ${res.hits.length} sources${caseContext ? " + case (RAM)" : ""}`;
        $("search-meta").textContent = i18n.t("found_meta", { n: res.hits.length, ms: res.elapsed_ms });
        renderHits(res.hits);
      } else {
        $("rag-card").hidden = false;
        $("rag-card-title").textContent = i18n.t("answer_title_chat");
        $("rag-output").textContent = i18n.t("synthesizing_msg");
        $("rag-meta").textContent = "";
        const res = await invoke("chat_direct", {
          query,
          caseContext,
          lang: i18n.getLang(),
        });
        $("rag-output").textContent = res.answer;
        $("rag-meta").textContent = `${(res.elapsed_ms / 1000).toFixed(1)} s · MedGemma 2${caseContext ? " + case (RAM)" : ""}`;
      }
    } catch (err) {
      state.hasCitations = false;
      $("citations-card").hidden = true;
      $("rag-card").hidden = true;
      showBanner(String(err), "error");
    } finally {
      btn.disabled = false;
    }
  }

  function fmtDose(n) {
    if (n < 1) return Number(n.toFixed(2)).toString();
    if (n < 10) return Number(n.toFixed(1)).toString();
    return Math.round(n * 10) / 10 % 1 === 0 ? String(Math.round(n)) : n.toFixed(1);
  }

  function updateBreakthroughHelper() {
    const daily = Number($("bt-daily-mg")?.value || 0);
    if (!daily || daily <= 0) return;
    const low = fmtDose(daily / 10);
    const high = fmtDose(daily / 6);
    $("bt-result-val").textContent = `${low} – ${high} mg`;
    $("bt-summary-pill").textContent = `${daily} mg/24h → ${low}–${high} mg`;
  }

  function renderFormulary() {
    const grid = $("pharm-cards-grid");
    const chipsBar = $("pharm-specialty-chips");
    if (!grid || !chipsBar) return;

    const weight = Math.max(0.5, Number($("pharm-weight")?.value || 16));
    const height = Number($("pharm-height")?.value || 0);
    const bsa = height > 0 ? Math.sqrt((weight * height) / 3600) : null;
    $("pharm-bsa-out").textContent = bsa ? `${bsa.toFixed(2)} m²` : "—";

    const isUk = i18n.getLang() === "uk";

    // Render specialty filter chips
    chipsBar.innerHTML = "";
    const allChip = document.createElement("button");
    allChip.type = "button";
    allChip.className = "source-chip";
    allChip.setAttribute("aria-pressed", String(state.pharmSpecialty === "all"));
    allChip.textContent = state.pharmSpecialty === "all" ? "✓ All" : "All";
    allChip.addEventListener("click", () => {
      state.pharmSpecialty = "all";
      renderFormulary();
    });
    chipsBar.appendChild(allChip);

    state.formularies.forEach((f) => {
      const active = state.pharmSpecialty === f.formulary_id;
      const label = isUk ? (f.specialty_uk || f.specialty_en) : (f.specialty_en || f.specialty_uk);
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "source-chip";
      btn.setAttribute("aria-pressed", String(active));
      btn.textContent = `${active ? "✓ " : ""}${label} (${(f.drugs || []).length})`;
      btn.addEventListener("click", () => {
        state.pharmSpecialty = f.formulary_id;
        renderFormulary();
      });
      chipsBar.appendChild(btn);
    });

    // Collect & filter drugs
    const q = ($("pharm-search")?.value || "").trim().toLowerCase();
    const matching = [];
    state.formularies.forEach((f) => {
      if (state.pharmSpecialty !== "all" && f.formulary_id !== state.pharmSpecialty) return;
      const specLabel = isUk ? (f.specialty_uk || f.specialty_en) : (f.specialty_en || f.specialty_uk);
      (f.drugs || []).forEach((d) => {
        const hay = [
          d.inn, d.name_uk, d.drug_class, d.mechanism,
          ...(d.indications || []), ...(d.routes || []), d.source, specLabel,
        ].join(" ").toLowerCase();
        if (!q || hay.includes(q)) {
          matching.push({ drug: d, specLabel, links: f.official_links || [] });
        }
      });
    });

    grid.innerHTML = "";
    if (!matching.length) {
      grid.innerHTML = '<div class="empty-state">No matching drugs found in loaded formularies. Try another INN or symptom, or upload your own formulary PDF in Library.</div>';
      return;
    }

    matching.forEach(({ drug, specLabel }) => {
      const card = document.createElement("article");
      card.className = "drug-card";

      const regimesHtml = (drug.regimens || []).map((r) => {
        let calcLine = "";
        let formulaLine = "";
        let capped = false;

        if (r.basis === "per_m2_dose") {
          if (bsa) {
            let lo = bsa * r.min;
            let hi = bsa * r.max;
            if (r.max_single && hi > r.max_single) { hi = r.max_single; capped = true; }
            if (r.max_single && lo > r.max_single) { lo = r.max_single; capped = true; }
            calcLine = lo === hi ? `${fmtDose(lo)} ${r.unit}` : `${fmtDose(lo)} – ${fmtDose(hi)} ${r.unit}`;
            formulaLine = `${bsa.toFixed(2)} m² × ${r.min}${r.min !== r.max ? `–${r.max}` : ""} ${r.unit}/m²`;
          } else {
            calcLine = `${r.min}–${r.max} ${r.unit}/m² (enter height for BSA)`;
          }
        } else {
          let lo = weight * r.min;
          let hi = weight * r.max;
          const cap = r.basis === "per_kg_day" ? (r.max_daily_abs || r.max_single) : r.max_single;
          if (cap && hi > cap) { hi = cap; capped = true; }
          if (cap && lo > cap) { lo = cap; capped = true; }
          calcLine = lo === hi ? `${fmtDose(lo)} ${r.unit}` : `${fmtDose(lo)} – ${fmtDose(hi)} ${r.unit}`;
          const unitPerKg = r.basis === "per_kg_hour" ? `${r.unit.replace("/h", "")}/kg/h`
            : r.basis === "per_kg_day" ? `${r.unit.replace("/day", "")}/kg/day`
            : `${r.unit}/kg`;
          formulaLine = `${weight} kg × ${r.min}${r.min !== r.max ? `–${r.max}` : ""} ${unitPerKg}`;
        }

        const capBadge = capped
          ? `<span class="pill pill-warn">CAPPED AT MAX (${r.max_single || r.max_daily_abs} ${r.unit})</span>`
          : (r.max_single ? `<span class="muted-small">Max single: ${r.max_single} ${r.unit}</span>` : "");

        return `
          <div class="drug-regimen">
            <div class="hit-head" style="margin-bottom:2px;">
              <strong>${escapeHtml(r.label)}</strong>
              ${capBadge}
            </div>
            <div class="drug-calc-val">${escapeHtml(calcLine)}</div>
            <div class="muted-small">${escapeHtml(formulaLine)} · ${escapeHtml(r.interval)}</div>
            ${r.note ? `<div class="muted-small" style="margin-top:4px;">${escapeHtml(r.note)}</div>` : ""}
          </div>
        `;
      }).join("");

      const warnHtml = (drug.warnings || [])
        .map((w) => `<li>${escapeHtml(w)}</li>`)
        .join("");

      const routesHtml = (drug.routes || [])
        .map((rt) => `<span class="pill pill-muted">${escapeHtml(rt)}</span>`)
        .join("");

      card.innerHTML = `
        <div class="drug-head">
          <div>
            <h3>${escapeHtml(drug.inn)}${drug.name_uk ? ` <span class="muted-small">(${escapeHtml(drug.name_uk)})</span>` : ""}</h3>
            <div class="muted-small">${escapeHtml(drug.drug_class)}</div>
          </div>
          <span class="pill pill-accent">${escapeHtml(specLabel)}</span>
        </div>
        <div class="hit-badges">${routesHtml}</div>
        <div class="muted-small"><strong>Action:</strong> ${escapeHtml(drug.mechanism)}</div>
        <div class="muted-small"><strong>Indications:</strong> ${escapeHtml((drug.indications || []).join(" · "))}</div>
        ${regimesHtml}
        ${warnHtml ? `<ul class="drug-warnings">${warnHtml}</ul>` : ""}
        <div class="drug-footer">
          <span class="muted-small">Source: ${escapeHtml(drug.source)}</span>
          <button type="button" class="btn btn-secondary btn-sm btn-drug-search" data-drug="${escapeHtml(drug.inn)}">${escapeHtml(i18n.t("btn_search_drug_in_lib"))}</button>
        </div>
      `;
      grid.appendChild(card);
    });

    grid.querySelectorAll(".btn-drug-search").forEach((b) => {
      b.addEventListener("click", () => {
        $("search-input").value = `${b.dataset.drug} dosing indications warnings`;
        switchTab("search");
        autosizeQuery();
        $("search-input").focus();
      });
    });
  }

  // Deterministic Pediatric Palliative Nutrition Calculator
  function schofieldBmr(ageYears, sex, weightKg, heightCm) {
    const hM = heightCm / 100.0;
    if (ageYears < 3) {
      return sex === "m" ? 0.167 * weightKg + 1517.4 * hM - 617.6 : 16.252 * weightKg + 1023.2 * hM - 413.5;
    }
    if (ageYears < 10) {
      return sex === "m" ? 19.59 * weightKg + 130.3 * hM + 414.9 : 16.969 * weightKg + 161.8 * hM + 371.2;
    }
    return sex === "m" ? 16.25 * weightKg + 137.2 * hM + 515.5 : 8.365 * weightKg + 465.0 * hM + 200.0;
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

    const usedStevenson = (!rawHeight || rawHeight <= 0) && tibia > 0;
    const height = usedStevenson ? (3.26 * tibia + 30.8) : rawHeight;
    if (!age || !weight || !height) return;

    const bmr = schofieldBmr(age, sex, weight, height);
    const typicalTee = bmr * (age < 3 ? 1.45 : 1.55);
    const [lowMult, highMult] = gmfcs === "non_ambulatory" ? [0.60, 0.70] : gmfcs === "wheelchair" ? [0.70, 0.85] : [0.90, 1.10];
    const espghanLow = Math.round(typicalTee * lowMult);
    const espghanHigh = Math.round(typicalTee * highMult);
    const espghanMid = Math.round((espghanLow + espghanHigh) / 2);

    const activityFactor = gmfcs === "non_ambulatory" ? 1.1 : gmfcs === "wheelchair" ? 1.2 : 1.3;
    const krickMaintenance = Math.round(bmr * toneFactor * activityFactor);

    const [cmLow, cmHigh] = gmfcs === "non_ambulatory" ? [7, 10] : gmfcs === "wheelchair" ? [9, 11] : [11, 14];
    const kcalPerCmLow = Math.round(height * cmLow);
    const kcalPerCmHigh = Math.round(height * cmHigh);

    const proteinLow = (weight * 1.0).toFixed(1);
    const proteinHigh = (weight * 1.5).toFixed(1);
    const fluidMl = Math.round(hollidaySegarFluid(weight));
    const formulaMlDay = Math.round(espghanMid / density);
    const perBolusMl = Math.round(formulaMlDay / Math.max(1, boluses));
    const pumpMlHr = (formulaMlDay / 20).toFixed(1);

    const out = $("calc-results");
    out.hidden = false;
    out.innerHTML = `
      <div class="calc-metric">
        <div class="muted-small">Schofield BMR</div>
        <div class="val">${Math.round(bmr)} kcal/day</div>
        <div class="muted-small">${usedStevenson ? `Stevenson height: ${height.toFixed(1)} cm (tibia ${tibia} cm)` : `Height: ${height.toFixed(1)} cm`}</div>
      </div>
      <div class="calc-metric">
        <div class="muted-small">ESPGHAN (${Math.round(lowMult * 100)}–${Math.round(highMult * 100)}% DRI)</div>
        <div class="val">${espghanLow}–${espghanHigh} kcal/day</div>
        <div class="muted-small">Midpoint: ${espghanMid} kcal/day (${(espghanMid / weight).toFixed(1)} kcal/kg)</div>
      </div>
      <div class="calc-metric">
        <div class="muted-small">Krick Equation (maintenance)</div>
        <div class="val">${krickMaintenance} kcal/day</div>
        <div class="muted-small">BMR × tone (${toneFactor}) × activity (${activityFactor})</div>
      </div>
      <div class="calc-metric">
        <div class="muted-small">Height-based (${cmLow}–${cmHigh} kcal/cm)</div>
        <div class="val">${kcalPerCmLow}–${kcalPerCmHigh} kcal/day</div>
        <div class="muted-small">Useful when weight is severely depleted</div>
      </div>
      <div class="calc-metric">
        <div class="muted-small">Formula Volume (${density} kcal/mL)</div>
        <div class="val">${formulaMlDay} mL/day</div>
        <div class="muted-small">${boluses} boluses × ~${perBolusMl} mL · or pump ~${pumpMlHr} mL/h (20 h)</div>
      </div>
      <div class="calc-metric">
        <div class="muted-small">Protein &amp; Maintenance Fluid (Holliday-Segar)</div>
        <div class="val">${proteinLow}–${proteinHigh} g · ${fluidMl} mL</div>
        <div class="muted-small">Reduce fluid near end of life to avoid edema/secretions</div>
      </div>
      <div class="calc-warning">
        <strong>Clinical Safeguards (ESPGHAN / Palliative):</strong>
        1) When calories are reduced (&lt;75% DRI), verify <strong>iron, vitamin D, calcium, and zinc</strong> intake (consider 0.75 kcal/mL micronutrient-complete formulas).
        2) In severely malnourished children, start slowly and monitor electrolytes for <strong>refeeding syndrome</strong> (P, K, Mg).
      </div>
    `;
  }

  async function initEvents() {
    setupDialogLightDismiss();
    populateLanguageSelectors();
    i18n.applyI18nToDom();

    // Open external https:// links via system browser
    document.addEventListener("click", (e) => {
      const a = e.target.closest?.('a[href^="http"]');
      if (a && openerPlugin?.openUrl) {
        e.preventDefault();
        openerPlugin.openUrl(a.href).catch(() => {});
      }
    });

    // Language switchers
    $("ui-lang-select").addEventListener("change", (e) => applyLanguage(e.target.value, true));
    $("ob-lang-select").addEventListener("change", (e) => applyLanguage(e.target.value, true));

    // Tabs
    document.querySelectorAll(".tab-btn").forEach((btn) => {
      btn.addEventListener("click", () => switchTab(btn.dataset.tab));
    });

    // Mode radios
    document.querySelectorAll('input[name="work_mode"]').forEach((radio) => {
      radio.addEventListener("change", () => {
        if (radio.checked) {
          setWorkMode(radio.value);
          renderMissingModelsBanner();
        }
      });
    });

    // Missing-models main banner buttons
    $("btn-banner-go-models").addEventListener("click", () => switchTab("system"));
    $("btn-banner-switch-search").addEventListener("click", () => {
      setWorkMode("search");
      renderMissingModelsBanner();
    });
    $("btn-reopen-wizard").addEventListener("click", () => openOnboarding(1));

    // 3-Step Onboarding Wizard controls
    $("ob-next-1").addEventListener("click", async () => {
      const chk = $("ob-haidef-check");
      if (!chk.checked) {
        chk.focus();
        chk.reportValidity();
        return;
      }
      if (invoke) await invoke("accept_hai_def");
      state.obStep = 2;
      updateWizardStepUi();
      $("ob-s2-heading").focus();
    });

    $("ob-back-2").addEventListener("click", () => {
      state.obStep = 1;
      updateWizardStepUi();
      $("ob-main-title").focus();
    });

    $("ob-skip-2").addEventListener("click", () => {
      state.obStep = 3;
      updateWizardStepUi();
      renderPresetsInto($("ob-presets-grid"), true);
      $("ob-s3-heading").focus();
    });

    $("ob-next-2").addEventListener("click", () => {
      state.obStep = 3;
      updateWizardStepUi();
      renderPresetsInto($("ob-presets-grid"), true);
      $("ob-s3-heading").focus();
    });

    $("ob-back-3").addEventListener("click", () => {
      state.obStep = 2;
      updateWizardStepUi();
      $("ob-s2-heading").focus();
    });

    $("ob-finish").addEventListener("click", async () => {
      if (invoke) await invoke("complete_onboarding");
      $("dialog-onboarding").close();
      await refreshAll();
      $("search-input").focus();
    });

    document.querySelectorAll(".ob-pull-btn, .btn-pull-model").forEach((btn) => {
      btn.addEventListener("click", async () => {
        await handlePullModel(btn.dataset.model);
      });
    });

    $("ob-pull-both").addEventListener("click", async () => {
      if (state.isPulling) return;
      const ok1 = await handlePullModel("embeddinggemma-biomed", "[1/2]");
      if (ok1) await handlePullModel("medgemma2", "[2/2]");
    });

    // Main query & calc forms
    $("search-form").addEventListener("submit", handleSubmitQuery);
    $("search-input").addEventListener("input", () => {
      $("ask-error").textContent = "";
      autosizeQuery();
    });
    // Enter sends, Shift+Enter adds a line. keyCode 229: WebKit reports the Enter
    // that confirms an IME candidate (ja/zh/ko) after isComposing is already false.
    $("search-input").addEventListener("keydown", (e) => {
      if (e.key !== "Enter" || e.shiftKey || e.isComposing || e.keyCode === 229) return;
      e.preventDefault();
      if (!$("btn-run-query").disabled) $("search-form").requestSubmit();
    });
    $("btn-case-toggle").addEventListener("click", () => {
      const open = $("case-panel").hidden;
      setCaseOpen(open);
      if (open) $("case-textarea").focus();
    });
    $("btn-sources-summary").addEventListener("click", () => {
      setSourcesOpen(!$("panel-search").classList.contains("sources-open"));
    });

    // Status popover: close on outside click or Escape
    const statusMenu = $("status-menu");
    document.addEventListener("click", (e) => {
      if (!statusMenu.contains(e.target)) statusMenu.open = false;
    });
    statusMenu.addEventListener("keydown", (e) => {
      if (e.key !== "Escape" || !statusMenu.open) return;
      statusMenu.open = false;
      $("status-summary").focus();
    });
    $("calc-form").addEventListener("submit", runNutritionCalc);

    // Select all knowledge sources button
    $("btn-sources-all").addEventListener("click", () => {
      const ov = state.overview;
      if (!ov) return;
      state.selectedSources.clear();
      ov.packs.forEach((p) => {
        if ((ov.stats.installed_packs[p.pack_id] || 0) > 0) state.selectedSources.add(p.pack_id);
      });
      if (ov.stats.user_docs > 0) state.selectedSources.add("__user__");
      saveSources();
      renderSourceChips();
    });

    // Ephemeral Clinical Case Context (RAM only)
    $("case-textarea").addEventListener("input", updateCaseBadge);
    $("btn-case-scrub").addEventListener("click", scrubCasePii);
    $("btn-case-clear").addEventListener("click", () => {
      $("case-textarea").value = "";
      updateCaseBadge();
    });
    $("btn-case-attach").addEventListener("click", async () => {
      if (!dialogPlugin?.open || !invoke) return;
      const selected = await dialogPlugin.open({
        multiple: false,
        filters: [{ name: "Clinical Case Document (RAM only)", extensions: ["pdf", "txt", "md"] }],
      });
      if (!selected) return;
      const path = Array.isArray(selected) ? selected[0] : selected;
      try {
        const res = await invoke("extract_case_file", { path });
        const ta = $("case-textarea");
        const header = `--- ${res.file_name}${res.truncated ? " (truncated)" : ""} ---\n`;
        ta.value = ta.value.trim() ? `${ta.value.trim()}\n\n${header}${res.text}` : `${header}${res.text}`;
        updateCaseBadge();
        setCaseOpen(true);
        if (res.is_likely_scan) {
          showBanner("Low text density detected in attached case PDF — some pages may be image scans.", "warn");
        }
      } catch (err) {
        showBanner(String(err), "error");
      }
    });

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

    $("btn-install-engine").addEventListener("click", async () => {
      clearBanner();
      const btn = $("btn-install-engine");
      btn.disabled = true;
      $("model-pull-box").hidden = false;
      $("model-pull-title").textContent = "Installing Portable AI Engine…";
      try {
        await invoke("install_engine");
        await refreshAll();
        showBanner("Portable local AI engine installed and running!", "ok");
      } catch (err) {
        showBanner(String(err), "error");
      } finally {
        btn.disabled = false;
      }
    });

    $("btn-choose-models-dir").addEventListener("click", async () => {
      if (!dialogPlugin?.open || !invoke) return;
      const selected = await dialogPlugin.open({ directory: true, multiple: false });
      if (!selected) return;
      const path = Array.isArray(selected) ? selected[0] : selected;
      try {
        await invoke("set_models_dir", { path });
        await refreshAll();
        showBanner(`Models folder updated to: ${path}`, "ok");
      } catch (err) {
        showBanner(String(err), "error");
      }
    });

    $("btn-reset-models-dir").addEventListener("click", async () => {
      if (!invoke) return;
      try {
        await invoke("reset_models_dir");
        await refreshAll();
        showBanner("Models folder reset to default user directory.", "ok");
      } catch (err) {
        showBanner(String(err), "error");
      }
    });

    $("gen-model-select").addEventListener("change", async (e) => {
      try {
        await invoke("set_gen_model", { modelName: e.target.value });
        await refreshAll();
      } catch (err) {
        showBanner(String(err), "error");
      }
    });

    $("btn-apply-custom-gen").addEventListener("click", async () => {
      const val = $("custom-gen-model").value.trim();
      if (!val) return;
      try {
        await invoke("set_gen_model", { modelName: val });
        await refreshAll();
        showBanner(`Active generative model set to: ${val}`, "ok");
      } catch (err) {
        showBanner(String(err), "error");
      }
    });

    $("btn-pull-active-gen").addEventListener("click", async () => {
      const btn = $("btn-pull-active-gen");
      const targetModel = state.overview?.engine?.active_gen_model || "medgemma2";
      btn.disabled = true;
      await handlePullModel(targetModel);
      btn.disabled = false;
    });

    $("btn-del-biomed").addEventListener("click", async () => {
      $("btn-del-biomed").disabled = true;
      await handleDeleteModel("embeddinggemma-biomed");
      $("btn-del-biomed").disabled = false;
    });

    $("btn-del-active-gen").addEventListener("click", async () => {
      const targetModel = state.overview?.engine?.active_gen_model || "medgemma2";
      $("btn-del-active-gen").disabled = true;
      await handleDeleteModel(targetModel);
      $("btn-del-active-gen").disabled = false;
    });

    const pickFiles = async () => {
      if (!dialogPlugin?.open) return;
      const selected = await dialogPlugin.open({
        multiple: true,
        filters: [{ name: "Documents", extensions: ["pdf", "txt", "md"] }],
      });
      if (!selected) return;
      await handleImportPaths(Array.isArray(selected) ? selected : [selected]);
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
      await listen("engine-install-progress", ({ payload }) => {
        const pct = Math.round(payload.percent);
        for (const [box, title, bar, pctEl, stEl] of [
          ["model-pull-box", "model-pull-title", "model-pull-bar", "model-pull-pct", "model-pull-status"],
          ["ob-pull-box", "ob-pull-title", "ob-pull-bar", "ob-pull-pct", "ob-pull-status"],
        ]) {
          $(box).hidden = false;
          $(title).textContent = "Portable AI Engine";
          $(bar).value = payload.percent;
          $(pctEl).textContent = `${pct}%`;
          $(stEl).textContent = payload.status;
        }
      });

      await listen("model-pull-progress", ({ payload }) => {
        const pct = Math.round(payload.percent);
        const titleText = state.pullLabelPrefix
          ? `${state.pullLabelPrefix} ${payload.model}`
          : payload.model;
        for (const [box, title, bar, pctEl, stEl] of [
          ["model-pull-box", "model-pull-title", "model-pull-bar", "model-pull-pct", "model-pull-status"],
          ["ob-pull-box", "ob-pull-title", "ob-pull-bar", "ob-pull-pct", "ob-pull-status"],
        ]) {
          $(box).hidden = false;
          $(title).textContent = titleText;
          $(bar).value = payload.percent;
          $(pctEl).textContent = `${pct}%`;
          $(stEl).textContent = payload.status;
        }
      });

      await listen("pack-install-progress", ({ payload }) => {
        const pct = payload.total > 0 ? Math.round((payload.current / payload.total) * 100) : 0;
        const title = packTitleById(payload.pack_id);
        for (const [box, titleEl, bar, cnt, det] of [
          ["pack-progress-box", "pack-progress-title", "pack-progress-bar", "pack-progress-count", "pack-progress-detail"],
          ["ob-pack-progress", "ob-pack-title", "ob-pack-bar", "ob-pack-count", "ob-pack-detail"],
        ]) {
          $(box).hidden = false;
          $(titleEl).textContent = title;
          $(bar).value = pct;
          $(cnt).textContent = `${payload.current} / ${payload.total}`;
          $(det).textContent = payload.doc_short ? `${payload.doc_short}: ${payload.status}` : payload.status;
        }
      });

      await listen("pdf-import-progress", ({ payload }) => {
        const statusBox = $("import-status");
        statusBox.hidden = false;
        statusBox.textContent = `[${payload.current}/${payload.total}] ${payload.file_name}: ${payload.status}`;
      });

      await listen("tauri://drag-drop", ({ payload }) => {
        $("dropzone").classList.remove("drag-over");
        if (payload?.paths?.length) handleImportPaths(payload.paths);
      });
      await listen("tauri://drag-enter", () => $("dropzone").classList.add("drag-over"));
      await listen("tauri://drag-leave", () => $("dropzone").classList.remove("drag-over"));
    }

    // Subtabs inside Tab 3 (Pharmacotherapy vs Nutrition Calculator)
    document.querySelectorAll(".subtab-btn").forEach((btn) => {
      btn.addEventListener("click", () => {
        const target = btn.dataset.subtab;
        document.querySelectorAll(".subtab-btn").forEach((b) => {
          const active = b.dataset.subtab === target;
          b.classList.toggle("active", active);
          b.setAttribute("aria-selected", String(active));
        });
        $("subpanel-formulary").hidden = target !== "formulary";
        $("subpanel-calc").hidden = target !== "calc";
      });
    });

    $("pharm-search").addEventListener("input", renderFormulary);
    $("pharm-weight").addEventListener("input", renderFormulary);
    $("pharm-height").addEventListener("input", renderFormulary);
    $("bt-daily-mg").addEventListener("input", updateBreakthroughHelper);
    $("btn-pharm-add-pdf").addEventListener("click", () => switchTab("library"));

    setWorkMode("combined");
    updateBreakthroughHelper();
    runNutritionCalc();
    updateCaseBadge();
    await refreshAll(true);
    updateCaseBadge();
    if (!$("dialog-onboarding").open) $("search-input").focus();
  }

  document.addEventListener("DOMContentLoaded", initEvents);
})();
