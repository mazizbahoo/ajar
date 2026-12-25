export function KeyCap({ children }: { children: string }) {
  return (
    <kbd className="keycap" data-return={children === '↵' || undefined}>
      {children}
    </kbd>
  );
}
export function KeyCaps({ caps }: { caps: readonly string[] }) {
  return (
    <span className="keycaps" aria-hidden>
      {caps.map((c, i) => (
        <KeyCap key={i}>{c}</KeyCap>
      ))}
    </span>
  );
}
