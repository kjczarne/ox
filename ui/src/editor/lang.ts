// The Markdown language as Ox configures it (also used for embedded notes).

import { markdown, markdownLanguage } from "@codemirror/lang-markdown";
import { LanguageDescription } from "@codemirror/language";
import { languages } from "@codemirror/language-data";
import { obsidianMarkdown } from "./mdext";

/** Code-block languages from Obsidian plugins that are really another language. */
const CODE_ALIASES: Record<string, string> = { dataviewjs: "javascript", "js-engine": "javascript", sh: "shell", zsh: "shell", query: "sql" };

function codeLanguage(info: string) {
  const name = info.trim().split(/\s/)[0].toLowerCase();
  return LanguageDescription.matchLanguageName(languages, CODE_ALIASES[name] ?? name, true);
}

export function markdownSupport() {
  return markdown({ base: markdownLanguage, codeLanguages: codeLanguage, extensions: [obsidianMarkdown], addKeymap: true });
}
