/* <orrery-pixel> — the Orrery pixel mark as a web component.
   Attributes:
     state   idle | loading | thinking | executing | waiting | done | error   (default idle)
     size    33 | 25 | 17 | 13   sprite grid in px, before the 1px motion margin (default 17)
     scale   CSS px per sprite pixel (default 2)
     grid    boolean — draw empty cells + 1px gutters (editor look)
     render  canvas | tui — tui draws ▀ half-block cells (8×16px), as a truecolor terminal would
     paused  boolean — freeze on frame 0
     palette ember | sweep | violet — colour scheme (also inherited from the nearest [data-palette]; default ember)
   <orrery-pixel-wordmark size="lg|sm" scale grid render="tui" palette> — pixel wordmark (lg pairs with 25/33, sm with 13/17)
   JS: OrreryPixel.wordmark("lg"|"sm"), OrreryPixel.states, OrreryPixel.sizes, OrreryPixel.frame(state,size,i), OrreryPixel.toJSON(state,size) */
(function(){
const A=22,B=13,K=-4,TAU=Math.PI*2;
/* ---------- pixel engine ---------- */
const R=37,SIZES=[33,25,17,13];
/* theme: graphite (dark) or paper (light). Resolved per element from the nearest [data-theme] (or a theme attribute).
   On light the hot core inverts to deep violet and the gradient darkens so every lit cell holds >=3.8:1 on the terminal bg. */
const THEMES={
 dark:{BG:"#121315",EMPTY:"#1a1b1d",PAL:["#ff5d9e","#d65bcb","#a855f7","#6f93f2","#22d3ee"],VIOLET:["#e2ccff","#b57cff","#8b4fe8","#6a3ccf"],WHITE:"#ffffff",LIGHT:"#f3e3ff",RING:"#a855f7",HALO:"#3d2458",SEM:{live:"#3fb6c4",attn:"#d9a441",add:"#57c98a",del:"#e06c7a"},INK:"#e8ebf2",WAIT:["#fbe7b5","#f0c25e"],DONE:"#c9f0d8"},
 light:{BG:"#f2f2f2",EMPTY:"#e4e4e4",PAL:["#d42f7c","#b23aa8","#8a3fe0","#3f63d6","#0a86a3"],VIOLET:["#9a5ae6","#8140d8","#6a2ec4","#4f1f9c"],WHITE:"#2b1450",LIGHT:"#5b2aa0",RING:"#8d4dcc",HALO:"#e3d6f2",SEM:{live:"#006e82",attn:"#875a00",add:"#0f6e4a",del:"#b42e4d"},INK:"#3b3b3b",WAIT:["#4a3000","#a56d00"],DONE:"#0a4f33"}};
let BG,EMPTY,PAL,VIOLET,WHITE,LIGHT,RING,HALO,SEM,INK,WAIT,DONE,CORE,CUR;
const hx=h=>[1,3,5].map(i=>parseInt(h.slice(i,i+2),16));
const mix=(a,b,t)=>{const x=hx(a),y=hx(b);return"#"+x.map((v,i)=>Math.round(v+(y[i]-v)*t).toString(16).padStart(2,"0")).join("")};
const grad=(st,t)=>{t=Math.max(0,Math.min(1,t));const n=st.length-1,i=Math.min(n-1,Math.floor(t*n));return mix(st[i],st[i+1],t*n-i)};
/* the core is a hot centre with a soft corner so it reads as a glow, not a block */
const use=th=>{th=THEMES[th]?th:"dark";if(CUR===th)return;CUR=th;({BG,EMPTY,PAL,VIOLET,WHITE,LIGHT,RING,HALO,SEM,INK,WAIT,DONE}=THEMES[th]);CORE={w:WHITE,l:LIGHT,r:mix(RING,BG,.42),halo:HALO}};use("dark");
const themeOf=el=>{const a=el.getAttribute("theme");if(a)return THEMES[a]?a:"dark";const h=el.closest("[data-theme]");return h&&h.getAttribute("data-theme")==="light"?"light":"dark"};
/* colour schemes. c.u = normalised radius (0 petal base → 1 tip), c.xf = x across the sprite. wm(x,W,isO) colours the wordmark. */
const VARIANTS={
 ember:{cell:c=>grad(PAL,c.u),wm:(x,W,o)=>o?grad(PAL,.35):INK},
 sweep:{cell:c=>grad(PAL,c.xf),wm:(x,W,o)=>grad(PAL,x/(W-1))},
 violet:{cell:c=>grad(VIOLET,c.u),wm:(x,W,o)=>o?RING:INK}};
const DEFV="ember";let VKEY=DEFV;
const variantOf=el=>{const a=el.getAttribute("palette");if(VARIANTS[a])return a;const h=el.closest("[data-palette]"),v=h&&h.getAttribute("data-palette");return VARIANTS[v]?v:DEFV};
const curveXY=t=>[A*Math.cos(t)+B*Math.cos(K*t),A*Math.sin(t)+B*Math.sin(K*t)];
/* 17 and 13 are hand-drawn (top half; mirrored). Larger sizes use a pixel-perfect trace of the curve. */
const HAND={17:[[11],[10,12],[10,12],[1,2,9,11],[0,3,4,9,11],[1,2,5,10],[3,4,6,9],[12,13,14,15],[11,16]],
 13:[[7,8],[6,9],[1,2,3,6,9],[1,3,4,6,7,8],[1,2,5,6],[2,3,4,8,9,10,11,12],[4,5,7,8,12]]};
function maskFor(N){const g=[...Array(N)].map(()=>Array(N).fill(0));
 if(HAND[N]){HAND[N].forEach((xs,y)=>xs.forEach(x=>{g[y][x]=1;g[N-1-y][x]=1}));return g;}
 const s=N/(2*R),c=N/2,seq=[],M=6000;
 for(let i=0;i<=M;i++){const p=curveXY(i/M*Math.PI),q=[Math.floor(p[0]*s+c),Math.floor(p[1]*s+c)],l=seq[seq.length-1];if(!l||l[0]!==q[0]||l[1]!==q[1])seq.push(q);}
 const out=[];for(let i=0;i<seq.length;i++){if(i>0&&i<seq.length-1&&out.length){const p=out[out.length-1],q=seq[i],r=seq[i+1];if(Math.abs(p[0]-r[0])===1&&Math.abs(p[1]-r[1])===1&&(p[0]===q[0]||p[1]===q[1]))continue;}out.push(seq[i]);}
 out.forEach(([x,y])=>{g[y][x]=1;g[N-1-y][x]=1});return g;}
function coreFor(N){const h=(N-1)/2,L={w:[],l:[],r:[],halo:[]};
 if(N<=17){const o={w:[[0,0]],l:[[1,0],[-1,0],[0,1],[0,-1]],r:[[1,1],[-1,1],[1,-1],[-1,-1]].concat(N===17?[[2,0],[-2,0],[0,2],[0,-2]]:[])};for(const k in o)L[k]=o[k].map(([a,b])=>[h+a,h+b]);return L;}
 const cr=N*12/74;for(let y=0;y<N;y++)for(let x=0;x<N;x++){const d=Math.hypot(x-h,y-h);if(d<cr*.3)L.w.push([x,y]);else if(d<cr*.55)L.l.push([x,y]);else if(d<cr*.8)L.r.push([x,y]);else if(d<cr*1.05)L.halo.push([x,y]);}return L;}
const SP={};
SIZES.forEach(N=>{const m=maskFor(N),h=(N-1)/2,s=N/(2*R),pts=[];for(let i=0;i<720;i++){const t=i/720*TAU,p=curveXY(t);pts.push([p[0]*s+N/2,p[1]*s+N/2,t]);}
 let lo=1e9,hi=-1e9;m.forEach((r,y)=>r.forEach((v,x)=>{if(v){lo=Math.min(lo,x+y);hi=Math.max(hi,x+y)}}));
 const core=coreFor(N),inCore=new Set([...core.w,...core.l,...core.r].map(p=>p+""));
 const cells=[],idx={};
 m.forEach((r,y)=>r.forEach((v,x)=>{if(!v||inCore.has(x+","+y))return;let dm=1e9,tm=0;for(const p of pts){const d=(p[0]-x-.5)**2+(p[1]-y-.5)**2;if(d<dm){dm=d;tm=p[2]}}
  const ang=Math.atan2(y-h,x-h),k=((Math.round(ang/(TAU/5))%5)+5)%5;idx[x+","+y]=cells.length;
  cells.push({x,y,t:tm,k,r:Math.hypot(x-h,y-h),xf:x/(N-1),u:0,get col(){return VARIANTS[VKEY].cell(this)}})}));
 const r0=Math.min(...cells.map(c=>c.r)),r1=Math.max(...cells.map(c=>c.r));cells.forEach(c=>c.u=(c.r-r0)/(r1-r0||1));
 const aa=[];if(N>=25){const on=(x,y)=>idx[x+","+y]!==undefined;for(let y=0;y<N;y++)for(let x=0;x<N;x++){if(m[y][x]||inCore.has(x+","+y))continue;
  for(const [a,b] of [[[1,0],[0,1]],[[1,0],[0,-1]],[[-1,0],[0,1]],[[-1,0],[0,-1]]]){if(on(x+a[0],y+a[1])&&on(x+b[0],y+b[1])&&!(m[y+a[1]+b[1]]||[])[x+a[0]+b[0]]){aa.push({x,y,p:idx[(x+a[0])+","+(y+a[1])]});break;}}}}
 const byT=cells.map((c,i)=>i).sort((a,b)=>cells[a].t-cells[b].t),rank=[];byT.forEach((ci,r)=>rank[ci]=r);
 SP[N]={N,cells,aa,core,rank}});
const blank=M=>[...Array(M)].map(()=>Array(M).fill(null));
const DIM=c=>mix(c,BG,.68);
/* grid is padded by 1px on every side so bob / hop / shake never clip */
function compose(s,cellCol,cc,dx=0,dy=0){const M=s.N+2,g=blank(M),v=[];
 s.cells.forEach((c,i)=>{v[i]=cellCol(c,i);if(v[i])g[c.y+1+dy][c.x+1+dx]=v[i]});
 s.aa.forEach(a=>{const p=v[a.p],Y=a.y+1+dy,X=a.x+1+dx;if(p&&!g[Y][X])g[Y][X]=mix(p,BG,.62)});
 if(cc){if(cc.halo)s.core.halo.forEach(([x,y])=>{if(!g[y+1+dy][x+1+dx])g[y+1+dy][x+1+dx]=cc.halo});["r","l","w"].forEach(k=>s.core[k].forEach(([x,y])=>g[y+1+dy][x+1+dx]=cc[k]||null));}
 return g;}
function headOf(s,th){let hd=-1,hm=9;s.cells.forEach((c,i)=>{const d=(th-c.t+TAU)%TAU;if(d<hm){hm=d;hd=i}});return hd}
const STATES=[
 {k:"idle",fps:8,n:24,dot:"#8a8b8c",desc:"Ready. Static mark; the core blinks once every three seconds.",
  f:(s,i)=>{const b=i>=18&&i<20;return compose(s,c=>c.col,b?{w:LIGHT,l:RING,r:RING,halo:HALO}:CORE)}},
 {k:"loading",fps:12,n:26,dot:PAL[4],desc:"Connecting or booting. The pen traces the curve, as in the splash.",
  f:(s,i)=>{if(i>=24)return compose(s,()=>null,null);const L=s.cells.length,cnt=i<16?Math.ceil((i+1)/16*L):L;
   return compose(s,(c,j)=>s.rank[j]<cnt?(i<16&&s.rank[j]>=cnt-(s.N>=25?2:1)?WHITE:c.col):null,i<16?null:i===16?{r:RING,halo:HALO}:CORE)}},
 {k:"thinking",fps:12,n:30,dot:PAL[2],desc:"Model is reasoning. A comet orbits the dimmed curve; the core pulses.",
  f:(s,i)=>{const th=i/30*TAU,hd=headOf(s,th);const p=i%15<8;
   return compose(s,(c,j)=>{if(j===hd)return WHITE;const d=(th-c.t+TAU)%TAU;return d<.55?c.col:d<1.1?mix(c.col,BG,.4):DIM(c.col)},p?CORE:{w:LIGHT,l:RING,r:RING,halo:HALO})}},
 {k:"executing",fps:12,n:10,dot:SEM.live,desc:"Running tools or commands. Light chases round the five petals.",
  f:(s,i)=>{const k=Math.floor(i/2)%5;return compose(s,c=>c.k===k?mix(c.col,WHITE,.2):c.k===(k+4)%5?mix(c.col,BG,.3):DIM(c.col),{w:WHITE,l:LIGHT,r:SEM.live,halo:mix(SEM.live,BG,.75)})}},
 {k:"waiting",fps:8,n:16,dot:SEM.attn,desc:"Needs a human: approval, a question, a conflict. Dims, bobs, core blinks amber.",
  f:(s,i)=>{const on=i<8;return compose(s,c=>DIM(c.col),on?{w:WAIT[0],l:WAIT[1],r:SEM.attn,halo:mix(SEM.attn,BG,.75)}:{r:mix(SEM.attn,BG,.55)},0,on?-1:0)}},
 {k:"done",fps:12,n:30,dot:SEM.add,desc:"Turn finished. Green sweeps along the curve, a small hop, then holds.",
  f:(s,i)=>{const L=s.cells.length,cnt=Math.min(L,Math.ceil(i/10*L));return compose(s,(c,j)=>s.rank[j]<cnt?SEM.add:c.col,i>=10?{w:WHITE,l:DONE,r:SEM.add,halo:mix(SEM.add,BG,.75)}:CORE,0,i>=10&&i<13?-1:0)}},
 {k:"error",fps:10,n:24,dot:SEM.del,desc:"Failed or interrupted. A shake, a torn frame, and the core goes out.",
  f:(s,i)=>{const red=SEM.del,dx=i<4?[1,-1,1,-1][i]:0;let g=compose(s,()=>red,{r:i%12<6?red:mix(red,BG,.6)},dx,0);
   if(i===1){const M=g.length,o=blank(M);for(let y=0;y<M;y++){const sh=(y*7)%5===0?1:(y*7)%5===1?-1:0;for(let x=0;x<M;x++){const sx=x-sh;o[y][x]=sx>=0&&sx<M?g[y][sx]:null;}}g=o;}
   return g}}
];
const SM=Object.fromEntries(STATES.map(s=>[s.k,s]));
const CACHE={};const frame=(k,N,i,th="dark",v=DEFV)=>{const key=th+v+k+N+"_"+i;if(CACHE[key])return CACHE[key];use(th);VKEY=v;return CACHE[key]=SM[k].f(SP[N],i)};


const CH="0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
function toJSON(k,N){const s=SM[k],cols=[],frames=[];for(let i=0;i<s.n;i++){frames.push(frame(k,N,i).map(r=>r.map(c=>{if(!c)return".";let j=cols.indexOf(c);if(j<0){cols.push(c);j=cols.length-1;}return CH[j]}).join("")));}
 const palette={};cols.forEach((c,j)=>palette[CH[j]]=c);return{state:k,size:N+2,fps:s.fps,palette,frames}}

const LIVE=new Set();let raf=0;
const reduce=matchMedia("(prefers-reduced-motion:reduce)").matches;
function tick(now){LIVE.forEach(el=>el._tick(now));raf=LIVE.size?requestAnimationFrame(tick):0}
const HB_W=8,HB_H=16;
function drawCanvas(c,g,px,gap,grid){const x=c.getContext("2d"),H=g.length,W=g[0].length;x.clearRect(0,0,c.width,c.height);
 for(let j=0;j<H;j++)for(let i=0;i<W;i++){const col=g[j][i];if(!col&&!grid)continue;x.fillStyle=col||EMPTY;x.fillRect(i*px,j*px,px-(gap?1:0),px-(gap?1:0));}}
function drawTui(el,g){const H=g.length,W=g[0].length;let h="";for(let y=0;y<H;y+=2){h+='<div style="display:flex;height:'+HB_H+'px">';for(let x=0;x<W;x++){const a=g[y][x],b=y+1<H?g[y+1][x]:null;h+='<span style="width:'+HB_W+'px;height:'+HB_H+'px;flex:none'+(a||b?';background:linear-gradient('+(a||"transparent")+' 50%,'+(b||"transparent")+' 50%)':'')+'"></span>';}h+="</div>";}el.innerHTML=h}
class OrreryPixel extends HTMLElement{
 static get observedAttributes(){return["state","size","scale","grid","render","paused","palette"]}
 connectedCallback(){if(!this._root){this.style.display=this.style.display||"inline-block";this.style.lineHeight="0";this.setAttribute("role","img");}
  this._setup();LIVE.add(this);if(!raf)raf=requestAnimationFrame(tick)}
 disconnectedCallback(){LIVE.delete(this)}
 attributeChangedCallback(){if(this.isConnected)this._setup()}
 get state(){const s=this.getAttribute("state");return SM[s]?s:"idle"}set state(v){this.setAttribute("state",v)}
 get size(){const n=+this.getAttribute("size");return SP[n]?n:17}set size(v){this.setAttribute("size",v)}
 _setup(){const N=this.size,M=N+2,tui=this.getAttribute("render")==="tui";this._last=-1;this.setAttribute("aria-label","Orrery · "+this.state);
  if(tui){if(!this._tui){this.innerHTML="";this._c=null;this._tui=document.createElement("div");this._tui.style.cssText="display:flex;flex-direction:column";this.appendChild(this._tui);}
   this._tui.style.width=M*HB_W+"px";}
  else{if(!this._c){this.innerHTML="";this._tui=null;this._c=document.createElement("canvas");this._c.style.cssText="display:block;image-rendering:pixelated";this.appendChild(this._c);}
   const px=Math.max(1,+this.getAttribute("scale")||2);this._px=px;this._gap=this.hasAttribute("grid")&&px>3;this._c.width=M*px;this._c.height=M*px;this._c.style.width=M*px+"px";this._c.style.height=M*px+"px";}
  this._root=1;this._tick(performance.now())}
 _tick(now){const st=SM[this.state],th=themeOf(this),v=variantOf(this);const i=reduce||this.hasAttribute("paused")?0:Math.floor(now/1000*st.fps)%st.n;if(i===this._last&&th===this._th&&v===this._v)return;this._last=i;this._th=th;this._v=v;
  const g=frame(this.state,this.size,i,th,v);use(th);this._tui?this._drawTui(g):this._draw(g)}
 _draw(g){drawCanvas(this._c,g,this._px,this._gap,this.hasAttribute("grid"))}
 _drawTui(g){drawTui(this._tui,g)}
}
customElements.define("orrery-pixel",OrreryPixel);

/* ---------- pixel wordmark: hand-drawn after the Space Grotesk 600 wordmark ---------- */
// glyph = [top row offset, rows]; lg: cap 9 · x-height 6 · descender 3 (12 rows). sm: cap 5 · x-height 4 · descender 2 (7 rows)
const GLYPHS={
 lg:{h:12,gap:2,O:[0,["..#####..",".#######.","##.....##","##.....##","##.....##","##.....##","##.....##",".#######.","..#####.."]],
  r:[3,["##.###.","#######","###....","##.....","##.....","##....."]],
  e:[3,[".#####.","##...##","#######","##.....","##...##",".#####."]],
  y:[3,["##...##","##...##","##...##","##...##","##..###",".######",".....##","##...##",".#####."]]},
 sm:{h:7,gap:1,O:[0,[".###.","#...#","#...#","#...#",".###."]],
  r:[1,["#.##","##..","#...","#..."]],
  e:[1,[".##.","####","#...",".###"]],
  y:[1,["#..#","#..#","#..#",".###","...#",".##."]]}};
const WCACHE={},WM=new Set();
new MutationObserver(()=>WM.forEach(w=>w._setup())).observe(document.documentElement,{attributes:true,attributeFilter:["data-theme","data-palette"]});
function wordmark(sz,th="dark",v=DEFV){const key=sz+"_"+th+"_"+v;if(WCACHE[key])return WCACHE[key];use(th);const G=GLYPHS[sz],letters="Orrery".split(""),wm=VARIANTS[v].wm;
 const W=letters.reduce((w,l,i)=>w+G[l][1][0].length+(i?G.gap:0),0),g=[...Array(G.h)].map(()=>Array(W).fill(null));let x0=0;
 letters.forEach((l,i)=>{const [top,rows]=G[l];rows.forEach((row,y)=>[...row].forEach((ch,x)=>{if(ch==="#")g[top+y][x0+x]=wm(x0+x,W,l==="O")}));x0+=rows[0].length+G.gap});
 return WCACHE[key]=g}
class OrreryPixelWordmark extends HTMLElement{
 static get observedAttributes(){return["size","scale","grid","render","palette"]}
 connectedCallback(){this.style.display=this.style.display||"inline-block";this.style.lineHeight="0";this.setAttribute("role","img");this.setAttribute("aria-label","Orrery");WM.add(this);this._setup()}
 disconnectedCallback(){WM.delete(this)}
 attributeChangedCallback(){if(this.isConnected)this._setup()}
 get size(){return this.getAttribute("size")==="sm"?"sm":"lg"}set size(v){this.setAttribute("size",v)}
 _setup(){const th=themeOf(this),g=wordmark(this.size,th,variantOf(this));use(th);this.innerHTML="";
  if(this.getAttribute("render")==="tui"){const d=document.createElement("div");d.style.cssText="display:flex;flex-direction:column;width:"+g[0].length*HB_W+"px";this.appendChild(d);drawTui(d,g);return}
  const px=Math.max(1,+this.getAttribute("scale")||2),c=document.createElement("canvas");c.style.cssText="display:block;image-rendering:pixelated";c.width=g[0].length*px;c.height=g.length*px;c.style.width=c.width+"px";c.style.height=c.height+"px";this.appendChild(c);
  drawCanvas(c,g,px,this.hasAttribute("grid")&&px>3,this.hasAttribute("grid"))}}
customElements.define("orrery-pixel-wordmark",OrreryPixelWordmark);
window.OrreryPixel={themes:THEMES,variants:Object.keys(VARIANTS),states:STATES.map(({k,fps,n,dot,desc})=>({k,fps,n,dot,desc})),sizes:SIZES,handDrawn:Object.keys(HAND).map(Number),frame,toJSON,wordmark,palette:{PAL,WHITE,LIGHT,RING,HALO,SEM},curve:{deferent:A,epicycle:B,freq:K}};
})();
