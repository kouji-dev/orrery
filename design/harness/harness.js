(()=>{
const $=s=>document.querySelector(s);
const scr=$('#scr'),T=$('#tx'),inpT=$('#inpT'),spinEl=$('#spin'),stEl=$('#status'),hintEl=$('#hints'),mascot=$('#mascot'),pill=$('#pill');
const CH=[['boot','Boot'],['auth','Auth'],['env','MCP & skills'],['models','Models'],['plan','Prompt & plan'],['tools','Tools'],['approve','Approval'],['run','Run & recover'],['done','Done']];
const ST={idle:['Idle','--st-idle','d'],loading:['Loading','--sem-live','lv'],thinking:['Thinking','--ui-ink','ac'],executing:['Executing','--sem-live','lv'],waiting:['Waiting','--sem-attn','at'],done:['Done','--sem-add','ok'],error:['Error','--sem-del','er']};
const HINT={def:'? shortcuts · / commands · @ mention files · shift+tab mode',work:'esc to interrupt · ctrl+t todos · ctrl+o expand',pick:'↑↓ select · enter confirm · esc cancel',none:''};
let gen=0,paused=false,speed=1,ff=false,target='boot',cur='boot';
let S;
class Cancel{}
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
async function wait(ms){const g=gen;if(ff){await 0;if(g!==gen)throw new Cancel;return}let left=ms;while(left>0){await sleep(20);if(g!==gen)throw new Cancel;if(!paused)left-=20*speed}}
const esc=s=>String(s).replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;');
const fk=n=>n>=1000?(n/1000).toFixed(1)+'k':String(n);
const down=()=>{scr.scrollTop=scr.scrollHeight};
function blk(cls,html){const d=document.createElement('div');d.className='blk '+(cls||'');if(html!=null)d.innerHTML=html;T.appendChild(d);down();return d}
function ln(p,html,cls){const d=document.createElement('div');d.className='l '+(cls||'');d.innerHTML=html;p.appendChild(d);down();return d}
function hints(k){hintEl.textContent=HINT[k]}
function setState(s){mascot.setAttribute('state',s);const[t,v]=ST[s];pill.lastChild.textContent=t.toLowerCase();pill.firstChild.style.background='var('+v+')'}
function tok(n){S.tok+=n;status()}
function status(){
 const m=S.model?`<span class="i">${S.model}</span><span class="dd">·</span><span class="d">${S.provider}</span>`:'<span class="at">no provider</span>';
 const pct=S.model?Math.min(99,Math.round(4+S.tok/1600)):0,f=Math.round(pct/10);
 const bar=`<span class="ac">${'━'.repeat(f)}</span><span class="bar0">${'━'.repeat(10-f)}</span>`;
 stEl.innerHTML=`${m}<span class="sep">│</span><span class="d pth">~/northwind/payments</span><span class="d pth">⎇ fix/stripe-retry</span><span class="sep">│</span><span>ctx ${bar}</span><span class="d">${pct}%</span><span class="sep">│</span><span class="d">${fk(S.tok)} tok · $${(S.tok*0.000011).toFixed(2)}</span><span class="grow"></span><span class="${S.auto?'ac':'dd'}">${S.auto?'⏵⏵ auto-edit':'⏵ ask before edits'}</span>`}
let spinT=null,spinFin='';
function spin(verb,state){stopSpin();setState(state);hints('work');const cls=ST[state][2],work=state==='thinking'||state==='executing';let el=0,ti=0,to=0,last=performance.now();
 const draw=()=>{const s=Math.floor(el/1000);spinEl.innerHTML=`<span class="${cls}">${verb}…</span> <span class="dd">(${s}s${work?` · ↑ ${fk(ti)} · ↓ ${fk(to)} tokens`:''} · esc to interrupt)</span>`;spinFin=work?`<span class="d">Worked for ${Math.max(1,s)}s</span> <span class="dd">· ↑ ${fk(ti)} · ↓ ${fk(to)} tokens</span>`:''};
 draw();spinT=setInterval(()=>{const now=performance.now();if(!paused){el+=(now-last)*speed;ti+=Math.round(Math.random()*60*speed);to+=Math.round(Math.random()*18*speed)}last=now;draw()},110)}
function stopSpin(){clearInterval(spinT);spinT=null;spinEl.innerHTML=spinFin;spinFin='';hints('def')}
async function type(txt){inpT.textContent='';for(const c of txt){inpT.textContent+=c;await wait(c===' '?45:24+Math.random()*34)}await wait(380)}
async function submit(txt,cmd){await type(txt);blk('u',`<div class="l"><span class="dd">› </span>${cmd?`<span class="ac">${esc(txt)}</span>`:esc(txt)}</div>`);inpT.textContent='';await wait(260)}
function say(html){const b=blk('g',`<span class="bul">●</span><div></div>`);html.split('\n').forEach(h=>ln(b.lastChild,h));return b}
function tool(name,args,tag){
 const b=blk('g',`<span class="bul run">●</span><div><div class="l"><b>${name}</b><span class="d">(${esc(args)})</span>${tag?`  <span class="tag">${tag}</span>`:''}</div><div class="res" hidden><span class="k">⎿</span><div></div></div></div>`);
 const res=b.querySelector('.res'),out=res.lastChild,bul=b.firstChild;
 return{res(h,c){res.hidden=false;return ln(out,h,c)},el:out,diff(rows){res.hidden=false;rows.forEach(([n,s,c])=>{const d=document.createElement('div');d.className='l df '+(s==='+'?'a':s==='-'?'r':'');d.innerHTML=`<span class="ln">${n}</span>${s} ${esc(c)}`;out.appendChild(d)});down()},
  live(){bul.className='bul run'},end(ok){bul.className='bul '+(ok===false?'erb':ok==='w'?'atb':'okb')}}}
async function picker(title,rows,path,cls){
 const b=blk('box '+(cls||''));let c=path[0];
 const draw=()=>{b.innerHTML=title+rows.map((r,i)=>r.h!=null?`<div class="l">${r.h}</div>`:`<div class="l ${i===c?'on':''}">${i===c?'❯ ':'  '}${r.t}</div>`).join('');down()};
 draw();hints('pick');await wait(700);
 for(const i of path.slice(1)){c=i;draw();await wait(480)}
 await wait(420);hints('def');return{b,c}}
function plan(st,items){const t=tool('Plan','update');
 items.forEach((x,i)=>{const s=st[i];t.res(`${s==='d'?'☒':s==='a'?'◼':'☐'} ${x}`,s==='d'?'todo-d':s==='a'?'todo-a':'todo-p')});t.end(true)}
const TODO=['Read PAY-412 and the webhook handler','Add withRetry(): exponential backoff, full jitter, max 5','Wrap dispatchEvent in the Stripe handler','Run webhook tests','Summarise changes'];
async function ch(k){cur=k;chips();if(ff&&k===target)ff=false}

async function play(){
 await ch('boot');
 setState('loading');hints('none');
 const sh=blk('',`<div class="l"><span class="d">~/northwind/payments</span> <span class="ok">❯</span> <span class="i"></span></div>`),shT=sh.querySelector('.i');
 await wait(500);for(const c of 'orrery'){shT.textContent+=c;await wait(70)}await wait(400);
 const bn=blk('banner',`<orrery-pixel size="13" render="tui" state="loading"></orrery-pixel><div class="col"><orrery-pixel-wordmark size="lg" render="tui"></orrery-pixel-wordmark></div>`);
 const col=bn.querySelector('.col'),big=bn.firstChild;
 ln(col,'<b>harness</b> <span class="d">v0.9.2 · agent runtime</span>');
 ln(col,'<span class="d">~/northwind/payments · ⎇ fix/stripe-retry</span>');
 ln(col,'');
 ln(col,'<span class="dd">/login providers · /models switch · /mcp servers · /help</span>');
 spin('Starting','loading');await wait(2000);stopSpin();big.setAttribute('state','idle');
 const st=blk('');
 ln(st,'<span class="ok">✓</span> <span class="d">config   </span> ~/.orrery/config.toml');await wait(220);
 ln(st,'<span class="ok">✓</span> <span class="d">project  </span> ORRERY.md <span class="dd">· 42 lines</span>');await wait(220);
 ln(st,'<span class="at">▲</span> <span class="d">auth     </span> no provider signed in <span class="dd">· run</span> <span class="ac">/login</span>');
 setState('idle');status();await wait(1200);

 await ch('auth');
 await submit('/login',1);
 const P=[{t:'Anthropic   <span class="dd">Claude Pro / Max · oauth</span>'},{t:'Anthropic   <span class="dd">API key</span>'},{t:'OpenAI      <span class="dd">ChatGPT Plus / Pro · oauth</span>'},{t:'OpenAI      <span class="dd">API key</span>'},{t:'Google      <span class="dd">Gemini API key</span>'},{t:'OpenRouter  <span class="dd">API key</span>'},{t:'Ollama      <span class="dd">local · auto-detect</span>'}];
 let pk=await picker('<div class="l hd">Sign in to a provider</div><div class="l dd">Subscriptions use oauth. Keys are stored in the system keychain.</div><div class="l"> </div>',P,[0,1,2,1,0]);
 pk.b.className='blk';pk.b.innerHTML='';
 ln(pk.b,'<span class="ok">✓</span> Anthropic <span class="dd">· Claude Pro / Max</span>');
 ln(pk.b,'<span class="d">  Opening browser to sign in…</span>');
 ln(pk.b,'<span class="dd">  </span><a>https://auth.orrery.dev/oauth/anthropic?code=K7F-2QX</a>');
 spin('Waiting for browser','loading');await wait(2200);stopSpin();
 ln(pk.b,'<span class="ok">✓</span> Signed in as <b>maya@northwind.dev</b> <span class="dd">· Claude Max · token in keychain</span>');
 S.model='claude-sonnet-4.5';S.provider='anthropic';setState('done');status();await wait(900);setState('idle');
 await submit('/login openai --key',1);
 const kb=blk('');const kl=ln(kb,'<span class="d">Paste API key:</span> <span class="i"></span>'),kt=kl.lastChild;
 kt.textContent='sk-proj-';await wait(300);for(let i=0;i<14;i++){kt.textContent+='•';await wait(30)}kt.textContent+='3f9a';
 spin('Verifying','loading');await wait(900);stopSpin();
 ln(kb,'<span class="ok">✓</span> OpenAI key verified <span class="dd">· 41 models · stored in keychain</span>');setState('idle');await wait(900);

 await ch('env');
 const eb=blk('');ln(eb,'<b>Environment</b>');
 const M=[['github','stdio','26 tools'],['linear','http · oauth','11 tools'],['postgres','stdio',null],['sentry','http','8 tools']];
 const rows=M.map(([n,t])=>ln(eb,`<span class="lv">◜</span> <span class="d">mcp     </span> ${n.padEnd(10)}<span class="dd">connecting… · ${t}</span>`));
 spin('Connecting MCP servers','loading');
 for(const i of [1,0,3,2]){await wait(i===2?1400:500);const[n,t,c]=M[i];
  rows[i].innerHTML=c?`<span class="ok">✓</span> <span class="d">mcp     </span> ${n.padEnd(10)}${c.padEnd(10)}<span class="dd">${t}</span>`:`<span class="er">✗</span> <span class="d">mcp     </span> ${n.padEnd(10)}<span class="er">ECONNREFUSED 127.0.0.1:5432</span> <span class="dd">· /mcp to retry</span>`}
 stopSpin();await wait(300);
 ln(eb,`<span class="ok">✓</span> <span class="d">skills  </span> 5 found   <span class="dd">payments-conventions · deploy-check · db-migrations · changelog · pdf</span>`);await wait(250);
 ln(eb,`<span class="ok">✓</span> <span class="d">context </span> ORRERY.md + 45 tool schemas <span class="dd">· 6.1k tok</span>`);
 tok(6100);setState('idle');await wait(1300);

 await ch('models');
 await submit('/models',1);
 const MR=[{h:'<span class="dd">  model                       ctx    $ in / out per Mtok</span>'},{h:'<span class="i">anthropic</span>  <span class="ok">✓</span> <span class="dd">Claude Max</span>'},
  {t:'claude-sonnet-4.5  <span class="dd">       200k   subscription</span>  <span class="ok">● current</span>'},{t:'claude-opus-4.1  <span class="dd">         200k   subscription</span>'},{t:'claude-haiku-4.5  <span class="dd">        200k   subscription</span>'},
  {h:'<span class="i">openai</span>     <span class="ok">✓</span> <span class="dd">api key</span>'},{t:'gpt-5  <span class="dd">                   400k   1.25 / 10.00</span>'},{t:'gpt-5-codex  <span class="dd">             400k   1.25 / 10.00</span>'},{t:'gpt-5-mini  <span class="dd">              400k   0.25 / 2.00</span>'},
  {h:'<span class="i">google</span>     <span class="dd">○ not signed in · /login</span>'},
  {h:'<span class="i">ollama</span>     <span class="ok">✓</span> <span class="dd">local · localhost:11434</span>'},{t:'qwen3-coder:30b  <span class="dd">         256k   local</span>'}];
 pk=await picker('<div class="l hd">Select a model</div><div class="l"> </div>',MR,[2,3,4,6,7,6,4,3]);
 pk.b.className='blk';pk.b.innerHTML='';
 ln(pk.b,'<span class="ok">✓</span> Model set to <b>claude-opus-4.1</b> <span class="dd">· anthropic · reasoning: medium</span>');
 S.model='claude-opus-4.1';status();await wait(1100);

 await ch('plan');
 await submit('PAY-412: stripe webhooks drop events when our handler 5xxs. add retries with exponential backoff + jitter, cap at 5 attempts, and make sure the webhook tests pass');
 spin('Orbiting','thinking');await wait(2400);stopSpin();tok(1400);
 blk('','<div class="l think">✻ Thought for 4s <span style="font-style:normal">· ctrl+o to expand</span></div>');
 spin('Loading skill','executing');
 let t=tool('Skill','payments-conventions');await wait(900);
 t.res('Loaded <span class="dd">SKILL.md + references/retry-policy.md · 1.8k tok</span>');t.end(true);tok(1800);stopSpin();await wait(300);
 say('I\'ll read the issue and the current handler, then add a retry wrapper around the dispatch.');await wait(500);
 plan('ppppp',TODO);setState('idle');await wait(1200);

 await ch('tools');
 plan('apppp',TODO);await wait(300);
 spin('Calling linear','executing');
 t=tool('linear.get_issue','PAY-412','mcp');await wait(1000);
 t.res('<span class="i">"Stripe webhooks drop events on handler 5xx"</span> <span class="dd">· In Progress · @maya · 3 comments</span>');t.end(true);tok(900);
 spin('Reading','executing');t=tool('Read','src/webhooks/stripe.ts');await wait(700);t.res('Read <b>142</b> lines');t.end(true);tok(2600);
 t=tool('Grep','"dispatchEvent", src/');await wait(600);t.res('<b>4</b> matches in 3 files');t.end(true);tok(700);
 spin('Tracing epicycles','thinking');await wait(2000);stopSpin();tok(1900);
 say('The handler calls <span class="i">dispatchEvent</span> once and returns 500 on any throw, so a transient\nfailure leaves the retry to Stripe\'s hourly schedule. I\'ll retry locally with backoff\nand keep the 500 as the last resort.');await wait(700);
 plan('daapp',TODO);await wait(300);
 spin('Writing','executing');t=tool('Write','src/webhooks/retry.ts');await wait(1100);
 t.res('Wrote <b>24</b> lines');
 t.diff([['1','+','export async function withRetry<T>(fn: () => Promise<T>, max = 5, base = 200) {'],['2','+','  for (let attempt = 0; attempt <= max; attempt++) {'],['3','+','    try { return await fn(); }'],['4','+','    catch (err) {'],['5','+','      if (attempt === max || !isRetryable(err)) throw err;'],['6','+','      await sleep(Math.random() * base * 2 ** attempt);']]);
 t.res('<span class="dd">… +18 lines (ctrl+o to expand)</span>');t.end(true);tok(2200);
 t=tool('Update','src/webhooks/stripe.ts');await wait(1000);
 t.res('Updated with <span class="ok">+3</span> <span class="er">−1</span>');
 t.diff([['58',' ','  const event = verifySignature(req);'],['59','-','  await dispatchEvent(event);'],['59','+','  await withRetry(() => dispatchEvent(event), 5, 200);'],['60','+','  // on exhaustion withRetry rethrows; Stripe retries on 500'],['61',' ','  return res.status(200).end();']]);
 t.end(true);tok(1500);stopSpin();setState('idle');await wait(1100);

 await ch('approve');
 plan('dddap',TODO);await wait(300);
 const bt=tool('Bash','npm test -- webhooks');bt.end('w');setState('waiting');
 pk=await picker('<div class="l at">Bash command</div><div class="l"> </div><div class="l i">  npm test -- webhooks</div><div class="l dd">  Run the webhook test suite</div><div class="l"> </div><div class="l">Allow Orrery to run this command?</div>',
  [{t:'1. Yes'},{t:'2. Yes, and don\'t ask again for <b>npm test</b> in this project'},{t:'3. No, tell Orrery what to do differently <span class="dd">(esc)</span>'}],[0,1],'warn');
 pk.b.remove();
 bt.res('<span class="ok">Allowed</span> <span class="dd">· npm test remembered for this project</span>');await wait(400);

 await ch('run');
 bt.live();
 spin('Running','executing');
 const out=['<span class="dd">&gt; payments@2.4.0 test</span>','<span class="dd">&gt; vitest run webhooks</span>',' <span class="ok">✓</span> webhooks/signature.test.ts <span class="dd">(6)</span>',' <span class="ok">✓</span> webhooks/stripe.test.ts <span class="dd">(9)</span>',' <span class="er">✗</span> webhooks/retry.test.ts <span class="dd">(5)</span> <span class="er">1 failed</span>','   <span class="er">× gives up after 5 attempts</span>','     expected dispatch to be called <span class="i">5</span> times, got <span class="er">6</span>','<span class="i">Tests</span>  <span class="er">1 failed</span> <span class="dd">|</span> <span class="ok">19 passed</span> <span class="dd">(20) · 2.41s</span>'];
 for(const o of out){await wait(o.includes('✓')?500:260);bt.res(o)}
 bt.end(false);stopSpin();setState('error');tok(1300);await wait(1800);
 spin('Recalculating','thinking');await wait(1600);stopSpin();tok(900);
 say('Off by one: the loop counts the first call as attempt 0, so it makes 6 calls. Fixing the bound.');await wait(500);
 spin('Editing','executing');t=tool('Update','src/webhooks/retry.ts');await wait(900);
 t.res('Updated with <span class="ok">+1</span> <span class="er">−1</span>');
 t.diff([['2','-','  for (let attempt = 0; attempt <= max; attempt++) {'],['2','+','  for (let attempt = 1; attempt <= max; attempt++) {']]);t.end(true);tok(800);
 const b2=tool('Bash','npm test -- webhooks','allowed · remembered');spin('Running','executing');
 for(const o of [out[0],out[1],out[2],out[3],' <span class="ok">✓</span> webhooks/retry.test.ts <span class="dd">(5)</span>','<span class="i">Tests</span>  <span class="ok">20 passed</span> <span class="dd">(20) · 2.18s</span>']){await wait(o.includes('✓')?450:240);b2.res(o)}
 b2.end(true);stopSpin();tok(1200);await wait(600);

 await ch('done');
 plan('dddda',TODO);await wait(300);
 spin('Summarising','thinking');await wait(1200);stopSpin();tok(1100);
 say('PAY-412 is fixed on <span class="i">fix/stripe-retry</span>.\n<span class="dd">•</span> <span class="ch">src/webhooks/retry.ts</span> new withRetry(): 5 attempts, backoff from 200 ms, full jitter\n<span class="dd">•</span> <span class="ch">src/webhooks/stripe.ts</span> dispatchEvent wrapped; still returns 500 if every attempt fails\n<span class="dd">•</span> 20/20 webhook tests pass\nNothing is pushed yet. I can open a PR through the github server if you want.');
 await wait(400);plan('ddddd',TODO);
 blk('','<div class="l"><span class="ok">✓ Done</span> <span class="dd">· 1m 52s · 9 tool calls · '+fk(S.tok)+' tokens · $'+(S.tok*0.000011).toFixed(2)+'</span></div>');
 setState('done');
}

function reset(){T.innerHTML='';spinFin='';stopSpin();inpT.textContent='';S={model:null,provider:null,tok:0,auto:true};status();setState('idle');hints('def')}
async function run(){try{await play()}catch(e){if(!(e instanceof Cancel))console.error(e)}}
function jump(k){gen++;reset();target=k;ff=k!=='boot';paused=false;upd();run()}
const chipsEl=$('#chips');
chipsEl.innerHTML=CH.map(([k,n])=>`<button data-k="${k}">${n}</button>`).join('');
chipsEl.onclick=e=>{const k=e.target.dataset.k;if(k)jump(k)};
function chips(){const ci=CH.findIndex(c=>c[0]===cur);[...chipsEl.children].forEach((b,i)=>{b.classList.toggle('on',i===ci);b.classList.toggle('past',i<ci)})}
const sp=$('#speed');sp.innerHTML=[1,2,4].map(n=>`<button data-n="${n}">${n}×</button>`).join('');
sp.onclick=e=>{const n=+e.target.dataset.n;if(n){speed=n;upd()}};
function upd(){$('#play').textContent=paused?'Play':'Pause';[...sp.children].forEach(b=>b.classList.toggle('on',+b.dataset.n===speed))}
$('#play').onclick=()=>{paused=!paused;upd()};
$('#restart').onclick=()=>jump('boot');
document.addEventListener('keydown',e=>{if(e.code==='Space'&&e.target===document.body){e.preventDefault();paused=!paused;upd()}});
jump('boot');
})();
