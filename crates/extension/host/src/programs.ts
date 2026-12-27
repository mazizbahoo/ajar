// The programs an extension starts: none of them gets the pipes we talk to the app with, and those only a Mac has fail in plain words.
import childProcess, { ChildProcess } from 'node:child_process';
import { basename } from 'node:path';

const MAC = ['osascript', 'open', 'defaults', 'pbcopy', 'pbpaste', 'mdfind', 'mdls', 'screencapture', 'sw_vers', 'launchctl', 'networksetup', 'pmset', 'afplay', 'say', 'swift', 'plutil', 'shortcuts'];
const failure = new RegExp(`^(?:spawn(?:Sync)? |Command failed: )(?:\\S*/)?(${MAC.join('|')})(?:\\s|$)`);

/** What to say in place of an error about a program that isn't here. */
export const onlyOnMacs = (message: string) => {
  const program = failure.exec(message)?.[1];
  return program && process.platform !== 'darwin' ? `This uses “${program}”, which only macOS has.` : undefined;
};

type Stdio = unknown;
/** Ours are 0 and 1. What it would have printed there goes to the side, and nothing is read. */
const apart = (stdio: Stdio): Stdio => {
  if (stdio === 'inherit') return ['ignore', 2, 2];
  if (!Array.isArray(stdio)) return stdio;
  return stdio.map((s, i) => {
    const fd = s === 'inherit' ? i : typeof s === 'number' ? s : s === process.stdin ? 0 : s === process.stdout ? 1 : undefined;
    return fd === 0 ? 'ignore' : fd === 1 ? 2 : s;
  });
};
export function watchPrograms() {
  const child = ChildProcess.prototype as any;
  const { spawn } = child;
  child.spawn = function (options: any) {
    const emit = this.emit;
    this.emit = (event: string, e: any, ...rest: unknown[]) => {
      if (event === 'error' && e?.code === 'ENOENT' && MAC.includes(basename(String(options.file)))) e.message = onlyOnMacs(e.message) ?? e.message;
      return emit.call(this, event, e, ...rest);
    };
    return spawn.call(this, { ...options, stdio: apart(options.stdio) });
  };
  const all = childProcess as any;
  for (const name of ['spawnSync', 'execFileSync', 'execSync']) {
    const own = all[name];
    all[name] = (...args: any[]) => {
      const last = args.at(-1);
      const isOptions = last && typeof last === 'object' && !Array.isArray(last);
      return own(...(isOptions ? args.slice(0, -1) : args), { ...(isOptions ? last : {}), ...(isOptions && last.stdio ? { stdio: apart(last.stdio) } : {}) });
    };
  }
}
