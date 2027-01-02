import {esc} from './ui.js';

let customIcons = new Set();
let iconVersion = 0;

export function setItemIcons(names) {
  customIcons = new Set(names);
  iconVersion++;
  // Keep the current filters, open panels and planner inputs intact.
  for (const el of document.querySelectorAll('[data-item-art]')) {
    const name = el.dataset.itemArt;
    if (el.matches('img.custom-icon') || customIcons.has(name)) el.outerHTML = itemArt(name);
  }
}

export function itemArt(name) {
  if (!customIcons.has(name)) return defaultArt(name);
  return `<img class="custom-icon" src="/api/icons/file?name=${encodeURIComponent(name)}&amp;v=${iconVersion}" alt="" loading="lazy" data-item-art="${esc(name)}">`;
}

// A file can disappear or fail to decode after the directory scan.
document.addEventListener('error', ({target}) => {
  if (!(target instanceof HTMLImageElement) || !target.matches('.custom-icon[data-item-art]') || !target.isConnected) return;
  const name = target.dataset.itemArt;
  customIcons.delete(name);
  target.outerHTML = defaultArt(name);
}, true);

// Original dark-fantasy RPG 48-unit vector icons. Static paths only (CSP safe).
const p = (d, fill, stroke = 'none', width = 1.5) =>
  `<path d="${d}" fill="${fill}" stroke="${stroke}" stroke-width="${width}"/>`;
const l = (d, stroke, width = 1.4) => p(d, 'none', stroke, width);
const g = (t, body) => `<g transform="${t}">${body}</g>`;
const glint = (x, y, s = 1, c = '#fef3c7') =>
  g(`translate(${x} ${y}) scale(${s})`, p('M0-6 Q1-1 6 0 Q1 1 0 6 Q-1 1 -6 0 Q-1-1 0-6Z', c));

// Metallic & material palettes: [outline, shadow, base, highlight, specular]
const P = {
  iron:    ['#1e293b', '#475569', '#7b8fa6', '#cbd5e1', '#f8fafc'],
  copper:  ['#431d13', '#8c3b20', '#cc6b3d', '#f5a96b', '#fde6bd'],
  gold:    ['#4a2809', '#9a5b13', '#dfa026', '#fcd34d', '#fef9c3'],
  silver:  ['#263244', '#64748b', '#94a3b8', '#e2e8f0', '#ffffff'],
  mithril: ['#16334a', '#24668a', '#48a8cf', '#99e6f7', '#ecfeff'],
  coal:    ['#0b0e16', '#1e2433', '#363f54', '#5b6680', '#94a3b8'],
  ruby:    ['#4c0d1f', '#9f1239', '#e11d48', '#fb7185', '#ffe4e6'],
  emerald: ['#063628', '#047857', '#10b981', '#6ee7b7', '#ecfdf5'],
  sapphire:['#172554', '#1d4ed8', '#3b82f6', '#93c5fd', '#eff6ff'],
  amethyst:['#2e1065', '#6d28d9', '#a855f7', '#d8b4fe', '#faf5ff'],
};

function ore([ink, dark, mid, light, shine], sparkle = false) {
  return p('M5 31 10 17 22 8 33 12 40 26 35 39 17 42 7 37Z', mid, ink, 1.7)
    + p('M6 31 11 17 22 9 32 13 19 22Z', light)
    + p('M19 22 32 13 28 31 17 41 13 32Z', dark)
    + p('M7 36 13 32 17 41Z', ink)
    + l('M11 20 22 11 28 13 M15 24 20 22', shine, 1.8)
    + p('M26 38 30 26 38 22 44 29 42 38 33 42Z', dark, ink, 1.5)
    + p('M27 37 31 27 38 23 36 33Z', light)
    + l('M31 29 36 25', shine, 1.5)
    + (sparkle ? glint(36, 10, 0.9) : '');
}

function ingot([ink, dark, mid, light, shine]) {
  const bar = p('M4 31 7 23 24 14 34 17 36 25 16 36Z', mid, ink, 1.6)
    + p('M7 23 24 15 33 17 16 27Z', light)
    + p('M16 27 33 17 35 24 16 35Z', dark)
    + l('M8 23 16 27 33 17 M16 27V34', shine, 1.5);
  return g('translate(-1 4)', bar) + g('translate(8 8)', bar) + g('translate(4 -5)', bar) + glint(35, 11, 0.8);
}

function logArt(rich = false) {
  const bark = rich ? '#5c2d1d' : '#7a3f23';
  const top = rich ? '#9e5332' : '#c77f42';
  const ring = rich ? '#e6a86e' : '#f3c583';
  return p('M9 21 28 7C38 2 49 20 40 28L23 41Z', bark, '#2b140b', 1.7)
    + p('M10 21 28 8Q34 6 39 13L22 26Z', top)
    + p('M24 40 40 27 42 20 26 33Z', '#3f1e12')
    + l('M16 19 29 10 M24 27 35 19', '#f4c587', 1.6)
    + l('M21 22 33 13 M27 32 37 23', '#3b1c11', 1.4)
    + p('M8 21C18 14 32 31 23 40C13 47 0 29 8 21Z', ring, '#3b1c11', 1.7)
    + l('M11 25C15 20 26 32 21 37C16 40 7 29 11 25 M16 31C13 29 15 26 18 29', '#995329', 1.4);
}

function lumberArt(rich = false) {
  const face = rich ? '#d89b48' : '#e8b35a';
  const side = rich ? '#8a4c23' : '#b56d33';
  const board = p('M4 29 30 11 43 16V22L16 40 4 34Z', side, '#361b0e', 1.6)
    + p('M5 29 30 12 42 16 16 34Z', face)
    + l('M10 28 29 15 M16 34 40 17', '#ffebc0', 1.35)
    + l('M14 31 35 17', '#8b4e24', 1.2);
  return g('translate(1 4)', board) + g('translate(-1 -6)', board) + (rich ? glint(37, 10, 0.75) : '');
}

const wool = p('M10 35C2 34 1 20 9 18Q8 9 18 10C21 3 34 5 35 13C43 13 47 22 42 28Q45 37 35 38Q29 45 21 39Q12 43 10 35Z', '#d6c3a5', '#524030', 1.6)
  + p('M11 32Q4 30 7 22Q9 18 15 20Q10 14 15 12L19 13Q23 5 31 11Q35 16 29 19Q39 11 41 22Q42 29 35 28Q38 35 30 36Q25 36 22 33Q16 38 11 32Z', '#fbf3e4')
  + l('M12 31Q11 23 18 24 M25 27Q24 20 31 21 M22 34Q22 30 26 31', '#bba482', 1.6)
  + l('M21 12Q25 8 30 12 M9 24Q11 21 14 22', '#ffffff', 2.2);

const web = p('M24 4Q28 13 40 9Q36 20 45 25Q36 29 37 40Q27 36 20 44Q18 35 6 36Q12 26 3 18Q16 19 24 4Z', '#cde8f0', '#385269', 1.5)
  + l('M24 4 24 24 20 44 M3 18 24 24 45 25 M40 9 24 24 6 36 M37 40 24 24', '#60829e', 1.35)
  + l('M24 12Q27 17 34 15Q32 21 37 25Q31 28 33 34Q26 31 21 36Q19 30 13 31Q16 25 11 20Q18 21 24 12Z', '#7fa1bd', 1.35)
  + l('M6 18Q16 19 23 6 M24 13Q27 17 33 15', '#ffffff', 1.5)
  + glint(34, 15, 0.7, '#e0f2fe');

function leatherArt(sewn = false) {
  return p('M6 18 16 6Q23 13 33 5L43 14Q36 21 44 32L35 42Q25 34 14 43L5 32Q13 26 6 18Z', sewn ? '#8f4425' : '#a8532c', '#3d1a0f', 1.7)
    + p('M8 18 16 8Q24 15 33 7L41 14Q24 13 12 33Q14 23 8 18Z', sewn ? '#c46c3b' : '#da8449')
    + p('M14 39Q29 31 40 24L43 32 35 41Q24 33 15 41Z', '#632917')
    + `<path d="M11 18 16 11Q23 17 32 10L38 15Q33 22 39 31L34 37Q26 31 15 38L9 32Q15 25 11 18Z" fill="none" stroke="${sewn ? '#fde68a' : '#f4be7b'}" stroke-width="1.6" stroke-dasharray="2.8 3.6"/>`;
}

function clothArt(silk = false) {
  const [ink, dark, base, hi] = silk ? ['#2b1b4d', '#5b3996', '#8b5cf6', '#ddd6fe'] : ['#1f2d54', '#374c8c', '#5b76c7', '#c7d2fe'];
  return p('M5 33 7 17 28 7Q41 5 44 20L42 30 19 42Z', base, ink, 1.6)
    + p('M8 17 29 8Q37 7 41 15L18 27Z', hi)
    + p('M20 41 42 29 43 23 21 34Z', dark)
    + p('M7 17Q19 13 22 29L19 41 6 33 7 26Q12 23 16 28Q7 27 7 17Z', base, ink, 1.4)
    + l('M8 28 18 34 M20 25 40 15', '#eef2ff', 1.6)
    + p('M15 14 20 12Q29 13 33 22L32 35 27 38 28 25Q27 18 15 14Z', '#f4c152', '#784414', 1.1)
    + (silk ? glint(37, 11, 0.8, '#f5d0fe') : '');
}

const thread = p('M14 10H34L36 14H12Z M12 34H36L34 38H14Z', '#d49a52', '#4d2b12', 1.5)
  + p('M15 14H33V34H15Z', '#60a5fa', '#1e3a5f', 1.5)
  + l('M16 18H32 M16 22H32 M16 26H32 M16 30H32', '#bfdbfe', 1.8)
  + l('M33 28Q42 31 39 39Q35 43 29 41', '#93c5fd', 1.9);

const leaf = p('M23 35Q8 35 5 15Q24 17 23 35Z', '#10b981', '#064e3b', 1.5)
  + p('M7 16Q12 30 23 35Z', '#6ee7b7') + l('M11 22 24 36', '#065f46', 1.3);
const herb = g('rotate(62 23 34)', leaf) + g('rotate(92 23 34)', leaf)
  + g('rotate(22 23 34)', leaf) + leaf + l('M19 43Q25 34 26 23', '#065f46', 2.4)
  + p('M26 27Q17 26 16 13L23 16 26 5 31 14 39 10Q39 22 26 27Z', '#9333ea', '#3b0764', 1.4)
  + p('M25 23 19 15 24 18 26 9 30 16 36 13 28 23Z', '#d8b4fe') + glint(12, 11, 0.75);

const mushroom = p('M18 27H30L32 41Q24 44 16 41Z', '#f3e5c8', '#5c432b', 1.6)
  + p('M19 27H29V32Q24 34 19 32Z', '#d6c19e')
  + p('M6 27C6 12 16 6 24 6C32 6 42 12 42 27Q24 32 6 27Z', '#dc2626', '#4c0d12', 1.7)
  + p('M10 24C11 13 18 9 25 9C19 13 15 19 14 26Z', '#f87171')
  + p('M15 16A3 3 0 1 1 21 16A3 3 0 1 1 15 16Z M28 13A2.5 2.5 0 1 1 33 13A2.5 2.5 0 1 1 28 13Z M31 22A2.2 2.2 0 1 1 35.4 22A2.2 2.2 0 1 1 31 22Z', '#fef2f2');

const flower = g('translate(24 23)',
  [0, 60, 120, 180, 240, 300].map(a =>
    g(`rotate(${a})`, p('M0-3C-6-7-7-17 0-19C7-17 6-7 0-3Z', '#f472b6', '#701a4b', 1.3)
      + p('M0-6C-2-10-2-14 0-16C2-14 2-10 0-6Z', '#fbcfe8'))
  ).join('')
  + p('M-5 0A5 5 0 1 1 5 0A5 5 0 1 1 -5 0Z', '#facc15', '#854d0e', 1.4)) + glint(38, 10, 0.7);

function ear() {
  const grain = p('M23 27Q15 26 16 16Q24 19 23 27Z', '#eab308', '#713f12', 1.3)
    + l('M18 19 20 23', '#fef08a', 1.5);
  const pair = grain + g('translate(47 -2) scale(-1 1)', grain);
  return l('M23 42 24 10 M16 17 14 8 M31 14 34 6', '#713f12', 1.8)
    + p('M24 14Q17 10 24 2Q30 10 24 14', '#facc15', '#713f12', 1.3)
    + g('translate(0 -6)', pair) + pair + g('translate(0 6)', pair);
}
const wheat = g('rotate(-22 21 36) translate(3 6) scale(.8)', ear()) + g('rotate(28 21 36)', ear());

const fruit = p('M24 13C15 10 8 18 9 27C10 36 17 42 24 41C31 42 38 36 39 27C40 18 33 10 24 13Z', '#e11d48', '#4c0519', 1.6)
  + p('M14 20Q16 15 21 16Q16 20 15 27Q12 24 14 20Z', '#fda4af')
  + l('M24 13Q25 7 29 5', '#5c3a21', 2.2)
  + p('M25 10Q33 5 37 11Q31 15 25 10Z', '#22c55e', '#14532d', 1.2);

const fish = p('M34 24 44 14 42 24 44 34Z', '#60a5fa', '#1e3a5f', 1.5)
  + p('M5 24C11 13 28 12 36 24C28 36 11 35 5 24Z', '#93c5fd', '#1e3a5f', 1.7)
  + p('M8 23C14 15 26 15 33 22C24 20 15 21 8 23Z', '#e0f2fe')
  + p('M11 22A2 2 0 1 1 15 22A2 2 0 1 1 11 22Z', '#0f172a')
  + l('M20 19Q23 24 20 29 M26 20Q28 24 26 28', '#3b82f6', 1.4);

const meat = p('M9 28C7 17 17 9 28 10C38 11 43 20 39 30C35 39 20 42 12 36Z', '#dc2626', '#450a0a', 1.7)
  + p('M13 27C12 19 19 13 27 14C34 15 38 21 35 28C32 34 20 37 14 32Z', '#f87171')
  + p('M25 22C27 19 32 21 30 25C28 28 23 26 25 22Z', '#fef3c7', '#78350f', 1.2)
  + l('M18 19Q21 25 17 31', '#fee2e2', 1.6);

const food = p('M7 25H41C40 36 33 41 24 41C15 41 8 36 7 25Z', '#cbd5e1', '#334155', 1.6)
  + p('M9 25C10 19 17 17 24 17C31 17 38 19 39 25Z', '#f59e0b', '#78350f', 1.5)
  + p('M15 23Q24 19 33 23Z', '#fde68a')
  + l('M17 14Q15 10 18 7 M24 13Q22 9 25 6 M31 14Q29 10 32 7', '#94a3b8', 1.6);

function potion([ink, dark, base, hi, shine]) {
  return p('M19 6H29V11H19Z', '#c49052', '#4d2b12', 1.4)
    + p('M18 11H30V15L39 28C41 34 36 42 24 42C12 42 7 34 9 28L18 15Z', '#1e293b', '#94a3b8', 1.6)
    + p('M12 29L17 23H31L36 29C38 34 33 40 24 40C15 40 10 34 12 29Z', base, ink, 1.2)
    + p('M14 30Q18 26 24 27Q18 31 17 36Q13 34 14 30Z', hi)
    + l('M16 18 12 27', shine, 1.7) + glint(35, 13, 0.75);
}

function gem([ink, dark, base, hi, shine]) {
  return p('M24 5 39 17 34 40 24 44 14 40 9 17Z', base, ink, 1.7)
    + p('M24 6 38 17 24 22 10 17Z', hi)
    + p('M24 22 38 17 34 39 24 43Z', dark)
    + p('M10 17 24 22 15 39Z', base)
    + l('M16 15 24 9 31 14 M24 22V42', shine, 1.5)
    + glint(38, 10, 0.9, shine);
}

const bagIcon = p('M16 15C17 7 31 7 32 15', 'none', '#5c3317', 3.4)
  + p('M9 16Q9 12 14 12H34Q39 12 39 16L41 37Q41 42 35 42H13Q7 42 7 37Z', '#a45a2a', '#3d1c0a', 1.7)
  + p('M9 16Q9 12 14 12H34Q39 12 39 16L38 25Q24 29 10 25Z', '#cf7d40', '#3d1c0a', 1.4)
  + p('M20 21H28V30H20Z', '#f4c152', '#5c3317', 1.4)
  + p('M22 24H26V27H22Z', '#5c3317')
  + l('M13 18H35 M12 36H36', '#f4be7b', 1.3);

const chestIcon = p('M6 21H42V39Q42 41 39 41H9Q6 41 6 39Z', '#8a4b23', '#36190a', 1.6)
  + p('M6 21Q6 11 14 10H34Q42 11 42 21Z', '#b86c35', '#36190a', 1.6)
  + p('M6 19H42V24H6Z M12 10H16V41H12Z M32 10H36V41H32Z', '#e5a93c', '#5c3312', 1.2)
  + p('M20 18H28V29L24 32L20 29Z', '#fde047', '#6b3e11', 1.3)
  + p('M23 23A1.6 1.6 0 1 1 25 23L25.5 27H22.5Z', '#3b1c0a');

function fitting([ink, dark, base, hi, shine]) {
  return p('M10 11H38V20H28V37H20V20H10Z', base, ink, 1.6)
    + p('M11 12H37V16H11Z', hi)
    + p('M24 19H27V36H24Z', dark)
    + p('M14 15.5A1.8 1.8 0 1 1 17.6 15.5A1.8 1.8 0 1 1 14 15.5Z M30.4 15.5A1.8 1.8 0 1 1 34 15.5A1.8 1.8 0 1 1 30.4 15.5Z M22.2 31A1.8 1.8 0 1 1 25.8 31A1.8 1.8 0 1 1 22.2 31Z', shine, ink, 1);
}

const bone = p('M14 35C9 39 5 35 9 31C6 29 9 24 14 27L28 13C25 8 30 5 32 8C36 4 40 8 36 13C40 16 36 21 32 17L18 31C21 36 17 40 14 35Z', '#f1ece1', '#57534e', 1.6)
  + l('M16 29 30 15', '#ffffff', 1.8);

const tool = l('M11 39 33 17', '#9a5b2b', 4.4)
  + l('M11 39 33 17', '#d99652', 2)
  + p('M21 9Q33 7 40 16L36 23Q31 15 22 14Z', '#94a3b8', '#1e293b', 1.6)
  + l('M24 11Q33 10 38 16', '#f8fafc', 1.6);

const powder = p('M8 29Q24 16 40 29L37 39Q24 43 11 39Z', '#c084fc', '#4c1d95', 1.6)
  + p('M13 28Q24 20 35 28Q24 31 13 28Z', '#f3e8ff')
  + glint(24, 14, 0.8, '#e9d5ff');

const pouch = p('M18 15 12 6 21 8 25 4 29 8 36 6 30 15C48 33 38 42 24 42S0 33 18 15Z', '#9a5d36', '#3d1f10', 1.6)
  + p('M18 16Q9 27 12 34Q19 39 28 37Q36 34 27 16Z', '#cf8d48')
  + l('M15 15 33 14 M28 15 35 22', '#4a2410', 3.4)
  + l('M15 15 33 14 M28 15 35 22', '#fcd34d', 1.6)
  + p('M24 21 30 28 24 35 18 28Z', '#fde68a', '#6b3812', 1.3);

function defaultArt(name) {
  const n = String(name || '').replace(/\s/g, '');
  const metal = /미스릴/.test(n) ? P.mithril : /구리|동광/.test(n) ? P.copper : /은/.test(n) ? P.silver : /금/.test(n) ? P.gold : P.iron;
  const art =
    /주괴|합금/.test(n) ? ingot(metal)
    : /석탄|목탄/.test(n) ? ore(P.coal, false)
    : /광석|광물|원석/.test(n) ? ore(metal, metal !== P.iron)
    : /가방|배낭/.test(n) ? bagIcon
    : /보관함|상자|궤짝/.test(n) ? chestIcon
    : /장식|부품|못|리벳|나사|고리|경첩/.test(n) ? fitting(metal)
    : /통나무|원목/.test(n) ? logArt(/고급|단단|최상/.test(n))
    : /목재|판자|각목/.test(n) ? lumberArt(/고급|단단|최상/.test(n))
    : /양털|털뭉치/.test(n) ? wool
    : /거미줄/.test(n) ? web
    : /실크|옷감|천|원단/.test(n) ? clothArt(/실크|비단|고급/.test(n))
    : /실|끈|밧줄/.test(n) ? thread
    : /가죽/.test(n) ? leatherArt(/재봉|고급|질긴/.test(n))
    : /버섯/.test(n) ? mushroom
    : /허브|약초|잎|새싹/.test(n) ? herb
    : /꽃|장미|라벤더/.test(n) ? flower
    : /열매|사과|베리|딸기|포도|과일/.test(n) ? fruit
    : /^(밀|보리|밀이삭|쌀|옥수수)$/.test(n) ? wheat
    : /물고기|생선|연어|송어|붕어|잉어|새우|조개/.test(n) ? fish
    : /고기|스테이크|베이컨|소시지/.test(n) ? meat
    : /빵|수프|스튜|요리|케이크|파이|음식|구이|주스|차/.test(n) ? food
    : /포션|물약|비약|엘릭서|영약|병/.test(n) ? potion(/마나|정신/.test(n) ? P.sapphire : /스태|활력|생활/.test(n) ? P.emerald : P.ruby)
    : /보석|결정|룬|정수|에센스|수정|다이아|루비|사파이어|에메랄드|마석/.test(n) ? gem(/루비|화염|불/.test(n) ? P.ruby : /사파이어|빙결|물/.test(n) ? P.sapphire : /에메랄드|바람|자연/.test(n) ? P.emerald : P.amethyst)
    : /뼈|이빨|발톱|뿔|송곳니/.test(n) ? bone
    : /곡괭이|도끼|낫|망치|호미|도구|낚싯대/.test(n) ? tool
    : /염료|가루|분말|잉크|향신료/.test(n) ? powder
    : pouch;
  return `<svg data-item-art="${esc(name)}" aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 48 48" stroke-linejoin="round" stroke-linecap="round"><ellipse cx="24" cy="42" rx="16" ry="3" fill="#000" opacity=".32"/>${art}</svg>`;
}
