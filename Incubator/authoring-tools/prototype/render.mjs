// MIT — James Dixson (dixson3), 2026. Prototype only; not a PIM runtime component.
import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../../..');
const docs = path.join(root, 'docs/overview');
const read = name => fs.readFileSync(path.join(docs, name), 'utf8');
const json = name => {
  try { return JSON.parse(read(name)); }
  catch (error) { throw new Error(`Cannot read overview JSON ${name}: ${error.message}`, {cause:error}); }
};
const sha = bytes => crypto.createHash('sha256').update(bytes).digest('hex');
const esc = value => String(value).replace(/[&<>"']/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
const data = json('content.json');
const map = json('source-map.json');
const mode = process.argv[2] || '--render';
if (!['--render', '--pin', '--check'].includes(mode)) throw new Error('Use --render, --pin or --check');
if (data.baseline !== map.revision) throw new Error('Content baseline and source revision disagree');
const gitBytes = p => execFileSync('git', ['show', `${map.revision}:${p}`], {cwd:root});
const workingTree = data.workingTree;
if (workingTree && !/^[0-9a-f]{40}$/.test(workingTree.baseline || '')) throw new Error('workingTree.baseline must be a full commit id');
const sources = map.sources.map(source => {
  // Working-tree sources describe reviewed but uncommitted (or post-baseline) files. They are
  // hash-pinned to their current bytes and labelled as such, never presented as baseline evidence.
  if (source.origin === 'working-tree' && (!workingTree || !source.note)) throw new Error(`Working-tree source needs content.workingTree and a note: ${source.id}`);
  if (source.drift && (source.origin || !/^[0-9a-f]{64}$/.test(source.drift.sha256 || '') || !source.drift.note)) throw new Error(`Drift acknowledgement needs a repository source, sha256 and note: ${source.id}`);
  // A repository source whose file moved after the baseline names its new working-tree path; the
  // excerpt stays the baseline text and the check reads the new path. Not a content change.
  if (source.moved && (source.origin || typeof source.moved.path !== 'string' || !source.moved.path || source.moved.path === source.path || !source.moved.note)) throw new Error(`Move acknowledgement needs a repository source, a new path and a note: ${source.id}`);
  const local = source.origin === 'operator-instruction' || source.origin === 'working-tree';
  const bytes = local ? fs.readFileSync(path.join(root, source.path)) : gitBytes(source.path);
  const lines = bytes.toString('utf8').trimEnd().split('\n');
  const excerpts = source.ranges.map(([start, end]) => {
    if (start < 1 || end < start || end > lines.length) throw new Error(`Invalid range ${source.id}:${start}-${end}, length ${lines.length}`);
    return {start, end, text:lines.slice(start - 1, end).join('\n')};
  });
  return {...source, revision:local ? null : map.revision, sha256:sha(bytes), excerpts};
});
const pins = {schema:1, repository:map.repository, revision:map.revision, sources};
const pinned = `${JSON.stringify(pins, null, 2)}\n`;
if (mode === '--pin') {
  fs.writeFileSync(path.join(docs, 'sources.json'), pinned);
  console.log(`Pinned ${sources.length} sources; review content before rendering.`);
  process.exit(0);
}
if (read('sources.json') !== pinned) throw new Error('Source pins differ: review changed map/sources; explicitly run --pin, never auto-refresh.');
for (const s of sources) {
  // An acknowledged drift pins the changed working-tree bytes; the excerpt stays the baseline text.
  const current = s.moved ? s.moved.path : s.path;
  if (!fs.existsSync(path.join(root, current))) throw new Error(`Source is missing from working tree: ${current}`);
  if (sha(fs.readFileSync(path.join(root, current))) !== (s.drift ? s.drift.sha256 : s.sha256)) throw new Error(`Source is stale against working tree: ${current}`);
}
const sourceIds = new Set(sources.map(s => s.id));
if (sourceIds.size !== sources.length) throw new Error('Duplicate source ids');
const labels = {shipped:`Shipped · ${data.baseline.slice(0,7)}`, ...(workingTree ? {'working-tree':`Implemented · reviewed source (baseline ${workingTree.baseline.slice(0,7)})`} : {}), accepted:'Accepted · not implemented', proposed:'Proposed / unresolved', context:'Scope / reading guide'};
const seen = new Set();
let claimCount = 0;
for (const section of data.sections) {
  if (!/^[a-z][a-z-]*$/.test(section.id) || seen.has(section.id)) throw new Error(`Bad section id: ${section.id}`);
  seen.add(section.id);
  for (const block of section.blocks) {
    claimCount++;
    if (!labels[block.status] || !block.sources?.length) throw new Error(`Missing status/evidence: ${block.title}`);
    for (const id of block.sources) if (!sourceIds.has(id)) throw new Error(`Missing source: ${id}`);
  }
  if (section.chapter) {
    if (!/^appspec-use-cases\/index\.html#[a-z0-9-]+$/.test(section.chapter) || !fs.existsSync(path.join(docs, section.chapter.split('#')[0]))) throw new Error(`Missing or invalid proposal chapter: ${section.chapter}`);
  }
  for (const link of section.relatedLinks || []) {
    if (!/^https:\/\/github\.com\/dixson3\/pim\/issues\/[0-9]+$/.test(link.href)) throw new Error(`Unexpected issue link: ${link.href}`);
  }
  if (section.diagram) {
    const candidate = json(`diagrams/${section.diagram}.candidate.json`);
    const artifact = fs.readFileSync(path.join(docs, `diagrams/${section.diagram}.html`));
    const delivery = json(`diagrams/${section.diagram}.delivery.json`);
    if (candidate.meta.repository && candidate.meta.repository.revision !== map.revision) throw new Error('Diagram source revision drift');
    // Provenance shape comes from Archify, not from this shell renderer.
    if (delivery.status !== 'current' || delivery.artifact.sha256 !== sha(artifact)) throw new Error(`Diagram bytes differ from Archify delivery: ${section.diagram}`);
    if (delivery.specification.sha256 !== sha(fs.readFileSync(path.join(docs, `diagrams/${section.diagram}.candidate.json`)))) throw new Error(`Diagram candidate drift: ${section.diagram}`);
  }
}
const citations = ids => `<p class="citations">Sources: ${ids.map(id => `<a href="#src-${id}">${esc(id)}</a>`).join(' · ')}</p>`;
const sourceHtml = sources.map(s => `<details id="src-${s.id}"><summary><strong>${esc(s.id)}</strong> · ${esc(s.path)}</summary><p>${s.revision ? `Repository snapshot <code>${s.revision}</code>. <a href="${map.repository}/blob/${s.revision}/${s.path}">Open pinned repository source (online)</a>.` : s.origin === 'working-tree' ? `Working-tree file, hash-pinned to its current bytes; not part of the shipped baseline. ${esc(s.note)}` : 'Operator instruction recorded for this overview, not part of the shipped baseline.'}</p>${s.moved ? `<p class="notice">Moved since the baseline to <code>${esc(s.moved.path)}</code>: ${esc(s.moved.note)} The excerpt below is the baseline text.</p>` : ''}${s.drift ? `<p class="notice">Changed since the baseline: ${esc(s.drift.note)} The excerpt below is the baseline text.</p>` : ''}<p class="digest">SHA-256: <code>${s.sha256}</code></p>${s.excerpts.map(e => `<h4>Lines ${e.start}–${e.end}</h4><pre>${esc(e.text)}</pre>`).join('')}</details>`).join('\n');
const sections = data.sections.map(s => `<section id="${s.id}" aria-labelledby="heading-${s.id}"><h2 id="heading-${s.id}">${esc(s.title)}</h2><p class="intro">${esc(s.intro)}</p>${s.chapter ? `<p class="notice"><strong>Design proposal · not implemented.</strong> <a href="${esc(s.chapter)}">Read the full chapter, AppSpec qualification and diagram</a>.</p>` : ''}${s.blocks.map(b => `<article><div class="badge ${b.status}">${labels[b.status]}</div><h3>${esc(b.title)}</h3><p>${esc(b.text)}</p>${citations(b.sources)}</article>`).join('\n')}${s.diagram ? `<figure><figcaption><h3>${esc(s.diagramTitle)}</h3><p>${esc(s.diagramText)}</p><a href="diagrams/${s.diagram}.html">Open full diagram in this tab</a></figcaption><iframe src="diagrams/${s.diagram}.html" title="${esc(s.diagramTitle)}" loading="lazy"></iframe></figure>` : ''}${s.relatedLinks ? `<p>Follow-up scopes (not completion claims): ${s.relatedLinks.map(l => `<a href="${esc(l.href)}">${esc(l.label)}</a>`).join(' · ')}</p>` : ''}${s.glossary ? `<h3>Plain-language glossary</h3><table><caption>Terms used in this overview</caption><thead><tr><th scope="col">Term</th><th scope="col">Meaning</th></tr></thead><tbody>${s.glossary.map(([term, meaning]) => `<tr><th scope="row">${esc(term)}</th><td>${esc(meaning)}</td></tr>`).join('')}</tbody></table><h3>Pinned source excerpts</h3><p>These are evidence excerpts, not a substitute for the full decisions. The accepted scope and exceptions remain in their original records.</p>${sourceHtml}` : ''}</section>`).join('\n');
const html = `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><meta name="description" content="A plain-language, source-pinned overview of PIM: shipped behavior, accepted decisions and unresolved proposals."><title>${esc(data.title)}</title><link rel="icon" href="data:,"><link rel="stylesheet" href="overview.css"><script src="overview.js" defer></script></head>
<body><a class="skip" href="#main">Skip to content</a><header><p class="eyebrow">PIM / A reader's guide</p><h1>${esc(data.title)}</h1><p>${esc(data.subtitle)}</p><p class="baseline">Source baseline <code>${esc(data.baseline.slice(0,7))}</code> · Initial overview · No live store connection${workingTree ? ` · ${esc(workingTree.note)}` : ''}</p></header>
<nav aria-label="Overview sections"><div id="tabs">${data.sections.map(s => `<a id="tab-${s.id}" href="#${s.id}">${esc(s.tab)}</a>`).join('')}</div></nav>
<main id="main" tabindex="-1"><noscript><p class="notice">JavaScript is off: every section is shown below. Use the section links above; the prose and source excerpts remain available.</p></noscript>${sections}</main>
<footer>All content and diagrams are local. Optional repository links need a network connection. <a href="overview.md">Read the Markdown edition</a> · <a href="sources.json">Source pins</a></footer></body></html>\n`;
const markdown = `# ${data.title}\n\n${data.subtitle}\n\nSource baseline: \`${data.baseline}\`. No live store connection.${workingTree ? ` ${workingTree.note}` : ''}\n\n` + data.sections.map(s => `## ${s.title}\n\n${s.intro}\n\n` + (s.chapter ? `**Design proposal · not implemented.** [Read the full chapter, AppSpec qualification and diagram](${s.chapter}).\n\n` : '') + s.blocks.map(b => `### ${b.title}\n\n**${labels[b.status]}**\n\n${b.text}\n\nSources: ${b.sources.map(id => `[${id}](index.html#src-${id})`).join(', ')}.\n`).join('\n') + (s.diagram ? `\n[${s.diagramTitle}](diagrams/${s.diagram}.html)\n\n${s.diagramText}\n` : '') + (s.relatedLinks ? '\nFollow-up scopes (not completion claims): ' + s.relatedLinks.map(l => `[${l.label}](${l.href})`).join(' · ') + '\n' : '') + (s.glossary ? '\n### Glossary\n\n' + s.glossary.map(([t,m])=>`- **${t}:** ${m}`).join('\n') + '\n\n[Pinned source excerpts](index.html#sources) · [Machine-readable pins](sources.json)\n' : '')).join('\n');
for (const [file, text] of [['index.html',html],['overview.md',markdown]]) {
  if (mode === '--check') { if (read(file) !== text) throw new Error(`Generated file stale: ${file}`); }
  else fs.writeFileSync(path.join(docs,file),text);
}
console.log(`${mode === '--check' ? 'PASS' : 'Rendered'}: ${data.sections.length} sections, ${claimCount} sourced blocks, ${sources.length} current source pins; 2 unchanged Archify artifacts.`);
