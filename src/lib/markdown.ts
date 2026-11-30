function escapeHtml(text: string): string {
  return text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

/** Inline formatting on already-escaped text. Code spans are protected from other rules. */
function renderInline(escaped: string): string {
  const codeSpans: string[] = [];
  let out = escaped.replace(/`([^`]+)`/g, (_m, code: string) => {
    codeSpans.push(`<code>${code}</code>`);
    return `\u0000${codeSpans.length - 1}\u0000`;
  });

  out = out
    .replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>")
    .replace(/(^|[^*])\*([^*\s][^*]*)\*/g, "$1<em>$2</em>")
    .replace(/~~([^~]+)~~/g, "<del>$1</del>")
    .replace(
      /\[([^\]]+)\]\((https?:\/\/[^\s)]+)\)/g,
      '<a href="$2" target="_blank" rel="noopener noreferrer">$1</a>',
    );

  return out.replace(/\u0000(\d+)\u0000/g, (_m, i: string) => codeSpans[Number(i)]);
}

type ListKind = "ul" | "ol" | null;

/** Safe, lightweight Markdown-to-HTML renderer (escapes raw HTML before formatting). */
export function renderMarkdown(md: string): string {
  const lines = md.replace(/\r\n/g, "\n").split("\n");
  const out: string[] = [];
  let inCode = false;
  let list: ListKind = null;

  const openList = (kind: Exclude<ListKind, null>) => {
    if (list === kind) return;
    closeList();
    out.push(`<${kind}>`);
    list = kind;
  };
  const closeList = () => {
    if (list) {
      out.push(`</${list}>`);
      list = null;
    }
  };

  for (const rawLine of lines) {
    if (rawLine.trim().startsWith("```")) {
      closeList();
      out.push(inCode ? "</code></pre>" : "<pre><code>");
      inCode = !inCode;
      continue;
    }

    if (inCode) {
      out.push(`${escapeHtml(rawLine)}\n`);
      continue;
    }

    const line = rawLine.trim();
    if (!line) {
      closeList();
      continue;
    }

    const heading = /^(#{1,3})\s+(.*)$/.exec(line);
    const task = /^[-*]\s+\[([ xX])\]\s+(.*)$/.exec(line);
    const bullet = /^[-*]\s+(.*)$/.exec(line);
    const ordered = /^\d+[.)]\s+(.*)$/.exec(line);

    if (heading) {
      closeList();
      const level = heading[1].length;
      out.push(`<h${level}>${renderInline(escapeHtml(heading[2]))}</h${level}>`);
    } else if (/^(-{3,}|\*{3,})$/.test(line)) {
      closeList();
      out.push("<hr />");
    } else if (line.startsWith(">")) {
      closeList();
      out.push(`<blockquote>${renderInline(escapeHtml(line.replace(/^>\s?/, "")))}</blockquote>`);
    } else if (task) {
      openList("ul");
      const done = task[1].toLowerCase() === "x";
      out.push(
        `<li class="task${done ? " done" : ""}"><span class="md-check${done ? " checked" : ""}"></span><span>${renderInline(escapeHtml(task[2]))}</span></li>`,
      );
    } else if (bullet) {
      openList("ul");
      out.push(`<li>${renderInline(escapeHtml(bullet[1]))}</li>`);
    } else if (ordered) {
      openList("ol");
      out.push(`<li>${renderInline(escapeHtml(ordered[1]))}</li>`);
    } else {
      closeList();
      out.push(`<p>${renderInline(escapeHtml(line))}</p>`);
    }
  }

  closeList();
  if (inCode) out.push("</code></pre>");
  return out.join("\n");
}

/** One-line plain-text preview of a Markdown body, for list rows. */
export function plainPreview(md: string, maxLen = 120): string {
  const text = md
    .replace(/```[\s\S]*?(```|$)/g, " ")
    .replace(/^#{1,6}\s+/gm, "")
    .replace(/^[-*]\s+\[[ xX]\]\s+/gm, "")
    .replace(/^[-*>]\s+/gm, "")
    .replace(/^\d+[.)]\s+/gm, "")
    .replace(/\[([^\]]+)\]\([^)]+\)/g, "$1")
    .replace(/[*_~`]/g, "")
    .replace(/\s+/g, " ")
    .trim();
  return text.length > maxLen ? `${text.slice(0, maxLen).trimEnd()}...` : text;
}
