export type CheckResult = { id: string; verdict: string };

export function preparationTimeoutLabel(
  stage: string,
  error: { code: string; path?: string; message: string },
): string | undefined {
  if (error.code !== 'limit_reached' || error.path !== '/executor' || error.message !== 'execution deadline exceeded') return;
  if (stage === 'clarifying') return '判断是否需要补充时超时。原问题已保留，研究尚未开始。';
  if (stage === 'planning') return '研究计划校验超时。原问题已保留，研究尚未开始。';
}

/** Run completion is a Goal status. It is not the final-article verdict. */
export function runStatusLabel(status: string, checkFailed: boolean, stopUnknown = false): string {
  const labels: Record<string, string> = {
    running: '研究进行中',
    waiting: '等待澄清或补充',
    completed: '研究已完成',
    not_met: '文章未达标',
    failed: checkFailed ? '质量检查未完成' : '研究未完成',
    cancelling: '正在确认停止',
    cancelled: '已停止',
    stopped: '研究已暂停',
    blocked: stopUnknown ? '停止尚未确认' : '研究已阻塞',
  };
  return labels[status] || '状态待核对';
}

/**
 * 「最终文章 · 已达标」 requires the claim_paragraph result to pass.
 * An older citation_integrity pass did not run that check.
 */
export function finalArticleLabel(input: {
  stage: 'draft' | 'revise';
  goalOutcome: string | null;
  results: readonly CheckResult[];
}): string {
  if (input.stage === 'draft') return '初稿 · 不代表最终达标';
  if (input.goalOutcome === 'not_met') return '最终文章 · 未达标';
  const claimPassed = input.results.some(
    (result) => result.id === 'claim_paragraph' && result.verdict === 'pass',
  );
  if (input.stage === 'revise' && input.goalOutcome === 'achieved' && claimPassed) {
    return '最终文章 · 已达标';
  }
  return '最终文章 · 评价待核对';
}
