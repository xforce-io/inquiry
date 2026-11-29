import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';
import test from 'node:test';
import ts from 'typescript';

const source = ts.createSourceFile('main.ts', fs.readFileSync(new URL('../src/main.ts', import.meta.url), 'utf8'), ts.ScriptTarget.Latest, true);
const names = ['turnsFor', 'savePreparationTurns', 'rememberTurn', 'sendPreparationTurn', 'loadPreparation'];
const handlers = source.statements.filter(node => ts.isFunctionDeclaration(node) && names.includes(node.name?.text));
assert.equal(handlers.length, names.length);
const code = ts.transpile(handlers.map(node => node.getText(source)).join('\n'), { target: ts.ScriptTarget.ES2022 });

const id = 'goal-A';
const turn = {
  waitId: 'wait-A', question: '想弄清哪一点？', answer: '与数据模型的区别', correction: true,
  reply: { clarification: '纠正：与数据模型的区别', urls: [], wait_id: 'wait-A', nonce: 'nonce-A', request_key: 'reply-A', expected_revision: 6 },
};

function fixture(stored = new Map(), receipts = new Map()) {
  const calls = [];
  const renders = [];
  const pending = new Set();
  let nextResponse = () => Promise.resolve();
  const context = {
    sessionStorage: {
      getItem: key => stored.get(key) || null,
      setItem: (key, value) => stored.set(key, value),
    },
    generation: 1, current: null, timer: undefined, renderedPreparationHistory: '',
    preparationTurns: new Map(), preparationDrafts: new Map(), preparationSending: new Set(),
    preparationErrors: new Map(), preparationRetryAt: new Map(), terminal: new Set(['completed']),
    Date: { now: () => 1000 }, crypto: { randomUUID: () => 'new-key' },
    window: { scrollY: 0, scrollTo() {} }, setTimeout() {}, clearTimeout() {},
    renderPreparation: (_data, goal) => renders.push(goal), errorText: error => error.message,
    async api(path, body) {
      calls.push({ path, body });
      if (body === undefined) return { snapshot: { revision: 9, status: 'waiting' } };
      const send = (async () => {
        if (!receipts.has(body.request_key)) receipts.set(body.request_key, JSON.stringify(body));
        assert.equal(receipts.get(body.request_key), JSON.stringify(body));
        await nextResponse();
        return { accepted: true };
      })();
      pending.add(send);
      try { return await send; } finally { pending.delete(send); }
    },
  };
  vm.createContext(context);
  vm.runInContext(code, context);
  return { context, stored, receipts, calls, renders, pending, respond: value => { nextResponse = value; } };
}

test('a delayed reply records the answer without refreshing an abandoned page', async () => {
  const f = fixture();
  let release;
  f.respond(() => new Promise(resolve => { release = resolve; }));
  f.context.rememberTurn(id, turn);
  const sending = f.context.sendPreparationTurn(id, turn, f.context.generation);
  f.context.generation++;
  release();
  await sending;
  assert.equal(f.calls.length, 1);
  assert.deepEqual(f.renders, []);
  assert.equal(f.context.turnsFor(id)[0].reply, undefined);
  assert.equal(f.context.turnsFor(id)[0].answer, turn.answer);
});

test('reload recovers a committed reply using the original body, nonce, revision and key', async () => {
  const f = fixture();
  f.respond(() => Promise.reject(new TypeError('reply lost after acknowledgement')));
  f.context.rememberTurn(id, turn);
  await f.context.sendPreparationTurn(id, turn, f.context.generation);
  assert.equal(f.receipts.size, 1);
  assert.equal(f.context.turnsFor(id)[0].reply.request_key, turn.reply.request_key);

  const reload = fixture(f.stored, f.receipts);
  await reload.context.loadPreparation(id);
  await Promise.all([...reload.pending]);
  await new Promise(resolve => setImmediate(resolve));
  const saved = reload.context.turnsFor(id);
  assert.equal(saved.length, 1);
  assert.equal(saved[0].answer, turn.answer);
  assert.equal(saved[0].correction, true);
  assert.equal(saved[0].reply, undefined);
  assert.equal(reload.receipts.size, 1);
  const replayed = reload.calls.find(call => call.body);
  assert.equal(JSON.stringify(replayed.body), JSON.stringify(turn.reply));
});
