// Shows the Markdown that the model writes: headings, nested lists, tables,
// bold, italic and code. Anything else stays as plain text.
// Model text only ever becomes text nodes, so it can never inject HTML.
(() => {
  const LIST_ITEM = /^(\s*)(?:([-*+•])|(\d{1,3})[.)])\s+(.*)$/;
  const HEADING = /^\s{0,3}(#{1,6})\s+(.+?)\s*#*$/;
  const RULE = /^\s{0,3}([-*_])(?:\s*\1){2,}\s*$/;
  const TABLE_LINE = /^\s*\|.*\|\s*$/;
  const TABLE_DIVIDER = /^\s*\|(?:\s*:?-+:?\s*\|)+\s*$/;
  const INLINE = /(\*\*|__)(?=\S)(.+?)(?<=\S)\1|(`)([^`]+)`|(?<![\p{L}\p{N}*])\*(?=[^\s*])([^*]*[^\s*])\*(?![\p{L}\p{N}*])/gu;

  // "a **b** c" -> ["a ", {tag: "strong", children: ["b"]}, " c"]
  function parseInline(text) {
    const out = [];
    let last = 0;
    for (const m of text.matchAll(INLINE)) {
      if (m.index > last) out.push(text.slice(last, m.index));
      if (m[1]) out.push({ tag: "strong", children: parseInline(m[2]) });
      else if (m[3]) out.push({ tag: "code", children: [m[4]] });
      else out.push({ tag: "em", children: parseInline(m[5]) });
      last = m.index + m[0].length;
    }
    if (last < text.length) out.push(text.slice(last));
    return out;
  }

  // "[2, 4]" -> "[", {cite: 2}, ", ", {cite: 4}, "]". Only numbers that have a quote become links
  function linkCitations(nodes, count) {
    return nodes.flatMap((node) => {
      if (typeof node !== "string") {
        return [node.tag === "code" ? node : { ...node, children: linkCitations(node.children, count) }];
      }
      return node.split(/(\[\d{1,2}(?:\s*[,;–-]\s*\d{1,2})*\])/).flatMap((part, i) => {
        if (i % 2 === 0) return part ? [part] : [];
        return part.split(/(\d+)/).map((piece, j) => {
          const n = Number(piece);
          return j % 2 && n >= 1 && n <= count ? { tag: "a", cite: n, children: [piece] } : piece;
        });
      });
    });
  }

  const splitRow = (line) => line.trim().slice(1, -1).split("|").map((cell) => cell.trim());

  /** citations: how many numbered quotes the text may refer to */
  function parse(source, citations = 0) {
    const lines = String(source ?? "").replace(/\r\n?/g, "\n").replace(/\t/g, "    ").split("\n");
    const blocks = [];
    let paragraph = null;
    let lists = []; // open lists, outermost first: {indent, node}
    let blankBefore = false;

    const row = (tag, cells) => ({
      tag: "tr",
      children: cells.map((cell) => ({ tag, children: parseInline(cell) })),
    });

    for (let i = 0; i < lines.length; i++) {
      const line = lines[i];
      if (!line.trim()) {
        paragraph = null;
        blankBefore = true;
        continue;
      }
      const afterBlank = blankBefore;
      blankBefore = false;

      if (RULE.test(line)) {
        blocks.push({ tag: "hr", children: [] });
        paragraph = null;
        lists = [];
        continue;
      }

      const heading = line.match(HEADING);
      if (heading) {
        blocks.push({ tag: "h3", children: parseInline(heading[2]) });
        paragraph = null;
        lists = [];
        continue;
      }

      if (TABLE_LINE.test(line) && TABLE_DIVIDER.test(lines[i + 1] || "")) {
        const body = [];
        const head = row("th", splitRow(line));
        for (i += 2; i < lines.length && TABLE_LINE.test(lines[i]); i++) body.push(row("td", splitRow(lines[i])));
        i -= 1;
        blocks.push({ tag: "table", children: [{ tag: "thead", children: [head] }, { tag: "tbody", children: body }] });
        paragraph = null;
        lists = [];
        continue;
      }

      const item = line.match(LIST_ITEM);
      if (item) {
        const indent = item[1].length;
        const tag = item[2] ? "ul" : "ol";
        while (lists.length && indent < lists.at(-1).indent) lists.pop();
        let open = lists.at(-1);
        const deeper = open && indent >= open.indent + 2;
        if (!open || deeper || open.node.tag !== tag) {
          if (open && !deeper) lists.pop();
          const node = { tag, children: [] };
          const parent = lists.at(-1);
          (parent ? parent.node.children.at(-1).children : blocks).push(node);
          open = { indent, node };
          lists.push(open);
        }
        const li = { tag: "li", children: parseInline(item[4]) };
        if (tag === "ol") li.value = Number(item[3]); // keep the model's own numbering
        open.node.children.push(li);
        paragraph = null;
        continue;
      }

      // Continuation of the list item above, unless a blank line closed the list
      if (lists.length && (!afterBlank || /^\s{2,}/.test(line))) {
        lists.at(-1).node.children.at(-1).children.push({ tag: "br", children: [] }, ...parseInline(line.trim()));
        continue;
      }
      lists = [];
      if (paragraph) {
        paragraph.children.push({ tag: "br", children: [] }, ...parseInline(line.trim()));
      } else {
        paragraph = { tag: "p", children: parseInline(line.trim()) };
        blocks.push(paragraph);
      }
    }
    return citations ? linkCitations(blocks, citations) : blocks;
  }

  function toDom(node) {
    if (typeof node === "string") return document.createTextNode(node);
    const el = document.createElement(node.tag);
    if (node.value !== undefined) el.value = node.value;
    if (node.cite) {
      el.href = `#hit-${node.cite}`;
      el.className = "cite";
      el.dataset.cite = node.cite;
    }
    el.append(...node.children.map(toDom));
    return el;
  }

  const api = {
    parse,
    render(container, source, citations) {
      container.replaceChildren(...parse(source, citations).map(toDom));
    },
  };
  if (typeof module !== "undefined") module.exports = api; // for the tests
  else window.LikarMarkdown = api;
})();
