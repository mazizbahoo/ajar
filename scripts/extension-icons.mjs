// Writes ui/src/extensions/icons.gen.ts: the Phosphor icon for each name in `@raycast/api`'s `Icon`. Some share their name; the rest are below.
import { readFileSync, writeFileSync } from 'node:fs';
import { has, table } from './glyphs.mjs';
const root = new URL('..', import.meta.url);
const all = JSON.parse(readFileSync(new URL('crates/extension/host/src/icons.json', root)));
const twins = Object.fromEntries(
  `add-person user-plus|airplane-filled airplane-tilt|airpods headphones|alarm-ringing alarm|align-centre text-align-center|american-football football
app-window-active app-window|app-window-grid-2x2 grid-four|app-window-grid-3x3 grid-nine|app-window-list list-dashes|app-window-sidebar-left sidebar-simple
app-window-sidebar-right square-half|arrow-circle-clockwise arrow-clockwise|arrow-circle-counterclockwise arrow-counter-clockwise|arrow-down-circle arrow-circle-down
arrow-down-circle-filled arrow-circle-down|arrow-left-circle arrow-circle-left|arrow-left-circle-filled arrow-circle-left|arrow-left-right arrows-left-right
arrow-ne arrow-up-right|arrow-return arrow-elbow-down-left|arrow-right-circle arrow-circle-right|arrow-right-circle-filled arrow-circle-right
arrow-right-sidebar arrow-line-right|arrow-up-circle arrow-circle-up|arrow-up-circle-filled arrow-circle-up|arrow-up-down arrows-down-up
arrows-compress-width arrows-in-line-horizontal|arrows-contract arrows-in-simple|arrows-expand arrows-out-simple|arrows-expand-width arrows-out-line-horizontal
at-symbol at|avacado avocado|band-aid bandaids|bank-note money|bar-chart chart-bar|bar-code barcode|barrier barricade|bath-tub bathtub|battery battery-medium
battery-disabled battery-warning|bell-disabled bell-slash|bike bicycle|blank-document file|bold text-b|bolt nut|bolt-disabled lightning-slash|box cube
branch git-branch|branch-to-child git-fork|branch-to-parent git-merge|branched git-branch|brush paint-brush|speech-bubble chat-circle|bullet-points list-bullets
bulls-eye target|bulls-eye-missed target|buoy lifebuoy|cards-stacked stack|cart shopping-cart-simple|cd vinyl-record|center align-center-horizontal
check-double checks|check-list list-checks|check-rosette seal-check|checkmark check|chess-piece crown-simple|chevron-down caret-down|chevron-down-small caret-down
chevron-left caret-left|chevron-left-small caret-left|chevron-right caret-right|chevron-right-small caret-right|chevron-up caret-up|chevron-up-down caret-up-down
chevron-up-small caret-up|circle-disabled prohibit|circle-ellipsis dots-three-circle|circle-progress circle-notch|circle-progress-100 check-circle
circle-progress-25 circle-dashed|circle-progress-50 circle-dashed|circle-progress-75 circle-dashed|clear-formatting text-t-slash|copy-clipboard clipboard
cog gear-six|command-symbol command|computer-chip cpu|contrast circle-half|cricket-ball cricket|crypto currency-btc|dashed-border rectangle-dashed
delete-document file-x|docs-stacked files|drag-handle dots-six-vertical|droplets drop-half|duplicate copy|earphones headphones|edit-shape pen-nib|ellipsis dots-three
ellipsis-vertical dots-three-vertical|emoji smiley|emoji-sad smiley-sad|important-01 warning-circle|exclamationmark warning|exclamationmark-2 warning-octagon
exclamationmark-3 warning-octagon|eye-disabled eye-slash|eye-dropper eyedropper|female gender-female|filter funnel|find magnifying-glass|finder folder
forward arrow-bend-up-right|forward-filled arrow-bend-up-right|fountain-tip pen-nib|full-signal cell-signal-full|geopin map-pin|germ virus|glasses eyeglasses
globe-01 globe-simple|globe-02 globe|globe-03 globe-hemisphere-west|goal target|hard-drive-x-mark hard-drive|hashtag hash|heading text-h|heart-disabled heart-break
highlight highlighter|humidity drop-half|important-02 warning-octagon|important-03 warning|info-01 info|info-02 info|italics text-italic|lab-flask flask|lamp-2 lamp
layers stack|leaderboard ranking|signal-2 cell-signal-medium|light-bulb lightbulb|light-bulb-off lightbulb-filament|line-chart chart-line|livestream-01 broadcast
livestream-02 broadcast|livestream-disabled-01 broadcast|lock-disabled lock-simple-open|lock-unlocked lock-simple-open|logout sign-out|lorry truck|lowercase text-t
luggage suitcase-rolling|macbook laptop|male gender-male|map map-trifold|mask mask-happy|maximize corners-out|medical-support first-aid-kit|memory-stick memory
menu list|menu-small list|microphone-disabled microphone-slash|minimize corners-in|mobile device-mobile|moon-down moon|moon-up moon|moonrise moon-stars
mountain mountains|move arrows-out-cardinal|mug coffee|mug-steam coffee|multiply x|music music-note|new-document file-plus|new-folder folder-plus
number-list list-numbers|open-in-window arrow-square-out|patch bandaids|paw paw-print|pencil-square note-pencil|person-circle user-circle|person-lines address-book
phone-ringing phone-call|pie-chart chart-pie-slice|pin push-pin|pin-disabled push-pin-slash|pizza-slice pizza|plus-minus-divide-multiply math-operations
plus-top-right-square plus-square|pointer hand-pointing|print printer|question-mark-circle question|quicklink link-simple|quotation-marks quotes|quote-block quotes
racket racquet|raindrop drop|raycast-logo-neg puzzle-piece|raycast-logo-pos puzzle-piece|redo arrow-u-up-right|remove-person user-minus|replace swap|replace-one swap
reply arrow-bend-up-left|rosette medal|rotate-anti-clockwise arrow-counter-clockwise|rotate-clockwise arrow-clockwise|save-document floppy-disk
settings-slider sliders-horizontal|shield-01 shield|shield-02 shield-checkered|shield-03 shield-check|shield-04 shield-warning|short-paragraph text-align-left
signal-0 cell-signal-none|signal-1 cell-signal-low|signal-1-3 cell-signal-low|signal-2-3 cell-signal-medium|signal-3 cell-signal-full|signal-3-3 cell-signal-full
snippets textbox|speaker speaker-hifi|speaker-down speaker-low|speaker-off speaker-x|speaker-on speaker-high|speaker-up speaker-high
speech-bubble-active chat-circle-dots|speech-bubble-important chat-circle-text|square-ellipsis password|stacked-bars-1 chart-bar|stacked-bars-2 chart-bar
stacked-bars-3 chart-bar|stacked-bars-4 chart-bar|star-circle star|star-disabled star-half|stars star-four|stars-square star-four|stop-filled stop-circle
stopwatch timer|store storefront|strike-through text-strikethrough|sunrise sun-horizon|swatch swatches|switch toggle-right|tack push-pin|tack-disabled push-pin-slash
temperature thermometer|text text-align-left|text-cursor cursor-text|text-input textbox|text-selection selection-all|torch flashlight|two-people users
underline text-underline|undo arrow-u-up-left|uppercase text-aa|video-2 video-camera|video-disabled video-camera-slash|wand magic-wand|weights barbell|wifi wifi-high
wifi-disabled wifi-slash|wind-0 wind|wind-1 wind|wind-2 wind|window-bottom-center square-half-bottom|window-bottom-left square-half-bottom
window-bottom-right square-half-bottom|window-center app-window|window-layout layout|window-middle-left sidebar-simple|window-middle-right square-half
window-top-center browser|window-top-left browser|window-top-right browser|windsock wind|wrench-disabled wrench|wrench-screwdriver toolbox|wrist-watch watch
x-mark-circle x-circle|x-mark-circle-filled x-circle|x-mark-circle-half-dash x-circle|x-mark-top-right-square x-square|xmark x`
    .split(/[|\n]/)
    .map((t) => t.split(' ')),
);
const found = {};
const missing = [];
for (const value of new Set(Object.values(all))) {
  const name = value.replace(/-16$/, '');
  if (/^number-\d\d$/.test(name)) continue;
  const twin = [twins[name], name, name.replace(/-filled$/, '')].find((n) => n && has(n));
  if (twin) found[name] = twin;
  else missing.push(name);
}
if (missing.length) {
  console.error('no twin in Phosphor:', missing.join(' '));
  process.exit(1);
}
const names = [...new Set(Object.values(found))].sort();
writeFileSync(
  new URL('ui/src/extensions/icons.gen.ts', root),
  `// Generated by scripts/extension-icons.mjs. Do not edit.\n\n/** Each icon in bold and filled. */\nexport const glyphs: Record<string, [string, string]> = {\n${table(names, ['bold', 'fill'])}\n};\n\nexport const icons: Record<string, string> = {\n${Object.entries(found).map(([name, n]) => `  '${name}': '${n}',`).join('\n')}\n};\n`,
);
console.log(`${Object.keys(found).length} names, ${names.length} icons`);
