/**
 * A Medusa — limpa HTML que vem de fora (descrições e requisitos da Steam, extratos da Wikipédia,
 * notas de versão) antes de ir para `dangerouslySetInnerHTML`.
 *
 * Mantém só formatação (parágrafos, listas, negrito, links, imagens…). Remove scripts, iframes,
 * formulários, estilos, atributos de evento (onclick, onerror…) e links/imagens com esquemas que não
 * sejam http(s)/mailto/data de imagem. Roda só no navegador (usa DOMParser).
 */
const ALLOWED_TAGS = new Set([
  "a", "abbr", "b", "blockquote", "br", "code", "div", "em", "h1", "h2", "h3", "h4", "h5", "h6",
  "hr", "i", "img", "li", "ol", "p", "pre", "s", "small", "span", "strong", "sub", "sup", "table",
  "tbody", "td", "th", "thead", "tr", "u", "ul", "strike", "figure", "figcaption", "video", "source",
]);
const DROP_WITH_CONTENT = new Set([
  "script", "style", "iframe", "frame", "frameset", "object", "embed", "form", "input", "button",
  "textarea", "select", "link", "meta", "base", "svg", "math", "template", "noscript",
]);
const ALLOWED_ATTRS = new Set([
  "href", "src", "alt", "title", "class", "width", "height", "colspan", "rowspan", "target",
  "rel", "type", "poster", "loop", "muted", "autoplay", "playsinline", "controls",
]);

function safeUrl(value: string, forImage: boolean): boolean {
  const v = value.trim().toLowerCase();
  if (v.startsWith("http://") || v.startsWith("https://") || v.startsWith("//")) return true;
  if (!forImage && v.startsWith("mailto:")) return true;
  if (forImage && /^data:image\/(png|jpe?g|gif|webp);/.test(v)) return true;
  return false;
}

export function sanitizeRichHtml(html: string | null | undefined): string {
  if (!html) return "";
  const Parser = (globalThis as { DOMParser?: { new (): { parseFromString(s: string, t: string): any } } }).DOMParser;
  if (!Parser) return "";
  const doc = new Parser().parseFromString(`<body>${html}</body>`, "text/html");

  const clean = (node: any) => {
    for (const child of Array.from(node.childNodes) as any[]) {
      if (child.nodeType === 8) {
        child.remove();
        continue;
      }
      if (child.nodeType !== 1) continue;
      const tag = String(child.tagName).toLowerCase();
      if (DROP_WITH_CONTENT.has(tag)) {
        child.remove();
        continue;
      }
      if (!ALLOWED_TAGS.has(tag)) {
        clean(child);
        child.replaceWith(...Array.from(child.childNodes));
        continue;
      }
      for (const attr of Array.from(child.attributes) as any[]) {
        const name = String(attr.name).toLowerCase();
        if (!ALLOWED_ATTRS.has(name)) {
          child.removeAttribute(attr.name);
        } else if ((name === "href" || name === "src" || name === "poster") && !safeUrl(attr.value, name !== "href")) {
          child.removeAttribute(attr.name);
        }
      }
      if (tag === "a") {
        child.setAttribute("target", "_blank");
        child.setAttribute("rel", "noopener noreferrer");
      }
      if (tag === "img" || tag === "video" || tag === "source") child.setAttribute("referrerpolicy", "no-referrer");
      clean(child);
    }
  };

  clean(doc.body);
  return doc.body.innerHTML;
}
