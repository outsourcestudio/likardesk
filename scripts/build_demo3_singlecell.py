"""Build Demo 3: Single-Cell RNA-seq (Human PBMC 3k) Explorer & Linear Probe.

Uses the real 10x Genomics human PBMC 3k raw count matrix and Google DeepMind's
official canonical-gene filtering and cell_to_text serialization from
`Google-Health/embeddinggemma-biomed/notebooks/single_cell_linear_probe.ipynb`.

Embeds stratified human peripheral blood immune cells locally via Ollama
`embeddinggemma-biomed` and computes 2D UMAP coordinates directly from the
768-dimensional EmbeddingGemma space.
"""

from __future__ import annotations

import csv
import json
import math
import random
import struct
import sys
import time
from collections import defaultdict
from pathlib import Path

import numpy as np
import umap
from scipy.io import mmread

sys.path.insert(0, str(Path(__file__).resolve().parent))
from embed_client import BIOMED_MODEL, OllamaEmbedder

OUT_DIR = Path(__file__).resolve().parent.parent / "data" / "single_cell"
MTX_DIR = OUT_DIR / "filtered_gene_bc_matrices" / "hg19"
CANONICAL_TSV = OUT_DIR / "canonical_genes.tsv"

TOP_N_GENES = 2048
TARGET_SUM = 10_000.0

# Canonical hematology/immunology marker panels for PBMC 3k lineage annotation
MARKER_PANELS: dict[str, dict] = {
    "B cells": {
        "ru": "B-лимфоциты (MS4A1 / CD79A)",
        "pos": ["MS4A1", "CD79A", "CD79B", "CD19", "BANK1", "TCL1A"],
        "neg": ["CD3D", "LYZ", "PPBP"],
        "color": "#3b82f6",
    },
    "CD4 T cells": {
        "ru": "CD4+ Т-хелперы (CD3D / IL7R)",
        "pos": ["CD3D", "CD3E", "IL7R", "CD4", "CCR7", "LEF1", "LTB"],
        "neg": ["CD8A", "CD8B", "NKG7", "GNLY", "MS4A1", "LYZ"],
        "color": "#10b981",
    },
    "CD8 T cells": {
        "ru": "CD8+ цитотоксические Т-клетки (CD8A / CCL5)",
        "pos": ["CD8A", "CD8B", "CD3D", "CCL5", "GZMK", "GZMA"],
        "neg": ["MS4A1", "LYZ", "CD14", "PPBP"],
        "color": "#06b6d4",
    },
    "NK cells": {
        "ru": "NK-клетки (GNLY / NKG7 / KLRD1)",
        "pos": ["GNLY", "NKG7", "KLRD1", "PRF1", "KLRB1", "FGFBP2", "SPON2"],
        "neg": ["CD3D", "CD3E", "CD8A", "MS4A1", "LYZ"],
        "color": "#8b5cf6",
    },
    "CD14+ Monocytes": {
        "ru": "CD14+ классические моноциты (CD14 / LYZ / S100A8)",
        "pos": ["CD14", "LYZ", "S100A8", "S100A9", "VCAN", "FCN1"],
        "neg": ["FCGR3A", "MS4A7", "MS4A1", "CD3D"],
        "color": "#f59e0b",
    },
    "FCGR3A+ Monocytes": {
        "ru": "FCGR3A+ неклассические моноциты (CD16 / MS4A7)",
        "pos": ["FCGR3A", "MS4A7", "LST1", "IFITM3", "RHOC", "CDKN1C"],
        "neg": ["S100A8", "S100A9", "MS4A1", "CD3D"],
        "color": "#ef4444",
    },
    "Dendritic cells": {
        "ru": "Дендритные клетки (FCER1A / CST3 / HLA-DQA1)",
        "pos": ["FCER1A", "CLEC10A", "HLA-DQA1", "HLA-DPB1", "CST3", "CD1C"],
        "neg": ["CD14", "S100A8", "CD3D", "MS4A1"],
        "color": "#ec4899",
    },
    "Megakaryocytes": {
        "ru": "Мегакариоциты / тромбоциты (PPBP / PF4)",
        "pos": ["PPBP", "PF4", "SDPR", "GNG11", "TUBB1", "NRGN"],
        "neg": ["CD3D", "MS4A1", "LYZ"],
        "color": "#eab308",
    },
}


def _to_float32(value: float) -> float:
    return struct.unpack("f", struct.pack("f", value))[0]


def load_canonical_genes(path: Path) -> tuple[dict[str, str], set[str]]:
    id_to_symbol: dict[str, str] = {}
    with path.open(newline="", encoding="utf-8") as handle:
        for row in csv.DictReader(handle, delimiter="\t"):
            id_to_symbol[row["canonical_id"].strip()] = row["canonical_symbol"].strip()
    return id_to_symbol, set(id_to_symbol.values())


def filter_to_canonical_genes(
    gene_ids: list[str],
    gene_symbols: list[str],
    counts: np.ndarray,
    canonical_id_to_symbol: dict[str, str],
    canonical_symbols: set[str],
) -> tuple[list[str], list[float]]:
    merged_counts: dict[str, float] = {}
    nz = np.nonzero(counts)[0]
    for idx in nz:
        c = float(counts[idx])
        if c <= 0:
            continue
        raw_id = gene_ids[idx].split(".", 1)[0]
        sym = canonical_id_to_symbol.get(raw_id)
        if sym is None and gene_symbols[idx] in canonical_symbols:
            sym = gene_symbols[idx]
        if sym is not None:
            merged_counts[sym] = merged_counts.get(sym, 0.0) + c
    return list(merged_counts.keys()), list(merged_counts.values())


def counts_to_expression_tiers(
    gene_names: list[str],
    counts: list[float],
    target_sum: float = TARGET_SUM,
    seed: int | None = None,
) -> tuple[list[str], list[float], list[int]]:
    expressed = [(name, float(count)) for name, count in zip(gene_names, counts) if count > 0 and name]
    if not expressed:
        return [], [], []
    if seed is not None:
        random.Random(seed).shuffle(expressed)
    total = sum(count for _, count in expressed)
    expressed.sort(key=lambda item: -item[1])

    names, values, repeats = [], [], []
    previous_count = None
    for name, count in expressed:
        names.append(name)
        if count == previous_count:
            repeats[-1] += 1
        else:
            values.append(_to_float32(math.log1p(count / total * target_sum)))
            repeats.append(1)
            previous_count = count
    return names, values, repeats


def format_gene_text(
    names: list[str],
    values: list[float],
    repeats: list[int],
    top_n_genes: int = TOP_N_GENES,
    bin_width: float = 0.5,
    num_bins: int = 16,
) -> str:
    bin_counts = [0] * num_bins
    for value, repeat in zip(values, repeats):
        bin_index = min(max(math.floor(_to_float32(value) / bin_width), 0), num_bins - 1)
        bin_counts[bin_index] += repeat
    histogram = " ".join(f"{i * bin_width:.1f}:{c}" for i, c in enumerate(bin_counts) if c > 0)

    tier_names: list[list[str]] = [[] for _ in values]
    position = 0
    for tier_index, repeat in enumerate(repeats):
        for _ in range(repeat):
            if position >= min(len(names), top_n_genes):
                break
            if names[position]:
                tier_names[tier_index].append(names[position])
            position += 1
    tiers = "; ".join(
        f"{_to_float32(value):.2f}: {', '.join(tier)}"
        for value, tier in zip(values, tier_names)
        if tier
    )
    return (
        f"Expressed genes: {sum(repeats)}. "
        f"Expression histogram (log1p, bin={bin_width:g}): {histogram}. "
        f"Genes: {tiers}"
    )


def annotate_pbmc_cell(log_expr: dict[str, float]) -> tuple[str, float]:
    """Assign high-confidence immune lineage label using canonical PBMC markers."""
    best_type = "Other"
    best_score = -999.0
    second_score = -999.0

    for cell_type, cfg in MARKER_PANELS.items():
        pos_vals = [log_expr.get(g, 0.0) for g in cfg["pos"]]
        neg_vals = [log_expr.get(g, 0.0) for g in cfg["neg"]]
        pos_hits = sum(1 for v in pos_vals if v > 0)
        # Require at least 2 positive markers (or 1 strong marker for platelets/DCs)
        min_hits = 1 if cell_type in {"Megakaryocytes", "Dendritic cells"} else 2
        if pos_hits < min_hits:
            continue
        score = float(np.mean(pos_vals)) + 0.35 * max(pos_vals) - 0.65 * float(np.mean(neg_vals))
        # Extra specificity boost for iconic lineage markers
        if cell_type == "Megakaryocytes" and (log_expr.get("PPBP", 0) > 2.0 or log_expr.get("PF4", 0) > 2.0):
            score += 2.0
        elif cell_type == "B cells" and (log_expr.get("MS4A1", 0) > 1.0 or log_expr.get("CD79A", 0) > 1.5):
            score += 1.0
        elif cell_type == "Dendritic cells" and (log_expr.get("FCER1A", 0) > 1.0 or log_expr.get("CLEC10A", 0) > 1.0):
            score += 1.5
        elif cell_type == "NK cells" and log_expr.get("GNLY", 0) > 1.5 and log_expr.get("CD3D", 0) == 0:
            score += 1.2
        elif cell_type == "CD8 T cells" and (log_expr.get("CD8A", 0) > 0.8 or log_expr.get("CD8B", 0) > 0.8):
            score += 1.2
        elif cell_type == "FCGR3A+ Monocytes" and log_expr.get("FCGR3A", 0) > 1.2 and log_expr.get("MS4A7", 0) > 0.8:
            score += 1.2
        elif cell_type == "CD14+ Monocytes" and log_expr.get("CD14", 0) > 0.8 and log_expr.get("S100A8", 0) > 1.5:
            score += 1.0

        if score > best_score:
            second_score = best_score
            best_score = score
            best_type = cell_type
        elif score > second_score:
            second_score = score

    margin = best_score - max(second_score, 0.0)
    return best_type, margin


def main() -> None:
    print("Loading 10x Genomics PBMC 3k raw counts...")
    canonical_id_to_symbol, canonical_symbols = load_canonical_genes(CANONICAL_TSV)

    gene_ids: list[str] = []
    gene_symbols: list[str] = []
    with (MTX_DIR / "genes.tsv").open(encoding="utf-8") as f:
        for line in f:
            gid, sym = line.strip().split("\t")[:2]
            gene_ids.append(gid)
            gene_symbols.append(sym)

    barcodes = [line.strip() for line in (MTX_DIR / "barcodes.tsv").open(encoding="utf-8")]
    mat = mmread(MTX_DIR / "matrix.mtx").tocsc()  # genes x cells
    n_genes, n_cells = mat.shape
    print(f"  Matrix shape: {n_genes} genes x {n_cells} cells")

    # Annotate cells and keep clean, high-confidence stratified sample
    by_type: dict[str, list[dict]] = defaultdict(list)
    for ci in range(n_cells):
        col = mat[:, ci].toarray().ravel()
        n_expr = int((col > 0).sum())
        total_umi = float(col.sum())
        if n_expr < 250 or n_expr > 2500 or total_umi < 500:
            continue

        # Fast log1p normalization on full profile for marker annotation
        nz = np.nonzero(col)[0]
        log_expr = {gene_symbols[idx]: math.log1p(float(col[idx]) / total_umi * TARGET_SUM) for idx in nz}
        cell_type, margin = annotate_pbmc_cell(log_expr)
        if cell_type == "Other" or margin < 0.25:
            continue

        # Canonical filter + official Google cell_to_text serialization
        c_names, c_counts = filter_to_canonical_genes(
            gene_ids, gene_symbols, col, canonical_id_to_symbol, canonical_symbols
        )
        if len(c_names) < 120:
            continue
        names, values, repeats = counts_to_expression_tiers(c_names, c_counts, seed=42 + ci)
        cell_text = format_gene_text(names, values, repeats, top_n_genes=TOP_N_GENES)

        # Keep top 12 canonical genes + present lineage markers for UI inspection
        panel_genes = [g for g in MARKER_PANELS[cell_type]["pos"] if log_expr.get(g, 0) > 0]
        by_type[cell_type].append(
            {
                "barcode": barcodes[ci],
                "cell_type": cell_type,
                "cell_type_ru": MARKER_PANELS[cell_type]["ru"],
                "color": MARKER_PANELS[cell_type]["color"],
                "confidence": round(float(margin), 3),
                "n_genes_canonical": len(c_names),
                "total_umi": int(total_umi),
                "top_genes": names[:15],
                "lineage_markers": panel_genes,
                "text": cell_text,
            }
        )

    print("Annotated cell counts before stratification:")
    for ct, lst in sorted(by_type.items(), key=lambda kv: -len(kv[1])):
        print(f"  {ct:20s}: {len(lst)}")

    # Stratified sample: up to 55 highest-confidence cells per major type, all rare cells
    selected: list[dict] = []
    for ct, lst in by_type.items():
        lst.sort(key=lambda x: -x["confidence"])
        cap = 55
        selected.extend(lst[:cap])

    print(f"\nSelected {len(selected)} stratified human PBMC cells across {len(by_type)} lineages.")

    embedder = OllamaEmbedder()
    health = embedder.health_check()
    if not health["biomed_available"]:
        raise RuntimeError(f"{BIOMED_MODEL} not available in Ollama!")

    t0 = time.time()
    print(f"Embedding {len(selected)} single-cell profiles via {BIOMED_MODEL}...")
    texts = [c["text"] for c in selected]
    embs = embedder.embed_texts(texts, model=BIOMED_MODEL, batch_size=4, verbose=True)
    print(f"  Embedded {len(selected)} cells in {time.time() - t0:.1f}s | shape={embs.shape}")

    print("Computing 2D UMAP directly on EmbeddingGemma 768-d vectors...")
    reducer = umap.UMAP(n_neighbors=15, min_dist=0.25, metric="cosine", random_state=42)
    coords = reducer.fit_transform(embs)

    cells_meta = []
    for idx, (cell, (x, y)) in enumerate(zip(selected, coords)):
        cells_meta.append(
            {
                "id": idx,
                "barcode": cell["barcode"],
                "cell_type": cell["cell_type"],
                "cell_type_ru": cell["cell_type_ru"],
                "color": cell["color"],
                "n_genes_canonical": cell["n_genes_canonical"],
                "total_umi": cell["total_umi"],
                "top_genes": cell["top_genes"],
                "lineage_markers": cell["lineage_markers"],
                "text_preview": cell["text"][:450] + ("..." if len(cell["text"]) > 450 else ""),
                "umap_x": round(float(x), 4),
                "umap_y": round(float(y), 4),
            }
        )

    np.save(OUT_DIR / "embeddings_pbmc.npy", embs)
    (OUT_DIR / "cells_pbmc.json").write_text(
        json.dumps(cells_meta, ensure_ascii=False, indent=2), encoding="utf-8"
    )
    (OUT_DIR / "marker_panels.json").write_text(
        json.dumps(MARKER_PANELS, ensure_ascii=False, indent=2), encoding="utf-8"
    )
    print(f"\nDemo 3 build complete! Saved {len(cells_meta)} embedded human PBMC cells to {OUT_DIR}")


if __name__ == "__main__":
    main()
