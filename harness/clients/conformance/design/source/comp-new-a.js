(()=>{
const {len,sp,fit,pad,lr,center,tr,trL,ps,pr,wrap,box,rule,g,mark,spin,sel,dim,cls,keys,para,user,prose,tool,res,outcome,table,def}=TUI;
const GI='Input & navigation',GA='Agent work & control';
const hl=(s,q,M)=>{const i=s.toLowerCase().indexOf(q);if(!q||i<0)return[[s,'i']];return[[s.slice(0,i),'i'],[s.slice(i,i+q.length),M?'b u':'b ac'],[s.slice(i+q.length),'i']]};
const inp=(segs,W,M)=>box([segs],W,{c:M?'i':'ac',k:M?'h':'r'});
const chip=(t,M)=>M?['['+t+']','i']:[' '+t+' ','chip'];
/* L2·1 @-mention */
def({id:'mention',list:2,no:'1',name:'@-mention file picker',grp:GI,
desc:'Typing @ opens fuzzy file and symbol search over the workspace index. Picks become chips in the input: a tinted cell in colour, [brackets] in mono, identical width.',
vs:'Claude Code inserts the path as plain text. Orrery uses an atomic chip (backspace removes it whole) and mixes symbols (ƒ) with files, like OpenCode.',
node:['mention',{query:'string',items:'{ kind: "file" | "dir" | "symbol", path, line?, score }[]',selected:'number',chips:'{ path, kind }[]',state:'"ready" | "indexing" | "error"'}],
base:{q:'stri',s:0},
fn:(p,W,M)=>{const it=[['src/webhooks/stripe.ts','file'],['src/lib/stripe-client.ts','file'],['stripeSignature','ƒ retry.ts:4']];const rows=[];
 if(p.v==='chip')return inp([chip('@stripe.ts',M),sp(1),['why does this 500?','i'],[' ','cur']],W,M).concat([keys('backspace remove chip|← select chip',W,2)]);
 if(p.v==='empty')rows.push([['no file matches @'+p.q,'d']],[['esc closes · @@ types a literal @','d']]);
 else if(p.v==='err')rows.push(...para([g(M,'✗','error','er'),sp(1)],'File index failed: .gitignore unreadable. Fix permissions, then ctrl+r to reindex.',W-4,'er'));
 else if(p.v==='dis')rows.push([['@/etc/hosts','dd']],[['outside the workspace · /trust add a folder','d']]);
 else{it.forEach(([a,b],i)=>{const on=i===p.s;const l=[[on?'❯ ':'  ',on?'ac':''],...hl(a,p.q,M)];const L=lr(l,[[b,'d']],W-4,true);rows.push(on?sel(L):L)});if(p.v==='load')rows.push([spin('d'),[' indexing 2,341 files…','d']])}
 return[...box(rows,W,{t:[['@ files','d']]}),...inp([['› ','ac'],['explain @'+p.q,'i'],[' ','cur']],W,M)]},
st:[['default',{},'↑↓ move|tab insert|enter insert|esc close'],['focused',{v:'chip'},'backspace remove|← → move over chips'],['loading',{v:'load'},'↑↓ move|tab insert','Results from the partial index show at once; rows append, none reorder above the cursor.'],['empty',{v:'empty',q:'stripx'},'esc close'],['error',{v:'err'},'ctrl+r reindex|esc close'],['disabled',{v:'dis'},'esc close']]});

/* L2·2 attachments */
def({id:'attach',list:2,no:'2',name:'Attachment chips',grp:GI,
desc:'Pasted images and files sit as chips on the first row inside the input, with kind, size and a remove key. Chips wrap to a second row before they truncate.',
vs:'Claude Code shows "[Image #1]" inline in the text. Orrery keeps attachments on their own row so editing the text never moves them.',
node:['attachments',{items:'{ id, kind: "image" | "file", name, bytes, state: "ready" | "uploading" | "rejected", progress?, reason? }[]',selected:'id?'}],
base:{},
fn:(p,W,M)=>{const a=chip('image #1 · 240 KB',M),b=chip('build.log · 12 KB',M);let r1=[a,sp(1),b];
 if(p.v==='sel')r1=[a,sp(1),M?['[build.log · 12 KB]','inv']:[' build.log · 12 KB ','chip sel2']];
 if(p.v==='load')r1=[a,sp(1),chip('image #2 · 40%',M)];
 if(p.v==='err')r1=[a,sp(1),M?['[image #3 too big]','b']:[' image #3 too big ','chip er']];
 if(p.v==='dis')r1=[M?['[image #1 · no vision]','d']:[' image #1 · no vision ','chip dd']];
 const out=box([r1,[['› ','ac'],['what is wrong in this screenshot?','i'],[' ','cur']]],W,{c:M?'i':'ac',k:M?'h':'r'});
 const msg={sel:null,err:'image #3 is 24 MB; the limit is 20 MB. del removes it.',dis:'claude-haiku-4.5 cannot read images. /model to switch, or del to drop.'}[p.v];
 if(msg)out.push(...para([sp(2),g(M,p.v==='err'?'✗':'▲',p.v==='err'?'error':'warn',p.v==='err'?'er':'at'),sp(1)],msg,W,p.v==='err'?'er':'at'));else out.push(keys(p.v==='sel'?'del remove|←→ move|esc text':'↑ select chips|ctrl+v paste image',W,2));return out},
st:[['default',{},'↑ select chips|ctrl+v paste'],['focused',{v:'sel'},'del remove|←→ move|esc back to text'],['loading',{v:'load'},'del cancel upload'],['empty',null,'','No attachments: the chip row is absent and the input is one row shorter. It appears on the first paste, once.'],['error',{v:'err'},'del remove'],['disabled',{v:'dis'},'/model switch|del remove']]});

/* L2·3 command palette */
def({id:'palette',list:2,no:'3',name:'Command palette',grp:GI,
desc:'ctrl+k overlay over the thread: every command, setting and recent session in one fuzzy list, grouped. Settings show their current value and change in place.',
vs:'OpenCode and editors have palettes; agent CLIs mostly do not. Orrery\'s palette is the slash list plus settings plus sessions, so / stays the fast path and ctrl+k the discoverable one.',
node:['palette',{query:'string',groups:'{ label, items: { id, label, detail?, value?, disabled? }[] }[]',selected:'id',state:'"ready" | "loading" | "error"'}],
base:{q:''},
fn:(p,W,M)=>{const q=p.q;const rows=[[['› ','ac'],[q||'','i'],[' ','cur'],...(q?[]:[['search commands, settings, sessions','d']])],[]];
 const it=(t,d,on,dis)=>{const l=lr([[on?'❯ ':'  ',on?'ac':''],...(dis?[[t,'dd']]:hl(t,q,M))],[[d,dis?'dd':'d']],W-4,true);return on?sel(l):l};
 if(p.v==='empty')rows.push([['nothing matches "'+q+'"','d']],[['try a command name, a setting key or a session title','d']]);
 else if(p.v==='err')rows.push([['commands','d']],it('/model','switch model',1),[['sessions','d']],...para([g(M,'✗','error','er'),sp(1)],'Session index is locked by another orrery. Close it, then r.',W-4,'er'));
 else{rows.push([['commands','d']],it('/model','switch model',!p.s),it('/mcp','MCP servers',0,p.v==='dis'),[['settings','d']],it('model.effort','medium',p.s===1),[['sessions','d']]);
  if(p.v==='load')rows.push([spin('d'),[' loading sessions…','d']]);else rows.push(it('add retries to stripe webhook','2h',0))}
 return box(rows,W,{t:[['ctrl+k','d']],r:[['esc','d']],c:M?'i':'ac',k:M?'h':'r'})},
st:[['default',{},'type filter|↑↓ move|enter run|esc close'],['focused',{q:'mo',s:1},'enter cycle value|←→ change|esc close'],['loading',{q:''},'↑↓ move|enter run'],['empty',{q:'zzz',v:'empty'},'backspace edit|esc close'],['error',{q:'',v:'err'},'r retry|esc close'],['disabled',{q:'',v:'dis'},'↑↓ skips disabled']]});

/* L2·4 search */
def({id:'search',list:2,no:'4',name:'History & transcript search',grp:GI,
desc:'ctrl+r searches prompt history inside the input (label "history ›"). / in the thread opens a search row in place of the input; matches highlight in the thread, n/N step, the count is fixed-width.',
vs:'Claude Code has ctrl+r but no transcript search (you use the terminal\'s). Orrery needs its own because it owns the screen; highlights use reverse video in mono.',
node:['search',{scope:'"history" | "transcript"',query:'string',regex:'boolean',matches:'number',index:'number',state:'"ready" | "searching" | "error"'}],
base:{},
fn:(p,W,M)=>{const H=M?'inv':'hl';
 if(p.v==='hist'||p.v==='empty2'){const out=box([[['history › ','b ac'],['add ','i'],['retr',H],['ies to the stripe webhook','i'],[' ','cur']]],W,{c:M?'i':'ac',k:M?'h':'r',r:[['3 of 12','d']]});out.push(keys('ctrl+r older|enter use|esc cancel',W,2));return out}
 const th=[[['● ','i'],['wrap dispatch in a ','i'],['retry','hl2'],[' with backoff','i']],[['  ⎿ ','dd'],['added withRetry()','d']],[['● ','i'],['the ','i'],['retry','hl'],[' loop makes 6 calls','i']]].map(l=>fit(l,W));
 const bar=(q,right,c='ac')=>fit(lr([['/ ','b '+c],[q,'i'],[' ','cur']],right,W,true),W);
 if(p.v==='load')return[...th.map(dim),bar('retry',[spin('d'),[' searching 2,400 turns','d']])];
 if(p.v==='empty')return[...th.map(dim),bar('retires',[['no matches','d']]),[['  esc closes · ctrl+e toggles regex','d']]];
 if(p.v==='err')return[bar('retry(',[g(M,'✗','regex','er')],'er'),...para([sp(2)],'Unclosed ( at 6. Escape it as \\( or press ctrl+e to search as plain text.',W,'er')];
 return[...th,bar('retry',[['2/12','d2'],['  n next · N prev','d']])]},
st:[['default',{v:'hist'},'ctrl+r older|enter use|esc cancel'],['focused',{},'n next|N prev|enter jump|esc close'],['loading',{v:'load'},'esc cancel'],['empty',{v:'empty'},'ctrl+e regex|esc close'],['error',{v:'err'},'ctrl+e plain text|esc close'],['disabled',null,'','Never disabled: search works during turns; matches in streaming blocks update as text arrives.']]});

/* L2·5 help */
const HK=[['enter','send'],['shift+enter','newline'],['↑ / ↓','history'],['ctrl+r','search history'],['/','commands'],['@','files'],['!','shell'],['esc','stop turn'],['esc esc','rewind'],['shift+tab','mode'],['ctrl+o','reasoning'],['ctrl+k','palette'],['pgup/pgdn','scroll'],['ctrl+c','interrupt · quit']];
def({id:'help',list:2,no:'5',name:'Help & key sheet',grp:GI,
desc:'? on an empty input opens every key, in two columns at ≥64 cols and one below. Typing filters. Keys the current state disables are listed dim with the reason.',
vs:'Codex and Claude Code print /help as text into the transcript. Orrery opens an overlay so the list can filter and does not pollute history.',
node:['help',{groups:'{ label, keys: { key, action, enabledWhen? }[] }[]',filter:'string'}],
base:{},
fn:(p,W,M)=>{let ks=HK;if(p.v==='sel')ks=HK.filter(k=>k[1].includes('s'));const two=W>=64,cw=two?(W-6)/2|0:W-4;const cell=([k,a],dis)=>[[ps(k,12),dis?'dd':'b'],[ps(a,cw-12),dis?'dd':'d']];
 const rows=[];if(p.v==='sel')rows.push([['filter › ','ac'],['s','i'],[' ','cur']],[]);
 if(p.v==='empty')rows.push([['filter › ','ac'],['zz','i']],[],[['no key matches · backspace to edit','d']]);
 else if(two){const h=Math.ceil(ks.length/2);for(let i=0;i<h;i++)rows.push([...cell(ks[i],p.v==='dis'&&i===8),sp(2),...(ks[i+h]?cell(ks[i+h]):[])])}else ks.slice(0,10).forEach((k,i)=>rows.push(cell(k,p.v==='dis'&&i===8)));
 if(p.v==='dis')rows.push([],[['esc esc is off: no checkpoints in this session','d']]);
 return box(rows,W,{t:[['keys','b']],r:[['? or esc','d']],c:M?'i':'ac',k:M?'h':'r'})},
st:[['default',{},'type filter|esc close'],['focused',{v:'sel'},'backspace edit|esc close'],['loading',null,'','Static content; nothing loads.'],['empty',{v:'empty'},'backspace edit'],['error',null,'','Has no failure mode.'],['disabled',{v:'dis'},'esc close']]});

/* L2·6 vim */
def({id:'vim',list:2,no:'6',name:'Vim-mode indicator',grp:GI,
desc:'When vim mode is on, the input\'s bottom-left border carries NORMAL or INSERT. NORMAL is bold accent; INSERT is dim. Words, so it survives mono.',
vs:'Claude Code shows "-- INSERT --" in the footer. On the border it sits next to the caret it describes and costs no row.',
node:['input.vim',{mode:'"normal" | "insert" | "visual" | null',pending:'string? (e.g. "d")'}],
base:{},
fn:(p,W,M)=>{const m=p.m||'INSERT';const t='add retries to the stripe handler';return TUI.r('input',{text:t,vim:m,hint:p.hint||(m==='NORMAL'?'i insert|dw delete word|: command':'esc normal|enter send'),err:p.err,focus:1,secret:p.secret},W,M)},
st:[['default',{},'esc normal|enter send'],['focused',{m:'NORMAL'},'i insert|a append|dw delete word|u undo'],['loading',null,'','Mode changes are synchronous.'],['empty',null,'','Vim mode off: no label on the border.'],['error',{m:'NORMAL',err:':wq is not a command here. esc, then enter to send; ctrl+c to quit.'},'esc clear'],['disabled',{m:'INSERT',hint:'vim keys are off in secret fields|enter save'},'enter save','Secret and answer fields force INSERT and ignore vim motions.']]});

/* L2·7 message actions */
def({id:'actions',list:2,no:'7',name:'Message actions',grp:GI,
desc:'With a message selected (↑ from an empty input, or click), an action row appears under it: copy, retry, edit & resend, fork from here. The row is inserted below the message, never above, so the selection does not move.',
vs:'Claude Code offers edit via esc esc only; Codex has none in the TUI. Orrery puts all four on one row with single-letter keys.',
node:['message.actions',{target:'turnId',actions:'{ key, label, disabled?, reason? }[]',state:'"ready" | "busy" | "error"'}],
base:{},
fn:(p,W,M)=>{const msg=[sel(fit([['● ','i'],['withRetry() makes 5 attempts with full jitter.','i']],W))];
 const A=[['c','copy'],['r','retry'],['e','edit & resend'],['f','fork']];const row=[sp(2)];A.forEach(([k,l],i)=>{if(i)row.push(sp(2));const dis=p.v==='dis'&&k==='f',on=p.v==='sel'&&k==='e';row.push(on?[k+' '+l,'btn']:[k,dis?'dd':'b'],...(on?[]:[[' '+l,dis?'dd':'d']]))});
 const out=[...msg,fit(row,W)];
 if(p.v==='load')out[1]=[sp(2),spin('d'),[' copying 42 lines…','d']];
 if(p.v==='err')out.push(...para([sp(2),g(M,'✗','error','er'),sp(1)],'Retry needs gpt-5-codex, which is no longer available. /model, then r.',W,'er'));
 if(p.v==='dis')out.push([sp(2),['fork needs a checkpoint; this turn made none','d']]);return out},
st:[['default',{},'c copy|r retry|e edit|f fork|esc'],['focused',{v:'sel'},'←→ move|enter run|esc'],['loading',{v:'load'},'—','Copy confirms with a toast (L2·30); the row returns in the same frame.'],['empty',null,'','Only shown on a selected message.'],['error',{v:'err'},'/model|esc'],['disabled',{v:'dis'},'c|r|e']]});

/* L2·8 rewind */
def({id:'rewind',list:2,no:'8',name:'Rewind / checkpoint picker',grp:GI,
desc:'esc esc on an empty input. Lists turns newest first with the files each changed. Enter restores code and chat; c restores chat only.',
vs:'Matches Claude Code\'s /rewind but shows the diffstat per turn inline, so you pick by what changed, not by prompt text.',
node:['rewind',{turns:'{ id, n, prompt, at, files: { path, add, del }[], checkpoint: boolean }[]',selected:'id',state:'"ready" | "restoring" | "error"'}],
base:{s:1},
fn:(p,W,M)=>{const T=[['4','run webhook tests','now',[]],['3','add withRetry()','4m',[['src/webhooks/retry.ts','+24'],['src/webhooks/stripe.ts','+3 −1']]],['2','read the handler','6m',[]],['1','PAY-412: stripe webhooks…','7m',[]]];const rows=[];
 if(p.v==='empty')rows.push([['no checkpoints yet · they are made before each edit','d']]);
 else T.forEach(([n,t,a,f],i)=>{const on=i===p.s,dis=p.v==='dis'&&i===2;const l=lr([[on?'❯ ':'  ',on?'ac':''],[n+'  ','d'],[t,dis?'dd':on?'b':'i']],[[dis?'no checkpoint':f.length?f.length+' files':a,'d']],W-4,true);rows.push(on?sel(l):dis?dim(l):l);if(on)f.forEach(([pth,c])=>rows.push(lr([sp(5),[g(M,'~','mod','ch')[0],M?'d':'ch'],[' '+trL(pth,W-22),'d']],[[c,'d']],W-4,true)))});
 if(p.v==='load')rows.push([],[spin('lv'),[' restoring 2 files…','d']]);
 if(p.v==='err')rows.push([],...para([g(M,'✗','error','er'),sp(1)],'retry.ts changed outside Orrery since turn 3. c restores chat only, or f forces.',W-4,'er'));
 if(!p.v)rows.push([],keys('enter code+chat|c chat only|esc',W-4));
 return box(rows,W,{t:[['rewind','b']],r:[['esc esc','d']],c:M?'i':'ac',k:M?'h':'r'})},
st:[['default',{s:1},'↑↓ move|enter restore code+chat|c chat only|esc'],['focused',{s:0},'↑↓ move|enter|c|esc'],['loading',{v:'load'},'—'],['empty',{v:'empty'},'esc close'],['error',{v:'err'},'c chat only|f force|esc'],['disabled',{v:'dis',s:1},'↑↓ skips turn 2']]});

/* L2·9 permission mode */
const MD=[['default','ask before edits','d','default'],['⏵⏵ accept edits','edits apply, commands ask','ac','accept-edits'],['⏸ plan','read-only; proposes a plan','ch','plan'],['⚠ bypass','nothing asks','er','bypass']];
def({id:'mode',list:2,no:'9',name:'Permission-mode switcher',grp:GA,
desc:'shift+tab cycles default → accept edits → plan → bypass. The badge sits at the footer\'s left edge and is always present. On change, a one-row notice names the new mode and the next one for 2 s.',
vs:'Same cycle as Claude Code. Orrery adds the transient "next:" line so you can see where the next shift+tab lands, and bypass must be enabled per session before it enters the cycle.',
node:['mode',{value:'"default" | "accept" | "plan" | "bypass"',cycle:'mode[]',locked:'boolean',reason:'string?'}],
base:{m:0},
fn:(p,W,M)=>{const[a,b,c,w]=MD[p.m];const badge=M?['['+w+']','b']:[a,'b '+c];const nx=MD[(p.m+1)%4];
 const foot=TUI.foot({mode:['default','accept','plan','bypass'][p.m],hints:p.v==='dis'?'mode locked|y|n':'shift+tab mode',tok:'41.2k',cost:'$0.46',model:'claude-opus-4.1'},W,M);
 if(p.v==='err')return[...para([g(M,'✗','error','er'),sp(1)],'Bypass is off for this org (policy.toml). Use accept edits, or ask an admin.',W,'er'),...foot];
 if(p.v==='dis')return[fit([['mode is locked while the consent bar is open','d']],W),...foot];
 if(p.v==='all')return MD.map(([x,y,cc,ww],i)=>fit([M?['['+ww+']','b']:[ps(x,17),'b '+cc],['  '+y,'d']],W));
 return[fit([['mode → ','d'],badge,['  '+b+' · next: ','d'],[M?nx[3]:nx[0],'d2']],W),...foot]},
st:[['default',{m:0},'shift+tab next mode'],['focused',{m:1},'shift+tab → plan'],['plan',{m:2},'shift+tab → bypass/default'],['bypass',{m:3},'shift+tab → default'],['all modes',{v:'all'},'—'],['loading',null,'','Mode change is instant.'],['empty',null,'','Always has a value.'],['error',{m:3,v:'err'},'shift+tab next'],['disabled',{m:1,v:'dis'},'y|n answer first']]});

/* L2·10 plan card */
def({id:'plan',list:2,no:'10',name:'Plan-mode proposal card',grp:GA,
desc:'In plan mode the agent ends with a numbered plan. The card offers approve (switches to accept edits and runs), edit (opens the plan in the input), reject (stays in plan with feedback).',
vs:'Claude Code shows the plan as prose with a 3-way question. Orrery keeps steps numbered and addressable, so "edit" can target step 2.',
node:['plan',{steps:'{ n, text, files? }[]',state:'"proposed" | "approving" | "rejected" | "stale"',selected:'"approve" | "edit" | "reject"'}],
base:{s:0},
fn:(p,W,M)=>{const S=['Read PAY-412 and src/webhooks/stripe.ts','Add withRetry() in src/webhooks/retry.ts','Wrap dispatchEvent; keep 500 on exhaustion','Run the webhook tests'];const rows=[];
 if(p.v==='empty')rows.push([['The agent found nothing to change.','i']],[['r ask again · shift+tab leave plan mode','d']]);
 else S.forEach((s,i)=>rows.push(...para([[(i+1)+'. ','d']],s,W-4,p.v==='dis'?'dd':'i')));
 rows.push([]);
 if(p.v==='load')rows.push([spin('lv'),[' approved · switching to accept edits','d']]);
 else if(p.v==='err')rows.push(...para([g(M,'▲','stale','at'),sp(1)],'stripe.ts changed since this plan was made. r replans; a approves anyway.',W-4,'at'));
 else if(p.v==='dis')rows.push([['rejected · your feedback went to the agent','d']]);
 else if(p.v!=='empty'){const B=[['a','approve'],['e','edit'],['r','reject']];const l=[];B.forEach(([k,t],i)=>{if(i)l.push(sp(3));const on=i===p.s;l.push(...(on?[['❯ ','ac'],[k+' '+t,'btn']]:[sp(2),[k,'b'],[' '+t,'i']]))});rows.push(l)}
 return box(rows,W,{t:[['Plan','b ch'],[' · '+S.length+' steps','d']],r:[['⏸ plan mode','d']],c:M?'i':'ch'})},
st:[['default',{},'a approve|e edit|r reject'],['focused',{s:1},'←→ move|enter choose'],['loading',{v:'load'},'—'],['empty',{v:'empty'},'r ask again|shift+tab mode'],['error',{v:'err'},'r replan|a approve anyway'],['disabled',{v:'dis'},'—']]});

/* L2·11 todo panel */
def({id:'todos',list:2,no:'11',name:'Pinned todo panel',grp:GA,
desc:'The agent\'s live task list pinned in the dock slot. Current item is bold with ◼. Expanded shows all items (2 per row at ≥64 cols); collapsed is one rule with the count and current item. ctrl+t toggles.',
vs:'Claude Code prints the todo list into the thread each time it changes. Pinned once, it updates in place, and the thread keeps one "Plan updated" line per change.',
node:['todos',{items:'task.items',open:'boolean',current:'id?'}],
base:{s:'ddapp',open:1},
fn:(p,W,M)=>{const TK=TUI.TK;const d=[...p.s].filter(x=>x==='d').length;const cur=TK[p.s.indexOf('a')]||'';
 const hd=(o)=>rule(W,[['Todos ','b'],[d+'/'+TK.length,'d'],...(o?[]:[['  ◼ '+cur,'i']])],[['ctrl+t','d']],p.v==='sel'?(M?'i':'ac'):'dd');
 if(p.v==='empty')return[rule(W,[['Todos ','b'],['0','d']],[['ctrl+t','d']]),[sp(1),['no tasks yet','d']]];
 if(!p.open)return[hd(0)];
 const cells=TK.map((t,i)=>TUI.taskRow(p.s[i],t,W>=64?(W-4)/2|0:W-2,M,p.s[i]==='e'?'failed':''));const rows=[hd(1)];
 if(W>=64)for(let i=0;i<cells.length;i+=2)rows.push([sp(1),...pad(cells[i],(W-4)/2|0),sp(2),...(cells[i+1]||[])]);else cells.forEach(c=>rows.push([sp(1),...c]));
 if(p.v==='load')rows.push([sp(1),spin('ac'),[' '+cur+' · 12s','d']]);
 return rows},
st:[['default',{},'ctrl+t collapse'],['focused',{v:'sel'},'↑↓ move|enter jump to turn|ctrl+t collapse'],['collapsed',{open:0},'ctrl+t expand'],['loading',{v:'load'},'ctrl+t collapse'],['empty',{v:'empty'},'—'],['error',{s:'ddep'+'p'},'ctrl+o details'],['disabled',{open:0,s:'ddddd'},'—','All done: collapses to the rule and unpins at the next prompt.']]});

/* L2·12 edit approval */
def({id:'editapprove',list:2,no:'12',name:'Edit approval',grp:GA,
desc:'In default mode, proposed edits show as a diff with accept/reject per file (header) and per hunk (✓/✗ in the hunk gutter). Unanswered hunks are ○.',
vs:'Claude Code approves whole files. Per-hunk review is borrowed from git add -p; in the TUI it is one key per hunk, not a sub-dialog.',
node:['editApproval',{files:'{ path, add, del, hunks: { id, header, lines, decision: "pending" | "accept" | "reject" }[] }[]',focus:'{ file, hunk? }'}],
base:{s:0},
fn:(p,W,M)=>{const dec=p.d||'○○';const mk=c=>M?({'○':['[ ]','d'],'✓':['[y]','b'],'✗':['[n]','b']}[c]):({'○':['○','dd'],'✓':['✓','ok'],'✗':['✗','er']}[c]);
 const fh=lr([['src/webhooks/stripe.ts','b'],['  +3 −1','d']],W>=60?[['a all · r none','d']]:[],W,true);
 const hk=(i,h,lines)=>{const on=p.s===i+1;const l=[mk(dec[i]),[' '+h,'ch']];const out=[on?sel(fit(l,W)):fit(l,W)];lines.forEach(([s,t])=>{const c=s==='+'?'addb':'delb';TUI.wrap(t,W-4).forEach((w,j)=>out.push([sp(2),[(j?'↪':s)+' ',c],[ps(w,W-4),c]]))});return out};
 if(p.v==='empty')return[fit([['src/webhooks/stripe.ts','b'],['  no changes proposed','d']],W)];
 if(p.v==='load')return[fh,fit([spin('lv'),[' applying 1 of 2 hunks…','d']],W)];
 if(p.v==='err')return[fh,...para([g(M,'✗','error','er'),sp(1)],'Hunk 2 no longer applies: the file changed on disk. r asks the agent to redo it.',W,'er')];
 const out=[p.s===0?sel(fh):fh,...hk(0,'@@ 59 dispatch',[['-','await dispatchEvent(event);'],['+','await withRetry(() => dispatchEvent(event));']]),...hk(1,'@@ 60 comment',[['+','// rethrows on exhaustion']])];
 if(p.v==='dis')return out.map(dim).concat([[['read-only file · edits are proposals only','d']]]);
 out.push(keys(p.s?'y accept hunk|n reject hunk|j next':'a accept file|r reject file|j next hunk',W));return out},
st:[['default',{},'a accept file|r reject file|j next hunk'],['focused',{s:1,d:'✓○'},'y accept hunk|n reject hunk|j/k move'],['loading',{v:'load'},'—'],['empty',{v:'empty'},'—'],['error',{v:'err'},'r redo|n skip hunk'],['disabled',{v:'dis'},'—']]});

/* L2·13 tool call card */
def({id:'toolcard',list:2,no:'13',name:'Tool call card',grp:GA,
desc:'Tool name (bold), argument summary, duration on the right, a result preview under ⎿ capped at 3 rows, "+N lines · ctrl+o" for the rest. The gutter ● carries state by colour; mono adds [running]/[ok]/[error] at the right edge.',
vs:'Close to Claude Code. Duration is right-aligned and fixed-width so parallel cards line up, and MCP tools show their server as a dim prefix (linear.get_issue).',
node:['tool',{name:'string',server:'string?',args:'string (summary)',state:'"running" | "ok" | "error" | "denied"',ms:'number',preview:'Node',full:'Node (lazy)',collapsed:'boolean'}],
base:{},
fn:(p,W,M)=>{const o={st:p.st||'ok',dur:p.dur||'2.4s',sel:p.v==='sel'};const h=tool('Bash','npm test -- webhooks',W,M,o);
 if(p.st==='run')return[...h,...res('✓ webhooks/signature.test.ts (6)',W,'d2'),[sp(4),['webhooks/stripe.test.ts','d2'],[' ','cur']]];
 if(p.v==='empty')return[...h,...res('(no output)',W)];
 if(p.st==='err')return[...h,...res('Tests 1 failed | 19 passed',W,'er'),...res('× gives up after 5 attempts',W,'er',false),[sp(4),['+31 lines · ctrl+o','d']]];
 if(p.st==='deny')return[...tool('Bash','rm -rf dist/',W,M,{st:'deny'}),...res('denied by you · the agent was told',W)];
 return[...h,...res('Tests 20 passed (20)',W,'i'),[sp(4),['+34 lines · ctrl+o','d']],...(p.v==='sel'?[keys('ctrl+o expand|c copy output|r rerun',W,4)]:[])]},
st:[['default',{},'ctrl+o expand'],['focused',{v:'sel'},'ctrl+o expand|c copy|r rerun'],['loading',{st:'run',dur:'1.2s'},'esc stop|ctrl+b background'],['empty',{v:'empty'},'—'],['error',{st:'err'},'ctrl+o full output'],['disabled',{st:'deny'},'—']]});

/* L2·14 subagents */
const AG=[['explore','run','Reading src/lib/http.ts','4.2k','12s'],['tests','run','Running vitest','1.1k','8s'],['docs','ok','done · 2 files','2.0k','31s']];
def({id:'agents',list:2,no:'14',name:'Subagents panel',grp:GA,
desc:'Pinned in the dock slot while subagents run: name, state, current step, tokens, elapsed. Enter opens an agent\'s own thread; esc returns.',
vs:'Claude Code shows subagents as nested tool calls. A panel keeps parallel agents visible together with fixed columns; their full work stays one enter away.',
node:['agents',{items:'{ id, name, state: "running" | "waiting" | "done" | "error", step, tokens, ms }[]',selected:'id?',open:'boolean'}],
base:{},
fn:(p,W,M)=>{let A=AG.map(a=>[...a]);if(p.v==='err')A[1]=['tests','err','exit 1 · 1 failed','1.3k','9s'];if(p.v==='dis')A[0]=['explore','int','stopped by you','3.0k','10s'];
 const C={run:['●','lv blink','running'],ok:['✓','ok','done'],err:['✗','er','error'],int:['■','dd','stopped']};
 const rows=[rule(W,[['Agents ','b'],[String(A.length),'d']],[['ctrl+a','d']],p.v==='sel'?(M?'i':'ac'):'dd')];
 if(p.v==='empty')return[rule(W,[['Agents ','b'],['0','d']]),[sp(1),['none running · the agent starts them with Task','d']]];
 A.forEach(([n,s,st,tk,t],i)=>{const on=p.v==='sel'&&i===0;const m=M?['['+C[s][2]+']','b']:[C[s][0],C[s][1]];const right=W>=64?[[pr(tk,5)+'  '+pr(t,4),'d']]:[[pr(t,4),'d']];let l=lr([[on?'❯ ':'  ',on?'ac':''],m,[' '+ps(n,9),on?'b':'i'],[st,s==='err'?'er':'d']],right,W,true);rows.push(on?sel(l):l)});
 if(p.v==='load')rows.push([sp(2),spin('d'),[' starting "review"…','d']]);
 if(p.v==='err')rows.push([sp(2),['enter opens tests to see the failure','d']]);
 return rows},
st:[['default',{},'ctrl+a focus panel'],['focused',{v:'sel'},'↑↓ move|enter open thread|x stop agent|esc'],['loading',{v:'load'},'ctrl+a focus'],['empty',{v:'empty'},'—'],['error',{v:'err'},'enter open|r restart agent'],['disabled',{v:'dis'},'—']]});

/* L2·15 background */
def({id:'bg',list:2,no:'15',name:'Background processes',grp:GA,
desc:'Long-running shells and servers moved off the turn with ctrl+b. Panel lists each with port, uptime and last line. Enter tails (a stream node), k kills, K kills all.',
vs:'Claude Code lists background shells in /bashes. Orrery pins them so a crashed dev server is visible without asking.',
node:['processes',{items:'{ id, cmd, pid, port?, state: "running" | "exited" | "killed", ms, last }[]',selected:'id?'}],
base:{},
fn:(p,W,M)=>{const P=[['npm run dev',':3000','14m','ready on :3000','run'],['tsc --watch','','14m','0 errors','run']];if(p.v==='err')P[0]=['npm run dev',':3000','14m','exit 1 · EADDRINUSE','err'];if(p.v==='dis')P[1]=['tsc --watch','','—','killed','int'];
 const C={run:['●','lv','running'],err:['✗','er','exited'],int:['■','dd','killed']};
 const rows=[rule(W,[['Background ','b'],[String(P.length),'d']],[['ctrl+b','d']],p.v==='sel'?(M?'i':'ac'):'dd')];
 if(p.v==='empty')return[rule(W,[['Background ','b'],['0','d']]),[sp(1),['nothing running · ctrl+b moves a running command here','d']]];
 P.forEach(([c,port,t,last,s],i)=>{const on=p.v==='sel'&&i===0;const m=M?['['+C[s][2]+']','b']:[C[s][0],C[s][1]];const l=lr([[on?'❯ ':'  ',on?'ac':''],m,[' '+ps(c,14),on?'b':'i'],[ps(port,6),'d'],[W>=64?last:'',s==='err'?'er':'d']],[[t,'d']],W,true);rows.push(on?sel(l):l)});
 if(p.v==='sel')rows.push(keys('enter tail|k kill|K kill all|r restart',W,2));
 if(p.v==='load')rows.push([sp(2),spin('d'),[' stopping tsc --watch…','d']]);
 return rows},
st:[['default',{},'ctrl+b focus'],['focused',{v:'sel'},'enter tail|k kill|K kill all|r restart'],['loading',{v:'load'},'—'],['empty',{v:'empty'},'—'],['error',{v:'err'},'r restart|enter tail'],['disabled',{v:'dis'},'—']]});

/* L2·16 steering */
def({id:'steer',list:2,no:'16',name:'Steering / interject',grp:GA,
desc:'ctrl+enter sends into the running turn; the agent sees it at the next tool boundary. It renders in the thread as "↳ steer: …" at the point it was applied. enter still queues (element 10).',
vs:'Codex and Claude Code only queue. Steering is distinct in key, glyph (↳ vs ⎿) and position: it appears inside the turn it changed.',
node:['steer',{text:'string',state:'"pending" | "applied" | "rejected"',appliedAt:'toolCallId?'}],
base:{},
fn:(p,W,M)=>{const t='use the existing sleep() helper';const run=tool('Update','src/webhooks/retry.ts',W,M,{st:'run',dur:'0.8s'});
 if(p.v==='focus')return TUI.r('input',{label:'steer',text:t,hint:'ctrl+enter steer now|enter queue instead|esc cancel'},W,M);
 if(p.v==='load')return[...run,fit([['↳ ','ac'],['steer pending: ','d'],[t,'i']],W),[sp(2),['delivers when Update finishes','d']]];
 if(p.v==='err')return[...run,fit([['⎿ ','dd'],['queued: ','d'],[t,'i']],W),...para([sp(2),g(M,'▲','warn','at'),sp(1)],'This model cannot take input mid-turn, so it was queued instead.',W,'at')];
 if(p.v==='dis')return TUI.r('input',{focus:1,hint:'enter send|ctrl+enter same as enter (no turn)',ph:'No turn running · ctrl+enter sends normally'},W,M);
 return[...tool('Update','src/webhooks/retry.ts',W,M,{dur:'0.8s'}),fit([['↳ ','ac'],['steer: ','d'],[t,'i']],W),...tool('Update','src/webhooks/retry.ts',W,M,{st:'run',dur:'0.3s'})]},
st:[['default',{},'ctrl+enter steer|enter queue'],['focused',{v:'focus'},'ctrl+enter steer|enter queue|esc'],['loading',{v:'load'},'esc cancel steer'],['empty',null,'','Only exists once sent.'],['error',{v:'err'},'↑ edit queued'],['disabled',{v:'dis'},'enter send']]});
})();
