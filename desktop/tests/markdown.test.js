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

test("[n] becomes a link to quote n", () => {
  const cites = (text, count) => {
    const found = [];
    const walk = (nodes) => nodes.forEach((n) => {
      if (typeof n === "string") return;
      if (n.cite) found.push(n.cite);
      walk(n.children);
    });
    walk(parse(text, count));
    return found;
  };
  assert.deepEqual(cites("a [5].\n* **b [2, 4]** and [1–3]", 6), [5, 2, 4, 1, 3]);
  assert.deepEqual(cites("[7] [0] [2021] [Kawasaki 1] `[1]` pH 7", 6), []);
  assert.deepEqual(cites("a [1]", 0), []);
  assert.equal(html(parse("x [2, 9] y", 6)), "<p>x [<a>2</a>, 9] y</p>");
});
