// Builds the list of specialty sets that installed applications download (see src-tauri/src/catalog.rs).
//   node desktop/scripts/make_catalog.mjs <folder with ready .vec files> <output folder>
// Raise "revision" in packs/index.json with every change of the sets. The workflow packs.yml signs
// the list and uploads the output folder to the release "packs".
// vectors.sha256 names the files we computed ourselves: the release can be changed without a commit,
// so other files from there must not get our signature. After computing new ones:
//   (cd <folder> && shasum -a 256 *.vec) > desktop/scripts/vectors.sha256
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

// The list published before lies in the same folder. Applications ignore changes without a new revision.
const published = path.join(readyDir, "catalog.json");
if (fs.existsSync(published)) {
  const old = JSON.parse(fs.readFileSync(published, "utf8"));
  const changed = JSON.stringify(old.packs) !== JSON.stringify(packs);
  if (index.revision < old.revision || (changed && index.revision === old.revision)) {
    throw new Error(`raise "revision" in packs/index.json: revision ${old.revision} is already published`);
  }
}

fs.mkdirSync(outDir, { recursive: true });
const sums = fs.readFileSync(path.join(import.meta.dirname, "vectors.sha256"), "utf8").trim().split("\n");
const ours = new Map(sums.map((line) => line.split(/\s+/).reverse()));
const known = new Set(packs.map((p) => p.pack_id));
const ready = [];
const vectors = [packsDir, readyDir].flatMap((dir) => fs.readdirSync(dir).map((f) => path.join(dir, f)));
for (const source of vectors.filter((f) => f.endsWith(".vec")).sort()) {
  const file = path.basename(source);
  if (!known.has(file.split(".")[0])) throw new Error(`${file}: no such set`);
  const bytes = fs.readFileSync(source);
  const sha256 = createHash("sha256").update(bytes).digest("hex");
  if (ours.get(file) !== sha256) throw new Error(`${file} is not the one in vectors.sha256`);
  fs.writeFileSync(path.join(outDir, file), bytes);
  ready.push({ file, sha256 });
}

fs.writeFileSync(path.join(outDir, "catalog.json"), JSON.stringify({ format: 1, revision: index.revision, packs, ready }));
const without = [...known].filter((id) => ready.filter((r) => r.file.startsWith(`${id}.`)).length < 2);
console.log(`revision ${index.revision}: ${packs.length} sets, ${ready.length} files with vectors`);
if (without.length) console.log(`computed on the user's computer, no file for both model builds: ${without.join(", ")}`);
