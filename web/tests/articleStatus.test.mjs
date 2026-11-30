import assert from 'node:assert/strict';
import test from 'node:test';
import { finalArticleLabel, preparationTimeoutLabel, runStatusLabel } from '../../work/verify/web-tests/articleStatus.js';

const paragraph = 'A saved official statement with a real mechanism and limitation.';
const quote = 'official statement';
const semantic = ['Q1', 'Q2', 'Q3', 'Q4', 'Q5', 'Q6'].map((id) => ({ id, verdict: 'pass' }));

test('unknown stop is distinct from a pending request, a confirmed stop and other blockers', () => {
  assert.equal(runStatusLabel('blocked', false, true), '停止尚未确认');
  assert.equal(runStatusLabel('blocked', false), '研究已阻塞');
  assert.equal(runStatusLabel('cancelling', false, true), '正在确认停止');
  assert.equal(runStatusLabel('cancelled', false), '已停止');
});

test('preparation deadlines identify the phase and preserve the existing error for other limits', () => {
  const timeout = { code: 'limit_reached', path: '/executor', message: 'execution deadline exceeded' };
  assert.match(preparationTimeoutLabel('clarifying', timeout), /判断是否需要补充时超时/);
  assert.match(preparationTimeoutLabel('planning', timeout), /研究计划校验超时/);
  assert.equal(preparationTimeoutLabel('collect', timeout), undefined);
  assert.equal(preparationTimeoutLabel('planning', { ...timeout, path: '/budget' }), undefined);
});

test('a quote inside a different statement does not label the final article as 已达标', () => {
  assert.equal(paragraph.includes(quote), true);
  const label = finalArticleLabel({
    stage: 'revise',
    goalOutcome: 'achieved',
    results: semantic,
  });
  assert.equal(label.includes('最终文章 · 已达标'), false);
  assert.equal(runStatusLabel('completed', false), '研究已完成');
  assert.equal(runStatusLabel('completed', false).includes('最终文章 · 已达标'), false);
  const older = finalArticleLabel({
    stage: 'revise',
    goalOutcome: 'achieved',
    results: [...semantic, { id: 'citation_integrity', verdict: 'pass' }],
  });
  assert.equal(older.includes('最终文章 · 已达标'), false);
});

test('已达标 appears only when the claim-paragraph check passed', () => {
  const passed = finalArticleLabel({
    stage: 'revise',
    goalOutcome: 'achieved',
    results: [...semantic, { id: 'claim_paragraph', verdict: 'pass' }],
  });
  assert.equal(passed, '最终文章 · 已达标');
  const withoutClaim = finalArticleLabel({
    stage: 'revise',
    goalOutcome: 'achieved',
    results: [...semantic, { id: 'claim_paragraph', verdict: 'fail' }],
  });
  assert.equal(withoutClaim.includes('最终文章 · 已达标'), false);
});
