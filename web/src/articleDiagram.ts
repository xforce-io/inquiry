/** Render saved diagram text locally; never grant source-defined HTML or click handlers. */
let renderer: Promise<typeof import('mermaid')['default']> | undefined;

function loadRenderer() {
  renderer ??= import('mermaid').then(({ default: mermaid }) => {
    mermaid.initialize({
      startOnLoad: false,
      securityLevel: 'strict',
      suppressErrorRendering: true,
      maxTextSize: 50000,
      theme: 'neutral',
      fontFamily: 'system-ui, sans-serif',
      htmlLabels: false,
      flowchart: { htmlLabels: false, useMaxWidth: false, wrappingWidth: 200 },
      secure: ['secure', 'securityLevel', 'startOnLoad', 'maxTextSize', 'maxEdges', 'suppressErrorRendering', 'htmlLabels', 'flowchart'],
    });
    return mermaid;
  });
  return renderer;
}

export async function renderDiagram(host: HTMLElement, source: string, label = '架构与流程图'): Promise<void> {
  const status = document.createElement('p');
  status.className = 'muted';
  status.setAttribute('role', 'status');
  status.textContent = '正在绘制图表…';
  const details = document.createElement('details');
  details.className = 'diagram-source';
  const summary = document.createElement('summary');
  summary.textContent = '查看图表源码';
  const code = document.createElement('code');
  code.textContent = source;
  const pre = document.createElement('pre');
  pre.append(code);
  details.append(summary, pre);
  host.append(status, details);
  try {
    if (source.length > 50000) throw new Error('diagram too large');
    const [mermaid, { default: DOMPurify }] = await Promise.all([loadRenderer(), import('dompurify')]);
    if (!host.isConnected) return;
    const { svg } = await mermaid.render(`article-diagram-${crypto.randomUUID()}`, source);
    if (!host.isConnected) return;
    const viewport = document.createElement('div');
    viewport.className = 'diagram-viewport';
    viewport.tabIndex = 0;
    viewport.setAttribute('role', 'region');
    viewport.setAttribute('aria-label', label + '，可横向滚动');
    const image = document.createElement('img');
    image.alt = label;
    // SVG in image context cannot run scripts, navigate, or load external resources.
    const clean = DOMPurify.sanitize(svg, { USE_PROFILES: { svg: true, svgFilters: true }, FORBID_TAGS: ['a', 'foreignObject', 'image'], FORBID_ATTR: ['href', 'xlink:href'] });
    image.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(clean)}`;
    await image.decode();
    if (!host.isConnected) return;
    viewport.append(image);
    const caption = document.createElement('figcaption');
    caption.className = 'muted';
    caption.textContent = label + ' · 可横向滚动查看';
    host.insertBefore(caption, details);
    host.insertBefore(viewport, details);
    status.remove();
  } catch {
    if (!host.isConnected) return;
    status.textContent = '图表暂时无法绘制，已保留原始源码。';
    details.open = true;
  }
}
