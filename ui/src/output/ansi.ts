/** What a run of text looks like: a class per colour, bold and dim. */
interface Style {
  color: number | null;
  bold: boolean;
  dim: boolean;
}
const PLAIN: Style = { color: null, bold: false, dim: false };

/**
 * Writes a command's output into `page`. Colours carry over from piece to piece, a carriage return clears its line,
 * and every other control sequence is dropped.
 */
export class Terminal {
  private style = PLAIN;
  /** A sequence can be cut in two; its first half waits here. */
  private partial = '';
  constructor(private page: HTMLElement) {}

  clear() {
    this.style = PLAIN;
    this.partial = '';
    this.page.replaceChildren();
  }

  write(piece: string) {
    const text = this.partial + piece;
    this.partial = '';
    const added = document.createDocumentFragment();
    let from = 0;
    const flush = (to: number) => {
      if (to > from) added.append(this.dress(text.slice(from, to)));
    };
    for (let i = 0; i < text.length; ) {
      const c = text[i];
      if (c === '\r') {
        flush(i);
        this.page.append(added);
        this.rewind();
        from = ++i;
      } else if (c === '\x1b') {
        flush(i);
        const end = this.sequence(text, i);
        if (end < 0) {
          this.partial = text.slice(i);
          from = text.length;
          break;
        }
        from = i = end;
      } else {
        i++;
      }
    }
    flush(text.length);
    this.page.append(added);
  }

  /** Reads the sequence at `i` and says where it ends, or -1 when it hasn't all arrived. */
  private sequence(text: string, i: number): number {
    if (i + 1 >= text.length) return -1;
    if (text[i + 1] !== '[') {
      // A title and the like, up to its bell or the next escape.
      const end = text.slice(i + 1).search(/[\x07\x1b]/);
      return end < 0 ? -1 : i + 1 + end + (text[i + 1 + end] === '\x07' ? 1 : 0);
    }
    const letter = text.slice(i + 2).search(/[A-Za-z]/);
    if (letter < 0) return -1;
    const end = i + 2 + letter;
    if (text[end] === 'm') this.dressAs(text.slice(i + 2, end).split(';').map((n) => Number(n) || 0));
    return end + 1;
  }

  private dressAs(codes: number[]) {
    for (let i = 0; i < codes.length; i++) {
      const code = codes[i]!;
      if (code === 0) this.style = PLAIN;
      else if (code === 1) this.style = { ...this.style, bold: true };
      else if (code === 2) this.style = { ...this.style, dim: true };
      else if (code === 22) this.style = { ...this.style, bold: false, dim: false };
      else if (code >= 30 && code <= 37) this.style = { ...this.style, color: code - 30 };
      else if (code >= 90 && code <= 97) this.style = { ...this.style, color: code - 90 };
      else if (code === 39) this.style = { ...this.style, color: null };
      // Newer consoles name the same sixteen by their number in the larger table.
      else if (code === 38 && codes[i + 1] === 5 && codes[i + 2]! < 16) {
        this.style = { ...this.style, color: codes[i + 2]! % 8 };
        i += 2;
      }
      // These bring numbers of their own, which mean nothing by themselves.
      else if (code === 38 || code === 48) i += codes[i + 1] === 5 ? 2 : 4;
    }
  }

  private dress(text: string): Node {
    const { color, bold, dim } = this.style;
    if (color === null && !bold && !dim) return document.createTextNode(text);
    const span = document.createElement('span');
    if (color !== null) span.dataset.color = String(color);
    if (bold) span.dataset.bold = '';
    if (dim) span.dataset.dim = '';
    span.textContent = text;
    return span;
  }

  /** Deletes back to the start of the last line, as a progress bar that draws itself again means it. */
  private rewind() {
    for (let last = this.page.lastChild; last; last = this.page.lastChild) {
      const text = last.textContent!;
      const at = text.lastIndexOf('\n');
      if (at >= 0) {
        if (at + 1 < text.length) last.textContent = text.slice(0, at + 1);
        return;
      }
      last.remove();
    }
  }
}
