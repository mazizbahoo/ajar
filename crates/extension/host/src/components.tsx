// The components of `@raycast/api`. Each becomes one plain node, which `serialize.ts` reads.
import {
  createElement,
  forwardRef,
  useEffect,
  useImperativeHandle,
  useLayoutEffect,
  useRef,
  useState,
  type FunctionComponent,
  type ReactNode,
} from 'react';
import * as api from './calls';
import { tell } from './wire';
import { launch } from './launch';
import icons from './icons.json';
import { useNavigation } from './navigation';
import { ordered, valueOf, valuesOf } from './serialize';
import { spoil, type Node } from './reconciler';
import { Common } from './shortcut';

type Props = Record<string, any>;
const { Clipboard } = api;
const Icon = icons as Record<string, string>;

/** Elements an extension passes as a prop are drawn like children, under the prop's name. */
const slot = (name: string, content: ReactNode) => (content ? createElement('slot', { key: `slot ${name}`, name }, content) : null);
function made(type: string, name: string, slots: string[] = []): FunctionComponent<Props> {
  const Made = (props: Props) => {
    const { children, ...rest } = props;
    return createElement(type, rest, children, ...slots.map((s) => slot(s, props[s])));
  };
  Made.displayName = name;
  return Made;
}
const up = (n: Node | undefined, ...types: string[]) => {
  while (n && !types.includes(n.type)) n = n.parent;
  return n;
};

// ---- Actions

type Run = (n: Node) => unknown;
const act = (name: string, take: (props: Props) => { run?: Run } & Props) => {
  const Act = (props: Props) => {
    const { run, ...rest } = take(props);
    const { title, icon, style, shortcut } = props;
    return createElement('action', { title, icon, style, shortcut, ...rest, run });
  };
  Act.displayName = name;
  return Act as FunctionComponent<Props>;
};
enum ActionStyle {
  Regular = 'regular',
  Destructive = 'destructive',
}
enum DateType {
  Date = 'date',
  DateTime = 'date_time',
}
const isFullDay = (d?: Date | null) => !!d && !(d.getHours() || d.getMinutes() || d.getSeconds() || d.getMilliseconds());

const Plain = act('Action', (p) => ({ run: p.onAction }));
const CopyToClipboard = act('Action.CopyToClipboard', (p) => ({
  title: p.title ?? 'Copy to Clipboard',
  icon: p.icon ?? Icon.CopyClipboard,
  run: async () => {
    await Clipboard.copy(p.content, { concealed: p.concealed, transient: p.transient });
    p.onCopy?.(p.content);
    await api.showHUD('Copied to Clipboard');
  },
}));
const Paste = act('Action.Paste', (p) => ({
  title: p.title ?? 'Paste',
  icon: p.icon ?? Icon.Clipboard,
  run: async () => {
    await Clipboard.paste(p.content);
    p.onPaste?.(p.content);
  },
}));
const Open = act('Action.Open', (p) => ({
  icon: p.icon ?? Icon.Finder,
  run: async () => {
    await api.open(p.target, p.application);
    p.onOpen?.(p.target);
    await api.closeMainWindow();
  },
}));
const OpenInBrowser = act('Action.OpenInBrowser', (p) => ({
  title: p.title ?? 'Open in Browser',
  icon: p.icon ?? Icon.Globe,
  run: async () => {
    await api.open(p.url);
    p.onOpen?.(p.url);
    await api.closeMainWindow();
  },
}));
const ShowInFinder = act('Action.ShowInFinder', (p) => ({
  title: p.title ?? 'Show in File Explorer',
  icon: p.icon ?? Icon.Finder,
  run: async () => {
    await api.showInFinder(p.path);
    p.onShow?.(p.path);
    await api.closeMainWindow();
  },
}));
const Trash = act('Action.Trash', (p) => ({
  title: p.title ?? 'Move to Recycle Bin',
  icon: p.icon ?? Icon.Trash,
  style: p.style ?? ActionStyle.Destructive,
  run: async () => {
    await api.trash(p.paths);
    p.onTrash?.(p.paths);
  },
}));
const Push: FunctionComponent<Props> = (p) => {
  const { push } = useNavigation();
  const run = () => {
    push(p.target, p.onPop);
    p.onPush?.();
  };
  return createElement(Plain, { title: p.title, icon: p.icon, shortcut: p.shortcut, onAction: run });
};
const SubmitForm = act('Action.SubmitForm', (p) => ({
  title: p.title ?? 'Submit Form',
  submits: true,
  run: async (n) => {
    const form = up(n, 'form');
    if (!form) return;
    if ((await p.onSubmit?.(valuesOf(form))) === false) return;
    for (const f of ordered(form)) if (f.props.storeValue && f.props.kind !== 'password') tell('store', { key: `form ${f.props.id}`, value: valueOf(f) });
    if (form.props.enableDrafts) tell('draft', { values: null });
  },
}));
const OpenWith: FunctionComponent<Props> = (p) => {
  const [apps, set] = useState<api.Application[]>();
  const open = async (app: api.Application) => {
    await api.open(String(p.path), app);
    p.onOpen?.(p.path);
    await api.closeMainWindow();
  };
  return createElement(
    Submenu,
    {
      title: p.title ?? 'Open With',
      icon: p.icon ?? Icon.Upload,
      shortcut: p.shortcut,
      isLoading: !apps,
      onOpen: () => void api.getApplications(p.path).then(set, () => set([])),
    },
    apps?.map((a) => createElement(Plain, { key: a.path, title: a.name, icon: { fileIcon: a.path }, onAction: () => open(a) })),
  );
};
const CreateSnippet = act('Action.CreateSnippet', (p) => ({
  title: p.title ?? 'Create Snippet',
  icon: p.icon ?? Icon.Snippets,
  run: () => api.create('snippet', p.snippet),
}));
const CreateQuicklink = act('Action.CreateQuicklink', (p) => ({
  title: p.title ?? 'Create Quicklink',
  icon: p.icon ?? Icon.Link,
  run: () => api.create('quicklink', { ...p.quicklink, application: api.appOf(p.quicklink?.application) }),
}));
const InstallMCPServer = act('Action.InstallMCPServer', (p) => ({
  title: p.title ?? 'Install MCP Server',
  icon: p.icon ?? Icon.Plug,
  run: () => api.create('mcp', p.server),
}));
const ToggleQuickLook = act('Action.ToggleQuickLook', (p) => ({
  title: p.title ?? 'Quick Look',
  icon: p.icon ?? Icon.Eye,
  shortcut: p.shortcut ?? Common.ToggleQuickLook,
  run: (n) => {
    const shown = up(n, 'item')?.props.quickLook;
    return shown && api.quickLook(shown.path, shown.name);
  },
}));
const PickDate: FunctionComponent<Props> = (p) => {
  const { push, pop } = useNavigation();
  const Ask = () =>
    createElement(
      Form,
      {
        navigationTitle: p.title,
        actions: createElement(
          ActionPanel,
          null,
          createElement(SubmitForm, {
            title: p.title,
            onSubmit: (v: { date: Date | null }) => {
              pop();
              p.onChange?.(v.date);
            },
          }),
        ),
      },
      createElement(Form.DatePicker!, { id: 'date', title: 'Date', type: p.type, min: p.min, max: p.max, autoFocus: true }),
    );
  return createElement(Plain, {
    title: p.title,
    icon: p.icon ?? Icon.Calendar,
    shortcut: p.shortcut,
    onAction: () => push(createElement(Ask)),
  });
};
export const Action = Object.assign(Plain, {
  Style: ActionStyle,
  CopyToClipboard,
  Paste,
  Open,
  OpenInBrowser,
  OpenWith,
  Push,
  ShowInFinder,
  SubmitForm,
  Trash,
  CreateSnippet,
  CreateQuicklink,
  InstallMCPServer,
  ToggleQuickLook,
  PickDate: Object.assign(PickDate, { Type: DateType, isFullDay }),
});
const Submenu = made('submenu', 'ActionPanel.Submenu');
export const ActionPanel = Object.assign(made('panel', 'ActionPanel'), {
  Section: made('section', 'ActionPanel.Section'),
  Submenu,
  Item: Action,
});

// ---- Lists, grids and details

const Metadata = Object.assign(made('metadata', 'Metadata'), {
  Label: made('label', 'Metadata.Label'),
  Separator: made('separator', 'Metadata.Separator'),
  Link: made('link', 'Metadata.Link'),
  TagList: Object.assign(made('tags', 'Metadata.TagList'), { Item: made('tag', 'Metadata.TagList.Item') }),
});
export const Detail = Object.assign(made('detail', 'Detail', ['metadata', 'actions']), { Metadata });
const EmptyView = made('empty', 'EmptyView', ['actions']);
const Section = made('section', 'Section');

const Option = made('option', 'Dropdown.Item');
/** The one in the search bar. It says what it stands at as soon as there is something to stand at. */
const SearchDropdown: FunctionComponent<Props> = ({ children, ...props }) => {
  const at = useRef<Node>(null);
  useEffect(() => {
    const n = at.current!;
    if (n.held || props.value !== undefined) return;
    const all = ordered(n, 'option').map((o) => o.props.value);
    const kept = props.storeValue ? launch.stored?.[`dropdown ${props.id ?? ''}`] : undefined;
    const value = [kept, props.defaultValue, all[0]].find((v) => v !== undefined && all.includes(v as string));
    if (value === undefined) return;
    n.held = { value };
    spoil(n);
    props.onChange?.(value);
  });
  return createElement('dropdown', { ...props, ref: at }, children);
};
const Dropdown = Object.assign(SearchDropdown, { Item: Option, Section });

const slots = ['searchBarAccessory', 'actions'];
export const List = Object.assign(made('list', 'List', slots), {
  Item: Object.assign(made('item', 'List.Item', ['actions', 'detail']), { Detail }),
  Section,
  EmptyView,
  Dropdown,
});
enum GridInset {
  Zero = 'zero',
  Small = 'sm',
  Medium = 'md',
  Large = 'lg',
}
enum GridFit {
  Contain = 'contain',
  Fill = 'fill',
}
enum GridItemSize {
  Small = 'small',
  Medium = 'medium',
  Large = 'large',
}
export const Grid = Object.assign(made('grid', 'Grid', slots), {
  Item: made('item', 'Grid.Item', ['actions']),
  Section,
  EmptyView,
  Dropdown,
  Inset: GridInset,
  Fit: GridFit,
  ItemSize: GridItemSize,
});

// ---- Forms

const field = (kind: string, name: string) => {
  const Field = forwardRef<unknown, Props>(({ children, ...props }, ref) => {
    const at = useRef<Node>(null);
    useImperativeHandle(ref, () => ({
      focus: () => tell('form.focus', { node: at.current?.id }),
      reset: () => {
        const n = at.current;
        if (!n) return;
        n.held = undefined;
        n.reset = (n.reset ?? 0) + 1;
        spoil(n);
        changed();
        props.onChange?.(valueOf(n));
      },
    }));
    // What was kept from the last time counts as its default.
    useLayoutEffect(() => {
      const n = at.current!;
      const draft = up(n, 'form')?.props.enableDrafts ? launch.draft?.[props.id] : undefined;
      const kept = draft ?? (props.storeValue ? launch.stored?.[`form ${props.id}`] : undefined);
      if (kept === undefined || props.value !== undefined) return;
      n.held = { value: kind === 'date' && typeof kept === 'string' ? new Date(kept) : kept };
      spoil(n);
    }, []);
    return createElement('field', { ...props, kind, ref: at }, children);
  });
  Field.displayName = name;
  return Field as unknown as FunctionComponent<Props>;
};
/** Draws again what changed outside of React. */
export let changed = () => {};
export const onChanged = (then: () => void) => void (changed = then);

const FormDropdown = Object.assign(field('dropdown', 'Form.Dropdown'), { Item: Option, Section });
const TagPicker = Object.assign(field('tags', 'Form.TagPicker'), { Item: Option });
const DatePicker = Object.assign(field('date', 'Form.DatePicker'), { Type: DateType, isFullDay });
const FormBase: FunctionComponent<Props> = made('form', 'Form', slots);
export const Form = Object.assign(FormBase, {
  TextField: field('text', 'Form.TextField'),
  PasswordField: field('password', 'Form.PasswordField'),
  TextArea: field('area', 'Form.TextArea'),
  Checkbox: field('checkbox', 'Form.Checkbox'),
  DatePicker,
  Dropdown: FormDropdown,
  TagPicker,
  FilePicker: field('files', 'Form.FilePicker'),
  Description: made('description', 'Form.Description'),
  Separator: made('separator', 'Form.Separator'),
  LinkAccessory: made('link-accessory', 'Form.LinkAccessory'),
  DropdownSection: Section,
  DropdownItem: Option,
  TagPickerItem: Option,
});

// ---- The menu bar

export const MenuBarExtra = Object.assign(made('menu-bar', 'MenuBarExtra'), {
  Item: made('item', 'MenuBarExtra.Item'),
  Separator: made('separator', 'MenuBarExtra.Separator'),
  Section,
  Submenu: made('submenu', 'MenuBarExtra.Submenu'),
});
