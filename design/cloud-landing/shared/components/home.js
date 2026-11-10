// design/cloud-landing/shared/components/home.js — <cloudsite-home region="…" [phone]>: the parts of the Cloud home
// page that change, from cloudsite-data's home (desktop or, with phone="", the phone variant) and the state in
// cloudsite.home. Each region draws one part where it sits in the page:
//   install, more, tabs, now, call, psteps, chips, level, steps, term, teams, cmpbtn, faq, search, docs, waitlist,
//   demo, burger, menu   draw that part;
//   show when="<name>"   shows what it wraps while that part of the state is on (a screen of the story, the plan
//                        table): web0-3, ph0-3, showDesk, cmpOpen;
//   plan plan="<name>"   wraps a pricing card's button: a click picks that plan in the waitlist.
// The screens region also runs the story: every 3.5 s the next step, then the next screen.
(self.DS = self.DS || []).push(function (ds) {
  const okMail = (v) => /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test((v || '').trim());

  class Home extends ds.Base {
    static styles = [ds.css('shared/components/home.css')];
    static attributes = ['region', 'phone', 'when', 'plan'];

    connectedCallback() {
      super.connectedCallback();
      const r = this.attr('region');
      if (r === 'tabs') {
        clearInterval(this._story);
        this._story = setInterval(() => {
          const site = ds.use('cloudsite'); if (!site) return;
          const s = site.home.peek(), n = s.story + 1;
          if (n > 3) site.home.set({ story: 0, screen: (s.screen + 1) % 3 });
          else site.home.set({ story: n });
        }, 3500);
      }
      if (this._wired) return;
      this._wired = true;
      if (r === 'plan') this.addEventListener('click', () => { const site = ds.use('cloudsite'); if (site) site.home.set({ wPlan: this.attr('plan') }); });
    }

    disconnectedCallback() { super.disconnectedCallback(); clearInterval(this._story); clearTimeout(this._t); }

    copy(site, text, key) {
      site.copy(text);
      site.home.set({ [key]: true });
      clearTimeout(this._t);
      this._t = setTimeout(() => site.home.set({ [key]: false }), 1600);
    }

    // the email typed in this part, read when it is sent
    typed() { const i = this.querySelector('input[type=email]'); return i ? i.value : ''; }

    vals(site, data) {
      const s = site.home.value, set = site.home.set, PH = this.flag('phone');
      const D = PH ? data.home.phone : data.home.desktop;
      const cmd = s.os === 'win' ? data.install.win : data.install.unix;
      const steps = D.steps.map((x) => Object.assign({}, x, { copy: x.copy === '$install' ? cmd : x.copy, lines: x.lines.map((l) => [l[0], l[1] === '$install' ? cmd : l[1]]) }));
      const lv = D.levels[s.level];
      const q = (s.query || '').toLowerCase().trim();
      const docs = q ? D.docs.filter((d) => (d.title + ' ' + d.text + ' ' + d.kind + ' ' + d.path).toLowerCase().indexOf(q) >= 0) : D.docs;
      const k = Math.min(s.story, 3);
      const cmp = s.cmp === null ? !PH : s.cmp;
      const plan = s.wPlan || 'Small';
      const v = {
        __phone: PH,
        isUnix: s.os === 'unix', isWin: s.os === 'win',
        osUnixClass: 'os' + (s.os === 'unix' ? ' on' : ''), osWinClass: 'os' + (s.os === 'win' ? ' on' : ''),
        pickUnix: () => set({ os: 'unix', copied: false }), pickWin: () => set({ os: 'win', copied: false }),
        copyInstall: () => this.copy(site, cmd, 'copied'),
        stepCopyLabel: s.stepCopied ? 'copied ✓' : PH ? 'copy the command' : 'copy command',
        levelKick: 'Level · ' + lv.name.toLowerCase(), levelTitle: lv.title, levelText: lv.text, levelCode: lv.code,
        moreExpanded: s.more ? 'true' : 'false',
        toggleMore: () => set({ more: !site.home.peek().more }),
        query: s.query,
        onQuery: (e) => set({ query: e && e.target ? e.target.value : '' }),
        docs, noDocs: docs.length === 0,
        faqs: D.faqs.map((f, i) => ({ q: f.q, a: f.a, open: s.faq === i, exp: s.faq === i ? 'true' : 'false', cls: (PH ? 'mp-q' : 'lp-q') + (s.faq === i ? ' open' : ''), toggle: () => set({ faq: site.home.peek().faq === i ? -1 : i }) })),
        cmpOpen: cmp, cmpExp: cmp ? 'true' : 'false', cmpCls: (PH ? 'mp-cmp-tog' : 'lp-cmp-tog') + (cmp ? ' open' : ''), cmpLabel: cmp ? 'Hide the comparison' : 'Compare every plan',
        toggleCmp: () => set({ cmp: !cmp }),
        wPlans: data.plans.map((n) => ({ n, on: plan === n, cls: 'wl-plan' + (plan === n ? ' on' : ''), pick: () => set({ wPlan: n }) })),
        wPlanName: plan,
        wDoneText: "You're on the waitlist for " + plan + ". We'll write when it opens.",
        wEmail: s.wEmail || '',
        wOpen: s.wState !== 'done', wDone: s.wState === 'done', wErr: s.wState === 'err', wCls: s.wState === 'err' ? 'bad' : '',
        submitWait: () => { const m = this.typed(); set({ wEmail: m, wState: okMail(m) ? 'done' : 'err' }); },
        dEmail: s.dEmail || '',
        dOpen: s.dState !== 'done', dDone: s.dState === 'done', dErr: s.dState === 'err', dCls: s.dState === 'err' ? 'bad' : '',
        submitDemo: () => { const m = this.typed(); set({ dEmail: m, dState: okMail(m) ? 'done' : 'err' }); },
        temail: s.temail || '',
        tOpen: s.tState !== 'done', tDone: s.tState === 'done', tErr: s.tState === 'err', tCls: s.tState === 'err' ? 'bad' : '',
        submitTeams: () => { const m = this.typed(); set({ temail: m, tState: okMail(m) ? 'done' : 'err' }); },
      };
      if (!PH) {
        const st = steps[s.step], call = s.screen === 1 ? D.webCalls[k] : D.deskCalls[k];
        Object.assign(v, {
          copyLabel: s.copied ? 'copied' : 'copy', copyClass: 'lp-copy' + (s.copied ? ' ok' : ''),
          steps: steps.map((x, i) => ({ n: i + 1, title: x.title, text: x.text, cls: 'lp-step' + (i === s.step ? ' on' : ''), pick: () => set({ step: i, stepCopied: false }) })),
          stepFile: '~/payments · ' + st.file,
          stepLines: st.lines.map((l, i) => ({ cls: 'lp-tl ' + l[0], t: l[1], delay: (i * 0.14).toFixed(2) + 's' })),
          stepFoot: st.foot,
          stepState: ({ loading: 'loading', thinking: 'thinking', executing: 'running', done: 'done' })[st.mascot] || 'static', stepMood: st.mood,
          stepCopyClass: s.stepCopied ? 'ok' : '',
          copyStep: () => this.copy(site, st.copy, 'stepCopied'),
          levels: D.levels.map((x, i) => ({ name: x.name, cls: 'lp-chip' + (i === 8 ? ' loop' : '') + (i === s.level ? ' on' : ''), pick: () => set({ level: i }) })),
          screens: D.screens.map((x, i) => ({ title: x.title, text: x.text, icon: x.icon, sel: i === s.screen ? 'true' : 'false', cls: 'lp-tab' + (i === s.screen ? ' on' : ''), pick: () => set({ screen: i, story: 0 }) })),
          showDesk: s.screen === 0,
          web0: s.screen === 1 && k === 0, web1: s.screen === 1 && k === 1, web2: s.screen === 1 && k === 2, web3: s.screen === 1 && k === 3,
          ph0: s.screen === 2 && k === 0, ph1: s.screen === 2 && k === 1, ph2: s.screen === 2 && k === 2, ph3: s.screen === 2 && k === 3,
          phoneSteps: data.phoneSteps.map((t, i) => ({ t, cls: i < k ? 'done' : i === k ? 'on' : '' })),
          storyNow: s.screen === 0 ? D.deskNow[k] : s.screen === 1 ? D.webSeq[k].now : D.phoneSeq[k].now,
          moreWrap: 'lp-more' + (s.more ? ' open' : ''),
          callX: call.x, callY: call.y, callText: call.t,
        });
      } else {
        Object.assign(v, {
          menuOpen: s.menu, menuClosed: !s.menu, menuExpanded: s.menu ? 'true' : 'false', menuLabel: s.menu ? 'Close the menu' : 'Open the menu',
          toggleMenu: () => set({ menu: !site.home.peek().menu }),
          closeMenu: () => set({ menu: false }),
          copyLabel: s.copied ? 'copied ✓' : 'copy the command', copyClass: 'mp-copy' + (s.copied ? ' ok' : ''),
          steps: steps.map((x, i) => ({
            n: i + 1, title: x.title, text: x.text, isOpen: i === s.step, open: i === s.step ? 'true' : 'false',
            cls: 'mp-step' + (i === s.step ? ' on' : ''),
            state: ({ 'mark-sm-waiting': 'loading', 'mark-sm-thinking': 'thinking', 'mark-sm-executing': 'running', 'mark-sm-done': 'done' })[x.m[0]] || 'static',
            lines: x.lines.map((l, j) => ({ cls: 'mp-tl ' + l[0], t: l[1], delay: (j * 0.14).toFixed(2) + 's' })),
            pick: () => set({ step: site.home.peek().step === i ? -1 : i, stepCopied: false }),
          })),
          stepCopyClass: 'mp-step-copy' + (s.stepCopied ? ' ok' : ''),
          copyStep: () => { const st = steps[site.home.peek().step]; if (st) this.copy(site, st.copy, 'stepCopied'); },
          levels: D.levels.map((x, i) => ({ name: x.name, cls: 'mp-chip' + (i === 8 ? ' loop' : '') + (i === s.level ? ' on' : ''), pick: () => set({ level: i }) })),
          screens: D.screens.map((x, i) => ({ title: x.title, icon: x.icon, sel: i === s.screen ? 'true' : 'false', cls: i === s.screen ? 'on' : '', pick: () => set({ screen: i, story: 0 }) })),
          showDesk: s.screen === 1,
          ph0: s.screen === 0 && k === 0, ph1: s.screen === 0 && k === 1, ph2: s.screen === 0 && k === 2, ph3: s.screen === 0 && k === 3,
          web0: s.screen === 2 && k === 0, web1: s.screen === 2 && k === 1, web2: s.screen === 2 && k === 2, web3: s.screen === 2 && k === 3,
          storyNow: s.screen === 0 ? D.nowP[k] : s.screen === 2 ? D.nowW[k] : 'The ADE plays the session live, with plan, changes and context.',
          moreOpen: s.more,
        });
      }
      return v;
    }

    render() {
      const site = ds.use('cloudsite'), data = ds.use('cloudsite-data');
      if (!site || !data) return ds.html``;
      const r = this.attr('region'), v = this.vals(site, data);
      this._out = null;
      if (r === 'plan') return ds.html`<slot></slot>`;
      if (r === 'show') return v[this.attr('when')] ? ds.html`<slot></slot>` : ds.html``;
      const h = site.html, fns = [], on = (f) => fns.push(f) - 1;
      const T = {
        "install": () => h`${!(v.__phone) ? h`
        <div class="lp-install-hd" role="tablist" aria-label="Operating system">
          <button type="button" role="tab"${h.a("button", "class", v.osUnixClass)} data-on-click="${on(v.pickUnix)}">macOS · Linux</button>
          <button type="button" role="tab"${h.a("button", "class", v.osWinClass)} data-on-click="${on(v.pickWin)}">Windows</button>
          <button type="button"${h.a("button", "class", v.copyClass)} data-on-click="${on(v.copyInstall)}" aria-label="Copy the install command">
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="9" y="9" width="12" height="12" rx="2"></rect><path d="M5 15V5a2 2 0 0 1 2-2h10"></path></svg>${h.t(v.copyLabel)}</button>
        </div>
        ${v.isUnix ? h`
          <code class="lp-install-cmd"><i>$</i> curl -fsSL https://getorrery.dev/install.sh <span>|</span> sh</code>
        ` : ''}
        ${v.isWin ? h`
          <code class="lp-install-cmd"><i>PS&gt;</i> irm https://getorrery.dev/install.ps1 <span>|</span> iex</code>
        ` : ''}` : ''}
      ${v.__phone ? h`<div class="mp-install-hd" role="tablist" aria-label="Operating system">
        <button type="button" role="tab"${h.a("button", "class", v.osUnixClass)} data-on-click="${on(v.pickUnix)}">macOS · Linux</button>
        <button type="button" role="tab"${h.a("button", "class", v.osWinClass)} data-on-click="${on(v.pickWin)}">Windows</button>
      </div>
      ${v.isUnix ? h`
        <code class="mp-install-cmd"><i>$</i> curl -fsSL https://getorrery.dev/install.sh <span>|</span> sh</code>
      ` : ''}
      ${v.isWin ? h`
        <code class="mp-install-cmd"><i>PS&gt;</i> irm https://getorrery.dev/install.ps1 <span>|</span> iex</code>
      ` : ''}
      <button type="button"${h.a("button", "class", v.copyClass)} data-on-click="${on(v.copyInstall)}"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="9" y="9" width="12" height="12" rx="2"></rect><path d="M5 15V5a2 2 0 0 1 2-2h10"></path></svg>${h.t(v.copyLabel)}</button>
    ` : ''}`,
        "more": () => h`${v.__phone ? h`
      <em>Any model</em>
      <div class="mp-row">
        <span class="mp-chipb"><img src="../brand/landing/ai-claude.svg" alt="">Claude</span>
        <span class="mp-chipb"><img src="../brand/landing/ai-openai.svg" alt="">OpenAI</span>
        <span class="mp-chipb"><img src="../brand/landing/ai-gemini.svg" alt="">Gemini</span>
        <span class="mp-chipb"><img src="../brand/landing/ai-grok.svg" alt="">Grok</span>
        <button type="button" class="mp-chipb mp-more-btn" data-on-click="${on(v.toggleMore)}"${h.a("button", "aria-expanded", v.moreExpanded)}><span class="stack"><img src="../brand/landing/ai-ollama.svg" alt=""><img src="../brand/landing/ai-deepseek.svg" alt=""><img src="../brand/landing/ai-mistral.svg" alt=""></span>Others<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="m6 9 6 6 6-6"></path></svg></button>
      </div>
      ${v.moreOpen ? h`
        <div class="mp-pop" role="list" aria-label="Other supported models">
          <span role="listitem"><img src="../brand/landing/ai-ollama.svg" alt="">Ollama</span>
          <span role="listitem"><img src="../brand/landing/ai-vllm.svg" alt="">vLLM</span>
          <span role="listitem"><img src="../brand/landing/ai-deepseek.svg" alt="">DeepSeek</span>
          <span role="listitem"><img src="../brand/landing/ai-mistral.svg" alt="">Mistral</span>
          <span role="listitem"><img src="../brand/landing/ai-qwen.svg" alt="">Qwen</span>
          <span role="listitem"><img src="../brand/landing/ai-openrouter.svg" alt="">OpenRouter</span>
          <span role="listitem"><img src="../brand/landing/ai-groq.svg" alt="">Groq</span>
          <span role="listitem"><img src="../brand/landing/ai-lmstudio.svg" alt="">LM Studio</span>
        </div>
      ` : ''}
    ` : ''}${!(v.__phone) ? h`<span${h.a("span", "class", v.moreWrap)}>
            <button type="button" class="lp-brandchip lp-more-btn" data-on-click="${on(v.toggleMore)}"${h.a("button", "aria-expanded", v.moreExpanded)}>
              <span class="stack"><img src="../brand/landing/ai-ollama.svg" alt=""><img src="../brand/landing/ai-deepseek.svg" alt=""><img src="../brand/landing/ai-mistral.svg" alt=""></span>Others
              <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="m6 9 6 6 6-6"></path></svg>
            </button>
            <span class="lp-pop" role="list" aria-label="Other supported models">
              <span class="lp-pop-hd">Also runs on</span>
              <span class="lp-pop-grid">
                <span role="listitem"><img src="../brand/landing/ai-ollama.svg" alt="">Ollama</span>
                <span role="listitem"><img src="../brand/landing/ai-vllm.svg" alt="">vLLM</span>
                <span role="listitem"><img src="../brand/landing/ai-deepseek.svg" alt="">DeepSeek</span>
                <span role="listitem"><img src="../brand/landing/ai-mistral.svg" alt="">Mistral</span>
                <span role="listitem"><img src="../brand/landing/ai-qwen.svg" alt="">Qwen</span>
                <span role="listitem"><img src="../brand/landing/ai-openrouter.svg" alt="">OpenRouter</span>
                <span role="listitem"><img src="../brand/landing/ai-groq.svg" alt="">Groq</span>
                <span role="listitem"><img src="../brand/landing/ai-lmstudio.svg" alt="">LM Studio</span>
              </span>
            </span>
          </span>` : ''}`,
        "tabs": () => h`${v.__phone ? h`
      ${(v.screens || []).map((s) => h`
        <button type="button" role="tab"${h.a("button", "class", s?.cls)} data-on-click="${on(s?.pick)}"${h.a("button", "aria-selected", s?.sel)}><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path${h.a("path", "d", s?.icon)}></path></svg>${h.t(s?.title)}</button>
      `)}
    ` : ''}${!(v.__phone) ? h`
          ${(v.screens || []).map((s) => h`
            <button type="button" role="tab"${h.a("button", "class", s?.cls)} data-on-click="${on(s?.pick)}"${h.a("button", "aria-selected", s?.sel)}>
              <b><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path${h.a("path", "d", s?.icon)}></path></svg>${h.t(s?.title)}</b>
              <span>${h.t(s?.text)}</span>
              <div class="bar"><i></i></div>
            </button>
          `)}
        ` : ''}`,
        "now": () => h`<b>Now:</b> ${h.t(v.storyNow)}`,
        "call": () => h`<div class="mkx-call"${h.a("div", "style", `left: ${v.callX ?? ''}px; top: ${v.callY ?? ''}px`)}><i></i>${h.t(v.callText)}</div>`,
        "psteps": () => h`
                ${(v.phoneSteps || []).map((q) => h`<span${h.a("span", "class", q?.cls)}><i></i>${h.t(q?.t)}</span>`)}
              `,
        "chips": () => h`${v.__phone ? h`
    ${(v.levels || []).map((v_) => h`
      <button type="button"${h.a("button", "class", v_?.cls)} data-on-click="${on(v_?.pick)}">${h.t(v_?.name)}</button>
    `)}
  ` : ''}${!(v.__phone) ? h`
          ${(v.levels || []).map((v_) => h`
            <button type="button"${h.a("button", "class", v_?.cls)} data-on-click="${on(v_?.pick)}">${h.t(v_?.name)}</button>
          `)}
        ` : ''}`,
        "level": () => h`${v.__phone ? h`
      <div class="mp-level-hd">
        <div><span class="mp-kick" style="letter-spacing: .12em">${h.t(v.levelKick)}</span><h3>${h.t(v.levelTitle)}</h3></div>
      </div>
      ` : ''}${!(v.__phone) ? h`
        <div class="lp-level-hd">
          <div><span class="lp-kick" style="letter-spacing: .14em">${h.t(v.levelKick)}</span><h3>${h.t(v.levelTitle)}</h3></div>
        </div>
        ` : ''}<p>${h.t(v.levelText)}</p>${!(v.__phone) ? h`
        <pre>${h.t(v.levelCode)}</pre>` : ''}
      ${v.__phone ? h`<pre>${h.t(v.levelCode)}</pre>
    ` : ''}`,
        "steps": () => h`${!(v.__phone) ? h`
        ${(v.steps || []).map((s) => h`
          <button type="button"${h.a("button", "class", s?.cls)} data-on-click="${on(s?.pick)}">
            <span class="lp-step-n">${h.t(s?.n)}</span>
            <span style="margin: 0"><b>${h.t(s?.title)}</b><span>${h.t(s?.text)}</span></span>
          </button>
        `)}` : ''}
      ${v.__phone ? h`${(v.steps || []).map((s) => h`
        <div${h.a("div", "class", s?.cls)}>
          <button type="button" class="mp-step-hd" data-on-click="${on(s?.pick)}"${h.a("button", "aria-expanded", s?.open)}>
            <span class="mp-step-n">${h.t(s?.n)}</span><b>${h.t(s?.title)}</b>
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="m6 9 6 6 6-6"></path></svg>
          </button>
          ${s?.isOpen ? h`
            <div class="mp-step-body">
              <p>${h.t(s?.text)}</p>
              <div class="mp-term">
                <div class="mp-tls">
                  ${(s?.lines || []).map((l) => h`
                    <div${h.a("div", "class", l?.cls)}${h.a("div", "style", `animation-delay: ${l?.delay ?? ''}`)}>${h.t(l?.t)}</div>
                  `)}
                </div>
                <ds-logo type="pixel"${h.a("ds-logo", "state", s?.state)} size="36"></ds-logo>
              </div>
              <button type="button"${h.a("button", "class", v.stepCopyClass)} data-on-click="${on(v.copyStep)}">${h.t(v.stepCopyLabel)}</button>
            </div>
          ` : ''}
        </div>
      `)}
    ` : ''}`,
        "term": () => h`
        <div class="lp-term-hd"><span class="dots"><i></i><i></i><i></i></span><span>${h.t(v.stepFile)}</span><button type="button"${h.a("button", "class", v.stepCopyClass)} data-on-click="${on(v.copyStep)}">${h.t(v.stepCopyLabel)}</button></div>
        <div class="lp-term-body">
          <div class="lp-tls">
            ${(v.stepLines || []).map((l) => h`
              <div${h.a("div", "class", l?.cls)}${h.a("div", "style", `animation-delay: ${l?.delay ?? ''}`)}>${h.t(l?.t)}</div>
            `)}
          </div>
          <div class="lp-term-mascot">
            <ds-logo type="pixel"${h.a("ds-logo", "state", v.stepState)} size="60"></ds-logo>
            <small>${h.t(v.stepMood)}</small>
          </div>
        </div>
        <div class="lp-term-foot">${h.t(v.stepFoot)}</div>
      `,
        "teams": () => h`${v.__phone ? h`${v.tOpen ? h`
        <div class="mp-form"><input type="email"${h.a("input", "class", v.tCls)} placeholder="you@company.com" aria-label="Work email"${h.a("input", "value", v.temail)} data-on-change="${on(v.onTEmail)}"><button type="button" class="mp-btn mp-btn--ghost" data-on-click="${on(v.submitTeams)}">Join the Teams list</button>
          ${v.tErr ? h`<div class="mp-form-err">Enter a work email, like you@company.com</div>` : ''}
        </div>
      ` : ''}
      ${v.tDone ? h`<div class="mp-form-ok"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m5 12 5 5 9-10"></path></svg>You're on the list. We'll write when Teams opens.</div>` : ''}` : ''}${!(v.__phone) ? h`${v.tOpen ? h`
          <div class="lp-form"><input type="email"${h.a("input", "class", v.tCls)} placeholder="you@company.com" aria-label="Work email"${h.a("input", "value", v.temail)} data-on-change="${on(v.onTEmail)}"><button type="button" class="lp-btn lp-btn--ghost lp-btn--sm" data-on-click="${on(v.submitTeams)}">Join the list</button></div>
          ${v.tErr ? h`<div class="lp-form-err">Enter a work email, like you@company.com</div>` : ''}
        ` : ''}
        ${v.tDone ? h`<div class="lp-form-ok"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m5 12 5 5 9-10"></path></svg>You're on the list. We'll write when Teams opens.</div>` : ''}` : ''}`,
        "cmpbtn": () => h`<button type="button"${h.a("button", "class", v.cmpCls)} data-on-click="${on(v.toggleCmp)}"${h.a("button", "aria-expanded", v.cmpExp)}>${h.t(v.cmpLabel)}<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m6 9 6 6 6-6"></path></svg></button>`,
        "faq": () => h`
      ${(v.faqs || []).map((f) => h`
        <div${h.a("div", "class", f?.cls)}>
          <button type="button" data-on-click="${on(f?.toggle)}"${h.a("button", "aria-expanded", f?.exp)}><span>${h.t(f?.q)}</span><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 5v14M5 12h14"></path></svg></button>
          ${f?.open ? h`<p>${h.t(f?.a)}</p>` : ''}
        </div>
      `)}
    `,
        "search": () => h`<input type="text" placeholder="Search the docs"${h.a("input", "value", v.query)} data-on-change="${on(v.onQuery)}">`,
        "docs": () => h`
      ${(v.docs || []).map((d) => h`
        ${v.__phone ? h`<a class="mp-doc" href="#docs"><div><b>${h.t(d?.title)}</b><span>${h.t(d?.text)}</span></div><small>${h.t(d?.kind)}</small></a>` : ''}${!(v.__phone) ? h`<a class="lp-doc rv" href="#docs"><small>${h.t(d?.kind)}</small><b>${h.t(d?.title)}</b><span>${h.t(d?.text)}</span><em>Read ${h.t(d?.path)} →</em></a>` : ''}
      `)}
      ${v.noDocs ? h`
        ${v.__phone ? h`<div class="mp-empty"><ds-logo type="pixel" state="waiting" size="34"></ds-logo>Nothing in orbit for “${h.t(v.query)}”. Try “relay” or “config”.</div>` : ''}${!(v.__phone) ? h`<div class="lp-empty"><ds-logo type="pixel" state="waiting" size="34"></ds-logo>Nothing in orbit for “${h.t(v.query)}”. Try “relay”, “config” or “providers”.</div>` : ''}
      ` : ''}
    `,
        "waitlist": () => h`
            <h3>Join the waitlist<span class="soon">soon</span></h3>
            <p>One email when Cloud opens, and early access for the first on the list.</p>
            <div class="wl-plans"><small>The plan you'd start with</small>${(v.wPlans || []).map((p) => h`<button type="button"${h.a("button", "class", p?.cls)}${h.a("button", "aria-pressed", p?.on)} data-on-click="${on(p?.pick)}">${h.t(p?.n)}</button>`)}</div>
            ${v.wOpen ? h`
              ${v.__phone ? h`<div class="mp-form"><input type="email"${h.a("input", "class", v.wCls)} placeholder="you@company.com" aria-label="Email for the waitlist"${h.a("input", "value", v.wEmail)} data-on-change="${on(v.onWEmail)}"><button type="button" class="mp-btn mp-btn--fill wl-shader" data-on-click="${on(v.submitWait)}">Join the waitlist</button></div>` : ''}${!(v.__phone) ? h`<div class="lp-form"><input type="email"${h.a("input", "class", v.wCls)} placeholder="you@company.com" aria-label="Email for the waitlist"${h.a("input", "value", v.wEmail)} data-on-change="${on(v.onWEmail)}"><button type="button" class="lp-btn lp-btn--fill lp-btn--sm wl-shader" data-on-click="${on(v.submitWait)}">Join the waitlist</button></div>` : ''}
              ${v.wErr ? h`${v.__phone ? h`<div class="mp-form-err">Enter an email address, like you@company.com</div>` : ''}${!(v.__phone) ? h`<div class="lp-form-err">Enter an email address, like you@company.com</div>` : ''}` : ''}
            ` : ''}
            ${v.wDone ? h`${v.__phone ? h`<div class="mp-form-ok"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m5 12 5 5 9-10"></path></svg>${h.t(v.wDoneText)}</div>` : ''}${!(v.__phone) ? h`<div class="lp-form-ok"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m5 12 5 5 9-10"></path></svg>${h.t(v.wDoneText)}</div>` : ''}` : ''}
          `,
        "demo": () => h`
            <h3>Book a demo</h3>
            <p>Twenty minutes with the team: your machines, your agents, answered from a browser and a phone.</p>
            ${v.dOpen ? h`
              ${v.__phone ? h`<div class="mp-form" style="margin-top: 12px"><input type="email"${h.a("input", "class", v.dCls)} placeholder="you@company.com" aria-label="Work email for the demo"${h.a("input", "value", v.dEmail)} data-on-change="${on(v.onDEmail)}"><button type="button" class="mp-btn mp-btn--ghost" data-on-click="${on(v.submitDemo)}">Book a demo</button></div>` : ''}${!(v.__phone) ? h`<div class="lp-form" style="margin-top: 12px"><input type="email"${h.a("input", "class", v.dCls)} placeholder="you@company.com" aria-label="Work email for the demo"${h.a("input", "value", v.dEmail)} data-on-change="${on(v.onDEmail)}"><button type="button" class="lp-btn lp-btn--ghost lp-btn--sm" data-on-click="${on(v.submitDemo)}">Book a demo</button></div>` : ''}
              ${v.dErr ? h`${v.__phone ? h`<div class="mp-form-err">Enter a work email, like you@company.com</div>` : ''}${!(v.__phone) ? h`<div class="lp-form-err">Enter a work email, like you@company.com</div>` : ''}` : ''}
            ` : ''}
            ${v.dDone ? h`${v.__phone ? h`<div class="mp-form-ok" style="margin-top: 12px"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m5 12 5 5 9-10"></path></svg>Thanks. We'll email you a few times to pick from.</div>` : ''}${!(v.__phone) ? h`<div class="lp-form-ok" style="margin-top: 12px"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m5 12 5 5 9-10"></path></svg>Thanks. We'll email you a few times to pick from.</div>` : ''}` : ''}
          `,
        "burger": () => h`<button type="button" class="mp-burger" data-on-click="${on(v.toggleMenu)}"${h.a("button", "aria-label", v.menuLabel)}${h.a("button", "aria-expanded", v.menuExpanded)}>
    ${v.menuOpen ? h`<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18"></path></svg>` : ''}
    ${v.menuClosed ? h`<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M4 7h16M4 12h16M4 17h16"></path></svg>` : ''}
  </button>`,
        "menu": () => h`${v.menuOpen ? h`
  <nav class="mp-menu" aria-label="Sections">
    <a href="#why" data-on-click="${on(v.closeMenu)}">Why Orrery<span>I</span></a>
    <a href="#how-it-works" data-on-click="${on(v.closeMenu)}">How it works<span>II</span></a>
    <a href="#screens" data-on-click="${on(v.closeMenu)}">Screens<span>IV</span></a>
    <a href="#how" data-on-click="${on(v.closeMenu)}">Get started<span>VI</span></a>
    <a href="#pricing" data-on-click="${on(v.closeMenu)}">Pricing<span>VII</span></a>
    <a href="#faq" data-on-click="${on(v.closeMenu)}">FAQ<span>VIII</span></a>
    <a href="../landing/02b-docs-phone.page.dc.html" data-on-click="${on(v.closeMenu)}">Docs<span>IX</span></a>
    <a href="03-changelog.page.dc.html" data-on-click="${on(v.closeMenu)}">Changelog<span>0.1</span></a>
    <a href="../landing/01b-home-phone.page.dc.html" data-on-click="${on(v.closeMenu)}">Orrery<span>↗</span></a>
    <a class="mp-btn mp-btn--fill wl-shader" href="#waitlist" data-on-click="${on(v.closeMenu)}" style="border-top: 0">Join the waitlist</a>
  </nav
>` : ''}`,
      };
      this._out = { html: T[r](), fns };
      return ds.html`<slot></slot>`;
    }

    rendered() { if (this._out) ds.use('cloudsite').mount(this, this._out); }
  }
  ds.define('cloudsite-home', Home);
});
