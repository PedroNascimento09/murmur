import { build, transform } from "esbuild";
import { createHash } from "node:crypto";
import { gzipSync } from "node:zlib";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { cssParts, jsParts, windowParts } from "./src/order.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const read = (path) => readFileSync(join(here, path), "utf8").replace(/\n$/, "");
const rounded = (bytes) => (bytes / 1024).toFixed(1);
const lineCount = (text) => text.split("\n").length;

const load = (names) => names.map((name) => ({ name: `src/parts/${name}.js`, text: read(`src/parts/${name}.js`) }));
const jsSources = load(jsParts);
const windowSources = load(windowParts);
const cssSources = cssParts.map((name) => ({ name: `src/styles/${name}.css`, text: read(`src/styles/${name}.css`) }));
const sources = [...jsSources, ...windowSources, ...cssSources];

let failed = false;
for (const source of sources) {
  const lines = lineCount(source.text);
  if (lines > 400) {
    console.error(`FAIL ${source.name} has ${lines} lines, over the 400 line limit`);
    failed = true;
  }
}
const jsLines = jsSources.reduce((total, source) => total + lineCount(source.text), 0);
const windowLines = windowSources.reduce((total, source) => total + lineCount(source.text), 0);
const cssLines = cssSources.reduce((total, source) => total + lineCount(source.text), 0);
if (windowLines > 1013) {
  console.error(`FAIL window sources grew to ${windowLines} lines, over the 1013 baseline`);
  failed = true;
}
if (cssLines > 2800) {
  console.error(`FAIL CSS sources grew to ${cssLines} lines, over the 2800 baseline`);
  failed = true;
}

async function bundle(parts) {
  const body = parts.map((source) => source.text).join("\n");
  const wrapped = `(function () {\n"use strict";\n${body}\n})();\n`;
  const result = await build({
    stdin: { contents: wrapped, resolveDir: here, sourcefile: "app.js", loader: "js" },
    bundle: true,
    write: false,
    minify: true,
    charset: "utf8",
    target: "esnext",
    format: "iife",
    legalComments: "none"
  });
  return result.outputFiles[0].text;
}

const script = await bundle(jsSources);
const windowScript = await bundle(windowSources);

const cssResult = await transform(cssSources.map((source) => source.text).join("\n"), {
  loader: "css",
  minify: true,
  charset: "utf8",
  target: "esnext",
  legalComments: "none"
});
const stylesheet = cssResult.code;

const bootResult = await transform(read("src/boot.js"), {
  loader: "js",
  minify: true,
  charset: "utf8",
  target: "esnext",
  legalComments: "none"
});
const boot = bootResult.code;
const hash = createHash("sha256").update(script).update(windowScript).update(stylesheet).update(boot).digest("hex").slice(0, 8);
const jsBytes = Buffer.byteLength(script);
const windowBytes = Buffer.byteLength(windowScript);
const cssBytes = Buffer.byteLength(stylesheet);
const jsGzip = gzipSync(script).length;
const windowGzip = gzipSync(windowScript).length;
const cssGzip = gzipSync(stylesheet).length;
const windowBudget = Number(process.env.DICTATE_WINDOW_BUDGET_KB || 12);
const cssBudget = Number(process.env.DICTATE_CSS_BUDGET_KB || 20);

console.log(`sources  ${jsParts.length} app parts, ${windowParts.length} window parts, ${cssParts.length} css parts`);
console.log(`lines    ${jsLines} app, ${windowLines} window, ${cssLines} css`);
console.log(`app.js   ${rounded(jsGzip)} KB gzip (${rounded(jsBytes)} KB raw)`);
console.log(`window.js ${rounded(windowGzip)} KB gzip (${rounded(windowBytes)} KB raw, budget ${windowBudget} KB)`);
console.log(`app.css  ${rounded(cssGzip)} KB gzip (${rounded(cssBytes)} KB raw, budget ${cssBudget} KB)`);

if (windowGzip > windowBudget * 1024) {
  console.error(`FAIL window.js is ${rounded(windowGzip)} KB gzip, over the ${windowBudget} KB budget`);
  failed = true;
}
if (cssGzip > cssBudget * 1024) {
  console.error(`FAIL app.css is ${rounded(cssGzip)} KB gzip, over the ${cssBudget} KB budget`);
  failed = true;
}
if (failed) process.exit(1);

const source = read("src/index.html")
  .replace('href="/app.css"', `href="/app.css?v=${hash}"`)
  .replace('src="/boot.js"', `src="/boot.js?v=${hash}"`)
  .replace('src="/app.js"', `src="/app.js?v=${hash}"`);
if (!source.includes(`?v=${hash}`)) throw new Error("index.html has no asset links to version");
const windowSource = source.replace('src="/app.js?v=', 'src="/window.js?v=');

mkdirSync(join(here, "dist"), { recursive: true });
writeFileSync(join(here, "dist", "app.js"), script);
writeFileSync(join(here, "dist", "boot.js"), boot);
writeFileSync(join(here, "dist", "window.js"), windowScript);
writeFileSync(join(here, "dist", "app.css"), stylesheet);
writeFileSync(join(here, "dist", "index.html"), source);
writeFileSync(join(here, "dist", "window.html"), windowSource);
writeFileSync(
  join(here, "dist", "manifest.json"),
  `${JSON.stringify(
    {
      hash,
      js: { bytes: jsBytes, gzip: jsGzip },
      window: { bytes: windowBytes, gzip: windowGzip },
      css: { bytes: cssBytes, gzip: cssGzip }
    },
    null,
    2
  )}\n`
);
console.log(`built dist/app.js, dist/window.js, dist/app.css at ${hash}`);
