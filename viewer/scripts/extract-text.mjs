// Collects every text the app itself shows, so the interface can be translated without ever
// touching text that came from the documentation. Run it after texts change:
//   node scripts/extract-text.mjs          writes src/language/strings/catalog.json
//   node scripts/extract-text.mjs --check  fails when the file is out of date
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { join, relative, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const ts = createRequire(import.meta.url)('typescript');
const root = fileURLToPath(new URL('../src/', import.meta.url));
const output = join(root, 'language', 'strings', 'catalog.json');
const SKIPPED = /(^|[\\/])(retired|dev|inspect|strings|sim|gizmos|icons|language)([\\/]|$)|DevInspect|webcode|\.test\.|\.d\.ts$/i;

// Values with these names are never read by a person.
const SILENT = new Set(['className', 'class', 'style', 'id', 'key', 'type', 'role', 'htmlFor', 'viewBox', 'd', 'fill', 'stroke', 'transform', 'xmlns', 'rel', 'target', 'href', 'src', 'icon', 'kind', 'mode', 'section', 'code', 'command', 'commandId', 'event', 'width', 'height', 'background', 'color', 'fontFamily', 'gridTemplateColumns', 'transition', 'animation', 'boxShadow', 'font', 'data-menu-target', 'data-region', 'aliases', 'keywords', 'match', 'examples', 'example', 'snippet', 'source', 'theme', 'swatch', 'apiName', 'className_', 'chord', 'shortcut', 'autoComplete', 'inputMode', 'spellCheck']);
const SILENT_CALLS = new Set(['invoke', 'listen', 'emit', 'emitTo', 'getItem', 'setItem', 'removeItem', 'addEventListener', 'removeEventListener', 'querySelector', 'querySelectorAll', 'closest', 'matches', 'getElementById', 'createElement', 'getAttribute', 'setAttribute', 'startsWith', 'endsWith', 'includes', 'indexOf', 'split', 'join', 'replace', 'replaceAll', 'has', 'get', 'set', 'add', 'delete', 'test', 'RegExp', 'require', 'warn', 'log', 'debug', 'info', 'getPropertyValue', 'setProperty', 'dispatchEvent', 'CustomEvent', 'getContext', 'localeCompare', 'toLocaleString', 'NumberFormat', 'DateTimeFormat']);

const silent = node => {
  for (let at = node, up = node.parent; up; at = up, up = up.parent) {
    if (ts.isJsxAttribute(up)) return SILENT.has(up.name.getText()) || /^data-/.test(up.name.getText());
    if (ts.isPropertyAssignment(up)) { if (up.name === at) return true; if (SILENT.has(up.name.getText().replace(/['"]/g, ''))) return true; }
    if (ts.isImportDeclaration(up) || ts.isExportDeclaration(up) || ts.isTypeNode(up) || ts.isCaseClause(up) && up.expression === at || ts.isElementAccessExpression(up) && up.argumentExpression === at || ts.isThrowStatement(up) && false) return true;
    if (ts.isBinaryExpression(up) && [ts.SyntaxKind.EqualsEqualsEqualsToken, ts.SyntaxKind.ExclamationEqualsEqualsToken, ts.SyntaxKind.EqualsEqualsToken, ts.SyntaxKind.InKeyword].includes(up.operatorToken.kind)) return true;
    if (ts.isCallExpression(up) && up.expression !== at) {
      const name = ts.isPropertyAccessExpression(up.expression) ? up.expression.name.text : up.expression.getText();
      if (SILENT_CALLS.has(name)) return true;
    }
    if (ts.isJsxElement(up) || ts.isJsxFragment(up) || ts.isFunctionLike(up) || ts.isSourceFile(up)) return false;
  }
  return false;
};

/** Words a person reads, not a token, path, class list or selector. */
export function readable(text) {
  const words = text.replace(/\{\d+\}/g, ' ').trim();
  if (/^["“][^"]+["”],|tests\/|serif$|\w+\/\w+\.luau|^\(?(prefers|forced)-|^\w[\w-]*[:=]\{/.test(text)) return false;
  if (words.length < 2 || !/\p{L}{2}/u.test(words) || words.length > 600) return false;
  if (/[\\]|^[#.@/]|:\/\/|^\w+\(|[{}<>]|=>|--|\w:\w|\[|var\(|px\b|rgba?\(|::|;\s*$|^[a-z]+\.[a-zA-Z.]+$|\$/.test(words)) return false;
  if (!/\s/.test(words)) return /^\p{Lu}[\p{Ll}'’-]+[.:!?]?$/u.test(words);
  // A lowercase run of dashed tokens is a class list.
  const parts = words.split(/\s+/);
  if (parts.some(part => /^[a-z0-9]+(-[a-z0-9]+)+$/.test(part)) && !/[A-Z.,!?]/.test(words) && parts.filter(part => /-/.test(part)).length * 2 >= parts.length) return false;
  return /^[\p{L}\d\s"'“”‘’(+]/u.test(words) || /^[,.:%)]/.test(words);
}

/** Names of keys and pictures that stand in lists. */
const NAMES = /^(Ctrl|Alt|Shift|Meta|Control|web cyan)$/;
const clean = text => text.replace(/\s+/g, ' ').trim();
const found = new Map();
const add = (raw, file) => { const text = clean(raw); if (readable(text) && !NAMES.test(text) && !found.has(text)) found.set(text, file); };

/** `a ${x} b` becomes "a {0} b"; short choices inside are spelled out, so plurals are whole sentences. */
function template(node) {
  let forms = [node.head.text];
  let index = 0;
  const each = values => { forms = forms.flatMap(form => values.map(value => form + value)); };
  for (const span of node.templateSpans) {
    const pick = span.expression;
    if (ts.isConditionalExpression(pick) && [pick.whenTrue, pick.whenFalse].every(ts.isStringLiteralLike) && forms.length < 8) each([pick.whenTrue.text, pick.whenFalse.text]);
    else { const slot = `{${index++}}`; each([slot]); }
    each([span.literal.text]);
  }
  return forms;
}

/** A sentence written across several JSX children is one text with holes. */
function sentence(children) {
  let forms = [''];
  let index = 0, words = false, holes = false;
  for (const child of children) {
    if (ts.isJsxText(child)) { const text = child.text.replace(/\s*\n\s*/g, ''); if (/\p{L}/u.test(text)) words = true; forms = forms.map(form => form + text); continue; }
    if (!ts.isJsxExpression(child)) return [];
    const value = child.expression;
    if (!value) continue;
    holes = true;
    if (ts.isStringLiteralLike(value)) forms = forms.map(form => form + value.text);
    else if (ts.isConditionalExpression(value) && [value.whenTrue, value.whenFalse].every(ts.isStringLiteralLike) && forms.length < 8) forms = forms.flatMap(form => [form + value.whenTrue.text, form + value.whenFalse.text]);
    else if (ts.isBinaryExpression(value) && value.operatorToken.kind === ts.SyntaxKind.AmpersandAmpersandToken) return [];
    else { const slot = `{${index++}}`; forms = forms.map(form => form + slot); }
  }
  return words && holes ? forms : [];
}

function visit(node, file) {
  if (ts.isJsxText(node)) add(node.text, file);
  else if ((ts.isJsxElement(node) || ts.isJsxFragment(node)) && node.children.length > 1) sentence(node.children).forEach(text => add(text, file));
  else if (ts.isStringLiteralLike(node)) { if (!silent(node)) add(node.text, file); }
  else if (ts.isTemplateExpression(node) && !silent(node)) template(node).forEach(text => add(text, file));
  ts.forEachChild(node, child => visit(child, file));
}

for (const entry of readdirSync(root, { recursive: true })) {
  if (!/\.tsx?$/.test(entry) || SKIPPED.test(entry)) continue;
  const text = readFileSync(join(root, entry), 'utf8');
  visit(ts.createSourceFile(entry, text, ts.ScriptTarget.Latest, true, entry.endsWith('x') ? ts.ScriptKind.TSX : ts.ScriptKind.TS), relative('', entry).split(sep).join('/'));
}
// Answers that the core and the window write for the reader.
for (const name of ['core/src/language.rs', 'core/src/api.rs', 'core/src/fetch.rs', 'core/src/update/mod.rs', 'core/src/update/docs.rs', 'core/src/update/engine.rs', 'core/src/update/releases.rs', 'core/src/update/history.rs', 'core/src/export/mod.rs', 'core/src/export/files.rs', 'viewer/src-tauri/src/main.rs']) {
  const code = readFileSync(fileURLToPath(new URL('../../' + name, import.meta.url)), 'utf8').split('#[cfg(test)]')[0].replace(/^\s*\/\/.*$/gm, '');
  for (const [, text] of code.matchAll(/"([A-Z][^"\\]{3,200})"/g)) {
    let hole = 0;
    // A name of its own such as `{status}` is a hole of the sentence.
    const whole = text.replace(/\{[^{}]*\}/g, () => `{${hole++}}`);
    if (/\s/.test(whole)) add(whole, name);
  }
}
for (const line of readFileSync(join(root, 'language', 'strings', 'more.txt'), 'utf8').split(/\r?\n/)) if (line) found.set(line, 'more.txt');
/** Commands of the library, drawings, names of looks and keys are no words for a reader. */
const NOT_WORDS = /^(BEGIN|CREATE|DELETE|DROP|INSERT|SELECT|UPDATE) |^M\d+ ?\d|^M\d+\.\d|^cubic-|^and break|^\{0\}\{1\}:|^(Enum\.|Ctrl K$|Esc$|Enter$|Vision Engine Docs$|Vision\/|Part, )|^(added|book|braces|changed|clock|document|editor|fix|function|improvement|part|removed|sparkles|typescript|vision) (plain|yellow|file|pending|blue|green|cyan)$/;
/** Halves of a sentence that stands in the list as a whole. */
const HALF = /^(”|becomes the|but has not|is no longer|it needs$|they need$|moved to a|more example$|with “|yet\. )|“$|^(None with|Results for|Search for|Roblox lists this|The best|Your)$/;
const list = [...found.keys()].filter((text) => !NOT_WORDS.test(text) && !HALF.test(text)).sort();
if (process.argv.includes('--files')) { const count = {}; for (const file of found.values()) count[file] = (count[file] ?? 0) + 1; console.log(Object.entries(count).sort((a, b) => b[1] - a[1]).slice(0, 45).map(([file, n]) => `${n} ${file}`).join('\n')); }
const next = JSON.stringify(list, null, 0).replaceAll('","', '",\n"') + '\n';
if (process.argv.includes('--check')) {
  if (readFileSync(output, 'utf8').replaceAll('\r\n', '\n') !== next) { console.error('Interface texts changed. Run: node scripts/extract-text.mjs'); process.exit(1); }
} else { writeFileSync(output, next); console.log(`${list.length} texts, ${list.join('').length} letters`); }
