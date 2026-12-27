// The extension's own screens. All of them stay mounted, so going back finds everything as it was; only the top one is shown.
import { Component, createContext, createElement, Fragment, useContext, useMemo, useState, type ReactNode } from 'react';

interface Screen {
  key: number;
  ui: ReactNode;
  onPop?: () => void;
}
interface Navigation {
  push: (ui: ReactNode, onPop?: () => void) => void;
  pop: () => void;
}
const Context = createContext<Navigation>({ push: () => {}, pop: () => {} });
export const useNavigation = () => useContext(Context);

let lastKey = 0;
let goBack: () => boolean = () => false;
/** False on the first screen, which the app leaves itself. */
export const back = () => goBack();

export function Stack({ children, left }: { children: ReactNode; left: () => void }) {
  const [screens, set] = useState<Screen[]>(() => [{ key: ++lastKey, ui: children }]);
  const latest = useMemo(() => ({ screens }), []);
  latest.screens = screens;
  const navigation = useMemo<Navigation>(() => {
    const change = (next: Screen[]) => {
      // Two calls in a row must see each other.
      latest.screens = next;
      set(next);
    };
    const pop = () => {
      const all = latest.screens;
      if (all.length < 2) return void left();
      change(all.slice(0, -1));
      all.at(-1)!.onPop?.();
    };
    goBack = () => {
      const can = latest.screens.length > 1;
      if (can) pop();
      return can;
    };
    return { push: (ui, onPop) => change([...latest.screens, { key: ++lastKey, ui, onPop }]), pop };
  }, []);
  return createElement(
    Context.Provider,
    { value: navigation },
    screens.map((s) => createElement('screen', { key: s.key }, createElement(Fragment, null, s.ui))),
  );
}

/** What goes wrong while drawing. */
export class Guard extends Component<{ children: ReactNode; failed: (e: unknown) => void }, { is: boolean }> {
  state = { is: false };
  static getDerivedStateFromError = () => ({ is: true });
  componentDidCatch(e: unknown) {
    this.props.failed(e);
  }
  render() {
    return this.state.is ? null : this.props.children;
  }
}
