"""Offline Evidence-Based Biomedical Analytical Search Lab — FastAPI backend.

Built for practicing hematologist-oncologists & HSCT physicians in full compliance
with Ukrainian eHealth (еСОЗ): stores ZERO patient data — only evidence-based
guidelines, peer-reviewed open-access publications, user-uploaded PDFs, and
public academic research datasets.

Supports 3 explicit offline modes via local Ollama:
  1. EmbeddingGemma for Biomedicine (fast verbatim citation search, ~20 ms, 0 hallucinations)
  2. MedGemma 2 E4B (direct offline analytical reference synthesis)
  3. Paired Offline Analytical RAG (EmbeddingGemma retrieval -> MedGemma 2 evidence synthesis)
"""

from __future__ import annotations

import html as _html
import json
import re
import sys
import time
import uuid
from pathlib import Path
from typing import Any

import fitz  # PyMuPDF
import numpy as np
import requests
from fastapi import FastAPI, File, Form, HTTPException, UploadFile
from fastapi.middleware.cors import CORSMiddleware
from fastapi.responses import FileResponse, HTMLResponse
from fastapi.staticfiles import StaticFiles
from pydantic import BaseModel
from sklearn.linear_model import LogisticRegression
from sklearn.metrics import accuracy_score, confusion_matrix, f1_score

ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT / "scripts"))
from build_demo1_guidelines import chunk_paragraphs, clean_ws, fetch_pmc_xml, parse_jats_xml
from embed_client import (
    BASELINE_MODEL,
    BIOMED_MODEL,
    GEN_MODEL,
    PREFIXES,
    OllamaEmbedder,
    truncate_mrl,
)

DATA_DIR = ROOT / "data"
G_DIR = DATA_DIR / "guidelines"
USER_PDF_DIR = G_DIR / "user_pdfs"
STATIC_DIR = ROOT / "static"

app = FastAPI(title="Biomed Analytical Search — Evidence-Based HSCT & Hematology")
app.add_middleware(
    CORSMiddleware,
    allow_origins=["*"],
    allow_methods=["*"],
    allow_headers=["*"],
)

embedder = OllamaEmbedder()


class Store:
    """In-memory store of precomputed local embeddings and metadata (zero patient PHI)."""

    def __init__(self) -> None:
        self.guidelines_chunks: list[dict] = []
        self.guidelines_manifest: list[dict] = []
        self.guidelines_emb_biomed: np.ndarray | None = None
        self.guidelines_emb_bgem3: np.ndarray | None = None

        self.img_summary: list[dict] = []
        self.img_meta: dict[str, list[dict]] = {}
        self.img_emb: dict[str, np.ndarray] = {}

        self.sc_cells: list[dict] = []
        self.sc_emb: np.ndarray | None = None
        self.sc_panels: dict[str, dict] = {}

        self.reload()

    def reload(self) -> None:
        if (G_DIR / "chunks.json").exists():
            self.guidelines_chunks = json.loads((G_DIR / "chunks.json").read_text(encoding="utf-8"))
        else:
            self.guidelines_chunks = []
        if (G_DIR / "embeddings_biomed.npy").exists():
            self.guidelines_emb_biomed = np.load(G_DIR / "embeddings_biomed.npy")
        else:
            self.guidelines_emb_biomed = None
        if (G_DIR / "manifest.json").exists():
            self.guidelines_manifest = json.loads((G_DIR / "manifest.json").read_text(encoding="utf-8"))
            # Ensure doc_id field exists on legacy entries
            for m in self.guidelines_manifest:
                m.setdefault("doc_id", m.get("pmcid"))
                m.setdefault("source_type", "built_in")
        else:
            self.guidelines_manifest = []
        if (G_DIR / "embeddings_bgem3.npy").exists():
            self.guidelines_emb_bgem3 = np.load(G_DIR / "embeddings_bgem3.npy")
        else:
            self.guidelines_emb_bgem3 = None

        idir = DATA_DIR / "images"
        if (idir / "summary.json").exists():
            self.img_summary = json.loads((idir / "summary.json").read_text(encoding="utf-8"))
            for item in self.img_summary:
                k = item["key"]
                mp = idir / f"metadata_{k}.json"
                ep = idir / f"embeddings_{k}.npy"
                if mp.exists() and ep.exists():
                    self.img_meta[k] = json.loads(mp.read_text(encoding="utf-8"))
                    self.img_emb[k] = np.load(ep)

        sdir = DATA_DIR / "single_cell"
        if (sdir / "cells_pbmc.json").exists() and (sdir / "embeddings_pbmc.npy").exists():
            self.sc_cells = json.loads((sdir / "cells_pbmc.json").read_text(encoding="utf-8"))
            self.sc_emb = np.load(sdir / "embeddings_pbmc.npy")
        if (sdir / "marker_panels.json").exists():
            self.sc_panels = json.loads((sdir / "marker_panels.json").read_text(encoding="utf-8"))

    def persist_guidelines(self) -> None:
        G_DIR.mkdir(parents=True, exist_ok=True)
        (G_DIR / "manifest.json").write_text(
            json.dumps(self.guidelines_manifest, ensure_ascii=False, indent=2), encoding="utf-8"
        )
        (G_DIR / "chunks.json").write_text(
            json.dumps(self.guidelines_chunks, ensure_ascii=False, indent=2), encoding="utf-8"
        )
        if self.guidelines_emb_biomed is not None:
            np.save(G_DIR / "embeddings_biomed.npy", self.guidelines_emb_biomed)
        if self.guidelines_emb_bgem3 is not None:
            np.save(G_DIR / "embeddings_bgem3.npy", self.guidelines_emb_bgem3)


store = Store()


# ---------------------------------------------------------------------------
# Request schemas
# ---------------------------------------------------------------------------


class GuidelineSearchReq(BaseModel):
    query: str
    prefix_key: str = "search_result"
    top_k: int = 6
    dim: int = 768
    compare_baseline: bool = False
    source_filter: str | None = None
    year_from: int | None = None
    source_type: str | None = None


class MedGemmaDirectReq(BaseModel):
    query: str
    history: list[dict[str, str]] = []


class GuidelineRagReq(BaseModel):
    query: str
    prefix_key: str = "search_result"
    top_k: int = 6
    dim: int = 768
    source_filter: str | None = None
    year_from: int | None = None
    source_type: str | None = None
    history: list[dict[str, str]] = []
    existing_source_ids: list[str] = []


class PmcSearchReq(BaseModel):
    topic: str
    evidence_only: bool = True
    year_from: int = 2020
    limit: int = 10


class PmcImportReq(BaseModel):
    items: list[dict[str, Any]]  # [{pmcid, short, year, condition}]


class ImageTextSearchReq(BaseModel):
    modality: str = "blood"
    query: str
    top_k: int = 8
    dim: int = 768


class ImageSimilarReq(BaseModel):
    modality: str = "blood"
    image_id: str
    top_k: int = 8
    dim: int = 768


class ImageDescribeReq(BaseModel):
    modality: str = "cxr"
    image_id: str
    question: str = ""


class FewShotReq(BaseModel):
    modality: str = "blood"
    k_per_class: int = 5
    dim: int = 768
    seed: int = 42


class SingleCellSearchReq(BaseModel):
    query: str
    top_k: int = 20
    dim: int = 768


class SingleCellProbeReq(BaseModel):
    k_per_class: int = 10
    dim: int = 768
    seed: int = 42


# ---------------------------------------------------------------------------
# Helper for filtering guideline chunks
# ---------------------------------------------------------------------------


def filter_chunk_indices(
    source_filter: str | None,
    year_from: int | None,
    source_type: str | None,
) -> np.ndarray:
    indices = []
    for i, c in enumerate(store.guidelines_chunks):
        if source_filter and c.get("short") != source_filter:
            continue
        if year_from and int(c.get("year") or 0) < year_from:
            continue
        if source_type and c.get("source_type", "built_in") != source_type:
            continue
        indices.append(i)
    return np.array(indices, dtype=np.int64)


# ---------------------------------------------------------------------------
# Health & overview
# ---------------------------------------------------------------------------


@app.get("/api/status")
def api_status() -> dict[str, Any]:
    health = embedder.health_check()
    years = sorted({int(m.get("year") or 0) for m in store.guidelines_manifest if m.get("year")})
    return {
        "ollama": health,
        "demos": {
            "guidelines": {
                "ready": store.guidelines_emb_biomed is not None and len(store.guidelines_chunks) > 0,
                "n_guidelines": len(store.guidelines_manifest),
                "n_chunks": len(store.guidelines_chunks),
                "has_baseline": (
                    store.guidelines_emb_bgem3 is not None
                    and len(store.guidelines_emb_bgem3) == len(store.guidelines_chunks)
                ),
                "years": years,
                "manifest": store.guidelines_manifest,
            },
            "images": {
                "ready": len(store.img_summary) > 0,
                "modalities": store.img_summary,
            },
            "single_cell": {
                "ready": store.sc_emb is not None,
                "n_cells": len(store.sc_cells),
                "panels": store.sc_panels,
            },
        },
    }


@app.post("/api/reload")
def api_reload() -> dict[str, str]:
    store.reload()
    return {"status": "reloaded"}


# ---------------------------------------------------------------------------
# Mode 1: EmbeddingGemma Pure Evidence Search (fast, 0 hallucinations)
# ---------------------------------------------------------------------------


@app.post("/api/demo1/search")
def demo1_search(req: GuidelineSearchReq) -> dict[str, Any]:
    if store.guidelines_emb_biomed is None or not store.guidelines_chunks:
        raise HTTPException(503, "Локальну бібліотеку ще не проіндексовано.")

    valid_idx = filter_chunk_indices(req.source_filter, req.year_from, req.source_type)
    if len(valid_idx) == 0:
        return {
            "query": req.query,
            "prefix_used": PREFIXES.get(req.prefix_key, ""),
            "dim": req.dim,
            "biomed_ms": 0,
            "baseline_ms": None,
            "biomed_results": [],
            "baseline_results": None,
        }

    prefix = PREFIXES.get(req.prefix_key, PREFIXES["search_result"])
    t0 = time.perf_counter()
    q_biomed = embedder.embed_text(prefix + req.query.strip(), model=BIOMED_MODEL)
    biomed_ms = round((time.perf_counter() - t0) * 1000, 1)

    q_biomed_mrl = truncate_mrl(q_biomed, req.dim)
    mat_biomed = truncate_mrl(store.guidelines_emb_biomed, req.dim)
    scores_biomed = mat_biomed @ q_biomed_mrl

    order = valid_idx[np.argsort(-scores_biomed[valid_idx])[: req.top_k]]
    biomed_results = [
        {**store.guidelines_chunks[int(i)], "score": round(float(scores_biomed[int(i)]), 4)}
        for i in order
    ]

    baseline_results = None
    baseline_ms = None
    if (
        req.compare_baseline
        and store.guidelines_emb_bgem3 is not None
        and len(store.guidelines_emb_bgem3) == len(store.guidelines_chunks)
    ):
        t1 = time.perf_counter()
        q_base = embedder.embed_text(req.query.strip(), model=BASELINE_MODEL)
        baseline_ms = round((time.perf_counter() - t1) * 1000, 1)
        scores_base = store.guidelines_emb_bgem3 @ q_base
        order_b = valid_idx[np.argsort(-scores_base[valid_idx])[: req.top_k]]
        baseline_results = [
            {**store.guidelines_chunks[int(i)], "score": round(float(scores_base[int(i)]), 4)}
            for i in order_b
        ]

    return {
        "query": req.query,
        "prefix_used": prefix,
        "dim": req.dim,
        "biomed_ms": biomed_ms,
        "baseline_ms": baseline_ms,
        "biomed_results": biomed_results,
        "baseline_results": baseline_results,
    }


# ---------------------------------------------------------------------------
# Mode 2: MedGemma 2 Direct Analytical Query (standalone, without local PDFs)
# ---------------------------------------------------------------------------


@app.post("/api/demo1/medgemma_direct")
def demo1_medgemma_direct(req: MedGemmaDirectReq) -> dict[str, Any]:
    """Direct offline analytical overview from MedGemma 2 E4B alone (without local RAG)."""
    health = embedder.health_check()
    if not health.get("medgemma2_available"):
        raise HTTPException(503, "Локальна модель medgemma2 не встановлена в Ollama.")

    system_prompt = (
        "Ти — локальний науково-аналітичний довідник для лікарів онкогематологів-трансплантологів. "
        "Відповідай УКРАЇНСЬКОЮ мовою, академічно, стисло й структуровано. "
        "СУВОРЕ ПРАВИЛО: НЕ видавай індивідуальних рекомендацій чи призначень для конкретного пацієнта — "
        "наводь лише загальний науковий огляд сучасних підходів, критеріїв і відкритих питань у літературі. "
        "Якщо щодо певного аспекту доказова база обмежена — прямо зазнач це."
    )
    messages = [{"role": "system", "content": system_prompt}]
    for m in req.history[-8:]:
        role = m.get("role")
        content = (m.get("content") or "").strip()
        if role in {"user", "assistant"} and content:
            messages.append({"role": role, "content": content})
    messages.append({"role": "user", "content": req.query.strip()})

    t0 = time.perf_counter()
    chat_resp = embedder.chat(
        messages=messages,
        model=GEN_MODEL,
        temperature=0.2,
        num_predict=4096,
    )
    ms = round((time.perf_counter() - t0) * 1000, 1)
    return {
        "model": GEN_MODEL,
        "generate_ms": ms,
        "answer": chat_resp.get("message", {}).get("content", "").strip(),
    }


# ---------------------------------------------------------------------------
# Mode 3: Paired Offline Analytical RAG (EmbeddingGemma -> MedGemma 2 E4B)
# ---------------------------------------------------------------------------


@app.post("/api/demo1/rag")
def demo1_rag(req: GuidelineRagReq) -> dict[str, Any]:
    """Paired Offline Analytical RAG: EmbeddingGemma retrieval -> MedGemma 2 evidence synthesis."""
    if store.guidelines_emb_biomed is None or not store.guidelines_chunks:
        raise HTTPException(503, "Локальну бібліотеку ще не проіндексовано.")
    health = embedder.health_check()
    if not health.get("medgemma2_available"):
        raise HTTPException(503, "Локальна модель medgemma2 не встановлена в Ollama.")

    valid_idx = filter_chunk_indices(req.source_filter, req.year_from, req.source_type)
    if len(valid_idx) == 0:
        raise HTTPException(404, "За обраними фільтрами документів не знайдено.")

    # Combine previous user turn with follow-up query so pronouns resolve cleanly during retrieval
    retrieval_query = req.query.strip()
    if req.history:
        prev_users = [m.get("content", "").strip() for m in req.history if m.get("role") == "user"]
        if prev_users:
            retrieval_query = f"{prev_users[0]} | {retrieval_query}"

    prefix = PREFIXES.get(req.prefix_key, PREFIXES["search_result"])
    t0 = time.perf_counter()
    q_biomed = embedder.embed_text(prefix + retrieval_query, model=BIOMED_MODEL)
    q_mrl = truncate_mrl(q_biomed, req.dim)
    mat = truncate_mrl(store.guidelines_emb_biomed, req.dim)
    scores = mat @ q_mrl

    order = valid_idx[np.argsort(-scores[valid_idx])[: req.top_k]]
    fresh_sources = [{**store.guidelines_chunks[int(i)], "score": round(float(scores[int(i)]), 4)} for i in order]

    # Merge existing cited sources (preserving stable [1]..[K] numbering) + up to 3 newly found chunks
    by_id = {c["id"]: idx for idx, c in enumerate(store.guidelines_chunks)}
    merged_sources: list[dict] = []
    seen_ids: set[str] = set()
    for sid in req.existing_source_ids[:8]:
        if sid in by_id and sid not in seen_ids:
            idx = by_id[sid]
            merged_sources.append({**store.guidelines_chunks[idx], "score": round(float(scores[idx]), 4)})
            seen_ids.add(sid)

    added_new = 0
    max_total = max(req.top_k, 8) if req.existing_source_ids else req.top_k
    for s in fresh_sources:
        if s["id"] not in seen_ids and len(merged_sources) < max_total:
            merged_sources.append(s)
            seen_ids.add(s["id"])
            added_new += 1

    sources = merged_sources
    retrieve_ms = round((time.perf_counter() - t0) * 1000, 1)

    context_blocks = []
    for idx, s in enumerate(sources, 1):
        loc = f"стор. {s['page']}" if s.get("page") else s["heading"]
        context_blocks.append(
            f"[{idx}] {s['short']} ({s['year']}) | {loc} ({s['pmcid']})\n{s['body']}"
        )
    context_text = "\n\n---\n\n".join(context_blocks)

    system_prompt = (
        "Ти — локальний аналітичний пошуковик доказової медицини для лікарів онкогематологів-трансплантологів. "
        "Відповідай УКРАЇНСЬКОЮ мовою, строго академічно, стисло та структуровано (орієнтовно 250–450 слів, без зайвої води). "
        "СУВОРІ ПРАВИЛА:\n"
        "1. Спирайся ВИКЛЮЧНО на надані нижче фрагменти джерел [1]..[N]. Не вигадуй фактів, дозувань чи цифр поза цитатами.\n"
        "2. НЕ видавай індивідуальних рекомендацій чи призначень для конкретного пацієнта — лише систематизуй докази з літератури.\n"
        "3. Після кожного факту став посилання у квадратних дужках [1], [2]. Якщо в цитатах є рівні доказовості (LoE / GoR / Grade), обов'язково вкажи їх.\n"
        "4. Якщо у наведених фрагментах бракує відповіді на уточнення або є розбіжності — чесно зазнач це у короткому підсумку.\n\n"
        f"АКТУАЛЬНІ ФРАГМЕНТИ З ЛОКАЛЬНОЇ БІБЛІОТЕКИ ДЖЕРЕЛ (EmbeddingGemma):\n{context_text}"
    )

    messages: list[dict[str, str]] = [{"role": "system", "content": system_prompt}]
    for m in req.history[-6:]:
        role = m.get("role")
        content = (m.get("content") or "").strip()
        if role in {"user", "assistant"} and content:
            messages.append({"role": role, "content": content})
    messages.append({"role": "user", "content": req.query.strip()})

    t1 = time.perf_counter()
    chat_resp = embedder.chat(
        messages=messages,
        model=GEN_MODEL,
        temperature=0.15,
        num_predict=4096,
    )
    generate_ms = round((time.perf_counter() - t1) * 1000, 1)
    answer = chat_resp.get("message", {}).get("content", "").strip()
    done_reason = chat_resp.get("done_reason", "")

    return {
        "model": GEN_MODEL,
        "retrieve_ms": retrieve_ms,
        "generate_ms": generate_ms,
        "done_reason": done_reason,
        "added_new_sources": added_new,
        "answer": answer,
        "sources": sources,
    }


# ---------------------------------------------------------------------------
# Library Manager: Upload Local PDF + Search/Import from PubMed Central + Delete
# ---------------------------------------------------------------------------


def _append_chunks_to_store(doc_meta: dict, new_chunks: list[dict]) -> dict[str, Any]:
    """Embed new chunks locally and append persistently to the offline library."""
    t0 = time.perf_counter()
    biomed_texts = [c["formatted_guideline"] for c in new_chunks]
    new_emb = embedder.embed_texts(biomed_texts, model=BIOMED_MODEL, batch_size=12)

    if store.guidelines_emb_biomed is None or len(store.guidelines_chunks) == 0:
        store.guidelines_emb_biomed = new_emb
    else:
        store.guidelines_emb_biomed = np.vstack([store.guidelines_emb_biomed, new_emb])

    # Keep BGE-M3 in sync if it exists and is available
    health = embedder.health_check()
    if (
        store.guidelines_emb_bgem3 is not None
        and len(store.guidelines_emb_bgem3) == len(store.guidelines_chunks)
        and health.get("baseline_available")
    ):
        plain = [f"{c['title']} — {c['heading']}\n{c['body']}" for c in new_chunks]
        new_base = embedder.embed_texts(plain, model=BASELINE_MODEL, batch_size=12)
        store.guidelines_emb_bgem3 = np.vstack([store.guidelines_emb_bgem3, new_base])

    slim = [
        {k: c[k] for k in ("id", "pmcid", "short", "year", "condition", "title", "heading", "body", "url", "source_type", "page")}
        for c in new_chunks
    ]
    store.guidelines_chunks.extend(slim)
    store.guidelines_manifest.insert(0, doc_meta)
    store.persist_guidelines()
    ms = round((time.perf_counter() - t0) * 1000, 1)
    return {"doc": doc_meta, "n_chunks": len(slim), "index_ms": ms}


@app.post("/api/library/upload_pdf")
async def library_upload_pdf(
    file: UploadFile = File(...),
    short_name: str = Form(""),
    year: int = Form(2026),
    condition: str = Form("Uploaded Clinical Document"),
) -> dict[str, Any]:
    """Parse any local PDF (keeping page numbers), embed locally, and add to offline library."""
    if not file.filename or not file.filename.lower().endswith(".pdf"):
        raise HTTPException(400, "Підтримуються лише файли у форматі .pdf")

    raw = await file.read()
    if len(raw) < 200:
        raise HTTPException(400, "Порожній або пошкоджений PDF-файл.")

    USER_PDF_DIR.mkdir(parents=True, exist_ok=True)
    doc_id = f"PDF_{uuid.uuid4().hex[:8].upper()}"
    pdf_path = USER_PDF_DIR / f"{doc_id}.pdf"
    pdf_path.write_bytes(raw)

    try:
        doc = fitz.open(stream=raw, filetype="pdf")
    except Exception as exc:
        pdf_path.unlink(missing_ok=True)
        raise HTTPException(400, f"Не вдалося прочитати PDF: {exc}") from exc

    stem = Path(file.filename).stem
    short = short_name.strip() or stem[:32]
    meta_title = (doc.metadata or {}).get("title") or stem
    title = clean_ws(meta_title) or stem

    new_chunks: list[dict] = []
    for pno in range(len(doc)):
        page_text = doc[pno].get_text("text") or ""
        raw_paras = [clean_ws(p) for p in re.split(r"\n\s*\n", page_text) if len(clean_ws(p)) > 45]
        if not raw_paras:
            single = clean_ws(page_text)
            if len(single) > 80:
                raw_paras = [single]
        for body_chunk in chunk_paragraphs(raw_paras, max_chars=1250, min_chars=220):
            if len(body_chunk) < 100:
                continue
            page_num = pno + 1
            heading = f"Стор. {page_num} ({stem[:45]})"
            header = title if condition.lower() in title.lower() else f"{condition} ({title})"
            formatted = f"Guideline: {header}\nSection: {condition} > Page {page_num}\n\n{body_chunk}"
            new_chunks.append(
                {
                    "id": f"{doc_id}_{len(new_chunks)}",
                    "pmcid": doc_id,
                    "short": short,
                    "year": int(year),
                    "condition": condition.strip() or "Clinical Guideline / Paper",
                    "title": title,
                    "heading": heading,
                    "body": body_chunk,
                    "formatted_guideline": formatted,
                    "url": f"/api/library/pdf/{doc_id}#page={page_num}",
                    "source_type": "user_pdf",
                    "page": page_num,
                }
            )
    n_pages = len(doc)
    doc.close()

    if not new_chunks:
        pdf_path.unlink(missing_ok=True)
        raise HTTPException(
            422,
            "У PDF не знайдено текстового шару (можливо, це відскановане зображення без OCR).",
        )

    # Cap extremely huge books at 180 chunks to keep interactive upload snappy
    truncated = len(new_chunks) > 180
    new_chunks = new_chunks[:180]

    doc_meta = {
        "doc_id": doc_id,
        "pmcid": doc_id,
        "short": short,
        "year": int(year),
        "condition": condition.strip() or "Clinical Guideline / Paper",
        "title": title,
        "n_chunks": len(new_chunks),
        "n_pages": n_pages,
        "filename": file.filename,
        "url": f"/api/library/pdf/{doc_id}",
        "source_type": "user_pdf",
    }
    res = _append_chunks_to_store(doc_meta, new_chunks)
    res["truncated"] = truncated
    res["n_pages"] = n_pages
    return res


@app.get("/api/library/pdf/{doc_id}")
def serve_user_pdf(doc_id: str) -> FileResponse:
    if not re.match(r"^PDF_[A-Z0-9]+$", doc_id):
        raise HTTPException(400, "Invalid PDF ID")
    target = USER_PDF_DIR / f"{doc_id}.pdf"
    if not target.exists():
        raise HTTPException(404, "PDF not found")
    return FileResponse(target, media_type="application/pdf")


@app.post("/api/library/pmc_search")
def library_pmc_search(req: PmcSearchReq) -> dict[str, Any]:
    """Search Europe PMC for open-access evidence-based full-text articles (online only)."""
    topic = req.topic.strip()
    if not topic:
        raise HTTPException(400, "Введіть тему для пошуку.")

    parts = [f"({topic})", "OPEN_ACCESS:Y", f"PUB_YEAR:[{int(req.year_from)} TO 2026]"]
    if req.evidence_only:
        parts.append(
            '(TITLE:"guideline" OR TITLE:"guidelines" OR TITLE:"recommendations" '
            'OR TITLE:"consensus" OR TITLE:"meta-analysis" OR TITLE:"systematic review" OR TITLE:"EBMT" OR TITLE:"ELN" OR TITLE:"ECIL")'
        )
    query_str = " AND ".join(parts)

    try:
        r = requests.get(
            "https://www.ebi.ac.uk/europepmc/webservices/rest/search",
            params={
                "query": query_str,
                "resultType": "core",
                "pageSize": min(max(req.limit, 1), 20),
                "sort": "CITED desc",
                "format": "json",
            },
            timeout=25,
        )
        r.raise_for_status()
        data = r.json()
    except Exception as exc:
        raise HTTPException(502, f"Помилка з'єднання з Europe PMC (перевірте інтернет): {exc}") from exc

    existing = {m.get("pmcid") for m in store.guidelines_manifest}
    results = []
    for item in data.get("resultList", {}).get("result", []):
        pmcid = item.get("pmcid")
        if not pmcid:
            continue
        results.append(
            {
                "pmcid": pmcid,
                "title": clean_ws(item.get("title") or ""),
                "year": int(item.get("pubYear") or 2025),
                "journal": item.get("journalInfo", {}).get("journal", {}).get("title", ""),
                "cited_by": int(item.get("citedByCount") or 0),
                "already_indexed": pmcid in existing,
                "url": f"https://pmc.ncbi.nlm.nih.gov/articles/{pmcid}/",
            }
        )
    return {"query": query_str, "results": results}


@app.post("/api/library/pmc_import")
def library_pmc_import(req: PmcImportReq) -> dict[str, Any]:
    """Download selected open-access PMC XML articles and add them to the offline library."""
    existing = {m.get("pmcid") for m in store.guidelines_manifest}
    session = requests.Session()
    session.headers["User-Agent"] = "biomedllm-analytical-search/2.0"
    xml_dir = G_DIR / "xml"
    xml_dir.mkdir(parents=True, exist_ok=True)

    imported = []
    errors = []
    for it in req.items[:8]:
        pmcid = str(it.get("pmcid", "")).strip()
        if not pmcid or pmcid in existing:
            continue
        content = fetch_pmc_xml(session, pmcid)
        if not content:
            errors.append(f"{pmcid}: повний XML недоступний")
            continue
        (xml_dir / f"{pmcid}.xml").write_bytes(content)
        year = int(it.get("year") or 2025)
        short = str(it.get("short") or f"PMC {pmcid[3:]} ({year})").strip()[:36]
        condition = str(it.get("condition") or "Hematology / HSCT Literature").strip()
        meta = {
            "pmcid": pmcid,
            "short": short,
            "year": year,
            "condition": condition,
            "source_type": "pmc_import",
        }
        try:
            title, chunks = parse_jats_xml(content, meta, max_chunks=35)
            if not chunks:
                errors.append(f"{pmcid}: не вдалося витягнути розділи")
                continue
            doc_meta = {
                "doc_id": pmcid,
                "pmcid": pmcid,
                "short": short,
                "year": year,
                "condition": condition,
                "title": title,
                "n_chunks": len(chunks),
                "url": f"https://pmc.ncbi.nlm.nih.gov/articles/{pmcid}/",
                "source_type": "pmc_import",
            }
            res = _append_chunks_to_store(doc_meta, chunks)
            imported.append(res)
            existing.add(pmcid)
        except Exception as exc:
            errors.append(f"{pmcid}: {exc}")

    return {"imported": imported, "errors": errors}


@app.delete("/api/library/doc/{doc_id}")
def library_delete_doc(doc_id: str) -> dict[str, Any]:
    """Remove a document (and its chunks/vectors) from the local offline library."""
    keep_idx = [i for i, c in enumerate(store.guidelines_chunks) if c.get("pmcid") != doc_id]
    if len(keep_idx) == len(store.guidelines_chunks):
        raise HTTPException(404, f"Документ {doc_id} не знайдено")

    removed_chunks = len(store.guidelines_chunks) - len(keep_idx)
    store.guidelines_chunks = [store.guidelines_chunks[i] for i in keep_idx]
    store.guidelines_manifest = [
        m for m in store.guidelines_manifest if m.get("doc_id") != doc_id and m.get("pmcid") != doc_id
    ]
    if store.guidelines_emb_biomed is not None:
        store.guidelines_emb_biomed = store.guidelines_emb_biomed[keep_idx]
    if store.guidelines_emb_bgem3 is not None and len(store.guidelines_emb_bgem3) >= max(keep_idx or [0]) + 1:
        store.guidelines_emb_bgem3 = store.guidelines_emb_bgem3[keep_idx]

    pdf_file = USER_PDF_DIR / f"{doc_id}.pdf"
    if pdf_file.exists():
        pdf_file.unlink()

    store.persist_guidelines()
    return {"deleted": doc_id, "removed_chunks": removed_chunks}


# ---------------------------------------------------------------------------
# Optional Research Modules: Visual Atlas (MedMNIST+) & Single-Cell (PBMC 3k)
# ---------------------------------------------------------------------------


@app.get("/api/demo2/modality/{modality}")
def demo2_modality(modality: str) -> dict[str, Any]:
    if modality not in store.img_meta:
        raise HTTPException(404, f"Unknown modality: {modality}")
    summary_item = next(x for x in store.img_summary if x["key"] == modality)
    return {"summary": summary_item, "items": store.img_meta[modality]}


@app.post("/api/demo2/search_text")
def demo2_search_text(req: ImageTextSearchReq) -> dict[str, Any]:
    if req.modality not in store.img_emb:
        raise HTTPException(404, f"Unknown modality: {req.modality}")
    t0 = time.perf_counter()
    q_vec = embedder.embed_text(req.query.strip(), model=BIOMED_MODEL)
    ms = round((time.perf_counter() - t0) * 1000, 1)
    q_mrl = truncate_mrl(q_vec, req.dim)
    mat = truncate_mrl(store.img_emb[req.modality], req.dim)
    scores = mat @ q_mrl
    order = np.argsort(-scores)[: req.top_k]
    meta = store.img_meta[req.modality]
    return {"ms": ms, "dim": req.dim, "results": [{**meta[i], "score": round(float(scores[i]), 4)} for i in order]}


@app.post("/api/demo2/search_similar")
def demo2_search_similar(req: ImageSimilarReq) -> dict[str, Any]:
    if req.modality not in store.img_emb:
        raise HTTPException(404, f"Unknown modality: {req.modality}")
    meta = store.img_meta[req.modality]
    idx = next((i for i, m in enumerate(meta) if m["id"] == req.image_id), None)
    if idx is None:
        raise HTTPException(404, f"Image not found: {req.image_id}")
    t0 = time.perf_counter()
    mat = truncate_mrl(store.img_emb[req.modality], req.dim)
    scores = mat @ mat[idx]
    order = [i for i in np.argsort(-scores) if i != idx][: req.top_k]
    ms = round((time.perf_counter() - t0) * 1000, 2)
    return {"ms": ms, "query_item": meta[idx], "results": [{**meta[i], "score": round(float(scores[i]), 4)} for i in order]}


@app.post("/api/demo2/describe_image")
def demo2_describe_image(req: ImageDescribeReq) -> dict[str, Any]:
    import base64 as _b64

    if req.modality not in store.img_meta:
        raise HTTPException(404, f"Unknown modality: {req.modality}")
    health = embedder.health_check()
    if not health.get("medgemma2_available"):
        raise HTTPException(503, "Локальна модель medgemma2 не встановлена в Ollama.")
    item = next((m for m in store.img_meta[req.modality] if m["id"] == req.image_id), None)
    if item is None:
        raise HTTPException(404, f"Image not found: {req.image_id}")

    img_path = DATA_DIR / "images" / item["rel_path"]
    b64 = _b64.b64encode(img_path.read_bytes()).decode("ascii")
    default_q = {
        "cxr": "Опишіть візуальні рентгенологічні ознаки цього навчального знімка ОГК українською (3–4 коротких пункти). Дослідницька демонстрація, не діагноз.",
        "blood": "Опишіть морфологічні ознаки цієї клітини крові з навчального атласу українською (3–4 коротких пункти). Дослідницька демонстрація.",
        "derma": "Опишіть дерматоскопічні візуальні ознаки цього навчального зображення українською (3–4 коротких пункти). Дослідницька демонстрація.",
    }
    prompt = req.question.strip() or default_q.get(req.modality, default_q["cxr"])
    t0 = time.perf_counter()
    chat_resp = embedder.chat(
        messages=[
            {"role": "system", "content": "Ти — дослідницький візуальний асистент MedGemma 2. Описуй лише візуальні ознаки українською без клінічних діагнозів."},
            {"role": "user", "content": prompt, "images": [b64]},
        ],
        model=GEN_MODEL,
        temperature=0.2,
        num_predict=450,
    )
    ms = round((time.perf_counter() - t0) * 1000, 1)
    return {"model": GEN_MODEL, "ms": ms, "image": item, "description": chat_resp.get("message", {}).get("content", "").strip()}


@app.post("/api/demo2/few_shot")
def demo2_few_shot(req: FewShotReq) -> dict[str, Any]:
    if req.modality not in store.img_emb:
        raise HTTPException(404, f"Unknown modality: {req.modality}")
    t0 = time.perf_counter()
    X = truncate_mrl(store.img_emb[req.modality], req.dim)
    meta = store.img_meta[req.modality]
    y = np.array([m["label_id"] for m in meta])
    classes = sorted(list(set(y.tolist())))
    class_names = {c: next(m["label_ru"] for m in meta if m["label_id"] == c) for c in classes}

    rng = np.random.RandomState(req.seed)
    train_idx: list[int] = []
    test_idx: list[int] = []
    for c in classes:
        c_idx = np.where(y == c)[0].copy()
        rng.shuffle(c_idx)
        k = min(req.k_per_class, max(1, len(c_idx) - 3))
        train_idx.extend(c_idx[:k].tolist())
        test_idx.extend(c_idx[k:].tolist())

    clf = LogisticRegression(max_iter=1000, C=5.0)
    clf.fit(X[train_idx], y[train_idx])
    preds = clf.predict(X[test_idx])
    acc = float(accuracy_score(y[test_idx], preds))
    f1 = float(f1_score(y[test_idx], preds, average="macro"))
    cm = confusion_matrix(y[test_idx], preds, labels=classes).tolist()
    ms = round((time.perf_counter() - t0) * 1000, 1)

    per_class = [
        {
            "id": c,
            "label_ru": class_names[c],
            "correct": cm[row_i][row_i],
            "total": sum(cm[row_i]),
            "recall": round(cm[row_i][row_i] / max(sum(cm[row_i]), 1), 3),
        }
        for row_i, c in enumerate(classes)
    ]
    return {
        "modality": req.modality,
        "k_per_class": req.k_per_class,
        "dim": req.dim,
        "n_train": len(train_idx),
        "n_test": len(test_idx),
        "train_ms": ms,
        "accuracy": round(acc, 4),
        "macro_f1": round(f1, 4),
        "classes": [class_names[c] for c in classes],
        "confusion_matrix": cm,
        "per_class": per_class,
    }


@app.get("/api/images/{subpath:path}")
def serve_medical_image(subpath: str) -> FileResponse:
    target = (DATA_DIR / "images" / subpath).resolve()
    base = (DATA_DIR / "images").resolve()
    if not str(target).startswith(str(base)) or not target.exists():
        raise HTTPException(404, "Image not found")
    return FileResponse(target)


@app.get("/api/demo3/cells")
def demo3_cells() -> dict[str, Any]:
    if store.sc_emb is None:
        raise HTTPException(503, "Single-cell index not built.")
    return {"n_cells": len(store.sc_cells), "panels": store.sc_panels, "cells": store.sc_cells}


@app.post("/api/demo3/search_text")
def demo3_search_text(req: SingleCellSearchReq) -> dict[str, Any]:
    if store.sc_emb is None:
        raise HTTPException(503, "Single-cell index not built.")
    t0 = time.perf_counter()
    q_vec = embedder.embed_text(req.query.strip(), model=BIOMED_MODEL)
    ms = round((time.perf_counter() - t0) * 1000, 1)
    q_mrl = truncate_mrl(q_vec, req.dim)
    mat = truncate_mrl(store.sc_emb, req.dim)
    scores = mat @ q_mrl

    by_type: dict[str, list[float]] = {}
    for cell, sc in zip(store.sc_cells, scores):
        by_type.setdefault(cell["cell_type"], []).append(float(sc))
    lineage_ranking = sorted(
        [
            {
                "cell_type": ct,
                "cell_type_ru": store.sc_panels.get(ct, {}).get("ru", ct),
                "color": store.sc_panels.get(ct, {}).get("color", "#64748b"),
                "mean_score": round(float(np.mean(vals)), 4),
                "max_score": round(float(np.max(vals)), 4),
                "n_cells": len(vals),
            }
            for ct, vals in by_type.items()
        ],
        key=lambda x: -x["mean_score"],
    )
    order = np.argsort(-scores)[: req.top_k]
    top_cells = [{**store.sc_cells[i], "score": round(float(scores[i]), 4)} for i in order]
    return {
        "ms": ms,
        "dim": req.dim,
        "scores": [round(float(s), 4) for s in scores],
        "lineage_ranking": lineage_ranking,
        "top_cells": top_cells,
    }


@app.post("/api/demo3/linear_probe")
def demo3_linear_probe(req: SingleCellProbeReq) -> dict[str, Any]:
    if store.sc_emb is None:
        raise HTTPException(503, "Single-cell index not built.")
    t0 = time.perf_counter()
    X = truncate_mrl(store.sc_emb, req.dim)
    labels = [c["cell_type"] for c in store.sc_cells]
    unique_types = sorted(list(set(labels)))
    type_to_id = {t: i for i, t in enumerate(unique_types)}
    y = np.array([type_to_id[t] for t in labels])

    rng = np.random.RandomState(req.seed)
    train_idx: list[int] = []
    test_idx: list[int] = []
    for cid in range(len(unique_types)):
        c_idx = np.where(y == cid)[0].copy()
        rng.shuffle(c_idx)
        k = min(req.k_per_class, max(1, len(c_idx) - 2))
        train_idx.extend(c_idx[:k].tolist())
        test_idx.extend(c_idx[k:].tolist())

    clf = LogisticRegression(max_iter=1000, C=5.0)
    clf.fit(X[train_idx], y[train_idx])
    preds = clf.predict(X[test_idx])
    acc = float(accuracy_score(y[test_idx], preds))
    f1 = float(f1_score(y[test_idx], preds, average="macro"))
    cm = confusion_matrix(y[test_idx], preds, labels=list(range(len(unique_types)))).tolist()
    ms = round((time.perf_counter() - t0) * 1000, 1)

    per_class = [
        {
            "cell_type": ct,
            "cell_type_ru": store.sc_panels.get(ct, {}).get("ru", ct),
            "color": store.sc_panels.get(ct, {}).get("color", "#64748b"),
            "correct": cm[i][i],
            "total": sum(cm[i]),
            "recall": round(cm[i][i] / max(sum(cm[i]), 1), 3),
        }
        for i, ct in enumerate(unique_types)
    ]
    return {
        "k_per_class": req.k_per_class,
        "dim": req.dim,
        "n_train": len(train_idx),
        "n_test": len(test_idx),
        "train_ms": ms,
        "accuracy": round(acc, 4),
        "macro_f1": round(f1, 4),
        "classes": unique_types,
        "confusion_matrix": cm,
        "per_class": per_class,
    }


# ---------------------------------------------------------------------------
# Static frontend & 100% Offline Article Reader
# ---------------------------------------------------------------------------

STATIC_DIR.mkdir(exist_ok=True)
app.mount("/static", StaticFiles(directory=str(STATIC_DIR)), name="static")


@app.get("/", response_class=HTMLResponse)
def index() -> HTMLResponse:
    html_path = STATIC_DIR / "index.html"
    if not html_path.exists():
        return HTMLResponse("<h1>Frontend not built yet</h1>", status_code=503)
    return HTMLResponse(html_path.read_text(encoding="utf-8"))


@app.get("/article/{doc_id}", response_class=HTMLResponse)
def local_article_reader(doc_id: str, highlight: str | None = None) -> HTMLResponse:
    """100% offline full-document reader for both PMC articles and uploaded PDFs."""
    chunks = [c for c in store.guidelines_chunks if c["pmcid"] == doc_id]
    if not chunks:
        raise HTTPException(404, f"Document {doc_id} not found in local index")
    meta = next((m for m in store.guidelines_manifest if m.get("pmcid") == doc_id or m.get("doc_id") == doc_id), None)
    title = meta["title"] if meta else chunks[0]["title"]
    short = meta["short"] if meta else chunks[0]["short"]
    year = meta["year"] if meta else chunks[0]["year"]
    is_pdf = (meta or {}).get("source_type") == "user_pdf"
    ext_link = (
        f'<a href="/api/library/pdf/{_html.escape(doc_id)}" target="_blank" rel="noopener">Відкрити оригінал PDF ↗</a>'
        if is_pdf
        else f'<a href="https://pmc.ncbi.nlm.nih.gov/articles/{_html.escape(doc_id)}/" target="_blank" rel="noopener">Відкрити на PubMed Central ({_html.escape(doc_id)}) ↗</a>'
    )

    sections_html = []
    for c in chunks:
        is_hl = highlight == c["id"]
        cls = "sec hl" if is_hl else "sec"
        anchor = _html.escape(c["id"])
        sections_html.append(
            f"<section id='{anchor}' class='{cls}'>"
            f"<h3>{_html.escape(c['heading'])}</h3>"
            f"<p>{_html.escape(c['body']).replace(chr(10), '<br>')}</p>"
            f"</section>"
        )

    page = f"""<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="UTF-8">
  <meta name="color-scheme" content="light dark">
  <title>{_html.escape(short)} — {_html.escape(doc_id)} (Офлайн-копія)</title>
  <style>
    :root {{ color-scheme: light dark; }}
    body {{
      font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
      max-width: 900px; margin: 0 auto; padding: 24px 20px 60px; line-height: 1.6;
    }}
    .top {{
      display: flex; flex-wrap: wrap; justify-content: space-between; align-items: center;
      gap: 10px; padding-bottom: 14px; border-bottom: 1px solid #94a3b844; margin-bottom: 18px;
    }}
    .badge {{
      display: inline-block; padding: 3px 10px; border-radius: 999px;
      background: #0d6efd22; color: #0d6efd; font-weight: 700; font-size: 0.82rem;
    }}
    a {{ color: #0d6efd; text-decoration: none; }}
    a:hover {{ text-decoration: underline; }}
    .sec {{ padding: 12px 16px; border-radius: 10px; margin-bottom: 12px; border: 1px solid #94a3b833; }}
    .sec.hl {{ border: 2px solid #0d6efd; background: #0d6efd14; }}
    .sec h3 {{ margin: 0 0 6px; font-size: 1rem; }}
    .sec p {{ margin: 0; font-size: 0.94rem; }}
  </style>
</head>
<body>
  <div class="top">
    <div><span class="badge">{_html.escape(short)} ({year}) • Офлайн-копія ({len(chunks)} розд.)</span></div>
    <div><a href="/">← Назад до пошуковика</a> &nbsp;|&nbsp; {ext_link}</div>
  </div>
  <h1 style="font-size:1.35rem;margin:0 0 16px;">{_html.escape(title)}</h1>
  {''.join(sections_html)}
  <script>
    const el = document.querySelector('.sec.hl');
    if (el) el.scrollIntoView({{ behavior: 'smooth', block: 'center' }});
  </script>
</body>
</html>"""
    return HTMLResponse(page)
