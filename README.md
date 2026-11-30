# Inquiry

以证据推进判断的研究应用：发现来源、探活留存、整理、证据分析和报告，支持有界补查及用户补充网址。

TypeScript Web → 薄 Rust Web 宿主 → TaskLoop Rust crate。Inquiry 提供研究 Skill、Playbook/Schema、公开网页工具与领域质量检查；TaskLoop 封装执行、状态推进、产物接纳、隔离和故障处理。应用不读取框架内部表，不建设第二套执行状态机。

详细报告可在执行配置中显式设置 `article_writing_budget: {"draft_ms":600000,"revise_ms":450000}`。省略时两者均为300000毫秒。原生搜索模式还可设置 `article_synthesis_ms: 900000`，仅调整最终综合阶段；省略时仍为450000毫秒。HTTP模式的初析与综合共用入口，拒绝该覆盖配置，继续使用默认300000毫秒。各阶段配置须大于90000毫秒且不超过实际Goal活动时间，整次研究缺省以30分钟为上限。详细研究可显式设置 `article_goal_ms: 3600000`，同时约束墙钟与活动时间，允许值须大于90000毫秒且不超过3600000毫秒。页面按实际配置显示总时限。

## 本地运行

需要 Rust 1.91.1+、Node 20.19+、curl、Codex CLI **0.166.0** 和固定 Milkie CLI 构建（Goal 协议构建 `2eb8d9aaaf0daa1efff8feabf06f6e9c874e8e3e`，Milkie #283候选，尚未合入；未发布包）。研究执行登记两档：较高档 `gpt-6.1-sol/high`，较低档 `gpt-6-astra/medium`。Playbook 把分析绑到较高档，其余工作状态绑到较低档；任务事实为 `difficulty=hard` 时，Inquiry 把较低档状态改选较高档。TaskLoop 不判断难易，流程定义没有模型字段。工具调用预算仍是分析 80 次、其余工作状态 40 次。未登记的模型或推理强度被拒绝，没有执行器回退。当前代码固定 TaskLoop `6a2483aa101d7f73f49f842d44db19286a9d01bc`，通过公开 Goal/DAG 接口运行方法 0.4.5；精确依赖以 Cargo.toml/Cargo.lock 为准。原生 Codex 还需要同版本的 `codex-code-mode-host` 辅助二进制，两者通过任务专用 PATH 选择。

宿主必须提供 `INQUIRY_EXECUTION_CONFIG` 指向绝对路径 JSON，基础字段必填；codex_binary和reuse_native_login为显式可选项。配置结构见[执行配置示例](docs/examples/execution.json)；其中限额仅展示字段，**不是默认或已经批准的生产取值**，真实运行前须由宿主固定。`node`、`milkie_cli`、`connection_file`均为实际绝对文件路径；`config_dir`与`session_dir`须提前准备且不与框架存储重叠；默认使用互不包含的专用目录，显式复用登录的例外见下文。一次加载接受一档。连接文件只接受该档的[规范字段](docs/examples/connection.json)，不从环境继承模型/凭据。示例连接是较高档 `gpt-6.1-sol`。较低档把同一结构里的模型写成 `gpt-6-astra`，并把专用原生配置的推理强度写成 `medium`。

未提供`codex_binary`时，`config_dir/config.toml`的 `model_reasoning_effort` 必须等于该连接模型的已登记推理强度：较高档 `high`，较低档 `medium`。所有模式均不选择覆盖profile。显式提供固定Codex绝对文件`codex_binary`且模型为较高档时，应用在自身私有目录生成启动器，仅对子进程强制high，不修改配置文件。较低档的启动器注入 medium。宿主可显式设置`reuse_native_login=true`复用已有登录，此时须提供codex_binary，并令session_dir指向config_dir/sessions既有实际目录；业务/Trace/Milkie存储仍保持独立。原生CLI正常管理该登录及本次会话，应用不复制凭据。原生登录由宿主在该目录准备，应用不复制、不读取或回显`auth.json`。配置通过只说明可装配，登录、CLI版本和模型权限仍由实际执行确认。Codex可执行文件必须在宿主PATH中；不自动替换全局安装。

研究准备可选用本地模型。在执行配置加入 `"preparation_model":{"connection_file":"/绝对路径/connection.json","config_dir":"/绝对路径/pi-config","session_dir":"/绝对路径/pi-sessions"}`。连接使用 Milkie 的 `agent-cli`、`pi` 及 `provider/model`。专用 Pi 配置中的 `models.json` 须为该模型声明 `openai-completions` 与 `http://127.0.0.1:端口/v1`。由宿主提前启动服务、准备专用 Pi 配置和会话目录。该配置用于判断首问是否需要澄清，并加速明确需要的第一条追问。后续对话、明确题、独立校验及确认后的研究走原生连接。

```sh
npm ci --prefix web
VITE_BUILD_SHA=$(git rev-parse HEAD) npm run build --prefix web
INQUIRY_EXECUTION_CONFIG=/absolute/path/execution.json cargo run --locked
```

打开 http://127.0.0.1:3410 。只监听本地，不是多用户托管服务。`INQUIRY_PORT` 可指定非零端口，`INQUIRY_DATA_DIR` 可指定私有工作目录，默认为 `data/`。取消请求与取消确认分开；退出使用正常中断并等待执行器停止。刷新原研究地址可恢复视图，不自动重新执行未知工作。

创建页填写问题，网址/范围可选；详情页显示实际阶段、已接纳资料、报告和限制。引用打开保存版本并定位段落，不以当前远端网页替代历史内容。必要澄清可补充文本和网址；失败、未达标或停止保留已有内容。初稿与最终稿分别展示确切版本的质量评价，旧方法记录保持只读。

公开 HTTP(S) 获取每页正文上限1MiB、最多5次重定向，逐跳检查DNS并固定目标IP，拒绝内网、凭据URL和非80/443端口；一期不支持PDF/OCR或登录网页。规范化节选会标记截断。网络实现依据 [curl connect-to](https://curl.se/docs/manpage.html#--connect-to) 与 [IANA 特殊地址注册表](https://www.iana.org/assignments/iana-ipv4-special-registry/)。网页是非可信文本，不能向Agent授予额外工具或权限。系统DNS不可用时，宿主可显式设置 `INQUIRY_DNS_MODE=cloudflare-doh` 使用固定Cloudflare HTTPS解析；默认system。此模式仍校验全部A/AAAA地址并固定目标IP，失败不换解析器，`/api/health`显示所选模式。详见[设计中的网络边界](docs/design/7-deep-article-quality-loop.md#8-apicli)。

方法0.4.5固定为范围、资料获取、分析、有界补查、综合、初稿、独立评价、一次修订及最终评价，无回边。每轮最多8条查询和20个实际来源候选，保存正文和原文档案分别有容量上限。作者通过授权工具分段读取资料，评价者读取独立 CheckInput 和保存证据；引用核对与 Q1–Q6 语义评价分别运行。只有针对确切最终稿的两项必需评价全部通过才达标。

缺省总墙钟/活动时长上限30分钟、16 Run、300次 TaskLoop 工具调用，单项入口另有时间/调用限制，保留最后2次提交。原生采集在一个Run内逐次调用搜索和单页获取工具；搜索恢复、DNS和重定向可能产生多个网络请求，另外保留获取事实，不把工具调用数混为网络请求数。边界耗尽不保证文章成功。旧方法0.3.7资源保持原样，用于历史记录解释。

原始网页、运行目录和审计日志均为本地私有数据，不进入公开仓库。引用检查仅证明版本/定位/分析关系一致；产品中的独立语义评价也不代替最终效果实验。旧`research-audit.ndjson`原样保留；新执行诊断由TaskLoop统一元数据Trace与预算事实承接，不再另写原始工具正文日志。原生功能会话仍位于宿主提供的专用会话目录，不受Trace TTL代删；未知用量不补零。

## 验证与状态

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
npm test --prefix web
npm run build --prefix web
```

确定性测试不是实际模型研究。研究集成分支 `feat/2-research-web-mvp` 已有真实六阶段报告、引用回溯、停止/隔离与 Web 驾驶证据，迁移 PR #4 和搜索恢复 PR #6 均已合入该分支；应用尚未进入 main。两轮质量对照均为 FAIL，第三轮为 BLOCKED，不宣称已优于直接生成。各证据仅支持其绑定候选及记录范围，不能当作当前 #7 新质量闭环已验收。

`feat/7-deep-article-quality-loop` 承接已集成实现；产品基线已于2026-11-13由用户确认，[设计（产品基线v0.2、技术契约v0.8）](docs/design/7-deep-article-quality-loop.md)及新闭环已实现待验收。当前确定性检查不能证明深度文章质量；正式生成前必须冻结输入、模型、规则、预算与匿名映射，旧实验不改写。

- [实现与验收 Issue #2](https://github.com/xforce-io/inquiry/issues/2)
- [唯一实现 L2 与实验协议](docs/design/2-research-web-mvp.md)
- [功能验证手册](.agents/skills/verify-inquiry/SKILL.md)
- [名词表](docs/glossary.md)
- [前置领域设计](docs/design/1-minimal-research-loop.md)
- [TaskLoop 已交付 PR #4](https://github.com/xforce-io/taskloop/pull/4)

#7 首篇真实复杂文章在 `78ce9da` 完成初稿、独立评价与一次修订，终态 **未达标**：Vertex 专属资料抓取失败，关键用户路径和产品边界仍有决定性缺口。最终原生检查拒绝，最终语义评价未启动；本批对照/效果评价依协议停止。详见[首篇记录](docs/experiments/7-first-article-78ce9da.md)。采集修复和后续验证进行中，不能宣称深度文章能力已通过。

## 执行诊断与迁移状态（Issue #3）

阶段策略由TaskLoop强制，分析80、其它40、最后2次仅允许产物提交；失败准入扣额，拒绝探索不吃提交保留。阶段/检查时间显式继承原任务剩余，任务active缺省上限为30分钟。方法0.3.7的`_taskloop_budget`元数据不进入业务回执/产物。

本地会话内的只读入口：`GET /api/research/{id}/trace?limit=100`、`/trace/export?limit=100`、`/budgets`。Trace支持可选`run_id`及`after`游标，limit必须为1–1000；导出同样有界。旧未采集实例返回未知/disabled或缺口，不补造历史。Host/Origin/session边界保持，不提供正文采集。详情页在研究开始后用运行时序或运行编制显示已经记到的动作，不另设监控页面。

启动器已使用MilkieExecutor并开启宿主显式容量/保留的metadata-only治理；SIGINT/SIGTERM及HTTP服务异常均等待Runtime停止。真实原生Codex+实际Milkie+本机401端点测试核对请求high、失败关联、原生取消和正常关闭；该端点没有真实模型或账号，不代表真实研究验收。

真实Vertex报告/引用与浏览器迁移验收仍未完成；两次旧Vertex失败和#2质量实验FAIL保持，不启动第三轮SOTA实验。详细规格见[迁移设计](docs/design/3-milkie-trace-research-migration.md)，验收地图见[执行与Trace](.agents/skills/verify-inquiry/features/execution.md)。

方法0.3.7的来源发现显式读取授权的历史缺口、候选查询和资料索引，首次无历史也可运行。搜索工具每次最多3次获取尝试、总等待30秒，遵守Retry-After并共享冷却；持续不可用显示专门等待，60秒后自动继续，仍共享原每状态3次访问上限。页面可停止，耗尽后保留资料并明确服务不可用；真正缺少用户资料沿用补来源入口。查询记录由实际搜索回执核对，旧实例和质量实验结果不改写。


2026-11-14：固定Sol/high的0826faf重试已跑完8个工作节点，最终为`not_met`，未证明深度文章达标；初稿独立评价Q1/Q2/Q5/Q6失败，最终原生检查拒绝决定性缺口，最终语义评价未调用。累计25个模型入口（研究23、代码审查2），后续对照未启动。已据真实记录修复原文档案容量利用、原有发现候选补查及引用提交/回溯；修复候选仍须冻结复验，不能据确定性测试宣称研究质量提高。详见[完整进展与失败依据](docs/plan/7-deep-article-quality-loop.md)。

2026-11-14按用户要求，本轮搜索固定为DuckDuckGo HTML（`duckduckgo-html`），不再请求Brave，不自动轮换供应方；无需新增API认证。搜索仍只负责发现，正文另行抓取、保存和校验，Q1–Q6与原问题不变。旧Brave失败和实验结果保留，新方法0.4.2须重新登记验证。


2026-11-15原生搜索候选：执行配置显式`native_search: true`后，Planner、范围规划及初次分析通过Milkie授权Codex原生live搜索；综合、写作和评价不启用搜索。候选来源以宿主验证的原生回执为准，正文独立抓取保存；没有DuckDuckGo/Brave自动回退。省略或false保留既有HTTP模式。`/api/health.search_provider`显示实际装配。原生搜索服务已真实取得结果，但Inquiry新原题文章和效果评价尚未验证通过。


8114bd7原题首试保留FAIL：scope已完成8条查询/58条结果，但在180秒阶段时限前未提交计划，原生停止确认、没有文章。方法0.4.3候选只将原生scope设为300秒，整体仍30分钟；尚未经新模型验证。完整后续批次预计使总46入口达到48，未获具体扩额前不启动新模型。


原生第二次原题尝试87f827f保留FAILED：范围189秒成功，首轮17份正文原始/规范化摘要通过，初次分析300秒超时并停止，无文章；[记录](docs/experiments/7-87f827f-attempt.md)。方法0.4.4候选仅澄清来源读取1–8段、给出合法例子和next_start/has_more，保持Schema严格拒绝超界与所有研究质量标准。它尚未经新模型验证，不将零模型分页回归当成文章达标。


fc11740原题尝试保留FAILED：[记录](docs/experiments/7-fc11740-attempt.md)。初次分析285秒成功，原参数拒绝未再出现；两轮37份可用正文快照的原文/规范化摘要通过，但最终综合300秒取消，无文章。方法0.4.5候选仅将原生最终综合设为450秒，初次分析300秒、整个Goal1800秒保持；尚待新批真实验证，不将阶段推进当文章质量通过。
