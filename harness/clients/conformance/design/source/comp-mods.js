/* comp-mods.js: mods in their places (decision 0124) and other agents through ACP (decision 0126).
   Designed, not built (plans 50 and 51). Additive: no def() and no screen, so generate.mjs (which lists its
   files by name) writes no golden from it. Mirrored as-is into design/harness/shared/tui-sheet-next.js.
   TUI.MODS: tabs · attached · ext · consent · band · footer · frame;
   the example mods' bodies: prBoard · standup · tickets · scratch · steps · runs; ring marks a place in focus. */
(()=>{
const T=TUI;const {len,sp,fit,pad,lr,tr,ps,pr,box,g,sel,keys,para,hfit}=T;
const cut=(l,w)=>pad(hfit(l,w),w);
const blank=n=>Array.from({length:Math.max(0,n)},()=>[]);
// a pane's head when several mods share it (0124 §4): one tab per mod, named after it, titles shortened to fit;
// the selected one bold over ━, the rest over ─. o.tag: a class prefix + mod id on each label, so a client finds its tabs
function tabs(mods,cur,W,o={}){const room=Math.max(3,Math.floor((W-(mods.length-1))/mods.length)-2),top=[],bot=[];
 mods.forEach((m,i)=>{const on=m.id===cur,lab=' '+tr(m.title,room)+' ',k=o.tag?' '+o.tag+m.id:'';
  if(i){top.push(['│','dd']);bot.push(['─','dd'])}
  top.push([lab,(on?'b':'d')+k]);bot.push([(on?'━':'─').repeat(lab.length),on?'ac':'dd'])});
 bot.push(['─'.repeat(Math.max(0,W-len(bot))),'dd']);return[cut(top,W),cut(bot,W)]}
// a mod's line attached under a tool row (after.tool) or an answer (after.message), labelled with the mod's name
// o.tone 'del': a failure, in the error tone with a ✗ (or [failed]) so it reads without colour; o.M: no colour
const attached=(mod,text,W,o={})=>o.tone==='del'?para([['  ⎿ ','dd'],g(o.M,'✗','failed','er'),sp(1),[mod,'ch'],[' · ','dd']],text,W,'er',sp(4))
 :para([['  ⎿ ','dd'],[mod,'ch'],[' · ','dd']],text,W,'d',sp(4));
// the mark on every row an external agent sent: "<agent> · ACP · "
const ext=(agent,via)=>[[agent+' · '+(via||'ACP'),'ch'],[' · ','dd']];
// Orrery's consent prompt from data, for its own tools and an external agent's request alike:
// c { ask, why, options[], who, external }; o.answer collapses it to one line; o.sel; o.tag + index on each option
function consent(c,W,M,o={}){const via=c.external?c.who+' · ACP':'';
 if(o.answer){const ok=/^Allow/.test(o.answer);return para([g(M,ok?'✓':'✗',ok?'allowed':'refused',ok?'ok':'er'),sp(1)],o.answer+' · '+c.ask+(via?' · '+via:''),W,'d2')}
 const t=M?[['[permission]','b'],[' '+(via?via+' asks':'Allow?'),'b']]:[[via?via+' asks':'Allow?','b at']];
 const opt=(x,i)=>{const k=o.tag?' '+o.tag+i:'',s=[[String(i+1),'b'],[' '+x,'i'+k]];return i===(o.sel||0)?sel([['❯ ','ac'],...s]):[sp(2),...s]};
 const body=[[[c.ask,'b']],[[c.why,'d']],[]];
 if(W>=64){const l=[];c.options.forEach((x,i)=>{if(i)l.push(sp(1));l.push(...opt(x,i))});body.push(l)}else c.options.forEach((x,i)=>body.push(opt(x,i)));
 return box(body,W,{t,r:W>=64?[['esc refuse','d']]:null,c:M?'i':'at',k:M?'h':'r'})}
// band rows (dock.band): owner in a fixed left column, a one-row body, lifetime right-aligned
function band(rows,W){const ow=Math.max(...rows.map(r=>r.owner.length)),iw=W-ow-2-2-7;
 return rows.map(r=>[[ps(r.owner,ow),'d'],sp(2),...cut(r.body(iw),iw),sp(2),[pr(r.life,7),'d']])}
// the footer with a mod's segment (place footer) after the model; o.fold names the folded panes below 64 cols
function footer(W,M,o={}){const badge=M?['[default]','b']:['default','d'],H=o.hint||'? keys|/ commands|shift+tab mode',seg=o.seg||[];
 const right=[[o.tok||'— tok · $ —','d'],sp(2),[o.model||'no model','d2'],...(seg.length?[sp(2),...seg]:[])];
 if(W>=64)return[lr([badge,sp(2),...keys(H,W-len([badge])-2-len(right)-2)],right,W,true)];
 const f=o.fold?[[o.fold,'d2']]:[];
 return[lr([badge,sp(2),...keys(H,W-len([badge])-2-len(f)-2)],f,W,true),lr(seg,[[o.model||'no model','d2']],W,true)]}
// the frame with pane.left and pane.right at once: each pane runs from the top row to the footer beside the thread
// column (thread, band, input), bottom-aligned; the footer runs under all at full width.
// o { thread, band, input: w => lines, left, right: { w, focus, rows: iw => lines }, foot: lines }
function frame(W,M,o){const L=o.left?o.left.w:0,R=o.right?o.right.w:0,tw=W-(L?L+1:0)-(R?R+1:0);
 const below=[...(o.band?o.band(tw):[]),...(o.input?o.input(tw):[])];
 const src=T.soft(()=>o.thread?o.thread(tw):[]).flatMap(l=>Array.isArray(l)?T.flow(l,tw):[l]);
 const pl=L?T.soft(()=>o.left.rows(L-2)):[],pq=R?T.soft(()=>o.right.rows(R-2)):[];
 const n=Math.max(src.length,pl.length-below.length,pq.length-below.length),col=[...blank(n-src.length),...src,...below];
 const bar=p=>[p.focus?'┃':'│',p.focus?'ac':'dd'];
 return[...col.map((l,i)=>[...(L?[...cut(pl[i]||[],L-2),sp(1),bar(o.left),sp(1)]:[]),...cut(l,tw),...(R?[sp(1),bar(o.right),sp(1),...cut(pq[i]||[],R-2)]:[])]),...(o.foot||[])]}
// ── the example mods' bodies, as their surfaces bind their feeds (plan 50). Each fits W; glyphs carry the states.
const CIG={pass:['✓','passed','ok'],run:['●','running','lv'],fail:['✗','failed','er']};
const REV={approved:'ok','needs review':'at','changes requested':'er'};
// PR board: a summary line, then per PR: CI glyph #n title · review · size · age · [Review] [Open]; o.reviewed, o.tag (+ number on Review)
function prBoard(prs,W,M,o={}){const n=f=>prs.filter(f).length;
 const sum=T.flow([[prs.length+' open','b'],[' · ','dd'],[n(p=>p.review==='needs review')+' need review','at'],[' · ','dd'],
  [n(p=>p.ci==='fail')+' failing','er'],[' · ','dd'],[(o.reviewed||0)+' reviewed','d']],W);
 return[...sum,[],...prs.flatMap(p=>{const c=CIG[p.ci];return[cut([g(M,c[0],c[1],c[2]),sp(1),['#'+p.number+' ','b'],[p.title,'i']],W),
  ...T.flow([sp(2),[p.review,REV[p.review]||'d'],[' · '+p.size+' · '+p.age,'d']],W),
  cut([sp(2),['[Review]','b btn'+(o.tag?' '+o.tag+p.number:'')],sp(1),['[Open]','d btn']],W),[]]})]}
// Standup: today's note in full (Done / Next / Blocked), then the last days
function standup(t,past,W){const sec=(h,xs,c)=>xs&&xs.length?[[[h,c?'b '+c:'b']],...xs.flatMap(x=>para([['• ','d']],x,W,'i'))]:[];
 return[[[t.day,'b'],[' · today','d']],...sec('Done',t.done),...sec('Next',t.next),...sec('Blocked',t.blocked,'at'),[],[['Earlier','d']],
  ...past.flatMap(s=>[[[s.day,'d2'],[' · '+s.status,'d']],...para([sp(2)],s.next,W,'d')])]}
// Tickets: grouped by state, in feed order; priority as a glyph and word ([word] without colour)
const PRI={Urgent:['!','urgent','er'],High:['▲','high','at'],Medium:['■','medium','d'],Low:['□','low','dd']};
function tickets(list,W,M){return[...new Set(list.map(t=>t.state))].flatMap((s,i)=>{const xs=list.filter(t=>t.state===s);
 return[...(i?[[]]:[]),[[s,'b'],[' '+xs.length,'d']],...xs.flatMap(t=>{const p=PRI[t.priority]||['·',String(t.priority).toLowerCase(),'d'];
  return[cut([g(M,p[0],p[1],p[2]),sp(1),[t.id,'d2'],...(M?[]:[[' '+t.priority,p[2]]])],W),...para([sp(2)],t.title,W,'i')]})]})}
// Scratchpad: the notes, then its input line
const scratch=(xs,W)=>[...xs.flatMap(x=>para([['• ','d']],x,W,'i')),[],[['─'.repeat(W),'dd']],cut([['› ','ac'],['add a note · enter','dd']],W)];
// Release watch opened: one row per step with its time, under the band row
const STEPG={done:['✓','done','ok'],run:['●','running','lv'],queued:['○','queued','dd']};
function steps(st,W,M){const nw=Math.max(...st.map(s=>s.name.length));return st.map(s=>{const x=STEPG[s.state];
 return cut([sp(2),g(M,x[0],x[1],x[2]),sp(1),[ps(s.name,nw),s.state==='queued'?'d':'i'],sp(2),[s.state==='run'?s.pct+'% · '+s.time:s.time||'—','d']],W)})}
// CI opened: the last runs in a small box, right-aligned over the footer's CI segment
function runs(list,W,M){const bw=Math.min(W,44);return box(list.map(r=>{const x=CIG[r.state];return lr([g(M,x[0],x[1],x[2]),sp(1),[r.name,'i']],[[r.time,'d']],bw-4,true)}),
 bw,{t:[['last runs','b']],c:M?'i':'dd',k:M?'h':'r'}).map(l=>[sp(W-bw),...l])}
// a place in focus: accent corner marks around its rows and a label "◆ <mod> · <place>" (the ◆ and the corners read without colour)
// (a label too long for the top row goes on the rows under it, wrapped)
const ring=(lines,W,label)=>{const lab=[['◆ ','ac'],[label,'b ac']],top=len(lab)+4<=W;
 return[top?lr([['┌ ','ac'],...lab],[['┐','ac']],W):lr([['┌','ac']],[['┐','ac']],W),...(top?[]:para([['◆ ','ac']],label,W,'b ac')),...lines.flatMap(l=>Array.isArray(l)?T.flow(l,W):[l]).map(l=>Array.isArray(l)?cut(l,W):l),lr([['└','ac']],[['┘','ac']],W)]};
T.MODS={tabs,attached,ext,consent,band,footer,frame,prBoard,standup,tickets,scratch,steps,runs,ring};
})();
