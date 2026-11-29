import assert from 'node:assert/strict';
import test from 'node:test';
import { fencedBlock, listItem, nestedListStart, quoteLine } from '../../work/verify/web-tests/articleBlocks.js';

test('diagram fences preserve newlines, indentation, pipes and citation-looking nodes', () => {
  const source = 'flowchart TB\n  A[1] -->|选择| B[对象]\n\n  B -.治理.-> C';
  const lines = ['正文', '```mermaid', ...source.split('\n'), '```', '后文'];
  assert.deepEqual(fencedBlock(lines, 1), { language: 'mermaid', text: source, next: lines.length - 1 });
  assert.equal(fencedBlock(lines, 0), null);
});

test('longer and tilde fences keep embedded short fences literal', () => {
  assert.deepEqual(fencedBlock(['````ts', '```', 'const x = "[1]";', '````'], 0), {
    language: 'ts', text: '```\nconst x = "[1]";', next: 4,
  });
  assert.deepEqual(fencedBlock(['  ~~~json', '{"a": 1}', '  ~~~'], 0), {
    language: 'json', text: '{"a": 1}', next: 3,
  });
});

test('unclosed code remains literal through end of input', () => {
  assert.deepEqual(fencedBlock(['```html', '<script>bad()</script>', '# not a heading'], 0), {
    language: 'html', text: '<script>bad()</script>\n# not a heading', next: 3,
  });
  assert.equal(fencedBlock(['inline `code`'], 0), null);
});

test('ordered list starts and nesting are distinct from numeric prose', () => {
  assert.deepEqual(listItem('3. 第三步'), { indent: 0, ordered: true, start: 3, text: '第三步' });
  assert.deepEqual(listItem('  - 子项 [1]'), { indent: 2, ordered: false, start: 1, text: '子项 [1]' });
  assert.deepEqual(listItem('2) 第二步'), { indent: 0, ordered: true, start: 2, text: '第二步' });
  assert.equal(listItem('2.1 架构'), null);
  assert.equal(listItem('2026年'), null);
});

test('blank lines before child lists preserve nesting without swallowing siblings or prose', () => {
  assert.equal(nestedListStart(['1. 父项', '', '   - 子项', '', '2. 后项'], 1, 0), 2);
  assert.equal(nestedListStart(['  - 父项', '', '    1. 子项'], 1, 2), 2);
  assert.equal(nestedListStart(['- 父项', '', '- 后项'], 1, 0), null);
  assert.equal(nestedListStart(['- 父项', '', '正文', '  - 不相连'], 1, 0), null);
  assert.equal(nestedListStart(['- 父项', ''], 1, 0), null);
});

test('quote markers preserve citation syntax and distinguish blank quote lines from prose', () => {
  assert.equal(quoteLine('> A COMMIT occurs. [1]'), 'A COMMIT occurs. [1]');
  assert.equal(quoteLine('  >'), '');
  assert.equal(quoteLine('4 > 3'), null);
  assert.equal(quoteLine('    > literal code'), null);
});
