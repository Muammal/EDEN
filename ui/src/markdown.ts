import DOMPurify from "dompurify";
import { marked } from "marked";
import type { Source } from "./eden.svelte";

/** The sources of the answer that is being drawn. */
let sources: Source[] = [];

const safe = (text: string) => text.replace(/[&<>"]/g, (c) => `&#${c.charCodeAt(0)};`);

marked.use({
  gfm: true,
  breaks: true,
  extensions: [
    {
      // The number of a source, such as [2] or [1, 3], becomes a link to it.
      name: "cite",
      level: "inline",
      start: (text: string) => text.match(/\s?\[\d/)?.index,
      tokenizer(text: string) {
        const found = /^\s?\[(\d{1,2}(?:, ?\d{1,2})*)\](?![(:\[]\D)/.exec(text);
        const numbers = found?.[1].split(",").map(Number) ?? [];
        if (!found || !numbers.every((n) => sources[n - 1])) return undefined;
        return { type: "cite", raw: found[0], numbers };
      },
      renderer: (token) =>
        (token.numbers as number[]).map((n) => `<sup><a href="${safe(sources[n - 1].url)}" title="${safe(sources[n - 1].title)}">${n}</a></sup>`).join(""),
    },
  ],
});

/** Answers can contain text from web pages, so only harmless formatting gets through. */
export function render(text: string, from: Source[] = []) {
  sources = from;
  const html = marked.parse(text.replace(/\s*【[^】]*】/g, ""), { async: false });
  return DOMPurify.sanitize(html, {
    ALLOWED_TAGS: [
      "p", "br", "strong", "em", "del", "code", "pre", "blockquote", "hr", "a", "ul", "ol", "li", "sup",
      "h1", "h2", "h3", "h4", "h5", "h6", "table", "thead", "tbody", "tr", "th", "td",
    ],
    ALLOWED_ATTR: ["href", "start", "title"],
    ALLOWED_URI_REGEXP: /^https?:/i,
  });
}
