(()=>{
const {len,sp,fit,pad,lr,center,tr,trL,ps,pr,wrap,box,rule,g,mark,spin,sel,dim,cls,keys,para,user,prose,tool,res,outcome,table,def}=TUI;
const GC='Context, cost & model',GS='Sessions & setup',GF='System feedback';
const ov=(rows,W,M,t,r,c)=>box(rows,W,{t:[[t,'b']],r:r?[[r,'d']]:null,c:c||(M?'i':'ac'),k:M?'h':'r'});
const err=(t,W,M)=>para([g(M,'✗','error','er'),sp(1)],t,W,'er');
/* L2·17 context meter */
def({id:'ctxmeter',list:2,no:'17',name:'Context-window meter',grp:GC,
desc:'10-cell bar in the footer. Accent below 80%, attention from 80% with ▲. At 90% a notice row appears above the input; at 95% auto-compact runs and a compaction marker (L2·21) lands in the thread.',
vs:'Claude Code only warns near the limit ("Context left until auto-compact: 8%"). A persistent meter lets you compact on your own schedule.',
node:['footer.context',{used:'number',limit:'number',warnAt:'0.8',compactAt:'0.95',state:'"ok" | "warn" | "compacting" | "unknown"'}],
base:{ctx:62},
fn:(p,W,M)=>{const f=TUI.foot({mode:'accept',hints:'esc stop',tok:'124k',cost:'$1.82',model:'claude-opus-4.1',ctx:p.ctx},W,M);
 if(p.v==='near')return[...para([g(M,'▲','warn','at'),sp(1)],'Context 92%. Auto-compact runs at 95%; /compact now keeps you in control.',W,'at'),...f];
 if(p.v==='run')return[fit([spin('ac'),[' compacting 14 turns…','d']],W),...f];
 if(p.v==='err')return[...err('Compaction failed: summary exceeded the model limit. /new starts fresh; /compact 8 keeps only the last 8 turns.',W,M),...f];
 if(p.v==='unk')return TUI.foot({mode:'accept',hints:'esc stop',tok:'124k',cost:'$1.82',model:'qwen3-coder:30b',ctx:null},W,M).map(l=>l);
 return f},
st:[['default',{},'/context breakdown'],['focused',null,'','Not focusable; /context opens the breakdown.'],['warn 82%',{ctx:82},'/compact|/context'],['near limit',{ctx:92,v:'near'},'/compact now'],['loading',{ctx:95,v:'run'},'esc cancel compaction'],['empty',{v:'unk'},'—','Local model with unknown limit: the meter is hidden and the slot collapses; tokens still show.'],['error',{ctx:96,v:'err'},'/new|/compact 8'],['disabled',null,'','Turned off with statusline.context = false.']]});

/* L2·18 context breakdown */
const CAT=[['system','S','ch',3.1],['tools','T','lv',12.4],['memory','M','at',4.2],['messages','H','ac',104.3],['free','·','dd',76]];
def({id:'context',list:2,no:'18',name:'Context breakdown (/context)',grp:GC,
desc:'A grid where each cell is 2k tokens (1 cell = 1 column at 40 cols, 2 at 80). Colour fills by category; in mono each cell is its category letter. Legend with exact counts beside (80) or below (40).',
vs:'Claude Code\'s /context grid uses coloured glyphs only. Letters make the mono version exact, and the grid width follows the terminal instead of wrapping.',
node:['contextGrid',{limit:'number',parts:'{ key, label, tokens }[]',cell:'number (tokens per cell)'}],
base:{},
fn:(p,W,M)=>{const wide=W>=64,cols=wide?20:18,cellW=wide?2:1,N=100;const per=200/N;let seq=[];CAT.forEach(([n,l,c,k])=>{for(let i=0;i<Math.round(k/per);i++)seq.push([l,c])});seq=seq.slice(0,N);while(seq.length<N)seq.push(['·','dd']);
 if(p.v==='empty')seq=seq.map((x,i)=>i<8?x:['·','dd']);
 const grid=[];for(let r=0;r<N/cols;r++){const l=[];for(let c=0;c<cols;c++){const s=seq[r*cols+c];if(!s)break;l.push([M?s[0]+(cellW>1?' ':''):('■'+(cellW>1?' ':'')),M?(s[0]==='·'?'d':'i'):s[1]])}grid.push(l)}
 const leg=CAT.map(([n,l,c,k])=>[[M?l:'■',M?'b':c],[' '+ps(n,9),'i'],[pr(k.toFixed(1)+'k',7),'d']]);leg.push([['  total  ','d'],['124.0k / 200k','i']]);
 const hd=fit([['Context ','b'],['claude-opus-4.1 · 62% used','d']],W);
 if(p.v==='load')return[hd,[spin('d'),[' counting tokens…','d']]];
 if(p.v==='err')return[hd,...err('Token count unavailable for this provider. Figures are estimates from characters; /model to switch.',W,M)];
 if(wide)return[hd,[],...grid.map((g2,i)=>[...g2,sp(3),...(leg[i]||[])])];
 return[hd,[],...grid,[],...leg.map(l=>fit(l,W))]},
st:[['default',{},'esc close|c compact'],['focused',null,'','Static view; esc closes.'],['loading',{v:'load'},'esc close'],['empty',{v:'empty'},'esc close','Fresh session: only system and tools are filled.'],['error',{v:'err'},'/model|esc'],['disabled',null,'','—']]});

/* L2·19 cost */
def({id:'cost',list:2,no:'19',name:'Cost / usage (/cost)',grp:GC,
desc:'Three sections: per turn, per model, session total. Unknown prices show "—", never $0.00. Subscription usage shows the plan instead of dollars.',
vs:'Claude Code\'s /cost is a session total. Per-turn rows let you see which prompt was expensive.',
node:['cost',{turns:'{ n, prompt, model, in, out, cost | null }[]',models:'{ id, in, out, cost | null }[]',total:'{ in, out, cost | null, ms }',plan:'string?'}],
base:{},
fn:(p,W,M)=>{const C=[{h:'turn',w:22,flex:1},{h:'model',w:10,p:2},{h:'tokens',w:7,a:'r'},{h:'cost',w:6,a:'r'}];
 if(p.v==='empty')return[fit([['Usage','b'],['  this session','d']],W),[sp(2),['no turns yet · — tok · $ —','d']]];
 if(p.v==='load')return[fit([['Usage','b']],W),[spin('d'),[' fetching prices…','d']]];
 const R=[['3 add withRetry()','opus-4.1','18.2k','$0.21'],['4 run tests','opus-4.1','9.6k','$0.11'],['5 summarise','haiku-4.5','4.1k',p.v==='err'?['—','d']:'$0.01']];
 const out=[fit([['Usage','b'],['  per turn','d']],W),...table(C,R,W,{sel:p.v==='sel'?0:undefined}),[],fit([['per model','d']],W),...table(C,[['opus-4.1','','27.8k','$0.32'],['haiku-4.5','','4.1k',p.v==='err'?'—':'$0.01']],W,{noHead:1}),[],lr([['session','b'],['  1h 12m · 31.9k tok','d']],[[p.v==='err'?'≥ $0.33':'$0.33','b']],W,true)];
 if(p.v==='err')out.push(...para([g(M,'▲','warn','at'),sp(1)],'No price for haiku-4.5 on OpenRouter; its cost is excluded. /providers refresh to retry.',W,'at'));return out},
st:[['default',{},'esc close|↑↓ turn'],['focused',{v:'sel'},'enter jump to turn|esc'],['loading',{v:'load'},'esc'],['empty',{v:'empty'},'esc'],['error',{v:'err'},'/providers refresh'],['disabled',null,'','—']]});

/* L2·20 model picker */
def({id:'models',list:2,no:'20',name:'Model picker',grp:GC,
desc:'Grouped by provider with sign-in state. Columns: capabilities as letters (T tools · V vision · R reasoning), context, price in/out per Mtok. An effort row under the list sets thinking level for models with R.',
vs:'Codex puts effort in a second dialog. Orrery shows it inline under the selection and hides it (keeping the row) for models without reasoning, so the list never shifts.',
node:['modelPicker',{groups:'{ provider, signedIn, plan?, models: { id, caps: ("tools" | "vision" | "reasoning")[], ctx, price?: { in, out } }[] }[]',selected:'id',effort:'"low" | "medium" | "high" | null'}],
base:{s:1,e:1},
fn:(p,W,M)=>{const wide=W>=64;const M0=[['anthropic','Claude Max',[['claude-opus-4.1','TVR','200k','sub'],['claude-sonnet-4.5','TVR','200k','sub']]],['openai','api key',[['gpt-5-codex','T R','400k','1.25/10'],['gpt-5-mini','TVR','400k','0.25/2']]],['google','not signed in · /providers',[]]];
 const rows=[];let k=0;M0.forEach(([pv,st,ms])=>{rows.push(fit([[pv,'b'],['  '+st,pv==='google'?'at':'d']],W-4));ms.forEach(m=>{const on=k===p.s;const dis=p.v==='dis'&&m[0]==='gpt-5-codex';const l=[[on?'❯ ':'  ',on?'ac':''],[ps(m[0],wide?20:17),dis?'dd':on?'b':'i'],...(wide?[[ps(m[1],5),'d'],[pr(m[2],5),'d'],[pr(m[3],9),'d']]:[[m[1],'d']])];if(dis)l.push(['  org blocked','d']);rows.push(on?sel(l):l);k++})});
 if(p.v==='load')rows.splice(4,0,[spin('d'),[' loading openai models…','d']]);
 if(p.v==='empty')return ov([[['no providers signed in','i']],[['/providers to sign in, or run Ollama locally','d']]],W,M,'Models');
 if(p.v==='err')rows.push([],...err('openai /models returned 401. Your key was revoked; /providers openai to re-enter it.',W-4,M));
 const E=['low','medium','high'];rows.push([],[['effort ','d'],...E.flatMap((e,i)=>[[i===p.e?(M?'(•) ':'● '):(M?'( ) ':'○ '),i===p.e?'ac':'dd'],[e+'  ',i===p.e?'b':'d']])]);
 return ov(rows,W,M,'Models','T tools · V vision · R reasoning')},
st:[['default',{},'↑↓ move|←→ effort|enter choose|esc'],['focused',{s:0,e:2},'←→ effort|enter choose'],['loading',{v:'load'},'↑↓ move'],['empty',{v:'empty'},'/providers'],['error',{v:'err'},'/providers openai'],['disabled',{v:'dis',s:0},'↑↓ skips blocked']]});

/* L2·21 compaction marker */
def({id:'compact',list:2,no:'21',name:'Compaction marker',grp:GC,
desc:'A full-width rule in the thread where history was summarized. ctrl+o expands the summary the model now sees; scrolling up past it still shows the original turns (dim).',
vs:'Claude Code replaces history with the summary. Orrery keeps originals on screen (the model no longer sees them), so scrollback never vanishes.',
node:['compaction',{turns:'number',before:'tokens',after:'tokens',summary:'string',state:'"running" | "done" | "failed"',auto:'boolean'}],
base:{},
fn:(p,W,M)=>{const r=(l,c='dd')=>rule(W,l,null,c);
 if(p.v==='load')return[r([spin('ac'),[' summarizing 14 turns…','d']])];
 if(p.v==='err')return[r([g(M,'✗','error','er'),[' compaction failed','er']],'er'),...para([sp(2)],'History is unchanged. /compact 8 keeps the last 8 turns verbatim; /new starts fresh.',W,'d')];
 if(p.v==='open')return[r([['history summarized ','i'],['· 14 turns · 118k → 2.1k tok','d']]),...para([['  │ ','dd']],'User is fixing PAY-412 on fix/stripe-retry. withRetry() added in src/webhooks/retry.ts; tests pass; not pushed.',W,'it d')];
 const l=r([['history summarized ','i'],['· 14 turns · 118k → 2.1k tok','d'],[W>=64?' · ctrl+o':'','d']]);return[p.v==='sel'?sel(l):l]},
st:[['default',{},'ctrl+o view summary'],['focused',{v:'sel'},'enter view summary'],['expanded',{v:'open'},'ctrl+o collapse'],['loading',{v:'load'},'esc cancel'],['empty',null,'','Only placed after a compaction.'],['error',{v:'err'},'/compact 8|/new'],['disabled',null,'','—']]});

/* L2·22 session resume */
const SS=[['add retries to stripe webhook','fix/stripe-retry','2h','$0.46','14'],['migrate billing to v2 API','main','1d','$3.10','42'],['why is CI slow','ci/cache','3d','$0.08','3']];
def({id:'resume',list:2,no:'22',name:'Session resume picker',grp:GS,
desc:'orrery --resume or /resume. List with time, first prompt, branch and cost. At ≥64 cols a preview pane on the right shows the last turn; at 40 the preview drops under the selected row.',
vs:'Claude Code\'s picker is a flat list of first prompts. Branch and cost are how people remember sessions; the preview confirms before loading.',
node:['sessions',{items:'{ id, title, branch, at, cost | null, turns, preview }[]',selected:'id',query:'string',state:'"ready" | "loading" | "error"'}],
base:{s:0},
fn:(p,W,M)=>{const wide=W>=64,lw=wide?38:W-4;const rows=[];
 if(p.v==='empty')return ov([[['no sessions in this folder','i']],[['start one by typing a prompt','d']]],W,M,'Resume');
 if(p.v==='err')return ov(err('sessions/ is on a read-only volume. Move ORRERY_HOME or fix permissions, then r.',W-4,M),W,M,'Resume');
 const L=[];SS.forEach(([t,b,a,c,n],i)=>{const on=i===p.s,dis=p.v==='dis'&&i===1;const top=lr([[on?'❯ ':'  ',on?'ac':''],[t,dis?'dd':on?'b':'i']],[[a,'d']],lw,true);const sub=fit([sp(4),['⎇ '+b+' · '+c+' · '+n+' turns','d'],...(dis?[[' · other machine','d']]:[])],lw);L.push(on?sel(top):dis?dim(top):top,dis?dim(sub):sub);if(!wide&&on)L.push(fit([sp(4),['│ ','dd'],['last: tests pass, not pushed','it d']],lw))});
 if(p.v==='load')L.push([spin('d'),[' loading older sessions…','d']]);
 const P=[[['last turn','d']],[['✓ done · 1m 52s','ok']],[['PAY-412 is fixed on','i']],[['fix/stripe-retry. Nothing','i']],[['pushed yet.','i']]];
 if(wide)L.forEach((l,i)=>rows.push([...pad(l,lw),['│ ','dd'],...(P[i]||[])]));else rows.push(...L);
 return ov(rows,W,M,'Resume',wide?'/ filter':null)},
st:[['default',{},'↑↓ move|enter resume|/ filter|esc new session'],['focused',{s:1},'enter resume|f fork|d delete'],['loading',{v:'load'},'↑↓ move'],['empty',{v:'empty'},'esc'],['error',{v:'err'},'r retry'],['disabled',{v:'dis',s:0},'↑↓ skips locked','Sessions open on another machine are listed but locked.']]});

/* L2·23 session tree */
def({id:'tree2',list:2,no:'23',name:'Session tree / branches',grp:GS,
desc:'Forks drawn with box-drawing lanes. ● is a turn, ◉ is where you are. Enter switches branch (restoring code at that checkpoint).',
vs:'Rare in agent CLIs (OpenCode has session forks without a tree). The lane drawing uses only ├ │ └ so it is exact in any font.',
node:['sessionTree',{nodes:'{ id, parent, n, prompt, branchName?, current }[]',selected:'id'}],
base:{s:3},
fn:(p,W,M)=>{const N=[['','1','read the handler'],['','2','add withRetry()'],['├─','3','run tests','main'],['│ ','4','fix off-by-one','main',1],['└─','3′','try p-retry library','fork · 2h']];
 if(p.v==='empty')return[[['one branch · f on any turn forks from it','d']]];
 return N.map(([ln,n,t,b,cur],i)=>{const on=i===p.s;const m=cur?(M?'(*)':'◉'):(M?'( )':'●');const l=lr([[on?'❯ ':'  ',on?'ac':''],[ln,'dd'],[m+' ',cur?'ac':'d'],[n+'  ','d'],[t,on?'b':'i']],b?[[b,cur?'d2':'d']]:[],W,true);return on?sel(l):l}).concat(p.v==='err'?err('Fork 3′ checkpoint is missing (pruned after 30 days). Chat restores; code does not.',W,M):p.v==='load'?[[spin('lv'),[' switching to fork 3′…','d']]]:[])},
st:[['default',{},'↑↓ move|enter switch|f fork here'],['focused',{s:4},'enter switch|r rename'],['loading',{v:'load',s:4},'—'],['empty',{v:'empty'},'f fork'],['error',{v:'err',s:4},'c chat only'],['disabled',null,'','—']]});

/* L2·24 OAuth */
def({id:'oauth',list:2,no:'24',name:'Provider / OAuth screen',grp:GS,
desc:'Device-code sign-in. URL first, then the code large inside a heavy box (letters spaced for reading aloud), a waiting spinner with expiry, and copy/open keys.',
vs:'Most CLIs print the code inline in normal text. A large boxed code is readable across a room, and c copies it so SSH users are not stuck.',
node:['oauth',{provider:'string',url:'string',code:'string',expiresAt:'epoch ms',state:'"waiting" | "approved" | "expired" | "error"',command:'string, instead of url and code: a command the person runs themselves'}],
base:{},
fn:(p,W,M)=>{if(p.cmd){const wide=W>=64,iw=W-4;const rows=[];const lead=L=>L.forEach(l=>rows.push(...para([],l,iw,'i')));
 if(p.cmd==='ok'){rows.push([g(M,'✓','done','ok'),[' Logged in to Claude Code with a Claude subscription','i']],[]);lead(['Orrery runs the agent, its tools and your approvals.','Claude Code only makes the model calls, on your plan\'s limits.']);
  rows.push([],...para([g(M,'▲','warn','at'),sp(1)],'Not made or supported by Anthropic. A Claude Code update can break it, and Anthropic can change how this use is billed.',iw,'at'));
  rows.push([],...para([],'If a response draws on usage credits, Orrery stops and tells you.',iw,'d'));rows.push(keys('enter continue|esc cancel',iw));
  return ov(rows,W,M,wide?'Use Claude Code with Orrery':'Claude Code','experimental')}
 if(p.cmd==='miss'){rows.push([g(M,'✕','missing','er'),[' Claude Code is not on this machine\'s search path.','i']],[]);lead(['Install it from https://code.claude.com/docs, log in, then check again.']);rows.push(keys('r check now|esc cancel',iw));
  return ov(rows,W,M,wide?'Sign in through Claude Code':'Claude Code','experimental')}
 lead(['Orrery uses your own Claude Code login. It never sees or stores it.']);rows.push([]);rows.push(...para([],wide?'Run this in any terminal, then come back:':'Run in any terminal, then come back:',iw,'i'));
 if(wide){const c=M?'i':'ac',r='━'.repeat(17);rows.push([['┏━ '+r+' ━┓',c]],[['┃  ',c],['claude auth login','b'],['  ┃',c]],[['┗━ '+r+' ━┛',c]])}else rows.push([['claude auth login','b']]);
 rows.push([],[spin('lv'),[wide?' waiting for Claude Code · not logged in yet':' not logged in yet','d']]);rows.push(keys(wide?'c copy command|r check now|esc cancel':'c copy|r check|esc cancel',iw));
 return ov(rows,W,M,wide?'Sign in through Claude Code':'Claude Code','experimental')}
 const code=W>=64?'K 7 F 2 - Q X 9 A':'K7F2-QX9A';const cb=box([[[code,'b']]],len([[code]])+4,{k:'h',c:p.v==='dis'?'dd':M?'i':'ac'});
 const rows=[[['Open this URL on any device:','i']],[['https://auth.openai.com/device','u ac']],[],...cb.map(l=>center(l,W-4)),[]];
 if(p.v==='ok')rows.push([g(M,'✓','done','ok'),[' Signed in as maya@northwind.dev','i']]);
 else if(p.v==='err')rows.push(...err('OpenAI returned access_denied. Approve on the device page, or esc and pick API key.',W-4,M));
 else if(p.v==='dis')rows.push([g(M,'▲','expired','at'),[' Code expired · r gets a new one','at']]);
 else rows.push([spin('lv'),[' waiting for approval · expires 14:32','d']]);
 rows.push(keys('c copy code|o open browser|esc cancel',W-4));
 return ov(rows,W,M,'Sign in to OpenAI',W>=64?'1/2':null)},
st:[['default',{},'c copy code|o open browser|esc cancel'],['focused',null,'','The whole screen is one focus target.'],['loading',{},'c copy|esc cancel'],['approved',{v:'ok'},'enter continue'],['empty',null,'','Never shown without a code.'],['error',{v:'err'},'r retry|esc'],['disabled',{v:'dis'},'r new code|esc'],['command',{cmd:'wait'},'c copy command|r check now|esc cancel'],['command-approved',{cmd:'ok'},'enter continue|esc cancel'],['command-missing',{cmd:'miss'},'r check now|esc cancel']]});

/* L2·25 MCP */
def({id:'mcp',list:2,no:'25',name:'MCP servers view',grp:GS,
desc:'/mcp. One row per server with transport and tool count; failed servers show their error and the fix; auth-needed servers sign in with enter. Enter on a connected server expands its tools.',
vs:'Claude Code\'s /mcp is similar. Orrery keeps the error message on the row (not a sub-page) so a broken server is diagnosable at a glance.',
node:['mcp',{servers:'{ name, transport: "stdio" | "http", state: "connected" | "connecting" | "failed" | "auth" | "disabled", tools: string[], error? }[]',selected:'name',expanded:'name?'}],
base:{s:0},
fn:(p,W,M)=>{const S=[['github','stdio','ok','26 tools'],['linear','http','auth','sign in'],['postgres','stdio','err','ECONNREFUSED :5432'],['sentry','http','off','disabled']];if(p.v==='load')S[2]=['postgres','stdio','run','connecting…'];
 const C={ok:['✓','ok','ok'],auth:['▲','at','auth'],err:['✗','er','failed'],off:['○','dd','off'],run:['◌','lv','…']};const rows=[];
 if(p.v==='empty')return ov([[['no MCP servers configured','i']],[['add one in .orrery/mcp.toml, or /mcp add','d']]],W,M,'MCP');
 S.forEach(([n,t,s,d],i)=>{const on=i===p.s;const l=[[on?'❯ ':'  ',on?'ac':''],M?['['+C[s][2]+']','b']:[C[s][0],C[s][1]],[' '+ps(n,10),on?'b':s==='off'?'dd':'i'],...(W>=64?[[ps(t,6),'d']]:[]),[d,s==='err'?'er':s==='auth'?'at':'d']];rows.push(on?sel(fit(l,W-4)):fit(l,W-4));
  if(on&&p.v==='open')['create_pull_request','get_issue','list_commits','+23 more'].forEach(x=>rows.push([sp(5),['· '+x,'d']]))});
 if(p.v==='err')rows.push([],...para([sp(2)],'postgres: start the database (docker compose up db), then r.',W-4,'d'));
 return ov(rows,W,M,'MCP',W>=64?'4 servers':null)},
st:[['default',{},'↑↓ move|enter tools|r reconnect|d disable'],['focused',{v:'open'},'enter collapse|↑↓ move'],['loading',{v:'load'},'↑↓ move'],['empty',{v:'empty'},'/mcp add'],['error',{v:'err',s:2},'r reconnect|ctrl+o log'],['disabled',{s:3},'e enable']]});

/* L2·26 skills */
def({id:'skills',list:2,no:'26',name:'Skills / extensions manager',grp:GS,
desc:'Tabs for Installed and Available. Rows show version, source and state: installed, installing (inline bar), update available (↑ version). Space toggles, u updates.',
vs:'Codex and Claude Code manage skills by editing folders. An in-TUI manager is closer to Gemini CLI extensions, with install progress inline instead of a separate log.',
node:['skills',{tab:'"installed" | "available"',items:'{ id, version, source, state: "enabled" | "disabled" | "installing" | "update" | "failed", progress?, latest? }[]',selected:'id'}],
base:{s:0},
fn:(p,W,M)=>{const tabs=[[M?'[Installed]':' Installed ',M?'b':'btn'],['  Available','d']];const S=[['payments-conventions','1.2.0','on'],['deploy-check','0.4.1','up'],['db-migrations','2.0.0',p.v==='load'?'inst':'on'],['pdf','1.0.0',p.v==='dis'?'off':'on']];const rows=[tabs,[]];
 if(p.v==='empty')return ov([[['Installed','btn']],[],[['no skills installed · tab to Available','d']]],W,M,'Skills');
 S.forEach(([n,v,s],i)=>{const on=i===p.s;const st=s==='up'?[['↑ 0.5.0','ac']]:s==='inst'?[...TUI.bar(6,10,8,M),[' 60%','d']]:s==='off'?[['off','dd']]:[[M?'[on]':'●',M?'i':'ok']];const l=lr([[on?'❯ ':'  ',on?'ac':''],[ps(n,W>=64?22:16),s==='off'?'dd':on?'b':'i'],[W>=64?v:'','d']],st,W-4,true);rows.push(on?sel(l):l)});
 if(p.v==='err')rows.push([],...err('deploy-check 0.5.0 needs orrery ≥ 0.10. /update first, then u.',W-4,M));
 return ov(rows,W,M,'Skills',W>=64?'space toggle · u update':null)},
st:[['default',{},'tab switch tab|↑↓ move|space toggle|u update'],['focused',{s:1},'u update|space toggle'],['loading',{v:'load',s:2},'esc cancel install'],['empty',{v:'empty'},'tab Available'],['error',{v:'err',s:1},'/update'],['disabled',{v:'dis',s:3},'space enable']]});

/* L2·27 trust */
def({id:'trust',list:2,no:'27',name:'Workspace trust prompt',grp:GS,
desc:'First run in a folder, full screen, before anything executes. States exactly what trust enables (hooks, MCP servers, tools) and offers session-only trust.',
vs:'Claude Code asks the same question. Orrery lists the hooks and servers it found in this folder by name, so you trust something concrete.',
node:['trust',{path:'string',found:'{ hooks: string[], mcp: string[], skills: string[] }',selected:'"trust" | "session" | "exit"'}],
base:{s:0},
fn:(p,W,M)=>{const O=['Yes, trust this folder','Trust for this session only','No, exit'];const out=[[],fit([sp(2),g(M,'▲','trust','at'),[' Do you trust the files in this folder?','b']],W),[],fit([sp(4),['~/northwind/payments','b']],W),[]];
 out.push(...para([sp(4)],'Orrery can read, edit and run files here. It found 2 hooks and 3 MCP servers in .orrery/ that will run with your permissions:',W-2,'d'));
 out.push(fit([sp(6),['hooks  ','d'],['pre-edit.sh · post-turn.sh','i']],W),fit([sp(6),['mcp    ','d'],['github · linear · postgres','i']],W),[]);
 if(p.v==='err')out.push(...para([sp(4),g(M,'✗','error','er'),sp(1)],'.orrery/hooks/pre-edit.sh is world-writable. Run chmod 700 on it before trusting.',W,'er'),[]);
 O.forEach((o,i)=>{const on=i===p.s,dis=p.v==='err'&&i===0;const l=fit([sp(2),[on?'❯ ':'  ',on?'ac':''],[(i+1)+'. ','d'],[o,dis?'dd':on?'b':'i']],W);out.push(on&&!dis?sel(l):l)});
 out.push([],keys('1-3 pick|enter confirm|esc exit',W,4));return out},
st:[['default',{},'1-3 pick|enter confirm|esc exit'],['focused',{s:1},'↑↓ move|enter confirm'],['loading',null,'','Scan of .orrery/ is synchronous before draw.'],['empty',null,'','Nothing found: the "found" rows are replaced by "no hooks or servers".'],['error',{v:'err',s:1},'2 session only|3 exit'],['disabled',null,'','—']]});

/* L2·28 first run */
def({id:'firstrun',list:2,no:'28',name:'First-run / empty state',grp:GS,
desc:'Under the banner on an empty thread: three suggested prompts derived from the repo, a few tips, and "type / for commands". Numbers insert a suggestion. It disappears when the first prompt is sent.',
vs:'Claude Code shows static tips. Suggestions from the actual repo (README, open branch, failing test) give a first prompt that works.',
node:['welcome',{suggestions:'string[]',tips:'string[]',state:'"ready" | "scanning"',warn:'string?',hint:'[text, class][]? one static line under the warning'}],
base:{},
fn:(p,W,M)=>{const S=['Explain how webhooks are handled in src/webhooks','Finish PAY-412 on fix/stripe-retry','Why does test/retry.test.ts fail?'];const out=[fit([['Try','b']],W)];
 if(p.v==='load')out.push([sp(2),spin('d'),[' reading the repo for suggestions…','d']]);else if(p.v==='empty')out.push([sp(2),['This folder is empty. Ask for a new project, or /help.','d']]);
 else S.forEach((s,i)=>{const on=p.v==='sel'&&i===1;const l=fit([sp(2),[(i+1)+' ','b'],[s,on?'b':'i']],W);out.push(on?sel(l):l)});
 out.push([],fit([['Tips','b']],W),...para([['  · ','dd']],'/ commands · @ files · ! shell · ? keys',W,'d'),...para([['  · ','dd']],'shift+tab changes how much Orrery asks first',W,'d'));
 if(p.v==='err')out.push([],...para([g(M,'▲','warn','at'),sp(1)],'No provider yet. /providers to sign in before your first prompt.',W,'at'));
 if(p.hint){let row=[sp(2)];for(const [x,c] of [['Already use Claude Code? ','d'],['orrery install claude-code',''],[' (experimental)','d']]){if(row.length>1&&len(row)+[...x].length>W){out.push(row);row=[sp(2),[x.trimStart(),c]]}else row.push([x,c])}out.push(row)}
 return out},
st:[['default',{},'1-3 use suggestion|/ commands|? keys'],['focused',{v:'sel'},'↑↓ move|enter use|tab edit first'],['loading',{v:'load'},'type anytime'],['empty',{v:'empty'},'/help'],['error',{v:'err'},'/providers'],['hint',{v:'err',hint:1},'/providers'],['disabled',null,'','—']]});

/* L2·29 theme */
def({id:'theme',list:2,no:'29',name:'Theme picker',grp:GS,
desc:'/theme. List of themes; the preview below redraws a fixed sample (prose, tool, diff) in the highlighted theme as you move. Enter keeps it; esc restores the previous one.',
vs:'Claude Code previews a diff only. Orrery previews every semantic role and offers "ansi-16", which maps roles to the terminal\'s own 16 colours.',
node:['themePicker',{themes:'{ id, label, kind: "truecolor" | "ansi16" | "mono" }[]',selected:'id',current:'id'}],
base:{s:0},
fn:(p,W,M)=>{const T=[['graphite','dark · default'],['paper','light'],['ansi-16','your terminal palette'],['mono','no colour · words for marks']];const th=['','th-paper','th-ansi','m'][p.s];const rows=[];
 T.forEach(([n,d],i)=>{const on=i===p.s;const l=fit([[on?'❯ ':'  ',on?'ac':''],[ps(n,10),on?'b':'i'],[d,'d']],W);rows.push(on?sel(l):l)});
 const Mp=p.s===3||M;const sample=[...tool('Update','src/webhooks/stripe.ts',W-4,Mp,{dur:'0.4s'}),[['  ','',],['- ','delb'],['await dispatchEvent(event);','delb']],[['  ','',],['+ ','addb'],['await withRetry(() => dispatch(e));','addb']],fit([g(Mp,'✓','done','ok'),[' done · 9 tools · $0.46','d']],W-4)];
 if(p.v==='err')return[...rows,[],...err('Theme file ~/.orrery/themes/nord.toml: --sem-add is not a colour. Fix it, or pick another.',W,M)];
 return[...rows,[],{blk:{w:W,html:TUI.html(box(sample,W,{t:[['preview','d']]}),W,Mp,th)}},...Array(sample.length+1).fill(0).map(()=>[])].slice(0,rows.length+1+1)},
st:[['default',{},'↑↓ preview|enter keep|esc restore'],['focused',{s:1},'↑↓ preview|enter keep'],['ansi-16',{s:2},'enter keep'],['mono',{s:3},'enter keep'],['loading',null,'','Themes are local; preview redraws in one frame.'],['empty',null,'','Built-in themes always exist.'],['error',{v:'err'},'↑↓ pick another'],['disabled',null,'','—']]});

/* L2·30 toasts */
def({id:'toast',list:2,no:'30',name:'Toasts',grp:GF,
desc:'Right-aligned on the row above the input, 3 s, never focused. Max two stacked; a third replaces the oldest. Success, info, warning. Errors are never toasts; they go in the thread with an action.',
vs:'Most CLIs print confirmations into the transcript. Toasts keep "copied" out of history. The row is part of the dock slot and reserved only while a toast shows, sliding in over the dock rule so the input does not move.',
node:['toast',{kind:'"success" | "info" | "warning"',text:'string',ms:'number (default 3000)'}],
base:{k:'ok'},
fn:(p,W,M)=>{const K={ok:['✓','ok','ok','copied 42 lines'],info:['i','ch','info','model switched to claude-opus-4.1'],warn:['▲','at','warn','clipboard unavailable over SSH · shift+drag to select']};const t=(k)=>{const[gl,c,w,x]=K[k];return lr([],[g(M,gl,w,c),[' '+x,'i']],W,true)};
 if(p.v==='two')return[t('info'),t('ok'),...TUI.box([[['› ','ac'],[' ','cur']]],W,{c:M?'i':'ac',k:M?'h':'r'})];
 return[t(p.k),...TUI.box([[['› ','ac'],[' ','cur']]],W,{c:M?'i':'ac',k:M?'h':'r'})]},
st:[['default',{},'—','Keys pass through to the input; a toast never takes focus.'],['info',{k:'info'},'—'],['warning',{k:'warn'},'—'],['stacked',{v:'two'},'—'],['focused',null,'','Never focusable.'],['loading',null,'','—'],['empty',null,'','Zero rows when none showing.'],['error',null,'','Errors are not toasts: they need an action, so they go in the thread.'],['disabled',null,'','notify.toasts = false routes them to the thread as dim lines.']]});

/* L2·31 retry banner */
def({id:'retry',list:2,no:'31',name:'Retry banner',grp:GF,
desc:'One row plus a draining bar above the input when a request is backing off (rate limit, 5xx, network). Countdown is fixed-width. r retries now, esc cancels and ends the turn.',
vs:'Claude Code shows retries in the spinner line. A separate row keeps the status pin free to show what the agent was doing when it stalled.',
node:['retry',{reason:'"rate_limit" | "overloaded" | "network"',provider:'string',attempt:'number',max:'number',retryAt:'epoch ms',state:'"waiting" | "retrying" | "gave_up"'}],
base:{},
fn:(p,W,M)=>{const bw=Math.min(20,W-10);
 if(p.v==='load')return[fit([spin('lv'),[' retrying anthropic · attempt 3/5','d']],W),[]];
 if(p.v==='err')return[...para([g(M,'✗','error','er'),sp(1)],'Gave up after 5 attempts (network unreachable). Check your connection; r tries again, /model switches provider.',W,'er')];
 if(p.v==='sel')return[fit([g(M,'▲','rate limit','at'),[' anthropic rate limit · retry 2/5 in ','at'],[pr('12s',3),'b']],W),fit([...TUI.bar(6,10,bw,M,'at'),['  r now · esc cancel','d']],W)];
 return[fit([g(M,'▲','retry','at'),[' network unreachable · retry 2/5 in ','at'],[pr('8s',3),'b']],W),fit([...TUI.bar(4,10,bw,M,'at'),['  r now · esc cancel','d']],W)]},
st:[['default',{},'r retry now|esc cancel turn'],['rate limit',{v:'sel'},'r retry now|esc cancel'],['focused',null,'','Keys are global while it shows.'],['loading',{v:'load'},'esc cancel'],['empty',null,'','Absent when nothing is retrying.'],['error',{v:'err'},'r try again|/model'],['disabled',null,'','—']]});

/* L2·32 update */
def({id:'update',list:2,no:'32',name:'Update-available notice',grp:GF,
desc:'One dim line under the banner at launch (never mid-session). /update installs in place; the result is a single line.',
vs:'Claude Code auto-updates silently. Orrery asks, because harness files are versioned against the runtime.',
node:['update',{current:'semver',latest:'semver',channel:'string',state:'"available" | "installing" | "failed" | "managed"',progress:'number?'}],
base:{},
fn:(p,W,M)=>{if(p.v==='load')return[fit([['↑ ','ac'],['installing 0.10.0 ','d'],...TUI.bar(4,10,12,M),[' 40%','d']],W)];
 if(p.v==='err')return err('Update failed: /usr/local/bin is not writable. Run brew upgrade orrery, or /update --user.',W,M);
 if(p.v==='dis')return[fit([['↑ ','dd'],['0.10.0 available · updates are managed by your org','d']],W)];
 if(p.v==='ok')return[fit([g(M,'✓','done','ok'),[' updated to 0.10.0 · restart to apply (ctrl+c, orrery --resume)','d']],W)];
 const l=fit([['↑ ','ac'],['orrery 0.10.0 available ','i'],['(you have 0.9.2) · /update · x dismiss','d']],W);return[p.v==='sel'?sel(l):l]},
st:[['default',{},'/update|x dismiss'],['focused',{v:'sel'},'enter update|x dismiss'],['loading',{v:'load'},'—'],['done',{v:'ok'},'—'],['empty',null,'','Up to date: renders nothing.'],['error',{v:'err'},'/update --user'],['disabled',{v:'dis'},'—']]});

/* L2·33 git status */
def({id:'git',list:2,no:'33',name:'Git status slot',grp:GF,
desc:'Footer/status slot: branch, dirty count, ahead/behind. Plain text marks (* ↑ ↓) so it reads identically in mono. Refreshes after each tool call, not on a timer.',
vs:'Codex shows branch only in the banner. The slot stays current as the agent commits.',
node:['status.git',{branch:'string | null',detached:'sha?',dirty:'number',ahead:'number',behind:'number',state:'"ok" | "loading" | "error" | "none"'}],
base:{},
fn:(p,W,M)=>{const S={def:[['⎇ ','d'],['fix/stripe-retry','d2'],[' *3','at'],[' ↑2','d'],[' ↓0','d']],load:[['⎇ fix/stripe-retry ','d'],spin('d')],none:[['no git','d']],err:[g(M,'✗','git','er'),[' index.lock exists · rm .git/index.lock','er']],det:[['⎇ ','d'],['@a1b2c3d','at'],[' detached','d']]};return[fit(S[p.v||'def'],W)]},
st:[['default',{},'—'],['focused',null,'','Not focusable.'],['loading',{v:'load'},'—'],['empty',{v:'none'},'—'],['error',{v:'err'},'—'],['detached',{v:'det'},'—'],['disabled',null,'','statusline slot removed: nothing renders.']]});

/* L2·34 status line */
def({id:'statusline',list:2,no:'34',name:'Customizable status line',grp:GF,
desc:'The footer\'s right side is a list of slots the user declares. Built-in slots (mode, git, ctx, cost, model) or a command slot whose stdout is shown. Slots drop right-to-left by priority when space runs out.',
vs:'Claude Code runs one script for the whole line. Orrery slots keep built-ins fast and let one custom command fail without blanking the line.',
node:['statusline',{slots:'{ kind: "mode" | "git" | "ctx" | "cost" | "model" | "cmd", cmd?, priority, ttl? }[]'}],
base:{},
fn:(p,W,M)=>{const cfg=[[['statusline = ','d'],['["mode","git","ctx","cmd:./on-call.sh","model"]','i']]].map(l=>fit(l,W));
 const cmd=p.v==='err'?[g(M,'✗','cmd','er'),[' on-call.sh exit 127','er']]:p.v==='load'?[['on-call ','d'],spin('d')]:[['on-call: ','d'],['@sam','i']];
 const slots=[[M?'[accept-edits]':'⏵⏵','ac'],sp(2),['⎇ fix/stripe-retry *3','d'],sp(2),['ctx 62%','d'],sp(2),...cmd,sp(2),['opus-4.1','d2']];
 if(p.v==='sel'){const S=['mode','git','ctx','cmd','model'];return[...cfg,[],fit(S.flatMap((s,i)=>[i===2?[' '+s+' ','btn']:[M?'['+s+']':' '+s+' ','chip'],sp(1)]),W),keys('←→ move slot|d remove|a add|enter save',W)]}
 if(p.v==='empty')return[fit([['statusline = []','d'],['  → default layout','d']],W),[],fit(TUI.foot({mode:'accept',hints:'',tok:'41.2k',cost:'$0.46',model:'claude-opus-4.1'},W,M)[0],W)];
 return[...cfg,[],fit(slots,W)]},
st:[['default',{},'/statusline edit'],['focused',{v:'sel'},'←→ move|d remove|a add|enter save'],['loading',{v:'load'},'—','Command slot shows its previous value (or …) until the new one arrives; width is capped per slot.'],['empty',{v:'empty'},'—'],['error',{v:'err'},'/statusline edit'],['disabled',null,'','—']]});

/* L2·35 exit summary */
def({id:'exit',list:2,no:'35',name:'Exit summary',grp:GF,
desc:'Printed to the normal screen after leaving the alternate screen, so it stays in scrollback. Duration, cost, tokens, files changed, and the exact resume command.',
vs:'Codex prints token usage on exit. Orrery adds files changed and a copy-ready resume command.',
node:['exitSummary',{ms:'number',cost:'number | null',tokens:'number',files:'{ path, add, del }[]',sessionId:'string',saved:'boolean'}],
base:{},
fn:(p,W,M)=>{const R=(k,v,c='i')=>fit([sp(2),[ps(k,10),'d'],[v,c]],W);
 if(p.v==='empty')return[fit([['orrery ','b'],['· session ended · no turns · nothing to resume','d']],W)];
 const out=[fit([['orrery ','b'],['· payments-agent · session ended','d']],W),R('duration','1h 12m'),R('cost','$3.18 · 412k tokens'),R('files','3 changed (+31 −4)')];
 if(p.v==='err')return[...out,...para([sp(2),g(M,'✗','error','er'),sp(1)],'Session not saved: ~/.orrery is full. Free space; the transcript is printed above.',W,'er')];
 return[...out,R('resume','orrery --resume 7f3a2c','b')]},
st:[['default',{},'—','Plain text in scrollback; no keys.'],['focused',null,'','—'],['loading',null,'','—'],['empty',{v:'empty'},'—'],['error',{v:'err'},'—'],['disabled',null,'','—']]});

/* L2·36 notification */
def({id:'notify',list:2,no:'36',name:'Turn-complete notification',grp:GF,
desc:'When the window is unfocused and a turn ends or needs you: set the terminal title, ring BEL, and send an OS notification (OSC 9 / OSC 777 where supported). Focused windows only get the title.',
vs:'Claude Code needs a hook for this. Orrery ships it on, with the title prefix (✓ ▲ ✗) so a tab strip shows state.',
node:['notify',{event:'"done" | "waiting" | "error"',title:'string',body:'string',channels:'("title" | "bell" | "os")[]'}],
base:{e:'done'},
fn:(p,W,M)=>{const E={done:['✓','done','Turn done · PAY-412 fixed · 1m 52s'],wait:['▲','needs you','Allow Bash: npm test -- webhooks'],err:['✗','error','anthropic 529 overloaded']}[p.e];
 const out=[fit([['title  ','d'],[E[0]+' orrery — '+E[1]+' · payments','i']],W)];if(p.v==='foc')return[...out,fit([['bell   ','d'],['— (window focused)','d']],W)];
 if(p.v==='dis')return[fit([['title  ','d'],['orrery — payments','i']],W),fit([['notify ','d'],['off · /config notify on','d']],W)];
 return[...out,fit([['bell   ','d'],['␇ BEL','i']],W),...box([[['Orrery','b']],[[E[2],'i']]],Math.min(W,44),{t:[['OS','d']]})]},
st:[['default',{},'—'],['waiting',{e:'wait'},'—'],['focused',{v:'foc'},'—','Window focused: title only, no bell or banner.'],['loading',null,'','—'],['empty',null,'','—'],['error',{e:'err'},'—'],['disabled',{v:'dis'},'/config notify on']]});
})();
