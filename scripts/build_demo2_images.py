"""Build Demo 2: Multimodal Medical Image Search + Few-Shot Linear Probe.

Downloads crisp 128x128 medical images from MedMNIST+ across 3 modalities relevant
to hematology-oncology & HSCT:
  - BloodMNIST (peripheral blood cell microscopy, 8 hematology classes)
  - DermaMNIST (dermatology/dermoscopy, 7 lesion classes — models skin GvHD archive)
  - PneumoniaMNIST (chest X-rays, normal vs pneumonia — models post-HSCT pulmonary infiltrates)

Embeds all images locally via Ollama `embeddinggemma-biomed` vision encoder and
precomputes 2D UMAP projections for interactive visualization.
"""

from __future__ import annotations

import json
import sys
import time
from collections import defaultdict
from pathlib import Path

import medmnist
import numpy as np
import umap
from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parent))
from embed_client import BIOMED_MODEL, OllamaEmbedder

OUT_DIR = Path(__file__).resolve().parent.parent / "data" / "images"
RAW_DIR = OUT_DIR / "raw_medmnist"
FILES_DIR = OUT_DIR / "files"

MODALITY_SPECS = [
    {
        "key": "blood",
        "title_ru": "Клетки крови (BloodMNIST — микроскопия)",
        "cls": medmnist.BloodMNIST,
        "size": 128,
        "per_class": 25,
        "labels_ru": {
            "0": "Базофил (Basophil)",
            "1": "Эозинофил (Eosinophil)",
            "2": "Эритробласт (Erythroblast)",
            "3": "Незрелые гранулоциты (Immature granulocytes)",
            "4": "Лимфоцит (Lymphocyte)",
            "5": "Моноцит (Monocyte)",
            "6": "Нейтрофил (Neutrophil)",
            "7": "Тромбоцит (Platelet)",
        },
        "labels_en": {
            "0": "basophil",
            "1": "eosinophil",
            "2": "erythroblast",
            "3": "immature granulocyte (myelocyte, metamyelocyte, promyelocyte)",
            "4": "lymphocyte",
            "5": "monocyte",
            "6": "neutrophil",
            "7": "platelet",
        },
    },
    {
        "key": "cxr",
        "title_ru": "Рентген грудной клетки (PneumoniaMNIST — CXR)",
        "cls": medmnist.PneumoniaMNIST,
        "size": 128,
        "per_class": 50,
        "labels_ru": {
            "0": "Норма (Normal CXR)",
            "1": "Пневмония / инфильтрат (Pneumonia)",
        },
        "labels_en": {
            "0": "normal chest x-ray",
            "1": "pneumonia pulmonary infiltrate chest x-ray",
        },
    },
    {
        "key": "derma",
        "title_ru": "Дерматология (DermaMNIST — дерматоскопия)",
        "cls": medmnist.DermaMNIST,
        "size": 64,
        "per_class": 18,
        "labels_ru": {
            "0": "Актинический кератоз / карцинома in situ",
            "1": "Базальноклеточная карцинома (BCC)",
            "2": "Доброкачественный кератоз",
            "3": "Дерматофиброма",
            "4": "Меланома",
            "5": "Меланоцитарный невус",
            "6": "Сосудистое поражение кожи",
        },
        "labels_en": {
            "0": "actinic keratosis intraepithelial carcinoma skin lesion",
            "1": "basal cell carcinoma skin lesion",
            "2": "benign keratosis skin lesion",
            "3": "dermatofibroma skin lesion",
            "4": "melanoma pigmented skin lesion",
            "5": "melanocytic nevus mole skin lesion",
            "6": "vascular skin lesion erythema",
        },
    },
]


def prepare_modality(spec: dict, embedder: OllamaEmbedder) -> list[dict]:
    key = spec["key"]
    mod_dir = FILES_DIR / key
    mod_dir.mkdir(parents=True, exist_ok=True)
    RAW_DIR.mkdir(parents=True, exist_ok=True)

    print(f"\n=== Modality: {key} ({spec['title_ru']}) ===")
    # Use test split (and val split if a rare class needs more samples)
    img_size = spec["size"]
    ds_test = spec["cls"](split="test", size=img_size, download=True, root=str(RAW_DIR))
    ds_val = spec["cls"](split="val", size=img_size, download=True, root=str(RAW_DIR))

    per_class = spec["per_class"]
    buckets: dict[str, list[Image.Image]] = defaultdict(list)

    for ds in (ds_test, ds_val):
        for i in range(len(ds)):
            img, label_arr = ds[i]
            lbl = str(int(label_arr.item() if hasattr(label_arr, "item") else label_arr[0]))
            if len(buckets[lbl]) < per_class:
                if img.mode != "RGB":
                    img = img.convert("RGB")
                buckets[lbl].append(img)

    items: list[dict] = []
    file_paths: list[Path] = []
    for lbl in sorted(buckets.keys(), key=lambda x: int(x)):
        for j, img in enumerate(buckets[lbl]):
            fname = f"{key}_c{lbl}_{j:03d}.png"
            fpath = mod_dir / fname
            img.save(fpath, format="PNG")
            file_paths.append(fpath)
            items.append(
                {
                    "id": f"{key}_{len(items)}",
                    "modality": key,
                    "label_id": int(lbl),
                    "label_ru": spec["labels_ru"][lbl],
                    "label_en": spec["labels_en"][lbl],
                    "rel_path": f"files/{key}/{fname}",
                }
            )

    print(f"  Saved {len(items)} images across {len(buckets)} classes. Embedding via {BIOMED_MODEL}...")
    t0 = time.time()
    embs = embedder.embed_image_files(file_paths, model=BIOMED_MODEL, batch_size=4, verbose=True)
    print(f"  Embedded {len(items)} images in {time.time() - t0:.1f}s | shape={embs.shape}")

    # Compute 2D UMAP for interactive visualization
    reducer = umap.UMAP(n_neighbors=15, min_dist=0.25, metric="cosine", random_state=42)
    coords = reducer.fit_transform(embs)
    for item, (x, y) in zip(items, coords):
        item["umap_x"] = round(float(x), 4)
        item["umap_y"] = round(float(y), 4)

    np.save(OUT_DIR / f"embeddings_{key}.npy", embs)
    (OUT_DIR / f"metadata_{key}.json").write_text(
        json.dumps(items, ensure_ascii=False, indent=2), encoding="utf-8"
    )
    return items


def main() -> None:
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    embedder = OllamaEmbedder()
    health = embedder.health_check()
    if not health["biomed_available"]:
        raise RuntimeError(f"{BIOMED_MODEL} not available in Ollama!")

    summary = []
    for spec in MODALITY_SPECS:
        items = prepare_modality(spec, embedder)
        summary.append(
            {
                "key": spec["key"],
                "title_ru": spec["title_ru"],
                "n_images": len(items),
                "classes": [
                    {
                        "id": int(k),
                        "label_ru": spec["labels_ru"][k],
                        "label_en": spec["labels_en"][k],
                    }
                    for k in sorted(spec["labels_ru"].keys(), key=int)
                ],
            }
        )

    (OUT_DIR / "summary.json").write_text(json.dumps(summary, ensure_ascii=False, indent=2), encoding="utf-8")
    print("\nDemo 2 build complete!")


if __name__ == "__main__":
    main()
