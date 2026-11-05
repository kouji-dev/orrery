(()=>{
const {len,sp,fit,pad,lr,center,tr,trL,ps,pr,wrap,box,rule,g,mark,spin,sel,dim,cls,keys,para,user,prose,tool,res,outcome,table,def}=TUI;
const G='Chrome · Tier 1';
/* 1 Banner */
def({id:'banner',list:1,no:'1',name:'Banner',grp:G,
desc:'The first thread item. Pixel mark in the brand colours: 4 x 4 squares as an image on image-capable terminals (Kitty, iTerm2, WezTerm, Ghostty, Sixel), 8 x 8 half blocks as the truecolor fallback, then wordmark, harness, version, workspace, trust and model. Scrolls away with the thread.',
vs:'Claude Code and Gemini CLI spend 6–10 rows on an ASCII logo at every launch. Orrery draws the mark only at ≥64 cols (inline image where the terminal supports it, ▀ half-blocks where it does not) and falls back to a 6-row box, so the first prompt stays above the fold at 40×24.',
node:['banner',{harness:'string',version:'string',workspace:'{ path, branch? }',trust:'"trusted" | "untrusted"',model:'{ id, provider } | null',state:'"idle" | "loading" | "error"',error:'string?',mark:'"image" | "pixel" | "none" (resolved from terminal capabilities)'}],
base:{name:'payments-agent',ver:'0.9.2',path:'~/northwind/payments',br:'fix/stripe-retry',trust:1,model:'claude-opus-4.1',prov:'anthropic',st:'idle',mark:'image'},
fn:(p,W,M)=>{
 const tl=p.trust?[g(M,'✓','trusted','ok'),[' trusted workspace','d']]:[g(M,'▲','untrusted','at'),[' untrusted · tools off · /trust','at']];
 const ml=p.st==='loading'?[spin('lv'),[' resolving model…','d']]:p.model?[['model ','d'],[p.model,'i'],[' · '+p.prov,'d']]:[g(M,'▲','no model','at'),[' none · /model to pick one','at']];
 const last=p.err?null:[['/help · /model · /providers · ? keys','d']];
 if(W>=64&&!M){const rw=W-17;const ls=[[],[['orrery','b'],['  '+p.name,'i']],[['harness v'+p.ver,'d']],[],[[p.path,'d2'],['  ⎇ '+p.br,'d']],tl,ml,p.err?[['✗ '+p.err,'er']]:last];
  const mk=p.mark==='pixel'?'<orrery-pixel size="13" render="tui" state="'+(p.st==='idle'?'static':p.st)+'"></orrery-pixel>':'<div style="width:15ch;height:128px;display:flex;align-items:center;justify-content:center"><orrery-mark size="112" state="'+(p.st==='idle'?'static':p.st)+'"></orrery-mark></div>';
  return[{blk:{w:17,h:8,html:mk},lines:ls.map(l=>fit(l,rw))}]}
 const iw=W-4;const body=[[[p.name,'i']],[[trL(p.path,iw-2-p.br.length>12?iw:iw),'d2']],[['⎇ '+p.br,'d']],tl,ml];
 if(p.err)wrap('✗ '+p.err,iw).forEach(w=>body.push([[w,'er']]));
 return box(body,W,{t:M?[['orrery','b']]:[{px:p.st==='idle'?'static':p.st},[' orrery','b']],r:[['v'+p.ver,'d']],c:p.err?'er':'dd'})},
st:[['default',{},'home back to banner|pgup scroll'],
['focused',null,'','Not focusable. Home scrolls the thread back to it; it never takes keys.'],
['loading',{st:'loading'},'ctrl+c quit'],
['empty',{model:null},'/model pick a model|/providers sign in'],
['error',{st:'error',err:'harness.toml:12 unknown key "toolz". Fix it, then /reload'},'/reload retry|ctrl+c quit'],
['pixel fallback',{mark:'pixel'},'home back to banner','Terminal has truecolor but no inline-image protocol (Alacritty, tmux without passthrough): the logo draws in ▀ half blocks, 8 x 8 squares where an image has 4 x 4.'],
['disabled',{trust:0},'/trust trust this folder|ctrl+c quit','Untrusted workspace: tools and hooks are off until /trust.']]});

/* 2 Thread */
function sample(W,M){return[...user('add retries to the stripe webhook handler',W),[],...prose("I'll read the handler first, then wrap dispatch in a retry with backoff.",W),[],...tool('Read','src/webhooks/stripe.ts',W,M,{dur:'0.2s'}),...res('Read 142 lines',W),[],...tool('Update','src/webhooks/stripe.ts',W,M,{dur:'0.4s'}),...res('Updated with +3 −1',W),[],...prose('The handler now retries 5 times with full jitter before returning 500.',W),[],outcome('done','1m 52s · 9 tools · $0.46',W,M)]}
def({id:'thread',list:1,no:'2',name:'Thread',grp:G,
desc:'Virtualized transcript. Follows the bottom until you scroll; then it holds position and a "↓ N new" pill counts what arrived. The last column is reserved for the scroll track so nothing reflows when it appears.',
vs:'Claude Code and Codex print into terminal scrollback, so the terminal owns scrolling and redraws can tear on resize. Orrery is fullscreen (like OpenCode) with its own virtualized list: scroll position survives streaming, resize and overlays.',
node:['thread',{items:'Node[] (virtualized)',follow:'boolean',newCount:'number',loadingOlder:'boolean',error:'string?'}],
base:{mode:'follow',n:3},
fn:(p,W,M)=>{const cw=W-1,H=10;let src=sample(cw,M);let rows,trk=null;
 if(p.mode==='empty'){rows=[[],[],[],center([['No messages yet','d']],cw),center([['type below · / commands · ? keys','d']],cw),[]];}
 else if(p.mode==='error'){rows=[...para([g(M,'✗','error','er'),sp(1)],"Couldn't restore 14 earlier turns: session.jsonl ends mid-write. New messages still work; /resume picks another session.",cw,'er'),[],...src.slice(-6)]}
 else if(p.mode==='scrolled'){rows=src.slice(2,2+H-1);rows.push(center([['── ','ac'],['↓ '+p.n+' new','b ac'],[' · end ──','ac']],cw));trk=[3,5]}
 else if(p.mode==='loading'){rows=[[spin('d'),[' loading earlier turns…','d']],...src.slice(-(H-1))]}
 else rows=src.slice(-H);
 if(p.mode==='dim')rows=rows.map(dim);
 return rows.map((l,i)=>{const t=trk?(i>=trk[0]&&i<trk[0]+trk[1]?['┃',M?'i':'ac']:['│','dd']):[' ',''];return[...pad(l,cw),t]})},
st:[['default',{},'pgup/pgdn scroll|home top|end bottom|wheel scroll','Following the bottom. New content appends; the view stays pinned.'],
['focused',{mode:'scrolled'},'pgup/pgdn page|↑↓ line|end jump to new|esc back to input','Scrolled up: position holds while 3 items arrive below. Track appears in the reserved column.'],
['loading',{mode:'loading'},'pgup keep scrolling','Older turns page in above; the viewport anchors to the first visible row.'],
['empty',{mode:'empty'},'/ commands|? keys'],
['error',{mode:'error'},'/resume pick session|pgup scroll'],
['disabled',{mode:'dim'},'esc close overlay','An overlay (palette, help) is open: the thread dims and takes no keys.']]});

/* 3 Message / turn */
def({id:'message',list:1,no:'3',name:'Message / turn',grp:G,
desc:'User prompt echoed as "> …" on a tinted band; model prose under a ● gutter; one outcome line closes the turn.',
vs:'Claude Code uses ⏺, which some fonts (Windows Terminal, older macOS fallbacks) render as a 2-cell emoji and break alignment. Orrery draws ● (U+25CF, always text-width) and accepts ⏺ as an alias. Outcome lines carry duration, tool count and cost, which Codex only shows on exit.',
node:['turn',{prompt:'string',items:'Node[]',outcome:'"done" | "interrupted" | "error" | null',meta:'{ ms, tools, cost }',error:'{ message, action }?',rewound:'boolean'}],
base:{k:'done'},
fn:(p,W,M)=>{const u=user('add retries to the stripe webhook handler, cap at 5',W);
 if(p.k==='stream')return[...u,[],...prose('The handler calls dispatchEvent once and returns 500 on any throw, so a transient failure waits for',W,{caret:1})];
 if(p.k==='empty')return[...u,[],[['● ','d'],['(empty response)','d']],...para([sp(2)],'The model returned no text. r retries; /model switches model.',W,'d')];
 if(p.k==='error')return[...u,[],outcome('err','anthropic 529 overloaded · 4s',W,M),...para([sp(2)],'r retry now · /model switch model · ctrl+o details',W,'d')];
 if(p.k==='int')return[...u,[],...prose('I\'ll read the handler first, then',W),[],outcome('int','12s · ↑ edits your prompt',W,M)];
 const body=[...u,[],...prose('Fixed. withRetry() makes 5 attempts with full jitter; the handler still returns 500 if every attempt fails.',W),[],outcome('done','1m 52s · 9 tools · $0.46',W,M)];
 if(p.k==='sel')return body.map((l,i)=>i<2?sel(l):l).concat([keys('c copy|r retry|e edit|f fork|esc',W,2)]);
 if(p.k==='rew')return[...body.map(dim),[['  (rewound · esc esc to restore)','d']]];
 return body},
st:[['default',{},'↑ edit last prompt|ctrl+o expand'],
['focused',{k:'sel'},'c copy|r retry|e edit & resend|f fork|esc','Selected with ↑ from an empty input or a click. Actions are element L2·7.'],
['loading',{k:'stream'},'esc stop|ctrl+o reasoning','Streams in place: the block grows downward; wrapped lines never re-flow above the caret.'],
['empty',{k:'empty'},'r retry|/model'],
['error',{k:'error'},'r retry|/model|ctrl+o details'],
['disabled',{k:'rew'},'esc×2 restore','After a rewind, later turns stay visible but dim until the next prompt drops them.'],
['interrupted',{k:'int'},'↑ edit prompt|enter resend']]});

/* 4 Agent status pin */
const PS={idle:['Ready','d'],loading:['Loading','lv'],thinking:['Thinking','ac'],executing:['Executing','lv'],waiting:['Waiting','at'],done:['Done','ok'],error:['Error','er']};
def({id:'status',list:1,no:'4',name:'Agent status pin',grp:G,
desc:'Pinned to the newest turn. Seven agent states, each with an animated mark in a 2-cell slot (vector on image-capable terminals, braille dots on truecolor, spinner glyph elsewhere), a title, a dim detail line and elapsed time. The row is reserved once a turn exists, so state changes never shift the layout.',
vs:'Claude Code shows one spinner line with a whimsical verb. Orrery keeps the verb slot (title) but adds a fixed detail line that says what is happening, and the mark encodes state by motion as well as colour so it survives monochrome.',
node:['status',{state:'"idle" | "loading" | "thinking" | "executing" | "waiting" | "done" | "error"',title:'string',detail:'string?',startedAt:'epoch ms',tokens:'{ in, out }?',mark:'"image" | "pixel" | "spinner"'}],
base:{st:'thinking',title:'Thinking',t:'3s',det:'planning the retry wrapper',tok:'↑ 1.2k  ↓ 340'},
fn:(p,W,M)=>{const[,c]=PS[p.st];const m=M?['['+p.st+']','b']:p.spinner?spin(c):p.pixel?{px:p.st,pixel:1}:{px:p.st};
 const l1=[m,[' '+p.title,M?'b':c],[' · '+p.t,'d']];return[lr(l1,p.tok?[[p.tok,'d']]:[],W),fit([sp(M?1:3),[p.det,'d']],W)]},
st:[['default',{st:'idle',title:'Ready',t:'1m 52s ago',det:'type a prompt · / commands',tok:''},'enter send|/ commands'],
['focused',null,'','Not focusable. esc stops the turn from anywhere.'],
['loading',{st:'loading',title:'Loading',t:'1s',det:'connecting to anthropic',tok:''},'esc cancel'],
['thinking',{},'esc stop|ctrl+o reasoning'],
['executing',{st:'executing',title:'Running npm test',t:'8s',det:'Bash · webhook suite · 14/20 files'},'esc stop|ctrl+b background it'],
['waiting',{st:'waiting',title:'Waiting for you',t:'8s',det:'answer the consent bar below',tok:''},'y allow|n deny|esc deny & stop'],
['done',{st:'done',title:'Done',t:'1m 52s',det:'9 tools · 41.2k tokens · $0.46',tok:''},'enter next prompt'],
['error',{st:'error',title:'Error',t:'4s',det:'anthropic 529 overloaded · r retry · /model switch',tok:''},'r retry|/model'],
['spinner',{spinner:1},'esc stop','Spinner fallback for terminals without truecolor: · ✢ ✳ ∗ ✻ ✽ at 140 ms.'],
['pixel',{pixel:1},'esc stop','Truecolor without inline images: the 13-px pixel mark in ▀ half-blocks, same 2 cells.'],
['empty',null,'','Renders nothing before the first turn. Once a turn exists the two rows stay reserved.'],
['disabled',{st:'idle',title:'Stopped',t:'12s',det:'interrupted with esc · ↑ edits your prompt',tok:''},'↑ edit prompt']]});

/* 5 Reasoning fold */
def({id:'fold',list:1,no:'5',name:'Reasoning fold',grp:G,
desc:'One line while reasoning streams ("✻ Thinking… Ns ▸"), then "✻ Thought for Ns ▸". Expands to the reasoning text under a │ rule. ctrl+o toggles the newest fold; click toggles any.',
vs:'Same shape as Claude Code. Orrery keeps the fold expanded if you opened it mid-stream (it does not snap shut when reasoning ends), and states when a provider hides or redacts reasoning instead of showing an empty fold.',
node:['reasoning',{state:'"streaming" | "done" | "hidden" | "redacted" | "cut"',text:'string',seconds:'number',open:'boolean'}],
base:{st:'done',s:6,open:0},
fn:(p,W,M)=>{const run=p.st==='stream';const ic=M?(run?['[thinking]','b']:['[thought]','i']):run?spin('ac'):['✻','ac'];
 const lab=run?' Thinking… '+p.s+'s':p.st==='hidden'?' Thought for '+p.s+'s · provider hides reasoning':p.st==='red'?' Reasoning redacted by provider':p.st==='cut'?' Thinking stopped at '+p.s+'s · stream cut':' Thought for '+p.s+'s';
 const ar=p.st==='hidden'||p.st==='red'?'':p.open?' ▾':' ▸';
 let l=[ic,[lab,'it d'],[ar,'d']];if(p.sel)l=sel(lr(l,[['ctrl+o','d2']],W));
 const out=[l];if(p.open){const t='Handler returns 500 on any throw. Stripe retries hourly, so a blip loses minutes. Retry locally: 5 attempts, base 200 ms, full jitter; keep 500 as the last resort.';wrap(t,W-4).slice(0,run?3:4).forEach((w,i,a)=>out.push([['  │ ','dd'],[w,'it d'],...(run&&i===a.length-1?[[' ','cur']]:[])]))}
 if(p.st==='cut')out.push([sp(2),['network dropped; the turn will retry · r retry now','d']]);
 return out},
st:[['default',{},'ctrl+o expand|click expand'],
['focused',{sel:1},'enter toggle|ctrl+o toggle'],
['loading',{st:'stream',s:4},'ctrl+o expand|esc stop','Seconds tick in place; the line width only grows by one digit.'],
['expanded',{st:'stream',s:4,open:1},'ctrl+o collapse|esc stop'],
['done open',{open:1},'ctrl+o collapse'],
['empty',{st:'hidden'},'—','Provider returns no reasoning text: no arrow, nothing to expand.'],
['error',{st:'cut',s:3,open:1},'r retry|ctrl+o collapse'],
['disabled',{st:'red'},'—']]});

/* 6 Dock */
def({id:'dock',list:1,no:'6',name:'Dock',grp:G,
desc:'Sits above the input while a flow is asking. A rule carries title and step; under it the question, form or list. Once answered it collapses to one ✓ line in the thread. Pinned panels (todos, agents, processes) share this slot when no flow is asking.',
vs:'Codex and Gemini CLI open modal dialogs that hide the transcript. The dock keeps the thread visible and scrollable above it, and its answer becomes a permanent line in the history.',
node:['dock',{title:'string',step:'{ n, of }?',body:'Node (question | form | list)',state:'"asking" | "busy" | "error" | "locked" | "answered"',summary:'string (collapsed line)'}],
base:{v:'ask'},
fn:(p,W,M)=>{const hd=rule(W,[['Set up Gemini','b']],[[p.step||'2/3','d']],p.v==='err'?'er':'ac');
 const items=[['gemini-2.5-pro','1M ctx · $1.25 / $10'],['gemini-2.5-flash','1M ctx · $0.30 / $2.50'],['gemini-2.0-flash','1M ctx · $0.10 / $0.40']];
 const q=t=>[sp(2),[t,'i']];
 const lst=s=>items.map(([a,b],i)=>{const on=i===s;const l=[[on?'❯ ':'  ',on?'ac':''],[ps(a,W<60?17:20),on?'b':'i'],[W<60?b.split(' · ')[1]:b,'d']];return on?sel([sp(2),...l]):[sp(2),...l]});
 if(p.v==='done')return[[g(M,'✓','done','ok'),[' Set up Gemini','i'],[' · key saved · 2 models','d']]];
 if(p.v==='busy')return[hd,q('Checking the key with Google…'),[sp(2),spin('lv'),[' GET /v1beta/models','d']]];
 if(p.v==='empty')return[hd,q('No models are available for this key.'),...para([sp(2)],'Enable the Generative Language API in your Google Cloud project, then press r to check again.',W,'d')];
 if(p.v==='err')return[hd,q('Paste your Gemini API key'),...para([sp(2),g(M,'✗','error','er'),sp(1)],'Google rejected the key (401). Copy a new one from aistudio.google.com/apikey and paste it below.',W,'er')];
 if(p.v==='lock')return[rule(W,[['Set up Gemini','d']],[['3/3','d']],'dd'),[sp(2),['Pick a default model','dd']],[sp(2),['finish step 2 (API key) first','d']]];
 return[hd,q('Which models should Orrery use?'),...lst(p.v==='focus'?1:0)]},
st:[['default',{},'↑↓ move|enter choose|esc cancel setup'],
['focused',{v:'focus'},'↑↓ move|space toggle|enter choose|tab next'],
['loading',{v:'busy'},'esc cancel setup'],
['empty',{v:'empty'},'r check again|esc cancel'],
['error',{v:'err',step:'1/3'},'ctrl+v paste|enter retry|esc cancel'],
['disabled',{v:'lock'},'shift+tab previous step'],
['answered',{v:'done'},'—','Collapsed into the thread as one line. The dock slot closes in the same frame the line appears.']]});

/* 7 Consent bar */
def({id:'consent',list:1,no:'7',name:'Consent bar',grp:G,
desc:'Host-minted permission prompt above the input. The host, not the model, writes its text. y allow · a always (scoped to the command prefix) · n deny · esc deny and stop.',
vs:'Claude Code uses a numbered vertical list. Orrery uses single-letter keys on one row at 80 cols (a list at 40), and "always" names its exact scope ("npm test" in this project) before you press it.',
node:['consent',{tool:'string',summary:'string',detail:'string',cwd:'string',scope:'string (what "always" covers)',allowed:'("once" | "always" | "deny")[]',queued:'number',state:'"asking" | "resolving" | "blocked"'}],
base:{v:'ask',sel:0},
fn:(p,W,M)=>{const c=p.v==='block'?'er':'at',wide=W>=64;
 const t=M?[['[permission]','b'],[' Allow Bash?','b']]:[['Allow Bash?','b '+c]];
 const r=p.q?[['+'+p.q+' queued','d']]:wide?[['esc deny & stop','d']]:null;
 const cmd=[[p.v==='block'?'rm -rf dist/ node_modules/':'npm test -- webhooks','i']];
 const why=[[p.v==='block'?'blocked by .orrery/policy.toml:4 (deny "rm -rf")':'runs the webhook suite · ~/northwind/payments','d']];
 const ch=[['y','allow once'],['a','always "npm test"'],['n','deny'],['e','explain']];
 const off=p.v==='noallow';
 const item=(k,l,i)=>{const on=i===p.sel,dis=off&&i<2;const s=[[k,dis?'dd':'b'],[' '+l,dis?'dd':'i']];return on&&!dis?sel([['❯ ','ac'],...s]):[sp(2),...s]};
 let body=[cmd,why,[]];
 if(p.v==='busy')body=[cmd,[spin('lv'),[' allowed once · starting','d']]];
 else if(p.v==='block')body=[cmd,why,[],[['Edit the policy, or tell Orrery another way. esc dismisses.','d']]];
 else if(wide){const l=[];ch.forEach((x,i)=>{if(i)l.push(sp(2));l.push(...item(x[0],x[1],i))});body.push(l)}
 else ch.forEach((x,i)=>body.push(item(x[0],x[1],i)));
 if(off)body.push([['allow is disabled by org policy · n or esc','d']]);
 return box(body,W,{t,r,c:M&&p.v!=='block'?'i':c,k:M?'h':'r'})},
st:[['default',{},'y allow once|a always|n deny|e explain|esc deny & stop'],
['focused',{sel:1},'←→ move|enter choose|esc deny & stop'],
['loading',{v:'busy'},'esc stop','One frame between answer and tool start; the bar shrinks to 2 rows, then closes.'],
['empty',null,'','Never empty: the host only mints a bar with a real request.'],
['error',{v:'block'},'esc dismiss'],
['disabled',{v:'noallow',sel:2},'n deny|esc deny & stop'],
['queued',{q:2},'y allow|n deny|esc deny all & stop','Parallel tool calls queue; the count sits on the border and the next request replaces this one in place.']]});

/* 8 Input */
def({id:'input',list:1,no:'8',name:'Input',grp:G,
desc:'Rounded box with a "label ›" prefix, placeholder, visible caret and a hint line under it. Modes: prompt, secret, answer, disabled. Multi-line grows to 6 rows then scrolls inside; ↑↓ history on the first/last row; bracketed paste collapses large pastes to a chip.',
vs:'Codex and Claude Code keep one prompt glyph. Orrery puts the flow\'s label in the prefix ("Gemini API key ›") so the answer mode is visible without reading the dock. Focus is carried by the border (accent / heavy in mono), not only the caret.',
node:['input',{mode:'"prompt" | "secret" | "answer" | "disabled"',label:'string?',value:'string',placeholder:'string',hint:'string (key hints)',error:'string?',maxRows:'number (default 6)',chips:'Chip[]?',vim:'"normal" | "insert" | null'}],
base:{focus:1,ph:'Ask anything · / commands · @ files · ! shell',hint:'enter send|shift+enter newline|↑ history'},
fn:(p,W,M)=>{const f=p.focus&&!p.dis;const c=p.err?'er':f?(M?'i':'ac'):'dd';
 const pre=[[p.label?p.label+' ›':'›',p.dis?'dd':f?(p.label?'b ac':'ac'):'d'],sp(1)];const iw=W-4-len(pre);const cur=f?[[' ','cur']]:[];let body;
 if(p.dis)body=[[...pre,[p.ph,'dd']]];
 else if(p.lines)body=p.lines.map((t,i)=>[...(i?[sp(len(pre))]:pre),[t,'i'],...(i===p.lines.length-1?cur:[])]);
 else if(p.text!=null){const t=p.secret?'•'.repeat(Math.max(0,p.text.length-4))+p.text.slice(-4):p.text;body=[[...pre,[trL(t,iw-1),'i'],...cur]]}
 else body=[[...pre,...cur,[p.ph,'d']]];
 if(p.chip)body.unshift([[' '+p.chip+' ','chip'],sp(1),['ctrl+o view','d']]);
 const bl=p.vim?[[p.vim,p.vim==='NORMAL'?'b ac':'d']]:null;
 const out=box(body,W,{k:f&&M?'h':'r',c,t:bl,r:p.lines?[[p.lines.length+' lines','d']]:null});
 if(p.err)para([sp(2),g(M,'✗','error','er'),sp(1)],p.err,W,'er').forEach(l=>out.push(l));else out.push(keys(p.hint,W,2));return out},
st:[['default',{focus:0},'tab focus input|pgup scroll thread','Focus is in the thread; the caret is hidden and the border drops to hairline.'],
['focused',{text:'add retries to the stripe webhook'},'enter send|shift+enter newline|↑ history|ctrl+r search'],
['loading',{ph:'Turn running · enter queues, ctrl+enter steers',hint:'enter queue|ctrl+enter steer|esc stop'},'enter queue|ctrl+enter steer|esc stop'],
['empty',{},'/ commands|@ files|! shell|? keys'],
['error',{text:'[pasted 2.1 MB]',err:'Paste is 2.1 MB, over the 1 MB limit. Save it to a file and @mention it.'},'ctrl+z undo paste|esc clear'],
['disabled',{dis:1,ph:'answer the consent bar above to continue'},'y|n|esc'],
['secret',{label:'Gemini API key',secret:1,text:'AIzaSyD8x2kPq7mN0vR4tW9cfa3f9a',hint:'enter save|ctrl+v paste|esc cancel'},'enter save|esc cancel','Dots, last four visible. Never echoed to history or the thread.'],
['answer',{label:'Project ID',text:'northwind-prod',hint:'enter answer|esc skip'},'enter answer|esc skip'],
['multi-line',{lines:['refactor withRetry so that:','- the base delay is configurable','- it logs each attempt']},'enter send|shift+enter newline|ctrl+g editor'],
['paste',{chip:'[pasted 214 lines]',text:'why does this fail?',hint:'enter send|backspace drop paste'},'ctrl+o view paste|backspace drop','Bracketed paste over 20 lines collapses to a chip; the text is sent in full.']]});

/* 9 Slash completion */
const CMDS=[['/help','','keys and commands'],['/model','[name]','switch model'],['/new','','start a fresh session'],['/providers','[name]','sign in to a provider'],['/mcp','[server]','manage MCP servers'],['/skills','','list and toggle skills'],['/turns','','list turns · rewind'],['/quit','','exit Orrery']];
def({id:'slash',list:1,no:'9',name:'Slash-command completion',grp:G,
desc:'Popup directly above the input (below it if the input is at the top). Name, usage, one-line description; typed characters highlighted. ! switches the input to a shell line.',
vs:'Close to Claude Code. At 40 cols Orrery drops descriptions into a single line under the selected row instead of truncating every row, and commands that are unavailable mid-turn stay listed (dim, with when) so the list does not change shape.',
node:['completion',{kind:'"slash" | "mention" | "shell"',query:'string',items:'{ name, usage?, desc, disabled?, when? }[]',selected:'number',state:'"ready" | "loading" | "error"'}],
base:{q:'/',s:0},
fn:(p,W,M)=>{const wide=W>=60,iw=W-4;let it=CMDS.filter(c=>c[0].startsWith(p.q));const rows=[];
 const nm=(n)=>{const k=p.q.length;return[[n.slice(0,k),M?'b u':'b ac'],[n.slice(k),'i']]};
 if(p.v==='empty'){rows.push([g(M,'✗','none','d'),[' no command '+p.q,'d']],[['tab clears · ! runs a shell command','d']])}
 else if(p.v==='shell'){rows.push([['!','b ac'],[' npm test','i']],[['runs in your shell · output goes to the thread','d']])}
 else{if(p.v==='load')it=[['/skills','','list and toggle skills']];
  it.slice(0,6).forEach((c,i)=>{const on=i===p.s,dis=p.v==='dis'&&(c[0]==='/new'||c[0]==='/model');let l=[[on?'❯ ':'  ',on?'ac':''],...(dis?[[c[0],'dd']]:nm(c[0])),...(wide?[[ps(c[1]?' '+c[1]:'',22-c[0].length),'d']]:[sp(12-c[0].length)])];
   if(wide)l.push([dis?'after this turn':c[2],dis?'dd':'d']);else if(dis)l.push(['after turn','dd']);rows.push(on?sel(l):l)});
  if(!wide&&p.v!=='load'){const c=it[p.s];if(c)rows.push([['  '+(c[1]?c[1]+' · ':'')+c[2],'d']])}
  if(p.v==='load')rows.push([spin('d'),[' loading extension commands…','d']]);
  if(p.v==='err')rows.push(...para([g(M,'✗','error','er'),sp(1)],'2 extension commands failed to load (linear). /skills shows why.',iw,'er'))}
 return[...box(rows,W,{t:[['commands','d']],b:[['tab complete','d']]}),...TUI.box([[['› ','ac'],[p.q,'i'],[' ','cur']]],W,{c:M?'i':'ac',k:M?'h':'r'})]},
st:[['default',{},'↑↓ move|tab complete|enter run|esc close'],
['focused',{q:'/m',s:0},'↑↓ move|tab complete|enter run'],
['loading',{q:'/sk',v:'load'},'esc close','Built-in commands show at once; extension commands join the list as they load.'],
['empty',{q:'/foo',v:'empty'},'tab clear|esc close'],
['error',{q:'/',v:'err'},'/skills inspect|esc close'],
['disabled',{q:'/',v:'dis',s:0},'↑↓ move|enter run'],
['shell',{q:'!',v:'shell'},'enter run in shell|esc back to prompt']]});

/* 10 Queued messages */
def({id:'queue',list:1,no:'10',name:'Queued messages',grp:G,
desc:'Messages typed while a turn runs, shown as "⎿ queued: …" under the thread. They send in order when the turn ends. Steering (L2·16) is separate and interrupts at the next tool boundary.',
vs:'Claude Code shows queued text only inside the input. Orrery lists each one where the reply will land, so you can edit or drop one before it sends.',
node:['queue',{items:'{ id, text, state: "queued" | "sending" | "held" | "dropped" }[]',selected:'number?'}],
base:{v:'q'},
fn:(p,W,M)=>{const a='also update CHANGELOG.md',b='then open a draft PR';const q=(t,lab='queued',c='d')=>fit([['⎿ ','dd'],[lab+': ',c],[t,'i']],W);
 if(p.v==='sel')return[q(a),sel(lr(q(b),[['e edit · x drop','d2']],W)),[]];
 if(p.v==='send')return[fit([['⎿ ','dd'],spin('lv'),[' sending: ','d'],[a,'i']],W),q(b)];
 if(p.v==='err')return[fit([['⎿ ','dd'],g(M,'✗','dropped','er'),[' dropped: ','er'],[a,'i']],W),...para([sp(2)],'The turn ended with an error. ↑ puts it back in the input.',W,'d')];
 if(p.v==='held')return[q(a,'held','at'),q(b,'held','at'),fit([sp(2),['sends after you answer the consent bar','d']],W)];
 return[q(a),q(b)]},
st:[['default',{},'↑ select queued|ctrl+x clear queue'],
['focused',{v:'sel'},'e edit|x drop|↑↓ move|esc back'],
['loading',{v:'send'},'esc stop'],
['empty',null,'','Renders zero rows. Nothing is reserved; the region only exists while something is queued.'],
['error',{v:'err'},'↑ restore to input'],
['disabled',{v:'held'},'y|n answer consent']]});

/* 11 Footer */
const MODE={default:['default','d','default'],accept:['⏵⏵ accept edits','ac','accept-edits'],plan:['⏸ plan','ch','plan'],bypass:['⚠ bypass','er','bypass']};
const foot=(p,W,M)=>{const md=MODE[p.mode||'default'];const badge=M?['['+md[2]+']','b']:[md[0],md[1]];
 const right=[[p.tok==null?'— tok · $ —':p.tok+' · '+p.cost,'d'],sp(2),...(p.modelErr?[g(M,'✗','offline','er'),[' '+p.model,'er']]:[[p.model||'no model',p.model?'d2':'at']])];
 const extra=p.ctx!=null?(()=>{const f=Math.round(p.ctx/10);const c=p.ctx>=80?'at':'ac';return M?[['ctx ['+'#'.repeat(f)+'.'.repeat(10-f)+'] '+p.ctx+'%','d']]:[['ctx ','d'],['━'.repeat(f),c],['━'.repeat(10-f),'dd'],[' '+p.ctx+'%',p.ctx>=80?'at':'d']]})():[];
 if(p.arm)return W>=64?[lr([['press ctrl+c again to quit','at']],right,W,true)]:[[['press ctrl+c again to quit','at']],lr([],right,W,true)];
 if(W>=64){const left=[badge,sp(2)];const rr=[...(extra.length?[...extra,sp(2)]:[]),...right];const hk=keys(p.hints,W-len(left)-len(rr)-2);return[lr([...left,...hk],rr,W,true)]}
 return[fit([badge,sp(2),...keys(p.hints,W-len([badge])-2)],W),lr(extra.length?extra:[[p.tok==null?'— tok':p.tok,'d']],[[p.model||'no model',p.model?'d2':'at']],W,true)]};
TUI.foot=foot;
def({id:'footer',list:1,no:'11',name:'Footer',grp:G,
desc:'Permission mode on the left, contextual key hints in the middle (ctrl+c changes meaning mid-turn, ctrl+o appears only when reasoning exists), tokens and cost ("—" when unknown), model on the right. One row at ≥64 cols, two fixed rows below.',
vs:'Codex and Claude Code show hints OR status. Orrery keeps both on one row and drops hints first, never the model or cost. At 40 cols the footer is always two rows, so a hint change never pushes the input up.',
node:['footer',{mode:'"default" | "accept" | "plan" | "bypass"',hints:'KeyHint[] (from focused element)',tokens:'number | null',cost:'number | null',model:'string | null',slots:'StatusSlot[]? (L2·34)'}],
base:{mode:'accept',hints:'? keys|/ commands|shift+tab mode',tok:'41.2k',cost:'$0.46',model:'claude-opus-4.1'},
fn:foot,
st:[['default',{},'? keys|/ commands|shift+tab mode'],
['focused',null,'','Not focusable. Its hints always describe whatever element holds focus.'],
['loading',{hints:'esc stop|ctrl+c interrupt|ctrl+o thinking'},'esc stop|ctrl+c interrupt|ctrl+o thinking','Mid-turn: ctrl+c interrupts instead of clearing; ctrl+o appears because reasoning exists.'],
['empty',{tok:null,model:null,mode:'default',hints:'/providers sign in|? keys'},'/providers sign in'],
['error',{modelErr:1,hints:'r retry|/model switch'},'r retry|/model switch'],
['disabled',{hints:'esc close palette|↑↓ move'},'esc close overlay','An overlay has focus: the footer shows its keys; status slots stay put.'],
['ctrl+c armed',{arm:1},'ctrl+c quit|any key cancel','First ctrl+c on an empty input arms quit for 2 s.']]});
})();
