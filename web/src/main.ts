import './style.css';
import { fencedBlock, listItem, nestedListStart, quoteLine } from './articleBlocks';
import { renderDiagram } from './articleDiagram';
import { httpHref, splitInline } from './articleInline';
import { buildSourceDocuments, resolveSourceMention, sourceMentionLabel, type SourceDocument, type ParagraphRange } from './sourceReferences';
type ArticleLinks={aliases?:ReadonlyMap<string,number>;sources?:ReadonlyMap<string,SourceDocument>};
type SourceSelection={sha256:string;ranges:readonly ParagraphRange[]};
import { finalArticleLabel, preparationTimeoutLabel, runStatusLabel } from './articleStatus';
import { buildCitationAliases, resolveCitationIndex, type Citation, type Evidence } from './citationRefs';
import { projectRun, renderRun, resetRunView, type RawEvent, type RunMode } from './run-view';

type Ref={id:string;sha256:string;slot:string;state_id:string;visit:number};
type Snapshot={execution_id:string;inputs:{question:string;scope:string;seed_urls:string[]};status:string;current_state:string;visit:number;revision:number;business_outcome:string|null;progress:{phase?:string};accepted_artifacts:Ref[];error:{code:string;message:string;path?:string}|null};
type Fact={source_id:string;requested_url:string;final_url:string|null;captured_at:string;fetch_status:string;http_status:number|null;reason:string;title:string;body_sha256:string|null;usable:boolean;snapshot_slot:string|null;truncated:boolean};
type Material={source_id:string;fact:Fact};
type Report={answer_status:string;conclusion:string;citations:Citation[];limitations:string[]};
type Output={artifact:Ref;value:unknown;stage?:string};
type Alignment={
 purpose:'technical_research'|'decision_consulting';
 basis:{
  audience:string|null;purpose:string|null;deliverables:string[];scope:string[];non_goals:string[];
  constraints:string[];assumptions:string[];unknowns:{missing:string;impact:string}[];
  requirements:{id:string;result:string;completion:string;origins:{kind:string;basis?:string}[]}[];
 };
 coverage:{selection_reason:string;requirements:{requirement_id:string;work_nodes:string[];output:string;check:string}[]};
};
type Evaluation={phase:string;verdict:string;subject:{targets?:Record<string,{artifact_id:string;sha256:string}>};evaluation:{verdict:string;results:{id:string;verdict:string;message:string}[]}};
type ClarificationPrompt={understanding:string;question:string;choices:string[];impact:string};
type GoalWait={wait_id:string;nonce:string;reason:string;consumed:boolean;node_id?:string|null};
type Checklist={plan_digest:string;proposal:{
 nodes:Record<string,{depends_on:string[];inputs:Record<string,{kind:string;node_id?:string;port?:string}>}>;
 outputs:Record<string,{node_id:string;port:string}>;
 checks:Record<string,{phase:string;targets:string[];checker_ref:string}>;
}};
const isPreparationProfile=(profile?:string)=>profile==='inquiry-article@5'||profile==='inquiry-article@6';
type ChecklistDraft={proposal:Checklist['proposal'];alignment:Alignment;proposal_digest:string};
type Goal={status:string;outcome:string|null;spec:{parent_goal_id?:string;profile_ref?:string};nodes:Record<string,{status:string}>;evaluations?:{check_id:string;status:string;error?:{message:string}|null}[];waiting:GoalWait[];stop?:{stop_unknown_runs?:readonly string[]}};
type View={snapshot:Snapshot;outputs:Output[];engine?:string;read_only?:boolean;goal?:Goal;evaluations?:Evaluation[];task_list?:Checklist|null;task_list_draft?:ChecklistDraft|null;clarification_prompts?:Record<string,ClarificationPrompt>};
type Saved={artifact:Ref;value:{fact:Fact;paragraphs:string[]}|null;text:string|null};
const app=document.querySelector<HTMLDivElement>('#app')!;
const drawer=document.querySelector<HTMLDivElement>('#drawer-root')!;
const stages=[['scope','研究计划'],['discover','广泛检索'],['capture','获取留存'],['catalogue','整理资料'],['analyze','分析论证'],['report','形成报告']];
const terminal=new Set(['completed','failed','cancelled','not_met','stopped']);
let generation=0;let timer:ReturnType<typeof setTimeout>|undefined;let current:View|null=null;let drawerVersion=0;let focusBeforeDrawer:HTMLElement|null=null;
let runFor='';let runEvents:RawEvent[]=[];let runCursor=0;let runEnabled:boolean|null=null;let runIssues:string[]=[];let runFetchNote='';let runDropped=0;let runSignature='';let runSeenId='';let runSeenMode:RunMode|null=null;
type TracePage={enabled?:boolean;issues?:unknown;events?:{cursor?:unknown;event?:{id?:unknown;kind?:unknown;state_id?:unknown;visit?:unknown;timestamp_ms?:unknown;span_id?:unknown;data?:unknown}}[]};
let draft={question:'',urls:'',scope:'',key:crypto.randomUUID()};
const sourceDraft=new Map<string,{text:string;key:string}>();const cancelKeys=new Map<string,{key:string;revision:number}>();
const resumeKeys=new Map<string,{key:string;revision:number}>();
const selectedVersions=new Map<string,string>();
const clarificationDrafts=new Map<string,{text:string;urls:string;key:string}>();
let parentGoalId:string|undefined;
const element=<K extends keyof HTMLElementTagNameMap>(tag:K,cls='',text?:string)=>{const e=document.createElement(tag);e.className=cls;if(text!==undefined)e.textContent=text;return e;};
function button(text:string,cls:string,action:()=>void){const b=element('button',cls,text);b.type='button';b.addEventListener('click',action);return b;}
function link(text:string,href:string,cls=''){const a=element('a',cls,text);a.href=href;if(href.startsWith('/'))a.addEventListener('click',e=>{if(!e.ctrlKey&&!e.metaKey){e.preventDefault();navigate(href);}});else{a.target='_blank';a.rel='noopener noreferrer';}return a;}
function navigate(path:string){history.pushState({},'',path);route();window.scrollTo(0,0);}
function shell(){app.innerHTML='<header class="topbar"><a class="brand" href="/"><span class="brand-mark">i</span><span>Inquiry</span></a><span class="top-note">有依据地，研究一个问题。</span></header><main id="main"></main><footer>基于公开资料的研究 · 保留来源、分歧与未知</footer>';app.querySelector('a')!.addEventListener('click',e=>{e.preventDefault();navigate('/');});return app.querySelector<HTMLElement>('#main')!;}
function notice(container:HTMLElement,text:string,kind='error'){const p=element('div','notice '+kind,text);p.setAttribute('role',kind==='error'?'alert':'status');container.append(p);return p;}
async function api<T>(path:string,body?:unknown):Promise<T>{
 const options:RequestInit={credentials:'same-origin' as RequestCredentials,method:body===undefined?'GET':'POST',headers:body===undefined?{}:{'Content-Type':'application/json'},body:body===undefined?undefined:JSON.stringify(body)};
 let response=await fetch(path,{...options,signal:AbortSignal.timeout(15000)});
 if(response.status===401){await fetch('/',{credentials:'same-origin',cache:'no-store',signal:AbortSignal.timeout(10000)});response=await fetch(path,{...options,signal:AbortSignal.timeout(15000)});}
 let data:unknown;try{data=await response.json();}catch{throw new Error('服务暂时未返回可读取的结果，请重试。');}
 if(!response.ok){const err=data as {message?:string;code?:string};throw Object.assign(new Error(err.message||`请求未完成（${response.status}）`),{code:err.code,status:response.status});}return data as T;
}
function errorText(error:unknown){
 if(error instanceof DOMException&&['TimeoutError','AbortError'].includes(error.name))return '等待响应超时，请核对当前状态后重试。';
 if(error instanceof TypeError)return '暂时无法连接服务，请检查网络或服务后重试。';
 if(error instanceof Error){const code=(error as Error&{code?:string}).code;const messages:Record<string,string>={revision_conflict:'研究状态已更新，请刷新核对后再试。',request_conflict:'这次提交与先前请求不一致，请重新确认后再试。',not_found:'没有找到这项研究或资料，请核对地址。',capability_denied:'当前操作不被允许，请刷新核对状态。'};if(code&&messages[code])return messages[code];if(/[\u3400-\u9fff]/.test(error.message))return error.message;}
 return '请求未完成，请核对输入和当前状态后重试。';
}
function rootPage(){const main=shell();main.className='create-page';main.innerHTML='<section class="intro"><p class="eyebrow">从问题，到有依据的结论</p><h1>把问题<br><em>研究清楚。</em></h1><p class="intro-copy">先广泛收集，再核对、留存与分析。<br>每一份报告，都能回到它所依据的资料。</p></section><section class="compose-card"><form id="create-form"><label for="question">你想研究什么？</label><textarea id="question" rows="6" maxlength="12000" required placeholder="描述一个需要做决定、比较方案，或深入理解的问题。"></textarea><details id="options"><summary>补充网址与研究范围 <span>可选</span></summary><label for="seed-urls">已有线索 <small>每行一个公开网页，最多20个</small></label><textarea id="seed-urls" rows="3" placeholder="https://…"></textarea><label for="scope">背景、范围与完成标准</label><textarea id="scope" rows="3" maxlength="4000" placeholder="例如：团队背景、关注的时间范围、希望比较哪些选择……"></textarea></details><div class="resource-note"><span class="dot"></span>公开网页 · 两轮资料处理 · 一次修订 · 正在读取运行时限</div><div id="create-error"></div><div class="form-bottom"><p>在本页完成澄清并确认任务清单，再开始执行。</p><button class="primary" type="submit">准备任务清单 <span aria-hidden="true">↗</span></button></div></form></section><section class="method-preview"><span><b>01</b> 发现与留存</span><span><b>02</b> 整理与分析</span><span><b>03</b> 报告与溯源</span></section>';
 void api<{goal_max_wall_ms:number}>('/api/health').then(health=>{
  if(!main.isConnected)return;
  const note=main.querySelector<HTMLElement>('.resource-note')!;
  note.replaceChildren(element('span','dot'),document.createTextNode(`公开网页 · 两轮资料处理 · 一次修订 · 最长${Math.ceil(health.goal_max_wall_ms/60000)}分钟处理`));
 }).catch(()=>{
  if(main.isConnected)main.querySelector<HTMLElement>('.resource-note')!.textContent='公开网页 · 两轮资料处理 · 一次修订 · 时限读取失败';
 });
 const question=main.querySelector<HTMLTextAreaElement>('#question')!,urls=main.querySelector<HTMLTextAreaElement>('#seed-urls')!,scope=main.querySelector<HTMLTextAreaElement>('#scope')!;question.value=draft.question;urls.value=draft.urls;scope.value=draft.scope;if(draft.urls||draft.scope)main.querySelector<HTMLDetailsElement>('#options')!.open=true;
 for(const input of [question,urls,scope])input.addEventListener('input',()=>{draft={question:question.value,urls:urls.value,scope:scope.value,key:crypto.randomUUID()};});
 if(parentGoalId){const context=notice(main.querySelector<HTMLElement>('.compose-card')!,'正在基于先前研究创建一项新研究。原研究与成果保持可读。','info');context.append(link('查看原研究','/research/'+encodeURIComponent(parentGoalId)));}
 const form=main.querySelector<HTMLFormElement>('#create-form')!;form.addEventListener('submit',async e=>{e.preventDefault();const gen=generation;const submit=form.querySelector<HTMLButtonElement>('button')!;const errors=main.querySelector<HTMLElement>('#create-error')!;errors.replaceChildren();submit.disabled=true;for(const input of [question,urls,scope])input.disabled=true;submit.textContent='正在创建…';try{const result=await api<{id:string}>('/api/research',{question:draft.question,scope:draft.scope,parent_goal_id:parentGoalId,prepare:true,seed_urls:draft.urls.split('\n').map(s=>s.trim()).filter(Boolean),request_key:draft.key});if(gen===generation){draft={question:'',urls:'',scope:'',key:crypto.randomUUID()};parentGoalId=undefined;history.replaceState({},'',preparationUrl(result.id));route();}}catch(err){if(gen===generation)notice(errors,errorText(err)+' 内容已保留，可再次提交。');}finally{if(gen===generation){submit.disabled=false;for(const input of [question,urls,scope])input.disabled=false;submit.textContent='准备任务清单 ↗';}}});
}
function latest<T>(data:View,slot:string):T|null {const found=data.outputs.filter(o=>o.artifact.slot===slot).reduce<View['outputs'][number]|undefined>((latest,item)=>!latest||item.artifact.visit>latest.artifact.visit?item:latest,undefined);return found?found.value as T:null;}
function titleOf(question:string){const explicit=question.match(/(?:^|\n)问题[：:]\s*([^\n]+)/);const text=explicit?.[1]||question.split('\n').find(s=>s.trim())||'研究';return text.length>180?text.slice(0,180)+'…':text;}
function stateText(s:Snapshot){if(s.status==='waiting'&&s.current_state==='await_search')return '搜索服务暂不可用';if(s.status==='completed'&&s.business_outcome==='search_unavailable')return '搜索服务暂不可用 · 阶段成果';if(s.status==='completed')return s.business_outcome==='report_ready'?'报告就绪':'资料不足 · 阶段成果';return ({running:'研究进行中',created:'等待开始',waiting:'等待补充资料',blocked:'研究已阻塞',failed:'研究未完成',cancelling:'正在确认停止',cancelled:'已停止'} as Record<string,string>)[s.status]||'状态待核对';}
function researchError(error:NonNullable<Snapshot['error']>){
 if(error.code==='input_timeout')return '等待补充或确认已过期。原问题已保留。';
 if(error.code==='planning_timeout')return '研究规划期限已到，后续研究尚未开始。原问题已保留，可补齐信息后新建研究。';
 const slot=error.path?.match(/^\/outputs\/([^/]+)/)?.[1];
 if(error.code==='artifact_invalid'&&slot){const names:Record<string,string>={plan:'研究计划',candidates:'候选来源',materials:'留存资料',catalogue:'资料整理',analysis:'分析证据',report:'报告'};return `本阶段未提交可接纳的${names[slot]||'成果'}，研究未完成。已有成果仍保留；可调整范围后新建研究。`;}
 if(/[\u3400-\u9fff]/.test(error.message))return error.message;
 return '本阶段执行或检查未能完成，已有成果仍保留。请核对原因后再决定是否新建研究。';
}
function inline(parent:HTMLElement,text:string,citations:Citation[],id:string,links?:ArticleLinks){
 appendInline(parent,splitInline(text),citations,id,links);
}
function appendInline(parent:HTMLElement,pieces:ReturnType<typeof splitInline>,citations:Citation[],id:string,links?:ArticleLinks){
 for(const piece of pieces){
  if(piece.kind==='text'){parent.append(document.createTextNode(piece.text));continue;}
  if(piece.kind==='code'){parent.append(element('code','',piece.text));continue;}
  if(piece.kind==='strong'||piece.kind==='em'){const node=element(piece.kind==='strong'?'strong':'em');appendInline(node,piece.children,citations,id,links);parent.append(node);continue;}
  if(piece.kind==='link'){
   const href=httpHref(piece.href);
   if(!href){appendInline(parent,piece.children,citations,id,links);continue;}
   const anchor=document.createElement('a');anchor.href=href;anchor.rel='noreferrer noopener';anchor.target='_blank';appendInline(anchor,piece.children,citations,id,{aliases:links?.aliases});parent.append(anchor);continue;
  }
  if(piece.kind==='source'){
   const source=resolveSourceMention(piece.mention,links?.sources);
   if(!source){parent.append(document.createTextNode(piece.mention.original));continue;}
   const label=sourceMentionLabel(source,piece.mention.ranges);
   const reference=button(label,'source-reference',()=>void showSource(id,source.artifact_id,undefined,source.source_id,{sha256:source.sha256,ranges:piece.mention.ranges}));
   reference.setAttribute('aria-label',`查看文档依据：${label}`);parent.append(reference);continue;
  }
  const index=resolveCitationIndex(piece.marker.slice(1,-1),citations.length,links?.aliases);
  if(index!==undefined){
   const citation=citations[index];
   const b=button(piece.marker.slice(1,-1),'cite',()=>void showSource(id,citation.artifact_id,citation));
   b.setAttribute('aria-label',`查看来源${index+1}`);
   parent.append(b);
  }else parent.append(document.createTextNode(piece.marker));
 }
}
function markdown(parent:HTMLElement,text:string,citations:Citation[],id:string,links?:ArticleLinks){
 const lines=text.replace(/\r\n?/g,'\n').split('\n');let i=0;
 while(i<lines.length){
  const line=lines[i].trim();if(!line){i++;continue;}
  const fence=fencedBlock(lines,i);
  if(fence){
   if(fence.language==='mermaid'){const figure=element('figure','article-diagram');parent.append(figure);void renderDiagram(figure,fence.text);}
   else{const pre=element('pre','article-code');pre.append(element('code','',fence.text));parent.append(pre);}
   i=fence.next;continue;
  }
  if(quoteLine(lines[i])!==null){
   const quote=element('blockquote','article-quote');
   let paragraph=element('p');
   for(;i<lines.length;i++){
    const content=quoteLine(lines[i]);if(content===null)break;
    if(!content.trim()){if(paragraph.hasChildNodes())quote.append(paragraph);paragraph=element('p');continue;}
    if(paragraph.hasChildNodes())paragraph.append(' ');
    inline(paragraph,content,citations,id,links);
   }
   if(paragraph.hasChildNodes())quote.append(paragraph);
   if(quote.hasChildNodes())parent.append(quote);
   continue;
  }
  if(line.includes('|')&&i+1<lines.length&&/^\s*\|?\s*:?-{3}/.test(lines[i+1])){
   const table=element('table');const wrap=element('div','table-wrap');const cells=(s:string)=>s.trim().replace(/^\||\|$/g,'').split('|').map(s=>s.trim());const header=element('tr');
   for(const cell of cells(line)){const th=element('th');inline(th,cell,citations,id,links);header.append(th);}table.append(header);i+=2;
   while(i<lines.length&&lines[i].includes('|')&&lines[i].trim()){const row=element('tr');for(const cell of cells(lines[i])){const td=element('td');inline(td,cell,citations,id,links);row.append(td);}table.append(row);i++;}
   wrap.append(table);parent.append(wrap);continue;
  }
  const heading=line.match(/^(#{1,4})\s+(.+)/);if(heading){const h=element(heading[1].length<=2?'h2':'h3');inline(h,heading[2],citations,id,links);parent.append(h);i++;continue;}
  const item=listItem(lines[i]);
  if(item){
   const list=element(item.ordered?'ol':'ul');if(list instanceof HTMLOListElement)list.start=item.start;
   while(i<lines.length){
    const current=listItem(lines[i]);if(!current||current.ordered!==item.ordered||current.indent!==item.indent)break;
    const li=element('li');const content=[current.text];i++;
    while(i<lines.length&&lines[i].trim()&&!listItem(lines[i])&&/^ +\S/.test(lines[i])&&!fencedBlock(lines,i)){content.push(lines[i].trim());i++;}
    inline(li,content.join(' '),citations,id,links);
    const childStart=nestedListStart(lines,i,item.indent);
    if(childStart!==null){const nested=[];i=childStart;while(i<lines.length&&(!lines[i].trim()||(lines[i].match(/^ */)?.[0].length??0)>item.indent)){nested.push(lines[i].slice(item.indent+2));i++;}markdown(li,nested.join('\n'),citations,id,links);}
    list.append(li);
    let next=i;while(next<lines.length&&!lines[next].trim())next++;
    const following=next<lines.length?listItem(lines[next]):null;
    if(following&&following.ordered===item.ordered&&following.indent===item.indent)i=next;else break;
   }
   parent.append(list);continue;
  }
  const paragraph=element('p');const chunk=[line];i++;
  while(i<lines.length&&lines[i].trim()&&!/^#{1,4}\s/.test(lines[i].trim())&&!listItem(lines[i])&&!fencedBlock(lines,i)&&quoteLine(lines[i])===null&&!lines[i].includes('|')){chunk.push(lines[i].trim());i++;}
  inline(paragraph,chunk.join(' '),citations,id,links);parent.append(paragraph);
 }
}
function resetRun(){runFor='';runEvents=[];runCursor=0;runEnabled=null;runIssues=[];runFetchNote='';runDropped=0;runSignature='';runSeenId='';runSeenMode=null;resetRunView();}
function runMode():RunMode{try{return sessionStorage.getItem('inquiry-run-mode')==='crew'?'crew':'sequence';}catch{return 'sequence';}}
function setRunMode(mode:RunMode){try{sessionStorage.setItem('inquiry-run-mode',mode);}catch{/* 本次绘制仍使用刚选的视图 */}}
function runSection(){const section=element('section','run-card');const view=element('div','');view.id='run-view';const note=element('p','muted run-note','');note.id='run-note';const live=element('p','run-live','');live.id='run-live';live.setAttribute('aria-live','polite');section.append(view,note,live);return section;}
function syncRun(s:Snapshot){const host=document.querySelector<HTMLElement>('#run-view');const note=document.querySelector<HTMLElement>('#run-note');const live=document.querySelector<HTMLElement>('#run-live');if(!host||!note)return;const mode=runMode();const model=projectRun({title:titleOf(s.inputs.question),status:s.status,stateId:s.current_state,visit:s.visit,outcome:s.business_outcome,enabled:runEnabled,issues:runIssues,fetchNote:runFetchNote,dropped:runDropped,events:runEvents});const last=model.messages[model.messages.length-1];const sig=[mode,s.status,s.current_state,String(s.visit),s.business_outcome||'',model.note,String(model.hidden),model.title,model.elapsedLabel,String(model.working),model.messages.map(m=>m.id+(m.status||'')).join('|'),model.lead.status,model.lead.activity,model.lead.last||'',model.tools.map(t=>t.id+t.status+t.activity+(t.last||'')).join('|')].join('~');note.textContent=model.note;if(sig===runSignature&&host.childElementCount)return;const animate=runSeenMode===mode&&runSeenId!==''&&last?.id!==runSeenId;runSignature=sig;renderRun(host,model,mode,animate,(next)=>{setRunMode(next);resetRunView();runSignature='';if(current)syncRun(current.snapshot);});if(live){if(runSeenId&&last&&last.id!==runSeenId)live.textContent=`${last.fromName}到${last.toName}：${last.label}`;else if(!runSeenId)live.textContent='';}if(last)runSeenId=last.id;runSeenMode=mode;}
async function pullTrace(id:string,gen:number){if(runFor!==id){runFor=id;runEvents=[];runCursor=0;runEnabled=null;runIssues=[];runFetchNote='';runDropped=0;runSignature='';runSeenId='';runSeenMode=null;resetRunView();}try{for(let page=0;page<8;page++){if(gen!==generation)return;const body=await api<TracePage>(`/api/research/${encodeURIComponent(id)}/trace?limit=200&after=${runCursor}`);if(gen!==generation||runFor!==id)return;runEnabled=body.enabled===true;runIssues=Array.isArray(body.issues)?body.issues.filter((item):item is string=>typeof item==='string'):[];const batch=Array.isArray(body.events)?body.events:[];if(!batch.length)break;let advanced=false;for(const item of batch){const cursor=Number(item.cursor);if(!Number.isFinite(cursor)||cursor<=runCursor)continue;const event=item.event;if(!event||typeof event!=='object')continue;runCursor=cursor;advanced=true;const data=event.data&&typeof event.data==='object'?event.data as Record<string,unknown>:{};runEvents.push({id:String(event.id??cursor),kind:String(event.kind??''),state_id:String(event.state_id??''),visit:Number(event.visit??0),timestamp_ms:Number(event.timestamp_ms??0),span_id:String(event.span_id??''),data});}if(!advanced||batch.length<200)break;}if(runEvents.length>2000){runDropped+=runEvents.length-2000;runEvents=runEvents.slice(-2000);}runFetchNote='';}catch{runFetchNote='暂时读不到运行记录。研究状态仍以上方为准。';}}
function detail(data:View,id:string){if(data.engine==='goal'&&data.goal){goalDetail(data,id);return;}const main=shell();main.className='detail-page';const s=data.snapshot;main.append(link('← 新研究','/','back-link'));const address=element('p','research-address');address.append(element('span','','研究地址'),element('code','',location.origin+'/research/'+encodeURIComponent(id)));main.append(address);const heading=element('section','research-heading');heading.append(element('p','eyebrow','研究问题'),element('h1','',titleOf(s.inputs.question)));const full=element('details','question-full');full.append(element('summary','','查看完整问题与范围'),element('pre','',s.inputs.question+'\n\n研究范围：'+s.inputs.scope));heading.append(full);main.append(heading);
 const status=element('section','status-card '+s.status);const row=element('div','status-row');const label=element('div','status-label');if(!terminal.has(s.status)&&s.status!=='blocked')label.append(element('span','pulse'));label.append(element('strong','',stateText(s)));row.append(label);
 if(!data.read_only&&!terminal.has(s.status)&&s.status!=='cancelling')row.append(button('停止研究','quiet danger',()=>void requestCancel(id)));else row.append(button('刷新','quiet',()=>void load(id,true)));status.append(row);
 const active=stages.find(([key])=>key===s.current_state);let description=s.status==='running'?(s.progress.phase==='checking'?'正在核对':'正在进行')+'：'+(active?.[1]||'研究')+(s.visit>1?` · 第${s.visit}轮`:''):s.status==='waiting'?(s.current_state==='await_search'?'搜索服务暂不可用，稍后自动重试。已有资料已保存，也可以停止研究。':'已有内容已保存。可补充公开网址继续；等待超过边界将保留为阶段成果。'):s.status==='cancelled'?'停止已确认。已有资料和阶段成果仍可查看。':s.status==='cancelling'?'停止请求已受理，正在等待执行停止确认。':s.status==='completed'?(s.business_outcome==='search_unavailable'?'搜索服务仍不可用，本次研究已结束。已有资料与阶段成果已保留，可稍后新建研究。':s.business_outcome==='report_ready'?'报告与保存来源已连通。请结合适用条件、限制与未知使用结论。':'现有资料尚不足以形成完整报告，已保存阶段成果与限制。'):'';if(description)status.append(element('p','muted',description));
 const timeline=element('ol','stage-list');for(const [key,name]of stages){const done=data.outputs.some(o=>o.artifact.state_id===key);const item=element('li',(s.current_state===key&&s.status==='running'?'active ':done?'done ':'')+key);item.append(element('span','stage-point',done?'✓':String(stages.findIndex(v=>v[0]===key)+1)),element('span','',name));timeline.append(item);}status.append(timeline);if(s.error)notice(status,researchError(s.error));main.append(status);
 const errors=element('div','read-error');errors.id='read-error';main.append(errors);
 if(data.read_only)notice(main,'这是旧方法的研究记录，保持只读。可查看原有报告、来源与过程。','info');
 if(!data.read_only&&s.status==='waiting'&&s.current_state==='await_sources')waiting(main,id,s.revision);
 const run=runSection();
 const report=latest<Report>(data,'report');if(report){const card=element('section','report-card');const meta=element('div','section-top');meta.append(element('p','eyebrow',report.answer_status==='answered'?'研究报告':'阶段成果'),element('span','muted',`${report.citations.length}条可回溯引用`));card.append(meta);const article=element('article','report-body');markdown(article,report.conclusion,report.citations,id);card.append(article);if(report.limitations.length){const limits=element('section','limitations');limits.append(element('h3','','限制与未决事项'));const ul=element('ul');for(const l of report.limitations)ul.append(element('li','',l));limits.append(ul);card.append(limits);}main.append(card,run);}
 else{main.append(run);const empty=element('section','report-empty');empty.append(element('span','paper-icon','▤'),element('h2','',s.status==='cancelled'?'尚未生成报告':s.status==='completed'?'本次研究未生成报告':s.status==='failed'||s.status==='blocked'?'报告尚未完成':'报告将在研究完成后出现在这里'),element('p','muted','下方可查看已经保存的计划、资料和阶段成果。'));main.append(empty);}
 const allMaterials=data.outputs.filter(o=>o.artifact.slot==='materials').flatMap(o=>(o.value as {items:Material[]}).items.map(item=>({item,visit:o.artifact.visit})));
 const sources=element('section','sources-card');const top=element('div','section-top');top.append(element('h2','','研究资料'),element('span','muted',`${allMaterials.filter(m=>m.item.fact.usable).length}份已保存 · ${allMaterials.length}条处置记录`));sources.append(top);
 if(!allMaterials.length){const candidates=latest<{items:{url:string}[]}>(data,'candidates');sources.append(element('p','muted',candidates?`已发现${candidates.items.length}个候选网址，正在核对与留存。`:'资料将在实际获取并保存后显示。'));}
 for(const {item,visit}of allMaterials){const f=item.fact;const ref=s.accepted_artifacts.find(a=>a.state_id==='capture'&&a.visit===visit&&a.slot===f.snapshot_slot);const row=element('div','source-row');const content=element('div');content.append(element('strong','',f.title||f.final_url||f.requested_url),element('p','source-url',f.final_url||f.requested_url),element('p','source-note',`${f.reason}${f.http_status?' · HTTP '+f.http_status:''} · ${new Date(f.captured_at).toLocaleString('zh-CN')}`));row.append(content);if(ref)row.append(button('查看保存版本','quiet',()=>void showSource(id,ref.id)));else row.append(element('span','badge muted',f.fetch_status==='denied'?'未获取':'不可用'));sources.append(row);}main.append(sources);
 const process=element('details','process-card');process.append(element('summary','','查看研究过程与已保存成果'));const plan=latest<{subquestions:string[];stop_reason:string}>(data,'plan');if(plan){process.append(element('h3','','研究计划'));const ul=element('ul');for(const q of plan.subquestions)ul.append(element('li','',q));process.append(ul);}
 const catalogue=latest<{groups:{topic:string;source_ids:string[]}[];gaps:string[];limitations?:string[]}>(data,'catalogue');if(catalogue){process.append(element('h3','','资料整理'));for(const group of catalogue.groups)process.append(element('p','',`${group.topic} · ${group.source_ids.length}条来源`));for(const gap of catalogue.gaps)notice(process,gap,'info');for(const limitation of catalogue.limitations||[])notice(process,'研究限制：'+limitation,'info');}
 const analysis=latest<{judgments:{text:string;limitations:string[]}[];gaps:string[]}>(data,'analysis');if(analysis){process.append(element('h3','','分析判断'));for(const j of analysis.judgments)process.append(element('p','',j.text));for(const gap of analysis.gaps)notice(process,gap,'info');}main.append(process);
 syncRun(s);
}
const workNames:Record<string,string>={
 align:'锁定要求',scope:'界定范围',collect:'收集证据',analyze:'分析缺口',supplement:'补查',
 synthesize:'综合论证',draft:'撰写初稿',review:'独立评价',revise:'修订成稿'
};
function renderAlignment(value:Alignment):HTMLElement{
 const card=element('section','sources-card goal-alignment');
 card.append(element('h2','','研究目标与验收'),element('p','eyebrow',value.purpose==='decision_consulting'?'决策咨询':'技术调研'));
 const {basis,coverage}=value;
 if(basis.purpose)card.append(element('p','',basis.purpose));
 if(basis.audience)card.append(element('p','muted','报告使用者 · '+basis.audience));
 const list=(title:string,items:string[])=>{
   if(!items.length)return;
   const ul=element('ul');for(const item of items)ul.append(element('li','',item));
   card.append(element('h3','',title),ul);
 };
 card.append(element('p','muted',coverage.selection_reason));
 list('研究范围',basis.scope);
 list('交付物',basis.deliverables);
 list('非目标',basis.non_goals);
 list('限制',basis.constraints);
 const requirements=element('details','question-full');
 requirements.append(element('summary','','查看必答要求与研究路径'));
 const origins:Record<string,string>={original:'原始问题',input:'用户提供的背景',signal:'用户补充',inference:'推断'};
 for(const item of basis.requirements){
   const row=element('section','quality-item');
   row.append(element('h4','',item.id+' · '+item.result),element('p','','达标条件 · '+item.completion));
   row.append(element('p','muted',item.origins.map(origin=>origins[origin.kind]+(origin.basis?' · '+origin.basis:'')).join('；')));
   const mapping=coverage.requirements.find(entry=>entry.requirement_id===item.id);
   if(mapping)row.append(element('p','muted','承接环节 · '+mapping.work_nodes.map(node=>workNames[node]||node).join(' → ')+' · 最终稿独立评价'));
   requirements.append(row);
 }
 card.append(requirements);
 list('假设',basis.assumptions);
 list('未决事项与影响',basis.unknowns.map(unknown=>unknown.missing+' · '+unknown.impact));
 return card;
}
const preparationUrl=(id:string)=>'/?prepare='+encodeURIComponent(id);
const executionUrl=(id:string)=>'/research/'+encodeURIComponent(id);
type PreparationReply={clarification:string;urls:string[];wait_id:string;nonce:string;request_key:string;expected_revision:number};
type PreparationTurn={waitId:string;question:string;answer:string;understanding?:string;correction?:boolean;reply?:PreparationReply};
const preparationDrafts=new Map<string,{text:string;key:string;correction:boolean}>();
const preparationTurns=new Map<string,PreparationTurn[]>();
const preparationSending=new Set<string>();
const preparationRetryAt=new Map<string,number>();
const preparationErrors=new Map<string,string>();
let renderedPreparationHistory='';
function turnsFor(id:string):PreparationTurn[]{
 const known=preparationTurns.get(id);if(known)return known;
 let restored:PreparationTurn[]=[];
 try{
  const value=JSON.parse(sessionStorage.getItem('inquiry-preparation-'+id)||'[]');
  if(Array.isArray(value))restored=value.filter(item=>{
   if(typeof item?.waitId!=='string'||typeof item.question!=='string'||typeof item.answer!=='string')return false;
   const reply=item.reply;
   return reply===undefined||reply?.wait_id===item.waitId&&typeof reply.nonce==='string'&&typeof reply.request_key==='string'&&
    typeof reply.clarification==='string'&&Array.isArray(reply.urls)&&reply.urls.length===0&&Number.isSafeInteger(reply.expected_revision);
  });
 }catch{}
 preparationTurns.set(id,restored);return restored;
}
function savePreparationTurns(id:string,turns:PreparationTurn[]){
 preparationTurns.set(id,turns);
 try{sessionStorage.setItem('inquiry-preparation-'+id,JSON.stringify(turns));}catch{}
}
function rememberTurn(id:string,turn:PreparationTurn){
 const turns=turnsFor(id);
 const index=turns.findIndex(item=>item.waitId===turn.waitId);
 if(index<0)turns.push(turn);else turns[index]=turn;
 savePreparationTurns(id,turns);
}
async function sendPreparationTurn(id:string,turn:PreparationTurn,gen:number){
 const reply=turn.reply;
 if(!reply||preparationSending.has(id))return;
 preparationSending.add(id);
 try{
  await api(`/api/research/${encodeURIComponent(id)}/sources`,reply);
  const {reply:_,...accepted}=turn;
  rememberTurn(id,accepted);
  preparationDrafts.delete(turn.waitId);
  preparationRetryAt.delete(id);
  preparationErrors.delete(id);
 }catch(err){
  const status=(err as {status?:number}|null)?.status;
  if(status!==undefined&&status>=400&&status<500&&status!==401&&status!==408&&status!==429){
   savePreparationTurns(id,turnsFor(id).filter(item=>item.waitId!==turn.waitId));
   preparationDrafts.set(turn.waitId,{text:turn.answer,correction:!!turn.correction,key:crypto.randomUUID()});
   preparationRetryAt.delete(id);
   preparationErrors.set(id,errorText(err)+' 输入已保留。');
  }else{
   preparationRetryAt.set(id,Date.now()+4000);
  }
 }finally{preparationSending.delete(id);}
 if(gen===generation)await loadPreparation(id,true);
}
const approvalKeys=new Map<string,{waitId:string;revision:number;key:string}>();
const outputNames:Record<string,string>={alignment:'目标依据',plan:'研究范围',article:'最终报告',draft:'初稿',analysis:'综合分析',analysis_initial:'首轮分析与缺口',corpus1:'第一轮证据',corpus2:'补查证据',review:'独立评价',archive1:'来源存档',archive2:'补查来源存档'};
const checkNames:Record<string,string>={goal_alignment:'目标、产物和验证覆盖',goal_alignment_semantics:'原始意图独立核对',integrity:'报告与引用完整性',semantic:'最终稿独立验收'};
const checkPurpose:Record<string,string>={
 goal_alignment:'核对每项必需要求是否有真实来源，并对应到实际步骤、产物和必需检查。',
 goal_alignment_semantics:'独立核对计划是否忠实于原问题和已提交的补充，是否遗漏关键要求或预设结论。',
 integrity:'核对引用、保存来源版本、论证来源关系和带引用句子的原文一致性。',
 semantic:'独立对照报告和保存的证据，核对每项任务的达标条件，以及问题覆盖、机制、论证、反证和边界。'
};
function renderChecklist(plan:Pick<Checklist,'proposal'>,value:Alignment,draft=false):HTMLElement{
 const card=element('section','sources-card preparation-checklist');
 card.append(element('h2','',draft?'任务清单草稿':'任务清单'));
 const {basis,coverage}=value;
 const goal=element('section','checklist-goal');goal.append(element('h3','','Goal 与交付物'));
 if(basis.purpose)goal.append(element('p','goal-purpose',basis.purpose));
 const facts=element('dl','checklist-facts');
 const fact=(label:string,items:(string|null)[])=>{const visible=items.filter((item):item is string=>Boolean(item));if(visible.length)facts.append(element('dt','',label),element('dd','',visible.join('；')));};
 fact('交付物',basis.deliverables);fact('面向谁',[basis.audience]);fact('研究范围',basis.scope);
 fact('限制',basis.constraints);fact('范围以外',basis.non_goals);fact('假设',basis.assumptions);fact('未决事项',basis.unknowns.map(x=>x.missing+' · '+x.impact));
 goal.append(facts);card.append(goal);

 const name=(id:string)=>workNames[id]||id;
 const criteria=element('div','checklist-criteria');
 for(const requirement of basis.requirements){
  const row=element('section','quality-item');row.append(element('h4','',requirement.id+' · '+requirement.result));
  const mapping=coverage.requirements.find(entry=>entry.requirement_id===requirement.id);
  const facts=element('dl','checklist-facts');facts.append(element('dt','','达标条件'),element('dd','',requirement.completion));
  if(mapping){facts.append(element('dt','','承接步骤'),element('dd','',mapping.work_nodes.map(name).join('、')),element('dt','','核对产物'),element('dd','',outputNames[mapping.output]||mapping.output),element('dt','','验证器'),element('dd','',checkNames[mapping.check]||mapping.check));}
  row.append(facts);criteria.append(row);
 }
 card.append(element('h3','','逐项目标验收'),criteria);
 const {nodes,outputs,checks}=plan.proposal;
 const work=Object.keys(nodes).filter(id=>id!=='align'&&id!=='approve');
 const ids=new Map(work.map((id,index)=>[id,'step'+index]));
 const produced=(id:string)=>Object.entries(outputs).filter(([,out])=>out.node_id===id).map(([alias])=>outputNames[alias]||alias);
 const graph=element('figure','checklist-graph');
 const diagram=['flowchart LR'];
 for(const id of work){
  // Mermaid identifiers are generated here. The title is reduced to plain text.
  const label=name(id).replace(/[^\p{L}\p{N} _-]/gu,' ');
  diagram.push(`${ids.get(id)}["${label}"]`);
  for(const parent of nodes[id].depends_on)if(ids.has(parent))diagram.push(`${ids.get(parent)} --> ${ids.get(id)}`);
 }
 card.append(element('h3','','执行依赖图'),element('p','muted','箭头指向下游步骤。确认任务清单后，步骤按实际依赖执行。'),graph);
 void renderDiagram(graph,diagram.join('\n'),'执行依赖图');
 const tasks=element('div','preparation-steps');
 for(const id of [...Object.keys(workNames).filter(id=>ids.has(id)),...work.filter(id=>!(id in workNames))]){
  const node=nodes[id],item=element('details','checklist-step');item.append(element('summary','',name(id)));
  const prerequisites=node.depends_on.filter(dep=>ids.has(dep)).map(name);
  const artifacts=Object.values(node.inputs).flatMap(input=>{
   if(input.kind!=='node'||!input.node_id||!ids.has(input.node_id))return [];
   const alias=Object.keys(outputs).find(key=>outputs[key].node_id===input.node_id&&outputs[key].port===input.port);
   return [alias?outputNames[alias]||alias:name(input.node_id)+' · '+(input.port||'步骤产物')];
  });
  const details=element('dl','checklist-facts');
  details.append(element('dt','','前置步骤'),element('dd','',prerequisites.join('、')||'确认任务清单'),element('dt','','输入产物'),element('dd','',[...new Set(artifacts)].join('、')||'研究问题与目标依据'),element('dt','','输出产物'),element('dd','',produced(id).join('、')||'供下游步骤使用'));
  item.append(details);tasks.append(item);
 }
 card.append(element('h3','','步骤与产物详情'),tasks);

 const verifiers=element('div','checklist-verifiers');
 for(const [id,check] of Object.entries(checks)){
  const row=element('details','checklist-step');const phase=check.phase==='plan'?'计划校验':'成果验收';
  row.append(element('summary','',phase+' · '+(checkNames[id]||id)),element('p','',checkPurpose[id]||'按计划配置的验证规则检查。'),element('p','muted','检查对象 · '+(check.targets.length?check.targets.map(alias=>outputNames[alias]||alias).join('、'):'研究问题、目标依据及计划')),element('code','muted',check.checker_ref));
  verifiers.append(row);
 }
 card.append(element('h3','','验证器详情'),verifiers);
 return card;
}
function understandingCard(understanding:string){
 const card=element('div','intent-understanding');
 card.append(element('h3','','我理解你想问的是'),element('p','',understanding));
 return card;
}
function prepareQuestion(main:HTMLElement,id:string,view:View,wait:GoalWait){
 const form=element('form','waiting-card preparation-question');
 const prompt=view.clarification_prompts?.[wait.wait_id];
 form.append(element('h2','','继续澄清'));
 if(prompt){
  form.append(understandingCard(prompt.understanding));
  form.append(element('p','clarification-reason intent-question',prompt.question));
  form.append(element('p','muted',prompt.impact));
 }else{
  form.append(element('p','clarification-reason',wait.reason));
 }
 const label=element('label','','你的回答');label.htmlFor='prepare-answer';
 const input=element('textarea');input.id='prepare-answer';input.rows=3;
 const correctionPrefix='请按这条说明纠正对我的问题的理解：\n';
 input.maxLength=4000-correctionPrefix.length;
 const pending=preparationDrafts.get(wait.wait_id)||{text:'',key:crypto.randomUUID(),correction:false};
 preparationDrafts.set(wait.wait_id,pending);input.value=pending.text;
 function updateDraft(text:string,correction:boolean){
  if(pending.text!==text||pending.correction!==correction)pending.key=crypto.randomUUID();
  pending.text=text;pending.correction=correction;
 }
 input.addEventListener('input',()=>updateDraft(input.value,pending.correction));
 const errors=element('div');
 const send=element('button','primary');send.type='submit';
 const correction=button('', 'quiet',()=>{
  updateDraft(input.value,!pending.correction);renderMode();input.focus();
 });
 const choices=element('div','intent-choices');
 for(const choice of prompt?.choices||[]){
  choices.append(button(choice,'quiet',()=>{
   input.value=choice;updateDraft(choice,false);renderMode();input.focus();
  }));
 }
 function renderMode(){
  const editing=pending.correction;
  label.textContent=editing?'你真正想问的是':'你的回答';
  input.placeholder=editing?'说明哪里理解偏了，以及你想弄清楚什么':'选择一个方向，或用自己的话说明';
  correction.textContent=editing?'返回回答':'纠正理解';
  send.textContent=editing?'发送纠正':'发送回答';
  choices.hidden=editing;
 }
 renderMode();
 const actions=element('div','intent-actions');if(prompt)actions.append(correction);actions.append(send);
 form.append(choices,label,input,errors,actions);main.append(form);
 const busy=()=>turnsFor(id).some(turn=>turn.reply);
 const controls=form.querySelectorAll<HTMLButtonElement|HTMLTextAreaElement>('button,textarea');
 if(busy())for(const control of controls)control.disabled=true;
 form.addEventListener('submit',async event=>{
  event.preventDefault();errors.replaceChildren();
  if(busy())return;
  if(!pending.text.trim()){notice(errors,'请先填写回答。');return;}
  const gen=generation;
  const turn:PreparationTurn={waitId:wait.wait_id,question:prompt?.question||wait.reason,answer:pending.text,
   understanding:prompt?.understanding,correction:pending.correction,
   reply:{clarification:pending.correction?correctionPrefix+pending.text:pending.text,urls:[],wait_id:wait.wait_id,nonce:wait.nonce,
    request_key:pending.key,expected_revision:view.snapshot.revision}};
  preparationErrors.delete(id);
  rememberTurn(id,turn);
  for(const control of controls)control.disabled=true;
  notice(errors,'正在核对发送结果。','info');
  await sendPreparationTurn(id,turn,gen);
 });

}
function renderPreparation(data:View,id:string){
 const main=shell();main.className='detail-page preparation-page';
 const heading=element('header','research-heading');heading.append(element('p','eyebrow','研究准备'),element('h1','',titleOf(data.snapshot.inputs.question)));
 const original=element('details','question-full');original.append(element('summary','','原始问题及研究范围'),element('p','',data.snapshot.inputs.question),element('p','muted',data.snapshot.inputs.scope));heading.append(original);main.append(heading);
 const recorded=turnsFor(id);
 const turns=recorded.filter(turn=>!turn.reply);
 if(recorded.some(turn=>turn.reply))notice(main,'正在核对上一条发送结果。','info');
 const failure=preparationErrors.get(id);if(failure)notice(main,failure);
 if(turns.length){
  const history=element('details','sources-card preparation-history');history.open=!data.task_list;
  history.append(element('summary','','澄清记录'));
  for(const turn of turns){
   const row=element('article','quality-item');
   if(turn.understanding)row.append(element('p','muted',turn.understanding));
   row.append(element('p','clarification-reason',turn.question));
   row.append(element('p','',(turn.correction?'你的纠正 · ':'你的回答 · ')+turn.answer));
   history.append(row);
  }
  main.append(history);
 }
 const snapshot=data.snapshot;
 const indicator=element('section','status-card preparation-status');indicator.setAttribute('role','status');
 const approval=data.goal?.waiting.find(wait=>!wait.consumed&&wait.node_id==='approve');
 const question=data.goal?.waiting.find(wait=>!wait.consumed&&!wait.node_id);
 const alignment=latest<Alignment>(data,'alignment');
 if(data.goal?.nodes.approve?.status==='succeeded'){
  indicator.append(element('h2','','任务清单已确认'),link('查看执行详情',executionUrl(id),'primary'));main.append(indicator);return;
 }
 if(snapshot.error||terminal.has(snapshot.status)||snapshot.status==='blocked'){
  indicator.append(element('h2','','准备未完成'),element('p','muted','原问题和已提交的澄清仍可查看。'));
  if(snapshot.error)notice(indicator,preparationTimeoutLabel(snapshot.current_state,snapshot.error)??researchError(snapshot.error));
  else if(data.goal?.stop?.stop_unknown_runs?.length)notice(indicator,'暂时无法确认模型是否已经停止。可以稍后刷新检查。');
  else if(snapshot.status==='blocked')notice(indicator,'准备过程暂时无法继续。可以刷新检查当前状态。');
  indicator.append(button('重新准备此问题','quiet',()=>{
   const {question,scope,seed_urls}=snapshot.inputs;
   draft={question,scope,urls:seed_urls.join('\n'),key:crypto.randomUUID()};navigate('/');
  }));
  main.append(indicator);return;
 }
 if(approval&&data.task_list&&alignment){
  const plan=data.task_list;
  main.append(renderChecklist(plan,alignment));
  const actions=element('section','status-card preparation-actions'),errors=element('div','confirmation-error');
  actions.append(element('p','muted','确认后开始执行这份任务清单。'));
  const confirm=button('开始执行','primary',()=>{void (async()=>{
   const gen=generation;confirm.disabled=true;errors.replaceChildren();
   const revision=snapshot.revision;
   const old=approvalKeys.get(id);const key=old?.waitId===approval.wait_id&&old.revision===revision?old.key:crypto.randomUUID();
   approvalKeys.set(id,{waitId:approval.wait_id,revision,key});
   try{
    await api(`/api/research/${encodeURIComponent(id)}/approve`,{plan_digest:plan.plan_digest,wait_id:approval.wait_id,nonce:approval.nonce,request_key:key,expected_revision:revision});
    if(gen===generation)navigate(executionUrl(id));
   }catch(err){if(gen===generation)notice(errors,errorText(err));}
   finally{confirm.disabled=false;}
  })();});
  actions.append(confirm,errors);main.append(actions);return;
 }
 if(question&&snapshot.status==='waiting'){prepareQuestion(main,id,data,question);return;}
 const checking=snapshot.current_state==='planning';
 const checkingDraft=data.task_list_draft;
 const rejected=data.evaluations?.some(item=>item.phase==='plan'&&item.verdict!=='pass');
 const updating=turns.length>0;
 const headingText=checking?'正在核对任务清单':rejected?'任务清单未通过核验，正在调整':updating?'正在根据你的补充更新理解':'正在理解你的问题';
 indicator.append(element('h2','',headingText),element('p','muted',checkingDraft?'你可以先查看草稿。核验通过后才能确认。':'研究将在你确认清单后开始。'));
 main.append(indicator);
 if(checkingDraft)main.append(renderChecklist(checkingDraft,checkingDraft.alignment,true));
}
async function loadPreparation(id:string,force=false){
 const gen=generation;if(timer)clearTimeout(timer);
 try{
  const data=await api<View>(`/api/research/${encodeURIComponent(id)}`);if(gen!==generation)return;
  const turns=turnsFor(id);
  const pending=turns.find(turn=>turn.reply);
  const historyKey=JSON.stringify([turns.map(turn=>[turn.waitId,!!turn.reply]),preparationErrors.get(id)]);
  if(!current||data.snapshot.revision>=current.snapshot.revision&&
   (force||current.snapshot.revision!==data.snapshot.revision||historyKey!==renderedPreparationHistory)){
   renderedPreparationHistory=historyKey;
   current=data;const scroll=window.scrollY;renderPreparation(data,id);window.scrollTo(0,scroll);
  }
  if(pending&&!preparationSending.has(id)&&Date.now()>=(preparationRetryAt.get(id)??0)){
   void sendPreparationTurn(id,pending,gen);
  }
  const pollMs=data.goal?.spec.profile_ref==='inquiry-article@6'&&data.snapshot.status==='running'?450:1500;
 if(pending||!terminal.has(data.snapshot.status)&&data.goal?.nodes.approve?.status!=='succeeded')timer=setTimeout(()=>void loadPreparation(id),pollMs);

 }catch(err){
  if(gen!==generation)return;
  if(!current){const main=shell();main.className='detail-page';main.append(element('h1','','暂时无法读取研究准备'));notice(main,errorText(err));main.append(button('重新读取','primary',()=>void loadPreparation(id,true)));}
  timer=setTimeout(()=>void loadPreparation(id),4000);
 }
}
function goalDetail(data:View,id:string){
 const goal=data.goal!,snapshot=data.snapshot,main=shell();main.className='detail-page';
 main.append(link('← 新研究','/','back-link'));const address=element('p','research-address');address.append(element('span','','研究地址'),element('code','',location.origin+'/research/'+encodeURIComponent(id)));main.append(address);
 const heading=element('section','research-heading');heading.append(element('p','eyebrow','研究问题'),element('h1','',titleOf(snapshot.inputs.question)));
 const original=element('details','question-full');original.append(element('summary','','完整问题与研究范围'),element('pre','',snapshot.inputs.question+'\n\n研究范围：'+snapshot.inputs.scope));heading.append(original);if(goal.spec.parent_goal_id)heading.append(link('查看前次研究','/research/'+encodeURIComponent(goal.spec.parent_goal_id),'back-link'));main.append(heading);
 const early=goal.spec.profile_ref==='inquiry-article@4'||isPreparationProfile(goal.spec.profile_ref);
 const status=element('section','status-card '+snapshot.status),row=element('div','status-row goal-status-row');
 const checkFailed=snapshot.status==='failed'&&(snapshot.progress.phase==='goal_checking'||goal.nodes.review?.status==='failed');
 const stopUnknown=(goal.stop?.stop_unknown_runs?.length??0)>0;
 const label=element('strong','',early&&snapshot.status==='running'&&snapshot.current_state==='clarifying'?'正在判断是否需要补充':early&&snapshot.status==='running'&&snapshot.current_state==='planning'?'正在校验研究计划':runStatusLabel(snapshot.status,checkFailed,stopUnknown));
 label.setAttribute('role','status');row.append(label);
 const controls=element('div','status-controls');
 if(!terminal.has(snapshot.status)&&snapshot.status!=='cancelling')controls.append(button('停止研究','quiet danger',()=>void requestCancel(id)));
 controls.append(button('刷新','quiet',()=>void load(id,true)));row.append(controls);status.append(row);
 if(snapshot.status==='cancelling')status.append(element('p','muted','停止请求已受理，尚在等待实际停止确认。'));
 if(snapshot.status==='not_met')status.append(element('p','muted','执行已结束，文章仍未满足全部必需要求。已有文章、资料和缺口均保留。'));
 if(snapshot.status==='stopped')status.append(button('继续这项研究','primary',()=>void requestResume(id)));
 const timeline=element('ol','stage-list');const steps=[['scope','研究范围'],['collect','发现与保存'],['analyze','分析缺口'],['supplement','有界补查'],['synthesize','综合论证'],['draft','初稿'],['review','独立评价'],['revise','修订'],['final_evaluation','最终评价']];
 const aligned=early||goal.spec.profile_ref==='inquiry-article@3';
 if(aligned)steps.unshift(['align','目标与验收']);
 for(const [index,[key,name]]of steps.entries()){const done=key==='final_evaluation'?(data.evaluations||[]).filter(e=>e.phase==='goal_final').length===2:goal.nodes[key]?.status==='succeeded';const active=snapshot.current_state===key||(aligned&&key==='align'&&['planning','clarifying','await_clarification'].includes(snapshot.current_state));const item=element('li',done?'done':active?'active':'');item.append(element('span','stage-point',done?'✓':String(index+1)),element('span','',name));timeline.append(item);}status.append(timeline);
 if(snapshot.current_state==='clarifying'&&snapshot.status==='running')status.append(element('p','muted','正在核对研究对象和用途，研究尚未开始。'));
 if(snapshot.current_state==='planning'&&snapshot.status==='running')status.append(element('p','muted',aligned?'正在确定研究目标、必需交付物与验收条件。':'正在核对研究对象与既定研究路径。'));
 if(snapshot.error)notice(status,(early?preparationTimeoutLabel(snapshot.current_state,snapshot.error):undefined)??researchError(snapshot.error));
 if(early&&snapshot.status==='waiting')goalWaiting(main,id,snapshot.revision,goal);
 main.append(status);
 const errors=element('div','read-error');errors.id='read-error';main.append(errors);
 if(!early&&snapshot.status==='waiting')goalWaiting(main,id,snapshot.revision,goal);
 const alignment=latest<Alignment>(data,'alignment');
 if(alignment)main.append(renderAlignment(alignment));
 const planningFailures=(data.evaluations||[]).filter(item=>item.phase==='plan'&&item.verdict!=='pass');
 if(planningFailures.length&&!alignment){
   const rejected=element('section','sources-card');
   rejected.append(element('h2','','研究计划待修正'));
   for(const evaluation of planningFailures)for(const result of evaluation.evaluation.results){
     if(result.verdict!=='pass')rejected.append(element('p','quality-message',result.message));
   }
   main.append(rejected);
 }
 const articles=data.outputs.filter(o=>o.artifact.slot==='report');
 const selected=selectedVersions.get(id)||(articles.some(o=>o.stage==='revise')?'revise':'draft');
 const output=articles.find(o=>o.stage===selected);
 const run=runSection();
 if(output){
   const report=output.value as Report,card=element('section','report-card');const tabs=element('div','version-tabs');
   for(const o of articles){const b=button(o.stage==='revise'?'最终稿':'初稿',o.stage===selected?'primary':'quiet',()=>{selectedVersions.set(id,o.stage!);detail(data,id);});b.setAttribute('aria-pressed',String(o.stage===selected));tabs.append(b);}card.append(tabs);
   const evaluations=(data.evaluations||[]).filter(e=>Object.values(e.subject.targets||{}).some(t=>t.artifact_id===output.artifact.id&&t.sha256===output.artifact.sha256));
   const finals=evaluations.filter(e=>e.phase==='goal_final');
   card.append(element('p','eyebrow',finalArticleLabel({stage:selected==='revise'?'revise':'draft',goalOutcome:goal.outcome,results:finals.flatMap(e=>e.evaluation.results)})));
   const analysis=data.outputs.find(o=>o.stage==='synthesize'&&o.artifact.slot==='analysis')?.value as {evidence:Evidence[]}|undefined;
   const links:ArticleLinks={aliases:buildCitationAliases(report.citations,analysis?.evidence||[]),sources:buildSourceDocuments(data.outputs)};
   const body=element('article','report-body');markdown(body,report.conclusion,report.citations,id,links);card.append(body);
   if(report.limitations.length){const limits=element('section','limitations');limits.append(element('h3','','限制与未决事项'));for(const l of report.limitations)limits.append(element('p','',l));card.append(limits);}
   const quality=element('section','quality-results');quality.append(element('h2','','该版本的质量评价'));
   if(checkFailed&&selected==='revise')notice(quality,'最终质量检查未完成，当前文章保留可读，不能判为已达标。');
   for(const check of goal.evaluations||[])if(check.error)notice(quality,'检查错误：'+check.check_id+'。已有评价与文章均保留。');
   if(!evaluations.length)quality.append(element('p','muted','尚无针对该确切版本的已接纳评价。'));
   const names:Record<string,string>={Q1:'问题覆盖',Q2:'机制解释',Q3:'跨源综合',Q4:'论证与证据',Q5:'反证与边界',Q6:'成稿与结论',citation_integrity:'引用核对',claim_paragraph:'主张句核对',goal_alignment:'本次目标达成情况'};
   for(const evaluation of evaluations)for(const result of evaluation.evaluation.results){const block=element('section','quality-item '+result.verdict);block.append(element('h3','',`${names[result.id]||result.id} · ${{pass:'达标',fail:'未达标',error:'检查错误'}[result.verdict]||'待核对'}`),element('p','quality-message',result.message));quality.append(block);}card.append(quality);main.append(card,run);
 }else{main.append(run);const empty=element('section','report-empty');empty.append(element('h2','','文章尚未形成'),element('p','muted','下方保留已接纳的范围、资料与分析。'));main.append(empty);}
 const sources=element('section','sources-card');sources.append(element('h2','','研究资料'));
 const packages=data.outputs.filter(o=>o.artifact.slot==='corpus');let count=0;
 for(const pkg of packages){const value=pkg.value as {sources:{source_id:string;origin:string;fact:Fact}[];limitations:string[]};for(const limit of value.limitations)notice(sources,limit,'info');for(const source of value.sources){count++;const fact=source.fact,row=element('div','source-row'),content=element('div');content.append(element('strong','',fact.title||fact.requested_url),element('p','source-url',fact.final_url||fact.requested_url),element('p','source-note',`${source.origin==='user-input'?'用户提供':'搜索发现'} · ${fact.reason}`));row.append(content);if(fact.usable)row.append(button('查看保存版本','quiet',()=>void showSource(id,pkg.artifact.id,undefined,source.source_id)));else row.append(element('span','badge muted','不可作为证据'));sources.append(row);}}
 if(!count)sources.append(element('p','muted','尚无已接纳的资料处置。'));main.append(sources);
 const process=element('details','process-card');process.append(element('summary','','研究范围与分析依据'));
 const plan=data.outputs.find(o=>o.artifact.slot==='plan');if(plan){process.append(element('h3','','必答问题'));for(const q of (plan.value as {subquestions:string[]}).subquestions)process.append(element('p','',q));}
 const analyses=data.outputs.filter(o=>o.artifact.slot==='analysis');for(const o of analyses){const value=o.value as {judgments:{text:string;limitations:string[]}[];gaps:string[]};process.append(element('h3','',o.stage==='synthesize'?'综合判断':'首轮判断'));for(const j of value.judgments)process.append(element('p','',j.text));for(const gap of value.gaps)notice(process,gap,'info');}process.append(diagnosticPanel(id));main.append(process);
 if(terminal.has(snapshot.status)&&snapshot.status!=='stopped')main.append(button('基于此继续研究','quiet',()=>{draft={question:snapshot.inputs.question,scope:snapshot.inputs.scope,urls:snapshot.inputs.seed_urls.join('\n'),key:crypto.randomUUID()};parentGoalId=id;navigate('/');}));
 syncRun(snapshot);
}
function diagnosticPanel(id:string){
 const section=element('section','execution-diagnostics');section.append(element('h3','','执行诊断'));
 const output=element('div');const read=button('读取本研究的运行与预算','quiet',()=>void refresh());
 const download=element('a','quiet','导出观测记录（本页最多100条）');download.href=`/api/research/${encodeURIComponent(id)}/trace/export?limit=100`;download.download='inquiry-trace.json';section.append(read,download,output);
 async function refresh(){read.disabled=true;output.replaceChildren(element('p','muted','正在读取公开运行事实…'));
  try{
   const [budget,trace]=await Promise.all([
    api<{budget:{runs_used:number;used:{active_ms:number;tool_calls:number};incomplete_active_subjects:string[]};available:{active_ms:number;tool_calls:number};effective_limits:{max_runs:number}}>(`/api/research/${encodeURIComponent(id)}/budgets`),
    api<{enabled:boolean;complete:boolean;issues:string[];events:{event:{kind:string;run_id?:string;state_id?:string;milkie_run_id?:string;data?:{code?:string}}}[]}>(`/api/research/${encodeURIComponent(id)}/trace?limit=100`)
   ]);
   if(!section.isConnected)return;output.replaceChildren();
   const unknown=budget.budget.incomplete_active_subjects.length>0;
   output.append(element('p','',`运行 ${budget.budget.runs_used}/${budget.effective_limits.max_runs} 次 · 工具调用 ${budget.budget.used.tool_calls} 次 · 剩余工具额度 ${budget.available.tool_calls} 次`),element('p','muted',`已记录活动时间 ${(budget.budget.used.active_ms/1000).toFixed(1)} 秒${unknown?'（计量有缺口）':''} · 剩余活动额度 ${(budget.available.active_ms/1000).toFixed(1)} 秒。未知用量不补零。`));
   if(!trace.enabled||!trace.complete)notice(output,'观测记录未完整采集'+(trace.issues.length?'：'+trace.issues.join('、'):'')+'。业务结果仍以文章及评价为准。','info');
   const records=element('details');records.append(element('summary','',`查看本页 ${trace.events.length} 条阶段、Agent与工具记录`));
   for(const item of trace.events){const event=item.event;records.append(element('p','diagnostic-event',`${event.state_id||'研究'} · ${event.kind}${event.data?.code?' · '+event.data.code:''}${event.milkie_run_id?' · Agent '+event.milkie_run_id:''}${event.run_id?' · '+event.run_id:''}`));}output.append(records);
  }catch(err){if(section.isConnected){output.replaceChildren();notice(output,errorText(err)+' 可重试读取；文章和评价保持原状态。');}}
  finally{read.disabled=false;}
 }
 return section;
}
function goalWaiting(main:HTMLElement,id:string,revision:number,goal:Goal){
 const wait=goal.waiting.find(w=>!w.consumed);if(!wait)return;
 const early=goal.spec.profile_ref==='inquiry-article@4';
 const card=element('section',early?'waiting-card clarification-card':'waiting-card');
 card.append(element('h2','',early?'等待你补充':'澄清研究问题或补充资料'));
 if(early)card.append(element('p','muted','研究尚未开始。请回答下面的问题，也可以用自己的话说明。'));
 card.append(element('p','clarification-reason',wait.reason));
 const form=element('form'),label=element('label','','澄清内容');label.htmlFor='clarification';const text=element('textarea');text.id='clarification';text.rows=3;text.maxLength=4000;text.placeholder='补充已知信息，或说明目前未知以及能否按条件继续';
 const urlLabel=element('label','','补充公开网址（可选，每行一个）');urlLabel.htmlFor='goal-sources';const urls=element('textarea');urls.id='goal-sources';urls.rows=3;
 const state=clarificationDrafts.get(id)||{text:'',urls:'',key:crypto.randomUUID()};clarificationDrafts.set(id,state);text.value=state.text;urls.value=state.urls;
 const error=element('div'),submit=element('button','primary','补充并继续');submit.type='submit';
 for(const input of [text,urls])input.addEventListener('input',()=>{state.text=text.value;state.urls=urls.value;state.key=crypto.randomUUID();});
 form.append(label,text,urlLabel,urls,error,submit);form.addEventListener('submit',async e=>{e.preventDefault();submit.disabled=true;try{await api(`/api/research/${encodeURIComponent(id)}/sources`,{clarification:state.text,urls:state.urls.split('\n').map(s=>s.trim()).filter(Boolean),wait_id:wait.wait_id,nonce:wait.nonce,request_key:state.key,expected_revision:revision});clarificationDrafts.delete(id);await load(id,true);}catch(err){notice(error,errorText(err)+' 输入已保留，可刷新核对。');}finally{submit.disabled=false;}});card.append(form);main.append(card);
}
function waiting(main:HTMLElement,id:string,revision:number){const card=element('section','waiting-card');card.innerHTML='<h2>补充一点线索，继续研究</h2><p>提供能弥补缺口的公开网页，每行一个。提交时会核对当前研究版本。</p><form><label for="additional-sources">补充网址</label><textarea id="additional-sources" rows="3" required placeholder="https://…"></textarea><div class="source-error"></div><button class="primary" type="submit">补充并继续 →</button></form>';const input=card.querySelector('textarea')!;const state=sourceDraft.get(id)||{text:'',key:crypto.randomUUID()};sourceDraft.set(id,state);input.value=state.text;input.addEventListener('input',()=>{state.text=input.value;state.key=crypto.randomUUID();});card.querySelector('form')!.addEventListener('submit',async e=>{e.preventDefault();const gen=generation;const submit=card.querySelector('button')!;submit.disabled=true;try{await api(`/api/research/${encodeURIComponent(id)}/sources`,{urls:state.text.split('\n').map(v=>v.trim()).filter(Boolean),request_key:state.key,expected_revision:revision});if(gen===generation){sourceDraft.delete(id);await load(id,true);}}catch(err){if(gen===generation){notice(card.querySelector<HTMLElement>('.source-error')!,errorText(err)+' 已保留网址；请刷新核对状态。');}}finally{submit.disabled=false;}});main.append(card);}
async function requestCancel(id:string){const gen=generation;const saved=cancelKeys.get(id)||{key:crypto.randomUUID(),revision:current?.snapshot.revision??0};cancelKeys.set(id,saved);try{await api(`/api/research/${encodeURIComponent(id)}/cancel`,{request_key:saved.key,expected_revision:saved.revision});if(cancelKeys.get(id)===saved)cancelKeys.delete(id);if(gen===generation)await load(id,true);}catch(err){if(gen===generation){if(err instanceof Error&&(err as Error&{code?:string}).code==='revision_conflict')cancelKeys.delete(id);notice(document.querySelector<HTMLElement>('#read-error')!,errorText(err)+' 可刷新后再次请求停止。');}}}

async function requestResume(id:string){const gen=generation;const saved=resumeKeys.get(id)||{key:crypto.randomUUID(),revision:current?.snapshot.revision??0};resumeKeys.set(id,saved);try{await api(`/api/research/${encodeURIComponent(id)}/resume`,{request_key:saved.key,expected_revision:saved.revision});if(resumeKeys.get(id)===saved)resumeKeys.delete(id);if(gen===generation)await load(id,true);}catch(err){if(gen===generation){if(err instanceof Error&&(err as Error&{code?:string}).code==='revision_conflict')resumeKeys.delete(id);notice(document.querySelector<HTMLElement>('#read-error')!,errorText(err)+' 可刷新后再次请求继续。');}}}

async function load(id:string,force=false){const gen=generation;if(timer)clearTimeout(timer);try{const dataPromise=api<View>('/api/research/'+encodeURIComponent(id));const tracePromise=pullTrace(id,gen);const data=await dataPromise;await tracePromise;if(gen!==generation)return;if(data.goal&&isPreparationProfile(data.goal.spec.profile_ref)&&data.goal.nodes.approve?.status!=='succeeded'){history.replaceState({},'',preparationUrl(id));route();return;}if(!app.inert&&(!current||force||data.snapshot.revision!==current.snapshot.revision)){const scroll=window.scrollY;current=data;detail(data,id);window.scrollTo(0,scroll);}else document.querySelector('#read-error')?.replaceChildren();syncRun(data.snapshot);if(app.inert||!terminal.has(data.snapshot.status))timer=setTimeout(()=>void load(id),1500);}catch(err){if(gen!==generation)return;if(!current){const main=shell();main.className='detail-page';main.append(link('← 新建研究','/','back-link'),element('h1','','暂时无法读取这项研究'),element('p','muted',errorText(err)),button('重新读取','primary',()=>void load(id,true)));}else{const target=document.querySelector<HTMLElement>('#read-error')!;target.replaceChildren();notice(target,errorText(err)+' 当前仍显示上次已确认的内容。');target.append(button('重试读取','quiet',()=>void load(id,true)));}timer=setTimeout(()=>void load(id),4000);}}
function closeDrawer(){drawerVersion++;drawer.replaceChildren();document.body.classList.remove('drawer-open');app.inert=false;if(focusBeforeDrawer?.isConnected)focusBeforeDrawer.focus();focusBeforeDrawer=null;}
async function showSource(id:string,artifact:string,citation?:Citation,sourceId=citation?.source_id,selection?:SourceSelection){const gen=generation;const version=++drawerVersion;if(!app.inert)focusBeforeDrawer=document.activeElement as HTMLElement;app.inert=true;drawer.innerHTML='<div class="drawer-backdrop"></div><aside class="source-drawer" role="dialog" aria-modal="true" aria-labelledby="source-heading"><div class="drawer-head"><h2 id="source-heading">保存的来源</h2><button type="button" class="quiet close" aria-label="关闭来源面板">✕</button></div><div class="drawer-content"><p class="muted">正在读取保存版本…</p></div></aside>';document.body.classList.add('drawer-open');if(selection)drawer.querySelector('#source-heading')!.textContent='文档依据';drawer.querySelector('.close')!.addEventListener('click',closeDrawer);drawer.querySelector('.drawer-backdrop')!.addEventListener('click',closeDrawer);(drawer.querySelector('.close') as HTMLButtonElement).focus();const content=drawer.querySelector<HTMLElement>('.drawer-content')!;
 try{const saved=await api<Saved>(`/api/research/${encodeURIComponent(id)}/artifacts/${encodeURIComponent(artifact)}${sourceId?'?source_id='+encodeURIComponent(sourceId):''}`);if(gen!==generation||version!==drawerVersion)return;if((citation&&citation.sha256!==saved.artifact.sha256)||(selection&&selection.sha256!==saved.artifact.sha256))throw new Error('引用与保存版本不一致。');if(!saved.value?.paragraphs)throw new Error('这份资料没有可读取的规范化正文。');if(selection&&(saved.value.fact.source_id!==sourceId||!selection.ranges.every(r=>r.start>=0&&r.end>=r.start&&r.end<saved.value!.paragraphs.length)))throw new Error('资料定位与保存版本不一致。');content.replaceChildren();const f=saved.value.fact;content.append(element('h3','',f.title||'来源内容'),link(f.final_url||f.requested_url,f.final_url||f.requested_url,'source-link'),element('p','muted',`保存于 ${new Date(f.captured_at).toLocaleString('zh-CN')}`));const fingerprint=element('details','fingerprint');fingerprint.append(element('summary','','核对内容版本'),element('code','',saved.artifact.sha256));content.append(fingerprint);if(f.truncated)notice(content,'规范化内容受大小边界限制；当前展示的是已保存节选。','info');const paragraphs=element('div','source-paragraphs');content.append(paragraphs);const draw=(all:boolean)=>{paragraphs.replaceChildren();const selected=citation?.paragraph;const ranges=selection?.ranges??(selected===undefined?[]:[{start:selected,end:selected}]);for(let index=0;index<saved.value!.paragraphs.length;index++){if(!all&&ranges.length&&!ranges.some(r=>index>=r.start-1&&index<=r.end+1))continue;if(!all&&!ranges.length&&index>=12)continue;const p=element('p',ranges.some(r=>index>=r.start&&index<=r.end)?'selected':'');p.append(element('span','paragraph-number',`第${index+1}段`));const text=saved.value!.paragraphs[index];if(index===selected&&citation&&text.includes(citation.quote)){const position=text.indexOf(citation.quote);p.append(document.createTextNode(text.slice(0,position)),element('mark','',citation.quote),document.createTextNode(text.slice(position+citation.quote.length)));}else p.append(document.createTextNode(text));paragraphs.append(p);}if(!all)paragraphs.append(button('查看全部已保存内容','quiet',()=>draw(true)));};draw(false);}
 catch(err){if(gen===generation&&version===drawerVersion){content.replaceChildren();notice(content,errorText(err));content.append(button('重试','quiet',()=>void showSource(id,artifact,citation,sourceId,selection)));}}
}
function route(){generation++;if(timer)clearTimeout(timer);current=null;resetRun();closeDrawer();document.documentElement.dataset.build=import.meta.env.VITE_BUILD_SHA||'development';const match=location.pathname.match(/^\/research\/([^/]+)$/);if(match){const main=shell();main.className='detail-page';main.append(element('p','muted loading','正在读取研究…'));void load(decodeURIComponent(match[1]));}else{const preparation=new URLSearchParams(location.search).get('prepare');if(preparation){const main=shell();main.className='detail-page';main.append(element('p','muted loading','正在读取研究准备…'));void loadPreparation(preparation);}else rootPage();}}
window.addEventListener('popstate',route);window.addEventListener('keydown',e=>{if(e.key==='Escape')closeDrawer();if(e.key==='Tab'&&app.inert){const focusable=[...drawer.querySelectorAll<HTMLElement>('button,a[href],textarea,input')];const first=focusable[0],last=focusable[focusable.length-1];if(e.shiftKey&&document.activeElement===first){e.preventDefault();last?.focus();}else if(!e.shiftKey&&document.activeElement===last){e.preventDefault();first?.focus();}}});route();
