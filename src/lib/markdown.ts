function escapeHtml(text: string): string {
  return text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

function renderInline(escaped: string): string {
  return escaped
    .replace(/`([^`]+)`/g, "<code>$1</code>")
    .replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>")
    .replace(/\*([^*]+)\*/g, "<em>$1</em>")
    .replace(
      /\[([^\]]+)\]\((https?:\/\/[^\s)]+)\)/g,
      '<a href="$2" target="_blank" rel="noopener noreferrer">$1</a>',
    );
}

/** Safe, lightweight Markdown-to-HTML renderer (escapes raw HTML before formatting). */
export function renderMarkdown(md: string): string {
  const lines = md.replace(/\r\n/g, "\n").split("\n");
  const out: string[] = [];
  let inCode = false;
  let inList = false;

  const closeList = () => {
    if (inList) {
      out.push("</ul>");
      inList = false;
    }
  };

  for (const rawLine of lines) {
    if (rawLine.trim().startsWith("```")) {
      closeList();
      if (!inCode) {
        inCode = true;
        out.push("<pre><code>");
      } else {
        inCode = false;
        out.push("</code></pre>");
      }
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

    if (line.startsWith("### ")) {
      closeList();
      out.push(`<h3>${renderInline(escapeHtml(line.slice(4)))}</h3>`);
    } else if (line.startsWith("## ")) {
      closeList();
      out.push(`<h2>${renderInline(escapeHtml(line.slice(3)))}</h2>`);
    } else if (line.startsWith("# ")) {
      closeList();
      out.push(`<h1>${renderInline(escapeHtml(line.slice(2)))}</h1>`);
    } else if (line.startsWith("> ")) {
      closeList();
      out.push(`<blockquote>${renderInline(escapeHtml(line.slice(2)))}</blockquote>`);
    } else if (line.startsWith("- [x] ") || line.startsWith("- [X] ")) {
      if (!inList) {
        out.push("<ul>");
        inList = true;
      }
      out.push(`<li>☑ ${renderInline(escapeHtml(line.slice(6)))}</li>`);
    } else if (line.startsWith("- [ ] ")) {
      if (!inList) {
        out.push("<ul>");
        inList = true;
      }
      out.push(`<li>☐ ${renderInline(escapeHtml(line.slice(6)))}</li>`);
    } else if (line.startsWith("- ") || line.startsWith("* ")) {
      if (!inList) {
        out.push("<ul>");
        inList = true;
      }
      out.push(`<li>${renderInline(escapeHtml(line.slice(2)))}</li>`);
    } else {
      closeList();
      out.push(`<p>${renderInline(escapeHtml(line))}</p>`);
    }
  }

  closeList();
  if (inCode) out.push("</code></pre>");
  return out.join("\n");
}
