import json, copy
def w(name, base, states):
    open(name+'.json','w',encoding='utf8').write(json.dumps({"base":base,"states":states},ensure_ascii=False,indent=1)+'\n')
T=lambda n,a,**k:{"b":"tool","name":n,"args":a,**k}
R=lambda t,**k:{"b":"res","text":t,**k}

w('text',{"items":[{"value":"Plain body text","style":"normal"},{"value":"Secondary detail · 2 files","style":"dim"},{"value":"20 tests passed","style":"success"},{"value":"Context at 82%; compaction at 95%","style":"warning"},{"value":"Push rejected: run git pull first","style":"error"},{"value":"fix/stripe-retry","style":"accent"}]},
 {"default":{},"loading":{"items":[{"value":"Reading 3 files in src/webhooks"}],"caret":True},
  "error":{"items":[{"value":"Could not write src/webhooks/retry.ts: file is read-only. Run chmod u+w on it, then r to retry.","style":"error"}]},
  "disabled":{"items":[{"value":"Skipped: sentry server is disabled in .orrery/mcp.toml","style":"dim"}]}})

md="# Retry policy\nWebhooks now retry **5 times** with backoff.\n- `withRetry()` in src/webhooks/retry.ts\n- full jitter, base 200 ms\n```ts\nawait withRetry(() => dispatch(e), 5)\n```\nSee [Stripe webhook retries](https://stripe.com/docs/webhooks)"
w('markdown',{"source":md},{"default":{},"focused":{"link":0},
 "loading":{"source":"# Retry policy\nWebhooks now retry **5 times** with backoff.\n- `withRetry()` in src/webhooks/retry.ts\n- full jitter, base 200 ms\n```ts\nawait withRetry(() => dispatch(e), 5)\n// rethrows on","streaming":True},
 "error":{"source":"# Files\n| file | + | - |\n| retry.ts | 24 |"},"disabled":{"dim":True}})

cols=[{"label":"file","width":24,"flex":True,"trim_left":True},{"label":"status","width":9,"priority":1},{"label":"+","width":4,"align":"right"},{"label":"−","width":4,"align":"right"}]
rows=[{"cells":["src/webhooks/retry.ts",["added","ok"],"24","0"]},{"cells":["src/webhooks/stripe.ts",["modified","ch"],"3","1"]},{"cells":["test/webhooks/retry.test.ts",["added","ok"],"41","0"]}]
drows=copy.deepcopy(rows);drows[2]["disabled"]=True
w('table',{"columns":cols,"rows":rows,"sort":[2,True]},
 {"default":{},"focused":{"selected":1,"column":2},"loading":{"rows":rows[:2],"state":"loading","note":"loading 2 of 40 rows"},
  "empty":{"rows":[],"state":"empty","note":'no rows match "vendor/" · esc clears the filter'},
  "error":{"rows":[],"sort":None,"state":"error","error":"git diff --numstat failed: not a git repository. Run git init, or open the repo root."},
  "disabled":{"rows":drows}})

def tree(x, selected=False):
    return [{"label":"src/","dir":True,"expanded":True,"children":[
        {"label":"webhooks/","dir":True,"expanded":True,"children":[{"label":"retry.ts","meta":"+24","selected":selected},{"label":"stripe.ts","meta":"+3 −1"}]},x]}]
lib={"label":"lib/","dir":True,"meta":"12"}
w('tree',{"nodes":tree(lib)},{"default":{},"focused":{"nodes":tree(lib,True)},
 "loading":{"nodes":tree({"label":"lib/","dir":True,"expanded":True,"state":"loading"})},
 "empty":{"nodes":tree({"label":"vendor/","dir":True,"expanded":True,"state":"empty"})},
 "error":{"nodes":tree({"label":"secrets/","dir":True,"expanded":True,"state":"error","error":"permission denied. Grant read access or add it to .orreryignore."})},
 "disabled":{"nodes":tree({"label":"node_modules/","dir":True,"meta":"ignored","disabled":True})}})

L=lambda n,s,t:{"n":n,"sign":s,"text":t}
hunk=lambda last:[{"header":"@@ -58,4 +58,5 @@","context":"handleStripe","lines":[L('58',' ','const event = verifySignature(req);'),L('59','-','await dispatchEvent(event);'),L('59','+','await withRetry(() => dispatchEvent(event), 5, 200);'),L('60','+',last)]}]
w('diff',{"path":"src/webhooks/stripe.ts","add":3,"del":1,"hunks":hunk('// rethrows on exhaustion; Stripe retries on 500')},
 {"default":{},"focused":{"selected":0},"loading":{"state":"streaming","hunks":hunk('// rethrows on')},"empty":{"state":"empty"},
  "error":{"state":"error","error":"Hunk 2 did not apply: stripe.ts changed on disk. r reloads the file and re-diffs."},
  "disabled":{"state":"summary","summaries":[{"path":"assets/logo.png","note":"binary · 48 KB → 51 KB"},{"path":"yarn.lock","note":"4,812 lines · enter opens in pager"}]}})

w('progress',{"label":"Indexing","done":62,"total":100},
 {"default":{},"loading":{"total":None,"note":"scanning"},"empty":{"state":"empty","done":0,"total":0,"note":"nothing to index · workspace is empty"},
  "error":{"done":41,"state":"error","error":"Stopped at 41/100: disk full. Free space, then r resumes from 41."},"disabled":{"done":41,"state":"paused","note":"paused · p resume"}})

sl=["ready on http://localhost:3000","POST /api/webhooks 200 12ms","POST /api/webhooks 500 3ms"]
w('stream',{"name":"dev-server","state":"closed","status":"exit 0 · 48 lines","lines":sl},
 {"default":{},"focused":{"state":"running","status":"running · 12s","selected":True},"loading":{"state":"running","status":"running · 12s"},
  "empty":{"state":"empty","status":"3s","lines":[]},
  "error":{"state":"error","status":"exit 1 · 4s","lines":["Error: listen EADDRINUSE :::3000"],"note":"Port 3000 is taken. Stop the other server (L2·15, k) or set PORT."},
  "disabled":{"state":"detached","status":"detached","lines":[],"note":"Output continues in ~/.orrery/logs/dev-server.log · o open"}})

TK=['Read PAY-412 and the handler','Add withRetry() with jitter','Wrap dispatchEvent','Run webhook tests','Summarise changes']
S={'d':'done','a':'active','p':'pending','e':'failed','s':'skipped'}
def tasks(s):
    o=[]
    for t,c in zip(TK,s):
        i={"text":t,"state":S[c]}
        if c=='e': i["note"]="1 failed"
        if c=='s': i["note"]="skipped"
        o.append(i)
    return o
w('task',{"items":tasks('ddapp')},{"default":{},"focused":{"selected":1},"loading":{"working":"working · 8s"},"empty":{"items":[]},"error":{"items":tasks('dddep')},"disabled":{"items":tasks('dddds')}})

w('question',{"prompt":"Push fix/stripe-retry to origin?","choices":[{"label":"Yes, push","hint":"default"},{"label":"No, keep it local"},{"label":"Open a draft PR"}],"selected":0},
 {"default":{},"focused":{"selected":2},"loading":{"countdown":'enter picks "Yes, push" in 24s'},"empty":{"prompt":"What should the PR title be?","choices":[]},
  "error":{"error":'"4" is not a choice · press 1–3'},"disabled":{"answered":{"prompt":"Push to origin?","answer":"No","note":"answered by policy (never push)"}}})

def fields(key='AIzaSyD8x2kP3f9a', err=None):
    f=[{"label":"Provider","kind":"select","value":"Google Gemini","short":"google"},
       {"label":"API key","kind":"secret","value":key,"placeholder":"paste key"},
       {"label":"Region","kind":"select","value":"us-central1","short":"us-central1"},
       {"label":"Models","kind":"multi","options":[{"label":"2.5-pro","on":True},{"label":"2.5-flash","on":True},{"label":"2.0"}]},
       {"label":"Default","kind":"confirm","options":[{"label":"yes","on":True},{"label":"no"}]}]
    if err: f[1]["error"]=err
    return f
w('form',{"fields":fields(),"focused":1},
 {"default":{"focused":None},"focused":{},"loading":{"state":"saving","focused":None,"busy":"saving to keychain…"},"empty":{"fields":fields('')},
  "error":{"fields":fields(err="Key must start with AIza. Copy it again from AI Studio.")},"disabled":{"state":"disabled","reason":"finish sign-in first"},
  "sequential":{"state":"sequential","focused":2}})

read=[T('Read','src/webhooks/stripe.ts',dur='0.2s'),R('Read 142 lines')]
w('stack',{"title":"Investigate","count":"2 calls","blocks":read+[T('Grep','"dispatchEvent" src/',dur='0.1s'),R('4 matches in 3 files')]},
 {"default":{},"focused":{"blocks":[T('Read','src/webhooks/stripe.ts',dur='0.2s',sel=True),R('Read 142 lines'),T('Grep','"dispatchEvent" src/',dur='0.1s'),R('4 matches in 3 files')]},
  "loading":{"blocks":read+[T('Grep','"dispatchEvent" src/',st='run',dur='1s')]},"empty":{"title":"Tests","count":None,"blocks":[]},
  "error":{"blocks":read+[T('Grep','"dispatchEvent" src/',st='err'),R('ripgrep not found. Install rg or set tools.grep = "grep".',c='er')]},
  "disabled":{"blocks":read+[T('Grep','"dispatchEvent" src/',st='deny'),R('denied by you')]}})

LI=[{"label":"Anthropic","detail":"Claude Pro / Max · oauth"},{"label":"OpenAI","detail":"ChatGPT Plus / Pro · oauth"},{"label":"Google","detail":"Gemini API key"},{"label":"Azure OpenAI","detail":"needs an org admin","disabled":True}]
w('list',{"items":LI,"selected":0},{"default":{},"focused":{"selected":2},"loading":{"items":LI[:2],"state":"loading","note":"detecting local models…"},
 "empty":{"state":"empty","note":"no providers installed · /providers add"},"error":{"items":LI[:2],"state":"error","error":"Could not read providers.toml line 7. Fix it, then r."},"disabled":{"state":"disabled"}})

BT=[{"label":"Open PR","primary":True,"busy":"Opening"},{"label":"Copy diff"},{"label":"Discard"}]
BD=copy.deepcopy(BT);BD[0]["disabled"]=True
w('button',{"buttons":BT},{"default":{},"focused":{"focused":0},"loading":{"pressed":0},"error":{"error":"gh is not signed in. Run gh auth login, then press o again."},
 "disabled":{"buttons":BD,"note":"Open PR needs a pushed branch · p push first"}})

sig,stripe='✓ webhooks/signature.test.ts (6)','✓ webhooks/stripe.test.ts (9)'
w('command',{"cmd":"npm test -- webhooks","state":"ok","status":"exit 0 · 2.4s","output":[sig,stripe,'✓ webhooks/retry.test.ts (5)',['Tests 20 passed (20)','i']]},
 {"default":{},"focused":{"selected":True},"loading":{"state":"running","status":"2.1s","output":[sig,stripe,'webhooks/retry.test.ts']},"empty":{"output":[]},
  "error":{"state":"error","status":"exit 1 · 2.4s","output":[sig,stripe,['✗ retry.test.ts › gives up after 5 attempts','er'],['Tests 1 failed | 19 passed','i']]},
  "disabled":{"state":"blocked","status":"blocked","note":"Network is off in this sandbox. Allow it with /sandbox net on, or run it yourself with !."}})

w('collapsible',{"title":"Full output","count":"48 lines","body":[['> vitest run webhooks','d2'],['✓ webhooks/signature.test.ts (6)','d2'],['… 45 more','d']]},
 {"default":{},"focused":{"open":True,"selected":True},"loading":{"state":"loading"},"empty":{"state":"empty"},
  "error":{"state":"error","note":"Log file was rotated. o opens ~/.orrery/logs."},"disabled":{"state":"disabled","note":"purged after 7 days"}})

w('custom',{"ns":"linear.issue","fallback":[[['PAY-412 ','b'],['Stripe webhooks drop events','i']],[['In Progress · @maya · 3 comments','d']]]},
 {"default":{},"focused":{"keys":"enter open in Linear|c copy id"},"loading":{"state":"loading","note":"linear extension loading"},
  "empty":{"fallback":[],"props":[["id","PAY-412"],["state","in_progress"]]},
  "error":{"state":"error","note":"extension crashed: TypeError at render. /skills reload linear"},
  "disabled":{"state":"disabled","note":"extension disabled · /skills enable linear"}})
