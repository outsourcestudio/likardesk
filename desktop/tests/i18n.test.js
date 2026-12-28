// Every string of the interface must exist in every language.
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const root = path.join(__dirname, "..");
const read = (...p) => fs.readFileSync(path.join(root, ...p), "utf8");
const app = read("ui", "app.js");
const html = read("ui", "index.html");
const rustDir = path.join(root, "src-tauri", "src");
const rust = fs.readdirSync(rustDir).map((f) => read("src-tauri", "src", f)).join("\n");

const window = {};
vm.runInNewContext(read("ui", "i18n.js"), { window, document: { documentElement: {} }, navigator: {} });
const { LANGUAGES, dictionary } = window.LikarDeskI18n;
const en = dictionary("en");
const translated = LANGUAGES.map((l) => l.code).filter((code) => code !== "en");

const placeholders = (s) => (s.match(/\{\w+\}/g) || []).sort().join();
// Sizes such as 7.5 GB everywhere; in the nutrition calculator every number and GMFCS level
const numbers = (key, s) => {
  const text = s.replace(/\{\w+\}/g, "").replace(/(\d),(\d)/g, "$1.$2");
  return text.match(key.startsWith("calc_") ? /\d+(?:\.\d+)?|\b[IV]+\b/g : /\d+\.\d+/g) || [];
};

for (const code of translated) {
  test(`${code}: complete, with the same placeholders and numbers as English`, () => {
    const strings = dictionary(code);
    assert.deepEqual(Object.keys(strings).sort(), Object.keys(en).sort());
    for (const [key, text] of Object.entries(strings)) {
      assert.ok(text.trim(), key);
      assert.equal(placeholders(text), placeholders(en[key]), key);
      const own = numbers(key, text);
      assert.deepEqual(numbers(key, en[key]).filter((n) => !own.includes(n)), [], `${key}: ${text}`);
    }
  });
}

test("every key in use exists", () => {
  const used = [
    ...app.matchAll(/i18n\.t\(\s*"(\w+)"/g),
    ...app.matchAll(/"((?:answer_title|btn|guard|seg|tab)_\w+)"/g),
    ...html.matchAll(/data-i18n(?:-\w+)?="(\w+)"/g),
    ...rust.matchAll(/UiText::new\("(\w+)"\)/g),
    ...rust.matchAll(/"((?:hw_advice|engine_note)_\w+)"/g),
  ].map((m) => m[1]);
  assert.ok(used.length > 200);
  assert.deepEqual([...new Set(used)].filter((key) => !(key in en)), []);
});

test("the download button can name another model", () => {
  for (const { code } of LANGUAGES) {
    assert.match(dictionary(code).btn_download_gen, /^[^(（]*medgemma2[^(（]*[(（][^)）]+[)）]$/, code);
  }
});

test("every preset has a translated name", () => {
  const { packs } = JSON.parse(fs.readFileSync(path.join(root, "..", "packs", "index.json"), "utf8"));
  assert.deepEqual(packs.map((p) => `pack_${p.pack_id}`).filter((key) => !(key in en)), []);
});

test("the core sends no sentences in a national alphabet", () => {
  // Words of the dose filter, the name matcher and the follow-up rules are data, not interface text
  const data = ["dose_guard.rs", "name_match.rs", "followup.rs", "plain_math.rs"];
  for (const file of fs.readdirSync(rustDir).filter((f) => !data.includes(f))) {
    const code = read("src-tauri", "src", file).split("#[cfg(test)]")[0].replace(/\/\/.*$/gm, "");
    assert.doesNotMatch(code, /[\u0400-\u04ff]/, file);
  }
});
