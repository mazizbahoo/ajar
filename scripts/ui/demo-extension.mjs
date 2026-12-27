// An extension of our own that uses every part of a screen, for the screenshots and the drive on Windows.
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const HEAD = `const React = require('react'); const h = React.createElement;
const { List, Grid, Detail, Form, ActionPanel, Action, Icon, Color, MenuBarExtra, Image, useNavigation, showToast, Toast } = require('@raycast/api');
`;
const boat = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect width="64" height="64" rx="14" fill="#1b6fa8"/><path d="M30 10v30H12z" fill="#fff"/><path d="M34 16v24h16z" fill="#cfe6f5"/><path d="M8 44h48c-3 8-8 11-14 11H22c-6 0-11-3-14-11z" fill="#ffd166"/></svg>`;
const wave = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 320 180"><rect width="320" height="180" fill="#0d3b5c"/><circle cx="246" cy="46" r="22" fill="#ffd166"/><path d="M0 120q40-26 80 0t80 0 80 0 80 0v60H0z" fill="#1b6fa8"/><path d="M0 142q40-20 80 0t80 0 80 0 80 0v38H0z" fill="#2b8cc9"/></svg>`;

const boats = `${HEAD}
const all = [
  ['Aurora', 'Ketch', 'At sea', Color.Blue, 14.2, '2026-05-02'], ['Borealis', 'Sloop', 'Moored', Color.Green, 9.8, '2026-04-18'],
  ['Calypso', 'Schooner', 'In repair', Color.Orange, 21.5, '2025-11-30'], ['Dorado', 'Cutter', 'Moored', Color.Green, 11.1, '2026-06-21'],
  ['Eider', 'Yawl', 'Overdue', Color.Red, 8.4, '2026-02-09'],
];
const facts = (b) => h(Detail.Metadata, null,
  h(Detail.Metadata.Label, { title: 'Rig', text: b[1], icon: Icon.Boat }),
  h(Detail.Metadata.TagList, { title: 'Status' }, h(Detail.Metadata.TagList.Item, { text: b[2], color: b[3] }), h(Detail.Metadata.TagList.Item, { text: 'Insured' })),
  h(Detail.Metadata.Separator), h(Detail.Metadata.Label, { title: 'Length', text: b[4] + ' m' }),
  h(Detail.Metadata.Link, { title: 'Register', text: 'Open entry', target: 'https://example.com/' + b[0] }));
const text = (b) => '# ' + b[0] + '\\n\\nA **' + b[1].toLowerCase() + '** of ' + b[4] + ' metres, with *a cedar hull* and a \`Volvo D1\` engine. See the [register](https://example.com/' + b[0] + ').\\n\\n' +
  '![Under way](wave.svg)\\n\\n## Before leaving\\n\\n- [x] Fuel and water\\n- [ ] Flares in date\\n- Lines stowed\\n\\n1. Check the forecast\\n2. Tell the harbour master\\n\\n' +
  '> Wind north-west, 4 to 5.\\n\\n| Tank | Level |\\n|:--|--:|\\n| Diesel | 80 % |\\n| Water | 45 % |\\n\\n\`\`\`js\\nconst eta = distance / speed;\\n\`\`\`\\n\\n---\\n\\n<b>No markup</b> gets through.';
function Boat({ b }) {
  return h(Detail, { markdown: text(b), navigationTitle: b[0], metadata: facts(b), actions: h(ActionPanel, null, h(Action.CopyToClipboard, { content: b[0] })) });
}
module.exports.default = function Boats() {
  const [open, setOpen] = React.useState(false);
  const [kind, setKind] = React.useState('all');
  const item = (b, i) => h(List.Item, {
    key: b[0], id: b[0], title: b[0], subtitle: b[1], icon: i % 2 ? { source: Icon.Boat, tintColor: b[3] } : i ? Icon.Anchor : 'boat.svg', keywords: [b[1]],
    accessories: open ? undefined : [{ icon: Icon.Person, tooltip: 'Crew of ' + (i + 2) }, { text: b[4] + ' m' }, { date: new Date(b[5] + 'T12:00:00') }, { tag: { value: b[2], color: b[3] } }],
    detail: h(List.Item.Detail, { markdown: text(b), metadata: facts(b) }),
    actions: h(ActionPanel, { title: b[0] },
      h(Action.Push, { title: 'Show Boat', icon: Icon.Eye, target: h(Boat, { b }) }), h(Action, { title: 'Toggle Details', icon: Icon.Sidebar, onAction: () => setOpen((o) => !o) }),
      h(ActionPanel.Section, { title: 'Harbour' },
        h(Action.CopyToClipboard, { title: 'Copy Name', content: b[0], shortcut: { modifiers: ['cmd'], key: 'd' } }),
        h(ActionPanel.Submenu, { title: 'Move to Berth', icon: Icon.Pin }, h(Action, { title: 'North Pier' }), h(Action, { title: 'South Pier' })),
        h(Action, { title: 'Radio', icon: Icon.Phone, onAction: () => showToast({ style: Toast.Style.Success, title: 'Called ' + b[0], message: 'Channel 72' }) }),
        h(Action, { title: 'Remove', icon: Icon.Trash, style: Action.Style.Destructive }))),
  });
  const shown = all.filter((b) => kind === 'all' || b[2] === kind);
  return h(List, { searchBarPlaceholder: 'Search boats…', isShowingDetail: open,
      searchBarAccessory: h(List.Dropdown, { tooltip: 'Status', onChange: setKind }, h(List.Dropdown.Item, { title: 'All Boats', value: 'all', icon: Icon.List }), h(List.Dropdown.Section, { title: 'Status' }, ...['At sea', 'Moored', 'In repair', 'Overdue'].map((v) => h(List.Dropdown.Item, { key: v, title: v, value: v })))) },
    h(List.EmptyView, { title: 'No Boats', description: 'Nothing here floats under that name.', icon: Icon.Boat }),
    h(List.Section, { title: 'In Harbour', subtitle: '3' }, ...shown.slice(0, 3).map(item)), h(List.Section, { title: 'Elsewhere' }, ...shown.slice(3).map((b, i) => item(b, i + 3))));
};`;
const flags = `${HEAD}
const icons = ['Anchor', 'Boat', 'Compass', 'Sun', 'Moon', 'Wind', 'Raindrop', 'Snowflake', 'Star', 'Heart', 'Bolt', 'Map'];
const colours = ['Blue', 'Green', 'Magenta', 'Orange', 'Purple', 'Red', 'Yellow'];
module.exports.default = () => h(Grid, { columns: 6, inset: Grid.Inset.Large, searchBarPlaceholder: 'Search signals…' },
  h(Grid.Section, { title: 'Signals' }, ...icons.map((n, i) => h(Grid.Item, { key: n, title: n, content: Icon[n] ? { source: Icon[n], tintColor: Color[colours[i % 7]] } : '⛵', actions: h(ActionPanel, null, h(Action, { title: 'Hoist' })) }))),
  h(Grid.Section, { title: 'Charts', columns: 3, aspectRatio: '16/9', fit: Grid.Fit.Fill, inset: Grid.Inset.Zero }, ...['North', 'South', 'Harbour'].map((n) => h(Grid.Item, { key: n, title: n + ' Chart', subtitle: '1:25 000', content: 'wave.svg' }))),
  h(Grid.Section, { title: 'Paints', columns: 8 }, ...colours.map((c) => h(Grid.Item, { key: c, content: { color: Color[c] } }))));`;
const log = `${HEAD}
module.exports.default = () => {
  const [error, setError] = React.useState('The name can’t be empty');
  return h(Form, { actions: h(ActionPanel, null, h(Action.SubmitForm, { title: 'Save Voyage', onSubmit: (v) => showToast({ title: 'Saved', message: JSON.stringify(v).slice(0, 60) }) }), h(Action, { title: 'Discard', style: Action.Style.Destructive })),
      searchBarAccessory: h(Form.LinkAccessory, { text: 'Read the guide', target: 'https://example.com/guide' }) },
    h(Form.Description, { title: 'Voyage', text: 'Every trip goes into the log.' }),
    h(Form.TextField, { id: 'name', title: 'Name', placeholder: 'Round the island', error, onChange: (v) => setError(v ? undefined : 'The name can’t be empty') }),
    h(Form.PasswordField, { id: 'code', title: 'Harbour code', placeholder: 'Four digits' }),
    h(Form.TextArea, { id: 'notes', title: 'Notes', placeholder: 'What happened?', info: 'Markdown is welcome.' }),
    h(Form.Separator),
    h(Form.Dropdown, { id: 'boat', title: 'Boat', defaultValue: 'b' }, h(Form.Dropdown.Item, { value: 'a', title: 'Aurora', icon: Icon.Boat }), h(Form.Dropdown.Item, { value: 'b', title: 'Borealis', icon: Icon.Boat })),
    h(Form.TagPicker, { id: 'crew', title: 'Crew', defaultValue: ['x', 'z'] }, h(Form.TagPicker.Item, { value: 'x', title: 'Mara', icon: Icon.Person }), h(Form.TagPicker.Item, { value: 'y', title: 'Ivo', icon: Icon.Person }), h(Form.TagPicker.Item, { value: 'z', title: 'Tess', icon: Icon.Person })),
    h(Form.DatePicker, { id: 'when', title: 'Left at', defaultValue: new Date(2026, 5, 1, 9, 30) }),
    h(Form.Checkbox, { id: 'night', title: 'Conditions', label: 'Sailed at night', defaultValue: true }),
    h(Form.FilePicker, { id: 'photos', title: 'Photos' }));
};`;
const broken = `${HEAD}module.exports.default = () => { throw new Error('The harbour master did not answer.'); };`;
const slow = `${HEAD}module.exports.default = () => h(List, { isLoading: true });`;
const radio = `${HEAD}module.exports.default = () => h(MenuBarExtra, { icon: Icon.Phone, title: '72' }, h(MenuBarExtra.Item, { title: 'Channel 72' }));`;

export function writeDemo(folder) {
  mkdirSync(join(folder, 'assets'), { recursive: true });
  const view = (name, title, description, more = {}) => ({ name, title, description, mode: 'view', ...more });
  writeFileSync(join(folder, 'package.json'), JSON.stringify({
    name: 'harbour', title: 'Harbour', author: 'ajar', description: 'Boats, signals and a log', icon: 'boat.svg',
    preferences: [{ name: 'station', type: 'textfield', title: 'Station', description: 'The harbour you sail from.', placeholder: 'West Bay', required: false }, { name: 'key', type: 'password', title: 'Register key', description: 'From your harbour office.', required: false }],
    commands: [
      view('boats', 'Search Boats', 'Every boat and where it is'), view('signals', 'Signals', 'Flags and charts'), view('log', 'Log Voyage', 'Writes a trip into the log'),
      view('find', 'Find Berth', 'Looks for a free one', { arguments: [{ name: 'length', type: 'text', placeholder: 'Length', required: true }, { name: 'code', type: 'password', placeholder: 'Code' }] }),
      view('broken', 'Call Harbour Master', 'Never answers'), view('slow', 'Wait for the Tide', 'Takes its time'),
      { name: 'radio', title: 'Radio', description: 'The channel in use', mode: 'menu-bar', interval: '10m' },
    ],
  }));
  for (const [name, source] of Object.entries({ boats, signals: flags, log, find: slow, broken, slow, radio })) writeFileSync(join(folder, `${name}.js`), source);
  writeFileSync(join(folder, 'assets', 'boat.svg'), boat);
  writeFileSync(join(folder, 'assets', 'wave.svg'), wave);
}
