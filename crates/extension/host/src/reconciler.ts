// React's side of the bridge: elements become plain nodes, and `serialize.ts` turns the top screen into JSON.
import Reconciler from 'react-reconciler';
import { DefaultEventPriority, DiscreteEventPriority, NoEventPriority } from 'react-reconciler/constants.js';
import { createContext, type ReactNode } from 'react';

export interface Node {
  id: number;
  type: string;
  props: Record<string, any>;
  children: Node[];
  parent?: Node;
  text?: string;
  hidden?: boolean;
  /** Its JSON, until something in it changes. */
  json?: string;
  /** What a field holds that the extension doesn't control. */
  held?: { value: unknown };
  /** The last change from the app that reached it, so that an older echo doesn't undo typing. */
  seq?: number;
  /** How often the extension emptied it. */
  reset?: number;
}
export interface Root {
  children: Node[];
  changed: () => void;
}
let last = 0;
/** Everything that is mounted, by its number: an event names the node and its prop, so no handler is ever stale. */
export const mounted = new Map<number, Node>();

const node = (type: string, props: Record<string, any>): Node => {
  const n = { id: ++last, type, props, children: [] };
  mounted.set(n.id, n);
  return n;
};
const spoil = (n: Node | undefined) => {
  for (; n; n = n.parent) n.json = undefined;
};
const add = (parent: Node | Root, child: Node, before?: Node) => {
  const all = parent.children;
  const had = all.indexOf(child);
  if (had >= 0) all.splice(had, 1);
  if (before) all.splice(all.indexOf(before), 0, child);
  else all.push(child);
  if ('id' in parent) {
    child.parent = parent;
    spoil(parent);
  }
};
const forget = (n: Node) => {
  mounted.delete(n.id);
  n.children.forEach(forget);
};
const remove = (parent: Node | Root, child: Node) => {
  parent.children.splice(parent.children.indexOf(child), 1);
  forget(child);
  if ('id' in parent) spoil(parent);
};

let priority: number = NoEventPriority;
const nothing = () => {};
const renderer = Reconciler({
  isPrimaryRenderer: true,
  supportsMutation: true,
  supportsPersistence: false,
  supportsHydration: false,
  noTimeout: -1,
  scheduleTimeout: setTimeout,
  cancelTimeout: clearTimeout,
  supportsMicrotasks: true,
  scheduleMicrotask: queueMicrotask,
  getRootHostContext: () => ({}),
  getChildHostContext: (parent: object) => parent,
  getPublicInstance: (n: Node) => n,
  createInstance: (type: string, props: Record<string, any>) => node(type, props),
  createTextInstance: (text: string) => ({ ...node('#text', {}), text }),
  appendInitialChild: (parent: Node, child: Node) => add(parent, child),
  finalizeInitialChildren: () => false,
  shouldSetTextContent: () => false,
  prepareForCommit: () => null,
  resetAfterCommit: (root: Root) => root.changed(),
  preparePortalMount: nothing,
  appendChild: (parent: Node, child: Node) => add(parent, child),
  appendChildToContainer: (root: Root, child: Node) => add(root, child),
  insertBefore: (parent: Node, child: Node, before: Node) => add(parent, child, before),
  insertInContainerBefore: (root: Root, child: Node, before: Node) => add(root, child, before),
  removeChild: (parent: Node, child: Node) => remove(parent, child),
  removeChildFromContainer: (root: Root, child: Node) => remove(root, child),
  clearContainer: (root: Root) => void (root.children.length = 0),
  commitUpdate: (n: Node, _type: string, _old: unknown, props: Record<string, any>) => {
    n.props = props;
    spoil(n);
  },
  commitTextUpdate: (n: Node, _old: string, text: string) => {
    n.text = text;
    spoil(n);
  },
  commitMount: nothing,
  resetTextContent: nothing,
  hideInstance: (n: Node) => {
    n.hidden = true;
    spoil(n);
  },
  unhideInstance: (n: Node) => {
    n.hidden = false;
    spoil(n);
  },
  hideTextInstance: nothing,
  unhideTextInstance: nothing,
  detachDeletedInstance: nothing,
  getInstanceFromNode: () => null,
  beforeActiveInstanceBlur: nothing,
  afterActiveInstanceBlur: nothing,
  prepareScopeUpdate: nothing,
  getInstanceFromScope: () => null,
  setCurrentUpdatePriority: (p: number) => void (priority = p),
  getCurrentUpdatePriority: () => priority,
  resolveUpdatePriority: () => priority || DefaultEventPriority,
  trackSchedulerEvent: nothing,
  resolveEventType: () => null,
  resolveEventTimeStamp: () => -1.1,
  shouldAttemptEagerTransition: () => false,
  requestPostPaintCallback: nothing,
  maySuspendCommit: () => false,
  maySuspendCommitOnUpdate: () => false,
  maySuspendCommitInSyncRender: () => false,
  preloadInstance: () => true,
  startSuspendingCommit: () => null,
  suspendInstance: nothing,
  waitForCommitToBeReady: () => null,
  getSuspendedCommitReason: () => null,
  NotPendingTransition: null,
  HostTransitionContext: createContext(null),
  resetFormInstance: nothing,
} as any) as any;

export { spoil };
export const find = (id: number) => mounted.get(id);
export function render(ui: ReactNode, root: Root, failed: (e: unknown) => void) {
  const container = renderer.createContainer(root, 1, null, false, null, 'x', failed, failed, nothing, nothing, null);
  renderer.updateContainer(ui, container, null, null);
  return () => renderer.updateContainer(null, container, null, null);
}
/** What someone did is drawn before anything else is said, or their typing would jump back for a moment. */
export function urgent<T>(run: () => T): T {
  const before = priority;
  priority = DiscreteEventPriority;
  try {
    return run();
  } finally {
    priority = before;
  }
}
