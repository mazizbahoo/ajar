/** The few sums the page can do itself. The app's own calculator does far more; see the docs. */
export interface Answer {
  left: string;
  right: string;
  leftBadge: string;
  rightBadge: string;
}

type Unit = [names: string[], symbol: string, title: string, factor: number];
const units: Unit[][] = [
  [
    [['mm', 'millimeter', 'millimeters'], 'mm', 'Millimeters', 0.001],
    [['cm', 'centimeter', 'centimeters'], 'cm', 'Centimeters', 0.01],
    [['m', 'meter', 'meters'], 'm', 'Meters', 1],
    [['km', 'kilometer', 'kilometers'], 'km', 'Kilometers', 1000],
    [['in', 'inch', 'inches'], 'in', 'Inches', 0.0254],
    [['ft', 'foot', 'feet'], 'ft', 'Feet', 0.3048],
    [['yd', 'yard', 'yards'], 'yd', 'Yards', 0.9144],
    [['mi', 'mile', 'miles'], 'mi', 'Miles', 1609.344],
  ],
  [
    [['g', 'gram', 'grams'], 'g', 'Grams', 1],
    [['kg', 'kilogram', 'kilograms'], 'kg', 'Kilograms', 1000],
    [['oz', 'ounce', 'ounces'], 'oz', 'Ounces', 28.349523125],
    [['lb', 'lbs', 'pound', 'pounds'], 'lb', 'Pounds', 453.59237],
  ],
  [
    [['ml', 'milliliter', 'milliliters'], 'mL', 'Milliliters', 0.001],
    [['l', 'liter', 'liters'], 'L', 'Liters', 1],
    [['cup', 'cups'], 'cup', 'Cups', 0.2365882365],
    [['gal', 'gallon', 'gallons'], 'gal', 'Gallons', 3.785411784],
  ],
  [
    [['s', 'sec', 'second', 'seconds'], 'sec', 'Seconds', 1],
    [['min', 'minute', 'minutes'], 'min', 'Minutes', 60],
    [['h', 'hr', 'hour', 'hours'], 'hr', 'Hours', 3600],
    [['day', 'days'], 'days', 'Days', 86400],
  ],
  [
    [['mb', 'megabyte', 'megabytes'], 'MB', 'Megabytes', 1e6],
    [['gb', 'gigabyte', 'gigabytes'], 'GB', 'Gigabytes', 1e9],
    [['tb', 'terabyte', 'terabytes'], 'TB', 'Terabytes', 1e12],
  ],
];

const shown = (n: number) => Number(n.toPrecision(10)).toLocaleString('en-US', { maximumFractionDigits: 9 });

function sum(text: string): number | null {
  const words = text.match(/\d+(?:\.\d+)?|\.\d+|[-+*/^()%]|\S/g) ?? [];
  let at = 0;
  let isWrong = false;
  const wrong = () => ((isWrong = true), 0);
  const one = (): number => {
    const word = words[at++];
    let value: number;
    if (word === '-') return -power();
    if (word === '+') return power();
    if (word === '(') {
      value = all();
      if (words[at++] !== ')') return wrong();
    } else if (word !== undefined && /^[\d.]/.test(word)) value = Number(word);
    else return wrong();
    while (words[at] === '%') at++, (value /= 100);
    return value;
  };
  const power = (): number => {
    const base = one();
    return words[at] === '^' ? (at++, base ** power()) : base;
  };
  const product = () => {
    let value = power();
    for (let sign = words[at]; sign === '*' || sign === '/'; sign = words[at]) {
      at++;
      value = sign === '*' ? value * power() : value / power();
    }
    return value;
  };
  const all = () => {
    let value = product();
    for (let sign = words[at]; sign === '+' || sign === '-'; sign = words[at]) {
      at++;
      const from = at;
      const next = product();
      // 200 + 15% is a share of the 200.
      const share = words[at - 1] === '%' && at - from === 2;
      const change = share ? value * next : next;
      value += sign === '+' ? change : -change;
    }
    return value;
  };
  const value = all();
  return isWrong || at !== words.length || !Number.isFinite(value) ? null : value;
}

function temperature(value: number, from: string, to: string): Answer | null {
  const kinds: Record<string, [string, string]> = { c: ['°C', 'Celsius'], celsius: ['°C', 'Celsius'], f: ['°F', 'Fahrenheit'], fahrenheit: ['°F', 'Fahrenheit'] };
  const [a, b] = [kinds[from], kinds[to]];
  if (!a || !b || a[0] === b[0]) return null;
  const result = a[0] === '°C' ? (value * 9) / 5 + 32 : ((value - 32) * 5) / 9;
  return { left: `${shown(value)} ${a[0]}`, right: `${shown(result)} ${b[0]}`, leftBadge: a[1], rightBadge: b[1] };
}

export function answer(query: string): Answer | null {
  const text = query.trim().toLowerCase().replaceAll('×', '*').replaceAll('÷', '/').replaceAll(',', '');
  const turned = /^(-?[\d.]+)\s*°?([a-z]+)\s+(?:in|to|as)\s+°?([a-z]+)$/.exec(text);
  if (turned) {
    const [, number, from, to] = turned as unknown as [string, string, string, string];
    const value = Number(number);
    if (!Number.isFinite(value)) return null;
    for (const family of units) {
      const [a, b] = [from, to].map((name) => family.find((u) => u[0].includes(name)));
      if (a && b) return { left: `${shown(value)} ${a[1]}`, right: `${shown((value * a[3]) / b[3])} ${b[1]}`, leftBadge: a[2], rightBadge: b[2] };
    }
    return temperature(value, from, to);
  }
  if (!/\d/.test(text) || !/[-+*/^%(]/.test(text.slice(1)) || /[^-\d\s.+*/^%()]/.test(text)) return null;
  const value = sum(text);
  return value === null ? null : { left: text.replaceAll('*', '×').replaceAll('/', '÷'), right: shown(value), leftBadge: 'Expression', rightBadge: 'Result' };
}
