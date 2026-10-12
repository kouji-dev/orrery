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
