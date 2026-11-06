import json, copy
def w(name, base, states):
    open(name+'.json','w',encoding='utf8').write(json.dumps({"base":base,"states":states},ensure_ascii=False,indent=1)+'\n')
T=lambda n,a,**k:{"b":"tool","name":n,"args":a,**k}
R=lambda t,**k:{"b":"res","text":t,**k}

# ── L2·1 mention
MI=[{"path":"src/webhooks/stripe.ts","meta":"file"},{"path":"src/lib/stripe-client.ts","meta":"file"},{"path":"stripeSignature","meta":"ƒ retry.ts:4"}]
w('mention',{"query":"stri","typed":"explain @stri","items":MI,"selected":0},
 {"default":{},"focused":{"chip":"@stripe.ts","typed":"why does this 500?"},
  "loading":{"state":"indexing","note":"indexing 2,341 files…"},
  "empty":{"query":"stripx","typed":"explain @stripx","items":[]},
  "error":{"state":"error","error":"File index failed: .gitignore unreadable. Fix permissions, then ctrl+r to reindex."},
  "disabled":{"state":"outside","error":"@/etc/hosts"}})

# ── L2·2 attach
A={"text":"image #1 · 240 KB"};Bc={"text":"build.log · 12 KB"}
w('attach',{"chips":[A,Bc],"typed":"what is wrong in this screenshot?","hint":"↑ select chips|ctrl+v paste image"},
 {"default":{},"focused":{"selected":1,"hint":"del remove|←→ move|esc text"},
  "loading":{"chips":[A,{"text":"image #2 · 40%","state":"uploading"}]},
  "error":{"chips":[A,{"text":"image #3 too big","state":"rejected"}],"message":["error","image #3 is 24 MB; the limit is 20 MB. del removes it."]},
  "disabled":{"chips":[{"text":"image #1 · no vision","state":"unsupported"}],"message":["warn","claude-haiku-4.5 cannot read images. /model to switch, or del to drop."]}})

# ── L2·3 palette
def pal(dis=False, loading=False):
    return [{"label":"commands","items":[{"label":"/model","detail":"switch model"},{"label":"/mcp","detail":"MCP servers","disabled":dis}]},
            {"label":"settings","items":[{"label":"model.effort","detail":"medium"}]},
            {"label":"sessions","items":[] if loading else [{"label":"add retries to stripe webhook","detail":"2h"}],**({"loading":"loading sessions…"} if loading else {})}]
w('palette',{"query":"","groups":pal(),"selected":"/model"},
 {"default":{},"focused":{"query":"mo","selected":"model.effort"},"loading":{"groups":pal(loading=True)},
  "empty":{"query":"zzz","groups":[]},
  "error":{"groups":[{"label":"commands","items":[{"label":"/model","detail":"switch model"}]},{"label":"sessions","error":"Session index is locked by another orrery. Close it, then r."}]},
  "disabled":{"groups":pal(dis=True)}})

# ── L2·4 search
th=[[['● ','i'],['wrap dispatch in a ','i'],['retry','hl2'],[' with backoff','i']],[['  ⎿ ','dd'],['added withRetry()','d']],[['● ','i'],['the ','i'],['retry','hl'],[' loop makes 6 calls','i']]]
w('search',{"scope":"transcript","query":"retry","count":"2/12","rows":th},
 {"default":{"scope":"history","query":"retr","entry":"add retries to the stripe webhook","count":"3 of 12"},
  "focused":{},"loading":{"state":"searching","note":"searching 2,400 turns"},"empty":{"state":"empty","query":"retires"},
  "error":{"state":"error","query":"retry(","error":"Unclosed ( at 6. Escape it as \\( or press ctrl+e to search as plain text."}})

# ── L2·5 help
HK=[['enter','send'],['shift+enter','newline'],['↑ / ↓','history'],['ctrl+r','search history'],['/','commands'],['@','files'],['!','shell'],['esc','stop turn'],['esc esc','rewind'],['shift+tab','mode'],['ctrl+o','reasoning'],['ctrl+k','palette'],['pgup/pgdn','scroll'],['ctrl+c','interrupt · quit']]
keys=[{"key":k,"action":a} for k,a in HK]
kd=copy.deepcopy(keys);kd[8]["disabled"]=True
w('help',{"keys":keys,"visible":10},
 {"default":{},"focused":{"filter":"s"},"empty":{"filter":"zz"},"disabled":{"keys":kd,"note":"esc esc is off: no checkpoints in this session"}})

# ── L2·6 vim (the input's vim prop)
vt='add retries to the stripe handler'
w('vim',{"focus":True,"text":vt,"vim":"INSERT","hint":"esc normal|enter send"},
 {"default":{},"focused":{"vim":"NORMAL","hint":"i insert|dw delete word|: command"},
  "error":{"vim":"NORMAL","hint":"i insert|dw delete word|: command","error":":wq is not a command here. esc, then enter to send; ctrl+c to quit."},
  "disabled":{"hint":"vim keys are off in secret fields|enter save"}})

# ── L2·7 actions
AC=[{"key":"c","label":"copy"},{"key":"r","label":"retry"},{"key":"e","label":"edit & resend"},{"key":"f","label":"fork"}]
acd=copy.deepcopy(AC);acd[3]["disabled"]=True
w('actions',{"message":"withRetry() makes 5 attempts with full jitter.","actions":AC},
 {"default":{},"focused":{"focused":"e"},"loading":{"busy":"copying 42 lines…"},
  "error":{"error":"Retry needs gpt-5-codex, which is no longer available. /model, then r."},
  "disabled":{"actions":acd,"note":"fork needs a checkpoint; this turn made none"}})

# ── L2·8 rewind
RT=[{"n":"4","prompt":"run webhook tests","at":"now"},{"n":"3","prompt":"add withRetry()","at":"4m","files":[{"path":"src/webhooks/retry.ts","stat":"+24"},{"path":"src/webhooks/stripe.ts","stat":"+3 −1"}]},{"n":"2","prompt":"read the handler","at":"6m"},{"n":"1","prompt":"PAY-412: stripe webhooks…","at":"7m"}]
rtd=copy.deepcopy(RT);rtd[2]["checkpoint"]=False
w('rewind',{"turns":RT,"selected":1},
 {"default":{"hint":"enter code+chat|c chat only|esc"},"focused":{"selected":0,"hint":"enter code+chat|c chat only|esc"},
  "loading":{"busy":"restoring 2 files…"},"empty":{"turns":[]},
  "error":{"error":"retry.ts changed outside Orrery since turn 3. c restores chat only, or f forces."},"disabled":{"turns":rtd}})

# ── L2·9 mode
F=lambda **k:{"hints":"shift+tab mode","tokens":"41.2k","cost":"$0.46","model":"claude-opus-4.1",**k}
w('mode',{"mode":"default","footer":F(mode="default")},
 {"default":{},"focused":{"mode":"accept","footer":F(mode="accept")},"plan":{"mode":"plan","footer":F(mode="plan")},"bypass":{"mode":"bypass","footer":F(mode="bypass")},
  "all modes":{"state":"all"},
  "error":{"mode":"bypass","state":"error","note":"Bypass is off for this org (policy.toml). Use accept edits, or ask an admin.","footer":F(mode="bypass")},
  "disabled":{"mode":"accept","state":"locked","note":"mode is locked while the consent bar is open","footer":F(mode="accept",hints="mode locked|y|n")}})

# ── L2·10 plan
ST=['Read PAY-412 and src/webhooks/stripe.ts','Add withRetry() in src/webhooks/retry.ts','Wrap dispatchEvent; keep 500 on exhaustion','Run the webhook tests']
w('plan',{"steps":ST,"selected":0},
 {"default":{},"focused":{"selected":1},"loading":{"state":"approving"},"empty":{"steps":[]},
  "error":{"state":"stale","note":"stripe.ts changed since this plan was made. r replans; a approves anyway."},"disabled":{"state":"rejected"}})

# ── L2·11 todos
TK=['Read PAY-412 and the handler','Add withRetry() with jitter','Wrap dispatchEvent','Run webhook tests','Summarise changes']
S={'d':'done','a':'active','p':'pending','e':'failed','s':'skipped'}
def tasks(s,note='failed'):
    o=[]
    for t,c in zip(TK,s):
        i={"text":t,"state":S[c]}
        if c=='e': i["note"]=note
        o.append(i)
    return o
w('todos',{"items":tasks('ddapp'),"open":True},
 {"default":{},"focused":{"focused":True},"collapsed":{"open":False},"loading":{"working":"12s"},"empty":{"items":[]},
  "error":{"items":tasks('ddepp')},"disabled":{"open":False,"items":tasks('ddddd')}})

# ── L2·12 edit approval
H=[{"header":"@@ 59 dispatch","lines":[["-","await dispatchEvent(event);"],["+","await withRetry(() => dispatchEvent(event));"]]},{"header":"@@ 60 comment","lines":[["+","// rethrows on exhaustion"]]}]
Hf=copy.deepcopy(H);Hf[0]["decision"]="accept"
w('editapprove',{"path":"src/webhooks/stripe.ts","stat":"+3 −1","hunks":H,"focus":0},
 {"default":{},"focused":{"focus":1,"hunks":Hf},"loading":{"state":"applying","note":"applying 1 of 2 hunks…"},"empty":{"state":"empty"},
  "error":{"state":"error","note":"Hunk 2 no longer applies: the file changed on disk. r asks the agent to redo it."},"disabled":{"state":"readonly"}})

# ── L2·13 tool card
w('toolcard',{"name":"Bash","args":"npm test -- webhooks","state":"ok","dur":"2.4s","output":[["Tests 20 passed (20)","i"]],"more":"+34 lines · ctrl+o"},
 {"default":{},"focused":{"selected":True},
  "loading":{"state":"run","dur":"1.2s","output":[["✓ webhooks/signature.test.ts (6)","d2"],["webhooks/stripe.test.ts","d2"]],"more":None},
  "empty":{"output":["(no output)"],"more":None},
  "error":{"state":"err","output":[["Tests 1 failed | 19 passed","er"],["× gives up after 5 attempts","er"]],"more":"+31 lines · ctrl+o"},
  "disabled":{"state":"deny","args":"rm -rf dist/","dur":None,"output":["denied by you · the agent was told"],"more":None}})

# ── L2·15 background
P=[{"cmd":"npm run dev","port":":3000","uptime":"14m","last":"ready on :3000","state":"running"},{"cmd":"tsc --watch","port":"","uptime":"14m","last":"0 errors","state":"running"}]
pe=copy.deepcopy(P);pe[0]["last"]="exit 1 · EADDRINUSE";pe[0]["state"]="exited"
pdis=copy.deepcopy(P);pdis[1]={"cmd":"tsc --watch","port":"","uptime":"—","last":"killed","state":"killed"}
w('bg',{"items":P},{"default":{},"focused":{"selected":0},"loading":{"busy":"stopping tsc --watch…"},"empty":{"items":[]},"error":{"items":pe},"disabled":{"items":pdis}})

# ── L2·16 steer
st='use the existing sleep() helper'
run=T('Update','src/webhooks/retry.ts',st='run',dur='0.8s')
w('steer',{"blocks":[T('Update','src/webhooks/retry.ts',dur='0.8s'),{"b":"steer","text":st},T('Update','src/webhooks/retry.ts',st='run',dur='0.3s')]},
 {"default":{},
  "focused":{"blocks":[],"input":{"focus":True,"label":"steer","text":st,"hint":"ctrl+enter steer now|enter queue instead|esc cancel"}},
  "loading":{"blocks":[run,{"b":"steer","text":st,"pending":True},{"b":"note","text":"delivers when Update finishes"}]},
  "error":{"blocks":[run,{"b":"queued","text":st},{"b":"alert","kind":"warn","text":"This model cannot take input mid-turn, so it was queued instead."}]},
  "disabled":{"blocks":[],"input":{"focus":True,"hint":"enter send|ctrl+enter same as enter (no turn)","placeholder":"No turn running · ctrl+enter sends normally"}}})

# ── L2·17 ctx meter
FC=lambda **k:{"mode":"accept","hints":"esc stop","tokens":"124k","cost":"$1.82","model":"claude-opus-4.1",**k}
w('ctxmeter',{"footer":FC(ctx=62)},
 {"default":{},"warn 82%":{"footer":FC(ctx=82)},
  "near limit":{"footer":FC(ctx=92),"notice":{"kind":"warn","text":"Context 92%. Auto-compact runs at 95%; /compact now keeps you in control."}},
  "loading":{"footer":FC(ctx=95),"notice":{"kind":"busy","text":"compacting 14 turns…"}},
  "empty":{"footer":FC(model="qwen3-coder:30b")},
  "error":{"footer":FC(ctx=96),"notice":{"kind":"error","text":"Compaction failed: summary exceeded the model limit. /new starts fresh; /compact 8 keeps only the last 8 turns."}}})

# ── L2·18 context
CAT=[{"label":"system","letter":"S","class":"ch","k":3.1},{"label":"tools","letter":"T","class":"lv","k":12.4},{"label":"memory","letter":"M","class":"at","k":4.2},{"label":"messages","letter":"H","class":"ac","k":104.3},{"label":"free","letter":"·","class":"dd","k":76}]
w('context',{"title":"claude-opus-4.1 · 62% used","parts":CAT,"total":"124.0k / 200k"},
 {"default":{},"loading":{"state":"loading"},"empty":{"filled":8},
  "error":{"state":"error","error":"Token count unavailable for this provider. Figures are estimates from characters; /model to switch."}})

# ── L2·19 cost
turns=[["3 add withRetry()","opus-4.1","18.2k","$0.21"],["4 run tests","opus-4.1","9.6k","$0.11"],["5 summarise","haiku-4.5","4.1k","$0.01"]]
tur_e=copy.deepcopy(turns);tur_e[2][3]=["—","d"]
w('cost',{"turns":turns,"models":[["opus-4.1","","27.8k","$0.32"],["haiku-4.5","","4.1k","$0.01"]],"session":"1h 12m · 31.9k tok","total":"$0.33"},
 {"default":{},"focused":{"selected":0},"loading":{"state":"loading"},"empty":{"state":"empty"},
  "error":{"turns":tur_e,"models":[["opus-4.1","","27.8k","$0.32"],["haiku-4.5","","4.1k","—"]],"total":"≥ $0.33","warn":"No price for haiku-4.5 on OpenRouter; its cost is excluded. /providers refresh to retry."}})

# ── L2·20 models
def mg(dis=False, loading=False):
    oa=[{"id":"gpt-5-codex","caps":"T R","ctx":"400k","price":"1.25/10",**({"blocked":"org blocked"} if dis else {})},{"id":"gpt-5-mini","caps":"TVR","ctx":"400k","price":"0.25/2"}]
    return [{"provider":"anthropic","status":"Claude Max","models":[{"id":"claude-opus-4.1","caps":"TVR","ctx":"200k","price":"sub"},{"id":"claude-sonnet-4.5","caps":"TVR","ctx":"200k","price":"sub"}]},
            {"provider":"openai","status":"api key","models":oa,**({"loading":"loading openai models…"} if loading else {})},
            {"provider":"google","status":"not signed in · /providers","attention":True}]
w('models',{"groups":mg(),"selected":1,"effort":1},
 {"default":{},"focused":{"selected":0,"effort":2},"loading":{"groups":mg(loading=True)},"empty":{"groups":[]},
  "error":{"error":"openai /models returned 401. Your key was revoked; /providers openai to re-enter it."},"disabled":{"groups":mg(dis=True),"selected":0}})

# ── L2·21 compaction
w('compact',{"stats":"14 turns · 118k → 2.1k tok","summary":"User is fixing PAY-412 on fix/stripe-retry. withRetry() added in src/webhooks/retry.ts; tests pass; not pushed."},
 {"default":{},"focused":{"selected":True},"expanded":{"open":True},"loading":{"state":"running","busy":"summarizing 14 turns…"},
  "error":{"state":"failed","note":"History is unchanged. /compact 8 keeps the last 8 turns verbatim; /new starts fresh."}})

# ── L2·22 resume
SS=[{"title":"add retries to stripe webhook","branch":"fix/stripe-retry","at":"2h","cost":"$0.46","turns":"14"},{"title":"migrate billing to v2 API","branch":"main","at":"1d","cost":"$3.10","turns":"42"},{"title":"why is CI slow","branch":"ci/cache","at":"3d","cost":"$0.08","turns":"3"}]
ssd=copy.deepcopy(SS);ssd[1]["locked"]="other machine"
PV=[[['last turn','d']],[['✓ done · 1m 52s','ok']],[['PAY-412 is fixed on','i']],[['fix/stripe-retry. Nothing','i']],[['pushed yet.','i']]]
w('resume',{"items":SS,"selected":0,"preview":PV,"last":"last: tests pass, not pushed"},
 {"default":{},"focused":{"selected":1},"loading":{"loading":"loading older sessions…"},"empty":{"items":[]},
  "error":{"error":"sessions/ is on a read-only volume. Move ORRERY_HOME or fix permissions, then r."},"disabled":{"items":ssd}})

# ── L2·23 session tree
N=[{"lane":"","n":"1","prompt":"read the handler"},{"lane":"","n":"2","prompt":"add withRetry()"},{"lane":"├─","n":"3","prompt":"run tests","branch":"main"},{"lane":"│ ","n":"4","prompt":"fix off-by-one","branch":"main","current":True},{"lane":"└─","n":"3′","prompt":"try p-retry library","branch":"fork · 2h"}]
w('tree2',{"turns":N,"selected":3},
 {"default":{},"focused":{"selected":4},"loading":{"selected":4,"busy":"switching to fork 3′…"},"empty":{"turns":[]},
  "error":{"selected":4,"error":"Fork 3′ checkpoint is missing (pruned after 30 days). Chat restores; code does not."}})

# ── L2·24 oauth
w('oauth',{"title":"Sign in to OpenAI","step":"1/2","url":"https://auth.openai.com/device","code":"K7F2-QX9A","note":"waiting for approval · expires 14:32"},
 {"default":{},"loading":{},"approved":{"state":"approved","note":"Signed in as maya@northwind.dev"},
  "error":{"state":"error","note":"OpenAI returned access_denied. Approve on the device page, or esc and pick API key."},
  "disabled":{"state":"expired","note":"Code expired · r gets a new one"},
  "command":{"title":"Sign in through Claude Code","short_title":"Claude Code","step":"experimental","command":"claude auth login","lead":["Orrery uses your own Claude Code login. It never sees or stores it."],"note":"waiting for Claude Code · not logged in yet","short_note":"not logged in yet"},
  "command-approved":{"title":"Use Claude Code with Orrery","short_title":"Claude Code","step":"experimental","command":"claude auth login","state":"approved","note":"Logged in to Claude Code with a Claude subscription","lead":["Orrery runs the agent, its tools and your approvals.","Claude Code only makes the model calls, on your plan's limits."],"warn":"Not made or supported by Anthropic. A Claude Code update can break it, and Anthropic can change how this use is billed.","foot":"If a response draws on usage credits, Orrery stops and tells you."},
  "command-missing":{"title":"Sign in through Claude Code","short_title":"Claude Code","step":"experimental","command":"claude auth login","state":"error","note":"Claude Code is not on this machine's search path.","lead":["Install it from https://code.claude.com/docs, log in, then check again."]}})

# ── L2·25 mcp
SV=[{"name":"github","transport":"stdio","state":"ok","detail":"26 tools"},{"name":"linear","transport":"http","state":"auth","detail":"sign in"},{"name":"postgres","transport":"stdio","state":"failed","detail":"ECONNREFUSED :5432"},{"name":"sentry","transport":"http","state":"off","detail":"disabled"}]
svl=copy.deepcopy(SV);svl[2]={"name":"postgres","transport":"stdio","state":"connecting","detail":"connecting…"}
w('mcp',{"servers":SV,"selected":0},
 {"default":{},"focused":{"tools":["create_pull_request","get_issue","list_commits","+23 more"]},"loading":{"servers":svl},"empty":{"servers":[]},
  "error":{"selected":2,"note":"postgres: start the database (docker compose up db), then r."},"disabled":{"selected":3}})

# ── L2·26 skills
SK=[{"name":"payments-conventions","version":"1.2.0","state":"on"},{"name":"deploy-check","version":"0.4.1","state":"update","latest":"0.5.0"},{"name":"db-migrations","version":"2.0.0","state":"on"},{"name":"pdf","version":"1.0.0","state":"on"}]
skl=copy.deepcopy(SK);skl[2]["state"]="installing";skl[2]["progress"]=60
skd=copy.deepcopy(SK);skd[3]["state"]="off"
w('skills',{"items":SK,"selected":0},
 {"default":{},"focused":{"selected":1},"loading":{"items":skl,"selected":2},"empty":{"items":[]},
  "error":{"selected":1,"error":"deploy-check 0.5.0 needs orrery ≥ 0.10. /update first, then u."},"disabled":{"items":skd,"selected":3}})

# ── L2·27 trust
w('trust',{"path":"~/northwind/payments","hooks":["pre-edit.sh","post-turn.sh"],"mcp":["github","linear","postgres"],"selected":0},
 {"default":{},"focused":{"selected":1},"error":{"selected":1,"error":".orrery/hooks/pre-edit.sh is world-writable. Run chmod 700 on it before trusting."}})

# ── L2·28 first run
w('firstrun',{"suggestions":["Explain how webhooks are handled in src/webhooks","Finish PAY-412 on fix/stripe-retry","Why does test/retry.test.ts fail?"],"tips":["/ commands · @ files · ! shell · ? keys","shift+tab changes how much Orrery asks first"]},
 {"default":{},"focused":{"selected":1},"loading":{"state":"scanning"},"empty":{"state":"empty"},
  "error":{"warn":"No provider yet. /providers to sign in before your first prompt."},
  "hint":{"warn":"No provider yet. /providers to sign in before your first prompt.","hint":[["Already use Claude Code? ","d"],["orrery install claude-code",""],[" (experimental)","d"]]}})

# ── L2·29 theme
TH=[{"id":"graphite","label":"dark · default"},{"id":"paper","label":"light"},{"id":"ansi-16","label":"your terminal palette"},{"id":"mono","label":"no colour · words for marks"}]
w('theme',{"themes":TH,"selected":0},
 {"default":{},"focused":{"selected":1},"ansi-16":{"selected":2},"mono":{"selected":3},
  "error":{"error":"Theme file ~/.orrery/themes/nord.toml: --sem-add is not a colour. Fix it, or pick another."}})

# ── L2·30 toast
TO={"success":"copied 42 lines","info":"model switched to claude-opus-4.1","warning":"clipboard unavailable over SSH · shift+drag to select"}
tt=lambda k:{"kind":k,"text":TO[k]}
w('toast',{"toasts":[tt("success")]},{"default":{},"info":{"toasts":[tt("info")]},"warning":{"toasts":[tt("warning")]},"stacked":{"toasts":[tt("info"),tt("success")]}})

# ── L2·31 retry
w('retry',{"text":"network unreachable · retry 2/5 in","countdown":"8s","left":4},
 {"default":{},"rate limit":{"word":"rate limit","text":"anthropic rate limit · retry 2/5 in","countdown":"12s","left":6},
  "loading":{"state":"retrying","text":"retrying anthropic · attempt 3/5"},
  "error":{"state":"gave-up","text":"Gave up after 5 attempts (network unreachable). Check your connection; r tries again, /model switches provider."}})

# ── L2·32 update
w('update',{"latest":"0.10.0","current":"0.9.2"},
 {"default":{},"focused":{"selected":True},"loading":{"state":"installing","progress":40},"done":{"state":"done"},
  "error":{"state":"failed","error":"Update failed: /usr/local/bin is not writable. Run brew upgrade orrery, or /update --user."},"disabled":{"state":"managed"}})

# ── L2·33 git
w('git',{"branch":"fix/stripe-retry","dirty":3,"ahead":2,"behind":0},
 {"default":{},"loading":{"state":"loading"},"empty":{"state":"none"},"error":{"state":"error","error":"index.lock exists · rm .git/index.lock"},"detached":{"state":"detached","branch":"a1b2c3d"}})

# ── L2·34 statusline
SL=lambda cmd:[{"kind":"mode","text":"⏵⏵","mono":"[accept-edits]"},{"kind":"git","text":"⎇ fix/stripe-retry *3"},{"kind":"ctx","text":"ctx 62%"},{"kind":"cmd","label":"on-call",**cmd},{"kind":"model","text":"opus-4.1"}]
w('statusline',{"config":'["mode","git","ctx","cmd:./on-call.sh","model"]',"slots":SL({"text":"@sam"})},
 {"default":{},"focused":{"editing":2},"loading":{"slots":SL({"state":"loading"})},
  "empty":{"config":"statusline = []","footer":{"mode":"accept","hints":"","tokens":"41.2k","cost":"$0.46","model":"claude-opus-4.1"}},
  "error":{"slots":SL({"state":"error","text":"on-call.sh exit 127"})}})

# ── L2·35 exit
w('exit',{"harness":"payments-agent","rows":[["duration","1h 12m"],["cost","$3.18 · 412k tokens"],["files","3 changed (+31 −4)"]],"resume":"orrery --resume 7f3a2c"},
 {"default":{},"empty":{"harness":None},"error":{"error":"Session not saved: ~/.orrery is full. Free space; the transcript is printed above."}})

# ── L2·36 notify
w('notify',{"title":"✓ orrery — done · payments","body":"Turn done · PAY-412 fixed · 1m 52s"},
 {"default":{},"waiting":{"title":"▲ orrery — needs you · payments","body":"Allow Bash: npm test -- webhooks"},
  "focused":{"focused":True},"error":{"title":"✗ orrery — error · payments","body":"anthropic 529 overloaded"},
  "disabled":{"title":"orrery — payments","off":True}})
