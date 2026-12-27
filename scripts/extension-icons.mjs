// Writes ui/src/extensions/icons.gen.ts: the Lucide icon for each name in `@raycast/api`'s `Icon`. Most share their name; the rest are below.
import { readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
const lucide = createRequire(import.meta.url)('lucide-react');
const root = new URL('..', import.meta.url);
const all = JSON.parse(readFileSync(new URL('crates/extension/host/src/icons.json', root)));
const twins = Object.fromEntries(
  `add-person UserPlus|airplane Plane|airplane-filled Plane|airplane-landing PlaneLanding|airplane-takeoff PlaneTakeoff|airpods Headphones|alarm AlarmClock
alarm-ringing AlarmClockCheck|align-centre AlignCenter|american-football Volleyball|app-window-active AppWindow|app-window-grid-2x2 Grid2x2|app-window-grid-3x3 Grid3x3
app-window-list LayoutList|app-window-sidebar-left PanelLeft|app-window-sidebar-right PanelRight|arrow-circle-clockwise RotateCw|arrow-circle-counterclockwise RotateCcw
arrow-clockwise RotateCw|arrow-counter-clockwise RotateCcw|arrow-ne ArrowUpRight|arrow-return CornerDownLeft|arrow-right-sidebar PanelRightOpen
arrows-compress-width FoldHorizontal|arrows-contract Minimize2|arrows-expand Maximize2|arrows-expand-width UnfoldHorizontal|arrows-left-right ArrowLeftRight|at-symbol AtSign
avacado Nut|avocado Nut|band-aid Bandage|bank Landmark|bank-note Banknote|bar-code Barcode|barrier Construction|bath-tub Bath|battery-disabled BatteryWarning|bell-disabled BellOff
blank-document File|boat Sailboat|bolt-disabled ZapOff|branch GitBranch|branch-to-child GitFork|branch-to-parent GitMerge|branched GitBranch|speech-bubble MessageCircle
bullet-points List|bulls-eye Target|bulls-eye-missed Goal|buoy LifeBuoy|cards-stacked Layers|cart ShoppingCart|cd Disc3|center AlignCenterHorizontal|check-double CheckCheck
check-list ListChecks|check-rosette BadgeCheck|checkmark Check|chess-piece Crown|chevron-down-small ChevronDown|chevron-left-small ChevronLeft|chevron-right-small ChevronRight
chevron-up-down ChevronsUpDown|chevron-up-small ChevronUp|circle-disabled Ban|circle-progress LoaderCircle|circle-progress-100 CircleCheckBig|circle-progress-25 CircleDashed
circle-progress-50 CircleDashed|circle-progress-75 CircleDashed|clear-formatting RemoveFormatting|copy-clipboard Clipboard|code-block SquareCode|coin CircleDollarSign
command-symbol Command|computer-chip Cpu|cricket-ball Volleyball|crypto Bitcoin|dashed-border SquareDashed|delete-document FileX|desktop Monitor|devices MonitorSmartphone
docs-stacked Files|drag-handle GripVertical|duplicate Copy|earphones Headphones|edit-shape PenTool|emoji Smile|emoji-sad Frown|envelope Mail|important-01 CircleAlert
exclamationmark TriangleAlert|exclamationmark-2 OctagonAlert|exclamationmark-3 OctagonAlert|eye-disabled EyeOff|eye-dropper Pipette|female Venus|film-strip Film|find Search
finder Folder|fountain-tip PenTool|full-signal SignalHigh|game-controller Gamepad2|geopin MapPin|globe-01 Globe|globe-02 Globe|globe-03 Earth|hard-drive-x-mark HardDrive
hashtag Hash|heart-disabled HeartOff|heartbeat HeartPulse|highlight Highlighter|humidity Droplets|important-02 OctagonAlert|important-03 TriangleAlert|info-01 Info|info-02 Info
italics Italic|lab-flask FlaskConical|lamp-2 LampDesk|leaderboard ChartNoAxesColumn|signal-2 SignalMedium|light-bulb Lightbulb|light-bulb-off LightbulbOff|livestream-01 Radio
livestream-02 Radio|livestream-disabled-01 RadioReceiver|lock-disabled LockOpen|lock-unlocked LockOpen|logout LogOut|lorry Truck|lowercase CaseLower|macbook Laptop
magnifying-glass Search|magnifying-glass-minus ZoomOut|magnifying-glass-plus ZoomIn|male Mars|mask VenetianMask|medical-support Stethoscope|menu-small Menu|microphone Mic
microphone-disabled MicOff|mobile Smartphone|moon-down Moon|moon-up Moon|moonrise MoonStar|mug Coffee|mug-steam Coffee|multiply X|new-document FilePlus|new-folder FolderPlus
number-list ListOrdered|open-in-window SquareArrowOutUpRight|paragraph Pilcrow|patch Bandage|paw PawPrint|pencil-square SquarePen|person-circle CircleUserRound
person-lines BookUser|phone-ringing PhoneCall|pin-disabled PinOff|pizza-slice Pizza|plant Sprout|plus-minus-divide-multiply Calculator|plus-top-right-square SquarePlus|print Printer
question-mark-circle CircleQuestionMark|quicklink Link|quotation-marks Quote|quote-block TextQuote|racket Volleyball|raindrop Droplet|raycast-logo-neg Puzzle|raycast-logo-pos Puzzle
remove-person UserMinus|replace-one Replace|robot Bot|rosette Award|rotate-anti-clockwise RotateCcw|rotate-clockwise RotateCw|save-document Save|settings-slider SlidersHorizontal
shield-01 Shield|shield-02 ShieldHalf|shield-03 ShieldCheck|shield-04 ShieldAlert|short-paragraph TextAlignStart|signal-0 SignalZero|signal-1 SignalLow|signal-1-3 SignalLow
signal-2-3 SignalMedium|signal-3 SignalHigh|signal-3-3 SignalHigh|snippets TextCursorInput|soccer-ball Volleyball|speaker-down Volume1|speaker-high Volume2|speaker-low Volume1
speaker-off VolumeX|speaker-on Volume2|speaker-up Volume2|speech-bubble-active MessageCircleMore|speech-bubble-important MessageCircleWarning|square-ellipsis RectangleEllipsis
stacked-bars-1 ChartNoAxesColumnIncreasing|stacked-bars-2 ChartNoAxesColumnIncreasing|stacked-bars-3 ChartNoAxesColumnIncreasing|stacked-bars-4 ChartNoAxesColumnIncreasing
star-circle Star|star-disabled StarOff|stars-square Sparkles|stop CircleStop|stop-filled CircleStop|stopwatch Timer|strike-through Strikethrough|swatch SwatchBook|switch ToggleRight
tack Pin|tack-disabled PinOff|temperature Thermometer|text-input TextCursorInput|torch Flashlight|tray Inbox|tree TreeDeciduous|two-people Users|uppercase CaseUpper|video-2 Video
video-disabled VideoOff|warning TriangleAlert|waveform AudioLines|weights Dumbbell|wifi-disabled WifiOff|wind-0 Wind|wind-1 Wind|wind-2 Wind|window-bottom-center PanelBottom
window-bottom-left PanelBottom|window-bottom-right PanelBottom|window-center AppWindow|window-layout LayoutTemplate|window-middle-left PanelLeft|window-middle-right PanelRight
window-top-center PanelTop|window-top-left PanelTop|window-top-right PanelTop|windsock Wind|wrench-disabled Wrench|wrench-screwdriver Wrench|wrist-watch Watch|x-mark-circle CircleX
x-mark-circle-filled CircleX|x-mark-circle-half-dash CircleX|x-mark-top-right-square SquareX|xmark X`
    .split(/[|\n]/)
    .map((t) => t.split(' ')),
);
const pascal = (s) => s.split('-').map((w) => w[0].toUpperCase() + w.slice(1)).join('');
const table = {};
const missing = [];
for (const value of new Set(Object.values(all))) {
  const name = value.replace(/-16$/, '');
  if (/^number-\d\d$/.test(name)) continue;
  const own = pascal(name);
  const found = [twins[name], own, own.replace(/Filled$/, ''), own.replace(/^Circle(?=.)/, '')].find((n) => n && lucide[n]);
  if (found) table[name] = found;
  else missing.push(name);
}
if (missing.length) {
  console.error('no twin in Lucide:', missing.join(' '));
  process.exit(1);
}
const names = [...new Set(Object.values(table))].sort();
writeFileSync(
  new URL('ui/src/extensions/icons.gen.ts', root),
  `// Generated by scripts/extension-icons.mjs. Do not edit.\nimport {\n${names.map((n) => `  ${n},`).join('\n')}\n  type LucideIcon,\n} from 'lucide-react';\n\nexport const icons: Record<string, LucideIcon> = {\n${Object.entries(table).map(([name, n]) => `  '${name}': ${n},`).join('\n')}\n};\n`,
);
console.log(`${Object.keys(table).length} names, ${names.length} icons`);
