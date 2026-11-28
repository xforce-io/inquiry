import test from 'node:test';
import assert from 'node:assert/strict';
import { buildSourceDocuments, takeSourceMention, resolveSourceMention, sourceMentionLabel } from '../../work/verify/web-tests/sourceReferences.js';
import { splitInline } from '../../work/verify/web-tests/articleInline.js';

const source = { source_id: 'r2s3', fact: { source_id: 'r2s3', title: 'Overview • AIP • Palantir', usable: true }, paragraphs: Array.from({ length: 50 }, (_, i) => `paragraph ${i}`) };
const output = { artifact: { id: 'package-two', sha256: 'a'.repeat(64), slot: 'corpus' }, value: { round: 2, sources: [source] } };
const docs = buildSourceDocuments([output]);
function mention(text) { const parsed = takeSourceMention(text, 0); assert.ok(parsed); return parsed.mention; }

test('source labels resolve saved identity and display one-based paragraph numbers', () => {
  const ref = mention('包二 r2s3 p24–26');
  const doc = resolveSourceMention(ref, docs);
  assert.equal(doc.artifact_id, 'package-two');
  assert.equal(doc.sha256, 'a'.repeat(64));
  assert.deepEqual(ref.ranges, [{ start: 24, end: 26 }]);
  assert.equal(sourceMentionLabel(doc, ref.ranges), '《Overview • AIP》（第25–27段）');
  assert.equal(sourceMentionLabel(doc, []), '《Overview • AIP》');
});

test('disjoint ranges with optional p keep their scope and stop before another source', () => {
  const text = '包二 r2s3 p3–5、8–9、p11、r2s10 p24–27';
  const parsed = takeSourceMention(text, 0);
  assert.deepEqual(parsed.mention.ranges, [{ start: 3, end: 5 }, { start: 8, end: 9 }, { start: 11, end: 11 }]);
  assert.equal(text.slice(parsed.end), '、r2s10 p24–27');
});

test('wrong package, reversed, missing and out-of-range coordinates are not links', () => {
  for (const text of ['包一 r2s3 p24', '包三 r2s3 p24', '包十一r2s3 p24', '包99 r2s3 p24', 'r2s99 p24', 'r2s3 p8–7', 'r2s3 p50', 'r2s3 p999999999999999999999']) {
    assert.equal(resolveSourceMention(mention(text), docs), undefined, text);
  }
  assert.equal(takeSourceMention('r2s3 p24–', 0), null);
  assert.ok(resolveSourceMention(mention('r2s3 p0'), docs));
});

test('ambiguous source IDs never choose a package by order', () => {
  const duplicate = { ...output, artifact: { ...output.artifact, id: 'other', sha256: 'b'.repeat(64) } };
  assert.equal(buildSourceDocuments([output, duplicate]).has('r2s3'), false);
  assert.equal(buildSourceDocuments([duplicate, output]).has('r2s3'), false);
  const unusable = { ...duplicate, value: { round: 2, sources: [{ ...source, fact: { ...source.fact, usable: false } }] } };
  assert.equal(buildSourceDocuments([unusable, output]).has('r2s3'), false);
  assert.equal(buildSourceDocuments([output, unusable]).has('r2s3'), false);
});

test('malformed coordinates never fall back to a document or a valid prefix', () => {
  for (const text of ['r2s3 p-1', 'r2s3 p+1', 'r2s3 p1.5', 'r2s3 p1e3', 'r2s3 p24/26', 'r2s3 p24~26', 'r2s3 p24–26、p-1', 'r2s3 p24–26、p1.5', 'r2s3 p24–26、-1', 'r2s3 p24 –', 'r2s3 p24 /26', 'r2s3 p24–26 、p-1', 'r2s3 p1 .5']) {
    assert.equal(takeSourceMention(text, 0), null, text);
    assert.equal(splitInline(text).some(p => p.kind === 'source'), false, text);
  }
  assert.deepEqual(mention('r2s3 p24 – 26 、 p30 – 31').ranges, [{ start: 24, end: 26 }, { start: 30, end: 31 }]);
});

test('unusable sources, mismatched facts and malformed paragraphs are not linked', () => {
  for (const changed of [ { ...source, fact: { ...source.fact, usable: false } }, { ...source, fact: { ...source.fact, source_id: 'r2s4' } }, { ...source, paragraphs: [null] } ]) {
    assert.equal(buildSourceDocuments([{ ...output, value: { round: 2, sources: [changed] } }]).size, 0);
  }
  assert.equal(buildSourceDocuments([{ ...output, value: null }]).size, 0);
});

test('inline source references coexist with exact quotation citations and literal code', () => {
  const pieces = splitInline('依据包二 r2s3 p24–26、r2s10 p24–27，原文 [1]；`r2s3 p24`。');
  assert.equal(pieces.filter(p => p.kind === 'source').length, 2);
  assert.equal(pieces.filter(p => p.kind === 'cite').length, 1);
  assert.deepEqual(pieces.find(p => p.kind === 'code'), { kind: 'code', text: 'r2s3 p24' });
  for (const text of ['https://example.com/r2s3', 'foo_r2s3', 'r2s3_suffix']) assert.equal(splitInline(text).some(p => p.kind === 'source'), false);
});
