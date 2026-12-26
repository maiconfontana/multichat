const { test, expect } = require('@playwright/test');
const path = require('node:path');
const fs = require('node:fs');
const { pathToFileURL } = require('node:url');
const ui = pathToFileURL(path.join(__dirname, '../ui/index.html')).href;
const bridge = fs.readFileSync(path.join(__dirname, '../src-tauri/src/bridge.js'), 'utf8');

async function boot(page, atpLogin = true) {
  await page.addInitScript(atpLogin => {
    const data = { atpLogin, accounts: [], loaded: [], preferred: {}, active: null, unread: {}, links: [], version:'2.0.0', seen:'2.0.0', dark:false, tray:true, collapsed:false, defaultMinutes:60, legacy:true };
    window.calls = [];
    window.__TAURI_INTERNALS__ = { invoke: async (method, args) => {
      window.calls.push({ method, args });
      if (method === 'update') return null;
      if (method === 'atp_login') {
        if (window.holdLogin) await new Promise(resolve => { window.finishLogin = resolve; });
        if (window.cancelLogin) throw Error('Entrada cancelada.');
        return null;
      }
      if (method === 'assistant') {
        if (args.task.action === 'generate') return { id: data.active, draft:'Resposta para revisar', conversationId:'cliente', title:'Cliente', profile:'geral' };
        if (args.task.action === 'insert') return true;
        return { gateway: { name:'Teste', baseUrl:'https://example.com/api', apiMode:'responses', model:'fake', webSearchCapable:true, extraHeaders:{} }, profiles:[{ id:'geral', name:'Geral', systemPrompt:'Seja breve.' }], defaultProfile:'geral' };
      }
      const c = args.command;
      switch(c.action) {
        case 'layout': window.viewportRect = c.rect; return;
        case 'save':
          if (c.create) {
            c.account.id = 'id'+data.accounts.length;
            data.active = c.account.id;
            data.loaded.push(data.active);
            data.accounts.push(c.account);
          } else data.accounts[data.accounts.findIndex(a=>a.id===c.account.id)] = c.account;
          break;
        case 'preferences': Object.assign(data, {dark:c.dark, tray:c.tray, collapsed:c.collapsed}); break;
        case 'activate':
        case 'click':
          data.active = c.id;
          if (!data.loaded.includes(c.id)) data.loaded.push(c.id);
          return { selection: { active: data.active, loaded: [...data.loaded], unread: {...data.unread}, capturing: [] } };
        case 'suspendAll': data.active=null; data.loaded=[]; break;
        case 'remove': data.accounts=data.accounts.filter(a=>a.id!==c.id); data.active=null; data.loaded=[]; break;
        case 'order': data.accounts=c.ids.map(id=>data.accounts.find(a=>a.id===id)); break;
        case 'mute': { const a=data.accounts.find(a=>a.id===c.id); a.notifications=!a.notifications; break; }
        case 'link': return { ids:data.accounts.map(a=>a.id), service:'whatsapp' };
        case 'follow': data.active=c.id;break;
      }
      return JSON.parse(JSON.stringify(data));
    }};
  }, atpLogin);
  await page.goto(ui);
  await expect(page.locator('#welcome')).toBeVisible();
}
async function add(page, name) {
  await page.locator('#add').click();
  await page.locator('#name').fill(name);
  await page.locator('#save').click();
  await expect(page.locator('#modal')).toBeHidden();
  await expect(page.locator('#title')).toHaveText(name);
}
test('lista de serviços, modo compacto, tema e limites das páginas',async ({page},info)=>{
  await boot(page);
  await expect(page.locator('#services button')).toHaveCount(7);
  await page.screenshot({path:info.outputPath('welcome.png')});
  await page.locator('#services').getByText('Outro site').click();
  await expect(page.locator('#address')).toBeVisible();
  await page.locator('#dismiss').click();
  await add(page,'Trabalho');
  await expect(page.locator('#atpLogin')).toBeHidden();
  await expect.poll(()=>page.evaluate(()=>window.viewportRect)).toEqual([262,0,858,740]);
  await page.locator('#collapse').click();
  await expect.poll(()=>page.evaluate(()=>window.viewportRect)).toEqual([72,0,1048,740]);
  await page.locator('#theme').click();
  await expect(page.locator('html')).toHaveClass('dark');
  await page.locator('#more').click();
  await expect.poll(()=>page.evaluate(()=>window.viewportRect)).toBeNull();
  await page.keyboard.press('Escape');
  await expect.poll(()=>page.evaluate(()=>window.viewportRect)).toEqual([72,0,1048,740]);
});
test('ATP Suite na tela inicial e no seletor, sem endereço manual nem faixas acima ou abaixo', async ({ page }, info) => {
  await boot(page);
  await page.locator('#services').getByText('ATP Suite').click();
  await expect(page.locator('#service')).toHaveValue('atpsuite');
  await expect(page.locator('#name')).toHaveValue('ATP Suite');
  await expect(page.locator('#address')).toBeHidden();
  await expect(page.locator('#avatar img')).toHaveAttribute('src', 'atp-suite.svg');
  await page.locator('#dismiss').click();
  await page.locator('#theme').click();
  await page.locator('#add').click();
  await page.locator('#service').selectOption({ label: 'ATP Suite' });
  await expect(page.locator('#name')).toHaveValue('ATP Suite');
  await page.screenshot({path: info.outputPath('atp-suite.png')});
  await page.locator('#save').click();
  await expect(page.locator('#accountList')).toContainText('ATP Suite');
  await expect(page.locator('#ai')).toBeHidden();
  const login = page.getByRole('button', { name: 'Entrar pelo navegador' });
  await expect(login).toBeVisible();
  await page.locator('nav').screenshot({ path: info.outputPath('atp-navegador.png') });
  await login.click();
  expect(await page.evaluate(() => window.calls.filter(c => c.method === 'atp_login'))).toEqual([{ method:'atp_login', args:{ id:'id0' } }]);
  await expect(login).toBeEnabled();
  for (const [width, height] of [[1400, 868], [800, 560]]) {
    await page.setViewportSize({ width, height });
    await expect.poll(() => page.evaluate(() => window.viewportRect)).toEqual([width > 920 ? 262 : 224, 0, width - (width > 920 ? 262 : 224), height]);
    await page.locator('#collapse').click();
    await expect.poll(() => page.evaluate(() => window.viewportRect)).toEqual([72, 0, width - 72, height]);
    if (width === 800) await page.locator('nav').screenshot({ path:info.outputPath('atp-chave.png') });
    await page.evaluate(() => { window.cancelLogin = true; });
    await login.click();
    await expect(page.locator('#modal')).toContainText('Entrada cancelada.');
    await page.locator('#dismiss').click();
    await expect(login).toBeEnabled();
    await page.locator('#collapse').click();
  }
});
test('o login externo só aparece quando o sistema oferece a integração', async ({page}) => {
  await boot(page, false);
  await page.locator('#services').getByText('ATP Suite').click();
  await page.locator('#save').click();
  await expect(page.locator('#title')).toHaveText('ATP Suite');
  await expect(page.locator('#atpLogin')).toBeHidden();
  await page.locator('#more').click();
  await expect(page.getByRole('button', {name:'Entrar pelo navegador'})).toHaveCount(0);
  expect(await page.evaluate(() => window.calls.some(c => c.method === 'atp_login'))).toBe(false);
});

test('não inicia em duplicidade nem mostra uma falha atrasada em outra conta', async ({page}) => {
  await boot(page);
  await add(page, 'Trabalho');
  await page.locator('#add').click();
  await page.locator('#service').selectOption('atpsuite');
  await page.locator('#save').click();
  await page.evaluate(() => { window.holdLogin = true; window.cancelLogin = true; });
  await page.locator('#more').click();
  await page.locator('#modal').getByRole('button',{name:'Entrar pelo navegador'}).click();
  await expect(page.locator('#atpLogin')).toBeDisabled();
  await page.evaluate(() => document.querySelector('#atpLogin').click());
  await page.evaluate(() => window.multichatEvent('menu','slot-1'));
  await expect(page.locator('#title')).toHaveText('Trabalho');
  await page.evaluate(() => window.finishLogin());
  await expect(page.locator('#atpLogin')).toBeEnabled();
  await expect(page.locator('#atpLogin')).toBeHidden();
  await expect(page.locator('#modal')).toBeHidden();
  expect(await page.evaluate(() => window.calls.filter(c => c.method === 'atp_login'))).toHaveLength(1);
});

test('cadastro, edição, imagem, atalhos, reordenação e remoção',async ({page},info)=>{
  await boot(page);
  await add(page,'Trabalho');
  await add(page,'Pessoal');
  await page.locator('#more').click();
  await page.getByText('Mover para cima').click();
  await expect(page.locator('.names b').first()).toHaveText('Pessoal');
  await page.evaluate(()=>window.multichatEvent('menu','slot-2'));
  await expect(page.locator('#title')).toHaveText('Trabalho');
  await page.evaluate(()=>window.multichatEvent('unread',{id:'id0',count:130}));
  await expect(page.locator('.badge')).toHaveText('99+');
  await page.locator('#more').click();
  await page.getByText('Editar conta').click();
  await page.locator('#photo').setInputFiles(path.join(__dirname,'../assets/icon-128.png'));
  await expect(page.locator('#avatar img')).toBeVisible();
  await page.locator('#name').fill('Conta <b>A</b>');
  await page.locator('#notify').uncheck();
  await page.locator('#autoSleep').uncheck();
  await page.screenshot({path:info.outputPath('edit.png')});
  await page.locator('#save').click();
  await expect(page.locator('#title')).toHaveText('Conta <b>A</b>');
  await expect(page.locator('#title b')).toHaveCount(0);
  await page.locator('#sleepAll').click();
  await expect(page.locator('#idle')).toBeVisible();
  await page.locator('#resume').click();
  await page.locator('#more').click();
  await page.getByText('Remover conta').click();
  await page.locator('#modal button.primary').click();
  await expect(page.locator('.account')).toHaveCount(1);
});
test('escolha da conta ao receber um link',async ({page})=>{
  await boot(page);
  await add(page,'Casa');
  await add(page,'Equipe');
  await page.evaluate(()=>window.multichatEvent('link',{url:'https://wa.me/5511888888888'}));
  await page.locator('#modal input').check();
  await page.locator('#modal').getByText('Casa').click();
  await expect(page.locator('#title')).toHaveText('Casa');
  expect(await page.evaluate(()=>window.calls.find(c=>c.args.command?.action==='follow').args.command.remember)).toBe(true);
});
test('assistente mantém envio manual e descarta o rascunho ao trocar de conta',async ({page})=>{
  await boot(page);await add(page,'Equipe');await add(page,'Atendimento');
  await page.locator('#ai').click();
  await expect(page.locator('#disclosure')).toContainText('example.com');
  await page.locator('#generate').click();
  await expect(page.locator('#draft')).toHaveValue('Resposta para revisar');
  expect(await page.evaluate(()=>window.calls.some(c=>c.args.task?.action==='insert'))).toBe(false);
  await page.locator('#insert').click();
  await expect(page.locator('#insert')).toBeDisabled();
  await page.locator('.account').first().locator('button').first().click();
  await expect(page.locator('#draft')).toHaveValue('');
  await expect(page.locator('#assistant')).toBeHidden();
});
test('perfil obrigatório e cabeçalhos JSON no gateway',async ({page})=>{
  await boot(page);
  await page.locator('#settings').click();
  await page.getByText('Gateway e perfis de IA').click();
  await page.locator('#profiles button').click();
  await expect(page.locator('#error')).toContainText('um perfil');
  await page.locator('summary').click();
  await page.locator('#headers').fill('{');
  await page.locator('#testGateway').click();
  await expect(page.locator('#gatewayResult')).toContainText('JSON');
});
test('ponte trata título, notificação, clique e silenciamento',async ({page})=>{
  await page.addInitScript(()=>{
    window.reports=[];
    window.__TAURI_INTERNALS__={invoke:async (_,args)=>window.reports.push(args.event)};
    if (!window.ServiceWorkerRegistration) window.ServiceWorkerRegistration=class {};
  });
  await page.route('https://example.com/**',route=>route.fulfill({contentType:'text/html',body:'<title>(3) Entrada</title><p>Teste</p>'}));
  await page.addInitScript(bridge);
  await page.goto('https://example.com/');
  await page.evaluate(()=>{
    const n=new Notification('Cliente',{body:'oi'});
    n.onclick=()=>window.clicked=true;
    window.__multichat.click(n.token);
    ServiceWorkerRegistration.prototype.showNotification('Mensagem',{body:'outra'});
    window.__multichat.enable(false);
    new Notification('Ignorar');
    document.title='Sem pendências';
  });
  await expect.poll(()=>page.evaluate(()=>window.reports.filter(r=>r.type==='unread').map(r=>r.count))).toEqual([3,0]);
  expect(await page.evaluate(()=>window.clicked)).toBe(true);
  expect(await page.evaluate(()=>window.reports.filter(r=>r.type==='notification').map(r=>r.title))).toEqual(['Cliente','Mensagem']);
});


test('atualiza o contador sem recriar contas ou avatares', async ({ page }) => {
  await boot(page);
  await add(page, 'Casa');
  await add(page, 'Equipe');
  const same = await page.evaluate(() => {
    const rows = [...document.querySelectorAll('.account')];
    const avatars = rows.map(row => row.querySelector('.avatar'));
    for (let count=1; count <= 300; count++) window.multichatEvent('unread', {id:'id0', count});
    window.multichatEvent('unread', {id:'id1', count:8});
    window.multichatEvent('unread', {id:'id1', count:0});
    window.multichatEvent('unread', {id:'gone', count:4});
    return rows.every((row, i) => row.isConnected && avatars[i] === row.querySelector('.avatar'));
  });
  expect(same).toBe(true);
  await expect(page.locator('.badge')).toHaveText('99+');
  await expect(page.locator('#title')).toHaveText('Equipe');
});

test('WhatsApp observa título e lista sem acompanhar a rolagem da conversa', async ({ page }) => {
  await page.addInitScript(() => {
    window.reports=[];
    window.__TAURI_INTERNALS__={invoke: async (_,args) => window.reports.push(args.event)};
    const Observer=window.MutationObserver;
    window.observed = 0;
    window.MutationObserver=class extends Observer {
      constructor(fn) { super((records,o) => { window.observed+=records.length; fn(records,o); }); }
    };
  });
  await page.addInitScript(bridge);
  await page.route('https://web.whatsapp.com/**',route=>route.fulfill({contentType:'text/html; charset=utf-8',body:'<title>WhatsApp</title><section><div id="pane-side"><div role="row"><span aria-label="2 mensagens não lidas"></span></div></div><main></main></section>'}));
  await page.goto('https://web.whatsapp.com/');
  const counts = () => page.evaluate(() => window.reports.filter(e=>e.type==='unread').map(e=>e.count));
  await expect.poll(counts).toEqual([2]);
  const observed = await page.evaluate(async () => {
    window.observed=0;
    for (let i=0; i<1000; i++) document.querySelector('main').textContent = 'Message '+i;
    await Promise.resolve();
    return window.observed;
  });
  expect(observed).toEqual(0);
  await page.evaluate(() => document.querySelector('[aria-label]').setAttribute('aria-label','3 unread messages'));
  await expect.poll(counts).toEqual([2,3]);
  await page.evaluate(() => { document.title='(8) WhatsApp'; });
  await expect.poll(counts).toEqual([2,3,8]);
  await page.evaluate(() => {
    document.querySelector('#pane-side').remove();
    document.title='WhatsApp';
  });
  await expect.poll(counts).toEqual([2,3,8,0]);
  await page.evaluate(() => document.querySelector('section').insertAdjacentHTML('afterbegin','<div id="pane-side"><div role="row"><span data-testid="icon-unread-count">4</span></div></div>'));
  await expect.poll(counts).toEqual([2,3,8,0,4]);
  await page.evaluate(() => {
    const pane = document.querySelector('#pane-side');
    pane.outerHTML = pane.outerHTML.replace('>4<','>5<');
  });
  await expect.poll(counts).toEqual([2,3,8,0,4,5]);
});

test('a ponte ignora mudanças no CSS e no conteúdo antes da lista, inclusive quando o título é substituído', async ({ page }) => {
  await page.addInitScript(() => {
    window.events = [];
    window.__TAURI_INTERNALS__ = {invoke: async (_, args) => window.events.push(args.event)};
    const Observer = window.MutationObserver;
    window.MutationObserver = class extends Observer {
      constructor(fn) { super((records,o) => { window.records += records.length; fn(records,o); }); }
    };
  });
  await page.addInitScript(bridge);
  await page.route('https://web.whatsapp.com/**', route=>route.fulfill({
    contentType:'text/html; charset=utf-8',body:'<title>WhatsApp</title><style></style><main></main>'
  }));
  await page.goto('https://web.whatsapp.com/');
  const counts = () => page.evaluate(() => window.events.filter(e=>e.type==='unread').map(e=>e.count));
  await expect.poll(counts).toEqual([0]);
  const records = await page.evaluate(async () => {
    window.records = 0;
    const style = document.querySelector('style');
    const main = document.querySelector('main');
    for (let i=0; i<1000; i++) {
      style.textContent = 'main{--n:' + i + '}';
      main.textContent = String(i);
    }
    await Promise.resolve();
    return window.records;
  });
  expect(records).toBe(0);
  await page.evaluate(()=> {
    const n = new Notification('Mensagem de teste');
    n.onclick = () => document.querySelector('title').outerHTML='<title>(9) WhatsApp</title>';
    window.__multichat.click(n.token);
  });
  await expect.poll(counts).toEqual([0,9]);
  await page.evaluate(()=> {
    document.title = 'WhatsApp';
    document.body.insertAdjacentHTML('beforeend','<div id="pane-side"><div role="row"><span data-testid="icon-unread-count">4</span><span aria-label="4 unread"></span></div></div>');
  });
  await expect.poll(counts).toEqual([0,9,4]);
});

test('notificações mantêm ações e liberam referências ao clicar ou fechar', async ({ page }) => {
  await page.evaluate(() => {
    window.reports = [];
    window.__TAURI_INTERNALS__ = {invoke: async (_, args) => window.reports.push(args.event)};
    window.kept = [];
    const set = Map.prototype.set;
    Map.prototype.set = function (token, value) {
      if (token === '1' && Object.hasOwn(value||{}, 'title')) window.kept = this;
      return set.call(this, token, value);
    };
  });
  await page.addScriptTag({content:bridge});
  const events = await page.evaluate(() => {
    for (let i=0; i<140; i++) new Notification('Teste',{data:{bytes: new Uint8Array(4096)}});
    const result = [window.kept.size,[...window.kept.values()].filter(x=>x.instance).length];
    const item = new Notification('Contato',{data:{id:42}});
    const closed = new Notification('Fechada');
    closed.onclick = () => result.push('unexpected');
    closed.close();
    window.__multichat.click(closed.token);
    item.addEventListener('click', e => result.push(e.target.data.id));
    item.onclick = function () { result.push(this.data.id); };
    const token = item.token;
    window.__multichat.click(token);
    window.__multichat.click(token);
    item.onclose = () => result.push('closed');
    item.close();
    item.close();
    return [...result,window.kept.has(token),window.reports.filter(e=>e.type==='notification').length];
  });
  expect(events).toEqual([100,0,42,42,'closed',false,142]);
});

test('trocas e cliques de aviso reutilizam os avatares e preservam o perfil correto', async ({page}) => {
  await boot(page);
  await add(page, 'Pessoal');
  await add(page, 'Equipe');
  const result = await page.evaluate(async () => {
    const buttons = [...document.querySelectorAll('.account button:first-child')];
    const avatars = buttons.map(b => b.querySelector('.avatar'));
    for (let i = 0; i < 80; i++) await change('activate', {id: 'id' + i % 2});
    await change('click', {id: 'id0', token:'10'});
    return [buttons.every((b, i) => b.isConnected && b.querySelector('.avatar') === avatars[i]),
      ...buttons.map(b => b.getAttribute('aria-pressed'))];
  });
  expect(result).toEqual([true,'true','false']);
  await expect(page.locator('.account.current')).toContainText('Pessoal');
  await page.locator('#more').click();
  await expect(page.locator('#contents')).toContainText('Editar conta');
});

test('solta dados de notificações ao remover a última ação, cancelar ou expirar', async ({page}) => {
  await page.evaluate(() => {
    window.__TAURI_INTERNALS__ = { invoke: async () => {} };
    const set = Map.prototype.set;
    Map.prototype.set = function (token, value) {
      if (token === '1' && Object.hasOwn(value || {}, 'title')) window.kept = this;
      return set.call(this, token, value);
    };
  });
  await page.addScriptTag({content:bridge});
  const result = await page.evaluate(() => {
    const make = () => new Notification('Contato', {data: new Uint8Array(128 * 1024)});
    const count = () => [...window.kept.values()].filter(x=>x.instance).length;
    const listener = () => {};
    for (let i = 0; i < 150; i++) {
      const n = make();
      n.onclick = listener;
      n.onclick = null;
      n.addEventListener('click', listener);
      n.addEventListener('click', listener);
      n.removeEventListener('click', listener);
    }
    const counts = [count()];
    const item = make();
    const controller = new AbortController();
    item.addEventListener('click', listener, {signal: controller.signal});
    item.addEventListener('click', listener, true);
    item.removeEventListener('click', listener, {capture:true});
    counts.push(count());
    controller.abort();
    item.addEventListener('click', listener, {signal:controller.signal});
    counts.push(count());
    const removed = make();
    removed.onclick = listener;
    removed.addEventListener('click', listener);
    removed.removeEventListener('click', listener);
    counts.push(count());
    removed.onclick = null;
    counts.push(count());
    const old = make();
    old.addEventListener('click', listener, {signal:new AbortController().signal});
    for (let i = 0; i < 100; i++) new Notification('Outra');
    return [...counts, count(), window.kept.size];
  });
  expect(result).toEqual([0,1,0,1,0,0,100]);
});
