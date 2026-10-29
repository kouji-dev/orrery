import json
def w(name, base, states):
    open(name+'.json','w',encoding='utf8').write(json.dumps({"base":base,"states":states},ensure_ascii=False,indent=1)+'\n')
U=lambda t:{"b":"user","text":t}
B={"b":"blank"}
P=lambda t,**k:{"b":"prose","text":t,**k}
T=lambda n,a,**k:{"b":"tool","name":n,"args":a,**k}
R=lambda t,**k:{"b":"res","text":t,**k}
O=lambda k,d:{"b":"outcome","k":k,"detail":d}
N=lambda t,**k:{"b":"note","text":t,**k}
w('banner',{"harness":"payments-agent","version":"0.9.2","path":"~/northwind/payments","branch":"fix/stripe-retry","trusted":True,"model":"claude-opus-4.1","provider":"anthropic","state":"idle"},
 {"default":{},"loading":{"state":"loading"},"empty":{"model":None},"error":{"state":"error","error":'harness.toml:12 unknown key "toolz". Fix it, then /reload'},"pixel fallback":{},"disabled":{"trusted":False}})
sample=[U('add retries to the stripe webhook handler'),B,P("I'll read the handler first, then wrap dispatch in a retry with backoff."),B,T('Read','src/webhooks/stripe.ts',dur='0.2s'),R('Read 142 lines'),B,T('Update','src/webhooks/stripe.ts',dur='0.4s'),R('Updated with +3 −1'),B,P('The handler now retries 5 times with full jitter before returning 500.'),B,O('done','1m 52s · 9 tools · $0.46')]
w('thread',{"blocks":sample},{"default":{"mode":"follow"},"focused":{"mode":"scrolled","top":2,"track":[3,5],"new_count":3},"loading":{"mode":"loading"},"empty":{"mode":"empty"},"error":{"mode":"error","error":"Couldn't restore 14 earlier turns: session.jsonl ends mid-write. New messages still work; /resume picks another session."},"disabled":{"mode":"dim"}})
u=U('add retries to the stripe webhook handler, cap at 5')
w('message',{"blocks":[u,B,P('Fixed. withRetry() makes 5 attempts with full jitter; the handler still returns 500 if every attempt fails.'),B,O('done','1m 52s · 9 tools · $0.46')]},
 {"default":{},"focused":{"selected":True},
  "loading":{"blocks":[u,B,P('The handler calls dispatchEvent once and returns 500 on any throw, so a transient failure waits for',caret=True)]},
  "empty":{"blocks":[u,B,{"b":"empty"},N('The model returned no text. r retries; /model switches model.')]},
  "error":{"blocks":[u,B,O('error','anthropic 529 overloaded · 4s'),N('r retry now · /model switch model · ctrl+o details')]},
  "disabled":{"rewound":True},
  "interrupted":{"blocks":[u,B,P("I'll read the handler first, then"),B,O('interrupted','12s · ↑ edits your prompt')]}})
w('status',{"state":"thinking","title":"Thinking","elapsed":"3s","detail":"planning the retry wrapper","tokens":"↑ 1.2k  ↓ 340"},
 {"default":{"state":"idle","title":"Ready","elapsed":"1m 52s ago","detail":"type a prompt · / commands","tokens":""},
  "loading":{"state":"loading","title":"Loading","elapsed":"1s","detail":"connecting to anthropic","tokens":""},
  "thinking":{},
  "executing":{"state":"executing","title":"Running npm test","elapsed":"8s","detail":"Bash · webhook suite · 14/20 files"},
  "waiting":{"state":"waiting","title":"Waiting for you","elapsed":"8s","detail":"answer the consent bar below","tokens":""},
  "done":{"state":"done","title":"Done","elapsed":"1m 52s","detail":"9 tools · 41.2k tokens · $0.46","tokens":""},
  "error":{"state":"error","title":"Error","elapsed":"4s","detail":"anthropic 529 overloaded · r retry · /model switch","tokens":""},
  "spinner":{"spinner":True},
  "pixel":{},
  "disabled":{"state":"idle","title":"Stopped","elapsed":"12s","detail":"interrupted with esc · ↑ edits your prompt","tokens":""}})
w('fold',{"state":"done","seconds":6,"open":False,"text":"Handler returns 500 on any throw. Stripe retries hourly, so a blip loses minutes. Retry locally: 5 attempts, base 200 ms, full jitter; keep 500 as the last resort."},
 {"default":{},"focused":{"selected":True},"loading":{"state":"streaming","seconds":4},"expanded":{"state":"streaming","seconds":4,"open":True,"rows":3},
  "done open":{"open":True,"rows":4},"empty":{"state":"hidden"},"error":{"state":"cut","seconds":3,"open":True,"rows":4},"disabled":{"state":"redacted"}})
w('dock',{"title":"Set up Gemini","step":"2/3","state":"asking","prompt":"Which models should Orrery use?","selected":0,
  "items":[{"label":"gemini-2.5-pro","detail":"1M ctx · $1.25 / $10"},{"label":"gemini-2.5-flash","detail":"1M ctx · $0.30 / $2.50"},{"label":"gemini-2.0-flash","detail":"1M ctx · $0.10 / $0.40"}]},
 {"default":{},"focused":{"selected":1},"loading":{"state":"busy","prompt":"Checking the key with Google…","busy":"GET /v1beta/models"},
  "empty":{"state":"empty","prompt":"No models are available for this key.","note":"Enable the Generative Language API in your Google Cloud project, then press r to check again."},
  "error":{"state":"error","step":"1/3","prompt":"Paste your Gemini API key","error":"Google rejected the key (401). Copy a new one from aistudio.google.com/apikey and paste it below."},
  "disabled":{"state":"locked","step":"3/3","prompt":"Pick a default model","note":"finish step 2 (API key) first"},
  "answered":{"state":"answered","summary":"key saved · 2 models"}})
w('consent',{"tool":"Bash","command":"npm test -- webhooks","detail":"runs the webhook suite · ~/northwind/payments","state":"asking","selected":0,
  "choices":[{"key":"y","label":"allow once"},{"key":"a","label":'always "npm test"'},{"key":"n","label":"deny"},{"key":"e","label":"explain"}]},
 {"default":{},"focused":{"selected":1},"loading":{"state":"busy"},"error":{"state":"blocked","command":"rm -rf dist/ node_modules/","detail":'blocked by .orrery/policy.toml:4 (deny "rm -rf")'},
  "disabled":{"state":"no-allow","selected":2},"queued":{"queued":2}})
w('input',{"focus":True,"placeholder":"Ask anything · / commands · @ files · ! shell","hint":"enter send|shift+enter newline|↑ history"},
 {"default":{"focus":False},"focused":{"text":"add retries to the stripe webhook"},
  "loading":{"placeholder":"Turn running · enter queues, ctrl+enter steers","hint":"enter queue|ctrl+enter steer|esc stop"},"empty":{},
  "error":{"text":"[pasted 2.1 MB]","error":"Paste is 2.1 MB, over the 1 MB limit. Save it to a file and @mention it."},
  "disabled":{"disabled":True,"placeholder":"answer the consent bar above to continue"},
  "secret":{"label":"Gemini API key","secret":True,"text":"AIzaSyD8x2kPq7mN0vR4tW9cfa3f9a","hint":"enter save|ctrl+v paste|esc cancel"},
  "answer":{"label":"Project ID","text":"northwind-prod","hint":"enter answer|esc skip"},
  "multi-line":{"lines":["refactor withRetry so that:","- the base delay is configurable","- it logs each attempt"]},
  "paste":{"chip":"[pasted 214 lines]","text":"why does this fail?","hint":"enter send|backspace drop paste"}})
CM=[['/help','','keys and commands'],['/model','[name]','switch model'],['/new','','start a fresh session'],['/providers','[name]','sign in to a provider'],['/mcp','[server]','manage MCP servers'],['/skills','','list and toggle skills'],['/turns','','list turns · rewind'],['/quit','','exit Orrery']]
items=[{"name":a,"usage":b,"desc":c} for a,b,c in CM]
dis=[dict(i,**({"disabled":True,"when":"after this turn","when_short":"after turn"} if i["name"] in ('/new','/model') else {})) for i in items]
w('slash',{"query":"/","selected":0,"items":items},
 {"default":{},"focused":{"query":"/m"},"loading":{"query":"/sk","state":"loading","loading":"loading extension commands…"},"empty":{"query":"/foo"},
  "error":{"state":"error","error":"2 extension commands failed to load (linear). /skills shows why."},"disabled":{"items":dis},"shell":{"query":"!","state":"shell","shell":"npm test"}})
a,b='also update CHANGELOG.md','then open a draft PR'
w('queue',{"items":[{"text":a},{"text":b}]},
 {"default":{},"focused":{"selected":1},"loading":{"items":[{"text":a,"state":"sending"},{"text":b}]},
  "error":{"items":[{"text":a,"state":"dropped"}],"note":"The turn ended with an error. ↑ puts it back in the input."},
  "disabled":{"items":[{"text":a,"state":"held"},{"text":b,"state":"held"}],"note":"sends after you answer the consent bar"}})
w('footer',{"mode":"accept","hints":"? keys|/ commands|shift+tab mode","tokens":"41.2k","cost":"$0.46","model":"claude-opus-4.1"},
 {"default":{},"loading":{"hints":"esc stop|ctrl+c interrupt|ctrl+o thinking"},"empty":{"tokens":None,"model":None,"mode":"default","hints":"/providers sign in|? keys"},
  "error":{"model_error":True,"hints":"r retry|/model switch"},"disabled":{"hints":"esc close palette|↑↓ move"},"ctrl+c armed":{"armed":True}})
