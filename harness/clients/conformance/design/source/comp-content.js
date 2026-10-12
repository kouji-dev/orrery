(()=>{
const {len,sp,fit,pad,lr,center,tr,trL,ps,pr,wrap,box,rule,g,mark,spin,sel,dim,cls,keys,para,user,prose,tool,res,outcome,table,def}=TUI;
const G='Content · Tier 2';
/* 12 text */
const TM={normal:['i',''],dim:['d',''],success:['ok','ok'],warning:['at','warn'],error:['er','error'],accent:['ac','']};
const txt=(mode,t,W,M)=>{const[c,w]=TM[mode];const pre=M&&w?[['['+w+'] ','b']]:[];return para(pre,t,W,M&&mode==='accent'?'b':c)};
def({id:'text',list:1,no:'12',name:'text',grp:G,
desc:'Plain text with six style modes. In monochrome, success/warning/error gain a [word] prefix and accent becomes bold, so no meaning rides on hue.',
vs:'Most CLIs colour warnings without a prefix, which vanishes under NO_COLOR. Orrery adds the word only when colour is off, so colour users are not charged the extra cells.',
node:['text',{value:'string',style:'"normal" | "dim" | "success" | "warning" | "error" | "accent"',wrap:'"word" | "none"',action:'string? (error: what to do)'}],
base:{},
fn:(p,W,M)=>{if(p.v==='stream')return[[...txt('normal','Reading 3 files in src/webhooks',W,M)[0],[' ','cur']]];if(p.v==='err')return txt('error','Could not write src/webhooks/retry.ts: file is read-only. Run chmod u+w on it, then r to retry.',W,M);if(p.v==='dis')return txt('dim','Skipped: sentry server is disabled in .orrery/mcp.toml',W,M);
 return['normal','dim','success','warning','error','accent'].map(m=>txt(m,{normal:'Plain body text',dim:'Secondary detail · 2 files',success:'20 tests passed',warning:'Context at 82%; compaction at 95%',error:'Push rejected: run git pull first',accent:'fix/stripe-retry'}[m],W,M)[0])},
st:[['default',{},'—'],['focused',null,'','Not focusable.'],['loading',{v:'stream'},'—','Appends at the caret; earlier characters never move.'],['empty',null,'','An empty value renders zero rows; no blank line is reserved.'],['error',{v:'err'},'r retry'],['disabled',{v:'dis'},'—']]});

/* 13 markdown */
def({id:'markdown',list:1,no:'13',name:'markdown',grp:G,
desc:'Streaming markdown. Headings bold with a dim #, lists with •, inline code tinted, fenced code under a │ gutter with its language. A half-open fence renders as code immediately, so closing it later changes nothing above.',
vs:'Several CLIs re-render the whole message when a fence closes, which makes code blocks flash. Orrery commits each line once: a line is final when its newline arrives.',
node:['markdown',{source:'string',streaming:'boolean',links:'"inline" | "footnote"'}],
base:{},
fn:(p,W,M)=>{const cd=M?'i':'code';const l=[[['# ','dd'],['Retry policy','b']],[['Webhooks now retry ','i'],['5 times','b'],[' with backoff.','i']],[['  • ','d'],['withRetry()',cd],[' in src/webhooks/retry.ts','i']],[['  • ','d'],['full jitter, base 200 ms','i']],[['  ┌ ','dd'],['ts','d']],[['  │ ','dd'],['await withRetry(() => dispatch(e), 5)','i']]];
 if(p.v==='stream')return[...l.map(x=>fit(x,W)),[['  │ ','dd'],['// rethrows on','i'],[' ','cur']]];
 if(p.v==='err')return[[['# ','dd'],['Files','b']],[['| file | + | - |','i']],[['| retry.ts | 24 |','i']],fit([g(M,'▲','warn','at'),[' table has uneven rows; shown as text','d']],W)];
 const link=[['See ','i'],['Stripe webhook retries',p.v==='sel'?'u b sel':'u ac'],[W>=60?' (stripe.com/docs/webhooks)':'','d']];
 const out=[...l,[['  └','dd']],link].map(x=>fit(x,W));if(p.v==='sel')out.push(keys('enter open|c copy url',W,2));return p.v==='dis'?out.map(dim):out},
st:[['default',{},'—'],['focused',{v:'sel'},'tab next link|enter open|c copy url'],['loading',{v:'stream'},'esc stop','Half-open fence: body renders as code now; └ lands when the fence closes.'],['empty',null,'','Empty source renders nothing.'],['error',{v:'err'},'—','Malformed structures fall back to literal text with one dim notice line.'],['disabled',{v:'dis'},'—','Dim when its turn is rewound.']]});

/* 14 table */
const TC=[{h:'file',w:24,flex:1,trl:1},{h:'status',w:9,p:1},{h:'+',w:4,a:'r'},{h:'−',w:4,a:'r'}];
const TR=[['src/webhooks/retry.ts',['added','ok'],'24','0'],['src/webhooks/stripe.ts',['modified','ch'],'3','1'],['test/webhooks/retry.test.ts',['added','ok'],'41','0']];
def({id:'table',list:1,no:'14',name:'table',grp:G,
desc:'Headers, per-column alignment, sort indicator. Columns declare a drop priority; at 40 cols low-priority columns hide and the flexible column truncates from the left so file names stay readable.',
vs:'Most CLIs print markdown tables that wrap into noise at narrow widths. Orrery tables are nodes with column metadata, so they degrade by dropping columns, not by wrapping.',
node:['table',{columns:'{ key, label, align?, priority?, flex? }[]',rows:'Record<string, Cell>[]',sort:'{ key, dir }?',selected:'number?',state:'"ready" | "loading" | "error"',empty:'string'}],
base:{},
fn:(p,W,M)=>{const c=M?TC.map(x=>({...x})):TC.map(x=>({...x}));const rows=TR.map(r=>r.map(v=>M&&Array.isArray(v)?v[0]:v));
 if(p.v==='empty')return[...table(c,[],W,{sort:2,desc:1}),[sp(2),['no rows match "vendor/" · esc clears the filter','d']]];
 if(p.v==='load')return[...table(c,rows.slice(0,2),W,{sort:2,desc:1}),[sp(2),spin('d'),[' loading 2 of 40 rows','d']]];
 if(p.v==='err')return[...table(c,[],W),...para([sp(2),g(M,'✗','error','er'),sp(1)],'git diff --numstat failed: not a git repository. Run git init, or open the repo root.',W,'er')];
 const o={sort:2,desc:1};if(p.v==='sel'){o.sel=1;o.hfocus=2}const rs=p.v==='dis'?rows.map((r,i)=>i===2?{c:r,dis:1}:r):rows;return table(c,rs,W,o)},
st:[['default',{},'—'],['focused',{v:'sel'},'↑↓ row|←→ column|s sort|enter open'],['loading',{v:'load'},'esc cancel','Rows append below; column widths are fixed from the header so rows never re-align.'],['empty',{v:'empty'},'esc clear filter'],['error',{v:'err'},'r retry'],['disabled',{v:'dis'},'↑↓ row','Disabled rows dim and are skipped by ↑↓.']]});

/* 15 tree */
def({id:'tree',list:1,no:'15',name:'tree',grp:G,
desc:'Expandable nodes with ▸/▾ and │ guides. Children load lazily with an inline spinner; errors attach to the node that failed.',
vs:'Same shape as file trees in OpenCode. Orrery keeps collapsed-count hints ("12") so you can judge a folder before opening it.',
node:['tree',{nodes:'{ id, label, meta?, children?: TreeNode[] | "lazy", expanded, disabled? }[]',selected:'id?'}],
base:{},
fn:(p,W,M)=>{const n=(d,ic,lab,meta,c='i',s)=>{const l=[['│ '.repeat(d),'dd'],[ic+' ',d===0?'d':'dd'],[lab,c],...(meta?[['  '+meta,'d']]:[])];return s?sel(fit(l,W)):fit(l,W)};
 const base=[n(0,'▾','src/'),n(1,'▾','webhooks/'),n(2,'·','retry.ts','+24','i',p.v==='sel'),n(2,'·','stripe.ts','+3 −1')];
 if(p.v==='load')return[...base,n(1,'▾','lib/'),[['│ │ ','dd'],spin('d'),[' loading…','d']]];
 if(p.v==='empty')return[...base,n(1,'▾','vendor/'),[['│ │ ','dd'],['(empty)','d']]];
 if(p.v==='err')return[...base,n(1,'▾','secrets/'),...para([['│ │ ','dd'],g(M,'✗','error','er'),sp(1)],'permission denied. Grant read access or add it to .orreryignore.',W,'er')];
 if(p.v==='dis')return[...base,n(1,'▸','node_modules/','ignored','dd')];
 return[...base,n(1,'▸','lib/','12')]},
st:[['default',{},'—'],['focused',{v:'sel'},'↑↓ move|→ expand|← collapse|enter open'],['loading',{v:'load'},'← collapse'],['empty',{v:'empty'},'← collapse'],['error',{v:'err'},'r retry|← collapse'],['disabled',{v:'dis'},'↑↓ skip']]});

/* 16 diff */
def({id:'diff',list:1,no:'16',name:'diff',grp:G,
desc:'File header with counts, hunk headers, line numbers and +/− lines on tinted rows. At 40 cols one line-number column and long lines wrap under a ↪ gutter. In mono the +/− sign carries it all.',
vs:'Codex shows side-by-side at wide widths. Orrery stays unified at every width so a diff never changes layout when the pane is resized.',
node:['diff',{path:'string',status:'"added" | "modified" | "deleted" | "renamed"',hunks:'{ header, lines: { n, sign, text }[] }[]',streaming:'boolean',collapsed:'boolean',error:'string?'}],
base:{},
fn:(p,W,M)=>{const nw=W>=60?4:3;const hd=[['src/webhooks/stripe.ts','b'],['  ','',],['+3','ok'],[' ','',],['−1','er']];
 const L=(n,s,t)=>{const c=s==='+'?'addb':s==='-'?'delb':'';const pre=[[pr(n,nw)+' ','dd'],[s+' ',c||'dd']];const w=wrap(t,W-len(pre));return w.map((x,i)=>[...(i?[[' '.repeat(nw)+' ','dd'],['↪ ',c||'dd']]:pre),[ps(x,W-len(pre)),c||'i']])};
 const h=(t,s)=>{const l=[['@@ -58,4 +58,5 @@ ','ch'],['handleStripe','d']];return s?sel(fit(l,W)):fit(l,W)};
 if(p.v==='empty')return[fit([['src/webhooks/stripe.ts','b'],['  no changes','d']],W)];
 if(p.v==='dis')return[fit([['assets/logo.png','b'],['  binary · 48 KB → 51 KB','d']],W),fit([['yarn.lock','b'],['  4,812 lines · enter opens in pager','d']],W)];
 if(p.v==='err')return[fit(hd,W),...para([g(M,'✗','error','er'),sp(1)],'Hunk 2 did not apply: stripe.ts changed on disk. r reloads the file and re-diffs.',W,'er')];
 const out=[fit(hd,W),h('',p.v==='sel'),...L('58',' ','const event = verifySignature(req);'),...L('59','-','await dispatchEvent(event);'),...L('59','+','await withRetry(() => dispatchEvent(event), 5, 200);')];
 if(p.v==='stream'){out.push([[pr('60',nw)+' ','dd'],['+ ','addb'],['// rethrows on','addb'],[' ','cur']]);out[0]=fit([...hd,['  writing…','d']],W)}else out.push(...L('60','+','// rethrows on exhaustion; Stripe retries on 500'));
 if(p.v==='sel')out.push(keys('enter fold|] next hunk|[ prev',W,nw+1));return out},
st:[['default',{},'ctrl+o expand file'],['focused',{v:'sel'},'enter fold hunk|] next|[ prev|o open in editor'],['loading',{v:'stream'},'esc stop','Lines append as the tool writes; counts in the header update in place (fixed-width).'],['empty',{v:'empty'},'—'],['error',{v:'err'},'r reload|o open file'],['disabled',{v:'dis'},'enter open in pager','Binary and oversize files show a summary row instead of lines.']]});

/* 17 progress */
const bar=(n,t,w,M,c='ac')=>{const f=t?Math.round(n/t*w):0;return M?[['['+'#'.repeat(f)+'.'.repeat(w-f)+']','i']]:[['━'.repeat(f),c],['━'.repeat(w-f),'dd']]};
TUI.bar=bar;
def({id:'progress',list:1,no:'17',name:'progress',grp:G,
desc:'Label, bar, done/total. Width of the bar is fixed from the available columns at mount, so counts ticking never move it. Indeterminate shows a 4-cell window sweeping the track.',
vs:'Colour-only bars disappear under NO_COLOR. Orrery uses ━ in colour and [####....] in mono, both the same width.',
node:['progress',{label:'string',done:'number',total:'number | null (indeterminate)',state:'"running" | "paused" | "error" | "done"',error:'string?'}],
base:{n:62,t:100},
fn:(p,W,M)=>{const lw=W>=60?12:9,bw=W-lw-12;const lab=[[ps(p.lab||'Indexing',lw),'i']];
 if(p.v==='ind')return[fit([...lab,...(M?[['[..####'+'.'.repeat(bw-6)+']','i']]:[['━━','dd'],['━━━━','ac'],['━'.repeat(bw-6),'dd']]),['  scanning','d']],W)];
 if(p.v==='empty')return[fit([...lab,...bar(0,1,bw,M),['   0/0','d']],W),[['nothing to index · workspace is empty','d']]];
 const c=p.v==='err'?'er':p.v==='dis'?'dd':'ac';const l=fit([...lab,...bar(p.n,p.t,bw,M,c),[pr(p.n+'/'+p.t,9),'d']],W);
 if(p.v==='err')return[l,...para([g(M,'✗','error','er'),sp(1)],'Stopped at 41/100: disk full. Free space, then r resumes from 41.',W,'er')];
 if(p.v==='dis')return[l,[['paused · p resume','d']]];return[l]},
st:[['default',{},'—'],['focused',null,'','Not focusable. Its owner (task, command) carries keys.'],['loading',{v:'ind'},'esc cancel'],['empty',{v:'empty'},'—'],['error',{n:41,v:'err'},'r resume'],['disabled',{n:41,v:'dis'},'p resume']]});

/* 18 stream */
def({id:'stream',list:1,no:'18',name:'stream',grp:G,
desc:'A named output channel. Header with name and state; the last N lines tail under a │ gutter (live colour while running). Closing freezes it with the exit line; the full log stays behind ctrl+o.',
vs:'Claude Code folds long output to "+N lines". Orrery tails live and keeps a fixed height (N rows) from the first byte, so a chatty process cannot push the thread around.',
node:['stream',{name:'string',channel:'"stdout" | "stderr" | "log"',state:'"open" | "closed" | "detached"',tail:'number (rows)',exit:'number?',lines:'string[] (append-only)'}],
base:{v:'closed'},
fn:(p,W,M)=>{const run=p.v==='run'||p.v==='sel';const gc=run?(M?'d':'lv'):'dd';const st=run?[spin('lv'),[' running · 12s','lv']]:p.v==='err'?[g(M,'■','exit 1','er'),[' exit 1 · 4s','er']]:p.v==='det'?[['detached','d']]:[g(M,'■','closed','d'),[' exit 0 · 48 lines','d']];
 let hd=lr([['dev-server','b'],[' · stdout','d']],st,W,true);if(p.v==='sel')hd=sel(hd);
 const L=t=>fit([['│ ',gc],[t,p.v==='err'?'er':'d2']],W);
 if(p.v==='empty')return[lr([['dev-server','b'],[' · stdout','d']],[spin('lv'),[' 3s','lv']],W,true),fit([['│ ',gc],['no output yet','d']],W)];
 if(p.v==='err')return[hd,L('Error: listen EADDRINUSE :::3000'),...para([sp(2)],'Port 3000 is taken. Stop the other server (L2·15, k) or set PORT.',W,'d')];
 if(p.v==='det')return[hd,...para([sp(2)],'Output continues in ~/.orrery/logs/dev-server.log · o open',W,'d')];
 const out=[hd,L('ready on http://localhost:3000'),L('POST /api/webhooks 200 12ms'),L('POST /api/webhooks 500 3ms')];if(run)out[3]=[...out[3],[' ','cur']];if(p.v==='sel')out.push(keys('ctrl+o full log|f follow|ctrl+b background',W,2));return out},
st:[['default',{},'ctrl+o full log'],['focused',{v:'sel'},'ctrl+o full log|f follow|ctrl+b background'],['loading',{v:'run'},'ctrl+b background|esc stop'],['empty',{v:'empty'},'esc stop'],['error',{v:'err'},'ctrl+o full log|r rerun'],['disabled',{v:'det'},'o open log']]});

/* 19 task */
const TK=['Read PAY-412 and the handler','Add withRetry() with jitter','Wrap dispatchEvent','Run webhook tests','Summarise changes'];
const tick=(s,M)=>M?{d:['[x]','i'],a:['[>]','b'],p:['[ ]','d'],e:['[!]','b'],s:['[-]','d']}[s]:{d:['✓','ok'],a:['◼','ac'],p:['○','dd'],e:['✗','er'],s:['–','dd']}[s];
const taskRow=(s,t,W,M,extra)=>fit([tick(s,M),[' '+t,s==='a'?'b':s==='d'?'d':s==='s'?'dd':s==='e'?'er':'i'],...(extra?[['  '+extra,'d']]:[])],W);
TUI.taskRow=taskRow;TUI.TK=TK;
def({id:'task',list:1,no:'19',name:'task',grp:G,
desc:'Checklist whose items tick in place: ○ pending, ◼ current, ✓ done, ✗ failed, – skipped. Mono uses [ ] [>] [x] [!] [-], same width.',
vs:'Claude Code strikes through done items. Strikethrough is unsupported in many terminals (and invisible in some mono themes), so Orrery changes the mark and dims the text instead.',
node:['task',{title:'string',items:'{ id, text, state: "pending" | "active" | "done" | "failed" | "skipped", note? }[]'}],
base:{s:'ddapp'},
fn:(p,W,M)=>{const d=[...p.s].filter(x=>x==='d').length;const hd=fit([['Tasks ','b'],[d+'/'+TK.length,'d']],W);
 if(p.v==='empty')return[fit([['Tasks ','b'],['0/0','d']],W),[sp(2),['no tasks yet · the agent adds them as it plans','d']]];
 return[hd,...TK.map((t,i)=>{const r=[sp(2),...taskRow(p.s[i],t,W-2,M,p.s[i]==='e'?'1 failed':p.s[i]==='s'?'skipped':p.s[i]==='a'&&p.v==='load'?'':'')];return p.v==='sel'&&i===1?sel(r):r}),...(p.v==='load'?[[sp(4),spin('ac'),[' working · 8s','d']]]:[])]},
st:[['default',{},'—'],['focused',{v:'sel'},'↑↓ move|enter jump to turn'],['loading',{v:'load'},'esc stop'],['empty',{v:'empty'},'—'],['error',{s:'ddde'+'p'},'r retry step|ctrl+o details'],['disabled',{s:'dddds'},'—']]});

/* 20 question */
def({id:'question',list:1,no:'20',name:'question',grp:G,
desc:'A prompt with choices and a default. Numbers pick directly; enter takes the default. Optional timeout counts down on the default.',
vs:'Gemini CLI answers questions in a modal. Orrery questions are inline nodes (or inside the dock), and a default is always named so enter is never a guess.',
node:['question',{prompt:'string',choices:'{ key, label, hint? }[]',default:'key',timeoutMs:'number?',state:'"asking" | "answered" | "invalid"',answer:'key?'}],
base:{s:0},
fn:(p,W,M)=>{const q=fit([['? ','b ac'],['Push fix/stripe-retry to origin?','b']],W);const ch=[['Yes, push','default'],['No, keep it local',''],['Open a draft PR','']];
 const rows=ch.map(([t,h],i)=>{const on=i===p.s,l=[[on?'❯ ':'  ',on?'ac':''],[(i+1)+'. ','d'],[t,p.v==='dis'?'dd':on?'b':'i'],...(h?[['  '+h,'d']]:[])];return on&&p.v!=='dis'?sel(fit([sp(2),...l],W)):fit([sp(2),...l],W)});
 if(p.v==='load')return[q,...rows,[sp(4),['enter picks "Yes, push" in 24s','d']]];
 if(p.v==='empty')return[fit([['? ','b ac'],['What should the PR title be?','b']],W),[sp(2),['type an answer in the input below','d']]];
 if(p.v==='err')return[q,...rows,[sp(2),g(M,'✗','error','er'),[' "4" is not a choice · press 1–3','er']]];
 if(p.v==='dis')return[fit([g(M,'✓','done','ok'),[' Push to origin? ','d'],['No','i'],['  · answered by policy (never push)','d']],W)];
 return[q,...rows]},
st:[['default',{},'1-3 pick|enter default|esc skip'],['focused',{s:2},'↑↓ move|enter choose|esc skip'],['loading',{v:'load'},'any key stop timer|enter choose'],['empty',{v:'empty'},'enter answer|esc skip','No choices: the input switches to answer mode.'],['error',{v:'err'},'1-3 pick'],['disabled',{v:'dis'},'—']]});

/* 21 form */
def({id:'form',list:1,no:'21',name:'form',grp:G,
desc:'Five field kinds: text, secret, select, multi-select, confirm. Label column at ≥60 cols; labels stack above fields below that. Without a TTY (or when the host asks) it degrades to one question per line.',
vs:'Most CLIs have no form node; flows chain questions. Orrery shows all fields at once when there is room, and uses the identical sequential fallback when there is not, so extensions write one form.',
node:['form',{fields:'{ key, kind: "text" | "secret" | "select" | "multi" | "confirm", label, value?, options?, required?, error? }[]',focused:'key',state:'"editing" | "submitting" | "error"',submitLabel:'string'}],
base:{f:1},
fn:(p,W,M)=>{const wide=W>=60,lw=14;const F=[['Provider','Google Gemini ▾'],['API key',p.v==='empty'?'':'••••••••••••3f9a'],['Region','us-central1 ▾'],['Models',M?'[x] 2.5-pro [x] 2.5-flash':'■ 2.5-pro  ■ 2.5-flash  □ 2.0'],['Default',M?'(•) yes ( ) no':'● yes  ○ no']];
 if(p.v==='seq')return[[['? ','b ac'],['Provider ','b'],['google','i']],[['? ','b ac'],['API key ','b'],['••••••••3f9a','i']],[['? ','b ac'],['Region ','b'],['(us-central1) ','d'],[' ','cur']]];
 const out=[];F.forEach(([l,v],i)=>{const on=p.f===i&&p.v!=='dis';const vv=v||(i===1?'paste key':'');const vc=p.v==='dis'?'dd':v?'i':'d';
  if(wide){let r=[[on?'❯ ':'  ',on?'ac':''],[ps(l,lw),on?'b':'d'],[vv,vc],...(on&&p.v!=='load'?[[' ','cur']]:[])];out.push(on?sel(fit(r,W)):fit(r,W))}
  else{out.push(fit([[on?'❯ ':'  ',on?'ac':''],[l,on?'b':'d']],W));const r=fit([sp(4),[vv,vc]],W);out.push(on?sel(r):r)}
  if(p.v==='err'&&i===1)out.push(...para([sp(wide?lw+2:4),g(M,'✗','error','er'),sp(1)],'Key must start with AIza. Copy it again from AI Studio.',W,'er'))});
 out.push(p.v==='load'?[sp(2),spin('lv'),[' saving to keychain…','d']]:[sp(2),['[ Save ]',p.v==='dis'?'dd':'b'],p.v==='dis'?['  finish sign-in first','d']:sp(0)]);return out},
st:[['default',{f:-1},'tab first field'],['focused',{},'tab next|shift+tab prev|enter save|esc cancel'],['loading',{v:'load',f:-1},'esc cancel'],['empty',{v:'empty'},'tab next|ctrl+v paste'],['error',{v:'err'},'tab next|enter save'],['disabled',{v:'dis'},'esc cancel'],['sequential',{v:'seq'},'enter answer|esc skip','Fallback: one prompt per line. Also used by non-TTY clients.']]});

/* 22 stack / section */
def({id:'stack',list:1,no:'22',name:'stack / section',grp:G,
desc:'stack groups a tool call with its result under one gutter. section is a titled rule that groups several stacks, e.g. "Tests" or a subagent\'s work.',
vs:'Equivalent to Claude Code\'s call/⎿ result pairing, expressed as a node so extensions can group their own calls.',
node:['stack',{children:'Node[]',gap:'0 | 1'}],
base:{},
fn:(p,W,M)=>{const a=[...tool('Read','src/webhooks/stripe.ts',W,M,{dur:'0.2s',sel:p.v==='sel'}),...res('Read 142 lines',W)];
 const b=p.v==='load'?[...tool('Grep','"dispatchEvent" src/',W,M,{st:'run',dur:'1s'})]:p.v==='err'?[...tool('Grep','"dispatchEvent" src/',W,M,{st:'err'}),...res('ripgrep not found. Install rg or set tools.grep = "grep".',W,'er')]:p.v==='dis'?[...tool('Grep','"dispatchEvent" src/',W,M,{st:'deny'}),...res('denied by you',W)]:[...tool('Grep','"dispatchEvent" src/',W,M,{dur:'0.1s'}),...res('4 matches in 3 files',W)];
 if(p.v==='empty')return[rule(W,[['Tests','b']]),[sp(2),['no calls yet','d']]];
 return[rule(W,[['Investigate','b']],[['2 calls','d']]),...a,...b]},
st:[['default',{},'—'],['focused',{v:'sel'},'ctrl+o expand|↑↓ move'],['loading',{v:'load'},'esc stop'],['empty',{v:'empty'},'—'],['error',{v:'err'},'r retry'],['disabled',{v:'dis'},'—']]});

/* 23 list */
const LI=[['Anthropic','Claude Pro / Max · oauth'],['OpenAI','ChatGPT Plus / Pro · oauth'],['Google','Gemini API key'],['Azure OpenAI','needs an org admin',1]];
def({id:'list',list:1,no:'23',name:'list',grp:G,
desc:'Navigable, selectable list. ❯ plus a selection band marks the row; disabled rows dim, state their reason and are skipped by ↑↓.',
vs:'Same idiom as Claude Code pickers. Orrery always shows why an item is disabled instead of hiding it, so the list shape is stable across accounts.',
node:['list',{items:'{ id, label, detail?, disabled?, reason? }[]',selected:'id',multi:'boolean',state:'"ready" | "loading" | "error"'}],
base:{s:0},
fn:(p,W,M)=>{const rows=(p.v==='load'?LI.slice(0,2):LI).map(([a,b,d],i)=>{const on=i===p.s&&!d&&p.v!=='dis';const l=fit([[on?'❯ ':'  ',on?'ac':''],[ps(a,W>=60?16:13),d||p.v==='dis'?'dd':on?'b':'i'],[b,d||p.v==='dis'?'dd':'d']],W);return on?sel(l):l});
 if(p.v==='load')rows.push([sp(2),spin('d'),[' detecting local models…','d']]);
 if(p.v==='empty')return[[sp(2),['no providers installed · /providers add','d']]];
 if(p.v==='err')return[...rows.slice(0,2),...para([sp(2),g(M,'✗','error','er'),sp(1)],'Could not read providers.toml line 7. Fix it, then r.',W,'er')];
 return rows},
st:[['default',{},'↑↓ move|enter choose|esc cancel'],['focused',{s:2},'↑↓ move|enter choose|/ filter'],['loading',{v:'load'},'↑↓ move|esc cancel'],['empty',{v:'empty'},'esc close'],['error',{v:'err'},'r retry|esc close'],['disabled',{v:'dis'},'esc close','Whole list disabled while a request is in flight.']]});

/* 24 button */
def({id:'button',list:1,no:'24',name:'button',grp:G,
desc:'[ Label ] with a key letter. Focus fills it with the accent (reverse video in mono). Loading swaps the label for a spinner at the same width.',
vs:'TUI buttons are rare in agent CLIs; Orrery needs them for extension UIs. Width is fixed to the longest of its labels so state changes never shift neighbours.',
node:['button',{label:'string',key:'string?',state:'"idle" | "busy" | "error" | "disabled"',reason:'string?',primary:'boolean'}],
base:{},
fn:(p,W,M)=>{const B=(t,c)=>[['[ ','dd'],[t,c],[' ]','dd']];const a=p.v==='sel'?[['[ Open PR ]','btn']]:p.v==='load'?[['[ ','dd'],spin('ac'),[' Opening ','d'],[' ]','dd']]:B('Open PR',p.v==='dis'?'dd':'b');
 const l=fit([...a,sp(2),...B('Copy diff','i'),sp(2),...B('Discard','i')],W);
 if(p.v==='err')return[l,...para([g(M,'✗','error','er'),sp(1)],'gh is not signed in. Run gh auth login, then press o again.',W,'er')];
 if(p.v==='dis')return[l,[['Open PR needs a pushed branch · p push first','d']]];return[l]},
st:[['default',{},'tab focus'],['focused',{v:'sel'},'enter press|tab next|o shortcut'],['loading',{v:'load'},'esc cancel'],['empty',null,'','A button always has a label.'],['error',{v:'err'},'o retry'],['disabled',{v:'dis'},'p push first']]});

/* 25 command */
def({id:'command',list:1,no:'25',name:'command',grp:G,
desc:'A shell line: $ command, live output tail, exit status and duration. Output is capped at 6 rows inline; the rest is behind ctrl+o.',
vs:'Codex shows the command after it finishes. Orrery reserves the rows when the command starts and fills them, so the thread does not jump when output lands.',
node:['command',{cmd:'string',cwd:'string',state:'"running" | "exited" | "blocked"',exit:'number?',ms:'number',output:'string[]',tail:'number'}],
base:{},
fn:(p,W,M)=>{const run=p.v==='run';const st=run?[spin('lv'),[' 2.1s','lv']]:p.v==='err'?[g(M,'✗','exit 1','er'),[' exit 1 · 2.4s','er']]:p.v==='dis'?[['blocked','d']]:[g(M,'✓','exit 0','ok'),[' exit 0 · 2.4s','d']];
 let hd=lr([['$ ','d'],['npm test -- webhooks','b']],st,W,true);if(p.v==='sel')hd=sel(hd);const L=(t,c='d2')=>fit([['  ','',],[t,c]],W);
 if(p.v==='empty')return[hd,L('(no output)','d')];
 if(p.v==='dis')return[hd,...para([sp(2)],'Network is off in this sandbox. Allow it with /sandbox net on, or run it yourself with !.',W,'d')];
 const o=[hd,L('✓ webhooks/signature.test.ts (6)'),L('✓ webhooks/stripe.test.ts (9)')];
 if(run)o.push([sp(2),['webhooks/retry.test.ts','d2'],[' ','cur']]);else if(p.v==='err')o.push(L('✗ retry.test.ts › gives up after 5 attempts','er'),L('Tests 1 failed | 19 passed','i'));else o.push(L('✓ webhooks/retry.test.ts (5)'),L('Tests 20 passed (20)','i'));
 if(p.v==='sel')o.push(keys('ctrl+o full output|r rerun|c copy',W,2));return o},
st:[['default',{},'ctrl+o full output'],['focused',{v:'sel'},'ctrl+o full output|r rerun|c copy'],['loading',{v:'run'},'esc stop|ctrl+b background'],['empty',{v:'empty'},'r rerun'],['error',{v:'err'},'ctrl+o full output|r rerun'],['disabled',{v:'dis'},'! run yourself']]});

/* 26 collapsible */
def({id:'collapsible',list:1,no:'26',name:'collapsible',grp:G,
desc:'Title with ▸/▾, a count, and a body. Collapsed height is always one row.',
vs:'—',
node:['collapsible',{title:'string',count:'string?',open:'boolean',body:'Node',state:'"ready" | "loading" | "error"'}],
base:{},
fn:(p,W,M)=>{const open=p.v==='open'||p.v==='sel';let hd=fit([[open?'▾ ':'▸ ','d'],['Full output','i'],['  48 lines','d']],W);if(p.v==='sel')hd=sel(hd);
 if(p.v==='load')return[fit([['▾ ','d'],['Full output','i'],['  ','',],spin('d'),[' loading','d']],W)];
 if(p.v==='empty')return[fit([['▸ ','dd'],['Full output','d'],['  empty','d']],W)];
 if(p.v==='err')return[fit([['▾ ','d'],['Full output','i']],W),...para([sp(2),g(M,'✗','error','er'),sp(1)],'Log file was rotated. o opens ~/.orrery/logs.',W,'er')];
 if(p.v==='dis')return[fit([['▸ ','dd'],['Full output','dd'],['  purged after 7 days','d']],W)];
 return open?[hd,[['│ ','dd'],['> vitest run webhooks','d2']],[['│ ','dd'],['✓ webhooks/signature.test.ts (6)','d2']],[['│ ','dd'],['… 45 more','d']]]:[hd]},
st:[['default',{},'enter expand|ctrl+o expand'],['focused',{v:'sel'},'enter collapse|↑↓ move'],['loading',{v:'load'},'enter collapse'],['empty',{v:'empty'},'—'],['error',{v:'err'},'o open logs'],['disabled',{v:'dis'},'—']]});

/* 27 custom */
def({id:'custom',list:1,no:'27',name:'custom (extension fallback)',grp:G,
desc:'A namespaced extension node (e.g. linear.issue). Clients that cannot render it draw the core fallback: a dashed ┄ box titled with the namespace, holding the fallback nodes the extension supplied (or a key: value summary of its props).',
vs:'No other harness guarantees a fallback. The dashed border is the only place Orrery uses ┄, so "this is an extension shown in fallback" is readable without colour.',
node:['custom',{ns:'string (e.g. "linear.issue")',props:'object',fallback:'Node[] (required)',state:'"fallback" | "loading" | "error" | "disabled"'}],
base:{},
fn:(p,W,M)=>{const o={k:'x',t:[['linear.issue','d']],r:[['ext','d']],c:p.v==='sel'?(M?'i':'ac'):p.v==='err'?'er':'dd'};
 const body=p.v==='empty'?[[['id ','d'],['PAY-412','i']],[['state ','d'],['in_progress','i']],[['(no fallback supplied · showing props)','d']]]:[[['PAY-412 ','b'],['Stripe webhooks drop events','i']],[['In Progress · @maya · 3 comments','d']]];
 if(p.v==='load')body.push([spin('d'),[' linear extension loading','d']]);
 if(p.v==='err')body.push(...para([g(M,'✗','error','er'),sp(1)],'extension crashed: TypeError at render. /skills reload linear',W-4,'er'));
 if(p.v==='dis')body.push([['extension disabled · /skills enable linear','d']]);
 if(p.v==='sel')body.push(keys('enter open in Linear|c copy id',W-4));
 return box(body,W,o)},
st:[['default',{},'—'],['focused',{v:'sel'},'enter open|c copy id'],['loading',{v:'load'},'—','Fallback draws first; the rich view replaces it in place with the same height.'],['empty',{v:'empty'},'—'],['error',{v:'err'},'/skills reload'],['disabled',{v:'dis'},'/skills enable']]});
})();
