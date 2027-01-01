// Original 48-unit silhouettes. Only static paths and palette values enter the markup.
const path = (d, fill, stroke = 'none', width = 1.6) =>
  `<path d="${d}" fill="${fill}" stroke="${stroke}" stroke-width="${width}"/>`;
const line = (d, color, width = 1.35) => path(d, 'none', color, width);
const group = (transform, body) => `<g transform="${transform}">${body}</g>`;
const star = path('M35 3 Q36 9 41 10 Q36 11 35 17 Q34 11 29 10 Q34 9 35 3', '#fffcef', '#b99961', .75);
const iron = ['#39475a', '#576981', '#8399af', '#becfdb', '#eefbff'];
const copper = ['#713c36', '#943f27', '#cf6942', '#f9a462', '#ffdf98'];
const gold = ['#854419', '#be6b16', '#ef9b15', '#fdd94e', '#fff6b0'];
const coal = ['#212131', '#2e3046', '#454863', '#686e87', '#a0a8bc'];

function ore([ink, dark, mid, light, shine], sparkle) {
  const stone = path('M3 28 8 17 22 9 31 12 38 25 34 37 17 41 5 36Z', mid, ink)
    + path('M4 28 9 17 22 10 31 13 18 21Z', light)
    + path('M4 28 18 21 13 32 6 35Z', light)
    + path('M17 40 13 32 27 29 31 13 37 25 34 36Z', dark)
    + path('M18 21 31 13 27 29Z M6 35 13 32 17 40Z', ink)
    + line('M8 21 10 18 22 11 26 12 M15 23 11 24 M16 31 22 30', shine, 2)
    + path('M25 37 29 26 37 22 44 29 43 37 33 41Z', dark, ink)
    + path('M26 36 30 27 37 23 35 32Z', light)
    + path('M35 32 37 23 43 29Z M26 36 35 32 33 40Z', mid)
    + line('M29 30 31 27 35 25', shine, 1.7);
  return stone + (sparkle ? star : '');
}

function bars([ink, dark, mid, light, shine]) {
  const bar = path('M3 30 6 23 24 14 34 17 36 24 16 35Z', mid, ink)
    + path('M6 23 24 15 34 17 16 27Z', light)
    + path('M16 27 34 17 35 24 16 34Z', dark)
    + path('M16 27 22 24 26 29 21 31Z', mid)
    + line('M6 23 16 26 33 17 M16 26V32 M16 19 24 15 29 16', shine, 1.7);
  return group('translate(0 3)', bar) + group('translate(9 8)', bar) + group('translate(4 -6)', bar);
}

const wool = path('M10 34C2 33 1 20 8 18Q7 9 17 10C20 3 33 5 34 13C42 12 47 21 42 27Q46 36 35 37Q29 45 21 39Q12 43 10 34Z', '#ead5ad', '#917253')
  + path('M11 31Q3 30 6 22Q8 18 14 20Q8 14 14 12L18 13Q22 4 30 10Q35 15 28 18Q38 10 41 21Q42 29 35 28Q38 36 30 36Q25 37 22 33Q15 39 11 31Z', '#fff7de')
  + line('M11 32Q9 23 17 23Q22 24 19 28 M17 19Q16 14 21 14 M25 27Q23 20 29 20Q36 21 32 26Q30 28 29 25 M22 35Q21 31 25 31', '#cfb48f', 1.9)
  + line('M21 12Q25 7 30 12 M8 24Q10 20 14 22 M28 31Q31 33 34 29', '#fff', 3);

const log = path('M9 21 27 7C38 1 50 20 40 28L24 41Z', '#97512d', '#5d3629')
  + path('M10 21 28 8Q34 5 39 12L22 25Z', '#d9944a')
  + path('M25 39 41 26 43 19 27 32Z', '#713e2c')
  + line('M16 19 28 10 M25 26 34 19 M36 18 40 14', '#f0b969', 2)
  + line('M22 21 32 13 M27 31 36 23 M29 35 35 30', '#683730', 1.65)
  + path('M8 21C18 14 33 32 24 40C13 48 -1 29 8 21Z', '#f5c27c', '#623826', 2)
  + line('M10 25C15 19 27 33 21 37C15 41 6 29 11 25 M17 32C12 30 14 26 18 30 M7 29 11 30 M23 38 20 35', '#ae6537', 1.65);

const plank = path('M3 28 30 10 43 15V21L16 40 3 34Z', '#94512c', '#6a3d27')
  + path('M4 28 30 11 42 15 16 34Z', '#efb65d') + path('M4 29 16 34V39L4 33Z', '#d98843')
  + line('M8 28 28 15 M15 31 26 24 33 21 39 16', '#bc7532') + line('M7 27 28 13 M16 34 40 17', '#ffe2a2');
const lumber = group('translate(1 4)', plank) + group('translate(0 -6)', plank);

const web = path('M23 4Q27 13 39 9Q35 20 45 25Q36 28 37 40Q27 35 20 44Q18 34 6 36Q12 26 3 18Q16 19 23 4Z', '#d9edf1', '#546f8c')
  + line('M23 4 23 24 20 44 M3 18 23 24 45 25 M39 9 23 24 6 36 M37 40 23 24 M23 12Q26 17 33 15Q31 21 36 25Q30 28 32 34Q25 31 21 36Q19 30 13 31Q16 25 11 20Q18 21 23 12Z M23 19 28 19 29 24 27 29 22 30 18 28 17 23Z', '#7694b0', 1.55)
  + line('M5 18Q16 19 22 6 M24 13Q26 18 32 16 M16 30 22 25 M21 36 24 33', '#fff', 1.6);

const leather = path('M5 18 15 6Q22 13 32 5L43 14Q36 21 44 32L35 42Q25 34 14 43L4 32Q13 26 5 18Z', '#af5731', '#683022')
  + path('M7 18 15 8Q24 15 32 7L41 14Q24 12 11 33Q14 23 7 18Z', '#db8748')
  + path('M13 39Q29 31 40 24L43 32 35 41Q24 32 15 41Z', '#8b3c28')
  + '<path d="M10 18 15 11Q23 17 32 10L38 15Q33 22 39 31L34 37Q26 31 15 38L9 32Q15 25 10 18Z" fill="none" stroke="#ffd38c" stroke-width="1.65" stroke-dasharray="2.8 3.8"/>';

const leaf = path('M23 35Q8 35 5 15Q24 17 23 35Z', '#36a180', '#28564e')
  + path('M6 16Q12 31 23 35Z', '#98da8b') + line('M11 22 24 36', '#215d54');
const herb = group('rotate(63 23 34)', leaf) + group('rotate(93 23 34)', leaf)
  + group('rotate(22 23 34)', leaf) + leaf + line('M19 43Q25 34 26 23', '#246253', 2.8)
  + path('M26 27Q17 26 16 13L23 16 26 5 31 14 39 10Q39 22 26 27Z', '#8755b9', '#4f4078')
  + path('M25 23 18 15 24 18 26 8 30 16 37 13 28 23Z', '#c99aef')
  + line('M26 16 26 11 M31 18 34 16', '#fff7fc', 2) + group('translate(-15 2) scale(.7)', star);

function ear() {
  const grain = path('M23 27Q15 26 16 16Q24 19 23 27Z', '#edaa32', '#995123', 1.35)
    + line('M18 19 20 23', '#ffe497', 1.7);
  const pair = grain + group('translate(47 -2) scale(-1 1)', grain);
  return line('M23 42 24 10 M16 17 14 8 M31 14 34 6', '#995123', 2)
    + path('M24 14Q17 10 24 1Q30 10 24 14', '#ffcf55', '#995123', 1.4)
    + group('translate(0 -6)', pair) + pair + group('translate(0 6)', pair);
}
const wheat = group('rotate(-23 21 36) translate(3 6) scale(.8)', ear()) + group('rotate(30 21 36)', ear());

const cloth = path('M4 33 6 17 28 7Q41 5 44 20L43 30 19 42Z', '#6177bd', '#383f70')
  + path('M7 17 29 8Q37 7 41 15L18 27Z', '#9da8eb')
  + path('M20 41 42 29 43 23 21 34Z', '#414e8e')
  + path('M6 17Q19 13 22 29L19 41 5 33 6 26Q11 23 15 28Q6 27 6 17Z', '#788ed6', '#394575')
  + line('M7 28 18 34 18 29 9 25Q5 17 12 20L17 25 M7 32 17 38 M20 25 40 15', '#d6dffe', 1.9)
  + path('M14 14 19 12Q28 13 32 22L31 35 26 38 27 25Q26 18 14 14Z', '#e2b45c', '#936035', 1.15);

const pouch = path('M18 15 12 6 21 8 25 4 29 8 36 6 30 15C50 34 39 42 24 42S-1 34 18 15Z', '#a96940', '#613d30')
  + path('M18 16Q7 27 11 34Q18 40 28 37Q37 34 27 16Z', '#df9f54')
  + line('M15 15 32 14 M28 15 35 22 M29 14 37 17', '#674334', 3.7)
  + line('M15 15 32 14 M28 15 35 22 M29 14 37 17', '#ffdf89', 1.8)
  + path('M22 21 28 28 22 35 16 28Z', '#ffdf89', '#894622');

export function itemArt(name) {
  const n = String(name).replace(/\s/g, '');
  const palette = /구리|동광/.test(n) ? copper : /금/.test(n) ? gold : iron;
  const art = /주괴/.test(n) ? bars(palette) : /석탄|목탄/.test(n) ? ore(coal, false)
    : /광석|광물/.test(n) ? ore(palette, palette !== iron) : /양털/.test(n) ? wool
    : /통나무/.test(n) ? log : /목재|판자/.test(n) ? lumber : /거미줄/.test(n) ? web
    : /가죽/.test(n) ? leather : /허브|약초/.test(n) ? herb : /^(밀|보리|밀이삭)$/.test(n) ? wheat
    : /옷감|실크|천조각/.test(n) ? cloth : pouch;
  return `<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 48 48" stroke-linejoin="round" stroke-linecap="round"><ellipse cx="24" cy="40" rx="17" ry="3.4" fill="#553318" opacity=".15"/>${art}</svg>`;
}
