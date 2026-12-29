// Builds the list of specialty sets that installed applications download (see src-tauri/src/catalog.rs).
//   node desktop/scripts/make_catalog.mjs <folder with ready .vec files> <output folder>
// Raise "revision" in packs/index.json with every change of the sets. Then sign the list with the
// key of the application updates (npx tauri signer sign <output folder>/catalog.json) and upload
// the whole output folder to the release "packs".
import fs from "node:fs";
import path from "node:path";
import { createHash } from "node:crypto";

const [, , readyDir, outDir] = process.argv;
if (!outDir) throw new Error("usage: make_catalog.mjs <ready folder> <output folder>");
const packsDir = path.join(import.meta.dirname, "..", "..", "packs");
const json = (file) => JSON.parse(fs.readFileSync(path.join(packsDir, file), "utf8"));

const index = json("index.json");
const packs = index.packs.map((p) => {
  const pack = json(p.file);
  if (pack.pack_id !== p.pack_id || pack.documents.length !== p.doc_count) {
    throw new Error(`packs/index.json does not match packs/${p.file}`);
  }
  return pack;
});

fs.mkdirSync(outDir, { recursive: true });
const known = new Set(packs.map((p) => p.pack_id));
const ready = [];
const vectors = [packsDir, readyDir].flatMap((dir) => fs.readdirSync(dir).map((f) => path.join(dir, f)));
for (const source of vectors.filter((f) => f.endsWith(".vec")).sort()) {
  const file = path.basename(source);
  if (!known.has(file.split(".")[0])) throw new Error(`${file}: no such set`);
  const bytes = fs.readFileSync(source);
  fs.writeFileSync(path.join(outDir, file), bytes);
  ready.push({ file, sha256: createHash("sha256").update(bytes).digest("hex") });
}

fs.writeFileSync(path.join(outDir, "catalog.json"), JSON.stringify({ format: 1, revision: index.revision, packs, ready }));
const without = [...known].filter((id) => ready.filter((r) => r.file.startsWith(`${id}.`)).length < 2);
console.log(`revision ${index.revision}: ${packs.length} sets, ${ready.length} files with vectors`);
if (without.length) console.log(`computed on the user's computer, no file for both model builds: ${without.join(", ")}`);
