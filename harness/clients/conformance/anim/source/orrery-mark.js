/* <orrery-mark> — the vector Orrery mark (deferent r22 · epicycle r13 · freq −4) with the same state vocabulary as <orrery-pixel>.
   Attributes: state idle|loading|thinking|executing|waiting|done|error · size CSS px (default 32) · paused · palette ember|sweep|violet
   Colours come from --om-* custom properties set on [data-theme] ancestors, so nested themes resolve by inheritance. */
(function(){
const A=22,B=13,K=-4,TAU=Math.PI*2,SEG=1200;
const epi=t=>[50+A*Math.cos(t)+B*Math.cos(K*t),50+A*Math.sin(t)+B*Math.sin(K*t)];
let PATH="";for(let i=0;i<=260;i++){const p=epi(i/260*TAU);PATH+=(i?"L":"M")+p[0].toFixed(2)+" "+p[1].toFixed(2)+" "}PATH+="Z";
const CUM=[0];{let p=epi(0);for(let i=1;i<=SEG;i++){const q=epi(i/SEG*TAU);CUM.push(CUM[i-1]+Math.hypot(q[0]-p[0],q[1]-p[1]));p=q}}
const LEN=CUM[SEG];
const tAt=f=>{f=((f%1)+1)%1;const L=f*LEN;let lo=0,hi=SEG;while(lo<hi){const m=(lo+hi)>>1;CUM[m]<L?lo=m+1:hi=m}return lo/SEG*TAU};
const ease=x=>1-Math.pow(1-x,3),cl=x=>Math.max(0,Math.min(1,x));
const CSS=`:root,[data-theme=dark]{--om-1:#ff5d9e;--om-2:#d65bcb;--om-3:#a855f7;--om-4:#6f93f2;--om-5:#22d3ee;--om-v1:#d8bcff;--om-v2:#a86bff;--om-v3:#6f3fd6;--om-core:#ffffff;--om-core2:#f3e3ff;--om-ring:#a855f7;--om-glow:rgba(168,85,247,.55);--om-live:#3fb6c4;--om-attn:#d9a441;--om-add:#57c98a;--om-del:#e06c7a;--om-bg:#0d0e10}
[data-theme=light]{--om-1:#d42f7c;--om-2:#b23aa8;--om-3:#8a3fe0;--om-4:#3f63d6;--om-5:#0a86a3;--om-v1:#9a5ae6;--om-v2:#7a38d4;--om-v3:#4f1f9c;--om-core:#2b1450;--om-core2:#5b2aa0;--om-ring:#8d4dcc;--om-glow:rgba(141,77,204,.28);--om-live:#006e82;--om-attn:#875a00;--om-add:#0f6e4a;--om-del:#b42e4d;--om-bg:#f2f2f2}
orrery-mark{display:inline-block;line-height:0;vertical-align:middle}orrery-mark svg{display:block;overflow:visible}`;
let uid=0;
const GRADS={
 ember:u=>`<radialGradient id="g${u}" gradientUnits="userSpaceOnUse" cx="50" cy="50" r="36"><stop offset=".22" stop-color="var(--om-1)"/><stop offset=".58" stop-color="var(--om-3)"/><stop offset=".98" stop-color="var(--om-5)"/></radialGradient>`,
 sweep:u=>`<linearGradient id="g${u}" gradientUnits="userSpaceOnUse" x1="15" y1="15" x2="85" y2="85"><stop offset="0" stop-color="var(--om-1)"/><stop offset=".5" stop-color="var(--om-3)"/><stop offset="1" stop-color="var(--om-5)"/></linearGradient>`,
 violet:u=>`<radialGradient id="g${u}" gradientUnits="userSpaceOnUse" cx="50" cy="50" r="36"><stop offset=".22" stop-color="var(--om-v1)"/><stop offset=".6" stop-color="var(--om-v2)"/><stop offset="1" stop-color="var(--om-v3)"/></radialGradient>`};
const DEFP="ember";
const paletteOf=el=>{const a=el.getAttribute("palette");if(GRADS[a])return a;const h=el.closest("[data-palette]"),v=h&&h.getAttribute("data-palette");return GRADS[v]?v:DEFP};
const sa=(el,o)=>{for(const k in o)el.setAttribute(k,o[k])};
const dim=(c,p)=>`color-mix(in oklch,var(--om-${c}),var(--om-bg) ${p}%)`;
/* each state paints the layers for time t (s since the state was set). r = base path, s/s2 = overlays, c = core, h = halo, n = pen, g = transform group */
const STATES={
 idle:(E,t)=>{const ph=t%3,b=ph<.4?Math.sin(ph/.4*Math.PI):0;
  sa(E.r,{opacity:1,"stroke-dasharray":"none"});sa(E.s,{opacity:0});sa(E.s2,{opacity:0});sa(E.n,{opacity:0});
  sa(E.c,{r:5+1.4*b,opacity:1});E.c.style.fill="var(--om-core)";E.h.style.fill="var(--om-ring)";sa(E.h,{opacity:.3+.25*b,r:12});E.g.setAttribute("transform","")},
 loading:(E,t)=>{const p=t%2.9;let f=1,op=1,pen=0,core=1;
  if(p<2){f=ease(p/2);pen=1;core=cl((f-.82)/.18)}else if(p<2.5){pen=1-cl((p-2)/.3)}else op=1-cl((p-2.5)/.4);
  sa(E.r,{opacity:op,"stroke-dasharray":"1000","stroke-dashoffset":1000*(1-f)});sa(E.s,{opacity:0});sa(E.s2,{opacity:0});
  const q=epi(tAt(f));sa(E.n,{cx:q[0],cy:q[1],opacity:pen*op,r:3.4});E.n.style.fill="var(--om-core)";
  sa(E.c,{r:5*core,opacity:op});E.c.style.fill="var(--om-core)";E.h.style.fill="var(--om-ring)";sa(E.h,{opacity:.35*core*op,r:12});E.g.setAttribute("transform","")},
 thinking:(E,t)=>{const f=(t%2.4)/2.4,pu=.5+.5*Math.sin(t/1.3*TAU);
  sa(E.r,{opacity:.3,"stroke-dasharray":"none"});
  sa(E.s,{opacity:1,"stroke-dasharray":"190 810","stroke-dashoffset":-(f*1000)});E.s.style.stroke=`url(#g${E.u})`;
  sa(E.s2,{opacity:.9,"stroke-dasharray":"55 945","stroke-dashoffset":-(f*1000+135)});E.s2.style.stroke="var(--om-core2)";
  const q=epi(tAt(f+.19));sa(E.n,{cx:q[0],cy:q[1],opacity:1,r:3});E.n.style.fill="var(--om-core)";
  sa(E.c,{r:4.6+1.4*pu,opacity:1});E.c.style.fill="var(--om-core)";E.h.style.fill="var(--om-ring)";sa(E.h,{opacity:.2+.3*pu,r:11});E.g.setAttribute("transform","")},
 executing:(E,t)=>{const f=(t%1.1)/1.1;
  sa(E.r,{opacity:.38,"stroke-dasharray":"none"});
  sa(E.s,{opacity:1,"stroke-dasharray":"200 800","stroke-dashoffset":-(f*1000)});E.s.style.stroke=`url(#g${E.u})`;sa(E.s2,{opacity:0});sa(E.n,{opacity:0});
  sa(E.c,{r:5,opacity:1});E.c.style.fill="var(--om-core)";E.h.style.fill="var(--om-live)";sa(E.h,{opacity:.45,r:12});E.g.setAttribute("transform","")},
 waiting:(E,t)=>{const on=(t%1.6)<.9,y=-2.4*(.5-.5*Math.cos(t/2*TAU));
  sa(E.r,{opacity:.4,"stroke-dasharray":"none"});sa(E.s,{opacity:0});sa(E.s2,{opacity:0});sa(E.n,{opacity:0});
  sa(E.c,{r:5,opacity:1});E.c.style.fill=on?"var(--om-attn)":dim("attn",55);E.h.style.fill="var(--om-attn)";sa(E.h,{opacity:on?.4:.12,r:12});E.g.setAttribute("transform",`translate(0 ${y.toFixed(2)})`)},
 done:(E,t)=>{const f=ease(cl(t/.8)),hop=t>.8&&t<1.1?-3*Math.sin((t-.8)/.3*Math.PI):0;
  sa(E.r,{opacity:1,"stroke-dasharray":"none"});
  sa(E.s,{opacity:t<1.1?1:1-cl((t-1.1)/.7),"stroke-dasharray":"1000","stroke-dashoffset":1000*(1-f)});E.s.style.stroke="var(--om-add)";sa(E.s2,{opacity:0});sa(E.n,{opacity:0});
  sa(E.c,{r:5+(t>.8&&t<1.1?1:0),opacity:1});E.c.style.fill="var(--om-core)";E.h.style.fill=f<1?"var(--om-ring)":"var(--om-add)";sa(E.h,{opacity:.4,r:12});E.g.setAttribute("transform",`translate(0 ${hop.toFixed(2)})`)},
 error:(E,t)=>{const x=t<.4?2.6*Math.sin(t/.4*TAU*2)*(1-t/.4):0,on=(t%1.4)<.7;
  sa(E.r,{opacity:0});sa(E.s,{opacity:1,"stroke-dasharray":"none"});E.s.style.stroke="var(--om-del)";sa(E.s2,{opacity:0});sa(E.n,{opacity:0});
  sa(E.c,{r:5,opacity:1});E.c.style.fill=on?dim("del",30):dim("del",70);E.h.style.fill="var(--om-del)";sa(E.h,{opacity:.15,r:12});E.g.setAttribute("transform",`translate(${x.toFixed(2)} 0)`)}};
const LIVE=new Set();let raf=0;
const reduce=matchMedia("(prefers-reduced-motion:reduce)").matches;
function tick(now){LIVE.forEach(el=>el._tick(now));raf=LIVE.size?requestAnimationFrame(tick):0}
class OrreryMark extends HTMLElement{
 static get observedAttributes(){return["state","size","paused","palette"]}
 connectedCallback(){if(!document.getElementById("orrery-mark-css")){const s=document.createElement("style");s.id="orrery-mark-css";s.textContent=CSS;document.head.appendChild(s)}
  if(!this._E)this._build();this._apply();this._t0=performance.now();LIVE.add(this);if(!raf)raf=requestAnimationFrame(tick)}
 disconnectedCallback(){LIVE.delete(this)}
 attributeChangedCallback(n){if(!this._E)return;if(n==="state")this._t0=performance.now();this._apply()}
 get state(){const s=this.getAttribute("state");return STATES[s]?s:"idle"}set state(v){this.setAttribute("state",v)}
 get size(){return Math.max(8,+this.getAttribute("size")||32)}set size(v){this.setAttribute("size",v)}
 _build(){const u=++uid;this.setAttribute("role","img");
  this.innerHTML=`<svg viewBox="11 11 78 78" fill="none"><defs><g id="d${u}"></g></defs><g class="g"><circle class="h" cx="50" cy="50" r="12"/><path class="r" d="${PATH}" pathLength="1000" stroke-linecap="round" stroke-linejoin="round"/><path class="s" d="${PATH}" pathLength="1000" stroke-linecap="round" stroke-linejoin="round" opacity="0"/><path class="s2" d="${PATH}" pathLength="1000" stroke-linecap="round" stroke-linejoin="round" opacity="0"/><circle class="c" cx="50" cy="50" r="5"/><circle class="n" r="3.4" opacity="0"/></g></svg>`;
  const q=s=>this.querySelector(s);this._E={u,svg:q("svg"),defs:q("defs"),g:q(".g"),r:q(".r"),s:q(".s"),s2:q(".s2"),c:q(".c"),h:q(".h"),n:q(".n")}}
 _apply(){const E=this._E,S=this.size,p=paletteOf(this);this.setAttribute("aria-label","Orrery · "+this.state);
  if(E.p!==p){E.p=p;E.defs.innerHTML=GRADS[p](E.u);E.r.style.stroke=`url(#g${E.u})`}
  const sw=S<24?6:S<40?4.4:S<80?3.8:3.3;sa(E.svg,{width:S,height:S});[E.r,E.s,E.s2].forEach(x=>x.setAttribute("stroke-width",sw));
  E.svg.style.filter=S>=24?`drop-shadow(0 0 ${(S*.07).toFixed(1)}px var(--om-glow))`:"none";this._last=null;this._tick(performance.now())}
 _tick(now){const t=reduce||this.hasAttribute("paused")?0:(now-this._t0)/1000;STATES[this.state](this._E,t)}
}
customElements.define("orrery-mark",OrreryMark);
window.OrreryMark={path:PATH,states:Object.keys(STATES),palettes:Object.keys(GRADS),epi};
})();
