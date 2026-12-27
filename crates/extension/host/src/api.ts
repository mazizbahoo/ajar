// What `require('@raycast/api')` gives an extension.
import * as calls from './calls';
import * as ui from './components';
import icons from './icons.json';
import { launch } from './launch';
import { useNavigation } from './navigation';
import { Common } from './shortcut';
import { call } from './wire';

const inside = ['create', 'quickLook', 'keep', 'callback', 'finish', 'contentOf', 'appOf', 'pathOf'];
const functions = Object.fromEntries(Object.entries(calls).filter(([name]) => !inside.includes(name)));
export const useRendered: { element?: any } = {};

const Color = {
  Blue: 'raycast-blue',
  Green: 'raycast-green',
  Magenta: 'raycast-magenta',
  Orange: 'raycast-orange',
  Purple: 'raycast-purple',
  Red: 'raycast-red',
  Yellow: 'raycast-yellow',
  PrimaryText: 'raycast-primary-text',
  SecondaryText: 'raycast-secondary-text',
  Brown: { light: '#7F5D47', dark: '#B28B73' },
};
const ImageMask = { Circle: 'circle', RoundedRectangle: 'roundedRectangle' };
const LaunchType = { UserInitiated: 'userInitiated', Background: 'background' };
/** Read when asked, for the module is made before there is a launch. */
const environment = {
  get raycastVersion() {
    return launch.version;
  },
  get ownerOrAuthorName() {
    return launch.owner;
  },
  get extensionName() {
    return launch.extension;
  },
  entryPointType: 'command',
  get entryPointName() {
    return launch.name;
  },
  get entryPointMode() {
    return launch.mode;
  },
  get commandName() {
    return launch.name;
  },
  get commandMode() {
    return launch.mode;
  },
  get assetsPath() {
    return launch.assets;
  },
  get supportPath() {
    return launch.support;
  },
  get isDevelopment() {
    return launch.development;
  },
  get appearance() {
    return launch.dark ? 'dark' : 'light';
  },
  get theme() {
    return launch.dark ? 'dark' : 'light';
  },
  get textSize() {
    return launch.large ? 'large' : 'medium';
  },
  get launchType() {
    return launch.type;
  },
  get launchContext() {
    return launch.context;
  },
  canAccess: calls.canAccess,
};
const specialKeys = Object.fromEntries(
  ['return', 'delete', 'deleteForward', 'tab', 'arrowUp', 'arrowDown', 'arrowLeft', 'arrowRight', 'pageUp', 'pageDown', 'home', 'end', 'space', 'escape', 'enter', 'backspace'].map((k) => [k, k]),
);
const { Action, ActionPanel, Form, List, Detail, Grid, MenuBarExtra } = ui;
const { Clipboard, LocalStorage } = calls;

export const api: Record<string, unknown> = {
  ...functions,
  Action,
  ActionPanel,
  Detail,
  Form,
  Grid,
  List,
  MenuBarExtra,
  Color,
  Icon: icons,
  Image: { Mask: ImageMask },
  Keyboard: { Shortcut: { Common } },
  LaunchType,
  environment,
  specialKeys,
  useNavigation,
  clearSearchBar: (o?: { forceScrollToTop?: boolean }) => call('search.clear', { scroll: !!o?.forceScrollToTop }),
  // Older names that published extensions still use.
  ActionPanelItem: Action,
  ActionPanelSection: ActionPanel.Section,
  ActionPanelSubmenu: ActionPanel.Submenu,
  AlertActionStyle: calls.Alert.ActionStyle,
  ToastStyle: calls.Toast.Style,
  ImageMask,
  ListItem: List.Item,
  ListSection: List.Section,
  FormCheckbox: Form.Checkbox,
  FormDatePicker: Form.DatePicker,
  FormDropdown: Form.Dropdown,
  FormDropdownItem: Form.DropdownItem,
  FormDropdownSection: Form.DropdownSection,
  FormSeparator: Form.Separator,
  FormTagPicker: Form.TagPicker,
  FormTagPickerItem: Form.TagPickerItem,
  FormTextArea: Form.TextArea,
  FormTextField: Form.TextField,
  CopyToClipboardAction: Action.CopyToClipboard,
  OpenAction: Action.Open,
  OpenInBrowserAction: Action.OpenInBrowser,
  OpenWithAction: Action.OpenWith,
  PasteAction: Action.Paste,
  PushAction: Action.Push,
  ShowInFinderAction: Action.ShowInFinder,
  SubmitFormAction: Action.SubmitForm,
  TrashAction: Action.Trash,
  copyTextToClipboard: Clipboard.copy,
  pasteText: Clipboard.paste,
  clearClipboard: Clipboard.clear,
  allLocalStorageItems: LocalStorage.allItems,
  getLocalStorageItem: LocalStorage.getItem,
  setLocalStorageItem: LocalStorage.setItem,
  removeLocalStorageItem: LocalStorage.removeItem,
  clearLocalStorage: LocalStorage.clear,
  unstable_AI: calls.AI,
  useUnstableAI: () => undefined,
  useActionPanel: () => ({ update: () => {} }),
  render: (element: unknown) => void (useRendered.element = element),
};
Object.defineProperty(api, 'preferences', {
  enumerable: true,
  get: () => Object.fromEntries(Object.entries(launch.preferences).map(([name, value]) => [name, { name, value }])),
});
