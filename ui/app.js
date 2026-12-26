'use strict';

const $ = id => document.getElementById(id);
const services = {
  whatsapp: ['WhatsApp', 'whatsapp', '#078554'],
  teams: ['Microsoft Teams', 'microsoft-teams', '#5556ac'],
  telegram: ['Telegram', 'telegram', '#157ead'],
  discord: ['Discord', 'discord', '#5865e6'],
  slack: ['Slack', 'slack', '#56144e'],
  atpsuite: ['ATP Suite', null, '#1f47f5'],
  custom: ['Outro site', 'globe2', '#575a76']
};
const invoke = (name, payload) => window.__TAURI_INTERNALS__.invoke(name, payload);
const call = (action, args = {}) => invoke('control', { command: { action, ...args } });
const ai = (action, args = {}) => invoke('assistant', { task: { action, ...args } });
const update = (action, version) => invoke('update', { action, version });
const active = () => state.accounts.find(a => a.id === state.active);
let state, preferences, captured, dragged, toastTimer, previousRect;
let waitingLinks = [];
let generation = 0;
function element(tag, name, text) {
  const el = document.createElement(tag);
  if (name) el.className = name;
  if (text !== undefined) el.textContent = text;
  return el;
}
const icon = name => element('i', 'bi-' + name);
function button(text, glyph, handler, name) {
  const el = element('button', name);
  if (glyph) el.append(icon(glyph));
  el.append(text);
  el.type = 'button';
  el.onclick = handler;
  return el;
}
function message(text) {
  clearTimeout(toastTimer);
  $('toast').textContent = text;
  const wasHidden = $('toast').hidden;
  $('toast').hidden = false;
  if (wasHidden && state?.narrowShell) layout();
  toastTimer = setTimeout(() => { $('toast').hidden = true; layout(); }, 6000);
}
function fail(err) {
  const text = err?.message || String(err);
  if ($('modal').open) {
    $('error').textContent = text;
    $('error').hidden = false;
  } else message(text);
}
window.addEventListener('unhandledrejection', event => { event.preventDefault(); fail(event.reason); });
function avatar(service, data) {
  const el = element('span', 'avatar');
  el.style.setProperty('--brand', services[service][2]);
  if (data || service === 'atpsuite') {
    const image = element('img');
    image.alt = '';
    image.src = data || 'atp-suite.svg';
    el.append(image);
  } else el.append(icon(services[service][1]));
  return el;
}
function layout() {
  if (!state) return;
  const box = $('viewport').getBoundingClientRect();
  const narrow = !!(state.narrowShell && state.active && state.collapsed && !$('modal').open
    && $('assistant').hidden && $('toast').hidden);
  // With a sidebar-only shell, the OS window determines the account width.
  const rect = state.active && !$('modal').open && (narrow || box.width > 0) && box.height > 0
    ? [box.left, box.top, narrow ? 1 : box.width, box.height].map(Math.round) : null;
  const key = JSON.stringify([rect, narrow]);
  if (previousRect === key) return;
  previousRect = key;
  call('layout', { rect, narrow }).catch(error => { previousRect = undefined; fail(error); });
}
new ResizeObserver(layout).observe($('viewport'));
addEventListener('resize', () => {
  if (state && !$('assistant').hidden) document.body.classList.toggle('compact', state.collapsed || innerWidth < 1100);
  layout();
});
function dialog(title, content) {
  $('heading').textContent = title;
  $('contents').replaceChildren(content);
  $('contents').scrollTop = 0;
  $('error').hidden = true;
  if (!$('modal').open) $('modal').showModal();
  layout();
}
function dismiss() { $('modal').close(); }
$('dismiss').onclick = dismiss;
$('modal').onclose = () => {
  // The close event is queued. A subsequent deep link may already have opened a new dialog.
  if ($('modal').open) return;
  $('contents').replaceChildren();
  layout();
  nextLink();
};
function confirmAction(title, text, label, handler) {
  const box = element('div', 'stack');
  const proceed = button(label, '', async () => {
    proceed.disabled = true;
    try { await handler(); dismiss(); } finally { proceed.disabled = false; }
  }, 'primary');
  box.append(element('p', '', text), proceed);
  dialog(title, box);
}
function updateUnread(id, count) {
  const index = state.accounts.findIndex(a => a.id === id);
  const open = $('accountList').children[index]?.firstElementChild;
  if (!open) return;
  state.unread[id] = count;
  const badge = open.querySelector('.badge');
  if (!count) return badge?.remove();
  const text = count > 99 ? '99+' : String(count);
  if (!badge) open.insertBefore(element('span', 'badge', text), open.querySelector('kbd'));
  else if (badge.textContent !== text) badge.textContent = text;
}
function renderAccounts() {
  $('accountList').replaceChildren();
  state.accounts.forEach((a, index) => {
    const loaded = state.loaded.includes(a.id);
    const row = element('div', 'account' + (state.active === a.id ? ' current' : ''));
    const open = button('', '', () => change('activate', { id: a.id }));
    open.setAttribute('aria-label', a.name);
    open.setAttribute('aria-pressed', String(a.id === state.active));
    open.title = a.name + (loaded ? '' : ' · Em repouso');
    const name = element('span', 'names');
    const detail = element('small', '', loaded ? services[a.service][0] : 'Em repouso');
    if (!a.notifications) detail.prepend(icon('bell-slash'));
    if (!loaded) detail.prepend(icon('cloud-moon'));
    name.append(element('b', '', a.name), detail);
    open.append(avatar(a.service, a.avatar), name);
    const count = state.unread[a.id] || 0;
    if (count) open.append(element('span', 'badge', count > 99 ? '99+' : count));
    if (index < 9) open.append(element('kbd', '', index + 1));
    const options = button('', 'three-dots-vertical', () => accountActions(a));
    options.setAttribute('aria-label', 'Opções de ' + a.name);
    row.append(open, options);
    row.oncontextmenu = e => { e.preventDefault(); accountActions(a); };
    row.draggable = true;
    row.ondragstart = e => { dragged = a.id; e.dataTransfer.setData('text/plain', a.id); };
    row.ondragover = e => { if (dragged) { e.preventDefault(); row.classList.add('over'); } };
    row.ondragleave = () => row.classList.remove('over');
    row.ondragend = () => { dragged = null; };
    row.ondrop = e => {
      e.preventDefault();
      row.classList.remove('over');
      if (!dragged || dragged === a.id) return;
      move(dragged, index);
      dragged = null;
    };
    $('accountList').append(row);
  });
}
function move(id, target) {
  const ids = state.accounts.map(a => a.id);
  if (!ids.includes(id)) return;
  ids.splice(ids.indexOf(id), 1);
  ids.splice(target, 0, id);
  return change('order', { ids });
}
function render(data) {
  // The native switch response shares the existing profiles and avatars.
  const previous = state;
  const loaded = new Set(data.loaded);
  const reuseRows = state && state.accounts === data.accounts &&
    state.loaded.length === loaded.size && state.loaded.every(id => loaded.has(id));
  if (state?.active !== data.active) {
    clearDraft();
    $('assistant').hidden = true;
  }
  state = data;
  $('startup').hidden = true;
  document.documentElement.classList.toggle('dark', data.dark);
  const compact = data.collapsed || (!$('assistant').hidden && innerWidth < 1100);
  document.body.classList.toggle('compact', compact);
  $('theme').replaceChildren(icon(data.dark ? 'sun' : 'moon-stars'), element('span', '', data.dark ? 'Tema claro' : 'Tema escuro'));
  $('welcome').hidden = !!data.accounts.length;
  $('import').hidden = !data.legacy;
  $('sleepAll').hidden = !data.loaded.length;
  $('idle').hidden = !data.accounts.length || !!data.active;
  $('viewport').hidden = $('toolbar').hidden = !data.active;
  const a = active();
  $('atpLogin').hidden = !data.atpLogin || a?.service !== 'atpsuite';
  if (a) {
    $('title').textContent = a.name;
    $('mute').replaceChildren(icon(a.notifications ? 'bell' : 'bell-slash'));
    $('mute').title = a.notifications ? 'Silenciar notificações' : 'Ativar notificações';
    $('ai').hidden = a.service !== 'whatsapp';
  }
  if (reuseRows) {
    const rows = $('accountList').children;
    state.accounts.forEach(({id}, index) => {
      const selected = id === state.active;
      if (selected !== (id === previous.active)) {
        rows[index].classList.toggle('current', selected);
        rows[index].firstElementChild.setAttribute('aria-pressed', String(selected));
      }
      if (previous.unread[id] !== state.unread[id]) updateUnread(id, state.unread[id] || 0);
    });
  } else renderAccounts();
  layout();
}
async function change(action, args) {
  try {
    const data = await call(action, args);
    if (!data.selection) return render(data);
    // An OS click may arrive before boot or just after an account was added.
    if (!state?.accounts.some(a => a.id === data.selection.active)) return render(await call('state'));
    render({ ...state, ...data.selection });
  } catch (error) {
    render(await call('state'));
    throw error;
  }
}
function preference(changes) {
  return change('preferences', { collapsed: state.collapsed, dark: state.dark, tray: state.tray, ...changes });
}
function accountActions(a) {
  const id = a.id;
  const list = element('div', 'actions');
  const action = (label, glyph, handler) => list.append(button(label, glyph, async () => { await handler(); dismiss(); }));
  if (state.active === id && !$('atpLogin').hidden && !$('atpLogin').disabled) {
    list.append(button('Entrar pelo navegador', 'key', () => { dismiss(); $('atpLogin').click(); }));
  }
  list.append(button('Editar conta', 'pencil', () => accountForm(a.service, a)));
  action(a.notifications ? 'Silenciar notificações' : 'Ativar notificações', 'bell', () => change('mute', { id }));
  if (state.loaded.includes(id)) {
    action('Recarregar', 'arrow-clockwise', () => change('reload', { id }));
    action('Hibernar agora', 'cloud-moon', () => change('suspend', { id }));
  } else action('Abrir conta', 'arrow-up-right', () => change('activate', { id }));
  const pos = state.accounts.findIndex(item => item.id === id);
  if (pos > 0) action('Mover para cima', 'arrow-up', () => move(id, pos - 1));
  if (pos < state.accounts.length - 1) action('Mover para baixo', 'arrow-down', () => move(id, pos + 1));
  list.append(button('Remover conta', 'trash', () => confirmAction('Remover ' + a.name + '?',
    'A sessão e os dados locais deste perfil serão apagados. A conta no serviço continuará existindo.',
    'Remover conta', () => change('remove', { id })), 'danger'));
  dialog(a.name, list);
}
async function square(file) {
  if (!file || !['image/jpeg','image/png','image/webp','image/gif'].includes(file.type) || file.size > 5242880) {
    throw Error('Escolha um arquivo PNG, JPEG, WebP ou GIF de até 5 MB.');
  }
  const img = new Image();
  const url = URL.createObjectURL(file);
  try {
    img.src = url;
    await img.decode();
    const size = Math.min(img.width, img.height);
    const canvas = document.createElement('canvas');
    canvas.width = canvas.height = 128;
    canvas.getContext('2d').drawImage(img, (img.width - size) / 2, (img.height - size) / 2, size, size, 0, 0, 128, 128);
    return canvas.toDataURL('image/png');
  } finally { URL.revokeObjectURL(url); }
}
function accountForm(service = 'whatsapp', existing, pendingLink) {
  const form = $('accountForm').content.firstElementChild.cloneNode(true);
  dialog(existing ? 'Editar conta' : 'Adicionar conta', form);
  let picture = existing?.avatar || null;
  const draw = () => {
    $('avatar').replaceChildren(avatar($('service').value, picture));
    $('clear').hidden = !picture;
  };
  $('choose').onclick = $('avatar').onclick = () => $('photo').click();
  $('photo').onchange = async event => {
    const file = event.target.files[0];
    if (!file) return;
    picture = await square(file);
    if (form.isConnected) draw();
  };
  $('clear').onclick = () => { picture = null; $('photo').value = ''; draw(); };
  for (const [value, [label]] of Object.entries(services)) $('service').add(new Option(label, value));
  $('service').value = service;
  $('service').disabled = !!existing || !!pendingLink;
  $('address').disabled = !!existing;
  $('address').value = existing?.url || '';
  let lastName = '';
  $('service').onchange = () => {
    const name = services[$('service').value][0];
    const custom = $('service').value === 'custom';
    $('addressLabel').hidden = !custom;
    $('address').required = custom;
    if (!existing && (!$('name').value || $('name').value === lastName)) $('name').value = custom ? '' : name;
    lastName = name;
    draw();
  };
  $('service').onchange();
  if (existing) $('name').value = existing.name;
  $('notify').checked = existing?.notifications ?? true;
  const minutes = existing?.minutes ?? state.defaultMinutes;
  $('autoSleep').checked = minutes > 0;
  $('minutes').value = minutes || 60;
  $('autoSleep').onchange = () => { $('minutes').disabled = $('minutesLabel').hidden = !$('autoSleep').checked; };
  $('autoSleep').onchange();
  $('name').select();
  form.onsubmit = async event => {
    event.preventDefault();
    const save = $('save');
    save.disabled = true;
    try {
      const service = $('service').value;
      const account = {
        id: existing?.id || '00000000-0000-0000-0000-000000000000',
        name: $('name').value, service, notifications: $('notify').checked,
        minutes: $('autoSleep').checked ? Number($('minutes').value) : 0,
        url: service === 'custom' ? $('address').value.trim() : 'about:blank',
        avatar: picture
      };
      await change('save', { create: !existing, account });
      if (pendingLink) await change('follow', { id: state.active, raw: pendingLink, remember: false });
      dismiss();
    } finally { save.disabled = false; }
  };
}
for (const [service, [title]] of Object.entries(services)) {
  const item = button(title, '', () => accountForm(service));
  item.prepend(avatar(service));
  item.append(icon('chevron-right'));
  $('services').append(item);
}
$('import').onclick = () => confirmAction('Importar contas?', 'Vamos copiar os nomes, a ordem, as imagens, os perfis de resposta e as preferências locais. Faça login de novo nos serviços e configure o gateway. A instalação anterior será preservada.', 'Importar cadastros', () => change('import'));
$('add').onclick = () => accountForm();
$('atpLogin').onclick = async () => {
  const login = $('atpLogin');
  const id = state.active;
  if (login.disabled || login.hidden || active()?.service !== 'atpsuite') return;
  function busy(pending) {
    const text = pending ? 'Aguardando autorização' : 'Entrar pelo navegador';
    login.disabled = pending;
    login.title = text;
    login.setAttribute('aria-label', text);
    login.replaceChildren(icon(pending ? 'hourglass-split' : 'key'), element('span', '', text));
  }
  busy(true);
  try {
    await invoke('atp_login', { id });
  } catch (error) {
    if (state.active !== id) return;
    if ($('modal').open) return fail(error);
    dialog('Entrar no ATP Suite', element('p', '', error?.message || String(error)));
  } finally {
    busy(false);
  }
};
$('more').onclick = () => accountActions(active());
$('mute').onclick = () => change('mute', { id: state.active });
$('reload').onclick = () => change('reload', { id: state.active });
$('resume').onclick = () => change('activate', { id: state.accounts[0].id });
$('sleepAll').onclick = () => change('suspendAll');
$('theme').onclick = () => preference({ dark: !state.dark });
$('collapse').onclick = () => preference({ collapsed: !state.collapsed });

function clearDraft() {
  generation++;
  captured = null;
  $('draft').value = $('instruction').value = $('aiStatus').textContent = '';
  $('insert').disabled = true;
  $('generate').disabled = false;
  $('web').checked = false;
}
async function loadPreferences() {
  preferences = await ai('settings');
  $('profile').replaceChildren(new Option('Usar perfil da conversa', ''));
  for (const p of preferences.profiles) $('profile').add(new Option(p.name, p.id));
  const gateway = preferences.gateway;
  $('web').disabled = !gateway.webSearchCapable || gateway.apiMode !== 'responses';
  if ($('web').disabled) $('web').checked = false;
  $('disclosure').textContent = 'Ao gerar, até 30 mensagens visíveis e o título da conversa serão enviados a ' + new URL(gateway.baseUrl).hostname + '.';
}
async function configure() {
  await loadPreferences();
  const form = $('aiForm').content.firstElementChild.cloneNode(true);
  dialog('Gateway e perfis', form);
  const g = preferences.gateway;
  $('gateway').value = g.name;
  $('base').value = g.baseUrl;
  $('model').value = g.model;
  $('apiMode').value = g.apiMode;
  $('capable').checked = g.webSearchCapable;
  $('headers').value = JSON.stringify(g.extraHeaders, null, 2);
  $('secret').placeholder = preferences.hasKey ? 'Chave salva no cofre' : 'Insira a chave';
  $('forget').disabled = !preferences.hasKey;
  $('forget').onchange = () => { $('secret').disabled = $('forget').checked; };
  function gateway() {
    let extraHeaders;
    try { extraHeaders = JSON.parse($('headers').value.trim() || '{}'); } catch { throw Error('Confira o JSON dos cabeçalhos.'); }
    return { name: $('gateway').value, baseUrl: $('base').value, model: $('model').value, apiMode: $('apiMode').value, webSearchCapable: $('capable').checked, extraHeaders };
  }
  $('testGateway').onclick = async event => {
    const target = event.currentTarget;
    const result = $('gatewayResult');
    target.disabled = true;
    result.textContent = 'Testando…';
    try {
      await ai('test', { gateway: gateway(), apiKey: $('secret').value });
      result.textContent = 'Conexão confirmada.';
    } catch (e) { result.textContent = String(e); } finally { target.disabled = false; }
  };
  function readProfiles() {
    return [...$('profiles').children].map(row => ({ id: row.dataset.id, name: row.querySelector('input').value, systemPrompt: row.querySelector('textarea').value }));
  }
  function choices() {
    const current = $('defaultProfile').value;
    $('defaultProfile').replaceChildren(...readProfiles().map(p => new Option(p.name, p.id)));
    if (readProfiles().some(p => p.id === current)) $('defaultProfile').value = current;
  }
  function addProfile(p) {
    const row = element('div', 'stack');
    row.dataset.id = p.id;
    const input = element('input');
    input.value = p.name;
    input.maxLength = 80;
    input.required = true;
    input.setAttribute('aria-label', 'Nome do perfil');
    input.oninput = choices;
    const prompt = element('textarea');
    prompt.value = p.systemPrompt;
    prompt.maxLength = 8000;
    prompt.required = true;
    prompt.setAttribute('aria-label', 'Instruções do perfil');
    const remove = button('', 'trash', () => {
      if ($('profiles').children.length <= 1) return fail('Mantenha ao menos um perfil.');
      row.remove();
      choices();
    }, 'danger');
    remove.setAttribute('aria-label', 'Remover perfil');
    const line = element('div', 'row');
    line.append(input, remove);
    row.append(line, prompt);
    $('profiles').append(row);
    choices();
  }
  preferences.profiles.forEach(addProfile);
  $('defaultProfile').value = preferences.defaultProfile;
  $('newProfile').onclick = () => addProfile({ id: crypto.randomUUID(), name: 'Novo perfil', systemPrompt: '' });
  form.onsubmit = async e => {
    e.preventDefault();
    const submit = form.querySelector('button[type=submit]');
    submit.disabled = true;
    try {
      await ai('save', { gateway: gateway(), apiKey: $('secret').value, forget: $('forget').checked, profiles: readProfiles(), defaultProfile: $('defaultProfile').value });
      dismiss();
      await loadPreferences();
      message('Preferências salvas.');
    } finally { submit.disabled = false; }
  };
}
$('configure').onclick = configure;
$('ai').onclick = async () => {
  if (active()?.service !== 'whatsapp') return;
  $('assistant').hidden = !$('assistant').hidden;
  render(state);
  if (!$('assistant').hidden) await loadPreferences();
};
$('closeAi').onclick = () => { $('assistant').hidden = true; render(state); };
$('generate').onclick = async () => {
  const request = ++generation;
  $('generate').disabled = $('insert').disabled = true;
  captured = null;
  $('aiStatus').textContent = 'Gerando sugestão…';
  try {
    const result = await ai('generate', { id: state.active, profile: $('profile').value || null, instruction: $('instruction').value, web: $('web').checked });
    if (request !== generation || state.active !== result.id) return;
    captured = result;
    $('aiStatus').textContent = 'Conversa com ' + result.title + ' · ' + preferences.profiles.find(p => p.id === result.profile)?.name;
    $('draft').value = result.draft;
    $('insert').disabled = false;
  } catch (error) { if (request === generation) $('aiStatus').textContent = String(error); }
  finally { if (request === generation) $('generate').disabled = false; }
};
$('insert').onclick = async () => {
  if (!captured || captured.id !== state.active) return;
  await ai('insert', { id: captured.id, conversationId: captured.conversationId, draft: $('draft').value });
  $('insert').disabled = true;
  $('aiStatus').textContent = 'Rascunho inserido. Revise antes de enviar.';
};
$('copy').onclick = async () => {
  try { await navigator.clipboard.writeText($('draft').value); } catch {
    $('draft').select();
    if (!document.execCommand('copy')) return fail('Selecione o texto para copiar.');
  }
  $('aiStatus').textContent = 'Copiado.';
};

async function news(all = false) {
  const { releases } = await call('news');
  const stack = element('div', 'stack');
  const rows = [];
  for (const release of releases) {
    if (!all && release.version === state.seen) break;
    if (!release.draft) rows.push(release);
  }
  for (const release of all ? rows : rows.slice(0, 3)) {
    stack.append(element('h3', '', release.title));
    for (const item of release.highlights) {
      const block = element('div');
      block.append(element('b', '', item.title), element('p', '', item.body));
      for (const line of item.bullets || []) block.append(element('p', '', '• ' + line));
      if (item.keys?.length) block.append(element('p', '', item.keys.join(' + ')));
      stack.append(block);
    }
  }
  dialog('Novidades', stack);
  if (!all) await change('seen');
}
async function checkUpdates(silent) {
  try {
    if (!silent) message('Consultando atualizações…');
    const result = await update('check');
    if (!result) { if (!silent) message('O MultiChat está atualizado.'); return; }
    if (silent && ($('modal').open || localStorage.dismissed === result.version)) return;
    confirmAction('MultiChat ' + result.version, result.signed ?
      'A atualização será verificada e instalada. O MultiChat vai reiniciar.' :
      'Há uma nova versão disponível na página de downloads do projeto.',
      result.signed ? 'Instalar e reiniciar' : 'Abrir downloads',
      () => update(result.signed ? 'install' : 'download', result.version));
    if (silent) localStorage.dismissed = result.version;
  } catch (e) { if (!silent) fail(e); }
}
$('settings').onclick = () => {
  const list = element('div', 'actions');
  const tray = element('input');
  tray.type = 'checkbox';
  tray.checked = state.tray;
  tray.onchange = async () => { try { await preference({ tray: tray.checked }); } finally { tray.checked = state.tray; } };
  const label = element('label', 'switch');
  label.append(tray, 'Manter na bandeja ao fechar');
  const stack = element('div', 'stack');
  list.append(
    button('Gateway e perfis de IA', 'stars', configure),
    button('Novidades', 'gift', () => news(true)),
    button('Verificar atualizações', 'arrow-clockwise', () => { dismiss(); checkUpdates(false); }),
    button('Página do projeto', 'box-arrow-up-right', () => update('help')),
    button('Relatar problema', 'chat-square-dots', () => update('issues'))
  );
  if (state.cleanup) list.append(button('Concluir exclusão de perfis', 'trash', async () => { await change('cleanup'); dismiss(); }));
  stack.append(label, list, element('p', '', 'MultiChat ' + state.version + ' · Rust + Tauri'));
  dialog('Preferências', stack);
};
let handlingLink = false;
async function nextLink() {
  if (handlingLink || !state || $('modal').open || !waitingLinks.length) return;
  handlingLink = true;
  try {
    const raw = waitingLinks.shift();
    const { ids, service } = await call('link', { raw });
    const preferred = state.preferred[service];
    if (!ids.length) {
      accountForm(service, null, raw);
      $('heading').textContent = 'Adicionar conta para abrir o link';
      return;
    }
    if (ids.length === 1 || ids.includes(preferred)) {
      await change('follow', { id: ids.includes(preferred) ? preferred : ids[0], raw, remember: false });
    } else {
      const stack = element('div', 'stack');
      const remember = element('input');
      remember.type = 'checkbox';
      const label = element('label', 'switch');
      label.append(remember, 'Lembrar escolha');
      for (const a of state.accounts.filter(a => ids.includes(a.id))) stack.append(button(a.name, services[a.service][1], async () => {
        await change('follow', { id: a.id, raw, remember: remember.checked });
        dismiss();
      }, 'outlined'));
      stack.append(label);
      dialog('Abrir link em qual conta?', stack);
    }
  } finally {
    handlingLink = false;
    if (!$('modal').open && waitingLinks.length) nextLink();
  }
}
function hints(show) { document.body.classList.toggle('hints', show); }
for (const type of ['keydown', 'keyup']) addEventListener(type, e => {
  if (['Meta', 'Control'].includes(e.key)) hints(type === 'keydown');
});
addEventListener('blur', () => hints(false));
function menu(action) {
  if (!state || $('modal').open) return;
  const shortcuts = { add: 'add', reload: 'reload', sidebar: 'collapse', settings: 'settings', assistant: 'ai', sleep: 'sleepAll' };
  if (Object.hasOwn(shortcuts, action)) {
    const target = $(shortcuts[action]);
    if (action !== 'reload' || state.active) target.click();
  } else if (action === 'check') checkUpdates(false);
  else if (action === 'news') news(true);
  else if (action === 'help' || action === 'issues') update(action);
  else {
    const accounts = state.accounts;
    const current = accounts.findIndex(a => a.id === state.active);
    let slot = Number(action.split('-')[1]) - 1;
    if (action === 'next') slot = (current + 1) % accounts.length;
    if (action === 'previous') slot = (Math.max(0, current) + accounts.length - 1) % accounts.length;
    if (accounts[slot]) change('activate', { id: accounts[slot].id });
  }
}
window.multichatEvent = (type, data) => {
  switch (type) {
    case 'resize': previousRect = undefined; layout(); break;
    case 'unread':
      if (state) updateUnread(data.id, data.count);
      break;
    case 'menu': menu(data); break;
    case 'refresh': change('state'); break;
    case 'error': fail(data); break;
    case 'click': change('click', data); break;
    case 'hints': hints(data); break;
    case 'link': waitingLinks.push(data.url); nextLink(); break;
  }
};
async function boot() {
  const initial = await call('init');
  render(initial);
  if (initial.preview || initial.reset || initial.seen !== initial.version) await news(initial.preview || initial.reset);
  waitingLinks.push(...initial.links.map(link => link.url));
  await nextLink();
  if (!initial.preview) setTimeout(() => checkUpdates(true), 8000);
}
boot().catch(e => { $('startup').textContent = 'Falha ao abrir o MultiChat. ' + String(e); fail(e); });
