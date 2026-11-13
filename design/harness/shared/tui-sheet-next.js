/* Open UI: designed, not built (plan 41; decisions 0085–0090). Loaded after tui-sheet.js;
   design/tools/harness/bake.mjs bakes the boards from it (harness-list-1/chrome-31…32, content-28…30,
   harness-list-2/feedback-37, harness/screen-panes*). Kept out of harness/clients/conformance/design/source on purpose:
   no goldens until a client builds them.
   Placements (0087): inline · footer · band · pane.left · pane.right · hidden. A pane is a region of
   `layout` and the band is rows of `dock`: no new element ids. Everything placed shows its owner and
   lifetime; its ✕ (or Esc while focused) dismisses it for this session, /ui writes config (0088). */
(()=>{
const T=TUI;const {len,sp,fit,pad,lr,center,tr,ps,pr,box,g,spin,sel,dim,keys,para,user,prose,tool,res,table,def,hfit}=T;
const C1='Chrome · Tier 1',C2='Content · Tier 2',GF='System feedback';
const err=(t,W,M)=>para([g(M,'✗','error','er'),sp(1)],t,W,'er');
const cut=(l,w)=>pad(hfit(l,w),w);
const blank=n=>Array.from({length:Math.max(0,n)},()=>[]);
const own=(o,l)=>[[o,'d'],[' · ','dd'],[l,'d']];
const runs=cs=>cs.reduce((a,[c,k])=>{const p=a[a.length-1];if(p&&p[1]===k)p[0]+=c;else a.push([c,k]);return a},[]);
const chip=(t,M)=>M?['['+t+']','i']:[' '+t+' ','chip'];
const PLACED='{ id, owner: "ext:<id>" | "agent" | "config", lifetime: "config" | "session", title, surface: Node, state: "loading" | "live" | "stopped" }';

/* ---- the story every board tells ---- */
const BR='feat/retry-webhooks',CIT='CI · '+BR;
const JOBS=[['ok','lint','0:42'],['ok','unit','3:10'],['run','e2e','running 4:05'],['err','preview-deploy','failed']];
const JG={ok:['✓','ok'],run:['●','lv'],err:['✗','er']};
const job=([s,n,t],w,d)=>lr([[JG[s][0],d?'dd':JG[s][1]],[' '+n,d?'dd':s==='err'?'er':'i']],[[t,d?'dd':s==='run'?'lv':s==='err'?'er':'d']],w,true);
const FLAKY=[['webhooks.retry',7],['checkout.e2e',4],['auth.refresh',2],['search.index',1]];
const P95=[120,180,160,240,380,520,460,300,260,210];
const IMG={title:'checkout-page.png',dims:'1280×800',size:'214 KB',alt:'Checkout page with the Pay button disabled'};

/* ---- block eighths: bars across (▏…▉), columns upright (▁…▇), sparklines and gauges ---- */
const E8=' ▏▎▍▌▋▊▉',V8=' ▁▂▃▄▅▆▇',SPK='▁▂▃▄▅▆▇█',PAT='█▓▒░';
const hbar=(v,max,w)=>{const e=Math.round(v/max*w*8);return '█'.repeat(e>>3)+(e&7?E8[e&7]:'')};
const vcell=(v,max,H,r)=>{const e=Math.round(v/max*H*8)-(H-1-r)*8;return e>=8?'█':e>0?V8[e]:' '};
const spark=a=>{const lo=Math.min(...a),hi=Math.max(...a);return a.map(v=>SPK[Math.round((v-lo)/(hi-lo||1)*7)]).join('')};
// bars: label · bar · value in its own right-aligned column; narrower than label + 14 cells (a pane), the label sits over its bar
function bars(d,W,o={}){const max=Math.max(...d.map(x=>x[1])),lw=Math.max(...d.map(x=>x[0].length)),vw=Math.max(2,String(max).length),c=o.dim?'dd':'ac',vc=o.dim?'dd':'i';
 if(W<lw+14){const bw=W-vw-1;return d.flatMap(([l,v],i)=>{const a=[[tr(l,W),o.sel===i?'b':'i']],b=[[ps(hbar(v,max,bw),bw),c],sp(1),[pr(v,vw),vc]];return o.sel===i?[sel(a),sel(b)]:[a,b]})}
 const bw=Math.min(40,W-2-lw-2-2-vw);return d.map(([l,v],i)=>{const r=[sp(2),[ps(l,lw),o.sel===i?'b':o.dim?'dd':'i'],sp(2),[ps(hbar(v,max,bw),bw),c],sp(2),[pr(v,vw),vc]];return o.sel===i?sel(r):r})}
// columns: upright, 6 rows of eighths; label and value under each, right-aligned in its column
function columns(d,o={}){const H=6,cw=o.cw||3,gap=o.gap==null?2:o.gap,max=Math.max(...d.map(x=>x[1])),c=o.dim?'dd':'ac',at=i=>i?[sp(gap)]:[];
 const out=[];for(let r=0;r<H;r++)out.push([sp(2),...d.flatMap(([,v],i)=>[...at(i),[vcell(v,max,H,r).repeat(cw),c]])]);
 out.push([sp(2),...d.flatMap(([l],i)=>[...at(i),[pr(l,cw),'d']])],[sp(2),...d.flatMap(([,v],i)=>[...at(i),[pr(v,cw),o.dim?'dd':'i']])]);return out}
// stacked: parts of a whole per label, absolute or 100%; colour per part, a pattern per part in mono
const PARTS=[['ok','pass'],['at','flaky'],['er','fail']];
function stacked(d,W,M,pct,o={}){const lw=Math.max(...d.map(x=>x[0].length)),vw=5,vals=PARTS.length*(vw+1)-1,bw=Math.min(40,W-2-lw-2-2-vals);
 const tot=d.map(x=>x[1].reduce((a,b)=>a+b,0)),max=Math.max(...tot),vc=o.dim?'dd':'i';
 const out=[[sp(2+lw+2+bw+2),...PARTS.flatMap(([,n],i)=>[...(i?[sp(1)]:[]),[pr(n,vw),'d']])]];
 d.forEach(([l,vs],r)=>{const sc=bw/(pct?tot[r]:max);let cum=0,prev=0;const bar=[];
  vs.forEach((v,i)=>{cum+=v;const e=Math.round(cum*sc);if(e>prev)bar.push([(M?PAT[i]:'█').repeat(e-prev),o.dim?'dd':PARTS[i][0]]);prev=e});
  out.push([sp(2),[ps(l,lw),'d'],sp(2),...bar,sp(bw-prev+2),...vs.flatMap((v,i)=>[...(i?[sp(1)]:[]),[pr(pct?Math.round(v/tot[r]*100)+'%':v,vw),vc]])])});
 out.push([sp(2+lw+2),...PARTS.flatMap(([c,n],i)=>[[M?PAT[i]:'■',o.dim?'dd':c],[' '+n+(i<PARTS.length-1?'   ':''),'d']])]);return out}

/* ---- braille: 2 × 4 dots a cell (U+2800 + bits), the fine grid for line, area, scatter and donut ---- */
const BB=[[0x01,0x08],[0x02,0x10],[0x04,0x20],[0x40,0x80]];
function canvas(cw,ch){const b=Array.from({length:ch},()=>Array(cw).fill(0)),k=Array.from({length:ch},()=>Array(cw).fill(''));
 return{set(x,y,c){x=Math.round(x);y=Math.round(y);if(x<0||y<0||x>=cw*2||y>=ch*4)return;b[y>>2][x>>1]|=BB[y&3][x&1];if(c)k[y>>2][x>>1]=c},
  row:(r,c)=>runs(b[r].map((v,i)=>[v?String.fromCharCode(0x2800+v):' ',v?k[r][i]||c:'']))}}
const resample=(a,n)=>Array.from({length:n},(_,i)=>{const x=i*(a.length-1)/(n-1),j=Math.floor(x);return a[j]+((a[j+1]==null?a[j]:a[j+1])-a[j])*(x-j)});
// an axis plot: labels right-aligned in their own column, ┤ ticks, the braille field, └ axis, x labels at both ends
function plot(W,H,lo,hi,draw,o){const pw=Math.min(60,W-7),cv=canvas(pw,H);draw(cv,pw*2,H*4,(v,Hd)=>Math.round((hi-v)/(hi-lo)*(Hd-1)));
 const out=[lr([[o.title,'b']],o.right?[[o.right,'d']]:[],7+pw,true)];
 for(let r=0;r<H;r++)out.push([[pr(r===0||r===H-1||r===H>>1?Math.round(hi-(hi-lo)*r/(H-1)):'',5)+' ','d'],[r===0||r===H-1||r===H>>1?'┤':'│','dd'],...cv.row(r,o.dim?'dd':'ac')]);
 out.push([sp(6),['└'+'─'.repeat(pw),'dd']],[sp(7),[o.x[0],'d'],sp(pw-o.x[0].length-o.x[1].length),[o.x[1],'d']]);return out}
const RPM=[820,840,835,860,900,880,910,950,1010,990,1040,1120,1180,1240,1210,1160,1190,1230,1280,1260,1200,1150,1110,1080,1050,1020,990,1010,980,960,940];
const BACKLOG=[2,3,2,4,6,9,14,22,31,38,35,28,20,14,9,6,5,4,6,8,7,5,4,3,2,2,3,2,1,1];
const PTS=[[2,3],[3,2.5],[5,4],[6,3.5],[8,5],[9,4],[11,6],[12,5],[14,6.5],[15,5.5],[17,7],[19,6],[21,8],[22,7.5],[24,8],[26,9],[28,8.5],[30,10],[31,9],[33,11],[35,10.5],[36,12],[38,11],[40,12]];
const lineDraw=(a,fill)=>(cv,Wd,Hd,Y)=>{let py=null;resample(a,Wd).forEach((v,x)=>{const y=Y(v,Hd);for(let k=fill?y:Math.min(py==null?y:py,y);k<=(fill?Hd-1:Math.max(py==null?y:py,y));k++)cv.set(x,k);py=y})};
const scatterDraw=(cv,Wd,Hd)=>PTS.forEach(([x,y])=>{const px=(x-1)/39*(Wd-2),py=(12-y)/10*(Hd-2);[[0,0],[1,0],[0,1],[1,1]].forEach(([a,b])=>cv.set(px+a,py+b))});
// donut: a braille ring, an arc per part; mono has no colour to tell arcs apart, so it is a 100% stacked bar
const TIME=[['test',62],['build',21],['deploy',11],['lint',6]],DC=['ac','lv','ch','at'];
function donut(W,M,o={}){const leg=(i,c)=>[[M?PAT[i]:'■',o.dim?'dd':c],[' '+ps(TIME[i][0],8),'d'],[pr(TIME[i][1]+'%',4),o.dim?'dd':'i']];
 if(M){const bw=Math.min(40,W-4);let cum=0,prev=0;const bar=TIME.map(([,v],i)=>{cum+=v;const e=Math.round(cum/100*bw),s=[PAT[i].repeat(e-prev),'i'];prev=e;return s});return[[sp(2),...bar],[],...TIME.map((_,i)=>[sp(2),...leg(i)])]}
 const cv=canvas(12,6),c=11.5;let cum=0;const edge=TIME.map(([,v])=>(cum+=v)/100);
 for(let y=0;y<24;y++)for(let x=0;x<24;x++){const d=Math.hypot(x-c,y-c);if(d>11.9||d<7.4)continue;const a=(Math.atan2(x-c,c-y)/(2*Math.PI)+1)%1;cv.set(x,y,o.dim?'dd':DC[edge.findIndex(e=>a<e)])}
 return Array.from({length:6},(_,r)=>[sp(2),...cv.row(r,'dd'),...(r>0&&r<5?[sp(3),...leg(r-1,DC[r-1])]:[])])}
// gauges: block eighths against a ░ track, and a thin line gauge ━━──; value columns right-aligned
function gauges(W,M,o={}){const bw=Math.min(40,W-2-2-13-2-4),f=1240/2000*bw,full=Math.floor(f),e=Math.round((f-full)*8),k=Math.round(.38*bw),c=o.dim?'dd':'ac',vc=o.dim?'dd':'b';
 return[[sp(2),['CI minutes, this month','i']],[sp(2),['█'.repeat(full)+(e?E8[e]:''),c],['░'.repeat(bw-full-(e?1:0)),'dd'],sp(2),[pr('1,240 / 2,000',13),'i'],sp(2),[pr('62%',4),vc]],[],
  [sp(2),['Error budget used, 30 days','i']],[sp(2),['━'.repeat(k),o.dim?'dd':'at'],['─'.repeat(bw-k),'dd'],sp(2+13+2),[pr('38%',4),vc]]]}
const SPARKS=[['p95 latency',P95,'210','ms'],['p50 latency',[60,70,65,90,140,180,150,110,95,85],'85','ms'],['5xx a minute',[0,0,1,0,3,7,4,1,0,0],'0','']];
const sparks=(o={})=>SPARKS.map(([l,a,v,u])=>[sp(2),[ps(l,14),'i'],[spark(a),o.dim?'dd':'ac'],sp(2),[pr(v,4),o.dim?'dd':'b'],[' '+ps(u,2),'d']]);

/* ---- raster: packed colours, two pixels a cell (▀: top in front, bottom behind), {html,w:1} each.
   Two rows share a cell row: the top one is labelled on the left (▀), the bottom one on the right (▄).
   Mono has no colour to split a cell with: one pixel a cell, its legend step as a pattern. ---- */
const pix=(top,bot,o)=>({w:1,html:'<i style="display:inline-block;width:1ch;height:16px;vertical-align:top;background:linear-gradient('+top+' 50%,'+bot+' 50%)'+(o.dim?';opacity:.35':'')+'"></i>'});
const swatch=(c,o)=>({w:1,html:'<i style="display:inline-block;width:1ch;height:16px;vertical-align:top;box-sizing:border-box;padding:4px 0;background:'+c+' content-box'+(o.dim?';opacity:.35':'')+'"></i>'});
const lcg=s=>()=>(s=(s*1103515245+12345)%2147483648)/2147483648;
const FAIL=[[0,1,0,2,1,3,2,0,1,4,3,2,5,3],[0,0,1,0,0,1,2,1,0,1,2,1,1,2],[0,0,0,1,0,0,0,1,0,0,3,0,1,0],[0,0,0,0,0,0,1,0,0,0,0,0,0,1],[1,0,0,0,0,0,0,0,0,0,0,0,0,0],[0,0,1,0,0,0,0,0,2,0,0,0,0,0],[0,0,0,0,0,0,0,0,0,0,0,0,0,0],[0,0,0,0,1,0,0,0,0,0,0,0,0,0]];
const step=n=>n>=5?4:n>=3?3:n;
const R_HEAT={w:14,h:8,lev:(r,c)=>step(FAIL[r][c]),pal:['#2b2f36','#5d3a42','#8b4652','#b85664','#e06c7a'],legend:['0','1','2','3–4','5+'],rows:['webhooks','checkout','auth','search','billing','sync','export','admin'],cols:['Oct 18','Oct 31']};
const CAL=(()=>{const rnd=lcg(41),m=[];for(let d=0;d<7;d++){m.push([]);for(let w=0;w<12;w++){const r=rnd();m[d].push(d>4?(r<.8?0:1):r<.15?0:r<.45?1:r<.75?2:r<.93?3:4)}}return m})();
const R_CAL={w:12,h:7,lev:(r,c)=>CAL[r][c],pal:['#24272c','#1f4d33','#2e7047','#3f9a5f','#57c98a'],legend:['0','1','2','3','4+'],rows:['Mon','Tue','Wed','Thu','Fri','Sat','Sun'],cols:['Aug','Oct']};
// a 32 × 20 thumbnail of the checkout page: header, order lines, card fields, the greyed Pay button
const THUMB=(()=>{const m=Array.from({length:20},(_,y)=>Array.from({length:32},()=>y<3?0:1)),f=(x0,x1,y0,y1,v)=>{for(let y=y0;y<=y1;y++)for(let x=x0;x<=x1;x++)m[y][x]=v};
 f(2,9,1,1,2);f(2,9,4,4,0);f(2,12,6,6,3);f(15,17,6,6,3);f(2,13,8,8,3);f(15,17,8,8,3);f(2,17,11,11,4);f(2,6,13,13,0);f(14,17,13,13,0);
 f(20,25,4,4,0);f(20,29,6,7,5);f(20,24,9,10,5);f(26,29,9,10,5);f(20,29,13,15,6);f(23,26,14,14,3);return m})();
const R_THUMB={w:32,h:20,lev:(r,c)=>THUMB[r][c],pal:['#1d2330','#f5f6f8','#8b93a0','#9aa1ab','#d8dce2','#ffffff','#cfd4db']};
function raster(R,W,M,o={}){const on=(r,c)=>o.sel&&o.sel[0]===r&&(c==null||o.sel[1]===c),lc=r=>on(r)?'b':o.dim?'dd':'d',L=R.rows?12:2,out=[];
 if(M){const lw=R.rows?10:2,lum=[4,0,2,2,1,0,1];out.push(...(R.cols?[fit([sp(lw),[R.cols[0],'d'],sp(R.w*2-R.cols[0].length-R.cols[1].length),[R.cols[1],'d']],W)]:[]));
  for(let r=0;r<R.h;r++)out.push([[R.rows?ps(R.rows[r],lw):sp(lw)[0],on(r)?'b sel':lc(r)],...Array.from({length:R.w},(_,c)=>{const v=R.lev(r,c),gl=R.legend?' ░▒▓█'[v]||'·':PAT[lum[v]];return[(v===0&&R.legend?'·':gl)+(on(r,c)?'◂':' '),on(r,c)?'b':o.dim?'dd':'i']})]);
  if(R.legend)out.push(fit([sp(lw),[R.legend.map((l,i)=>(i?' ░▒▓█'[i]:'·')+' '+l).join('  '),'d']],W));return out}
 if(R.cols)out.push(fit([sp(L),[R.cols[0],'d'],sp(R.w-R.cols[0].length-R.cols[1].length),[R.cols[1],'d']],W));
 const col=(r,c)=>r>=R.h?'transparent':on(r,c)?'var(--accent-ink)':R.pal[o.zero?0:R.lev(r,c)];
 for(let r=0;r<R.h;r+=2){const cells=Array.from({length:R.w},(_,c)=>pix(col(r,c),col(r+1,c),o));
  out.push(R.rows?[['▀ ','dd'],[ps(R.rows[r],8),lc(r)],sp(2),...cells,...(R.rows[r+1]?[sp(2),['▄ ','dd'],[R.rows[r+1],lc(r+1)]]:[])]:[sp(L),...cells])}
 if(R.legend)out.push([sp(L),...R.legend.flatMap((l,i)=>[swatch(R.pal[i],o),[' '+l+(i<R.legend.length-1?'  ':''),'d']])]);return out}

/* ---- image: the sender's inline data, drawn here as what it shows ---- */
const PIC='<div style="height:100%;box-sizing:border-box;overflow:hidden;border-radius:3px;background:#f5f6f8;color:#1d2330;font:500 7px/1.25 Inter,var(--font-ui),sans-serif;letter-spacing:0">'
 +'<div style="height:17px;display:flex;align-items:center;gap:6px;padding:0 9px;background:#1d2330;color:#fff;font-weight:600">northwind<span style="margin-left:auto;opacity:.55;font-weight:500">Checkout</span></div>'
 +'<div style="display:flex;gap:10px;padding:10px 10px 0">'
 +'<div style="flex:1.25"><div style="font-size:9px;font-weight:600;margin-bottom:7px">Your order</div>'
 +'<div style="display:flex;justify-content:space-between;margin-bottom:4px"><span>Retry kit × 1</span><span>$32.00</span></div>'
 +'<div style="display:flex;justify-content:space-between;margin-bottom:4px"><span>Webhook relay × 1</span><span>$12.00</span></div>'
 +'<div style="display:flex;justify-content:space-between;color:#6b7380"><span>Shipping</span><span>$4.00</span></div>'
 +'<div style="height:1px;background:#d8dce2;margin:7px 0"></div><div style="display:flex;justify-content:space-between;font-weight:600"><span>Total</span><span>$48.00</span></div></div>'
 +'<div style="flex:1"><div style="font-size:9px;font-weight:600;margin-bottom:7px">Payment</div>'
 +'<div style="height:13px;border:1px solid #c9ced6;border-radius:2px;background:#fff;margin-bottom:4px;padding:0 4px;display:flex;align-items:center;color:#9aa1ab">Card number</div>'
 +'<div style="display:flex;gap:4px"><div style="flex:1;height:13px;border:1px solid #c9ced6;border-radius:2px;background:#fff"></div><div style="flex:1;height:13px;border:1px solid #c9ced6;border-radius:2px;background:#fff"></div></div>'
 +'<div style="margin-top:9px;height:19px;border-radius:3px;background:#cfd4db;color:#8b939e;display:flex;align-items:center;justify-content:center;font-size:8px;font-weight:600">Pay $48.00</div></div></div></div>';
const IW=32,IH=10; // w × h = 1280 × 800 px at 8 × 16 px a cell
const picture=sl=>({blk:{w:IW,h:IH,html:'<div style="height:100%;'+(sl?'box-shadow:0 0 0 1px var(--accent-ink);border-radius:3px;':'')+'">'+PIC+'</div>'},lines:[]});
const caption=(W,sl)=>{const l=fit([[IMG.title,sl?'b':'d'],[' · '+IMG.dims+' · '+IMG.size,'d']],W);return sl?sel(l):l};
const altRows=(W,M,d)=>[fit([g(M,'▧','image','d'),[' '+IMG.title+(W<60?'':' · '+IMG.dims)+' · '+IMG.size,'d']],W),...para([sp(2)],IMG.alt,W,d?'dd':'i')];
const reserve=(inner,W,c)=>{const n=IH-2-inner.length,a=n>>1;return box([...blank(a),...inner,...blank(n-a)],Math.min(W,IW),{c:c||'dd'})};
// four 32 × 32 px avatars, each its own image node, captioned with its title
const AV=[['MA','#a78bfa','maya'],['SB','#3fb6c4','sam'],['LK','#d9a441','lee'],['AN','#57c98a','ana']];
const avatars={blk:{w:22,h:2,html:'<div style="display:flex;gap:16px;height:100%;align-items:center">'+AV.map(([t,c])=>'<div style="width:32px;height:32px;flex:none;border-radius:50%;background:'+c+';color:#0d0e10;font:600 11px/32px Inter,var(--font-ui),sans-serif;text-align:center;letter-spacing:0">'+t+'</div>').join('')+'</div>'},lines:[]};

/* ---- the layout every chrome figure and screen shares (one helper, so no board lays it out its own way):
   a thread column (banner, thread, band, dock, input) beside an optional pane column that runs from the
   top row down to the footer, and the footer under both at full width.
   o: { thread: w => lines, band, dock, input: w => rows, pane: { w, left, focus, rows: iw => lines }, H } ---- */
const SEG=[['ci-watch · ','d'],['CI 2/4','i']];
// the footer (L1·11) with ci-watch's segment after the model: one row from 64 cols, two below; hints drop first
function footer(W,M,hint){const badge=M?['[accept-edits]','b']:['⏵⏵ accept edits','ac'],tok=['41.2k · $0.46','d'],m=['claude-opus-4.1','d2'],H=hint||'? keys|/ commands';
 if(W>=64){const right=[tok,sp(2),m,sp(2),...SEG];return[lr([badge,sp(2),...keys(H,W-len([badge])-2-len(right)-2)],right,W,true)]}
 return[fit([badge,sp(2),...keys(H,W-len([badge])-2)],W),W>=49?lr([tok],[...SEG,sp(2),m],W,true):lr(SEG,[m],W,true)]}
function frame(W,M,o){const P=o.pane?o.pane.w:0,tw=P?W-P-1:W,iw=P-2;
 const below=[...(o.band?o.band(tw):[]),...(o.dock?o.dock(tw):[]),...(o.input?o.input(tw):[])],foot=footer(W,M,o.hint);
 const src=[];T.soft(()=>o.thread?o.thread(tw):[]).flatMap(l=>Array.isArray(l)?T.flow(l,tw):[l]).forEach(l=>{src.push(l);if(l.blk&&l.blk.h)for(let i=1;i<l.blk.h;i++)src.push({skip:1})});
 const pn=o.pane?T.soft(()=>o.pane.rows(iw)):[],n=o.H?o.H-foot.length-below.length:Math.max(src.length,pn.length-below.length);
 const view=src.length>n?src.slice(src.length-n):o.H?[...src,...blank(n-src.length)]:[...blank(n-src.length),...src];
 for(let k=0;view[k]&&view[k].skip;k++)view[k]=[]; // a banner scrolled half off leaves its rows blank
 const col=[...view,...below];if(!P)return[...col.map(l=>l.skip||l.blk?l:cut(l,W)),...foot];
 const bar=[o.pane.focus?'┃':'│',o.pane.focus?'ac':'dd'],side=i=>{const c=cut(pn[i]||[],iw);return o.pane.left?[...c,sp(1),bar]:[bar,sp(1),...c]};
 // shortcut: a block row (the banner's mark) only beside a right pane; no board puts one beside a left pane
 return[...col.map((l,i)=>l.skip?l:l.blk?{blk:l.blk,lines:l.lines.map((x,j)=>[...cut(x,tw-l.blk.w),sp(1),...side(i+j)])}:o.pane.left?[...side(i),sp(1),...cut(l,tw)]:[...cut(l,tw),sp(1),...side(i)]),...foot]}
const pushed=(w,M)=>[...user('push the retry branch and watch CI',w),[],...tool('Bash','git push origin '+BR,w,M,{dur:'1.2s'}),...res('3 commits · CI started',w),[],...prose('Pushed. ci-watch is following the run.',w)];
const later=(w,M)=>[...user('pin the clock in retry.test.ts and rerun',w),[],...tool('Update','test/webhooks/retry.test.ts',w,M,{dur:'0.4s'}),...res('Updated with +4 −1',w),[],...prose('Pinned. 20/20 webhook tests pass locally; CI is 12 minutes into its run.',w)];
const inBox=(M,f)=>w=>T.r('input',{focus:f?1:0,...(w<60?{ph:'Ask anything · / commands'}:{})},w,M).slice(0,-1); // the box, without its hint row
const pw=W=>Math.round(W/4); // open: the 25% default
const fitW=W=>Math.min(Math.round(W/2),Math.max(CIT.length+2,...JOBS.map(([s,n,t])=>2+n.length+1+t.length))+2);
const folds=W=>pw(W)<18||W-pw(W)<40;
// a pane's rows: title and ✕, owner · lifetime, a note or a blank, then its body
const paneRows=o=>iw=>[lr([[tr(o.title,iw-2),o.dim?'d':'b']],[['✕','dd']],iw,true),own(o.owner,o.life).concat(o.extra||[]),...(o.note?o.note(iw):[[]]),...o.body(iw)];
const ciPane=(o={})=>({title:CIT,owner:'ci-watch',life:'config',...o,body:o.body||(w=>JOBS.map(j=>job(j,w,o.dim)))});

/* ---- band rows: owner in a fixed left column, a one-row body, lifetime right-aligned at the column's edge ---- */
const pbar=(v,w,M)=>{const k=Math.round(v/100*w);return M?[['█'.repeat(k)+'░'.repeat(w-k),'i']]:[['━'.repeat(k),'ac'],['━'.repeat(w-k),'dd']]};
const BAND={
 ci:{owner:'ci-watch',life:'config',body:()=>[[JG.run[0],'lv'],[' e2e running 4:05','i'],[' · CI 2/4','d']]},
 deploy:{owner:'deploy-bot',life:'session',body:(w,M)=>{const bw=Math.min(24,w-20);return lr([['staging deploy','i'],...(bw>=4?[sp(2),...pbar(62,bw,M)]:[])],[['62%','b']],w,true)}},
 spark:{owner:'agent',life:'session',body:w=>lr([['p95 latency  ','i'],[spark(P95),'ac']],[['210','b'],[' ms','d']],w,true)},
 chips:{owner:'pr-bot',life:'session',body:(w,M)=>[chip('#482',M),sp(1),chip('review requested',M),sp(1),chip('2 approvals',M)]},
 fold:{owner:'ci-watch',life:'config',body:()=>[['▸ ','d'],[CIT,'i'],[' · 2/4','d']]}};
function band(rows,W,M,o={}){const ow=Math.max(...rows.map(r=>r.owner.length)),iw=W-ow-2-2-7;
 return rows.map((r,i)=>{const l=[[ps(r.owner,ow),'d'],sp(2),...cut(r.body(iw,M),iw),sp(2),[pr(r.life,7),'d']];return o.sel===i?sel(l):l})}

/* L1·12 pane */
def({id:'pane',list:1,no:'31',name:'Pane',grp:C1,
desc:'pane.left or pane.right: a column of layout that runs from the top row down to the footer, beside the thread column. Placed surfaces (any Tier 2 node) stack in it. Its head: title, ✕, owner (an extension id, or agent) and lifetime (config is kept, session lasts this session).',
vs:'Pi extensions draw their own widgets in code. An Orrery extension never draws (decision 0085): it places a surface, the host declares where and the client draws it with its own elements, always labelled with who placed it and for how long.',
node:['layout',{'panes.left':'Placed[], stacked in arrival order','panes.right':'Placed[]','Placed':PLACED,'panes.width':'"25%" | "fit" | cols (resized), a [ui.layout] key · open','panes.fold':'into one dock.band row when narrow · open'}],
base:{},
fn:(p,W,M)=>{const input=inBox(M,!p.focus);
 if(p.v==='narrow'||folds(W))return frame(W,M,{thread:w=>[...user('push the retry branch and watch CI',w),[],...prose('Pushed. ci-watch is following the run.',w),[]],band:w=>band([BAND.fold],w,M),input});
 const agent=w=>[...user('which tests flake on this branch?',w),[],...tool('Bash','gh run list -b '+BR+' -L 20',w,M,{dur:'0.9s'}),...res('20 runs · 4 tests flaked',w),[],...prose('webhooks.retry flaked 7 times in 20 runs.',w)];
 if(p.left)return frame(W,M,{thread:agent,input,pane:{w:pw(W),left:1,rows:paneRows({title:'Flaky tests, last 20 runs',owner:'agent',life:'session',body:w=>bars(FLAKY,w)})}});
 if(p.v==='notes')return frame(W,M,{thread:agent,input,pane:{w:pw(W),left:1,rows:paneRows({title:'Notes',owner:'agent',life:'session',body:w=>[[['# ','dd'],['Retry plan','b']],[['• ','d'],['pin the clock','i']],[['• ','d'],['rerun e2e on CI','i']],[['• ','d'],['watch p95','i']],[],[['withRetry()',M?'i':'code'],[' 5×','d']]]})}});
 if(p.v==='log')return frame(W,M,{thread:w=>pushed(w,M),input,pane:{w:pw(W),rows:paneRows({title:'e2e · live log',owner:'ci-watch',life:'session',body:w=>[[['› ','d'],['vitest run e2e','d2']],[['✓ ','ok'],['signature (6)','d2']],[['✓ ','ok'],['stripe (9)','d2']],[['› ','d'],['checkout.e2e','d2']],[sp(2),['waiting :3000','d']],[sp(2),spin('lv'),[' 4:05','lv'],[' ','cur']]]})}});
 if(p.v==='table')return frame(W,M,{thread:w=>pushed(w,M),input,pane:{w:pw(W),rows:paneRows({title:'Flaky tests',owner:'ci-watch',life:'config',body:w=>table([{h:'test',w:14,flex:1},{h:'n',w:2,a:'r'}],FLAKY.map(([t,n])=>[t,String(n)]),w,{lead:0})})}});
 const Pw=p.w==='fit'?fitW(W):p.w||pw(W),stop=p.v==='err';
 const pane=ciPane({dim:stop,extra:p.w>0?[[' · '+p.w+' cols','at']]:null,note:stop?w=>[...err('ci-watch stopped',w,M),...para([sp(2)],'/ext restart ci-watch',w,'d')]:null,
  body:p.v==='load'?w=>[[spin('lv'),[' ci-watch starting','d']]]:p.sel!=null?w=>JOBS.map((j,i)=>i===p.sel?sel(job(j,w)):job(j,w)):null});
 return frame(W,M,{thread:w=>(p.v==='stale'?later:pushed)(w,M),input,pane:{w:Pw,focus:p.focus,rows:paneRows(pane)}})},
st:[['default',{},'—','25% of the terminal (20 of 80 cols), from the top row down to the footer; the input ends at its rule. At 40 cols that is 10: it folds into one band row (open, see narrow collapse).'],
['focused',{focus:1,sel:2},'esc close|F6 next','F6 moves focus in: the rule turns heavy and accent, a row is selected. Esc or ✕ (x, Delete) dismisses it for this session only (decision 0088); F6 past the last surface returns to the input without closing.'],
['loading',{v:'load'},'—','ci-watch\'s manifest declares this placement, so the host draws it at once, loading, before ci-watch is up (decision 0088 §5).'],
['empty',null,'','A placement with nothing in it is not drawn: no pane, the thread keeps the full width (plan 41).'],
['error',{v:'err'},'/ext restart','ci-watch crashed: what it placed stays, marked stopped, dimmed, with the fix (decision 0089).'],
['disabled',null,'','An overlay has focus: the pane dims with the thread and takes no keys.'],
['left · agent',{left:1},'—','The agent places its chart in pane.left for this session. Narrower than label + bar, each label sits over its bar.',{tag:'variant'}],
['body · live log',{v:'log'},'—','A stream body: the newest lines, live; the pane keeps its own scroll.',{tag:'variant'}],
['body · notes',{v:'notes'},'—','A markdown body: the agent\'s notes for this session.',{tag:'variant'}],
['body · table',{v:'table'},'—','A table body: columns drop and truncate to the pane\'s width, as table always does.',{tag:'variant'}],
['width · 25%',{},'—','Fixed share: predictable, but a long row truncates (✗ preview-…).',{tag:'open'}],
['width · fit content',{w:'fit'},'—','As wide as its widest row (26 cols here), at most half the terminal.',{tag:'open'}],
['width · resized',{w:32,focus:1},'TBD','The person sets the width; it is written as a [ui.layout] key (decision 0087), so the file alone reproduces it. Resize keys are open.',{tag:'open'}],
['narrow collapse',{v:'narrow'},'—','Under 18 cols for the pane or 40 for the thread, the pane folds into one dock.band row: owner, ▸, title, summary.',{tag:'open',figs:[[60,0]]}],
['stale',{v:'stale'},'—','Were ci-watch not resident, idle parking would freeze its pane without a mark: e2e still reads 4:05 while the thread moved on. So extensions that show UI are resident (decision 0089).',{tag:'variant'}]]});

/* L1·13 band */
def({id:'band',list:1,no:'32',name:'Band',grp:C1,
desc:'band: rows of dock in the thread column, under the dock and right above the input, one per placed surface: owner in a fixed left column, a one-row body (progress, a status line, a sparkline, chips), lifetime right-aligned at the column\'s edge. The thread gives up the rows, so the input never moves.',
vs:'Pi extensions draw widgets above or below the editor in code. A band row is a placement: the host declares it, the client draws it, and its owner is always named, so a stuck row says who to ask.',
node:['dock',{'band':'Placed[], one row each, stacked in arrival order','Placed':PLACED,'band.max':'rows shown, host-set (3 here); the rest fold into "+N more" · open','band.folded':'boolean · keys TBD'}],
base:{},
fn:(p,W,M)=>{const thread=w=>[...tool('Bash','git push origin '+BR,w,M,{dur:'1.2s'}),...res('3 commits · CI started',w),[],...prose('Pushed. CI and the staging deploy run in the band below.',w),[]];
 const stopped={...BAND.ci,body:w=>lr(BAND.ci.body().map(s=>[s[0],'dd']),[g(M,'✗','error','er'),[' stopped · /ext restart ci-watch','er']],w,true)};
 const rows=p.v==='load'?[BAND.ci,{...BAND.deploy,body:()=>[spin('lv'),[' deploy-bot starting','d']]}]:p.v==='err'?[stopped,BAND.deploy]:p.v==='spark'?[BAND.ci,BAND.spark]:p.v==='chips'?[BAND.deploy,BAND.chips]:p.v==='over'?[BAND.ci,BAND.deploy,BAND.chips]:[BAND.ci,BAND.deploy];
 const b=w=>p.v==='fold'?[fit([['▸ ','d'],['2 rows · ','d'],['ci-watch','d'],[' e2e 4:05','i'],['  ·  ','dd'],['deploy-bot','d'],[' staging 62%','i']],w)]:[...band(rows,w,M,{sel:p.sel}),...(p.v==='over'?[fit([['+2 more · ','d'],['/ui','b'],[' lists every placement','d']],w)]:[])];
 return frame(W,M,{thread,band:b,input:inBox(M,p.sel==null)})},
st:[['default',{},'—','A status line with a glyph (ci-watch) and progress (deploy-bot). At 40 cols the progress bar drops first; owner and lifetime stay.'],
['focused',{sel:1},'esc close|F6 next','F6 reaches a row after the panes; Esc dismisses it for this session only, F6 past the last returns to the input.'],
['loading',{v:'load'},'—','A declared row is drawn at once, loading, in its owner\'s name; its body follows when deploy-bot is up.'],
['empty',null,'','Nothing placed in the band: zero rows, the input sits right under the thread.'],
['error',{v:'err'},'/ext restart','ci-watch crashed: its row stays, dimmed, with the fix (decision 0089).'],
['disabled',null,'','An overlay has focus: band rows dim with the thread.'],
['sparkline row',{v:'spark'},'—','The agent keeps p95 in view for this session; the value sits right-aligned in the row.',{tag:'variant'}],
['chips row',{v:'chips'},'—','Chips: tinted cells in colour, [brackets] in mono, the same width.',{tag:'variant'}],
['collapsed',{v:'fold'},'TBD','Folded to one row by the person (keys open): every owner still named.',{tag:'variant'}],
['overflow',{v:'over'},'/ui','More rows than the host shows (3 here): the rest fold into one line that says how many (decision 0087).',{tag:'variant'}]]});

/* L1·28 chart */
def({id:'chart',list:1,no:'28',name:'chart',grp:C2,
desc:'Nine kinds. A terminal draws bars, columns, sparklines and gauges in block eighths, and line, area, scatter and the donut ring in braille (2 × 4 dots a cell). Values sit right-aligned in their own column. Without colour, patterns (░▒▓█) and glyphs carry the parts. Text form: its values.',
vs:'Agent CLIs print charts as ASCII art in markdown, which wraps into noise at 40 cols. A chart node carries numbers, so it is redrawn at any width, and with every value printed mono loses nothing.',
node:['chart',{kind:'"bars" | "columns" | "stacked" | "line" | "area" | "scatter" | "sparkline" | "donut" | "gauge"',title:'string?',unit:'string?',series:'{ label, values: number[] }[] (scatter: x, y pairs)',labels:'string[]? (one per value)'}],
base:{},
fn:(p,W,M)=>{const hd=(t,c)=>fit([[t,c||'b']],W),o={dim:p.v==='dis'};
 const V={cols:()=>[hd('CI runs per day, this week'),...columns([['Mon',14],['Tue',18],['Wed',11],['Thu',22],['Fri',16],['Sat',4],['Sun',3]])],
  hist:()=>[hd('e2e duration, last 50 runs'),...columns([['2m',4],['3m',12],['4m',19],['5m',10],['6m',4],['7m',1]],{cw:4,gap:1})],
  stack:()=>[hd('Runs by outcome, this week'),...stacked([['Mon',[12,2,0]],['Tue',[14,3,1]],['Wed',[8,2,1]],['Thu',[17,4,1]],['Fri',[12,3,1]]],W,M,0)],
  pct:()=>[hd('Outcome share by suite, last 20 runs'),...stacked([['webhooks',[11,7,2]],['checkout',[15,4,1]],['auth',[18,2,0]],['search',[19,1,0]]],W,M,1)],
  line:()=>plot(W,6,800,1300,lineDraw(RPM),{title:'Requests/min, last hour',right:'now 940',x:['−60m','now']}),
  area:()=>plot(W,5,0,40,lineDraw(BACKLOG,1),{title:'Webhook backlog, last hour',right:'now 1',x:['−60m','now']}),
  scatter:()=>plot(W,6,2,12,scatterDraw,{title:'Test minutes by files changed, last 24 runs',x:['1 file','40 files']}),
  spark:()=>[hd('Webhook handler, last 10 minutes'),...sparks()],
  donut:()=>[hd('Where CI time goes, this week'),...donut(W,M)],
  gauge:()=>gauges(W,M),
  mono:()=>[hd('Runs by outcome, this week'),...stacked([['Mon',[12,2,0]],['Tue',[14,3,1]],['Wed',[8,2,1]]],W,M,0),[],hd('Where CI time goes, this week'),...donut(W,M)]};
 if(V[p.v])return V[p.v]();
 if(p.v==='empty')return[hd('Flaky tests, last 20 runs'),[sp(2),['no flaky tests in the last 20 runs','d']]];
 if(p.v==='load')return[hd('Flaky tests, last 20 runs'),...bars(FLAKY.slice(0,2),W),[sp(2),spin('ac'),[' reading run 14 of 20','d']]];
 if(p.v==='err')return[hd('Flaky tests, last 20 runs','d'),...err('Refused: series[0].values[1] is "n/a", not a number. The sender got the same error.',W,M)];
 const out=[hd('Flaky tests, last 20 runs',o.dim?'d':'b'),...bars(FLAKY,W,{sel:p.sel,...o})];
 if(p.sel!=null)out.push([sp(2),['webhooks.retry · 7 of 20 runs flaked (35%)','d']]);return out},
st:[['default',{},'—','bars: one value per label, in eighths of a cell.'],
['focused',{sel:0},'↑↓ bar|c copy values','The selected bar says what its value means.'],
['loading',{v:'load'},'esc stop','The sender replaces it in place as runs are read; the scale follows the largest value so far.'],
['empty',{v:'empty'},'—'],
['error',{v:'err'},'—','The host checks props when it is sent and refuses, naming the path that failed (decision 0088): nothing is guessed.'],
['disabled',{v:'dis'},'—','Dim when its turn is rewound; the values keep their column.'],
['columns',{v:'cols'},'—','Upright, in eighths; each label and value right-aligned under its column.',{tag:'variant'}],
['histogram',{v:'hist'},'—','A histogram is columns over bins.',{tag:'variant'}],
['stacked',{v:'stack'},'—','Parts of a whole per label, to one scale; each part\'s value in its own column.',{tag:'variant'}],
['stacked · 100%',{v:'pct'},'—','Every bar the full width; the columns give shares.',{tag:'variant'}],
['line',{v:'line'},'—','Braille: two dots across, four down, per cell.',{tag:'variant'}],
['area',{v:'area'},'—','A line filled to its axis, in braille.',{tag:'variant'}],
['scatter',{v:'scatter'},'—','values read as x, y pairs; each point a 2 × 2 dot.',{tag:'variant'}],
['sparkline',{v:'spark'},'—','One series a row, no axes; the last value right-aligned.',{tag:'variant'}],
['donut',{v:'donut'},'—','A braille ring with an arc per part; the legend carries the values. Mono draws a 100% stacked bar.',{tag:'variant'}],
['gauge',{v:'gauge'},'—','One value against its maximum: eighths over a ░ track, or a thin line gauge.',{tag:'variant'}],
['mono-safe',{v:'mono'},'—','No colour: patterns tell the parts apart and every value is printed (decision 0090 §5).',{tag:'variant',figs:[[80,1]]}]]});

/* L1·29 raster */
def({id:'raster',list:1,no:'29',name:'raster',grp:C2,
desc:'A grid of packed colours, drawn as half-blocks: two pixels a cell, so a pixel reads square. With labels, two rows share a cell row: the top one is labelled left (▀), the bottom one right (▄). Mono: one pixel a cell, each legend step a pattern. Text form: alt.',
vs:'Agent CLIs answer "which suites fail, and when" with a table or an emoji grid that breaks alignment. A raster keeps one pixel per value at a fixed width, and its legend keeps it exact without colour.',
node:['raster',{w:'number (pixels)',h:'number (pixels)',cells:'packed colours, w × h, row-major',labels:'{ rows: string[], cols: string[] }?',legend:'{ colour, label }[]?',alt:'string (required: the text form)',cap:'w × h ≤ 64 × 32, proposed here · open (decision 0090)'}],
base:{},
fn:(p,W,M)=>{if(p.v==='err')return err('Refused: cells holds 98 colours, w × h is 14 × 8 = 112. The sender got the same error.',W,M);
 if(p.v==='cal')return raster(R_CAL,W,M);
 if(p.v==='thumb')return raster(R_THUMB,W,M);
 const out=raster(R_HEAT,W,M,{sel:p.v==='sel'?[0,12]:null,zero:p.v==='empty',dim:p.v==='dis'}),x=M?10:12;
 if(p.v==='sel')out.push([sp(x),['webhooks · Oct 30 · 5+','i']]);
 return p.v==='dis'?out.map(dim):out},
st:[['default',{},'—','A heatmap with labels: 14 × 8 pixels is 14 cells by 4 rows, and fits 40 cols. alt: "Test failures, 14 days × 8 suites".'],
['focused',{v:'sel'},'←→↑↓ pixel|c copy alt','The cursor pixel takes the accent; its row, column and legend step read out underneath.'],
['loading',null,'','A raster arrives whole and draws in one frame; an update with the same id replaces it in place.'],
['empty',{v:'empty'},'—','Every pixel the legend\'s first colour. A grid with no cells is refused when it is sent.'],
['error',{v:'err'},'—','The host checks props when it is sent: a short grid is refused, naming the path, never padded.'],
['disabled',{v:'dis'},'—','Dim when its turn is rewound.'],
['calendar',{v:'cal'},'—','Weeks × days: 12 × 7 deploys a day, one column a week.',{tag:'variant'}],
['thumbnail',{v:'thumb'},'—','A 32 × 20 pixel picture with no labels or legend: 32 cells by 10 rows. alt: "Checkout page, thumbnail".',{tag:'variant'}]]});

/* L1·30 image */
def({id:'image',list:1,no:'30',name:'image',grp:C2,
desc:'Inline data, never a path: drawn where the terminal has an image protocol (Kitty, iTerm2, Sixel) in a box of cells sized from w × h, its title as the caption. Elsewhere, and under NO_COLOR as the banner\'s mark is, its alt text, which is required and is its text form. Over 5 MB: refused.',
vs:'Agent CLIs that read images do not show them back. Orrery draws the picture in place, reserves its rows before the data decodes, and keeps alt text, so the thread reads the same on a terminal that cannot draw it.',
node:['image',{mime:'string ("image/png", …)',data:'base64, inline only, ≤ 5 MB (decision 0050)',alt:'string (required: the text form)',title:'string? (the caption)',w:'px? (sizes the box before the data decodes)',h:'px?'}],
base:{},
fn:(p,W,M)=>{if(M||p.v==='alt')return[...altRows(W,M),...(p.v==='alt'?[[sp(2),['this terminal shows no images (SSH, tmux without passthrough)','d']]]:[])];
 if(p.v==='dis')return altRows(W,M,1).map(dim);
 if(p.v==='load')return[...reserve([center([spin('ac'),[' decoding 214 KB','d']],IW-4)],W),caption(W)];
 if(p.v==='err')return[...reserve([center([g(M,'✗','error','er'),[' cannot decode','er']],IW-4)],W,'er'),...para([sp(2)],IMG.alt,W,'i'),fit([sp(2),['the data is not a whole image/png: alt stands in','d']],W)];
 if(p.v==='refused')return[fit([g(M,'✗','refused','er'),[' image refused · '+IMG.title+' is 7.2 MB, over the 5 MB limit','er']],W),...para([sp(2)],'Nothing was drawn and the agent got the same error. Ask it for a smaller image.',W,'d')];
 if(p.v==='row')return[fit([['Reviewers on #482','d']],W),avatars,fit(AV.map(([,,n])=>[ps(n,6),'d']),W)];
 return[picture(p.v==='sel'),caption(W,p.v==='sel')]},
st:[['default',{},'—','A screenshot: 10 rows × 32 cols for 1280 × 800. Mono draws alt, as the banner draws no mark.'],
['focused',{v:'sel'},'o open in viewer|c copy alt'],
['loading',{v:'load'},'esc stop','The box is sized from w × h before the data decodes, so the thread does not jump.'],
['empty',null,'','An image always carries data; one without is refused when it is sent.'],
['error',{v:'err'},'—','Data that does not decode: the box stays, alt says what it was.'],
['disabled',{v:'dis'},'—','Rewound: a terminal cannot dim a picture, so it shrinks to its alt line, dim.'],
['small images',{v:'row'},'—','Four 32 × 32 px avatars, each its own image, 4 cols × 2 rows, title under it.',{tag:'variant'}],
['alt-only',{v:'alt'},'c copy alt','No image protocol: the person sees alt (decision 0090).',{tag:'variant'}],
['refused',{v:'refused'},'—','Over 5 MB: refused before anything is drawn; the sender gets the same message.',{tag:'variant'}]]});

/* L2·37 /ui placements */
const PL=[['pane.right','ci.pipeline','ci-watch','config'],['pane.left','flaky-tests','agent','session'],['band','ci.e2e','ci-watch','config'],['band','deploy.staging','deploy-bot','session'],['footer','ci.summary','ci-watch','config']];
const PC=[{h:'placement',w:10},{h:'id',w:14,p:1},{h:'owner',w:10},{h:'lifetime',w:8,flex:1}];
const ov=(rows,W,M,t,r,c)=>box(rows,W,{t:[[t,'b']],r:r?[[r,'d']]:null,c:c||(M?'i':'ac'),k:M?'h':'r'});
const wrote=(iw,M,k)=>[fit([g(M,'✓','written','ok'),[' written to ~/.orrery/config.toml','d']],iw),fit([sp(2),[k,'i']],iw)];
def({id:'placements',list:2,no:'37',name:'Placements (/ui)',grp:GF,
desc:'/ui lists everything placed: placement, id, owner and lifetime, one row each. m moves a surface (inline · footer · band · pane.left · pane.right · hidden), h hides it, s keeps a session placement; each writes a [ui.placements] key. Dismissing a surface (✕, Esc) holds for this session only.',
vs:'Pi has no list of what its extensions put on screen. Here one panel answers "what is this and who put it there", and every change is a config key you could have written by hand (decision 0003).',
node:['placements',{rows:'{ placement, id, owner, lifetime, state?: "hidden" | "stopped" | "refused" }[]',selected:'number',picker:'placement[]?',written:'string? (the key, after m, h or s)'}],
base:{s:0},
fn:(p,W,M)=>{const iw=W-4,x=W>=60;const rows=PL.map((r,i)=>p.v==='err'&&r[2]==='ci-watch'?{c:r,dis:1}:p.v==='dis'&&i===3?{c:['hidden',r[1],r[2],r[3]],dis:1}:p.v==='refused'&&i===1?{c:r,cls:'er'}:p.v==='saved'&&i===3?{c:[r[0],r[1],r[2],'config']}:r);
 const hint=[keys('m move|h hide|s save|esc close',iw),fit([['each writes ','d'],['~/.orrery/config.toml','d2'],...(x?[[' · ✕ or esc on a surface: this session only','dd']]:[])],iw)];
 if(p.v==='empty')return ov([[['nothing is placed','i']],...para([],'Extensions and the agent place surfaces; each one is listed here with its owner.',iw,'d')],W,M,'Placements','/ui');
 if(p.v==='move'){const opts=['inline','footer','band','pane.left','pane.right','hidden'],on=2;return ov([[['ci.pipeline','b'],[' · ci-watch · now ','d'],['pane.right','i']],[],...opts.map((o,i)=>{const l=[[i===on?'❯ ':'  ',i===on?'ac':''],[ps(o,12),i===on?'b':'i'],[o==='pane.right'?'current':o==='pane.left'?'agent · flaky-tests':'','d']];return i===on?sel(fit(l,iw)):fit(l,iw)}),[],keys('enter move|esc back',iw),fit([['writes ','d'],['[ui.placements."ci.pipeline"] placement = "band"','d2']],iw)],W,M,'Move to','/ui')}
 const out=table(PC,rows,iw,{sel:p.s});
 if(!x)out.push(fit([sp(2),['id ','d'],[PL[p.s][1],'i']],iw));
 if(p.v==='err')out.push([],...err('ci-watch stopped · /ext restart ci-watch',iw,M));
 if(p.v==='refused')out.push([],...err('agent · permissions deny ui(pane.left) · /permissions',iw,M));
 if(p.v==='saved')out.push([],...wrote(iw,M,'[ui.placements."deploy.staging"] placement = "band"'));
 if(p.v==='dis')out.push([],...wrote(iw,M,'[ui.placements."deploy.staging"] placement = "hidden"'));
 out.push([],...(p.v==='err'?[keys('/ext restart|esc close',iw)]:hint));
 return ov(out,W,M,'Placements',x?PL.length+' placed':null,p.v==='err'||p.v==='refused'?'er':null)},
st:[['default',{},'↑↓ select|m move|h hide|s save|esc close','m, h and s each write a [ui.placements] key (decision 0088); ✕ or Esc on a surface dismisses it for this session only. At 40 cols the id drops under the table.'],
['focused',{s:3},'↑↓ select|m move|h hide|s save','deploy-bot\'s staging row is session content: gone with the session unless s keeps it.'],
['loading',null,'','Placements are the host\'s own record: /ui draws in one frame.'],
['empty',{v:'empty'},'esc close'],
['error',{v:'err'},'/ext restart|esc close','ci-watch stopped: its rows stay, dimmed, so the person sees what went with it (decision 0089).'],
['disabled',{v:'dis',s:3},'h show','h wrote placement = "hidden": drawn nowhere, still listed dim; h again writes it back.'],
['move picker',{v:'move'},'↑↓ select|enter move|esc back','m on ci.pipeline: every placement, the current one and who else is there (a placement stacks). Enter writes the key shown.',{tag:'variant'}],
['saved',{v:'saved',s:3},'—','s on deploy.staging: a session placement becomes config and comes back next session (decision 0088 §4).',{tag:'variant'}],
['refused',{v:'refused',s:1},'/permissions','The agent asked for pane.left and [permissions] said no: listed in red, with the rule that denied it.',{tag:'variant'}]]});

/* custom (L1·27): the fallback is optional; without one, its text form (decision 0086) */
const cu=T.get('custom'),cuFn=cu.fn;
cu.desc='A namespaced extension node (e.g. linear.issue). Clients that cannot render it draw a dashed ┄ box titled with the namespace, holding the fallback the sender stored, if any. With none, the global text form: its props as key value lines, the same in every client.';
cu.node[1].fallback='Node[]? (optional)';
cu.fn=(p,W,M)=>p.v!=='empty'?cuFn(p,W,M):box([[['id ','d'],['PAY-412','i']],[['state ','d'],['in_progress','i']],[['title ','d'],['Stripe webhooks drop events','i']]],W,{k:'x',t:[['linear.issue','d']],r:[['ext','d']],c:'dd'});
cu.st=cu.st.map(s=>s[0]==='empty'?['empty',{v:'empty'},'—','No fallback stored: the global text form, props as key value lines, the same in every client (decision 0086).']:s);

/* ---- screens 10–11, through the same frame: the story at 120 cols, then at 60 where the pane folds ---- */
const agentTurn=(w,M)=>[...user('the webhook tests keep flaking on this branch. which ones?',w),[],...tool('Bash','gh run list -b '+BR+' -L 20',w,M,{dur:'0.9s'}),...res('20 runs · 4 tests flaked',w),[],...prose('Four tests flaked in 20 runs, webhooks.retry most:',w),[],...bars(FLAKY,w-2).map(l=>[sp(2),...l]),[],...prose('It races the retry timer against the test clock. I\'ll pin the clock in retry.test.ts.',w),[],...T.r('status',{st:'thinking',title:'Thinking',t:'4s',det:'reading test/webhooks/retry.test.ts'},w,M)];
const session=M=>w=>[...T.r('banner',{br:BR},w,M),[],...pushed(w,M),[],...agentTurn(w,M)];
T.NEXT_SCREENS=[
['panes',10,'Extension panes','ci-watch (resident) holds pane.right at 25%, top row to footer; the agent\'s chart sits inline in the thread; deploy-bot has a band row; the footer carries ci-watch\'s segment.',[[120,40,0]],(W,H,M)=>frame(W,M,{H,thread:session(M),band:w=>band([BAND.deploy],w,M),input:w=>T.r('input',{},w,M),pane:{w:pw(W),rows:paneRows(ciPane())}})],
['panes-narrow',11,'Extension panes, narrow','The same session at 60 cols: a 25% pane would be 15 cols, so it folds into one band row (open: narrow collapse). Mono beside it reads without colour.',[[60,40,0],[60,40,1]],(W,H,M)=>frame(W,M,{H,thread:session(M),band:w=>band([BAND.fold,BAND.deploy],w,M),input:w=>T.r('input',{},w,M)})]];
const rule=T.rule;

/* ==== Plan 42 (decisions 0091–0094): the catalog orrery/1, open to extensions. Built (W5.4, 2026-10-31).
   TUI first: every new state at 80 and 40 cols and without colour. An extension's node is always drawn
   under its owner's row (owner · lifetime, as the placements boards do); a focused one gets a heavy
   accent gutter. Client-local: focus, open, the selected tab, scroll (decision 0092 §6). ==== */
const F3=[[80,0],[40,0],[40,1]],P42='plan 42';
// an extension's node placed inline: owner row, then the node under a gutter (┃ accent while focused)
const placed=(o,l,body,W,f)=>[cut(own(o,l),W),...body(W-2).map(x=>[[f?'┃ ':'│ ',f?'ac':'dd'],...x])];
// row: children [{w, weight, fn: w => lines}] side by side, top-aligned; wrap packs them into rows,
// maxRows keeps that many and says how many more; without wrap, weight shares the width (or natural widths, squeezed)
function rowL(ch,W,o={}){const gap=o.gap==null?2:o.gap;
 const join=(it,ws)=>{const ls=it.map((c,i)=>c.fn(ws[i]));const h=Math.max(...ls.map(l=>l.length));return Array.from({length:h},(_,r)=>it.flatMap((c,i)=>[...(i?[sp(gap)]:[]),...cut(ls[i][r]||[],ws[i])]))};
 if(o.wrap){const rows=[];let cur=[],n=0;ch.forEach(c=>{const w=Math.min(c.w,W);if(cur.length&&n+gap+w>W){rows.push(cur);cur=[];n=0}n+=(cur.length?gap:0)+w;cur.push(c)});if(cur.length)rows.push(cur);
  const keep=o.maxRows?rows.slice(0,o.maxRows):rows,more=rows.slice(keep.length).reduce((a,r)=>a+r.length,0);
  const out=keep.flatMap((r,i)=>[...(i&&o.vgap?blank(o.vgap):[]),...join(r,r.map(c=>Math.min(c.w,W)))]);
  if(more){const last=out[out.length-1];if(len(last)+2+7<=W)last.push(sp(2),['+'+more+' more','d']);else out.push([['+'+more+' more','d']])}return out}
 const avail=W-gap*(ch.length-1),tw=ch.reduce((a,c)=>a+(c.weight||0),0),nat=ch.reduce((a,c)=>a+c.w,0);
 const ws=tw?ch.map(c=>Math.floor(avail*(c.weight||0)/tw)):ch.map(c=>nat<=avail?c.w:Math.floor(c.w*avail/nat));return join(ch,ws)}
const colL=(fs,w,gap)=>fs.flatMap((f,i)=>[...(i&&gap?blank(gap):[]),...f(w)]);
const TONE={success:['✓','ok'],error:['✗','er'],warning:['!','at'],info:['●','lv'],neutral:['·','d']};
const badge=(t,tone)=>[[TONE[tone][0]+' '+t,TONE[tone][1]]]; // the glyph carries the tone without colour
const stat=(l,v,ch,tone)=>({w:Math.max(l.length,v.length+(ch?ch.length+1:0)),fn:w=>[[[tr(l,w),'d']],[[v,'b'],...(ch?[[' '+ch,tone||'d']]:[])]]});
const btnL=(t,tone,o={})=>{const lab=(tone==='danger'?'! ':'')+t;if(o.focus)return[['[ '+lab+' ]','b sel']];
 if(o.busy)return[['[ ','dd'],spin('ac'),[' '+ps(o.busy,lab.length-2),'d'],[' ]','dd']];
 return[['[ ','dd'],[lab,o.dis?'dd':tone==='primary'?'b ac':tone==='danger'?'er':'i'],[' ]','dd']]};
const btn=(t,tone,o)=>({w:t.length+4+(tone==='danger'?2:0),fn:()=>[btnL(t,tone,o)]});
// the ci-watch run, as data an extension sends: /runs bound into a table
const RUNS=[['lint','ok','0:42'],['unit','ok','3:10'],['e2e','run','4:05'],['preview-deploy','err','1:12']];
const SC={ok:['✓ passed','ok'],run:['● running','lv'],err:['✗ failed','er']},cellsOf=s=>[[SC[s][0][0],SC[s][1]],[SC[s][0].slice(2),SC[s][1]]];
const RCOLS=[{h:'',w:1},{h:'job',w:8,flex:1},{h:'status',w:7,p:2},{h:'time',w:5,a:'r',p:1}];
const runRows=(o={})=>RUNS.map(([n,s,t])=>{const [gl,w]=cellsOf(s);return{c:[gl,n,w,t],...(o.dim?{dis:1}:{})}});
const stats=(iw,M,o={})=>rowL([stat('passed','2/4'),stat('duration','7:57'),{w:9,fn:()=>[[],badge('failing','error')]}],iw,{wrap:1,gap:3});
function ciPanel(w,M,o={}){const iw=w-4,d=o.dim;
 const tb=o.empty?[[sp(2),['no runs on this branch yet','d']]]:o.loading?[[sp(2),spin('lv'),[' reading runs','d']],[],[]]:table(RCOLS,runRows(o),iw,{sel:o.sel});
 const bt=rowL([btn('Rerun','primary',{focus:o.bf===0,dis:d||o.empty}),btn('Open','default',{focus:o.bf===1,dis:d}),btn('Cancel','danger',{focus:o.bf===2,dis:d})],iw,{wrap:1});
 const body=[...(o.empty||o.loading?[]:[...stats(iw,M),[]]),...tb,...(o.after||[]),[],...bt];
 return box(d?body.map(dim):body,w,{t:[['Pipeline #1482',d?'d':'b']],r:o.loading?null:[[o.empty?'no runs':'4 jobs','d']],c:o.focus?'ac':'dd',k:o.focus?'h':'r'})}

/* ---- 22 stack → row / column ---- */
const ROWDATA=[['passed','2/4'],['duration','7:57'],['flaky tests','4'],['p95 latency','210 ms'],['last green','yesterday']];
const ext=(id,o)=>{const d=T.get(id),f0=d.fn,F=(p,W,M)=>T.soft(()=>o.fn(p,W,M)).flatMap(l=>Array.isArray(l)?T.flow(l,W):[l]);
 d.fn=(p,W,M)=>p.x?F(p,W,M):f0(p,W,M);d.st=[...d.st,...o.st.map(s=>[s[0],{x:1,...s[1]},s[2],s[3],{tag:P42,figs:F3,...(s[4]||{})}])];
 Object.assign(d.node[1],o.node);if(o.name)d.name=o.name;if(o.nodeType)d.node[0]=o.nodeType;d.desc+=' '+o.desc;d.mark='p42'};
ext('stack',{name:'stack / section · row, column',nodeType:'stack | row | column',
desc:'Plan 42 (decision 0094): stack opens to extensions as row and column, by direction, with gap, wrap, maxRows and a weight per child. wrap is what keeps 40 columns readable.',
node:{'row | column · plan 42':'{ children, gap (cells), wrap, maxRows }','weight · plan 42':'number, on a child: its share of a row\'s width'},
fn:(p,W,M)=>{const pl=b=>placed('ci-watch','session',b,W);
 if(p.v==='col')return pl(w=>colL([w=>[[['Pipeline #1482','b']]],w=>[badge('failing','error')],w=>para([],'preview-deploy failed after 1:12; e2e is still running.',w,'i')],w,1));
 if(p.v==='weight')return pl(w=>rowL([{weight:2,fn:w=>table(RCOLS,runRows(),w,{lead:0})},{weight:1,fn:w=>[[['branch','d']],[[BR,'i']],[['started','d']],[['3m ago','i']]]}],w,{gap:2}));
 if(p.v==='wrap'||p.v==='max')return pl(w=>{const k=ROWDATA.map(([l,v])=>stat(l,v));return p.v==='wrap'?rowL(k,w,{wrap:1,gap:4,vgap:1}):rowL(['lint','unit','e2e','preview-deploy','docs','storybook'].map((n,i)=>({w:n.length+2,fn:()=>[badge(n,['success','success','info','error','success','neutral'][i])]})),w,{wrap:1,maxRows:1})});
 return[]},
st:[['column · gap 1',{v:'col'},'—','A column of three children with gap 1: one blank row between them, the same in every client.'],
['row · weight 2:1',{v:'weight'},'—','The table takes two shares, the details one. Without wrap a row squeezes: at 40 cols both sides truncate. Use wrap where the width can drop.'],
['row · wrap',{v:'wrap',},'—','Five stats, each as wide as its longest line. At 40 they wrap into a second row instead of truncating.'],
['row · wrap · maxRows 1',{v:'max'},'—','Six job badges kept to one row; the rest is counted, never dropped silently.']]});

/* ---- 23 list ---- */
const FL=[['webhooks.retry','7 of 20 runs'],['checkout.e2e','4 of 20 runs'],['auth.refresh','2 of 20 runs'],['search.index','needs a run on main',1]];
ext('list',{desc:'Plan 42: extensions send it with style bullet, number or select, an action sent with the chosen item, and the data kinds\' empty and loading.',
node:{'style · plan 42':'"bullet" | "number" | "select"','items · plan 42':'{ value, label, detail?, disabled? }[] · bound with $data','action · plan 42':'string: sent as ui.intent { node, action, value: item value }','empty · loading · plan 42':'string · boolean'},
fn:(p,W,M)=>{const st=p.v,narrow=W<52;
 const item=(i,[l,d0,dis])=>{const d=dis&&M?d0+' · disabled':d0;const on=st==='select'&&p.s===i,lead=st==='bullet'?'• ':st==='number'?pr(i+1,2)+'. ':on?'❯ ':'  ',lw=lead.length;
  const a=[[lead,on?'ac':'d'],[narrow?l:ps(l,18),dis?'dd':on?'b':'i'],...(narrow?[]:[[d,'d']])],r=[cut(a,W-2)];if(narrow)r.push(cut([sp(lw),[d,'d']],W-2));return on?r.map(sel):r};
 return placed('ci-watch','session',w=>{if(st==='empty')return[[['no flaky tests in the last 20 runs','d']]];
  if(st==='load')return[[spin('lv'),[' reading run 14 of 20','d']]];
  if(st==='loadmore')return[...FL.slice(0,2).flatMap((x,i)=>item(i,x)),[spin('lv'),[' reading run 14 of 20','d']]];
  return FL.flatMap((x,i)=>item(i,x))},W,st==='select')},
st:[['bullet',{v:'bullet'},'—','Display only: no keys, no focus. Under 52 cols the detail drops under its label.'],
['number',{v:'number'},'—','Numbers right-aligned in two cells, so 9 and 10 line up.'],
['select · sends an action',{v:'select',s:0},'↑↓ j k move|enter choose|F6 prompt','Focused (F6): Enter sends ui.intent { node, action: "open-test", value: "webhooks.retry" }. The disabled item is skipped by ↑↓ and says why.'],
['empty · from the extension',{v:'empty'},'—','items is []: the extension\'s empty text, dim, in one row. No empty text: "nothing yet".'],
['loading',{v:'load'},'—','loading: true with no items: one spinner row in the owner\'s words.'],
['loading · with items',{v:'loadmore'},'—','loading: true with items: they stay drawn and the spinner row follows them, so nothing jumps.']]});

/* ---- 24 button ---- */
ext('button',{desc:'Plan 42: opened to extensions with a tone (default, primary, danger), disabled, and a row of them; a press sends ui.intent with the button\'s action.',
node:{'tone · plan 42':'"default" | "primary" | "danger"','action · plan 42':'string*: sent as ui.intent { node: key, action }','disabled · plan 42':'boolean (bindable)'},
fn:(p,W,M)=>placed('ci-watch','session',w=>{
 if(p.v==='tones')return rowL([btn('Open run','default'),btn('Rerun failed','primary'),btn('Cancel run','danger')],w,{wrap:1});
 if(p.v==='dis')return[...rowL([btn('Rerun failed','primary',{dis:1}),btn('Open run','default')],w,{wrap:1}),...para([],'Rerun failed: nothing failed in this run.',w,'d')];
 if(p.v==='row')return rowL([btn('Rerun failed','primary'),btn('Open run','default'),btn('Copy link','default'),btn('Cancel run','danger')],w,{wrap:1});
 if(p.v==='sel')return rowL([btn('Rerun failed','primary',{focus:1}),btn('Open run','default'),btn('Cancel run','danger')],w,{wrap:1});
 if(p.v==='busy')return[...rowL([btn('Rerun failed','primary',{busy:'Rerunning'}),btn('Open run','default'),btn('Cancel run','danger')],w,{wrap:1})];
 return[]},W,p.v==='sel'),
st:[['tones',{v:'tones'},'—','default, primary (bold accent) and danger (red, and ! so it reads without colour). Same bracket width in every tone.'],
['disabled',{v:'dis'},'—','disabled is data: dim, skipped by Tab, and the extension\'s reason sits under the row, as the host\'s own button does.'],
['a row of buttons',{v:'row'},'—','A row with wrap: at 40 cols the fourth button moves to a second row; the order never changes.'],
['focused · sends an action',{v:'sel'},'tab next|enter press|space press|F6 prompt','Enter or Space sends ui.intent { node: "rerun", action: "rerun" } to ci-watch. Nothing else happens until its data changes.'],
['busy · from data',{v:'busy'},'—','ci-watch answers by setting its data: the label becomes a spinner at the same width. The host never guesses a press is still running.']]});

/* ---- 25 command ---- */
ext('command',{desc:'Plan 42: extensions may show a command they ran (line, output, exit, status). It is display only, always under its owner, so it never passes for the agent\'s own Bash call (invariant 12).',
node:{'line · output · exit · status · plan 42':'string · string[] · number? · "running" | "exited"'},
fn:(p,W,M)=>placed('ci-watch','session',w=>{const run=p.v==='run';
 const st=run?[spin('lv'),[' 4:05','lv']]:[g(M,'✗','exit 1','er'),[' exit 1 · 1:12','er']];
 const L=(t,c='d2')=>cut([sp(2),[t,c]],w);
 return[lr([['$ ','d'],[run?'pnpm test:e2e':'pnpm deploy:preview','b']],st,w,true),...(run?[L('✓ signature (6)'),L('✓ stripe (9)'),[sp(2),['checkout.e2e','d2'],[' ','cur']]]:[L('building preview… done'),L('✗ upload: 403 from preview host','er'),L('token expired at 14:02','d')])]},W),
st:[['exited · 1',{v:'exit'},'—','preview-deploy\'s last lines as ci-watch received them. The owner row says who ran it: not the agent, not you.'],
['running',{v:'run'},'—','status: "running": ci-watch streams output into its data; the rows are kept, so the thread does not jump.']]});

/* ---- 26 collapsible ---- */
ext('collapsible',{desc:'Plan 42: opened to extensions with title, open (the initial state) and children. Open or closed is local to each client and never sent (decision 0092 §6).',
node:{'title · open · children · plan 42':'string* · boolean (initial; local after) · Node[]'},
fn:(p,W,M)=>placed('ci-watch','session',w=>{const open=p.v!=='closed',hd=cut([[open?'▾ ':'▸ ','d'],['Failed job · preview-deploy',p.v==='sel'?'b':'i'],['  3 lines','d']],w);
 const h=p.v==='sel'?sel(hd):hd;if(!open)return[h];
 return[h,...[['$ ','d','pnpm deploy:preview'],['  ','er','✗ upload: 403 from preview host'],['  ','d','token expired at 14:02']].map(([a,c,t])=>cut([['│ ','dd'],[a,'d'],[t,c==='er'?'er':'d2']],w))]},W,p.v==='sel'),
st:[['closed · from the extension',{v:'closed'},'—','open: false in the structure: one row. The title is the extension\'s; the count is the children\'s rows.'],
['open',{v:'open'},'—','Children under a │ gutter. Opening it is local: ci-watch is not told, and a data update does not close it.'],
['focused',{v:'sel'},'enter toggle|space toggle|↑↓ move|F6 prompt','Enter or Space toggles; the next client attached to the session keeps its own state.']]});

/* ---- 33 box ---- */
const kvL=(w,d)=>[['branch',BR],['started','3m ago by maya'],['trigger','push']].map(([k,v])=>cut([[ps(k,9),d?'dd':'d'],[v,d?'dd':'i']],w));
def({id:'box',list:1,no:'33',name:'box',grp:C2,mark:'new',
desc:'A titled border around children. Rounded corners, the title in the top edge, an optional count on the right. A box takes no focus; while a node inside it has focus its border turns heavy and accent. Text form: the title, then its children indented.',
vs:'Ink and Bubble Tea give boxes to code; Claude Code draws its own panels but extensions cannot. Here it is data, and it reads without colour because the border is drawn, not tinted.',
node:['box',{title:'string? (bindable)',children:'Node[]',common:'key, weight, visible'}],
base:{},
fn:(p,W,M)=>{const t=[['Pipeline #1482',p.v==='dis'?'d':'b']];
 if(p.v==='empty')return box([],W,{t});
 if(p.v==='sel')return box([...kvL(W-4).map((l,i)=>i===1?sel(l):l)],W,{t,c:'ac',k:'h'});
 if(p.v==='err')return[...err('Refused: /children/0 is a "panel", not a catalog type. The box and everything in it are not drawn; ci-watch got the same error.',W,M)];
 if(p.v==='nest')return box([...kvL(W-4),[],...box(RUNS.slice(0,2).map(([n,s,t])=>lr([[SC[s][0][0]+' ',SC[s][1]],[n,'i']],[[t,'d']],W-8,true)),W-4,{t:[['Jobs','b']],k:'s'})],W,{t});
 if(p.v==='long')return box(kvL(W-4),W,{t:[['Pipeline #1482 · feat/retry-webhooks · push by maya','b']],r:[['3m','d']]});
 if(p.v==='pair')return rowL([{w:30,weight:1,fn:w=>box(kvL(w-4),w,{t:[['Run','b']]})},{w:30,weight:1,fn:w=>box(RUNS.slice(0,3).map(([n,s])=>[[SC[s][0][0]+' ',SC[s][1]],[n,'i']]),w,{t:[['Jobs','b']]})}],W,{wrap:W<62,gap:2});
 const b=box(kvL(W-4,p.v==='dis'),W,{t,r:[['3 fields','d']]});return p.v==='dis'?b.map(dim):b},
st:[['default',{},'—','Rounded border, title in the top edge, a right label when given. 40 cols: the same box, values truncate before labels.',{figs:F3}],
['focused',{v:'sel'},'—','The box itself never takes focus. While a child has it (here a selected row), the border is heavy ┏━┓ and accent: heavy reads in mono too.',{figs:F3}],
['loading',null,'','A box has no loading of its own: its children show theirs inside it.'],
['empty',{v:'empty'},'—','No children: the two edges and the title, nothing invented between them.',{figs:F3}],
['error',{v:'err'},'—','A structure the catalog refuses is not drawn at all, box included: the owner sees the path that failed (decision 0092 §7).',{figs:F3}],
['disabled',{v:'dis'},'—','Rewound: border and contents dim together.',{figs:F3}],
['nested',{v:'nest'},'—','A box inside a box takes square corners ┌┐, so two edges never look alike.',{tag:'variant',figs:F3}],
['long title',{v:'long'},'—','The title truncates with … before the right label is dropped; at 40 cols the right label goes first.',{tag:'variant',figs:F3}],
['two boxes in a row',{v:'pair'},'—','A row with wrap: side by side at 80, stacked at 40.',{tag:'variant',figs:F3}]]});

/* ---- 34 divider ---- */
def({id:'divider',list:1,no:'34',name:'divider',grp:C2,
desc:'One line across the width, with an optional label. The label is dim, so a divider never reads as a section title (bold). No keys, no focus. Text form: a blank line, or the label between two rules of three.',
vs:'Agent CLIs separate output with blank lines or markdown ---, which a terminal shows as a literal line of dashes at the wrong width. A divider is always exactly the width it is drawn in.',
node:['divider',{label:'string? (bindable)',common:'key, visible'}],
base:{},
fn:(p,W,M)=>{const r=l=>rule(W,l?[[l,'d']]:null,null,p.v==='dis'?'dd':'dd');
 if(p.v==='label')return[r('Runs')];
 if(p.v==='long')return[r('Failed jobs on feat/retry-webhooks, last 20 runs')];
 if(p.v==='ctx')return[...kvL(W),r('Jobs'),...RUNS.slice(0,2).map(([n,s,t])=>lr([[SC[s][0][0]+' ',SC[s][1]],[n,'i']],[[t,'d']],W,true)),r()];
 if(p.v==='err')return err('Refused: /label is 7, not a string.',W,M);
 if(p.v==='dis')return[dim(r('Runs'))];
 return[r()]},
st:[['default',{},'—','No label: one ─ rule, the full width.',{figs:F3}],
['focused',null,'','A divider never takes focus.'],['loading',null,'','Nothing to load.'],['empty',null,'','No label is the default above.'],
['error',{v:'err'},'—','A label that is not a string is refused when shown, naming the path.',{figs:[[80,0]]}],
['disabled',{v:'dis'},'—','Dim with its turn.',{figs:[[80,0]]}],
['with a label',{v:'label'},'—','── Runs ──…: the label two cells in, dim. A section title is bold: the two never look alike.',{tag:'variant',figs:F3}],
['long label',{v:'long'},'—','The label truncates with …, keeping a rule on each side.',{tag:'variant',figs:F3}],
['in context',{v:'ctx'},'—','Between a key-value block and a list of jobs, then a plain one closing it.',{tag:'variant',figs:F3}]]});

/* ---- 35 tabs ---- */
const TABS=['Runs','Flaky (4)','Logs','Artifacts','Settings','History'];
// labels row, then a rule: ━ under the selected tab, ─ elsewhere (heavy reads without colour). Overflow keeps
// the selected tab in view and counts what is cut on each side: ‹ +1 … +2 ›
function tabStrip(tabs,s,W,o={}){let a=0,b=tabs.length-1;const lab=tabs.map(t=>' '+t+' '),sum=(x,y)=>lab.slice(x,y+1).reduce((n,t)=>n+t.length,0);
 const room=(x,y)=>W-(x>0?5:0)-(y<tabs.length-1?5:0);while(sum(a,b)>room(a,b)&&b>a){if(b>s)b--;else a++}
 const L=a>0?[['‹ +'+a+' ','d']]:[],R=b<tabs.length-1?[[' +'+(tabs.length-1-b)+' ›','d']]:[];
 const top=[...L],bot=[...(a>0?[['─'.repeat(5),'dd']]:[])];
 for(let i=a;i<=b;i++){const on=i===s;top.push([lab[i],on?(o.focus?'b ac':'b'):o.dim?'dd':'d']);bot.push([(on?'━':'─').repeat(lab[i].length),on?(o.dim?'dd':o.focus?'ac':'i'):'dd'])}
 top.push(...R);bot.push(['─'.repeat(Math.max(0,W-len(bot))),'dd']);return[cut(top,W),cut(bot,W)]}
const tabBody=(s,w,o={})=>s===1?bars(FLAKY,w,{dim:o.dim}):s===2?[[['› ','d'],['vitest run e2e','d2']],[['✓ ','ok'],['signature (6)','d2']],[sp(2),spin('lv'),[' checkout.e2e 4:05','lv']]]:table(RCOLS,runRows({dim:o.dim}),w);
def({id:'tabs',list:1,no:'35',name:'tabs',grp:C2,
desc:'Several views in one place. A row of labels over a rule: the selected tab is bold with ━ under it. selected is only the initial tab: after that each client keeps its own and sends none of it (decision 0092 §6). Text form: every tab in order, its label as a heading.',
vs:'Claude Code\'s /config and /status use tabs drawn in code. Here the tabs are data, the selected one is the person\'s, and overflow at 40 cols counts what it hides instead of wrapping into a second strip.',
node:['tabs',{tabs:'{ key*, label*, children }[]*',selected:'key? (initial; local after)',common:'key, weight, visible'}],
base:{s:0},
fn:(p,W,M)=>{const T5=p.v==='over'?TABS:TABS.slice(0,3),o={focus:p.v==='sel'||p.v==='over',dim:p.v==='dis'};
 if(p.v==='err')return err('Refused: /tabs/2/key "runs" is used twice. Keys name a tab across updates, so they must differ.',W,M);
 const strip=tabStrip(T5,p.s,W,o),body=p.v==='load'?[[sp(2),spin('lv'),[' reading 20 runs','d']]]:p.v==='empty'?[[sp(2),['no log lines yet','d']]]:tabBody(p.s,W,o);
 return[...strip,...(o.dim?body.map(dim):body)]},
st:[['default',{},'—','Three tabs; Runs selected, its table under the rule.',{figs:F3}],
['focused',{v:'sel',s:1},'←→ tab|h l tab|↓ into it|F6 prompt','←→ (or h l) moves the selection and shows that tab at once; it is local and never sent. ↓ goes into the tab\'s content.',{figs:F3}],
['loading',{v:'load',s:2},'—','The selected tab\'s child is loading; the strip stays put.',{figs:[[80,0]]}],
['empty',{v:'empty',s:2},'—','A tab whose children are empty shows the child\'s empty text.',{figs:[[80,0]]}],
['error',{v:'err'},'—','Two tabs with one key are refused when shown, naming the path.',{figs:[[80,0]]}],
['disabled',{v:'dis'},'—','Rewound: dim; the selected tab still has its ━.',{figs:[[80,0]]}],
['overflow · 40 cols',{v:'over',s:4},'←→ tab','Six tabs at 40 cols: the selected one stays in view and each side counts what it cuts (‹ +2 … +1 ›). ←→ scrolls the strip; it never wraps into a second strip.',{tag:'variant',figs:[[80,0],[40,0],[40,1]]}]]});

/* ---- 36 the composed example: ci-watch's panel ---- */
const ciThread=(w,M)=>[...user('push the retry branch and watch CI',w),[],...tool('Bash','git push origin '+BR,w,M,{dur:'1.2s'}),...res('3 commits · CI started',w),[],...prose('Pushed. ci-watch is following the run.',w)];
// the focused pane's own footer: Tab is the host's key for moving between its controls (0083); shift+tab switches the mode only at the prompt
const paneKeys=w=>[[['┄'.repeat(w),'dd']],keys('tab next control',w),keys('esc dismiss',w)];
const ciIn=(W,M,o={})=>frame(W,M,{thread:w=>ciThread(w,M),input:inBox(M,!o.focus),hint:o.hint,pane:{w:pw(W),focus:o.focus,rows:paneRows({title:CIT,owner:'ci-watch',life:'config',...(o.note?{note:o.note}:{}),body:w=>[...ciPanel(w,M,o),...(o.focus?paneKeys(w):[])]})}});
const ciRow=(i,w)=>{const [n,st,t]=RUNS[i],[gl,wd]=cellsOf(st);return lr([gl,[' '+n,'i'],[' · '+wd[0],wd[1]]],[[t,'d']],w,true)};
const ciBand=(W,M,o={})=>frame(W,M,{thread:w=>ciThread(w,M),hint:o.hint,input:inBox(M,!o.focus),band:w=>[...band([0,1,2].map(i=>({owner:i?'':'ci-watch',life:i?'':'config',body:w=>ciRow(i,w)})),w,M,{sel:o.focus?0:null}),fit([['+1 more · ','d'],['/ui','b'],[' m moves it to a pane','d']],w)]});
def({id:'ci-watch',list:1,no:'36',name:'Composed: ci-watch\'s panel',grp:C2,
desc:'One structure, declared once by ci-watch: box > row of two stats and a badge > table of runs bound to /runs > row of buttons. ci-watch sends only data; the client binds it and draws it wherever it is placed. Here in pane.right and in the band, at 80 and 40 cols and without colour.',
vs:'Pi\'s extensions draw this panel in code, once per terminal width. Here the same JSON reflows: the table drops its time column first (priority), the stats and buttons wrap, and at 40 the pane folds into one band row.',
node:['component',{'structure':'ci-watch.panel (in the manifest, decision 0092 §3)','box':'title "Pipeline #${/run}", right "${/jobs} jobs"','row (wrap)':'stat passed {$data:/passed} · stat duration {$data:/ms, format:duration} · badge {$data:/status}','table':'columns job · status · time (priority 1); rows {$data:/runs, each: [/name, /status, /time]}; empty "no runs on this branch yet"','row (wrap) ':'button Rerun (primary, action rerun, disabled when /failed is 0) · Open run · Cancel (danger)','data':'/data/ci-watch/run: { run, jobs, passed, ms, status, failed, runs[] }'}],
base:{},
fn:(p,W,M)=>{const narrow=W<60,H='↑↓ row|tab next control|esc dismiss|F6 prompt';
 if(p.v==='band')return ciBand(W,M,{});
  if(p.v==='inline')return frame(W,M,{thread:w=>[...ciThread(w,M),[],...placed('ci-watch','session',w=>ciPanel(w,M),w)],input:inBox(M,1)});
 if(narrow)return frame(W,M,{thread:w=>[...ciThread(w,M),[]],band:w=>band([{...BAND.fold,body:()=>[['▸ ','d'],['CI · ','i'],['2/4 · ','d'],...badge('failing','error')]}],w,M,{sel:p.focus?0:null}),input:inBox(M,!p.focus),hint:p.focus?'esc dismiss|F6 prompt':null});
 const o={focus:p.focus,sel:p.sel,bf:p.bf,empty:p.v==='empty',loading:p.v==='load',dim:p.v==='dis',hint:p.focus?H:null};
 if(p.v==='err')Object.assign(o,{after:[[sp(2),['! update refused · /runs/2/status','at']],[sp(2),['showing data from 14s ago','d']]]});
 if(p.v==='dis')o.note=w=>[...err('ci-watch stopped',w,M),...para([sp(2)],'/ext restart ci-watch',w,'d')];
 return ciIn(W,M,o)},
st:[['default',{},'—','pane.right at 25%: 20 of 80 cols (plan 41). Inside the box the table keeps the status glyph and the job; the status word and time drop by priority, the stats and buttons wrap. At 40 the pane would be 10 cols: it folds into one band row.',{figs:F3}],
['focused',{focus:1,sel:2},'↑↓ j k row|enter open|tab next control|esc dismiss|F6 prompt','F6 entered the pane: heavy rule, the e2e row selected; the footer lists the keys that now apply. Enter sends ui.intent { node: "runs", action: "open", value: 2 }.',{figs:F3}],
['focused · buttons',{focus:1,bf:0},'tab next control|enter press|space press','Tab (the host\'s key) moved from the table to the buttons; Rerun sends { action: "rerun" }.',{figs:[[80,0],[80,1]]}],
['loading',{v:'load'},'—','loading: true and no runs yet: the stats wait, the table holds rows for its spinner, the buttons are drawn but disabled.',{figs:[[80,0]]}],
['empty',{v:'empty'},'—','runs is []: the table\'s empty text; Rerun disabled by its visible/disabled binding.',{figs:[[80,0]]}],
['error',{v:'err'},'—','An update refused by the host: the last good data stays drawn, with the path and how old it is (decision 0092 §7).',{figs:[[80,0],[80,1]]}],
['disabled',{v:'dis'},'/ext restart','ci-watch stopped: its pane stays, dim, with the fix (decision 0089).',{figs:[[80,0]]}],
['in the band',{v:'band'},'/ui m','The band shows at most 3 rows, then +N more (plan 41): the panel\'s first 3 bound rows, under its owner. The full panel is a pane: /ui, m.',{tag:'variant',figs:F3}],
['inline · ui.show',{v:'inline'},'—','The same structure shown inline in the thread for this session, under its owner row: at 80 the table keeps every column.',{tag:'variant',figs:F3}]]});

/* ---- H2·38 keys inside a focused component ---- */
const KEYS=[['Esc','stops a turn; closes an overlay','dismisses the focused pane or band row for this session (0088). In an inner mode (typing in a field, a choice list open) the first Esc only leaves that mode.'],['Enter','sends the prompt','activates the focused node: press, choose, open'],['Tab','completes; shift+tab switches the mode','moves between the component\'s controls; shift+tab back. The mode switches only at the prompt.'],['F6','enters the first surface','next surface, then back to the prompt; shift+F6 reverse'],['^C','interrupts; twice quits','the same: it never copies (c copies, 0094)'],['^D','quits on an empty prompt','the same']];
const keyTable=(W,M)=>KEYS.flatMap(([k,a,b])=>[...para([[ps(k,7),'b'],['prompt  ','d']],a,W,'d2'),...para([sp(7),['inside  ','d']],b,W,'i'),[]]).slice(0,-1);
def({id:'keys',list:2,no:'38',name:'Keys inside a focused component',grp:'Input',
desc:'A component never takes focus when it arrives: the prompt keeps it. F6 cycles prompt → panes → band → prompt (shift+F6 reverse). Inside, ↑↓ or j k move, Enter activates, Space toggles or presses, ←→ switch tabs, Tab and shift+tab move between controls. Esc dismisses the focused surface for this session (0088), after first leaving any inner mode. The host routes every key: an extension binds none of these (decision 0083).',
vs:'Claude Code and Codex have no focusable extension UI; Pi extensions grab keys in code. Here the keys are the client\'s, the same for every component, and the reserved ones (Esc, ^C, ^D, Enter, Tab) never leave the host.',
node:['focus',{'enter':'F6 cycles prompt → panes → band → prompt · shift+F6 reverse · never on arrival','inside':'↑↓ j k move · enter activate · space toggle · ←→ h l tabs · tab / shift+tab between controls (host keys)','leave':'F6 on to the prompt (nothing closes) · esc dismisses for this session; in an inner mode the first esc leaves the mode','sent':'only committed actions, as ui.intent { node, action, value }','reserved (0083)':'Esc ^C ^D Enter Tab: the host\'s; a manifest binding one is refused at install'}],
base:{},
fn:(p,W,M)=>{const narrow=W<60;
 if(p.v==='table')return keyTable(W,M);
 if(p.v==='gone')return frame(W,M,{thread:w=>[...ciThread(w,M),[]],input:inBox(M,1)});
 if(narrow){const f=p.focus;return frame(W,M,{thread:w=>[...ciThread(w,M),[]],band:w=>band([{...BAND.fold,body:()=>[['▸ ','d'],['CI · ','i'],['2/4 · ','d'],...badge('failing','error')]}],w,M,{sel:f?0:null}),input:inBox(M,!f),hint:f?'esc dismiss|F6 prompt':null})}
 if(p.v==='tabs')return frame(W,M,{thread:w=>ciThread(w,M),input:inBox(M,0),hint:'←→ tab|tab next control|esc dismiss',pane:{w:pw(W),focus:1,rows:paneRows({title:CIT,owner:'ci-watch',life:'config',body:w=>[...tabStrip(['Runs','Flaky','Logs'],1,w,{focus:1}),...tabBody(1,w),...paneKeys(w)]})}});
 const o={focus:p.focus,sel:p.sel,bf:p.bf,hint:p.hint};
 return ciIn(W,M,o)},
st:[['default',{},'—','ci-watch\'s panel arrived in pane.right while you type: the prompt keeps focus and its cursor. Nothing in the pane is selected.',{figs:F3}],
['focused',{focus:1,sel:0,hint:'↑↓ j k row|tab next control|esc dismiss|F6 prompt'},'F6 enter|↑↓ j k row|enter open|tab next control','F6: the pane\'s rule turns heavy and accent, the first row is selected, the footer lists the keys that now apply, Tab among them. At 40 the pane is a band row: F6 selects it.',{figs:F3}],
['loading',null,'','A loading node is focusable like any other; keys that need data wait for it.'],
['empty',null,'','A surface with nothing focusable (only text) is skipped by F6.'],
['error',null,'','A refused structure has nothing to focus: F6 skips it to the next surface.'],
['disabled',null,'','An overlay has focus: no surface takes keys until it closes.'],
['buttons · tab, enter, space',{focus:1,bf:0,hint:'tab next control|enter press|space press|esc dismiss'},'tab next control|shift+tab prev|enter press|space press','Tab left the table for the button row; shift+tab goes back (it switches the mode only at the prompt). Enter and Space both press; disabled buttons are skipped.',{tag:'variant',figs:[[80,0],[80,1]]}],
['tabs · ←→',{v:'tabs'},'←→ h l tab|tab next control','On a tab strip ←→ (h l) switch tabs; the choice is local to this client.',{tag:'variant',figs:[[80,0],[80,1]]}],
['F6 · back to the prompt',{sel:2},'F6 prompt|shift+F6 back','F6 past the last surface returns to the prompt: nothing closes, the pane keeps its selection (e2e) for the next visit.',{tag:'variant',figs:[[80,0]]}],
['esc · dismiss',{v:'gone'},'esc dismiss','Esc on the focused pane dismisses it for this session (0088): the thread takes the width back, focus returns to the prompt. Were a field inside being typed in, or a choice list open, the first Esc would only leave that.',{tag:'variant',figs:[[80,0],[40,0],[40,1]]}],
['reserved keys',{v:'table'},'—','Decision 0083 keeps Esc, ^C, ^D, Enter and Tab for the host; an extension binds none of them. Inside a component the host still handles them, with these meanings.',{tag:'variant',figs:F3}]]});

/* ---- H2·39 empty, loading and refused ---- */
const refusedStruct=(w,M)=>[...err('ci-watch.panel refused · /children/2/columns: required by table',w,M),...para([sp(2)],'Nothing of it is drawn. ci-watch got the same error; it ships a fixed structure in its next version. Tell its author, or /ext disable ci-watch.',w,'d')];
def({id:'states',list:2,no:'39',name:'Empty, loading and refused',grp:GF,
desc:'Every data kind takes empty (its own words, dim) and loading (a spinner row in the owner\'s words, the shape kept). The host checks a structure when it is declared or shown, and each data update against the component\'s schema: a refused structure draws nothing but the error and the fix; a refused update keeps the last good data drawn and says what failed, how old the data is (its age, "14s ago": no clock, no time zone) and that the owner got the same error. An action whose owner is gone is refused in place with /ext restart <id> (decision 0092 §7).',
vs:'Ink and web dashboards show a blank or a stack trace. Here the person always sees who owns the thing, what is wrong with it, and what to do, and good data never disappears because an update was bad.',
node:['states',{empty:'string (per data kind): shown when its items or rows are empty',loading:'boolean: a spinner row; existing rows stay',refused:'structure: nothing drawn, the error and the fix · data: last good data kept, path and age shown','limits':'sizes and update rates are [limits] keys (0077)'}],
base:{},
fn:(p,W,M)=>{const pl=(b,l)=>placed('ci-watch',l||'session',b,W);
 if(p.v==='empty')return pl(w=>ciPanel(w,M,{empty:1}));
 if(p.v==='load')return pl(w=>ciPanel(w,M,{loading:1}));
 if(p.v==='refresh')return pl(w=>ciPanel(w,M,{after:[[sp(2),spin('lv'),[' refreshing','d']]]}));
 if(p.v==='struct')return pl(w=>refusedStruct(w,M));
 if(p.v==='data')return pl(w=>ciPanel(w,M,{after:[[],...err('update refused · /runs/2/status is 7, not a string',w-4,M),[sp(2),['Showing data from 14s ago.','d']],[sp(2),['ci-watch got the same error.','d']]]}));
 if(p.v==='gone')return pl(w=>ciPanel(w,M,{after:[[],...err('Rerun reaches nobody: ci-watch is not running.',w-4,M),...para([sp(2)],'/ext restart ci-watch, or esc to dismiss the panel.',w-4,'d')]}));
 if(p.v==='band')return band([{...BAND.ci,body:(w)=>w<40?[g(M,'!','refused','at'),[M?' 14s ago':' refused · 14s ago','at']]:lr([['▸ Pipeline #1482 · 2/4','dd']],[g(M,'!','refused','at'),[' update refused · 14s ago','at']],w,true)},BAND.deploy],W,M);
 if(p.v==='dis')return pl(w=>ciPanel(w,M,{dim:1,after:[[],...err('ci-watch stopped',w-4,M),...para([sp(2)],'/ext restart ci-watch',w-4,'d')]}),'session');
 return pl(w=>ciPanel(w,M))},
st:[['default',{},'—','ci-watch\'s panel with good data, for comparison: inline, under its owner row.',{figs:F3}],
['focused',null,'','Focus is the keys board (H2·38).'],
['loading',{v:'load'},'—','First data not there yet: the box, title and buttons draw at once; the table keeps rows for its spinner, so nothing jumps when runs land.',{figs:F3}],
['empty',{v:'empty'},'—','runs is []: the table says so in ci-watch\'s words; buttons that need a run are disabled by their binding.',{figs:F3}],
['error',{v:'data'},'—','A data update the host refused: the last good data stays drawn; one line names the path, the next its age (14s ago, never a clock time), the last the owner, who got the same error.',{figs:F3}],
['disabled',{v:'dis'},'/ext restart','ci-watch stopped: everything it placed stays, dim, with the fix (decision 0089).',{figs:[[80,0]]}],
['loading · refresh',{v:'refresh'},'—','loading: true with data: the rows stay, a spinner row follows them.',{tag:'variant',figs:[[80,0]]}],
['refused · structure',{v:'struct'},'—','A structure the catalog refuses, at declare or show: nothing of it drawn, only the owner, the path, and what the person can do.',{tag:'variant',figs:F3}],
['refused · in the band',{v:'band'},'—','In a one-row band slot the refusal fits the row: the old summary dims, the mark is on the right; under 40 cols only the mark and the age.',{tag:'variant',figs:F3}],
['refused · owner gone',{v:'gone'},'/ext restart','Rerun pressed while ci-watch is not running: the press reaches nobody, so the host refuses it in place and names the fix. The panel keeps its last data.',{tag:'variant',figs:F3}]]});

/* ==== Plan 42, built: the catalog kinds as orrery-cells draws them (harness/clients/cells/src/catalog.rs).
   Each state is its ratatui snapshot (harness/clients/ratatui/tests/snapshots/catalog__catalog-<id>*.snap),
   drawn bare as the snapshots are: no owner row. The widened kinds of rows 17–30 have no snapshot yet; they
   are drawn from the same code with the nodes of tests/catalog.rs (every_widened_kind_draws_from_a_catalog_node)
   and the props fixtures in harness/clients/conformance/design/props. ==== */
const TN={success:['✓','ok','ok'],error:['✗','er','error'],warning:['!','at','warn'],info:['●','lv','info'],neutral:['·','d','note']};
const cLoad=()=>[spin('lv'),[' loading','d']],cEmpty=e=>[[e||'nothing yet','d']];
const STY={muted:'d',emphasis:'b',code:'ac',error:'er',success:'ok',warning:'at'};
const NA=(n,why)=>[n,null,'',why];
const bdef=o=>def({list:1,grp:C2,base:{},...o,st:o.st.map(s=>s[1]===null?s:[s[0],s[1],s[2],s[3],{figs:F3,...(s[4]||{})}])});

/* ---- 40 heading ---- */
const cHead=(t,lv,W)=>{const o=para([],t,W,'b ac'),n=Math.max(1,Math.min(W,Math.max(...o.map(len))));if(lv===1)o.push([['━'.repeat(n),'ac']]);else if(lv===2)o.push([['─'.repeat(n),'dd']]);return o};
bdef({id:'heading',no:'40',name:'heading',
desc:'A title inside an extension\'s UI: bold accent text that wraps and never truncates. Its level reads without colour by the rule under it: level 1 ━, level 2 ─, level 3 none; the rule is as wide as the longest line. No keys, no focus. Text form: the text.',
vs:'Agent CLIs print markdown # headings, whose level is lost once the # is stripped or colour is off. Here the level is a drawn rule, the same at 80 and 40 columns and in mono.',
node:['heading',{text:'string* (bindable)',level:'1 | 2 | 3 (default 1)',common:'key, visible'}],
fn:(p,W)=>p.v==='all'?[...cHead('Pipeline #1482',1,W),...cHead('Failed jobs',2,W),...cHead('preview-deploy',3,W)]:cHead(p.t||'Pipeline #1482',p.l||1,W),
st:[['default',{},'—','level 1 (snapshot catalog-heading-default): ━ under the text, as wide as it.'],
NA('focused','A heading never takes focus.'),NA('loading','Nothing to load: a heading arrives with its text.'),NA('empty','text is required: a heading without it is refused when shown, naming the path (H2·39).'),NA('error','A refused structure draws nothing of it (H2·39).'),NA('disabled','Rewound: dim with its turn.'),
['level 2',{t:'Failed jobs',l:2},'—','─ under it: lighter than level 1, still a rule in mono.',{tag:'variant'}],
['level 3',{t:'preview-deploy',l:3},'—','No rule: bold accent alone; in mono, bold.',{tag:'variant'}],
['long · wraps',{t:'Failed jobs on feat/retry-webhooks over the last twenty runs',l:2},'—','Wraps at word breaks, never truncates; the rule takes the longest line.',{tag:'variant'}],
['the three levels',{v:'all'},'—','The conformance fixture (catalog-heading.jsonl): a column of the three levels.',{tag:'variant'}]]});

/* ---- 41 text · spans ---- */
const SPANS=[['e2e','bold'],[' is running '],['4:05','elapsed'],[' · press '],['Enter','kbd'],[' to open '],['test/webhooks/retry.test.ts','file'],[' or run '],['pnpm test','code'],[' (dim note)','dim']];
const cSpans=(ss,M)=>[ss.flatMap(([t,s])=>s==='code'?[M?['`'+t+'`','b']:[t,'ac']]:s==='kbd'?[['[','dd'],[t,'d2'],[']','dd']]:[[t,{bold:'b',dim:'d',file:'ac u',elapsed:'d'}[s]||'i']])];
bdef({id:'text-spans',no:'41',name:'text · spans',
desc:'text widened with inline spans, one line that wraps: bold, dim, code (accent; in mono it keeps its backticks and turns bold), kbd ([Enter]), a file reference (accent, underlined) and elapsed time (dim). A text without spans draws as board 1.12. Text form: the spans\' text joined.',
vs:'Agent CLIs style inline text with markdown, which an extension cannot use without shipping a markdown renderer. Spans are data: every client styles them the same, and mono keeps code and keys readable.',
node:['text',{value:'string (when spans is empty)',style:'as board 1.12',spans:'{ text*, style?: "bold" | "dim" | "code" | "kbd" | "file" | "elapsed" }[] · plan 42'}],
fn:(p,W,M)=>cSpans(SPANS,M),
st:[['default',{},'—','Snapshot catalog-text: every span style in one line. Wrapped lines indent four cells under the first word.'],
NA('focused','Not focusable: a file span is a reference, not a link.'),NA('loading','A text arrives whole; board 1.12 shows a streaming caret.'),NA('empty','No spans and no value: zero rows.'),NA('error','A span with an unknown style is refused when shown, naming the path (H2·39).'),NA('disabled','Rewound: dim with its turn.')]});

/* ---- 42 badge ---- */
const cBadge=(t,tn)=>{const [gl,c]=TN[tn||'neutral'];return[[gl+' '+t,c]]};
const BADGES=[['passed','success'],['failing','error'],['flaky','warning'],['running','info'],['skipped']];
bdef({id:'badge',no:'42',name:'badge',
desc:'A status word with a tone: success ✓, error ✗, warning !, info ●, neutral ·. The glyph carries the tone without colour, so mono loses nothing. One row; a long word truncates with …. Also inside a table cell. No keys. Text form: glyph and word.',
vs:'CI and agent CLIs colour a status word and nothing else, which reads as plain text under NO_COLOR. A badge always leads with its glyph.',
node:['badge',{text:'string* (bindable)',tone:'"success" | "error" | "warning" | "info" | "neutral" (default)',common:'key, visible'}],
fn:(p,W)=>p.v==='row'?rowL(BADGES.map(([t,tn])=>({w:t.length+2,fn:()=>[cBadge(t,tn)]})),W):[cBadge(p.t||'failing',p.tn||'error')],
st:[['default',{},'—','tone error.'],
NA('focused','A badge never takes focus.'),NA('loading','Nothing to load; a running state is tone info.'),NA('empty','text is required.'),NA('error','A refused structure draws nothing of it (H2·39).'),NA('disabled','Rewound: dim with its turn.'),
['success',{t:'passed',tn:'success'},'—','',{tag:'variant'}],['warning',{t:'flaky',tn:'warning'},'—','',{tag:'variant'}],['info',{t:'running',tn:'info'},'—','',{tag:'variant'}],['neutral',{t:'skipped',tn:'neutral'},'—','No tone: ·, dim.',{tag:'variant'}],
['a row of badges',{v:'row'},'—','The conformance fixture: a row without wrap, so at 40 cols each badge is squeezed and truncated (✓ pas…). A row with wrap would move them to a second row (board 1.22).',{tag:'variant'}]]});

/* ---- 43 callout ---- */
const cCall=(tn,ti,tx,W,M)=>{const [gl,c,word]=TN[tn],mark=[g(M,gl,word,c),sp(1)];return ti?[hfit([...mark,[ti,'b']],W),...para([sp(2)],tx,W,'i')]:para(mark,tx,W,'i')};
const CALL={error:['preview-deploy failed','upload: 403 from preview host. The token expired at 14:02: run `ci login` and rerun the job.'],warning:[null,'4 tests flaked in the last 20 runs.'],info:[null,'ci-watch follows the run on this branch.'],success:['All green','Every job passed.']};
bdef({id:'callout',no:'43',name:'callout',
desc:'A boxed-in remark without a box: a tone glyph (in mono its word, [error]), an optional bold title, then the text, wrapped and indented under it. Tones: error, warning, info, success. No keys. Text form: glyph, title, text.',
vs:'Agent CLIs print warnings as coloured lines that read as ordinary text under NO_COLOR. A callout leads with its glyph, or its word in mono.',
node:['callout',{tone:'"info" | "warning" | "error" | "success"*',title:'string? (bindable)',text:'string* (bindable)',common:'key, visible'}],
fn:(p,W,M)=>p.v==='pair'?[...cCall('error',...CALL.error,W,M),[],...cCall('warning',...CALL.warning,W,M)]:cCall(p.tn||'error',...CALL[p.tn||'error'],W,M),
st:[['default',{},'—','tone error with a title: the text indents two cells under the glyph.'],
NA('focused','A callout never takes focus.'),NA('loading','Nothing to load.'),NA('empty','text is required.'),NA('error','A refused structure draws nothing of it (H2·39).'),NA('disabled','Rewound: dim with its turn.'),
['warning · no title',{tn:'warning'},'—','Without a title the text follows the glyph; in mono its lines indent under the word.',{tag:'variant'}],
['info',{tn:'info'},'—','',{tag:'variant'}],['success',{tn:'success'},'—','',{tag:'variant'}],
['two in a column',{v:'pair'},'—','The conformance fixture: a column with gap 1.',{tag:'variant'}]]});

/* ---- 44 kv ---- */
const KV=[['branch','feat/retry-webhooks'],['started','3m ago by maya'],['trigger','push']];
function cKv(items,W,o={}){if(!items.length)return[o.loading?cLoad():cEmpty(o.empty)];
 const lw=Math.max(1,Math.min(Math.floor(W/3),Math.max(...items.map(i=>[...i[0]].length))));
 const st=W<52&&items.some(i=>lw+2+[...i[1]].length>W);
 const out=items.flatMap(([k,v])=>st?[[[tr(k,W),'d']],...para([sp(2)],v,W,'i')]:para([[ps(k,lw),'d'],sp(2)],v,W,'i'));
 if(o.loading)out.push(cLoad());return out}
bdef({id:'kv',no:'44',name:'kv',
desc:'Key-value pairs: labels dim in a column as wide as the longest (at most a third of the width), values beside them. Under 52 cols, when any value would not fit beside its label, every value moves under its label, indented two. A data kind: empty and loading. Text form: label value per line.',
vs:'CLIs print key: value lines whose values wrap under the keys at 40 cols. kv keeps a column when it fits and stacks every pair alike when it does not.',
node:['kv',{items:'{ label*, value* }[] (bindable, each)',empty:'string?',loading:'boolean',common:'key, visible'}],
fn:(p,W)=>cKv(p.long?[['branch','feat/retry-webhooks-against-the-test-clock'],...KV.slice(1)]:p.none?[]:KV,W,{empty:p.empty,loading:p.loading}),
st:[['default',{},'—','Three pairs; the label column is 7 + 2.'],
NA('focused','kv never takes focus; copying a value is a later key (plan 42).'),
['loading',{none:1,loading:1},'—','loading with no items: one spinner row.'],
['empty',{none:1,empty:'no run on this branch yet'},'—','No items: the extension\'s empty text, dim; without one, "nothing yet".'],
NA('error','A refused update keeps the last good pairs (H2·39).'),NA('disabled','Rewound: dim with its turn.'),
['long value',{long:1},'—','At 40 the branch does not fit beside its label, so every pair stacks; the value breaks inside the word.',{tag:'variant'}],
['loading · with items',{loading:1},'—','The pairs stay drawn and the spinner row follows them, so nothing jumps.',{tag:'variant'}]]});

/* ---- 45 link ---- */
const cLink=(l,h,W,on)=>{const x=hfit([[l,'ac u'],...(h!==l?[sp(1),['('+h+')','d']]:[])],W);return on?sel(x):x};
bdef({id:'link',no:'45',name:'link',
desc:'A label, accent and underlined, then the real target in parentheses when it differs, so a link never hides where it goes. At 40 the target truncates first. The host opens it, never the extension. Text form: label (href).',
vs:'Terminals make URLs clickable by guessing, and markdown links hide their target. Here the target is always printed, and opening goes through the host.',
node:['link',{label:'string* (bindable)',href:'string* (bindable): shown when it differs from label',common:'key, visible'}],
fn:(p,W)=>[p.bare?cLink('https://ci.example.com/runs/1482','https://ci.example.com/runs/1482',W):cLink('run #1482','https://ci.example.com/acme/app/runs/1482',W,p.on)],
st:[['default',{},'—','The target follows the label in parentheses, dim.'],
['focused',{on:1},'tab next control','Drawn selected while it has focus. Enter does not open it in the TUI yet (plan 42, W3.1).'],
NA('loading','Nothing to load.'),NA('empty','label and href are required.'),NA('error','A refused structure draws nothing of it (H2·39).'),NA('disabled','Rewound: dim with its turn.'),
['bare · label is the target',{bare:1},'—','When label and href are the same, the target is not printed twice.',{tag:'variant'}]]});

/* ---- 46 code ---- */
const CODE="it('retries once', async () => {\n  vi.useFakeTimers();\n  await retry(send, { times: 1 });\n});";
const cCode=(code,W,M,o={})=>{const rows=code.replace(/\n+$/,'').split('\n'),f=o.start||1,nw=String(Math.max(1,f+rows.length-1)).length;
 return[[['┌ ','dd'],[o.lang||'','d']],...rows.map((r,i)=>{const n=f+i,hi=(o.hl||[]).includes(n);return hfit([hi?['┃ ',M?'i':'ac']:['│ ','dd'],...(o.ln?[[pr(String(n),nw)+' ',hi?'b':'d']]:[]),[r,hi?'b':'i']],W)}),[['└','dd']]]};
bdef({id:'code',no:'46',name:'code',
desc:'Code under a │ gutter that opens with ┌ and its language and closes with └. Optional line numbers from start; a highlighted line takes a heavy ┃ gutter and bold text, so it reads in mono. Long lines truncate with …, never wrap. Text form: the code.',
vs:'Agent CLIs print fenced code that wraps at 40 cols and loses its line numbers. Here numbers and the highlight are data, and a long line truncates instead of breaking the code.',
node:['code',{code:'string* (bindable)',language:'string? (a hint shown after ┌)',lineNumbers:'boolean',start:'number (default 1)',highlight:'number[] (line numbers)',common:'key, visible'}],
fn:(p,W,M)=>p.v==='plain'?cCode('pnpm test:e2e --filter checkout',W,M):p.v==='long'?cCode("gh run view 1482 --log-failed --job preview-deploy | grep -n 'upload: 403 from preview host'",W,M,{lang:'sh'}):cCode(CODE,W,M,{lang:'ts',ln:1,start:41,hl:[42]}),
st:[['default',{},'—','ts, numbered from 41, line 42 highlighted.'],
NA('focused','Not focusable yet; copy is a later key (plan 42).'),NA('loading','A code node arrives whole.'),NA('empty','code is required.'),NA('error','A refused structure draws nothing of it (H2·39).'),NA('disabled','Rewound: dim with its turn.'),
['plain',{v:'plain'},'—','No language, no numbers: ┌ alone.',{tag:'variant'}],
['long line',{v:'long'},'—','Truncated with …: a command is never broken across rows.',{tag:'variant'}]]});

/* ---- 47 table · plan 42 ---- */
const TCOLS=[{title:'job'},{title:'time',align:'right',priority:2},{title:'triggered by',priority:1},{title:'status',priority:3}];
const TROWS=[['lint','0:41','maya pushed feat/retry-webhooks','passed'],['e2e','7:02','maya pushed feat/retry-webhooks',{text:'failed',style:'error'}]];
function cTable(columns,rows,W,M,o={}){const n=columns.length,prio=j=>columns[j].priority==null?Infinity:columns[j].priority,txt=c=>typeof c==='string'?c:c.text;
 const drop=Array(n).fill(0);[...Array(n).keys()].slice(1).sort((a,b)=>(prio(a)-prio(b))||b-a).forEach((j,k)=>drop[j]=n-k);
 const cols=columns.map((c,j)=>({h:c.title,w:Math.min(40,Math.max([...c.title].length,...rows.map(r=>r[j]==null?0:[...txt(r[j])].length))),a:c.align==='right'?'r':null,p:drop[j],flex:j===0}));
 const out=table(cols,rows.map(r=>({c:r.map(x=>typeof x==='string'||M||!STY[x.style]?txt(x):[x.text,STY[x.style]])})),W,{sel:o.sel});
 if(o.loading)out.push([sp(2),spin('d'),[' loading','d']]);else if(!rows.length)out.push([sp(2),[o.empty||'nothing yet','d']]);
 return out.map(l=>hfit(l,W))}
bdef({id:'table42',no:'47',name:'table · plan 42',
desc:'Board 1.14\'s table opened to extensions and widened: align per column, a priority per column (when narrow the lowest priority drops first, then the rightmost; the first column never drops), a rowAction sent with the chosen row, and empty and loading. A styled cell (error, success, …) keeps its text in mono.',
vs:'As board 1.14: a table degrades by dropping columns, not by wrapping. The extension says which columns go first.',
node:['table',{columns:'(string | { title*, align?: "left" | "right" | "center", priority? })[]',rows:'(string | { text, style })[][] (bindable)',rowAction:'string?: sent as ui.intent { node, action, value: the row }',empty:'string?',loading:'boolean'}],
fn:(p,W,M)=>p.v==='empty'?cTable([{title:'job'},{title:'status'}],[],W,M,{empty:'no runs on this branch yet'}):p.v==='load'?cTable([{title:'job'},{title:'status'}],[['lint','passed']],W,M,{loading:1}):cTable(TCOLS,TROWS,W,M,{sel:p.on?0:null}),
st:[['default',{},'—','time is right-aligned. At 40, triggered by (priority 1) drops first, then time (2); job and status stay.'],
['focused',{on:1},'↑↓ row|enter open-run|tab next control','rowAction open-run: the cursor row is selected; Enter sends ui.intent { node: "runs", action: "open-run", value: 0 }.'],
['loading',{v:'load'},'—','loading with rows: they stay, a spinner row follows them.'],
['empty',{v:'empty'},'—','No rows: the header stays, the extension\'s empty text under it.'],
NA('error','A refused update keeps the last good rows (H2·39).'),NA('disabled','Rewound: dim with its turn.')]});

/* ---- 48 tree · plan 42 ---- */
const TREE=[{label:'src',expanded:true,children:[{label:'webhooks',children:[{label:'retry.rs'}]},{label:'main.rs'}]}];
function cTree(nodes,W,o={}){if(!nodes.length)return[o.loading?cLoad():cEmpty(o.empty)];const out=[];
 const walk=(n,d,p)=>{const kids=n.children||[],open=!!n.expanded,dir=kids.length>0||open;
  const l=hfit([['│ '.repeat(d),'dd'],[(dir?(open?'▾':'▸'):'·')+' ',d===0?'d':'dd'],[n.label,'i'],...(!open&&kids.length?[['  '+kids.length,'d']]:[])],W);out.push(o.cur===p?sel(l):l);
  if(!(dir&&open))return;if(!kids.length){out.push([['│ '.repeat(d+1),'dd'],['(empty)','d']]);return}kids.forEach((c,i)=>walk(c,d+1,p+'/'+i))};
 nodes.forEach((n,i)=>walk(n,0,'/'+i));return out}
bdef({id:'tree42',no:'48',name:'tree · plan 42',
desc:'Board 1.15\'s tree opened to extensions with a selection action: ↑↓ move over the open rows, Enter sends the node\'s id. Open or closed is local to each client. A closed folder shows how many children it holds. A data kind: empty and loading.',
vs:'As board 1.15. An extension gets the chosen node\'s id back, never a key event.',
node:['tree',{nodes:'{ label*, id?, expanded?, children? }[] (bindable)',action:'string?: sent as ui.intent { node, action, value: id }',empty:'string?',loading:'boolean'}],
fn:(p,W)=>p.v==='empty'?cTree([],W,{empty:'no files match'}):p.v==='load'?cTree([],W,{loading:1}):cTree(TREE,W,{cur:p.on?'/0/1':null}),
st:[['default',{},'—','src open, webhooks closed (1 child).'],
['focused',{on:1},'↑↓ move|→ open|← close|enter open','The cursor on main.rs: Enter sends ui.intent { node: "t", action: "open", value: "src/main.rs" }.'],
['loading',{v:'load'},'—','No nodes yet: one spinner row.'],
['empty',{v:'empty'},'—','No nodes: the extension\'s empty text.'],
NA('error','A refused update keeps the last good tree (H2·39).'),NA('disabled','Rewound: dim with its turn.')]});

/* ---- 49 stream · plan 42 ---- */
const LV={error:['✗','er','error'],warn:['!','at','warn'],info:['●','lv','info'],debug:['·','dd','debug']};
const hms=ms=>{const s=Math.floor(ms/1000)%86400;return[s/3600|0,(s/60|0)%60,s%60].map(x=>String(x).padStart(2,'0')).join(':')};
const SLINES=[['uploading 14 artifacts','info',1761900000000],['token expires in 2m','warn',1761900004000],['upload: 403 from preview host','error',1761900009000],['retry 1 of 3']];
function cStream(lines,W,M,o={}){if(!lines.length)return[o.loading?cLoad():cEmpty(o.empty)];
 const out=lines.map(([t,lv,ts])=>{const r=ts?[[hms(ts),'dd'],sp(1)]:[];if(lv){const [gl,c,w]=LV[lv];r.push(g(M,gl,w,c),sp(1))}r.push([t,lv==='error'?'er':lv==='debug'?'d':'d2']);return hfit(r,W)});
 if(o.loading)out.push(cLoad());return out}
bdef({id:'stream42',no:'49',name:'stream · plan 42',
desc:'Board 1.18\'s stream opened to extensions, each line with an optional level (error ✗, warn !, info ●, debug ·; in mono its word) and timestamp. The time is the line\'s clock time in UTC, HH:MM:SS. Long lines truncate. A data kind: empty and loading.',
vs:'Log tails colour the level and nothing else. The glyph keeps the level in mono, and the time column lines up.',
node:['stream',{id:'string*',lines:'{ text*, level?: "error" | "warn" | "info" | "debug", ts?: epoch ms }[] (bindable)',empty:'string?',loading:'boolean'}],
fn:(p,W,M)=>p.v==='load'?cStream([],W,M,{loading:1}):p.v==='empty'?cStream([],W,M,{empty:'no deploy output yet'}):cStream(SLINES,W,M),
st:[['default',{},'—','Three levelled, timed lines and one plain line. At 40 the error line truncates.'],
NA('focused','A stream never takes focus.'),
['loading',{v:'load'},'—','No lines yet: one spinner row.'],
['empty',{v:'empty'},'—','No lines: the extension\'s empty text.'],
NA('error','A refused update keeps the last good lines (H2·39).'),NA('disabled','Rewound: dim with its turn.')]});

/* ---- 50 stat ---- */
const cStat=(l,v,ch,tn,W,M)=>[[[tr(l,W),'d']],hfit([[v,'b'],...(ch?[[' '+ch,M?'d':tn?TN[tn][1]:'d']]:[])],W)];
bdef({id:'stat',no:'50',name:'stat',
desc:'A label (dim), then a value (bold) and an optional change coloured by its tone. Two rows, each truncated to the width. Text form: label, value, change.',
vs:'Dashboards in a terminal print numbers as plain lines. A stat keeps label and value apart, and in a row with wrap it reflows at 40 (board 1.22).',
node:['stat',{label:'string*',value:'string*',change:'string?',tone:'"success" | "error" | "warning" | "info" | "neutral"? (the change\'s colour)',common:'key, visible'}],
fn:(p,W,M)=>p.v==='load'?[[[tr('p95 latency',W),'d']],cLoad()]:p.v==='empty'?[[[tr('p95 latency',W),'d']],cEmpty('no runs yet')]:p.v==='none'?cStat('passed','2/4',null,null,W,M):p.v==='ok'?cStat('duration','7:57','−41s','success',W,M):p.v==='long'?cStat('median time to first review across the last twenty pull requests','3h 12m','−18% vs last month','success',W,M):cStat('p95 latency','1,240 ms','+12%','warning',W,M),
st:[['default',{},'—','A change with tone warning.'],
NA('focused','A stat never takes focus.'),['loading',{v:'load'},'—','Snapshot catalog-stat-loading: the label stays, a spinner row takes the value.'],['empty',{v:'empty'},'—','Snapshot catalog-stat-empty: the label, then the extension\'s empty text.'],NA('error','A refused update keeps the last good value (H2·39).'),NA('disabled','Rewound: dim with its turn.'),
['no change',{v:'none'},'—','',{tag:'variant'}],['success',{v:'ok'},'—','',{tag:'variant'}],
['long label',{v:'long'},'—','Label and change truncate with …; the value stays.',{tag:'variant'}]]});

/* ---- 51 files ---- */
const FILES=[['src/webhooks/retry.rs','modified',12,3],['src/webhooks/clock.rs','added',48,null],['src/webhooks/legacy_backoff.rs','deleted',null,96],['tests/webhooks/retry_against_the_test_clock.rs','renamed',2,2]];
const FS={added:['A','ok'],deleted:['D','er'],renamed:['R','lv'],modified:['M','at']};
const fileRow=([path,s,a,d],on,W,M)=>{const [gl,c]=FS[s],right=[];if(a!=null)right.push(['+'+a,M?'d':'ok']);if(d!=null){if(right.length)right.push(sp(1));right.push(['−'+d,M?'d':'er'])}
 const room=Math.max(1,W-(4+len(right)+(right.length?1:0)));const l=lr([[on?'❯ ':'  ','ac'],[gl,M?'b':c],sp(1),[T.trL(path,room),on?'b':s==='deleted'?'d':'i']],right,W,true);return on?sel(l):l};
function cFiles(fs,W,M,o={}){if(!fs.length)return[o.loading?cLoad():cEmpty(o.empty)];const out=fs.map((f,i)=>fileRow(f,o.cur===i,W,M));if(o.loading)out.push(cLoad());return out}
bdef({id:'files',no:'51',name:'files',
desc:'Changed files: the status as a letter (A added, M modified, D deleted, R renamed; it reads in mono), the path cut from the left so its end stays, +/− right-aligned. With an action, ↑↓ move and Enter sends the path; the host shows its diff. A data kind: empty and loading.',
vs:'git status in a CLI wraps long paths and colours the status only. files keeps one row per file at any width, the file name always visible.',
node:['files',{files:'{ path*, status: "added" | "modified" | "deleted" | "renamed", add?, del? }[] (bindable)',action:'string?: sent as ui.intent { node, action, value: path }',empty:'string?',loading:'boolean'}],
fn:(p,W,M)=>p.v==='empty'?cFiles([],W,M,{empty:'no changes on this branch'}):p.v==='load'?cFiles([],W,M,{loading:1}):p.v==='more'?cFiles(FILES.slice(0,1),W,M,{loading:1}):cFiles(FILES,W,M,{cur:p.on?1:null}),
st:[['default',{},'—','At 40 the long renamed path is cut from the left: …_test_clock.rs.'],
['focused',{on:1},'↑↓ move|enter show diff|tab next control','The cursor on clock.rs: Enter sends ui.intent { node: "changed", action: "show-diff", value: "src/webhooks/clock.rs" }.'],
['loading',{v:'load'},'—','No files yet: one spinner row.'],
['empty',{v:'empty'},'—','No files: the extension\'s empty text.'],
NA('error','A refused update keeps the last good list (H2·39).'),NA('disabled','Rewound: dim with its turn.'),
['loading · with files',{v:'more'},'—','The files stay, a spinner row follows them.',{tag:'variant'}]]});

/* ---- 52 form · plan 42 ---- */
const FIELDS=[['Title','','what broke',0,'a title is needed'],['Retries','','0–5'],['Draft','toggle'],['Severity','radio'],['Labels','multi']];
function cForm(W,M,o={}){const wide=W>=60,lw=14,c=o.cur;const fv=f=>f==='toggle'?(M?'[on]':'◉ on'):f==='radio'?(M?'( ) low  (•) high':'○ low  ● high'):f==='multi'?(c===4?'›':'')+(M?'[ ] bug  [x] ci':'□ bug  ■ ci'):'';
 const out=[];FIELDS.forEach(([lab,kind,ph,,e],i)=>{const on=c===i,v=fv(kind),shown=v||ph,vc=v?'i':'d',arrow=[on?'❯ ':'  ',on?'ac':''];
  if(wide){const r=hfit([arrow,[ps(lab,lw),on?'b':'d'],[shown,vc],...(on?[[' ','cur']]:[])],W);out.push(on?sel(r):r)}
  else{out.push(hfit([arrow,[lab,on?'b':'d']],W));const r=hfit([sp(4),[shown,vc]],W);out.push(on?sel(r):r)}
  if(e)out.push(...para([sp(wide?lw+2:4),g(M,'✗','error','er'),sp(1)],e,W,'er'))});
 out.push([sp(2),['[ Create issue ]','b'],sp(0)]);return out}
bdef({id:'form42',no:'52',name:'form · plan 42',
desc:'Board 1.21\'s form opened to extensions and widened: placeholder; a field error under it; number min, max, step (the range is the placeholder); toggle style for bool (◉ on / ○ off); radio style for a choice; multi for picks (■ □). A label column from 60 cols, stacked under. Mono uses [on], (•), [x].',
vs:'As board 1.21. Every widened style has a text mark, so a form reads the same without colour.',
node:['form',{fields:'{ name*, label*, kind, required, placeholder?, pattern?, error?, min?, max?, step?, style?: "toggle" | "radio", multi?, default? }[]',submit:'string (the button\'s label)',action:'string: sent with every value'}],
fn:(p,W,M)=>cForm(W,M,{cur:p.on?4:null}),
st:[['default',{},'—','Title is empty: its placeholder and its error. Retries shows its range.'],
['focused',{on:1},'↑↓ field|←→ pick|space toggle|tab next control','The cursor on Labels; › marks the pick under it. Space toggles it; the submit row sends every value.'],
NA('loading','A form has no loading; its submit row shows a spinner while saving (board 1.21).'),NA('empty','A form with no fields is refused when shown.'),
NA('error','Field errors are data: shown under the field, as Title here.'),NA('disabled','Rewound: dim with its turn.')]});

/* ---- 53 textarea ---- */
function cArea(W,M,o={}){const on=!!o.on,typing=on&&!!o.typing,text=o.value||'',iw=Math.max(1,W-4);
 let body=!text&&!typing?[[[tr(o.ph==null?'What changed, and why':o.ph,iw),'d']]]:text.split('\n').flatMap(l=>l?para([],l,iw,'i'):[[]]);
 if(typing){const last=body[body.length-1];if(len(last)<iw)last.push([' ','cur']);else body.push([[' ','cur']])}
 const tall=Math.max(1,o.rows||4);if(body.length>tall){const cut=body.length-tall+1;body=body.slice(cut);body.unshift([['↑ '+cut+' more','d']])}
 while(body.length<tall)body.push([]);
 const out=box(body,W,{k:on?'h':'r',c:on?(M?'i':'ac'):'dd',t:[[o.label||'Commit message','b']]});
 if(on)out.push(keys(typing?'esc done|enter new line':'enter type',W,2));return out}
bdef({id:'textarea',no:'53',name:'textarea',
desc:'Several lines in a titled box, rows tall. Focused, the border turns heavy and accent; Enter starts typing, and while typing Enter is a new line, Esc leaves typing, and the client\'s submit chord sends the text with the action. Taller than its rows, the end stays in view and the rest is counted (↑ N more).',
vs:'Agent CLIs have one prompt for long text. A textarea is a field in an extension\'s panel that never takes the prompt\'s keys until you enter it.',
node:['textarea',{name:'string*',label:'string?',placeholder:'string?',rows:'number (default 3)',value:'string?',action:'string: sent as ui.intent { node, action, value: text }'}],
fn:(p,W,M)=>cArea(W,M,p.v==='filled'?{value:'fix(webhooks): retry against the test clock\n\nThe retry loop read the wall clock, so the e2e run flaked.'}:p.v==='over'?{label:'PR body',rows:2,value:'one\ntwo\nthree\nfour'}:p.v==='typing'?{on:1,typing:1,value:'fix(webhooks): retry\n'}:{on:p.v==='on'}),
st:[['default',{},'—','Empty: the placeholder, dim, in a box 4 rows tall.'],
['focused',{v:'on'},'enter type|tab next control','Heavy accent border; the key hint under it.'],
NA('loading','A textarea has no loading.'),NA('empty','The default is the empty state.'),NA('error','A refused structure draws nothing of it (H2·39).'),NA('disabled','Rewound: dim with its turn.'),
['typing',{v:'typing'},'esc done|enter new line','Typing: Enter made a new line and the caret sits on it. Esc leaves typing first (the inner mode), a second Esc dismisses the surface.',{tag:'variant'}],
['filled',{v:'filled'},'—','A value from the extension. At 40 it wraps past 4 rows: the end stays, ↑ 2 more.',{tag:'variant'}],
['overflow',{v:'over'},'—','rows 2 with four lines: ↑ 3 more, then the last line.',{tag:'variant'}]]});

/* ---- 54 task · pipeline ---- */
const TICK=(s,M)=>M?{done:['[x]','i'],active:['[>]','b'],failed:['[!]','b'],skipped:['[-]','d'],pending:['[ ]','d']}[s]:{done:['✓','ok'],active:['◼','ac'],failed:['✗','er'],skipped:['–','dd'],pending:['○','dd']}[s];
const cTask=(its,W,M,pipe)=>its.flatMap(([t,s],i)=>[...(i&&pipe?[[['│','dd']]]:[]),hfit([TICK(s,M),[' '+t,{active:'b',done:'d',skipped:'dd',failed:'er'}[s]||'i']],W)]);
bdef({id:'task-pipeline',no:'54',name:'task · pipeline',
desc:'task with style pipeline: the steps top to bottom, joined by │ so the order reads as a flow. Marks as board 1.19: ✓ done, ◼ running, ○ pending, ✗ failed, – cancelled; mono [x] [>] [ ] [!] [-].',
vs:'CI CLIs draw pipelines as a horizontal chain that wraps at 40 cols. A vertical pipeline fits any width.',
node:['task',{items:'{ label*, status: "done" | "running" | "pending" | "failed" | "cancelled" }[] (bindable)',style:'"list" (default) | "pipeline" · plan 42'}],
fn:(p,W,M)=>p.v==='load'?[...cTask([['build','done']],W,M,1),cLoad()]:p.v==='empty'?[cEmpty('no steps yet')]:cTask(p.v==='fail'?[['build','done'],['test','failed'],['deploy','skipped']]:[['build','done'],['test','active'],['deploy','pending']],W,M,1),
st:[['default',{},'—','build done, test running, deploy pending.'],
NA('focused','A task never takes focus.'),['loading',{v:'load'},'—','Snapshot catalog-widened-task-loading: the steps so far, then a spinner row.'],['empty',{v:'empty'},'—','Snapshot catalog-widened-task-empty: no items, the extension\'s empty text.'],
['error',{v:'fail'},'—','test failed, deploy cancelled: the ✗ and – carry it in mono as [!] and [-].'],NA('disabled','Rewound: dim with its turn.')]});

/* ---- 55 a person's own client: acme.gantt, native and its fallback ---- */
const GT=[['retry webhooks',0,3,'done'],['test clock',2,5,'running',.6],['docs',5,7,'pending'],['release',9,10,'milestone']];
const GDAYS=['M','T','W','T','F','M','T','W','T','F'],TODAY=4,GG={done:'✓',running:'●',pending:'○',milestone:'◆'};
function gantt(W,M,o={}){const lw=W>=60?16:12,dw=Math.max(1,Math.floor((W-lw-2)/10));
 const out=[lr([['Release 0.25','b']],[['Oct 27 – Nov 7','d']],W,true),[sp(lw+1),...GDAYS.map((d,i)=>[ps(d,dw),i===TODAY?'b ac':'d'])]];
 GT.forEach(([n,s,e,st,f],r)=>{const cells=[];for(let i=0;i<10;i++){const k=i-s,span=e-s;let ch=' ',c='';
   if(st==='milestone'){if(i===s){ch='◆';c='at'}}else if(i>=s&&i<e){const done=st==='done'||(st==='running'&&k<Math.round(span*f));ch=done?'█':'░';c=done?(st==='done'?'ok':'ac'):'dd'}
   cells.push(st==='milestone'?[i===s?'◆'+' '.repeat(dw-1):' '.repeat(dw),c]:[ch.repeat(dw),c])}
  const l=[[GG[st],{done:'ok',running:'lv',pending:'dd',milestone:'at'}[st]],[' '+ps(n,lw-2),o.sel===r?'b':'i'],sp(1),...cells];out.push(o.sel===r?sel(l):l)});
 if(o.sel!=null)out.push(keys('↑↓ task|enter open|tab next control',W,2));return out}
const GFB={columns:[{title:'task'},{title:'start',priority:1},{title:'end',priority:2},{title:'status'}],rows:[['retry webhooks','Oct 27','Oct 29',{text:'done',style:'success'}],['test clock','Oct 29','Nov 3',{text:'running',style:'emphasis'}],['docs','Nov 3','Nov 5',{text:'pending',style:'muted'}],['release','Nov 6','Nov 6',{text:'milestone',style:'warning'}]]};
const fallbackBox=(W,M)=>box(cTable(GFB.columns,GFB.rows,W-4,M),W,{k:'x',t:[['acme.gantt','d']],r:[['ext','d']],c:'dd'});
def({id:'own-client',list:1,no:'55',name:'A person\'s own client: acme.gantt',grp:C2,
desc:'acme-client is a ratatui client built from orrery-client-ratatui with one component of its own: .component("acme.gantt", acme::Gantt) (decision 0093). It draws acme.gantt natively. Every other client draws the fallback acme declared in [[provides.elements]], a catalog table in a dashed box titled with the id, then, with no catalog, the text form (decision 0086).',
vs:'Pi lets an extension draw a Gantt chart in code, in one terminal. Here the drawing is the person\'s own client, compiled in; the extension sends data, and every client that lacks the drawing still shows the plan as a table.',
node:['custom',{kind:'"acme.gantt"',props:'{ title, from, to, tasks: { name, start, end, status, done? }[] } (acme\'s schema)',fallback:'table: task · start (priority 1) · end (priority 2) · status (decision 0093 §3)','acme-client':'Client::builder().component("acme.gantt", acme::Gantt).run()','text form':'the fallback\'s: "task | start | end | status", a row per task'}],
base:{},
fn:(p,W,M)=>{if(p.v==='fb')return fallbackBox(W,M);if(p.v==='text')return['task | start | end | status',...GFB.rows.map(r=>r.map(x=>typeof x==='string'?x:x.text).join(' | '))].map(t=>[[t,'i']]);return gantt(W,M,{sel:p.sel})},
st:[['default',{},'—','acme-client, natively: a day a column (6 cells at 80, 2 at 40), today bold; █ done, ░ to do, ◆ a milestone. The glyph before each task carries its status in mono.',{figs:F3}],
['focused',{sel:1},'↑↓ task|enter open|tab next control','F6 into it: acme draws its own selection; the keys are still the host\'s (decision 0083).',{figs:[[80,0],[80,1]]}],
NA('loading','acme.gantt arrives whole; a declared placement draws loading under its owner first (board 1.31).'),
NA('empty','No tasks: acme\'s own words, or the fallback table\'s empty text.'),
NA('error','A props that fail acme\'s schema are refused when sent (H2·39), in every client alike.'),
NA('disabled','Rewound: dim with its turn.'),
['the fallback · orrery TUI and Ink',{v:'fb'},'—','Any client without acme.gantt (the stock orrery TUI, Ink): the fallback table in a dashed box titled acme.gantt. At 40 start, then end, drop by priority; status stays. The web shell and the phone draw the same table with kouji-ui (ADE-16, Phone-03).',{tag:'variant',figs:F3}],
['the text form · no catalog',{v:'text'},'—','run -p, session/read and a client without the catalog: the fallback\'s text form.',{tag:'variant',figs:[[80,0]]}]]});

/* ---- 56 the band composed: a panel shows 3 rows, then +N more ---- */
const bandPanel=(W,M,o={})=>frame(W,M,{thread:w=>ciThread(w,M),input:inBox(M,o.sel==null),hint:o.sel!=null?'↑↓ row|esc dismiss|F6 prompt':null,band:w=>{
 const ci=[0,1,2].map(i=>({owner:i?'':'ci-watch',life:i?'':'config',body:o.load&&!i?()=>[spin('lv'),[' ci-watch starting','d']]:o.load?()=>[]:o.stop?(w=>{const mk=[g(M,'✗','error','er'),[' stopped · /ext restart ci-watch','er']];return i?dim(ciRow(i,w)):w<len(mk)+12?[g(M,'✗','error','er'),[' stopped','er']]:lr([['✓ lint · passed','dd']],mk,w,true)}):(w=>ciRow(i,w))})).filter((r,i)=>!o.load||!i);
 const rows=[...(o.load?[{owner:'ci-watch',life:'config',body:()=>[spin('lv'),[' ci-watch starting','d']]}]:ci),...(o.two?[BAND.deploy]:[])];
 const more=o.load?[]:[fit(o.stop&&w<60?[['+1 more · ','d'],['/ext restart ci-watch','er']]:[['+1 more · ','d'],['/ui','b'],[' m moves it to a pane','d']],w)];
 const b=band(rows,w,M,{sel:o.sel});return o.two?[...b.slice(0,3),...more,...b.slice(3)]:[...b,...more]}});
def({id:'band-panels',list:1,no:'56',name:'Band: a composed panel',grp:C1,
desc:'A component placed in the band is drawn as rows, not as its box: its first 3 bound rows under its owner, then +N more with the way to see all of it (/ui, m moves it to a pane). Other placements follow, one row each, owner left, lifetime right. Rows past the band\'s own cap fold as board 1.32 shows.',
vs:'Pi\'s widgets above the editor grow with their content and push the thread. A band panel never takes more than 3 rows: the input stays put, and the rest is one key away.',
node:['dock',{'band':'Placed[], in arrival order','panel rows':'its first 3 bound rows (the table\'s), under its owner · settled 2026-10-31 (plan 42 W0.2)','+N more':'the rows not shown · /ui m moves it to a pane','focus':'F6 selects its first row; ↑↓ move; Esc dismisses it for this session'}],
base:{},
fn:(p,W,M)=>bandPanel(W,M,p),
st:[['default',{},'—','ci-watch\'s panel (board 1.36) in the band: 3 of its 4 jobs, then +1 more. At 40 the time keeps its column; the job truncates.',{figs:F3}],
['focused',{sel:0},'↑↓ row|esc dismiss|F6 prompt','F6 reached the panel: its first row selected; the footer lists the keys.',{figs:F3}],
['loading',{load:1},'—','Declared, not up yet: one row in its owner\'s name; its rows follow.',{figs:[[80,0]]}],
NA('empty','A panel with no rows draws its empty text in one row.'),
['error',{stop:1},'/ext restart','ci-watch stopped: its rows dim, the first carries the fix; too narrow for it, the +N more line does.',{figs:[[80,0],[40,0]]}],
NA('disabled','An overlay has focus: band rows dim with the thread.'),
['with another placement',{two:1},'—','deploy-bot\'s row follows the panel\'s +1 more: each placement keeps its owner and lifetime.',{tag:'variant',figs:F3}]]});

/* ==== Plan 43 (decisions 0098, 0099 §2, 0100): finding, installing and updating extensions. Designed, not built.
   /extensions is one list of every extension, installed or not (board 2.31, built, is the overlay it grows from):
   ● installed · ○ not installed · ↑ an update; an unloaded one is dimmed; a subtitle under each name. Filters
   All · Installed · Updates (tab), / searches, space selects, i u U x l act, enter details, esc backs out.
   Consent is the host's box (board 1.7's colours), one for a batch. The marks are glyphs, so they read without colour. ==== */
const XL=[{id:'ci-watch',v:'1.2.0',up:'1.3.0',k:'pane, tools',on:1,au:'acme',d:'Your CI runs in a pane, with tools to re-run a job.'},
 {id:'mail',v:'0.4.0',up:'0.5.0',k:'tools',on:0,au:'acme',d:'Read and send mail as agent tools.'},
 {id:'anthropic',v:'0.3.0',k:'provider',on:1,bi:1,au:'kouji-dev',d:'Claude models through the Anthropic Messages API, with tool use, prompt caching and usage.'},
 {id:'git',v:'0.2.2',k:'tools',on:1,bi:1,au:'kouji-dev',d:'Git status, diffs, commits and branches as agent tools, without a git install.'},
 {id:'ratatui',v:'0.3.0',k:'client',on:1,bi:1,au:'kouji-dev',d:'The default terminal interface: the conversation, prompts, panes and keys.'},
 {id:'session-sqlite',v:'0.3.0',k:'session store',on:1,bi:1,au:'kouji-dev',d:'Keeps your sessions in a SQLite file on this machine.'},
 {id:'jira',v:'0.4.2',k:'tools, mcp',au:'example',d:'Jira issues as tools through a bundled MCP server.',no:1},
 {id:'buildgraph',v:'1.3.0',k:'tools',au:'example',d:'Which modules a change touches, from your build graph.',no:1},
 {id:'changelog',v:'2.0.0',k:'command',au:'someone-else',d:'Writes a changelog entry from the commits since the last tag.',no:1},
 {id:'ollama',v:'0.3.0',k:'provider',d:'Local models served by Ollama on this machine, with no key and no network.',no:1,bi:1,au:'kouji-dev'}];
const xHead=(t,r,W)=>rule(W,[[t,'b']],[[r||'esc close','d']]);
const xKeys=(s,W)=>keys(s,W,2);
const xBox=(rows,W,M,t,r,c)=>box(rows,W,{t:M?[['[ask] ','b'],[t,'b']]:[[t,'b '+(c||'at')]],r:r?[[r,'d']]:null,c:M?'i':(c||'at'),k:M?'h':'r'});
const xKv=(k,v,W,c,kw)=>para([sp(2),[ps(k,kw||10),'d']],v,W,c||'i');
const xTick=(M,on)=>on?['✓',M?'b':'ok']:sp(2);
const xMark=r=>r.up?['↑','ac']:r.no?['○','d']:['●','ok'];
const xSub=(r,W)=>[r.k,'by '+r.au,...(W<60?[]:[r.d])].join(' · ');
// a row's install steps: compiled and wasm ones fetch a checked release, so they have no dependencies or build
const XSTEP={node:['download','verify','consent','dependencies','build'],bin:['download','verify','consent']};
const xProg=(p,W,M)=>{if(p.s==='ok')return[g(M,'✓','done','ok'),[' '+p.t,'d']];
 if(p.s==='err')return[g(M,'✗','failed','er'),[' '+p.t,'er']];
 const st=XSTEP[p.k],now=()=>p.wait?[g(M,'?','waiting','at')]:[spin('lv')];
 if(W<60)return[...now(),[' '+st[p.at]+(p.t?' · '+p.t:''),'d']];
 return st.flatMap((n,i)=>[...(i?[[' · ','dd']]:[]),[n+' ',i<p.at?'d':i===p.at?'i':'dd'],...(i<p.at?[g(M,'✓','ok','ok')]:i===p.at?[...now(),...(p.t?[[' '+p.t,'d']]:[])]:[['·','dd']])])};
const xRow=(r,W,M,o={})=>{const dd=!r.no&&!r.on,mk=xMark(r);
 let l1=lr([[o.cur?'❯ ':'  ',o.cur?'ac':''],...(o.pick?[xTick(o.M,1),sp(1)]:[sp(2)]),dd?[mk[0],'dd']:mk,sp(1),[r.id,dd?'dd':'b'],[' ('+r.v+')','d']],r.up&&!r.p?[['↑ '+r.up,'ac']]:[],W,true);
 if(o.cur)l1=sel(l1);
 const l2=fit([sp(6),...(r.p?xProg(r.p,W,M):[[tr(xSub(r,W),W-6),dd?'dd':'d']])],W);
 return[l1,l2,...(r.p&&r.p.fix?para([sp(8)],r.p.fix,W,'d'):[])]};
const xList=(W,M,o={})=>XL.map(r=>({...r,...(o.over&&o.over[r.id]||{})})).filter(r=>!(o.drop||[]).includes(r.id)).filter(o.only||(()=>1))
 .flatMap(r=>[...xRow(r,W,M,{cur:o.cur===r.id,pick:(o.pick||[]).includes(r.id),M}),...(o.after&&o.after[0]===r.id?para([sp(6),o.after[1],sp(1)],o.after[2],W,o.after[3]||'d'):[])]);
const xFilt=(f,W,M,c={},fo)=>{const n=W<60,F=[['All',c.a==null?10:c.a],['Installed',c.i==null?6:c.i],['Updates',c.u==null?2:c.u]];
 return lr([xPtr(fo),...F.flatMap(([t,k],i)=>[...(i?[sp(n?1:2)]:[]),i===f?(M?['['+t+' '+k+']','b']:[' '+t+' '+k+' ','btn b']):[' '+t+' '+k+' ','d']])],n?[]:[['←→ filter','dd']],W,true)};
const xPtr=on=>on?['❯ ','ac']:sp(2);
const xSearch=(q,W,r,fo,M)=>{const c=fo?(M?'i':'ac'):'dd',t=q?[[q,'i']]:[['Search extensions…','d']],body=fo?(q?[...t,[' ','cur']]:[[' ','cur'],...t]):t;return box([body],W-4,{k:fo&&M?'h':'r',c,r:r?[[r,'d']]:null}).map(l=>[sp(2),...l])};
const XR=[['session store','session-sqlite'],['provider','anthropic'],['client','ratatui']];
const xRoles=(W,M,miss)=>fit([sp(2),...XR.flatMap(([k,v],i)=>{const m=miss===k;return[...(i?[sp(2)]:[]),m?g(M,'✗','missing','er'):g(M,'✓','ok','ok'),[' '+k,m?'er':'d'],...(W<60?[]:[[' '+(m?'none':v),m?'er':'i']])]})],W);
const XK={80:['space select|i install|u update|x remove|l load/unload','↑↓ move|←→ filter|enter details|esc close'],40:['i install|u update|x remove','l load|enter details|esc close','space select|←→ filter']};
const xFoot=(W,k)=>(k||XK[W<60?40:80]).map(s=>xKeys(s,W));
const xTot=(W,t)=>Array.isArray(t)?fit([sp(2),...t],W):[sp(2),[tr(t||(W<60?'10 · 6 installed · 2 updates':'10 listed · 6 installed · 2 updates · 1 unloaded'),W-2),'d']];
// the batch the boards install: jira, buildgraph, changelog, ollama
const XB=[{id:'jira',v:'0.4.2',au:'example',rt:'node',gr:'net *.atlassian.net · creds jira · spawn node',run:['pnpm install --frozen-lockfile --ignore-scripts','pnpm run build']},
 {id:'buildgraph',v:'1.3.0',au:'example',rt:'compiled',gr:'fs read the workspace · spawn cargo'},
 {id:'changelog',v:'2.0.0',au:'someone-else',rt:'node',gr:'fs read .git',run:['pnpm install --frozen-lockfile --ignore-scripts','pnpm run build']},
 {id:'ollama',v:'0.3.0',au:'Orrery',rt:'compiled',gr:'net localhost:11434'}];
const XBP=['jira','buildgraph','changelog','ollama'];
const xBatch=(W,M,o={})=>{const n=W<60,iw=W-4,off=o.off||[],b=[...para([],'Downloaded and checked; nothing has run yet. Untick any to leave it out.',iw,'d'),[]];
 XB.forEach((x,i)=>{const on=!off.includes(x.id),c=i===(o.cur||0),dc=on?'d':'dd';
  const l=[[c?'❯ ':'  ',c?'ac':''],[on?'■ ':'□ ',on?'ac':'dd'],[x.id+' '+x.v,on?'b':'dd'],...(n?[]:[[' · by '+x.au+' · '+x.rt,dc]])];
  b.push(c?sel(l):l);if(n)b.push([sp(4),[x.au+' · '+x.rt,dc]]);
  b.push(...para([sp(4)],'may '+x.gr,iw,on?'i':'dd'));
  if(x.run)x.run.forEach((cmd,j)=>b.push(...para([sp(4),['$ ','dd']],cmd,iw,on?(j?'b':'i'):'dd')));
  else b.push(...para([sp(4)],'no build step · a checked release',iw,'dd'));
  b.push([])});
 const k=XB.length-off.length;
 b.push(...para([],'Lines marked $ run once, if you say yes; pnpm run build is the author\'s code.',iw,'d'),[]);
 b.push(keys('y install '+k+'|n cancel all',iw),keys('space untick|↑↓ move|d details',iw));
 return xBox(b,W,M,n?'Install '+k+'?':'Install these '+k+' extensions?',n?null:'esc cancel')};
// install steps for one extension (enter on a row of a batch): [state, step, detail]; state ok | run | err | todo
const XS={ok:['✓','ok'],run:null,err:['✗','er'],todo:['·','dd'],ask:['?','at']};
const xStep=([s,n,d],W,M)=>{const gl=s==='run'?spin('lv'):[XS[s][0],XS[s][1]],nc=s==='todo'?'dd':s==='err'?'er b':'i',dc=s==='todo'?'dd':s==='err'?'er':'d';
 return W<60?[[sp(2),gl,sp(1),[n,nc]],...para([sp(4)],d,W,dc)]:para([sp(2),gl,sp(1),[ps(n,13),nc]],d,W,dc)};
// a step [state, name, detail]; ['+', text, cls, lead] a line under the detail column; ['=', text, cls] a paragraph; [] a blank
const xSteps=(L,W,M)=>L.flatMap(x=>!x.length?[[]]:x[0]==='+'?para([sp(W<60?4:17),...(x[3]?[[x[3],'dd']]:[])],x[1],W,x[2]||'d'):x[0]==='='?para([sp(2)],x[1],W,x[2]||'d'):xStep(x,W,M));
const xRemove=(W,M,o={})=>{const b=[...para([],'Deletes ~/.orrery/extensions/mail (2.3 MB). Stops it first if it runs.',W-4,'d'),[]];
 const box1=o.tick?(M?'[x]':'■'):(M?'[ ]':'□');
 b.push(sel([['❯ ','ac'],[box1+' ',o.tick?'b':'i'],['also remove its configuration','i']]));
 b.push(...para([sp(6)],'[extensions.mail] in ~/.orrery/config.toml · 4 keys',W-4,'d'),[]);
 b.push(...para([],o.tick?'Its configuration goes too: installing mail again starts from its defaults.':'Kept unless ticked: installing mail again picks it back up.',W-4,o.tick?'at':'d'),[]);
 b.push(keys('enter remove|space tick|esc cancel',W-4));
 return xBox(b,W,M,'Remove mail 0.4.0?',W<60?null:'esc cancel','er')};
const isI=r=>!r.no,isU=r=>r.up;
const PDL={jira:{p:{s:'run',k:'node',at:1,t:'tag v0.4.2'}},buildgraph:{p:{s:'run',k:'bin',at:0,t:'1.2 of 2.1 MB'}},changelog:{p:{s:'run',k:'node',at:2,wait:1}},ollama:{p:{s:'run',k:'bin',at:2,wait:1}}};
const PRUN={jira:{p:{s:'run',k:'node',at:4,t:'6s'}},buildgraph:{no:0,on:1,p:{s:'ok',t:'installed 1.3.0 · loaded'}},changelog:{p:{s:'run',k:'node',at:3,t:'41 packages'}},ollama:{no:0,on:1,p:{s:'ok',t:'installed 0.3.0 · loaded'}}};
const PEND={jira:{p:{s:'err',t:'build: pnpm run build exited 1',fix:'Nothing of it stayed. enter shows the log · i tries again'}},buildgraph:PRUN.buildgraph,changelog:{no:0,on:1,p:{s:'ok',t:'installed 2.0.0 · loaded'}},ollama:PRUN.ollama};
def({id:'ext-manage',list:2,no:'40',name:'/extensions · find, install, update, manage',grp:'Sessions & setup',
desc:'Decisions 0100 and 0107: /extensions is one list of every extension, installed or not (extensions.json plus any configured index, and what is installed here). Each row is two lines (0107 §1): ● git (0.2.2), with ✓ before the mark when selected and the new version at the right on an update (↑ 0.2.3); then kinds · by author · description, cut to the width and without the description under 60 columns; an unloaded one is dimmed. The search box is the box of the prompt input, under the filters All · Installed · Updates and above the rows (Search extensions… when empty; the query, its caret and n of N while it filters). Focus moves filters, search, list with the arrows (the list has it on open); ← → and Tab move the filters; there is no key to learn: move to the box and type. It matches name, description, author, tags and kinds. Space selects one or several; i installs, u updates, x removes (asking whether to keep the configuration, kept by default), l loads or unloads, the selection or else the row; enter details; esc clears the selection, then closes (in the search it empties the box, then returns to the list). A batch gets one consent listing every extension\'s grants and build step, then a progress row per extension while the list stays usable, then one summary line. Under the title, the three required roles (decision 0099 §2) and what fills them. Every act is a config or file change you could make by hand.',
vs:'VS Code\'s extensions view and Claude Code\'s /plugin browse and install one at a time and ask no grants. Here one list does both, several install in one batch with one consent that names every grant and build command, a failure stops only its own row, and removing keeps the configuration unless asked.',
node:['element',{el:'"extensions"','filter':'"all" | "installed" | "updates"','query':'string? · matches id, description, author, tags, kinds','rows':'{ id, version, kinds, author?, description?, installed, loaded, builtin, update?: version, progress?: { step, state: "run" | "wait" | "ok" | "err", detail, fix? } }[]','selection':'id[]','roles':'{ "session-store" | "provider" | "client": id | null }','batch':'{ ids, consent?: { id, grants, run: string[], ticked }[], summary?: { installed, failed } }','remove':'{ id, path, size, config: { table, keys }, also: boolean (default false) }','list':'{ age, refreshing, offline, failed?: string } · extensions.json (decision 0097)','keys':'↑↓ j k move · ←→ filter · space select · i install · u update · x remove · l load/unload · enter details · r retry the list · esc clear selection, then close (0107 §3)'}],
base:{},
fn:(p,W,M)=>{const n=W<60,v=p.v||'list';
 const top=()=>[xHead('Extensions',p.hr||(p.pick?p.pick.length+' selected · esc clears':null),W),xRoles(W,M,p.miss),xFilt(p.f||0,W,M,p.fc,p.fo==='f'),...xSearch(p.q||'',W,p.qr,p.fo==='s',M)];
 if(v==='list'){const o=[...top(),[]];
  if(p.note)o.push(...para([sp(2),...(p.ng?[p.ng(M),sp(1)]:[])],p.note(n),W,p.nc||'d'),[]);
  if(p.body)o.push(...p.body(W,M));
  else{const L=xList(W,M,{cur:p.cur===undefined?'ci-watch':p.cur,pick:p.pick,over:p.over,drop:p.drop,only:p.only,after:p.after});o.push(...(p.cut?L.slice(0,p.cut):L))}
  return[...o,[],xTot(W,p.tot&&p.tot(n,M)),...xFoot(W,p.k&&p.k(n))]}
 if(v==='consent')return[xHead('Extensions','installing 4',W),[],...xBatch(W,M,{off:p.off,cur:p.cur})];
 if(v==='detail')return[xHead('jira','esc back',W),...para([sp(2)],XL[6].d,W,'i'),[],...xKv('version','0.4.2 · by example · not installed',W),...xKv('kinds','tools, mcp',W),...xKv('source','github:example/orrery-ext-jira',W),...xKv('runtime','node · pnpm-lock.yaml, installed with scripts off',W),...xKv('build','pnpm run build (asked before it runs)',W),...xKv('grants','net(*.atlassian.net) · creds(jira) · spawn(node)',W),...xKv('config','none yet · [extensions.jira] after install',W),[],xKeys('i install|o open repository|esc back',W)];
 if(v==='prog'){const L=p.L;return[xHead(p.t?(n?p.t.split(' ').slice(0,2).join(' '):p.t):n?'Installing jira':'Installing jira 0.4.2',p.done?'esc close':'esc back',W),[],...xSteps(L,W,M),[],xKeys(p.k||'esc back to the list',W)]}
 if(v==='remove')return[...top(),[],...xList(W,M,{cur:'mail'}).slice(0,4).map(dim),[],...xRemove(W,M,{tick:p.tick})];
 return[]},
st:(()=>{const OK1=['ok','download','github:example/orrery-ext-jira @ v0.4.2 · 184 KB'],OKV=['ok','verify','pnpm-lock.yaml present · tag v0.4.2 = 3f2a91c'],ASK=['ok','consent','by you · in a batch of 4'];
 const D=['ok','dependencies','pnpm install --frozen-lockfile --ignore-scripts · 41 packages'];
 const warn=M=>g(M,'!','warn','at');
 return[
 ['default',{},'↑↓ move|←→ filter|space select|i install|u update|x remove|l load/unload|enter details|esc close','Decision 0107, not built. Opens on All with the focus on the list; the search box (the box of the prompt input, dim when not focused) sits under the filters, above the rows (empty: Search extensions…). A row is two lines: ● git (0.2.2), then kinds · by author · description; line 2 drops the description under 60 columns. The cursor is ❯. ● installed, ○ not, ↑ an update (the new version on the right); mail is unloaded, so dimmed. Under the filters, the three required roles and what fills each. At 40 the role names stay, the ids drop, and line 2 keeps kinds and author.',{figs:[[80,0],[80,1],[40,0],[40,1]]}],
 ['focused',null,'','The overlay holds focus while open (2.31); the prompt keeps its draft.'],
 ['focus · filters',{fo:'f',cur:null},'←→ filter|tab filter|↓ search|enter, esc the list','0107 §3, not built. Focus on the filters, the top of the three places: ❯ leads the filter line, ← → and Tab move between All · Installed · Updates, ↓ goes to the search box. The list shows no cursor.',{tag:'variant',figs:[[80,0],[40,0],[40,1]]}],
 ['focus · search',{fo:'s',cur:null,q:'git',qr:'1 of 10',only:r=>r.id==='git',tot:()=>'1 of 10 match "git"',k:n=>[n?'type to filter|↑ filters|↓ list':'type to filter|↑ filters|↓ list|enter the list|esc empty it']},'type to filter|↑ filters|↓ list|esc empty it','0107 §2–§3, not built. Focus on the search box, drawn as the prompt input is: the rounded border takes the accent (heavy in mono), the caret sits in the text, and n of N shows at the right. Typing filters live; Space and i u x l type their letter. The list shows no cursor.',{tag:'variant',figs:[[80,0],[40,0],[40,1]]}],
 ['focus · search, empty',{fo:'s',cur:null},'type to filter|↑ filters|↓ list','0107 §2, not built. The empty box, focused: Search extensions… in dim text and the caret. Unfocused (every other state) the same box is dim.',{tag:'variant',figs:[[80,0],[40,0]]}],
 ['focus · list, first row',{fo:'l',cur:'ci-watch'},'↑ on the first row goes to the search box','0107 §3, not built. Focus on the list (where the screen opens): ❯ on the row. ↑ on the first row moves to the search box.',{tag:'variant',figs:[[80,0],[40,0]]}],
 ['loading',{cur:'ci-watch',fc:{a:'—',u:'—'},only:isI,tot:n=>n?'6 installed · fetching the list':'6 installed · fetching the list from orrery-releases',note:()=>'fetching the list from orrery-releases · the installed rows work meanwhile',ng:()=>spin('lv')},'↑↓ move|l load/unload|x remove|esc close','First open, nothing cached: the installed rows come from disk at once and every act on them works; the not-installed rows land in place when extensions.json arrives. With a cached copy there is no wait: it shows, and refreshes behind.',{figs:[[80,0],[40,0]]}],
 ['empty',{q:'kubernetes',qr:'0 of 10',cur:null,body:(W)=>[...para([sp(2)],'Nothing matches "kubernetes" in names, descriptions, authors, tags or kinds.',W,'i'),...para([sp(2)],'Esc clears the search. Not in the list? orrery install takes a git URL, a folder or npm:<package>.',W,'d')],tot:()=>'0 of 10 match',k:n=>[n?'esc clear|tab filter':'esc clear the search|tab filter']},'esc clear the search','A search with no match: what was searched, Esc to clear it, and the way to install what the list does not have.',{figs:[[80,0],[40,0]]}],
 ['error',{hr:'list from 2h ago',note:n=>n?'list failed (HTTP 503) · the copy from 2h ago · r retries':'the list failed: HTTP 503 from github.com · showing the copy from 2h ago · r retries',ng:warn,nc:'at',k:n=>n?['r retry|i install|esc close']:['r retry the list|space select|i install|u update|x remove','enter details|←→ filter|esc close']},'r retry the list','The list failed to refresh: the cached copy stays, with the reason, its age and the fix. Installing from it still works; a newer version may be missing.',{figs:F3}],
 ['disabled',{over:{'ci-watch':{on:0}},after:['ci-watch',['✓','ok'],'unloaded · wrote [extensions.ci-watch] enabled = false · its pane closed · l loads it'],tot:n=>n?'10 · 6 installed · 2 unloaded':'10 listed · 6 installed · 2 updates · 2 unloaded'},'l load','l on ci-watch: it dims, and the line under it says which key was written. Its files and configuration stay; l loads it again.',{figs:[[80,0],[80,1]]}],
 ['filter · Installed',{f:1,only:isI,tot:()=>'6 installed · 4 loaded · 4 come with Orrery'},'tab Updates','Tab moves the filter: only what is installed, built-ins included.',{tag:'variant',figs:[[80,0]]}],
 ['filter · Updates',{f:2,only:isU,body:null,tot:n=>n?'2 updates · U updates both':'2 updates · U updates both · built-ins update with Orrery (/update)'},'u update|U update all|tab All','Only rows with a newer version in the list. U updates every one of them; u the cursor\'s row or the selection. Built-ins never show here: they update with Orrery.',{tag:'variant',figs:[[80,0],[40,0]]}],
 ['search · typing',{q:'mcp',qr:'1 of 10',fo:'s',cur:null,only:r=>/mcp/.test(r.k),tot:()=>'1 of 10 match "mcp"',k:n=>[n?'enter the list|↑ filters|esc empty':'enter the list|↑ filters|esc empty the box']},'enter the list|esc empty','0107 §2, not built. Typing mcp: the query and 1 of 10 show, results narrow as you type (it matched the kinds of jira). Esc empties the box first, then returns to the list.',{tag:'variant',figs:[[80,0],[40,0]]}],
 ['search · list focused',{q:'mcp',qr:'1 of 10',cur:'jira',only:r=>/mcp/.test(r.k),tot:()=>'1 of 10 match "mcp"',k:n=>[n?'i install|enter details|esc close':'i install|enter details|↑ search|esc clear, then close']},'i install|↑ search','0107 §2, not built. Enter left the box: the query stays (the box is dim), the cursor is on the row, i installs it. ↑ on the first row returns to the box.',{tag:'variant',figs:[[80,0],[40,0]]}],
 ['selection',{cur:'changelog',pick:['jira','buildgraph','changelog','ollama'],tot:n=>n?'4 selected · i installs them':'4 selected: jira, buildgraph, changelog, ollama · i installs them',k:n=>n?['i install 4|space unselect','esc clear selection']:['i install 4|space unselect|↑↓ move','esc clear the selection']},'space select|i install|esc clear','Space on four rows: each gets ✓ before its mark (0107; it reads without colour), the title counts them, the totals line names them. i acts on the selection; with none, on the cursor\'s row.',{tag:'variant',figs:F3}],
 ['batch · downloading',{pick:XBP,cur:null,over:PDL,hr:'installing 4',tot:n=>n?'installing 4 · consent after all 4 check':'installing 4 · download and verify first; one consent when all 4 are checked',k:n=>[n?'↑↓ move|enter steps|esc close':'↑↓ move|enter its steps|l load/unload|esc close']},'enter its steps','i on the four: each row\'s subtitle becomes its steps. Download and verify run first, for all four; the consent waits for the last one. The rest of the list stays usable.',{tag:'variant',figs:F3}],
 ['batch · consent',{v:'consent'},'y install 4|n cancel all|space untick|d details','One box for the batch (decision 0100 §3): each extension with its grants and the exact commands it runs; ticked by default. y installs every ticked one; nothing ran before it.',{tag:'variant',figs:F3}],
 ['batch · consent, one unticked',{v:'consent',off:['changelog'],cur:2},'space tick|y install 3','Space on changelog: unticked, dimmed, and the count says 3. It is left out, not installed later.',{tag:'variant',figs:[[80,0],[80,1]]}],
 ['batch · progress',{cur:'git',over:PRUN,hr:'installing 4 · 2 done',tot:n=>n?'2 done · 2 running':'2 done · 2 running · the list is yours meanwhile',k:n=>n?['↑↓ move|enter steps|esc close']:['↑↓ move|enter its steps|l load/unload|x remove|esc close']},'enter its steps','After yes: each row on its own step (dependencies with scripts off, then build). buildgraph and ollama are done and loaded; the cursor moved to git and the list still answers. At 40 only the current step shows.',{tag:'variant',figs:F3}],
 ['batch · summary',{cur:'jira',over:PEND,fc:{i:9},tot:(n,M)=>[g(M,'✓','done','ok'),[' 3 installed, 1 failed: see its fix','i']],k:n=>n?['enter log|i retry|esc close']:['enter its log|i try again|space select|esc close']},'enter its log|i try again','The batch ends on one line. jira failed at its build: its row says where and what to do; the other three installed. A failure stops only its own row.',{tag:'variant',figs:F3}],
 ['batch · a failed row\'s steps',{v:'prog',t:'Install jira 0.4.2',L:[OK1,OKV,ASK,D,['err','build','pnpm run build exited 1 after 4s'],['+','src/index.ts(12,3): error TS2307: Cannot find module \'jira.js\'','er','│ '],[],['=','Nothing recorded: jira is not installed and its files are removed. Log: ~/.orrery/logs/install-jira.log. i tries again; o opens its repository.']],k:'i try again|l open log|o open repository|esc back'},'i try again|l open log','Enter on the failed row: its steps, its last output, the log, and what was undone. Nothing half-installed stays.',{tag:'variant',figs:[[80,0],[40,0]]}],
 ['offline',{hr:'offline · list from 2h ago',note:n=>n?'offline · the list from 2h ago · installing needs the network':'offline · showing the list from 2h ago · installing and updating need the network',ng:M=>g(M,'○','offline','d'),k:n=>n?['l load|x remove|esc close']:['l load/unload|x remove|enter details|esc close']},'l load/unload|x remove','No network: the cached list, with its age; load, unload, remove and search still work. i and u say they need the network, in place.',{tag:'variant',figs:[[80,0],[40,0]]}],
 ['offline · nothing cached',{only:isI,fc:{a:'—',u:'—'},hr:'offline',note:n=>n?'No list: offline, nothing cached. r retries.':'No list: offline, and no copy cached yet. r tries again. orrery install <source> needs no list: a git URL, a folder or npm:<package>.',ng:warn,nc:'at',k:n=>[n?'r retry|esc close':'r retry|l load/unload|x remove|esc close']},'r retry','Offline on the first open: the installed rows only, and the way that needs no list.',{tag:'variant',figs:[[80,0],[40,0]]}],
 ['roles · a provider missing',{q:'provider',qr:'2 of 10',miss:'provider',cur:'anthropic',fc:{i:5},over:{anthropic:{no:1,on:0,d:'Claude models · an API key or sign in.'}},only:r=>/provider/.test(r.k),note:n=>n?'No provider: Orrery cannot answer. i on one below.':'No provider is installed: Orrery cannot answer until one is. i on one below, or orrery install anthropic.',ng:M=>g(M,'✗','missing','er'),nc:'er',tot:()=>'2 of 10 match "provider"',k:n=>[n?'i install|esc clear':'i install|enter details|esc clear the search']},'i install','A required role unfilled (decision 0099 §2): its mark is ✗ in the roles line, the reason and the fix sit above the list, and the search is already on the providers.',{tag:'variant',figs:[[80,0],[40,0]]}],
 ['details · enter',{v:'detail'},'i install|o open repository|esc back','Enter on jira: everything the consent will show, before you ask for it: source, runtime, the build step, the grants.',{tag:'variant',figs:[[80,0],[40,0]]}],
 ['refused · built-in update',{cur:'git',after:['git',['!','at'],'git updates with Orrery: 0.3.0 is the version this Orrery ships. /update for a newer Orrery.','at']},'/update','u on git: a built-in updates with Orrery (decision 0098 §2), so it is refused in place, with the fix.',{tag:'variant',figs:[[80,0]]}],
 ['remove · keeps configuration',{v:'remove'},'enter remove|space tick|esc cancel','x on mail: the host asks. "also remove its configuration" is unticked: the default keeps [extensions.mail], and the box says what keeping means.',{tag:'variant',figs:F3}],
 ['remove · configuration too',{v:'remove',tick:1},'space untick|enter remove','Space ticked it: the box now says the configuration goes too.',{tag:'variant',figs:[[80,0],[80,1]]}],
 ['removed',{drop:['mail'],cur:'anthropic',fc:{i:5,u:1,a:9},after:['ci-watch',['✓','ok'],'mail removed · [extensions.mail] kept in config.toml · it comes back as ○ mail when the list has it'],tot:()=>'9 listed · 5 installed · 1 update'},'i reinstall','mail is gone from the installed rows; the line says its configuration was kept and how to get it back.',{tag:'variant',figs:[[80,0],[40,0]]}]]})()});

/* ---- H2·38 the extension update notice at open (decision 0100 §5; the look of 2.32) ---- */
const UP=(W,M)=>[...T.r('banner',{},W,M),[]];
const upFrame=(W,M,o)=>frame(W,M,{thread:w=>[...UP(w,M),...o.note(w)],band:o.band,input:inBox(M,!o.sel),hint:o.hint});
def({id:'ext-updates',list:2,no:'38',name:'Extension updates at open',grp:GF,
desc:'When the harness opens, after the screen is drawn, it checks in the background from the cached list (refreshed at most once a day; [extensions] checkUpdates = "daily" or "off"). If any installed extension has a newer version in the list, one notice under the banner says how many and which, and offers to update them all (/extensions update, or U in /extensions) or to review them (/extensions, filter Updates). x dismisses it; it does not come back for the same set. Updating shows each one, and a loaded extension restarts: what it placed on screen comes back. Built-ins are never counted here; they update with Orrery (board 2.32). run -p and --json never check.',
vs:'VS Code updates extensions silently by default; Claude Code\'s plugins update only when asked. Orrery tells you once, never blocks the first prompt, and names what will change; you pick all, review, or not now.',
node:['notice.extUpdates',{count:'number',items:'{ id, from, to, loaded }[]',state:'"available" | "updating" | "done" | "failed" | "dismissed"',progress:'{ id, step, state }[]?',check:'[extensions] checkUpdates = "daily" | "off"'}],
base:{},
fn:(p,W,M)=>{const v=p.v||'av';
 const L1=w=>w<60?[['↑ ','ac'],['2 extensions can be updated','i']]:[['↑ ','ac'],['2 extensions can be updated','i'],[': ci-watch 1.3.0, mail 0.5.0','d']];
 const L2=w=>[sp(2),['/extensions update','b'],[' updates all · ','d'],['/extensions','b'],[' reviews · x dismiss','d']];
 const notes={
  av:()=>w=>[L1(w),L2(w)],
  sel:()=>w=>[sel(lr(L1(w),[],w)),xKeys('U update all|r review|x dismiss',w)],
  up:()=>w=>[[spin('lv'),[' updating 2 extensions','d']],[sp(2),g(M,'✓','done','ok'),[' ci-watch 1.2.0 → 1.3.0','i'],...(w<60?[]:[[' · restarted','d']])],[sp(2),spin('lv'),[' mail 0.4.0 → 0.5.0','i'],[' · build 4s','d']]],
  rs:()=>w=>[...para([spin('lv'),sp(1)],w<60?'ci-watch restarting with 1.3.0':'ci-watch restarting with 1.3.0 · its pane comes back when it is up',w,'d')],
  ok:()=>w=>[...para([g(M,'✓','done','ok'),sp(1)],w<60?'2 updated · ci-watch is back':'2 extensions updated: ci-watch 1.3.0 (restarted, its pane is back), mail 0.5.0',w,'d')],
  err:()=>w=>[[g(M,'✓','done','ok'),[' ci-watch 1.2.0 → 1.3.0','d']],...para([g(M,'✗','error','er'),sp(1)],'mail 0.5.0 failed at its build; 0.4.0 is kept, as it was. /extensions shows the fix.',w,'er')],
  dis:()=>w=>[...para([['  ','']],'dismissed · not shown again for these 2 updates · /extensions update any time',w,'dd')]};
 if(v==='review')return T.r('ext-manage',{f:2,only:r=>r.up,tot:n=>n?'2 updates · U updates both':'2 updates · U updates both · built-ins update with Orrery (/update)'},W,M);
 const band=v==='rs'?w=>band0(w,M,{load:1}):v==='ok'?w=>band0(w,M,{}):null;
 return upFrame(W,M,{note:notes[v](),sel:v==='sel',band,hint:v==='sel'?'U update all|r review|x dismiss':null})},
st:[['default',{},'/extensions update|/extensions|x dismiss','The screen first, then the check; the notice lands under the banner when the cached list says 2 can be updated. Keys go to the prompt: the notice never takes focus on its own.',{figs:F3}],
 ['focused',{v:'sel'},'U update all|r review|x dismiss','Focused (as 2.32): U updates all, r opens /extensions on Updates, x dismisses.',{figs:[[80,0],[40,0]]}],
 ['loading',{v:'up'},'—','Updating, from U or /extensions update: one row each. ci-watch is done; mail is building. The prompt stays yours.',{figs:F3}],
 ['restarting',{v:'rs'},'—','ci-watch was loaded: it restarts on its new version. Its band row says so in its own name until it is up.',{tag:'variant',figs:[[80,0],[40,0]]}],
 ['done',{v:'ok'},'—','Both updated; ci-watch is back and its band row with it.',{tag:'variant',figs:[[80,0],[40,0]]}],
 ['review',{v:'review'},'u update|U update all|esc close','/extensions from the notice: the list on the Updates filter (board 2.40).',{tag:'variant',figs:[[80,0]]}],
 ['dismissed',{v:'dis'},'—','x: one dim line; at the next open the notice stays away unless a newer version (a different set) appears.',{tag:'variant',figs:[[80,0],[80,1]]}],
 NA('empty','Nothing to update: nothing renders. Built-ins never count; they come with Orrery\'s own notice (2.32).'),
 ['error',{v:'err'},'/extensions','One failed: it stays on its old version, as it was, and the line says where the fix is. The others are not undone.',{figs:[[80,0],[40,0],[40,1]]}],
 NA('disabled','checkUpdates = "off": no check and no notice. /extensions update still checks when asked; run -p and --json never do.')]});
const band0=(w,M,o)=>band([{owner:'ci-watch',life:'config',body:o.load?()=>[spin('lv'),[' restarting · 1.3.0','d']]:()=>[[JG.run[0],'lv'],[' e2e running 4:05','i'],[' · CI 2/4','d']]}],w,M);

/* ---- H2·41 the first start (decisions 0103, 0105): one line that changes in place, as cmd/first_run.rs draws it. The CLI links no renderer, so the marks are text ---- */
const sh=(c,W)=>para([['$ ','dd']],c,W,'i');
const fsMark=(M,st)=>M?['['+st+']','b']:st==='loading'?['⣎⣹','ac']:st==='done'?['✓','ok']:['✗','er'];
// The one line. Narrow drops the words and the step first; the extension, the count and the time stay.
const fsLine=(M,st,id,i,n,step,s,W,c,up)=>W<60
 ?[fsMark(M,st),sp(1),...(M?[]:[[up?'Updating ':'Installing ','d']]),[id,'b'],[' '+i+'/'+n,'i'],[' · '+s+'s','d']]
 :[fsMark(M,st),sp(1),[up?'Updating · ':'Installing defaults · ','d'],[id,'b'],[' '+i+' of '+n,'i'],[' · ','d'],[step,c||'d'],[' · '+s+'s','d']];
const fsCmds=ids=>ids.map(i=>[sp(2),['orrery install '+i,'ac b']]);
const fsFail=(M,head,ids,why,W)=>[...para([fsMark(M,'error'),sp(1)],head,W,'b'),...para([],'Run orrery again once connected, or install them yourself:',W,'i'),...fsCmds(ids),...para([],why,W,'d'),...sh('echo $?',W),[['6','i']]];
// The provider list: the kinds, then Orrery's own providers that are not installed (flows/setup.rs install_choice). o.at: the row picked; o.inst: installing it
const FSP=[['openai-compat',' · not set up'],...'anthropic claude-code gemini ollama openai vllm'.split(' ').map(i=>[i,' · not installed'])];
const fsTui=(W,M,o={})=>{const B=T.get('banner'),at=o.at||0;
 // The high-quality pixel mark, as board 2.1 draws it: the bake turns a large orrery-mark into the coarse 20-square one.
 const banner=B.fn({...B.base,name:'default',ver:'0.3.2',path:'~/projects/shop',br:'main',model:null},W,M).map(l=>l.blk?{...l,blk:{...l.blk,html:'<div style="width:15ch;height:128px;display:flex;align-items:center;justify-content:center"><ds-logo type="pixel" grid="40" size="160" style="margin:-16px"></ds-logo></div>'}}:l);
 return[...banner,[],[['Try','b']],...para([sp(2)],'This folder is empty. Ask for a new project, or /help.',W,'d'),[],
  ...para([g(M,'▲','warn','at'),sp(1)],'No provider yet. /providers to sign in before your first prompt.',W,'at'),[],
  [['── Providers ','ac'],['─'.repeat(Math.max(0,W-13)),'ac']],[],...FSP.map(([id,st],i)=>i===at?[['  ❯ ','ac'],[id,'b'],[st,'d']]:[['    '+id,'i'],[st,'d']]),[['    done','d']],[],
  o.inst?[sp(2),spin('lv'),[' installing '+FSP[at][0]+'…','d']]:[['  ↑↓ choose · enter · esc cancel','d']]]};
def({id:'required-roles',list:2,no:'41',name:'First start · installing the defaults',grp:'Sessions & setup',
desc:'Decisions 0103 and 0105: the orrery download is the binary alone, so the first run fetches ratatui (the terminal client), openai-compat (a provider) and builtin (the tools), without asking. Progress is one line that changes in place: a ring of braille dots for the agent\'s loading state, the extension, how many of how many, the step and the time. It ends on ✓ or ✗, on the same line. Never a stack of lines, and never a silent wait. The marks are text at this stage: the CLI links no renderer, and no client is installed yet.',
vs:'npm, cargo and the Claude Code installer scroll a line per step or draw a bar. Orrery keeps it to one line that says what, how far and how long, so the first thing a person sees reads as Orrery: loading, then done or error.',
node:['stderr text',{state:'"loading" | "done" | "error": ring of braille dots, ✓, ✗; in words with no colour',extension:'the id being installed',count:'{ index, total }: only what this run needs',step:'"downloading" | "verifying" | "installing" | "slow connection"',elapsed:'seconds, ticking',terminal:'a terminal: rewritten in place. Not a terminal: one plain line per extension',exit:'6 when one failed; nothing opens'}],
base:{},
fn:(p,W,M)=>{const v=p.v||'dl',cur=[[' ','cur']],O=sh('orrery',W);
 if(v==='dl')return[...O,fsLine(M,'loading','ratatui',1,3,'downloading',2,W)];
 if(v==='vf')return[...O,fsLine(M,'loading','openai-compat',2,3,'verifying',5,W)];
 if(v==='in')return[...O,fsLine(M,'loading','builtin',3,3,'installing',6,W)];
 if(v==='slow')return[...O,W<60?[fsMark(M,'loading'),sp(1),...(M?[]:[['Installing ','d']]),['ratatui','b'],[' 1/3','i'],[' · slow','at'],[' · 14s','d']]:fsLine(M,'loading','ratatui',1,3,'slow connection',14,W,'at')];
 if(v==='ok')return[...O,W<60?[fsMark(M,'done'),sp(1),['Installed 3 defaults','i'],[' · 7s','d']]:[fsMark(M,'done'),sp(1),['Installed ratatui, openai-compat, builtin','i'],[' · 7s','d']],cur];
 if(v==='tui')return fsTui(W,M);
 if(v==='tuiin')return fsTui(W,M,{at:4,inst:1});
 if(v==='off')return[...O,...fsFail(M,'Could not install the defaults: no network','ratatui openai-compat builtin'.split(' '),'Could not reach api.github.com for harness-v0.3.2.',W)];
 if(v==='one')return[...O,...fsFail(M,'Installed ratatui and builtin. Could not install openai-compat.',['openai-compat'],'Could not reach api.github.com for harness-v0.3.2.',W)];
 if(v==='stop')return[...O,...para([fsMark(M,'error'),sp(1)],'Stopped. Kept ratatui; run orrery to install the rest.',W,'i'),...sh('',W).map(l=>[l[0],...cur])];
 if(v==='up')return[...O,fsLine(M,'loading','ratatui',1,3,'downloading',2,W,0,1)];
 if(v==='upok')return[...O,W<60?[fsMark(M,'done'),sp(1),['Updated 3 extensions','i'],[' · 4s','d']]:[fsMark(M,'done'),sp(1),['Updated ratatui, openai-compat, builtin','i'],[' · 4s','d']]];
 if(v==='upoff')return[...O,...para([g(M,'▲','warn','at'),sp(1)],'Could not update ratatui and builtin: they stay as they are. Trying again in an hour.',W,'at'),...fsCmds(['ratatui','builtin']),...para([],'To stop these updates: orrery config set registry.autoUpdate false',W,'d')];
 if(v==='pipe')return[...sh(W<60?'orrery run -p "…" 2> log':'orrery run -p "summarise the open PR" 2> install.log',W),...sh('cat install.log',W),[['installing openai-compat (1 of 2)','i']],[['installing builtin (2 of 2)','i']],[['installed openai-compat, builtin','i']]];
 return[]},
st:[['default',{v:'dl'},'ctrl+c stop','Bare orrery on a new install: nothing to answer. The ring is the agent\'s loading state: its gap goes round. This line changes in place, and the seconds keep ticking, so a wait never looks like a hang.',{figs:F3}],
 ['loading',{v:'vf'},'ctrl+c stop','The same line a moment later: the next extension, its count and its step. At 40 columns the step goes first; the extension, the count and the time stay.',{figs:F3}],
 ['last extension',{v:'in'},'ctrl+c stop','The same line again, on the last one: downloading, verifying, then installing.',{tag:'variant',figs:[[80,0],[40,0]]}],
 ['slow',{v:'slow'},'ctrl+c stop','After 10 seconds on one download the step turns amber. A request gives up at 20 seconds, which leads to the error state.',{tag:'variant',figs:F3}],
 ['done',{v:'ok'},'—','The same line ends on ✓, naming what was installed. It stays half a second, then the TUI opens.',{figs:F3}],
 ['opens',{v:'tui'},'↑↓ choose|enter|esc cancel','The next screen, with the real banner and its mark at rest: the provider list over the welcome, because openai-compat has no base URL yet (board 2.28).',{tag:'variant',figs:[[80,0],[40,0]]}],
 ['installing a provider',{v:'tuiin'},'—','Enter on one of Orrery\'s own providers that is not installed, here ollama: it is installed from the same release, after the install consent, then its setup continues as for any provider. A failed install says why and sets nothing up: orrery install ollama, then /providers ollama.',{tag:'variant',figs:[[80,0],[40,0]]}],
 ['error',{v:'off'},'—','Offline: the same line ends on ✗. One command per extension, and the reason once. Nothing opens; exit 6. A refused zip gives its own reason and does not mention the network.',{figs:F3}],
 ['one failed',{v:'one'},'—','What finished stays. The next orrery names and fetches only what is still missing.',{tag:'variant',figs:F3}],
 ['ctrl+c',{v:'stop'},'—','Stopped by the person, exit 130: what finished stays, nothing is half placed, and the line says how to carry on.',{tag:'variant',figs:[[80,0],[40,0]]}],
 ['updating',{v:'up'},'ctrl+c stop','An upgraded orrery with its own extensions at another version: the same line says Updating, and the session opens after it. Only what came from Orrery\'s releases, not what is turned off. Decision 0121.'],
 ['updated',{v:'upok'},'—','The same line ends on ✓, then the TUI opens. Nothing to answer. A capability the new version newly asks for is not granted by this.'],
 ['update failed',{v:'upoff'},'—','Offline or refused: orrery still opens with what it has. The warning names the commands, and it is tried again in an hour, not on every start.'],
 ['not a terminal',{v:'pipe'},'—','Stderr piped or redirected, CI, --json: nothing is rewritten and nothing animates. One plain line per extension, and a --json run\'s stdout stays its events. run -p never installs a client, so its count is 2.',{tag:'variant',figs:[[80,0],[40,0]]}],
 NA('focused','Plain text before any client: nothing to focus. Ctrl+C is the only key.'),
 NA('empty','The defaults are in, or were installed and then removed: no line, and orrery opens. A removed default is never put back.'),
 NA('disabled','[registry] autoUpdate = false stops the updates. The first run cannot be turned off. With [registry] extensionSources it installs from a folder, with the same line and no network.')]});

/* ---- mods in their places and other agents through ACP (comp-mods.js, mirrored) ---- */
/* mods in their places (decision 0124) and other agents through ACP (decision 0126).
   Designed, not built (plans 50 and 51). Additive: no def() and no screen, so generate.mjs (which lists its
   files by name) writes no golden from it. Mirrored as-is into design/harness/tui-sheet-next.js.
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
function footer(W,M,o={}){const badge=M?['[default]','b']:['default','d'],H=o.hint||'? keys|/ commands',seg=o.seg||[];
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

})();
