import assert from 'node:assert/strict';
import { existsSync } from 'node:fs';
import { join } from 'node:path';
import test from 'node:test';
import { host } from './host.mjs';

const titles = (s) => s.sections.map((x) => x.items.map((i) => i.title));
const actions = (panel) => panel.sections.flatMap((s) => s.items);

test('a list with sections, accessories, details and actions', async (t) => {
  const r = await host(
    t,
    `const { List, ActionPanel, Action, Color, Icon } = api;
    const Row = (p) => h(List.Item, { ...p, actions: h(ActionPanel, { title: 'Do' },
      h(Action, { title: 'Greet', onAction: () => api.showToast({ title: 'Hi ' + p.title }) }),
      h(ActionPanel.Section, { title: 'More' }, h(Action.CopyToClipboard, { content: p.title, shortcut: { modifiers: ['cmd', 'opt'], key: 'c' } }),
        h(ActionPanel.Submenu, { title: 'Sub', shortcut: { modifiers: ['ctrl'], key: 't' } }, h(Action, { title: 'Inner', style: Action.Style.Destructive })))) });
    module.exports.default = () => h(List, { isShowingDetail: true, navigationTitle: 'Boats', searchBarPlaceholder: 'Find a boat' },
      h(Row, { title: 'Loose', id: 'loose', icon: Icon.Star }),
      h(List.Section, { title: 'Harbour', subtitle: '2' },
        h(Row, { title: { value: 'Gull', tooltip: 'A bird' }, subtitle: 'white', keywords: ['bird'],
          accessories: [{ text: 'old' }, { tag: { value: 'new', color: Color.Red } }, { date: new Date(5000) }, {}, { icon: '⚓️', tooltip: 'Anchor' }],
          detail: h(List.Item.Detail, { markdown: '# Gull', metadata: h(List.Item.Detail.Metadata, null,
            h(List.Item.Detail.Metadata.Label, { title: 'Length', text: { value: '9 m', color: Color.Green } }),
            h(List.Item.Detail.Metadata.Separator), h(List.Item.Detail.Metadata.Link, { title: 'Site', text: 'gull', target: 'https://gull.example' }),
            h(List.Item.Detail.Metadata.TagList, { title: 'Tags' }, h(List.Item.Detail.Metadata.TagList.Item, { text: 'fast', color: '#fff' }))) }) }),
        false, null, [h(Row, { key: 1, title: 'Tern' })]),
      h(List.Section, { title: 'Empty' }));`,
    {},
    { toast: null },
  );
  const s = await r.screen();
  assert.equal(s.kind, 'list');
  assert.equal(s.title, 'Boats');
  assert.deepEqual(titles(s), [['Loose'], ['Gull', 'Tern']]);
  assert.deepEqual([s.sections[1].title, s.sections[1].subtitle], ['Harbour', '2']);
  assert.deepEqual([s.search.placeholder, s.search.filters, s.showsDetail], ['Find a boat', true, true]);
  const [loose] = s.sections[0].items;
  assert.deepEqual([loose.id, loose.icon], ['loose', { icon: 'star-16' }]);
  const gull = s.sections[1].items[0];
  assert.deepEqual([gull.tip, gull.subtitle, gull.keywords], ['A bird', 'white', ['bird']]);
  assert.deepEqual(gull.accessories, [
    { text: 'old' },
    { text: 'new', tag: true, colour: 'raycast-red' },
    { date: 5000 },
    { icon: { text: '⚓️' }, tip: 'Anchor' },
  ]);
  assert.deepEqual(gull.detail.metadata, [
    { kind: 'label', title: 'Length', text: '9 m', colour: 'raycast-green' },
    { kind: 'separator' },
    { kind: 'link', title: 'Site', text: 'gull', target: 'https://gull.example' },
    { kind: 'tags', title: 'Tags', tags: [{ text: 'fast', colour: '#fff' }] },
  ]);
  assert.equal(gull.actions.title, 'Do');
  const [greet, copy, sub] = actions(gull.actions);
  assert.deepEqual(copy.shortcut, { modifiers: ['ctrl', 'alt'], key: 'c' });
  assert.deepEqual(sub.shortcut, { modifiers: ['ctrl', 'alt'], key: 't' });
  assert.deepEqual([sub.submenu[0].items[0].title, sub.submenu[0].items[0].destructive], ['Inner', true]);
  r.run(greet.key);
  assert.deepEqual((await r.next('toast')).style, 'success');
  r.run(copy.key);
  assert.equal((await r.next('clipboard.copy')).concealed, false);
  assert.equal((await r.next('hud')).title, 'Copied to Clipboard');
});

test('only what changed is sent again', async (t) => {
  const r = await host(
    t,
    `const { List, ActionPanel, Action } = api;
    module.exports.default = () => { const [n, set] = React.useState(0);
      return h(List, null, Array.from({ length: 200 }, (_, i) => h(List.Item, { key: i, title: i === 7 ? 'Seven ' + n : 'Row ' + i,
        actions: i === 7 ? h(ActionPanel, null, h(Action, { title: 'Up', onAction: () => { set((n) => n + 1); set((n) => n + 1); } })) : undefined }))); };`,
  );
  const first = await r.screen();
  assert.equal(first.items.length, 200);
  r.run(actions(first.sections[0].items[7].actions)[0].key);
  const second = await r.screen();
  assert.deepEqual(second.items.map((i) => i.title), ['Seven 2']);
  assert.equal(second.sections[0].items.length, 200);
  r.tell('resend', {});
  assert.equal((await r.screen()).items.length, 200);
});

test('screens are pushed and popped, and keep their state', async (t) => {
  const r = await host(
    t,
    `const { List, Detail, ActionPanel, Action, useNavigation } = api;
    const Second = () => { const { pop } = useNavigation(); return h(Detail, { markdown: 'two', actions: h(ActionPanel, null, h(Action, { title: 'Back', onAction: pop })) }); };
    module.exports.default = () => { const [n, set] = React.useState('one');
      return h(List, { navigationTitle: n, actions: h(ActionPanel, null, h(Action.Push, { title: 'Go', target: h(Second), onPush: () => set('been'), onPop: () => api.showToast({ title: 'popped' }) })) }); };`,
  );
  const first = await r.screen();
  r.run(actions(first.actions)[0].key);
  const second = await r.screen((s) => s.depth === 1);
  assert.deepEqual([second.kind, second.detail.markdown], ['detail', 'two']);
  r.run(actions(second.actions)[0].key);
  const again = await r.screen((s) => s.depth === 0);
  assert.deepEqual([again.title, again.screen], ['been', first.screen]);
  assert.equal((await r.next('toast')).title, 'popped');
  r.run(actions(again.actions)[0].key);
  await r.screen((s) => s.depth === 1);
  r.tell('back', {});
  await r.screen((s) => s.depth === 0);
});

test('a form holds what is typed, follows its extension, and sends it all', async (t) => {
  const r = await host(
    t,
    `const { Form, ActionPanel, Action } = api;
    module.exports.default = () => { const [name, set] = React.useState('A'); const area = React.useRef();
      return h(Form, { enableDrafts: true, actions: h(ActionPanel, null, h(Action.SubmitForm, { onSubmit: (v) => console.log(JSON.stringify(v)) }), h(Action, { title: 'Reset', onAction: () => { area.current.reset(); area.current.focus(); } })) },
        h(Form.TextField, { id: 'name', title: 'Name', value: name, onChange: (v) => set(v.toUpperCase()), error: name ? undefined : 'Needed' }),
        h(Form.TextArea, { id: 'about', defaultValue: 'start', storeValue: true, ref: area }),
        h(Form.PasswordField, { id: 'secret', storeValue: true }), h(Form.Checkbox, { id: 'on', label: 'On' }), h(Form.Separator), h(Form.Description, { text: 'Words' }),
        h(Form.Dropdown, { id: 'pick' }, h(Form.Dropdown.Section, { title: 'S' }, h(Form.Dropdown.Item, { value: 'x', title: 'X' })), h(Form.Dropdown.Item, { value: 'y', title: 'Y' })),
        h(Form.TagPicker, { id: 'tags', defaultValue: ['a'] }, h(Form.TagPicker.Item, { value: 'a', title: 'A' })),
        h(Form.DatePicker, { id: 'when', type: Form.DatePicker.Type.Date }), h(Form.FilePicker, { id: 'files', allowMultipleSelection: false })); };`,
    { stored: { 'form about': 'kept' } },
  );
  let s = await r.screen();
  const by = (id) => s.fields.find((f) => f.id === id);
  assert.deepEqual(s.fields.map((f) => f.kind), ['text', 'area', 'password', 'checkbox', 'separator', 'description', 'dropdown', 'tags', 'date', 'files']);
  assert.deepEqual(['about', 'on', 'pick', 'tags', 'when', 'files'].map((id) => by(id).value), ['kept', false, 'x', ['a'], null, []]);
  assert.deepEqual([by('when').time, by('files').several], [false, false]);
  r.tell('change', { node: by('name').key, value: 'boat', seq: 4 });
  s = await r.screen((x) => x.fields[0].seq === 4);
  assert.equal(by('name').value, 'BOAT');
  // Both go to a file, where a password never belongs.
  const draft = (await r.next('draft')).values;
  assert.deepEqual([draft.name, 'secret' in draft], ['BOAT', false]);
  r.tell('change', { node: by('when').key, value: 86400000, seq: 1 });
  r.tell('change', { node: by('on').key, value: true, seq: 1 });
  const [submit, reset] = actions(s.actions);
  r.run(submit.key);
  assert.deepEqual(JSON.parse((await r.next('log')).text), {
    name: 'BOAT', about: 'kept', secret: '', on: true, pick: 'x', tags: ['a'], when: '1970-01-02T00:00:00.000Z', files: [],
  });
  assert.deepEqual(await r.next('store'), { key: 'form about', value: 'kept' });
  assert.equal(r.heard.find((m) => m.method === 'store'), undefined);
  r.run(reset.key);
  await r.next('form.focus');
  s = await r.screen((x) => x.fields[1].reset === 1);
  assert.equal(by('about').value, 'start');
});

test('a dropdown in the search bar tells where it stands and is kept', async (t) => {
  const source = `const { Grid } = api;
    module.exports.default = () => { const [v, set] = React.useState('none');
      return h(Grid, { columns: 4, navigationTitle: v, onSearchTextChange: () => {}, searchBarAccessory: h(Grid.Dropdown, { tooltip: 'Kind', storeValue: true, onChange: set },
        h(Grid.Dropdown.Item, { value: 'a', title: 'A' }), h(Grid.Dropdown.Item, { value: 'b', title: 'B' })) },
        h(Grid.Item, { content: { color: '#123456' } }), h(Grid.Item, { content: { value: 'https://x.example/a.png', tooltip: 'T' }, title: 'Pic' })); };`;
  const r = await host(t, source);
  const s = await r.screen((x) => x.title === 'a');
  assert.deepEqual([s.kind, s.shape.columns, s.search.filters, s.search.dropdown.value], ['grid', 4, false, 'a']);
  const [plain, pic] = s.sections[0].items;
  assert.deepEqual([plain.colour, pic.icon, pic.tip], ['#123456', { url: 'https://x.example/a.png' }, 'T']);
  r.tell('change', { node: s.search.dropdown.key, value: 'b' });
  assert.deepEqual(await r.next('store'), { key: 'dropdown ', value: 'b' });
  assert.equal((await r.screen((x) => x.title === 'b')).search.dropdown.value, 'b');
  const again = await host(t, source, { stored: { 'dropdown ': 'b' } });
  await again.screen((x) => x.title === 'b');
});

test('typing is told with its number, and the echo carries it', async (t) => {
  const r = await host(
    t,
    `module.exports.default = () => { const [q, set] = React.useState(''); return h(api.List, { searchText: q, onSearchTextChange: set, filtering: { keepSectionOrder: true } }); };`,
  );
  const s = await r.screen();
  assert.deepEqual([s.search.text, s.search.listens, s.search.filters, s.search.keepsOrder], ['', true, true, true]);
  r.tell('event', { node: s.key, prop: 'onSearchTextChange', args: ['ab'], seq: 9 });
  const n = await r.screen((x) => x.search.seq === 9);
  assert.equal(n.search.text, 'ab');
});

test('a command without a view runs and ends, or says why not', async (t) => {
  const r = await host(
    t,
    `module.exports.default = async (p) => { await api.LocalStorage.setItem('n', 5); console.log(p.arguments.who, p.fallbackText, api.environment.commandMode, await api.LocalStorage.getItem('n')); await api.showHUD('ok'); setInterval(() => {}, 1000); };`,
    { mode: 'no-view', arguments: { who: 'me' }, fallbackText: 'typed' },
    { 'storage.get': ({ key }) => (key === 'n' ? 5 : null) },
  );
  assert.equal((await r.next('log')).text, 'me typed no-view 5');
  await r.next('done');
  const bad = await host(t, `module.exports.default = async () => { await api.getSelectedText(); };`, { mode: 'no-view' }, { 'selection.text': new Error('Nothing is selected.') });
  const f = await bad.next('failed');
  assert.equal(f.message, 'Nothing is selected.');
  assert.match(f.stack, /command\.js/);
});

test('what goes wrong while drawing ends the command, and in a handler it does not', async (t) => {
  const bad = await host(t, `module.exports.default = () => { throw new Error('no boat'); };`);
  assert.equal((await bad.next('failed')).message, 'no boat');
  const missing = await host(t, `require('nowhere-to-be-found');`);
  assert.match((await missing.next('failed')).message, /nowhere-to-be-found/);
  const r = await host(
    t,
    `const { Detail, ActionPanel, Action } = api; module.exports.default = () => h(Detail, { markdown: 'x', actions: h(ActionPanel, null, h(Action, { title: 'A', onAction: async () => { throw new Error('later'); } })) });`,
  );
  const s = await r.screen();
  r.run(actions(s.actions)[0].key);
  assert.equal((await r.next('problem')).message, 'later');
});

test('a menu ends once it is loaded, and runs what was chosen', async (t) => {
  const source = `const { MenuBarExtra: M } = api;
    module.exports.default = () => { const [loading, set] = React.useState(true); React.useEffect(() => void setTimeout(() => set(false), 20), []);
      return h(M, { icon: api.Icon.Clock, title: '3', isLoading: loading }, h(M.Section, { title: 'Now' }, h(M.Item, { title: 'Gull', onAction: (e) => console.log('gull ' + e.type) }), h(M.Submenu, { title: 'More' }, h(M.Item, { title: 'Tern', onAction: () => console.log('tern') }))), h(M.Separator), h(M.Item, { title: 'Quiet' })); };`;
  const r = await host(t, source, { mode: 'menu-bar' });
  const s = await r.screen((x) => !x.loading);
  assert.deepEqual([s.title, s.icon, s.menu.length], ['3', { icon: 'clock-16' }, 2]);
  assert.equal(s.menu[1].items[1].enabled, false);
  await r.next('done');
  for (const [choice, said] of [[{ path: [0], title: 'Gull' }, 'gull left-click'], [{ path: [1, 0], title: 'Tern' }, 'tern']]) {
    const c = await host(t, source, { mode: 'menu-bar', choice });
    assert.equal((await c.next('log')).text, said);
    await c.next('done');
  }
  const gone = await host(t, source, { mode: 'menu-bar', choice: { path: [0], title: 'Else' } });
  assert.equal((await gone.next('done')).missed, true);
});

test('pictures of every sort', async (t) => {
  const r = await host(
    t,
    `const { List, Image, Color } = api; const fs = require('fs'); const a = api.environment.assetsPath;
    for (const f of ['a.png', 'a@dark.png', 'b.png']) fs.writeFileSync(a + '/' + f, '');
    const all = ['a.png', 'b.png', { light: 'a.png', dark: 'b.png' }, { source: 'b.png', mask: Image.Mask.Circle, tintColor: { light: '#000', dark: '#fff' } }, { fileIcon: '/x' },
      { source: 'gone.png', fallback: 'b.png' }, 'gone.png', '🐦', 'https://x.example/i.png', { source: { light: 'https://l.example', dark: 'https://d.example' } }];
    module.exports.default = () => h(List, null, all.map((icon, i) => h(List.Item, { key: i, title: '' + i, icon })));`,
  );
  const s = await r.screen();
  const a = (n) => ({ file: join(r.home, 'assets', n) });
  assert.deepEqual(s.sections[0].items.map((i) => i.icon), [
    { ...a('a.png'), dark: a('a@dark.png') },
    a('b.png'),
    { ...a('a.png'), dark: a('b.png') },
    { ...a('b.png'), tint: { light: '#000', dark: '#fff' }, mask: 'circle' },
    { of: '/x' },
    { ...a('b.png'), fallback: a('b.png') },
    undefined,
    { text: '🐦' },
    { url: 'https://x.example/i.png' },
    { url: 'https://l.example', dark: { url: 'https://d.example' } },
  ]);
});

test('the parts of a cache work on their own too', async (t) => {
  const r = await host(t, `module.exports.default = () => { const c = new api.Cache(); const { subscribe, set, get } = c; let n = 0; const stop = subscribe(() => n++); set('k', 'v'); stop(); set('k', 'w'); console.log(n, get('k')); };`, { mode: 'no-view' });
  assert.equal((await r.next('log')).text, '1 w');
});

test('the cache answers at once and stays', async (t) => {
  const r = await host(
    t,
    `const c = new api.Cache({ namespace: 'n', capacity: 40 }); const heard = []; c.subscribe((k, d) => heard.push([k, d]));
    module.exports.default = async () => { c.set('a', 'x'.repeat(30)); await new Promise((r) => setTimeout(r, 15)); c.set('b', 'y'.repeat(30)); console.log(JSON.stringify([c.has('a'), c.get('b').length, new api.Cache().has('b'), c.remove('b'), c.isEmpty, heard.length])); };`,
    { mode: 'no-view' },
  );
  assert.deepEqual(JSON.parse((await r.next('log')).text), [false, 30, false, true, true, 3]);
});

test('older names, the environment and what Raycast alone has', async (t) => {
  const r = await host(
    t,
    `module.exports.default = async () => { const out = [api.preferences.k.value, api.getPreferenceValues().k, api.environment.canAccess(api.AI), api.environment.theme, api.Color.Red, api.Keyboard.Shortcut.Common.Copy.key, typeof api.AI.Model.Anything,
      api.FormTagPickerItem === api.Form.TagPicker.Item, api.ActionPanel.Item === api.Action, api.unknown];
      try { await api.AI.ask('x'); } catch (e) { out.push(e.message); } await api.trash(['/a', new URL('file:///c:/b')]); await api.launchCommand({ name: 'other', type: 'background' }); console.log(JSON.stringify(out)); };`,
    { mode: 'no-view', preferences: { k: 'v' } },
  );
  assert.deepEqual((await r.next('trash')).paths.length, 2);
  assert.equal((await r.next('command.launch')).background, true);
  assert.deepEqual(JSON.parse((await r.next('log')).text), ['v', 'v', false, 'dark', 'raycast-red', 'c', 'string', true, true, null, "Raycast AI is a Raycast service, which Ajar doesn't have."]);
});

test('signing in with a browser, and its tokens', async (t) => {
  let kept;
  const r = await host(
    t,
    `const { OAuth } = api; module.exports.default = async () => { const c = new OAuth.PKCEClient({ redirectMethod: OAuth.RedirectMethod.Web, providerName: 'Harbour Hub', description: 'Sign in' });
      const q = await c.authorizationRequest({ endpoint: 'https://hub.example/authorize', clientId: 'id', scope: 'a b' }); const { authorizationCode } = await c.authorize(q);
      await c.setTokens({ access_token: authorizationCode, expires_in: 10 }); const k = await c.getTokens(); console.log(JSON.stringify([k.accessToken, k.isExpired(), k.updatedAt instanceof Date, c.providerId])); };`,
    { mode: 'no-view' },
    { 'oauth.authorize': 'the code', 'oauth.set': (p) => void (kept = p.tokens), 'oauth.get': () => kept },
  );
  const asked = new URL((await r.next('oauth.authorize')).url);
  assert.deepEqual([asked.searchParams.get('code_challenge_method'), asked.searchParams.get('scope'), asked.searchParams.get('redirect_uri')], ['S256', 'a b', 'https://raycast.com/redirect?packageName=Extension']);
  assert.deepEqual(JSON.parse((await r.next('log')).text), ['the code', true, true, 'harbour-hub']);
});

test('the host goes when the app does', async (t) => {
  const r = await host(t, `module.exports.default = () => h(api.Detail, { markdown: 'x' }); setInterval(() => {}, 100);`);
  await r.screen();
  assert.ok(existsSync(r.home));
});

test('sources in the newer module format change nothing for the built command', async (t) => {
  const r = await host(t, `require('node:fs'); module.exports.default = () => console.log('ran', typeof __dirname);`, { mode: 'no-view' }, {}, { 'package.json': '{ "type": "module" }' });
  assert.equal((await r.next('log')).text, 'ran string');
});

test('a part in Swift fails only when it is used', async (t) => {
  const r = await host(t, `const { measure } = require('swift:../../swift'); module.exports.default = async () => { console.log('before'); await measure(); };`, { mode: 'no-view' });
  assert.equal((await r.next('log')).text, 'before');
  assert.match((await r.next('failed')).message, /Swift and only runs on macOS/);
});
test('programs it starts never get between the host and the app', async (t) => {
  const r = await host(t, `const c = require('child_process'); const say = (n) => ['-e', "process.stdout.write('half a line " + n + "')"];
    module.exports.default = async () => {
      await new Promise((done) => c.spawn(process.execPath, say(1), { stdio: 'inherit' }).on('exit', done));
      c.spawnSync(process.execPath, say(2), { stdio: ['inherit', 1, 'pipe'] });
      console.log(c.execFileSync(process.execPath, say(3)).toString()); };`, { mode: 'no-view' });
  assert.equal((await r.next('log')).text, 'half a line 3');
  await r.next('done');
  assert.equal(r.stray.length, 0);
});
test('a program only a Mac has is named as one', async (t) => {
  const r = await host(t, `const { execFile } = require('child_process'); const run = require('util').promisify(execFile);
    module.exports.default = async () => { await run('osascript', ['-e', '1']).catch((e) => console.log(e.message)); await run('/usr/bin/osascript'); };`, { mode: 'no-view' });
  assert.match((await r.next('log')).text, /only macOS has/);
  assert.match((await r.next('failed')).message, /“osascript”, which only macOS has/);
});
