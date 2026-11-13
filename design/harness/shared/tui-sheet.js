/* The TUI design sheet's renderer (harness/clients/conformance/design/source), unchanged: tui.js, comp-*.js, screens.js. The harness prototype draws with it, so every row matches the design cell for cell. */
/* ---- tui.js ---- */
/* Orrery TUI cell renderer. A line is an array of segments:
   [text, cls] · {px:state, pixel?} (2-cell mark: vector, or ▀ pixel art when pixel is set) · {spin:cls} (1-cell spinner) · {html,w}.
   A block line {blk:{w,h,html}, lines:[...]} places a fixed-width block beside lines.
   Every component returns lines that fit W columns exactly; fit() is the safety net. */
(()=>{
const T={};
const cl=s=>Array.isArray(s)?[...s[0]].length:(s.px?2:(s.w!=null?s.w:1));
const len=l=>{let n=0;for(const s of l)n+=cl(s);return n};
const sp=n=>[' '.repeat(Math.max(0,n)),''];
let SOFT=0;
const hfit=(l,W)=>{if(len(l)<=W)return l;const o=[];let n=0;for(const s of l){const k=cl(s);if(n+k<=W-1){o.push(s);n+=k;continue}if(Array.isArray(s)){const r=W-1-n;if(r>0)o.push([[...s[0]].slice(0,r).join(''),s[1]])}o.push(['…',Array.isArray(s)?s[1]:'d']);break}return o};
const fit=(l,W)=>SOFT?l:hfit(l,W);
const pad=(l,W)=>{const n=len(l);return n<W?[...l,sp(W-n)]:fit(l,W)};
const lr=(a,b,W,keep)=>{const n=len(a),m=len(b);if(n+m+1<=W)return[...a,sp(W-n-m),...b];if(keep&&m+4<W){const fa=hfit(a,W-m-1);return[...fa,sp(Math.max(1,W-len(fa)-m)),...b]}return fit(a,W)};
const center=(l,W)=>[sp(Math.floor((W-len(l))/2)),...l];
const tr=(s,n)=>{s=String(s);const a=[...s];return a.length<=n?s:a.slice(0,Math.max(0,n-1)).join('')+'…'};
const trL=(s,n)=>{s=String(s);const a=[...s];return a.length<=n?s:'…'+a.slice(a.length-n+1).join('')};
const ps=(s,n)=>{s=tr(s,n);return s+' '.repeat(Math.max(0,n-[...s].length))};
const pr=(s,n)=>{s=tr(s,n);return ' '.repeat(Math.max(0,n-[...s].length))+s};
const wrap=(t,n)=>{n=Math.max(4,n|0);const out=[];for(const para of String(t).split('\n')){let line='';for(const w of para.split(' ')){if(!line)line=w;else if([...line].length+1+[...w].length<=n)line+=' '+w;else{out.push(line);line=w}while([...line].length>n){out.push([...line].slice(0,n).join(''));line=[...line].slice(n).join('')}}out.push(line)}return out};
const BX={r:'╭╮╰╯─│',s:'┌┐└┘─│',h:'┏┓┗┛━┃',d:'╔╗╚╝═║',x:'┌┐└┘┄┆'};
function edge(k,L,R,l,r,W,c){let ls=l?[[L+k[4]+' ',c],...l,[' ',c]]:[[L+k[4],c]];let rs=r?[[' ',c],...r,[' '+k[4]+R,c]]:[[k[4]+R,c]];if(len(ls)+len(rs)>W)rs=[[k[4]+R,c]];if(len(ls)+len(rs)>W)ls=hfit(ls,W-len(rs));return[...ls,[k[4].repeat(Math.max(0,W-len(ls)-len(rs))),c],...rs]}
const box=(inner,W,o={})=>{const k=BX[o.k||'r'],c=o.c||'dd',iw=W-4;return[edge(k,k[0],k[1],o.t,o.r,W,c),...inner.flatMap(l=>flow(l,iw)).map(l=>[[k[5]+' ',c],...pad(l,iw),[' '+k[5],c]]),edge(k,k[2],k[3],o.bl,o.b,W,c)]};
const rule=(W,l,r,c='dd',ch='─')=>{let L=l&&l.length?[[ch+ch+' ',c],...l,[' ',c]]:[];let R=r&&r.length?[[' ',c],...r,[' '+ch+ch,c]]:[];if(len(L)+len(R)+2>W)R=[];if(len(L)+2>W)L=hfit(L,W-2);return[...L,[ch.repeat(Math.max(0,W-len(L)-len(R))),c],...R]};
const g=(M,gl,word,c)=>M?['['+word+']',(c==='er'||c==='at')?'b':'i']:[gl,c];
const mark=(M,st)=>M?['['+st+']','b']:{px:st};
const spin=c=>({spin:c||'ac'});
const sel=l=>l.map(s=>Array.isArray(s)?[s[0],((s[1]||'')+' sel').trim()]:s);
const dim=l=>l.map(s=>Array.isArray(s)?[s[0],'dd']:s);
const cls=(l,c)=>l.map(s=>Array.isArray(s)?[s[0],c]:s);
/* key hints: 'enter send|esc stop' — drops items that do not fit */
const keys=(str,W,lead=0)=>{const o=lead?[sp(lead)]:[];let n=lead,stop=false;str.split('|').forEach((p,i)=>{if(stop)return;const j=p.indexOf(' '),k=j<0?p:p.slice(0,j),lb=j<0?'':p.slice(j);const add=(o.length>(lead?1:0)?3:0)+[...k].length+[...lb].length;if(n+add>W){stop=true;return}if(o.length>(lead?1:0))o.push([' · ','dd']);o.push([k,'d2'],[lb,'d']);n+=add});return o};
const para=(first,text,W,c='i',cont)=>{const k=len(first),ws=wrap(text,W-k);return ws.map((w,i)=>[...(i?[cont||sp(k)]:first),[w,c]])};
/* transcript blocks shared by components and screens */
const user=(t,W)=>wrap(t,W-2).map((w,i)=>[[i?'  ':'> ','bgp d'],[w,'bgp i'],sp(0),[' '.repeat(Math.max(0,W-2-[...w].length)),'bgp']]);
const prose=(t,W,o={})=>{const ls=para([['● ',o.dim?'dd':'i']],t,W,o.dim?'dd':'i');if(o.caret){const l=ls[ls.length-1];if(len(l)<W)l.push([' ','cur']);else ls.push([sp(2),[' ','cur']])}return ls};
const TS={ok:['●','ok','ok'],run:['●','lv blink','running'],err:['●','er','error'],wait:['●','at','waiting'],deny:['●','dd','denied'],dim:['●','dd','']};
const tool=(name,args,W,M,o={})=>{const s=TS[o.st||'ok'];const right=[];if(M&&s[2])right.push(['['+s[2]+']',o.st==='err'||o.st==='wait'?'b':'i'],sp(o.dur?1:0));if(o.dur)right.push(o.st==='run'?[o.dur,'lv']:[o.dur,'d']);const left=[[s[0]+' ',M?'i':s[1]],[name,o.st==='deny'?'dd':'b'],[' '+args,'d']];if(o.sel)return[sel(lr(left,right,W,true))];return[lr(left,right,W,true)]};
const res=(t,W,c='d',first=true)=>para([[first?'  ⎿ ':'    ','dd']],t,W,c);
const outcome=(k,detail,W,M)=>{const O={done:['✓ done','ok','done'],int:['× interrupted','at','interrupted'],err:['✗ error','er','error']}[k];return fit([M?['['+O[2]+']','b']:[O[0],O[1]],[' · '+detail,'d']],W)};
/* table: cols [{h,w,a:'r',p:dropPriority,flex,trl}] rows [{c:[cells],dis,cls}] */
const table=(cols,rows,W,o={})=>{let vis=cols.map((c,i)=>({...c,i}));const lead=o.lead==null?2:o.lead;const tot=()=>vis.reduce((a,c)=>a+c.w,0)+(vis.length-1)*2+lead;
 while(tot()>W){const d=vis.filter(c=>c.p).sort((a,b)=>b.p-a.p)[0];if(!d)break;vis=vis.filter(c=>c!==d)}
 const fx=vis.find(c=>c.flex);if(fx)fx.w=Math.max(4,fx.w+(W-tot()));
 const cell=(v,c,k)=>{const s0=Array.isArray(v)?v[0]:String(v==null?'':v),cc=Array.isArray(v)?v[1]:k;const s=c.trl?trL(s0,c.w):s0;return[c.a==='r'?pr(s,c.w):ps(s,c.w),cc]};
 const out=[];if(!o.noHead){const h=[sp(lead)];vis.forEach((c,j)=>{if(j)h.push(sp(2));const lab=c.h+(o.sort===c.i?(o.desc?' ▾':' ▴'):'');h.push([c.a==='r'?pr(lab,c.w):ps(lab,c.w),o.hfocus===c.i?'b u':'b'])});out.push(h)}
 rows.forEach((r,ri)=>{const R=Array.isArray(r)?{c:r}:r;const isSel=o.sel===ri;const l=[[isSel?'❯ ':' '.repeat(lead),isSel?'ac':'']];if(lead!==2&&!isSel)l[0]=sp(lead);vis.forEach((c,j)=>{if(j)l.push(sp(2));l.push(cell(R.c[c.i],c,R.dis?'dd':(R.cls||'i')))});const L=R.dis?dim(l):l;out.push(isSel?sel(L):L)});
 return out};
/* ---------- renderer ---------- */
const esc=s=>s.replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;');
const GL=/[^\x00-\x7f\u00a0-\u00ff\u2500-\u259f]/g;
function seg(s){if(Array.isArray(s)){const t=esc(s[0]).replace(GL,c=>'<i class="g">'+c+'</i>');return s[1]?'<span class="'+s[1]+'">'+t+'</span>':t}
 if(s.px)return s.pixel?'<span class="px"><orrery-pixel size="13" scale="1" state="'+s.px+'"></orrery-pixel></span>':'<span class="px" style="justify-content:center"><orrery-mark size="16" state="'+s.px+'"></orrery-mark></span>';
 if(s.spin)return'<i class="g spn '+s.spin+'">✻</i>';
 if(s.html)return s.html;return''}
function row(l,W){if(!l)l=[];if(l.skip)return'';if(l.blk){const b=l.blk;return'<div class="lnb"><div style="flex:none;width:'+b.w+'ch'+(b.h?';height:'+b.h*16+'px':'')+'">'+b.html+'</div>'+(l.lines?'<div style="min-width:0;flex:1">'+l.lines.map(x=>row(x,W-b.w)).join('')+'</div>':'')+'</div>'}return'<div class="ln">'+hfit(l,W).map(seg).join('')+'</div>'}
const html=(lines,W,M,x)=>'<div class="t'+(M?' m':'')+(x?' '+x:'')+'" style="width:'+W+'ch">'+lines.map(l=>row(l,W)).join('')+'</div>';
/* flow: wrap an overflowing line at word boundaries, continuation indented under the text */
function flow(l,W){if(!Array.isArray(l)||len(l)<=W)return[l];const it=[];l.forEach(s=>{if(Array.isArray(s))[...s[0]].forEach(ch=>it.push({ch,c:s[1],w:1}));else it.push({o:s,w:cl(s)})});
 let ind=0;while(ind<it.length&&it[ind].ch===' ')ind++;let k=ind;while(k<it.length&&k<ind+4&&it[k].ch!==' ')k++;if(k<it.length&&k-ind<=3&&it[k].ch===' ')ind=k+1;ind=Math.min(ind,12);
 const build=a=>{const o=[];a.forEach(x=>{if(x.o){o.push(x.o);return}const p=o[o.length-1];if(p&&Array.isArray(p)&&p[1]===x.c&&!p._f)p[0]+=x.ch;else o.push([x.ch,x.c])});return o};
 const out=[];let rest=it,first=true;while(rest.length){const lead=first?0:ind,room=W-lead;let n=0,w=0,br=-1;while(n<rest.length&&w+rest[n].w<=room){if(rest[n].ch===' ')br=n;w+=rest[n].w;n++}
  if(n>=rest.length){out.push([...(lead?[sp(lead)]:[]),...build(rest)]);break}const cut=br>0?br:n;out.push([...(lead?[sp(lead)]:[]),...build(rest.slice(0,cut))]);rest=rest.slice(cut);while(rest.length&&rest[0].ch===' ')rest=rest.slice(1);first=false}
 return out}
const soft=f=>{const s=SOFT;SOFT=1;try{return f()}finally{SOFT=s}};
const REG=[];const def=o=>{const f=o.fn;o.fn=(p,W,M)=>soft(()=>f(p,W,M)).flatMap(l=>Array.isArray(l)?flow(l,W):[l]);REG.push(o);return o};
const get=id=>REG.find(r=>r.id===id);
const r=(id,p,W,M)=>{const c=get(id);return c.fn({...c.base,...p},W,M)};
const SPIN='·✢✳∗✻✽';let si=0;setInterval(()=>{si++;document.querySelectorAll('.spn').forEach((e,i)=>e.textContent=SPIN[(si+i)%6])},140);
Object.assign(T,{flow,soft,hfit,len,sp,fit,pad,lr,center,tr,trL,ps,pr,wrap,box,rule,g,mark,spin,sel,dim,cls,keys,para,user,prose,tool,res,outcome,table,html,REG,def,get,r,esc});
window.TUI=T;
})();

/* ---- comp-chrome.js ---- */
(()=>{
const {len,sp,fit,pad,lr,center,tr,trL,ps,pr,wrap,box,rule,g,mark,spin,sel,dim,cls,keys,para,user,prose,tool,res,outcome,table,def}=TUI;
const G='Chrome · Tier 1';
/* 1 Banner */
def({id:'banner',list:1,no:'1',name:'Banner',grp:G,
desc:'The first thread item. Vector mark (image-capable terminals: Kitty, iTerm2, WezTerm, Ghostty; core pulses every 3 s) or the 8-row pixel mark as the truecolor fallback, then wordmark, harness, version, workspace, trust and model. Scrolls away with the thread.',
vs:'Claude Code and Gemini CLI spend 6–10 rows on an ASCII logo at every launch. Orrery draws the mark only at ≥64 cols (inline image where the terminal supports it, ▀ half-blocks where it does not) and falls back to a 6-row box, so the first prompt stays above the fold at 40×24.',
node:['banner',{harness:'string',version:'string',workspace:'{ path, branch? }',trust:'"trusted" | "untrusted"',model:'{ id, provider } | null',state:'"idle" | "loading" | "error"',error:'string?',mark:'"image" | "pixel" | "none" (resolved from terminal capabilities)'}],
base:{name:'payments-agent',ver:'0.9.2',path:'~/northwind/payments',br:'fix/stripe-retry',trust:1,model:'claude-opus-4.1',prov:'anthropic',st:'idle',mark:'image'},
fn:(p,W,M)=>{
 const tl=p.trust?[g(M,'✓','trusted','ok'),[' trusted workspace','d']]:[g(M,'▲','untrusted','at'),[' untrusted · tools off · /trust','at']];
 const ml=p.st==='loading'?[spin('lv'),[' resolving model…','d']]:p.model?[['model ','d'],[p.model,'i'],[' · '+p.prov,'d']]:[g(M,'▲','no model','at'),[' none · /model to pick one','at']];
 const last=p.err?null:[['/help · /model · /providers · ? keys','d']];
 if(W>=64&&!M){const rw=W-17;const ls=[[],[['orrery','b'],['  '+p.name,'i']],[['harness v'+p.ver,'d']],[],[[p.path,'d2'],['  ⎇ '+p.br,'d']],tl,ml,p.err?[['✗ '+p.err,'er']]:last];
  const mk=p.mark==='pixel'?'<orrery-pixel size="13" render="tui" state="'+p.st+'"></orrery-pixel>':'<div style="width:15ch;height:128px;display:flex;align-items:center;justify-content:center"><orrery-mark size="112" state="'+p.st+'"></orrery-mark></div>';
  return[{blk:{w:17,h:8,html:mk},lines:ls.map(l=>fit(l,rw))}]}
 const iw=W-4;const body=[[[p.name,'i']],[[trL(p.path,iw-2-p.br.length>12?iw:iw),'d2']],[['⎇ '+p.br,'d']],tl,ml];
 if(p.err)wrap('✗ '+p.err,iw).forEach(w=>body.push([[w,'er']]));
 return box(body,W,{t:M?[['orrery','b']]:[{px:p.st},[' orrery','b']],r:[['v'+p.ver,'d']],c:p.err?'er':'dd'})},
st:[['default',{},'home back to banner|pgup scroll'],
['focused',null,'','Not focusable. Home scrolls the thread back to it; it never takes keys.'],
['loading',{st:'loading'},'ctrl+c quit'],
['empty',{model:null},'/model pick a model|/providers sign in'],
['error',{st:'error',err:'harness.toml:12 unknown key "toolz". Fix it, then /reload'},'/reload retry|ctrl+c quit'],
['pixel fallback',{mark:'pixel'},'home back to banner','Terminal has truecolor but no inline-image protocol (Terminal.app, tmux without passthrough): the 8-row ▀ pixel mark replaces the image.'],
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
desc:'Pinned to the newest turn. Seven agent states, each with an animated mark in a 2-cell slot (vector on image-capable terminals, a round dot in the state\'s colour elsewhere), a title, a dim detail line and elapsed time. The row is reserved once a turn exists, so state changes never shift the layout.',
vs:'Claude Code shows one spinner line with a whimsical verb. Orrery keeps the verb slot (title) but adds a fixed detail line that says what is happening, and the mark encodes state by motion as well as colour so it survives monochrome.',
node:['status',{state:'"idle" | "loading" | "thinking" | "executing" | "waiting" | "done" | "error"',title:'string',detail:'string?',startedAt:'epoch ms',tokens:'{ in, out }?',mark:'"image" | "dot"'}],
base:{st:'thinking',title:'Thinking',t:'3s',det:'planning the retry wrapper',tok:'↑ 1.2k  ↓ 340'},
fn:(p,W,M)=>{const[,c]=PS[p.st];const m=M?['['+p.st+']','b']:p.dot?[p.dot+' ',c]:{px:p.st};
 const l1=[m,[' '+p.title,M?'b':c],[' · '+p.t,'d']];return[lr(l1,p.tok?[[p.tok,'d']]:[],W),fit([sp(M?1:3),[p.det,'d']],W)]},
st:[['default',{st:'idle',title:'Ready',t:'1m 52s ago',det:'type a prompt · / commands',tok:''},'enter send|/ commands'],
['focused',null,'','Not focusable. esc stops the turn from anywhere.'],
['loading',{st:'loading',title:'Loading',t:'1s',det:'connecting to anthropic',tok:''},'esc cancel'],
['thinking',{},'esc stop|ctrl+o reasoning'],
['executing',{st:'executing',title:'Running npm test',t:'8s',det:'Bash · webhook suite · 14/20 files'},'esc stop|ctrl+b background it'],
['waiting',{st:'waiting',title:'Waiting for you',t:'8s',det:'answer the consent bar below',tok:''},'y allow|n deny|esc deny & stop'],
['done',{st:'done',title:'Done',t:'1m 52s',det:'9 tools · 41.2k tokens · $0.46',tok:''},'enter next prompt'],
['error',{st:'error',title:'Error',t:'4s',det:'anthropic 529 overloaded · r retry · /model switch',tok:''},'r retry|/model'],
['no images',{dot:'◉'},'esc stop','A terminal without images: one round dot in the state\'s colour, growing and shrinking like a signal. · • ● ◉ ● • at 140 ms, waiting at half that speed; idle, done and error hold ◉. Decision 0121.'],
['no images, small',{dot:'·'},'esc stop','The same dot at its smallest.'],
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
 const tn=p.sh?'Allow spawn?':'Allow Bash?';const t=M?[['[permission]','b'],[' '+tn,'b']]:[[tn,'b '+c]];
 const r=p.q?[['+'+p.q+' queued','d']]:wide?[['esc deny & stop','d']]:null;
 const cmd=[[p.v==='block'?'rm -rf dist/ node_modules/':p.sh?'git push origin fix/stripe-retry':'npm test -- webhooks','i']];
 const why=[[p.v==='block'?'blocked by .orrery/policy.toml:4 (deny "rm -rf")':p.sh?'starts a process · ~/northwind/payments':'runs the webhook suite · ~/northwind/payments','d']];
 const ch=[['y','allow once'],['a',p.sh?'always "spawn(git *)"':'always "npm test"'],['n','deny'],['e','explain']];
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
['queued',{q:2},'y allow|n deny|esc deny all & stop','Parallel tool calls queue; the count sits on the border and the next request replaces this one in place.'],
['shell command',{sh:1},'y allow once|a always|n deny|e explain|esc deny & stop','Every process a tool starts (git, a task, a hook) is asked by default, as a spawn call. a always writes spawn(git *): the program, never the whole line, which can hold a secret. [permissions] shell = "allow" allows them all. Under orrery run -p nobody answers, so the call is refused (board 2.13, refused · run -p).']]});

/* 8 Input */
def({id:'input',list:1,no:'8',name:'Input',grp:G,
desc:'Rounded box with a "label ›" prefix, placeholder, visible caret and a hint line under it. Modes: prompt, secret, answer, disabled. Multi-line grows to 6 rows then scrolls inside; ↑↓ history on the first/last row; bracketed paste collapses large pastes to a chip.',
vs:'Codex and Claude Code keep one prompt glyph. Orrery puts the flow\'s label in the prefix ("Gemini API key ›") so the answer mode is visible without reading the dock. Focus is carried by the border (accent / heavy in mono), not only the caret.',
node:['input',{mode:'"prompt" | "secret" | "answer" | "disabled"',label:'string?',value:'string',placeholder:'string',hint:'string (key hints)',error:'string?',maxRows:'number (default 6)',chips:'Chip[]?',vim:'"normal" | "insert" | null'}],
base:{focus:1,ph:'Ask anything · / commands · @ files · ! shell',hint:'enter send|shift+enter newline|↑ history'},
fn:(p,W,M)=>{const f=p.focus&&!p.dis;const c=p.err?'er':f?(M?'i':'ac'):'dd';
 const pre=[[p.label?p.label+' ›':'›',p.dis?'dd':f?(p.label?'b ac':'ac'):'d'],sp(1)];const iw=W-4-len(pre);const cur=f?[[' ','cur']]:[];let body;
 // p.at: the caret inside the text, drawn on the character it sits on (p.atLine: on that row of p.lines)
 const mid=t=>[[t.slice(0,p.at),'i'],[t[p.at],'cur'],[t.slice(p.at+1),'i']];
 if(p.dis)body=[[...pre,[p.ph,'dd']]];
 else if(p.lines)body=p.lines.map((t,i)=>[...(i?[sp(len(pre))]:pre),...(p.at!=null?(i===p.atLine?mid(t):[[t,'i']]):[[t,'i'],...(i===p.lines.length-1?cur:[])])]);
 else if(p.at!=null)body=[[...pre,...mid(p.text)]];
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
['caret mid-text',{text:'add retries to the stripe webhook',at:12},'←→ move|ctrl+←→ word|home end line|enter send','The caret sits anywhere: ←→ a character, ctrl+←→ a word, home and end the line. Typing inserts at the caret; backspace and delete act on either side of it.'],
['caret on line 2',{lines:['refactor withRetry so that','the base delay is configurable'],atLine:1,at:4},'↑↓ line|←→ move|home end line|shift+enter newline','In a two-line input ↑↓ move the caret between rows, keeping its column; ↑ on the first row and ↓ on the last reach history.'],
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
base:{mode:'accept',hints:'? keys|/ commands',tok:'41.2k',cost:'$0.46',model:'claude-opus-4.1'},
fn:foot,
st:[['default',{},'? keys|/ commands'],
['focused',null,'','Not focusable. Its hints always describe whatever element holds focus.'],
['loading',{hints:'esc stop|ctrl+c interrupt|ctrl+o thinking'},'esc stop|ctrl+c interrupt|ctrl+o thinking','Mid-turn: ctrl+c interrupts instead of clearing; ctrl+o appears because reasoning exists.'],
['empty',{tok:null,model:null,mode:'default',hints:'/providers sign in|? keys'},'/providers sign in'],
['error',{modelErr:1,hints:'r retry|/model switch'},'r retry|/model switch'],
['disabled',{hints:'esc close palette|↑↓ move'},'esc close overlay','An overlay has focus: the footer shows its keys; status slots stay put.'],
['ctrl+c armed',{arm:1},'ctrl+c quit|any key cancel','First ctrl+c on an empty input arms quit for 2 s.']]});
})();

/* ---- comp-content.js ---- */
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
desc:'Streaming markdown. Headings bold with a dim #, lists with •, inline code tinted, fenced code under a │ gutter with its language, keywords, strings, numbers and comments coloured when the language is known. A half-open fence renders as code immediately, so closing it later changes nothing above.',
vs:'Several CLIs re-render the whole message when a fence closes, which makes code blocks flash. Orrery commits each line once: a line is final when its newline arrives.',
node:['markdown',{source:'string',streaming:'boolean',links:'"inline" | "footnote"'}],
base:{},
fn:(p,W,M)=>{const cd=M?'i':'code';const l=[[['# ','dd'],['Retry policy','b']],[['Webhooks now retry ','i'],['5 times','b'],[' with backoff.','i']],[['  • ','d'],['withRetry()',cd],[' in src/webhooks/retry.ts','i']],[['  • ','d'],['full jitter, base 200 ms','i']],[['  ┌ ','dd'],['ts','d']],[['  │ ','dd'],...(M?[['await','b'],[' withRetry(() => dispatch(e), 5)','i']]:[['await','ck'],[' withRetry(() => dispatch(e), ','i'],['5','cn'],[')','i']])]];
 if(p.v==='stream')return[...l.map(x=>fit(x,W)),[['  │ ','dd'],['// rethrows on',M?'d it':'cc'],[' ','cur']]];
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

/* ---- comp-new-a.js ---- */
(()=>{
const {len,sp,fit,pad,lr,center,tr,trL,ps,pr,wrap,box,rule,g,mark,spin,sel,dim,cls,keys,para,user,prose,tool,res,outcome,table,def}=TUI;
const GI='Input & navigation',GA='Agent work & control';
const hl=(s,q,M)=>{const i=s.toLowerCase().indexOf(q);if(!q||i<0)return[[s,'i']];return[[s.slice(0,i),'i'],[s.slice(i,i+q.length),M?'b u':'b ac'],[s.slice(i+q.length),'i']]};
const inp=(segs,W,M)=>box([segs],W,{c:M?'i':'ac',k:M?'h':'r'});
const chip=(t,M)=>M?['['+t+']','i']:[' '+t+' ','chip'];
/* L2·1 @-mention */
def({id:'mention',list:2,no:'1',name:'@-mention file picker',grp:GI,
desc:'Not built: @ does nothing yet, and the key sheet does not list it. Typing @ opens fuzzy file and symbol search over the workspace index. Picks become chips in the input: a tinted cell in colour, [brackets] in mono, identical width.',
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
const HK=[['enter','send'],['shift+enter','newline'],['↑ / ↓','history'],['← →','move'],['ctrl+r','search history'],['/','commands'],['!','shell'],['esc','stop turn'],['ctrl+o','reasoning'],['ctrl+k','palette'],['ctrl+p','panes'],['pgup/pgdn','scroll'],['ctrl+c','interrupt · quit']];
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
desc:'Not built: esc esc does nothing yet, and the key sheet does not list it. esc esc on an empty input. Lists turns newest first with the files each changed. Enter restores code and chat; c restores chat only.',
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
desc:'Not built: the harness has only the default mode, and shift+tab says so in a toast; the key sheet and footer do not list it. shift+tab cycles default → accept edits → plan → bypass. The badge sits at the footer\'s left edge and is always present. On change, a one-row notice names the new mode and the next one for 2 s.',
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
 if(p.v==='unans')return[...tool('Bash','git push origin fix/stripe-retry',W,M,{st:'deny'}),...res('nobody answered, and an unanswered ask refuses: add `[permissions] allow = ["spawn(git *)"]` to your config.toml, or pass `--consent always`',W,'er')];
 if(p.v==='utf8')return[...tool('Edit','assets/logo.png',W,M,{st:'err',dur:'0.1s'}),...res('`assets/logo.png` is not UTF-8 text, so `edit` left it untouched; use `bash` to change it, or `write` to replace it whole',W,'er')];
 return[...h,...res('Tests 20 passed (20)',W,'i'),[sp(4),['+34 lines · ctrl+o','d']],...(p.v==='sel'?[keys('ctrl+o expand|c copy output|r rerun',W,4)]:[])]},
st:[['default',{},'ctrl+o expand'],['focused',{v:'sel'},'ctrl+o expand|c copy|r rerun'],['loading',{st:'run',dur:'1.2s'},'esc stop|ctrl+b background'],['empty',{v:'empty'},'—'],['error',{st:'err'},'ctrl+o full output'],['disabled',{st:'deny'},'—'],
['refused · run -p',{v:'unans'},'—','A shell command under orrery run -p: the ask has nobody to answer it, so it refuses, and the row names the rule that allows it next time. The rule names the program only (spawn(git *)), never the whole line. At a terminal the same call opens the consent bar (board 1.7, shell command).'],
['refused · not UTF-8',{v:'utf8'},'—','Built-in edit on a file that is not UTF-8 text: nothing is written, and the row says which tool can change it.']]});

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

/* ---- comp-new-b.js ---- */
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
node:['oauth',{provider:'string',url:'string',code:'string',expiresAt:'epoch ms',state:'"waiting" | "approved" | "expired" | "error"'}],
base:{},
fn:(p,W,M)=>{const code=W>=64?'K 7 F 2 - Q X 9 A':'K7F2-QX9A';const cb=box([[[code,'b']]],len([[code]])+4,{k:'h',c:p.v==='dis'?'dd':M?'i':'ac'});
 const rows=[[['Open this URL on any device:','i']],[['https://auth.openai.com/device','u ac']],[],...cb.map(l=>center(l,W-4)),[]];
 if(p.v==='ok')rows.push([g(M,'✓','done','ok'),[' Signed in as maya@northwind.dev','i']]);
 else if(p.v==='err')rows.push(...err('OpenAI returned access_denied. Approve on the device page, or esc and pick API key.',W-4,M));
 else if(p.v==='dis')rows.push([g(M,'▲','expired','at'),[' Code expired · r gets a new one','at']]);
 else rows.push([spin('lv'),[' waiting for approval · expires 14:32','d']]);
 rows.push(keys('c copy code|o open browser|esc cancel',W-4));
 return ov(rows,W,M,'Sign in to OpenAI',W>=64?'1/2':null)},
st:[['default',{},'c copy code|o open browser|esc cancel'],['focused',null,'','The whole screen is one focus target.'],['loading',{},'c copy|esc cancel'],['approved',{v:'ok'},'enter continue'],['empty',null,'','Never shown without a code.'],['error',{v:'err'},'r retry|esc'],['disabled',{v:'dis'},'r new code|esc']]});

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
node:['welcome',{suggestions:'string[]',tips:'string[]',state:'"ready" | "scanning"'}],
base:{},
fn:(p,W,M)=>{const S=['Explain how webhooks are handled in src/webhooks','Finish PAY-412 on fix/stripe-retry','Why does test/retry.test.ts fail?'];const out=[fit([['Try','b']],W)];
 if(p.v==='load')out.push([sp(2),spin('d'),[' reading the repo for suggestions…','d']]);else if(p.v==='empty')out.push([sp(2),['This folder is empty. Ask for a new project, or /help.','d']]);
 else S.forEach((s,i)=>{const on=p.v==='sel'&&i===1;const l=fit([sp(2),[(i+1)+' ','b'],[s,on?'b':'i']],W);out.push(on?sel(l):l)});
 out.push([],fit([['Tips','b']],W),...para([['  · ','dd']],'/ commands · ! shell · ? keys',W,'d'),...para([['  · ','dd']],'shift+tab changes how much Orrery asks first',W,'d'));
 if(p.v==='err')out.push([],...para([g(M,'▲','warn','at'),sp(1)],'No provider yet. /providers to sign in before your first prompt.',W,'at'));return out},
st:[['default',{},'1-3 use suggestion|/ commands|? keys'],['focused',{v:'sel'},'↑↓ move|enter use|tab edit first'],['loading',{v:'load'},'type anytime'],['empty',{v:'empty'},'/help'],['error',{v:'err'},'/providers'],['disabled',null,'','—']]});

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

/* ---- screens.js ---- */
(()=>{
const T=TUI;const {len,sp,fit,pad,lr,center,rule,g,spin,sel,dim,keys,para,user,prose,tool,res,outcome,box}=T;
/* layout(fullscreen): banner(in thread) → thread → dock → consent → input → footer */
function compose(W,H,M,o){const cw=W-1;const below=[...(o.dock||[]),...(o.consent||[]),...(o.input||[]),...(o.footer||[])];const th=H-below.length;let src=[];T.soft(()=>o.thread(cw)).flatMap(l=>T.flow(l,cw)).forEach(l=>{src.push(l);if(l&&l.blk&&l.blk.h)for(let i=1;i<l.blk.h;i++)src.push({skip:1})});let view,trk=null;
 if(o.scroll!=null){const top=o.scroll;view=src.slice(top,top+th-1);while(view.length<th-1)view.push([]);view.push(center([['── ','ac'],['↓ '+o.newN+' new','b ac'],[' · end ──','ac']],cw));const frac=top/Math.max(1,src.length-th),tl=Math.max(2,Math.round(th*th/src.length));const ts=Math.round(frac*(th-tl));trk=[ts,tl]}
 else if(src.length>th)view=src.slice(src.length-th);else{view=src.slice();while(view.length<th)view.push([])}
 let k=0;while(view[k]&&view[k].skip){view[k]=[];k++}
 const rows=view.map((l,i)=>{const t=trk?(i>=trk[0]&&i<trk[0]+trk[1]?['┃',M?'i':'ac']:['│','dd']):[' ',''];if(l&&(l.blk||l.skip))return l;return[...pad(l||[],cw),t]});
 return[...rows,...below]}
const inp=(p,W,M)=>T.r('input',p,W,M);
const foot=(p,W,M)=>T.foot({mode:'accept',hints:'? keys|/ commands',tok:'41.2k',cost:'$0.46',model:'claude-opus-4.1',ctx:38,...p},W,M);
const pin=(p,W,M)=>T.r('status',p,W,M);
const P='PAY-412: stripe webhooks drop events when our handler 5xxs. Add retries with backoff and jitter, cap at 5.';
const turnA=(W,M)=>[...user(P,W),[],...T.r('fold',{st:'done',s:4},W,M),...prose("I'll read the issue and the handler, then wrap dispatch in a retry.",W),[],...tool('linear.get_issue','PAY-412',W,M,{dur:'0.6s'}),...res('"Stripe webhooks drop events on handler 5xx" · In Progress',W),[],...tool('Read','src/webhooks/stripe.ts',W,M,{dur:'0.2s'}),...res('Read 142 lines',W),[]];
const turnB=(W,M)=>[...tool('Write','src/webhooks/retry.ts',W,M,{dur:'0.5s'}),...res('Wrote 24 lines',W),[],...tool('Update','src/webhooks/stripe.ts',W,M,{dur:'0.4s'}),...res('Updated with +3 −1',W),[]];
const SC=[
['first','First run',(W,H,M)=>compose(W,H,M,{thread:w=>[...T.r('banner',{},w,M),[],...T.r('firstrun',{},w,M)],input:inp({ph:'Ask anything · / commands · @ files'},W,M),footer:foot({mode:'default',tok:null,ctx:null},W,M)})],
['idle','Idle',(W,H,M)=>compose(W,H,M,{thread:w=>[...T.r('banner',{},w,M),[],...turnA(w,M),...turnB(w,M),...prose('PAY-412 is fixed on fix/stripe-retry. withRetry() makes 5 attempts with full jitter; the handler still returns 500 if all fail. 20/20 webhook tests pass. Nothing is pushed.',w),[],outcome('done','1m 52s · 9 tools · 41.2k tok · $0.46',w,M),[],...pin({st:'idle',title:'Ready',t:'just now',det:'type a prompt · / commands',tok:''},w,M)],input:inp({},W,M),footer:foot({},W,M)})],
['stream','Streaming with reasoning',(W,H,M)=>compose(W,H,M,{thread:w=>[...T.r('banner',{},w,M),[],...user(P,w),[],...T.r('fold',{st:'stream',s:4,open:1},w,M),[],...pin({st:'thinking',title:'Thinking',t:'4s',det:'planning the retry wrapper'},w,M)],input:inp({ph:'Turn running · enter queues, ctrl+enter steers',hint:'enter queue|ctrl+enter steer|esc stop'},W,M),footer:foot({hints:'esc stop|ctrl+c interrupt|ctrl+o thinking',tok:'8.1k',cost:'$0.09'},W,M)})],
['tool','Tool running',(W,H,M)=>compose(W,H,M,{thread:w=>[...turnA(w,M),...turnB(w,M),...tool('Bash','npm test -- webhooks',w,M,{st:'run',dur:'2.1s'}),...res('✓ webhooks/signature.test.ts (6)',w,'d2'),...res('✓ webhooks/stripe.test.ts (9)',w,'d2',false),[sp(4),['webhooks/retry.test.ts','d2'],[' ','cur']],[],...pin({st:'executing',title:'Running npm test',t:'2s',det:'Bash · webhook suite · 2/3 files'},w,M),fit([['⎿ ','dd'],['queued: ','d'],['then open a draft PR','i']],w)],dock:T.r('todos',{s:'dddap',open:1},W,M),input:inp({ph:'Turn running · enter queues, ctrl+enter steers',hint:'enter queue|ctrl+enter steer|esc stop'},W,M),footer:foot({hints:'esc stop|ctrl+b background|ctrl+t todos',tok:'22.4k',cost:'$0.25',ctx:44},W,M)})],
['consent','Consent asked',(W,H,M)=>compose(W,H,M,{thread:w=>[...turnA(w,M),...turnB(w,M),...tool('Bash','npm test -- webhooks',w,M,{st:'wait'}),[],...pin({st:'waiting',title:'Waiting for you',t:'8s',det:'answer the consent bar below',tok:''},w,M)],consent:T.r('consent',{},W,M),input:inp({dis:1,ph:'answer the consent bar above to continue'},W,M),footer:foot({hints:'y allow|a always|n deny|esc deny & stop',tok:'22.4k',cost:'$0.25',ctx:44},W,M)})],
['dock','Dock with a form',(W,H,M)=>{const dk=[rule(W,[['Set up Gemini','b']],[['2/3','d']],M?'i':'ac'),...T.r('form',{f:1},W,M).slice(0,-1)];return compose(W,H,M,{thread:w=>[...T.r('banner',{model:null},w,M),[],...user('/providers gemini',w),[],fit([g(M,'✓','done','ok'),[' Set up Gemini · step 1 · sign-in method: API key','d']],w)],dock:dk,input:inp({label:'Gemini API key',secret:1,text:'AIzaSyD8x2kPq7mN0vR4tW9cfa3f9a',hint:'enter next|tab next field|esc cancel setup'},W,M),footer:foot({mode:'default',hints:'tab next|shift+tab prev|esc cancel',tok:null,model:null,ctx:null},W,M)})}],
['scrolled','Scrolled up, new content',(W,H,M)=>compose(W,H,M,{thread:w=>[...T.r('banner',{},w,M),[],...turnA(w,M),...turnB(w,M),...tool('Bash','npm test -- webhooks',w,M,{dur:'2.4s'}),...res('Tests 20 passed (20)',w,'i'),[],...prose('Tests pass. Summarising.',w),[],...pin({st:'thinking',title:'Summarising',t:'2s',det:'writing the reply'},w,M)],scroll:9,newN:3,input:inp({focus:0,hint:'end jump to new|esc back to input|pgup/pgdn scroll'},W,M),footer:foot({hints:'pgup/pgdn scroll|end follow|esc input',tok:'31.0k',cost:'$0.36',ctx:52},W,M)})],
['error','Error',(W,H,M)=>compose(W,H,M,{thread:w=>[...turnA(w,M),...turnB(w,M),...tool('Bash','npm test -- webhooks',w,M,{st:'err',dur:'2.4s'}),...res('Tests 1 failed | 19 passed',w,'er'),...res('× gives up after 5 attempts',w,'er',false),[],outcome('err','anthropic 529 overloaded after 5 retries · 3m 10s',w,M),...para([sp(2)],'Your changes are kept. r retries this turn; /model switches provider.',w,'d'),[],...pin({st:'error',title:'Error',t:'3m 10s',det:'anthropic 529 overloaded · r retry · /model switch',tok:''},w,M)],dock:T.r('retry',{v:'err'},W,M),input:inp({},W,M),footer:foot({hints:'r retry|/model switch|? keys',modelErr:1,tok:'22.4k',cost:'$0.25',ctx:44},W,M)})],
['agents','Subagents running',(W,H,M)=>compose(W,H,M,{thread:w=>[...user('audit every webhook handler for the same bug, fix and test each',w),[],...prose('Three handlers share the pattern. I\'ll split the work across agents.',w),[],...tool('Task','explore · find dispatch call sites',w,M,{st:'run',dur:'12s'}),...tool('Task','tests · run webhook suites',w,M,{st:'run',dur:'8s'}),...tool('Task','docs · update retry notes',w,M,{dur:'31s'}),...res('2 files changed',w),[],...pin({st:'executing',title:'Waiting on 2 agents',t:'31s',det:'explore · tests running · enter on a row opens it'},w,M)],dock:T.r('agents',{},W,M),input:inp({ph:'Turn running · enter queues, ctrl+enter steers',hint:'enter queue|ctrl+a agents|esc stop all'},W,M),footer:foot({hints:'ctrl+a agents|esc stop all|ctrl+o thinking',tok:'64.0k',cost:'$0.71',ctx:31},W,M)})]];
T.SCREENS=SC;
})();

