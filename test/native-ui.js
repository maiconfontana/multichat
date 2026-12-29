(async () => {
  const delay = ms => new Promise(resolve => setTimeout(resolve, ms));
  const assert = (ok, why) => { if (!ok) throw Error(why); };
  const step = async name => { window.qaResult = name; await delay(270); };
  async function until(fn, label) {
    for (let i = 0; i < 565; i++) {
      if (await fn()) return;
      await delay(100);
    }
    throw Error(label + ' ' + $('error').textContent + ' ' + $('toast').textContent);
  }
  async function trimViews(label) {
    window.qaNext = false;
    window.qaResult = 'trim:' + label;
    await until(() => window.qaNext, 'release background view');
  }
  async function add(name, service = 'custom') {
    $('add').click();
    $('service').value = service;
    $('service').dispatchEvent(new Event('change'));
    $('name').value = name;
    if (service === 'custom') $('address').value = qaUrl + '/' + name;
    $('save').click();
    await until(() => !$('modal').open && active()?.name === name, 'create ' + name);
    await delay(300);
    return state.active;
  }
  const unread = async (id, value) => until(async () => (await call('state')).unread[id] === value, 'unread ' + value);
  await delay(400);
  assert($('toast').hidden && $('error').hidden, 'startup ' + $('toast').textContent + $('error').textContent);
  if (['memory', 'memory-control', 'memory-soak'].includes(qaPhase)) {
    const soak = qaPhase === 'memory-soak';
    if (soak) await preference({ collapsed: true });
    const a = await add('alpha');
    await unread(a, 31);
    const b = await add('beta');
    await unread(b, 41);
    await step('settled');
    if (!soak) await delay(16000);
    for (let i=0; i < (soak ? 6 : 8); i++) {
      // Let the real timer run between switches, without advancing its clock.
      if (soak) {
        await delay(27000);
        const before = performance.now();
        const inactive = i % 2 ? b : a;
        const count = 51 + i;
        window.qaResult = 'ping:' + count;
        await unread(inactive, count);
        assert(state.active !== inactive, 'notification selected hidden account');
        await delay(Math.max(0, 3000 - (performance.now() - before)));
      }
      await change('activate', {id: i % 2 ? b : a});
      await delay(150);
      assert(state.active === (i % 2 ? b : a) && state.loaded.length === 2, 'lost profile');
    }
    const after = await call('state');
    assert(after.loaded.length === 2 && after.unread[a] === (soak ? 55 : 31)
      && after.unread[b] === (soak ? 56 : 41), 'fixture changed');
    assert(after.accounts.every(x => x.notifications && x.minutes === state.defaultMinutes), 'settings changed');
    await step('resumed');
    await delay(4000);
  } else if (qaPhase === 'first') {
    assert(state.accounts.length === 0, 'dirty profile');
    await step('creating two profiles');
    const a = await add('alpha');
    await unread(a, 3);
    assert($('atpLogin').hidden, 'browser sign-in must be ATP Suite only');
    if (state.atpLogin) {
      const result = await invoke('atp_login', { id:a }).then(() => '', String);
      assert(result.includes('A conta mudou'), 'unexpected ATP login command access or ACL');
    }
    for (const collapsed of [false, true]) {
      await preference({ collapsed });
      window.qaNext = false;
      window.qaResult = collapsed ? 'bounds:resize' : 'bounds:initial';
      await until(() => window.qaNext, 'window geometry');
      if (collapsed) {
        window.qaNext = false;
        window.qaResult = 'bounds:width';
        await until(() => window.qaNext, 'width-only resize');
        $('settings').click();
        await until(() => $('modal').open && innerWidth >= 800 && $('modal').offsetWidth > 400, 'dialog size');
        dismiss();
        await until(() => !$('modal').open && (!state.narrowShell || innerWidth === 72), 'sidebar restored');
      }
    }
    await preference({ collapsed: false });
    const b = await add('beta');
    await unread(b, 7);
    assert(a !== b && state.loaded.length === 2, 'profile ids');
    {
      await trimViews('tray');
      await trimViews('notifications');
      const after = await call('state');
      assert(after.active === b && after.loaded.length === 2 && after.unread[a] === 3 && after.unread[b] === 7, 'profiles lost after trim');
      assert(after.accounts.every(x=>x.notifications && x.minutes===state.defaultMinutes), 'preferences changed after trim');
    }
    window.qaResult = 'notify:background';
    await unread(a, 23);
    assert((await call('state')).active === b, 'background report changed selected account');
    {
      await step('repeated memory management, resume and resize of both views');
      for (let i = 0; i < 12; i++) {
        await change('activate', { id: i % 2 ? b : a });
        await trimViews('switch-' + i);
      }
      await change('activate', { id: a });
      window.qaNext = false;
      window.qaResult = 'bounds:restored';
      await until(() => window.qaNext, 'restored account geometry');
      assert(state.unread[a] === 23 && state.unread[b] === 7, 'profiles reloaded during switching');
    }
    await step('activating, editing, muting and reordering');
    await change('activate', { id: a });
    await change('mute', { id: a });
    await move(b, 0);
    await change('save', { create: false, account: { ...active(), name: 'renamed' } });
    await preference({ dark: true, collapsed: true });
    await change('suspend', { id: a });
    assert(state.active === b && state.loaded.length === 1, 'suspend fallback');
    await change('activate', { id: a });
    await unread(a, 13);
    await step('restored localStorage, cookie and IndexedDB after hibernation');
    assert((await call('link', { raw: 'https://wa.me/5511999999999' })).service === 'whatsapp', 'deeplink');
    const prefs = await ai('settings');
    assert(prefs.profiles.length === 4, 'profiles');
    await ai('test', { gateway: { ...prefs.gateway, baseUrl: qaUrl + '/v1' }, apiKey: 'fixture-key' });
    assert(!(await ai('settings')).hasKey, 'test saved credentials');
  } else if (qaPhase === 'restart') {
    const [b, a] = state.accounts;
    assert(a.name === 'renamed' && !a.notifications && state.dark && state.collapsed, 'settings');
    assert(state.active === a.id && state.loaded.length === 1, 'lazy restore');
    await unread(a.id, 13);
    window.qaResult = 'frame:start';
    await until(async () => (await call('state')).capturing.includes(a.id), 'nested capture');
    const refused = await call('suspend', { id:a.id }).then(() => '', String);
    assert(refused.includes('captura de mídia'), 'manual sleep during capture');
    assert((await call('suspendAll')).loaded.includes(a.id), 'bulk sleep during capture');
    window.qaResult = 'frame:stop';
    await until(async () => !(await call('state')).capturing.includes(a.id), 'capture release');
    await step('nested frame protected from manual and bulk hibernation');
    await change('activate', { id: b.id });
    await unread(b.id, 17);
    await step('restart and isolated sessions confirmed');
    await trimViews('before-close');
    await change('suspendAll');
    assert(!state.active && !state.loaded.length, 'suspend all');
    await change('remove', { id: a.id });
    await change('remove', { id: b.id });
    assert(!state.accounts.length, 'profile removal');
  } else if (qaPhase === 'cleanup') {
    assert(!state.accounts.length && !state.cleanup, 'pending profile cleanup');
    await step('clean start after deletion');
  } else {
    for (const service of ['atpsuite', 'whatsapp', 'teams', 'telegram', 'discord', 'slack']) {
      await step('loading:' + service);
      const id = await add(service, service);
      if (service === 'atpsuite') assert(active().url === 'https://suite.atp.run/', 'ATP Suite URL');
      assert(!$('atpLogin').hidden === (state.atpLogin && service === 'atpsuite'), 'wrong browser sign-in visibility');
      await delay(3500);
      window.qaNext = false;
      window.qaResult = 'inspect:' + service;
      await until(() => window.qaNext, 'probe');
      window.qaResult = 'closed:' + service;
      await change('remove', { id });
    }
  }
  window.qaResult = 'PASS';
})().catch(e => { window.qaResult = 'FAIL ' + e; });
