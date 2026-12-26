const test = require("node:test");
const assert = require("node:assert/strict");
const { parse } = require("../ui/markdown.js");

const html = (nodes) =>
  nodes
    .map((n) =>
      typeof n === "string"
        ? n
        : `<${n.tag}${n.value !== undefined ? ` ${n.value}` : ""}>${html(n.children)}</${n.tag}>`)
    .join("");
const md = (text) => html(parse(text));

test("numbered list with nested bullets, as MedGemma writes it", () => {
  assert.equal(
    md("1. **Risk:** text [4].\n2. **Tools:**\n    * one [6].\n    * **FRAX** two\n3. three"),
    "<ol><li 1><strong>Risk:</strong> text [4].</li>" +
      "<li 2><strong>Tools:</strong><ul><li>one [6].</li><li><strong>FRAX</strong> two</li></ul></li>" +
      "<li 3>three</li></ol>");
});

test("numbering survives a paragraph between items", () => {
  assert.equal(md("1. a\n\ntext\n\n2. b"), "<ol><li 1>a</li></ol><p>text</p><ol><li 2>b</li></ol>");
});

test("blank lines between items keep one list", () => {
  assert.equal(md("1. a\n\n2. b"), "<ol><li 1>a</li><li 2>b</li></ol>");
});

test("headings, rules and paragraphs", () => {
  assert.equal(md("## Title\nline one\nline two\n\n---\nend"),
    "<h3>Title</h3><p>line one<br></br>line two</p><hr></hr><p>end</p>");
});

test("tables", () => {
  assert.equal(md("| A | B |\n|---|:-:|\n| 1 | **2** |"),
    "<table><thead><tr><th>A</th><th>B</th></tr></thead><tbody><tr><td>1</td><td><strong>2</strong></td></tr></tbody></table>");
});

test("medical text with asterisks and underscores is left alone", () => {
  for (const s of ["HLA-A*02:01 and HLA-B*07:02", "5 * 3 * 2", "a_b_c", "**not closed", "p < 0.05 * trend"]) {
    assert.equal(md(s), `<p>${s}</p>`);
  }
});

test("HTML from the model stays text", () => {
  assert.deepEqual(parse("<img src=x onerror=alert(1)>"), [{ tag: "p", children: ["<img src=x onerror=alert(1)>"] }]);
});
