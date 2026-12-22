"""Build the Evidence-Based HSCT & Hematology Offline Analytical Library.

Downloads 27 real open-access international guidelines & consensus statements
(EBMT, ELN, ECIL, ASTCT/CIBMTR/EBMT/APBMT, EHA-ESMO, ASH, NIH, CTTC, EMN, SWAB, ISCT)
via NCBI E-utilities / EuropePMC, cleans JATS XML citation artifacts, chunks sections
with official Google EmbeddingGemma guideline formatting, and builds local vector
indices for `embeddinggemma-biomed` (plus optional `bge-m3` baseline).

Contains ZERO patient data (100% compliant with eHealth / еСОЗ).
"""

from __future__ import annotations

import json
import re
import sys
import time
import xml.etree.ElementTree as ET
from pathlib import Path

import numpy as np
import requests

sys.path.insert(0, str(Path(__file__).resolve().parent))
from embed_client import BASELINE_MODEL, BIOMED_MODEL, OllamaEmbedder

OUT_DIR = Path(__file__).resolve().parent.parent / "data" / "guidelines"
RAW_DIR = OUT_DIR / "xml"

GUIDELINES = [
    # --- Core HCT, HLA & Cellular Therapy ---
    {"pmcid": "PMC12583170", "short": "EBMT 2025", "condition": "HCT and CAR-T Indications", "year": 2025},
    {"pmcid": "PMC13437245", "short": "EBMT 2026 HLA", "condition": "HLA Matching in HCT", "year": 2026},
    {"pmcid": "PMC7012497", "short": "EBMT/JACIE CAR-T", "condition": "CAR-T Cell Therapy Management", "year": 2020},
    # --- GvHD Prophylaxis & Treatment ---
    {"pmcid": "PMC12133576", "short": "PTCy GvHD 2025", "condition": "GvHD Prophylaxis (PTCy)", "year": 2025},
    {"pmcid": "PMC8161915", "short": "PTCy Donors 2021", "condition": "PTCy in MSD, MUD & Haplo HCT", "year": 2021},
    {"pmcid": "PMC7269907", "short": "ATG/ATLG Consensus", "condition": "GvHD Prophylaxis (ATG/ATLG)", "year": 2020},
    {"pmcid": "PMC12046531", "short": "ISCT 2024 MSC aGvHD", "condition": "Mesenchymal Stromal Cells in Acute GvHD", "year": 2024},
    {"pmcid": "PMC10968999", "short": "CTTC 2024 cGvHD", "condition": "Chronic Graft-versus-Host Disease", "year": 2024},
    {"pmcid": "PMC8803210", "short": "NIH cGvHD Criteria", "condition": "Chronic GvHD Response & Trial Criteria", "year": 2021},
    {"pmcid": "PMC9327555", "short": "Lung cGvHD / BOS", "condition": "Pulmonary Chronic GvHD (BOS)", "year": 2022},
    # --- Endothelial Complications (VOD/SOS & TA-TMA) ---
    {"pmcid": "PMC12718118", "short": "ASTCT/EBMT 2025 TA-TMA", "condition": "HCT-Associated Thrombotic Microangiopathy (TA-TMA)", "year": 2025},
    {"pmcid": "PMC10622315", "short": "EBMT VOD/SOS 2023", "condition": "Veno-Occlusive Disease / Sinusoidal Obstruction Syndrome", "year": 2023},
    # --- Relapse, DLI & MRD ---
    {"pmcid": "PMC12485326", "short": "DLI AML/MDS 2025", "condition": "Donor Lymphocyte Infusion in AML/MDS", "year": 2025},
    {"pmcid": "PMC8701786", "short": "ELN AML MRD Flow", "condition": "Measurable Residual Disease (MRD) in AML", "year": 2022},
    {"pmcid": "PMC10107708", "short": "ELN MDS Flow 2023", "condition": "Flow Cytometry in Myelodysplasia (MDS)", "year": 2023},
    # --- Infectious Complications (Fungal, Viral, Bacterial/FN) ---
    {"pmcid": "PMC12208874", "short": "ECIL 2025 Antifungal", "condition": "Primary Antifungal Prophylaxis", "year": 2025},
    {"pmcid": "PMC5394968", "short": "ECIL-6 IFD Treatment", "condition": "Invasive Candidiasis, Aspergillosis & Mucormycosis", "year": 2017},
    {"pmcid": "PMC9672643", "short": "CMV Allo-HSCT 2023", "condition": "Cytomegalovirus (CMV) Management after Allo-HSCT", "year": 2023},
    {"pmcid": "PMC6821622", "short": "ECIL-7 HHV-6", "condition": "HHV-6 Infection after HSCT", "year": 2019},
    {"pmcid": "PMC8116237", "short": "Bacterial & PJP Prophylaxis", "condition": "Bacterial & Pneumocystis jirovecii Prophylaxis", "year": 2021},
    {"pmcid": "PMC9669256", "short": "SWAB Febrile Neutropenia", "condition": "Febrile Neutropenia Diagnosis & Management", "year": 2022},
    # --- Major Hematologic Malignancies (AML, CML, Multiple Myeloma) ---
    {"pmcid": "PMC12083920", "short": "ELN 2025 AML Fitness", "condition": "Acute Myeloid Leukemia Fitness Assessment", "year": 2025},
    {"pmcid": "PMC12993901", "short": "ASH 2026 AML", "condition": "Acute Myeloid Leukemia Treatment", "year": 2026},
    {"pmcid": "PMC12310532", "short": "ELN 2025 CML", "condition": "Chronic Myeloid Leukemia", "year": 2025},
    {"pmcid": "PMC7861652", "short": "EHA-ESMO Myeloma", "condition": "Multiple Myeloma Diagnosis, Treatment & Follow-up", "year": 2021},
    {"pmcid": "PMC7787974", "short": "EMN Myeloma Vaccines", "condition": "Vaccination in Multiple Myeloma", "year": 2021},
    {"pmcid": "PMC9614522", "short": "Myeloma Thrombosis", "condition": "Thrombosis Risk & Prophylaxis in Multiple Myeloma", "year": 2022},
]

SKIP_HEADINGS = {
    "references",
    "acknowledgements",
    "acknowledgments",
    "funding",
    "author contributions",
    "authors' contributions",
    "competing interests",
    "conflict of interest",
    "conflicts of interest",
    "declarations",
    "ethics approval and consent to participate",
    "consent for publication",
    "availability of data and materials",
    "data availability",
    "supplementary information",
    "additional information",
    "abbreviations",
    "publisher's note",
}


def clean_ws(text: str) -> str:
    t = re.sub(r"\s+", " ", text or "").strip()
    t = re.sub(r"\s*,\s*(?:,\s*)+", ", ", t)
    t = re.sub(r"\.\s*,\s*", ". ", t)
    t = re.sub(r"\[\s*(?:,\s*|-*\s*)*\]", "", t)
    t = re.sub(r"\(\s+", "(", t)
    t = re.sub(r"\s+\)", ")", t)
    t = re.sub(r"\s+([.,;:])", r"\1", t)
    t = re.sub(r" {2,}", " ", t)
    return t.strip()


def elem_text(elem: ET.Element) -> str:
    parts: list[str] = []
    if elem.text:
        parts.append(elem.text)
    for child in elem:
        tag = child.tag.split("}")[-1]
        if tag in {"table-wrap", "fig", "supplementary-material", "disp-formula"}:
            if child.tail:
                parts.append(child.tail)
            continue
        if tag == "xref" and child.attrib.get("ref-type") == "bibr":
            if child.tail:
                parts.append(child.tail)
            continue
        parts.append(elem_text(child))
        if child.tail:
            parts.append(child.tail)
    return clean_ws(" ".join(parts))


def chunk_paragraphs(paragraphs: list[str], max_chars: int = 1250, min_chars: int = 250) -> list[str]:
    chunks: list[str] = []
    buf: list[str] = []
    buf_len = 0
    for p in paragraphs:
        if not p:
            continue
        if buf_len + len(p) + 1 > max_chars and buf_len >= min_chars:
            chunks.append("\n\n".join(buf))
            buf = [p]
            buf_len = len(p)
        else:
            buf.append(p)
            buf_len += len(p) + 2
    if buf:
        text = "\n\n".join(buf)
        if chunks and len(text) < min_chars:
            chunks[-1] = chunks[-1] + "\n\n" + text
        else:
            chunks.append(text)
    return chunks


def parse_jats_xml(xml_bytes: bytes, meta: dict, max_chunks: int = 40) -> tuple[str, list[dict]]:
    root = ET.fromstring(xml_bytes)
    title_el = root.find(".//article-title")
    title = clean_ws("".join(title_el.itertext())) if title_el is not None else meta["condition"]

    body = root.find(".//body")
    sections: list[tuple[str, list[str]]] = []

    def walk_sec(sec: ET.Element, parents: list[str]) -> None:
        t_el = sec.find("title")
        sec_title = clean_ws("".join(t_el.itertext())) if t_el is not None else ""
        if sec_title.lower() in SKIP_HEADINGS:
            return
        path = parents + ([sec_title] if sec_title else [])
        direct_ps = [elem_text(p) for p in sec.findall("p")]
        direct_ps = [p for p in direct_ps if len(p) > 40]
        if direct_ps:
            sections.append((" > ".join(path) if path else "Overview", direct_ps))
        for child_sec in sec.findall("sec"):
            walk_sec(child_sec, path)

    if body is not None:
        top_ps = [elem_text(p) for p in body.findall("p")]
        top_ps = [p for p in top_ps if len(p) > 40]
        if top_ps:
            sections.append(("Introduction", top_ps))
        for sec in body.findall("sec"):
            walk_sec(sec, [])

    chunks: list[dict] = []
    for heading, ps in sections:
        for idx, body_chunk in enumerate(chunk_paragraphs(ps)):
            if len(body_chunk) < 120:
                continue
            condition = meta["condition"]
            header = title if condition.lower() in title.lower() else f"{condition} ({title})"
            formatted_guideline = f"Guideline: {header}\nSection: {condition} > {heading}\n\n{body_chunk}"
            chunks.append(
                {
                    "id": f"{meta['pmcid']}_{len(chunks)}",
                    "pmcid": meta["pmcid"],
                    "short": meta["short"],
                    "year": int(meta["year"]),
                    "condition": condition,
                    "title": title,
                    "heading": heading,
                    "body": body_chunk,
                    "formatted_guideline": formatted_guideline,
                    "url": f"https://pmc.ncbi.nlm.nih.gov/articles/{meta['pmcid']}/",
                    "source_type": meta.get("source_type", "built_in"),
                    "page": None,
                }
            )
            if len(chunks) >= max_chunks:
                return title, chunks
    return title, chunks


def fetch_pmc_xml(session: requests.Session, pmcid: str) -> bytes | None:
    urls = [
        f"https://eutils.ncbi.nlm.nih.gov/entrez/eutils/efetch.fcgi?db=pmc&id={pmcid}&retmode=xml",
        f"https://www.ebi.ac.uk/europepmc/webservices/rest/{pmcid}/fullTextXML",
    ]
    for url in urls:
        try:
            r = session.get(url, timeout=45)
            if r.status_code == 200 and b"<body" in r.content:
                return r.content
        except Exception as exc:
            print(f"  fallback for {pmcid}: {exc}")
    return None


def download_guidelines() -> tuple[list[dict], list[dict]]:
    RAW_DIR.mkdir(parents=True, exist_ok=True)
    all_chunks: list[dict] = []
    manifest: list[dict] = []
    session = requests.Session()
    session.headers["User-Agent"] = "biomedllm-analytical-search/2.0"

    for meta in GUIDELINES:
        pmcid = meta["pmcid"]
        xml_path = RAW_DIR / f"{pmcid}.xml"
        if not xml_path.exists():
            print(f"[download] {pmcid} ({meta['short']})...", flush=True)
            content = fetch_pmc_xml(session, pmcid)
            if not content:
                print(f"  WARN: could not fetch fullText XML for {pmcid}, skipping", flush=True)
                continue
            xml_path.write_bytes(content)
            time.sleep(0.35)
        try:
            title, chunks = parse_jats_xml(xml_path.read_bytes(), meta, max_chunks=40)
            if not chunks:
                print(f"  WARN: 0 parsed chunks for {pmcid}, skipping", flush=True)
                continue
            all_chunks.extend(chunks)
            manifest.append(
                {
                    "doc_id": pmcid,
                    "pmcid": pmcid,
                    "short": meta["short"],
                    "year": int(meta["year"]),
                    "condition": meta["condition"],
                    "title": title,
                    "n_chunks": len(chunks),
                    "url": f"https://pmc.ncbi.nlm.nih.gov/articles/{pmcid}/",
                    "source_type": "built_in",
                }
            )
            print(f"  OK: {pmcid:12s} | {len(chunks):2d} chunks | {meta['short']} ({meta['year']})", flush=True)
        except Exception as exc:
            print(f"  ERR parsing {pmcid}: {exc}", flush=True)

    return manifest, all_chunks


def main() -> None:
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    manifest, chunks = download_guidelines()
    print(f"\nTotal evidence-based guidelines: {len(manifest)} | Total sections: {len(chunks)}", flush=True)

    embedder = OllamaEmbedder()
    health = embedder.health_check()
    if not health["biomed_available"]:
        raise RuntimeError(f"{BIOMED_MODEL} not available in Ollama!")

    t0 = time.time()
    print(f"Embedding {len(chunks)} sections with {BIOMED_MODEL}...", flush=True)
    biomed_texts = [c["formatted_guideline"] for c in chunks]
    emb_biomed = embedder.embed_texts(biomed_texts, model=BIOMED_MODEL, batch_size=12, verbose=True)
    print(f"  Done in {time.time() - t0:.1f}s | shape={emb_biomed.shape}", flush=True)
    np.save(OUT_DIR / "embeddings_biomed.npy", emb_biomed)

    if health["baseline_available"]:
        t1 = time.time()
        print(f"Embedding {len(chunks)} sections with baseline {BASELINE_MODEL}...", flush=True)
        plain_texts = [f"{c['title']} — {c['heading']}\n{c['body']}" for c in chunks]
        emb_base = embedder.embed_texts(plain_texts, model=BASELINE_MODEL, batch_size=12, verbose=True)
        print(f"  Done in {time.time() - t1:.1f}s | shape={emb_base.shape}", flush=True)
        np.save(OUT_DIR / "embeddings_bgem3.npy", emb_base)

    slim_chunks = [
        {k: c[k] for k in ("id", "pmcid", "short", "year", "condition", "title", "heading", "body", "url", "source_type", "page")}
        for c in chunks
    ]
    (OUT_DIR / "manifest.json").write_text(json.dumps(manifest, ensure_ascii=False, indent=2), encoding="utf-8")
    (OUT_DIR / "chunks.json").write_text(json.dumps(slim_chunks, ensure_ascii=False, indent=2), encoding="utf-8")

    # Remove old synthetic patient cases if present (eHealth / еСОЗ compliance)
    for old_f in ("cases.json", "embeddings_cases.npy"):
        p = OUT_DIR / old_f
        if p.exists():
            p.unlink()
            print(f"Removed {old_f} (no patient data stored).")

    print(f"\nExpanded Evidence-Based Library complete! {len(manifest)} docs, {len(slim_chunks)} sections.")


if __name__ == "__main__":
    main()
