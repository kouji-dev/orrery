/* Open UI: designed, not built (plan 41; decisions 0085–0090). Loaded after tui-sheet.js;
   design/tools/harness/bake.mjs bakes the boards from it (H1-Chrome-12/13, H1-Content-28…30,
   H2-Feedback-37, HS-Screen-panes*). Kept out of harness/clients/conformance/design/source on purpose:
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
function footer(W,M){const badge=M?['[accept-edits]','b']:['⏵⏵ accept edits','ac'],tok=['41.2k · $0.46','d'],m=['claude-opus-4.1','d2'],H='? keys|/ commands|shift+tab mode';
 if(W>=64){const right=[tok,sp(2),m,sp(2),...SEG];return[lr([badge,sp(2),...keys(H,W-len([badge])-2-len(right)-2)],right,W,true)]}
 return[fit([badge,sp(2),...keys(H,W-len([badge])-2)],W),W>=49?lr([tok],[...SEG,sp(2),m],W,true):lr(SEG,[m],W,true)]}
function frame(W,M,o){const P=o.pane?o.pane.w:0,tw=P?W-P-1:W,iw=P-2;
 const below=[...(o.band?o.band(tw):[]),...(o.dock?o.dock(tw):[]),...(o.input?o.input(tw):[])],foot=footer(W,M);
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
})();
