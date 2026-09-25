import json
def base(el): return json.load(open(el+'.json',encoding='utf8'))["base"]
def E(el, **over): return {"el":el,"props":{**base(el),**over}}
def BL(*bs): return {"el":"blocks","props":{"blocks":list(bs)}}
U=lambda t:{"b":"user","text":t}
B={"b":"blank"}
P=lambda t,**k:{"b":"prose","text":t,**k}
T=lambda n,a,**k:{"b":"tool","name":n,"args":a,**k}
R=lambda t,**k:{"b":"res","text":t,**k}
O=lambda k,d:{"b":"outcome","k":k,"detail":d}
FT=base('fold')["text"]
PR='PAY-412: stripe webhooks drop events when our handler 5xxs. Add retries with backoff and jitter, cap at 5.'
turnA=[U(PR),B,{"b":"fold","state":"done","seconds":4},P("I'll read the issue and the handler, then wrap dispatch in a retry."),B,T('linear.get_issue','PAY-412',dur='0.6s'),R('"Stripe webhooks drop events on handler 5xx" · In Progress'),B,T('Read','src/webhooks/stripe.ts',dur='0.2s'),R('Read 142 lines'),B]
turnB=[T('Write','src/webhooks/retry.ts',dur='0.5s'),R('Wrote 24 lines'),B,T('Update','src/webhooks/stripe.ts',dur='0.4s'),R('Updated with +3 −1'),B]
def foot(**k):
    f={"mode":"accept","hints":"? keys|/ commands|shift+tab mode","tokens":"41.2k","cost":"$0.46","model":"claude-opus-4.1","ctx":38}
    f.update(k); return f
def pin(**k): return E('status',**k)
def inp(**k): return E('input',**k)
RUN=dict(placeholder='Turn running · enter queues, ctrl+enter steers',hint='enter queue|ctrl+enter steer|esc stop')
S={
 "first":{"thread":[E('banner'),BL(B),E('firstrun')],"input":[inp(placeholder='Ask anything · / commands · @ files')],"footer":foot(mode='default',tokens=None,ctx=None)},
 "idle":{"thread":[E('banner'),BL(B,*turnA,*turnB,P('PAY-412 is fixed on fix/stripe-retry. withRetry() makes 5 attempts with full jitter; the handler still returns 500 if all fail. 20/20 webhook tests pass. Nothing is pushed.'),B,O('done','1m 52s · 9 tools · 41.2k tok · $0.46'),B),
   pin(state='idle',title='Ready',elapsed='just now',detail='type a prompt · / commands',tokens='')],"input":[inp()],"footer":foot()},
 "stream":{"thread":[E('banner'),BL(B,U(PR),B),E('fold',state='streaming',seconds=4,open=True,rows=3),BL(B),pin(state='thinking',title='Thinking',elapsed='4s',detail='planning the retry wrapper')],
   "input":[inp(**RUN)],"footer":foot(hints='esc stop|ctrl+c interrupt|ctrl+o thinking',tokens='8.1k',cost='$0.09')},
 "tool":{"thread":[BL(*turnA,*turnB,T('Bash','npm test -- webhooks',st='run',dur='2.1s'),R('✓ webhooks/signature.test.ts (6)',c='d2'),R('✓ webhooks/stripe.test.ts (9)',c='d2',first=False),
     {"b":"raw","runs":[["    ",""],["webhooks/retry.test.ts","d2"],[" ","cur"]]},B),
   pin(state='executing',title='Running npm test',elapsed='2s',detail='Bash · webhook suite · 2/3 files'),BL({"b":"queued","text":"then open a draft PR"})],
   "dock":[E('todos',items=[{"text":t,"state":s} for t,s in zip(['Read PAY-412 and the handler','Add withRetry() with jitter','Wrap dispatchEvent','Run webhook tests','Summarise changes'],['done','done','done','active','pending'])],open=True)],
   "input":[inp(**RUN)],"footer":foot(hints='esc stop|ctrl+b background|ctrl+t todos',tokens='22.4k',cost='$0.25',ctx=44)},
 "consent":{"thread":[BL(*turnA,*turnB,T('Bash','npm test -- webhooks',st='wait'),B),pin(state='waiting',title='Waiting for you',elapsed='8s',detail='answer the consent bar below',tokens='')],
   "consent":[E('consent')],"input":[inp(disabled=True,placeholder='answer the consent bar above to continue')],"footer":foot(hints='y allow|a always|n deny|esc deny & stop',tokens='22.4k',cost='$0.25',ctx=44)},
 "dock":{"thread":[E('banner',model=None),BL(B,U('/providers gemini'),B,{"b":"done","text":"Set up Gemini · step 1 · sign-in method: API key"})],
   "dock":[{"el":"dock","props":{"title":"Set up Gemini","step":"2/3","form":{**base('form'),"focused":1}}}],
   "input":[inp(label='Gemini API key',secret=True,text='AIzaSyD8x2kPq7mN0vR4tW9cfa3f9a',hint='enter next|tab next field|esc cancel setup')],
   "footer":foot(mode='default',hints='tab next|shift+tab prev|esc cancel',tokens=None,model=None,ctx=None)},
 "scrolled":{"thread":[E('banner'),BL(B,*turnA,*turnB,T('Bash','npm test -- webhooks',dur='2.4s'),R('Tests 20 passed (20)',c='i'),B,P('Tests pass. Summarising.'),B),pin(state='thinking',title='Summarising',elapsed='2s',detail='writing the reply')],
   "scroll":[9,3],"input":[inp(focus=False,hint='end jump to new|esc back to input|pgup/pgdn scroll')],"footer":foot(hints='pgup/pgdn scroll|end follow|esc input',tokens='31.0k',cost='$0.36',ctx=52)},
 "error":{"thread":[BL(*turnA,*turnB,T('Bash','npm test -- webhooks',st='err',dur='2.4s'),R('Tests 1 failed | 19 passed',c='er'),R('× gives up after 5 attempts',c='er',first=False),B,
     O('error','anthropic 529 overloaded after 5 retries · 3m 10s'),{"b":"note","text":"Your changes are kept. r retries this turn; /model switches provider."},B),
   pin(state='error',title='Error',elapsed='3m 10s',detail='anthropic 529 overloaded · r retry · /model switch',tokens='')],
   "dock":[E('retry',state='gave-up',text='Gave up after 5 attempts (network unreachable). Check your connection; r tries again, /model switches provider.')],
   "input":[inp()],"footer":foot(hints='r retry|/model switch|? keys',model_error=True,tokens='22.4k',cost='$0.25',ctx=44)},
 "agents":{"thread":[BL(U('audit every webhook handler for the same bug, fix and test each'),B,P("Three handlers share the pattern. I'll split the work across agents."),B,
     T('Task','explore · find dispatch call sites',st='run',dur='12s'),T('Task','tests · run webhook suites',st='run',dur='8s'),T('Task','docs · update retry notes',dur='31s'),R('2 files changed'),B),
   pin(state='executing',title='Waiting on 2 agents',elapsed='31s',detail='explore · tests running · enter on a row opens it')],
   "dock":[E('agents')],"input":[inp(placeholder='Turn running · enter queues, ctrl+enter steers',hint='enter queue|ctrl+a agents|esc stop all')],
   "footer":foot(hints='ctrl+a agents|esc stop all|ctrl+o thinking',tokens='64.0k',cost='$0.71',ctx=31)},
}
json.dump(S,open('screens.json','w',encoding='utf8'),ensure_ascii=False,indent=1)
