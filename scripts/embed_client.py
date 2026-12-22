"""Local Ollama embedding client for EmbeddingGemma for Biomedicine (text + image) and BGE-M3."""

from __future__ import annotations

import base64
from pathlib import Path
from typing import Iterable

import numpy as np
import requests

OLLAMA_URL = "http://127.0.0.1:11434/api/embed"
OLLAMA_CHAT_URL = "http://127.0.0.1:11434/api/chat"
BIOMED_MODEL = "embeddinggemma-biomed"
BASELINE_MODEL = "bge-m3"
GEN_MODEL = "medgemma2"

# Official Google EmbeddingGemma for Biomedicine query prefixes
# (from Google-Health/embeddinggemma-biomed/notebooks/clinical_guideline_retrieval.ipynb)
PREFIXES = {
    "clinical_guideline": "task: clinical guideline | query: ",
    "diagnosis_workup": "task: diagnosis and workup | query: ",
    "treatment_plan": "task: treatment plan | query: ",
    "search_result": "task: search result | query: ",
    "classification": "task: classification | query: ",
    "none": "",
}


def l2_normalize(arr: np.ndarray) -> np.ndarray:
    """L2-normalize 1D or 2D float32 array."""
    arr = np.asarray(arr, dtype=np.float32)
    if arr.ndim == 1:
        norm = float(np.linalg.norm(arr))
        return arr / max(norm, 1e-12)
    norms = np.linalg.norm(arr, axis=1, keepdims=True)
    return arr / np.maximum(norms, 1e-12)


def truncate_mrl(arr: np.ndarray, dim: int) -> np.ndarray:
    """Matryoshka Representation Learning (MRL) truncation + re-normalization."""
    arr = np.asarray(arr, dtype=np.float32)
    if dim >= arr.shape[-1]:
        return l2_normalize(arr)
    if arr.ndim == 1:
        return l2_normalize(arr[:dim])
    return l2_normalize(arr[:, :dim])


class OllamaEmbedder:
    """Offline-capable local client for Ollama /api/embed."""

    def __init__(self, base_url: str = OLLAMA_URL, timeout: int = 120):
        self.base_url = base_url
        self.timeout = timeout
        self.session = requests.Session()

    def embed_texts(
        self,
        texts: list[str],
        model: str = BIOMED_MODEL,
        batch_size: int = 16,
        verbose: bool = False,
    ) -> np.ndarray:
        """Embed a list of strings in batches and return L2-normalized float32 vectors."""
        all_vecs: list[list[float]] = []
        total = len(texts)
        for i in range(0, total, batch_size):
            batch = texts[i : i + batch_size]
            resp = self.session.post(
                self.base_url,
                json={"model": model, "input": batch},
                timeout=self.timeout,
            )
            resp.raise_for_status()
            data = resp.json()
            all_vecs.extend(data["embeddings"])
            if verbose and (len(all_vecs) % (batch_size * 4) == 0 or len(all_vecs) == total):
                print(f"    embedded {len(all_vecs)}/{total} texts", flush=True)
        return l2_normalize(np.array(all_vecs, dtype=np.float32))

    def embed_text(self, text: str, model: str = BIOMED_MODEL) -> np.ndarray:
        return self.embed_texts([text], model=model, batch_size=1)[0]

    def embed_image_bytes(
        self,
        image_bytes: bytes,
        text: str | None = None,
        model: str = BIOMED_MODEL,
    ) -> np.ndarray:
        """Embed a single image (or image + optional text) into the shared 768-d space."""
        b64 = base64.b64encode(image_bytes).decode("ascii")
        item: dict[str, str] = {"image": b64}
        if text:
            item["text"] = text
        resp = self.session.post(
            self.base_url,
            json={"model": model, "input": [item]},
            timeout=self.timeout,
        )
        resp.raise_for_status()
        vec = resp.json()["embeddings"][0]
        return l2_normalize(np.array(vec, dtype=np.float32))

    def embed_image_files(
        self,
        paths: Iterable[str | Path],
        model: str = BIOMED_MODEL,
        batch_size: int = 4,
        verbose: bool = True,
    ) -> np.ndarray:
        """Embed multiple image files in batches."""
        path_list = [Path(p) for p in paths]
        total = len(path_list)
        all_vecs: list[list[float]] = []
        for i in range(0, total, batch_size):
            batch_items = [
                {"image": base64.b64encode(p.read_bytes()).decode("ascii")}
                for p in path_list[i : i + batch_size]
            ]
            resp = self.session.post(
                self.base_url,
                json={"model": model, "input": batch_items},
                timeout=self.timeout,
            )
            resp.raise_for_status()
            all_vecs.extend(resp.json()["embeddings"])
            if verbose and (len(all_vecs) % 24 == 0 or len(all_vecs) == total):
                print(f"    embedded {len(all_vecs)}/{total} images", flush=True)
        return l2_normalize(np.array(all_vecs, dtype=np.float32))

    def chat(
        self,
        messages: list[dict],
        model: str = GEN_MODEL,
        temperature: float = 0.2,
        num_predict: int = 850,
        think: bool = False,
    ) -> dict:
        """Call local Ollama /api/chat (text or multimodal with base64 images)."""
        resp = self.session.post(
            OLLAMA_CHAT_URL,
            json={
                "model": model,
                "messages": messages,
                "stream": False,
                "think": think,
                "options": {
                    "temperature": temperature,
                    "num_predict": num_predict,
                },
            },
            timeout=180,
        )
        resp.raise_for_status()
        return resp.json()

    def health_check(self) -> dict[str, bool]:
        """Check available local Ollama models."""
        try:
            r = self.session.get("http://127.0.0.1:11434/api/tags", timeout=5)
            r.raise_for_status()
            names = [m["name"].split(":")[0] for m in r.json().get("models", [])]
            return {
                "ollama_running": True,
                "biomed_available": BIOMED_MODEL in names,
                "baseline_available": BASELINE_MODEL in names,
                "medgemma2_available": GEN_MODEL in names,
            }
        except Exception:
            return {
                "ollama_running": False,
                "biomed_available": False,
                "baseline_available": False,
                "medgemma2_available": False,
            }
