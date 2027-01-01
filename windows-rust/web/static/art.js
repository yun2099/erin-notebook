// Small original inventory illustrations, drawn in a shared three-quarter view.
function scene(id, contents) {
  const gradients = {
    hide:['#eeb063','#c77a38','#874421'], edge:['#a45b28','#793d1c','#4d291e'],
    fabric:['#acc191','#618063','#355747'], gold:['#fff0a0','#e6ac50','#aa6226'],
    steel:['#99bed0','#5e8fa7','#2b516d'], wood:['#ffd085','#d4863c','#a35524'],
    jewel:['#bcffff','#42c9ba','#097979'], blue:['#65a2b0','#39728b','#204660'],
  };
  return `<svg class="art" viewBox="0 0 174 120" aria-hidden="true"><defs>${
    Object.entries(gradients).map(([key,c])=>`<linearGradient id="${id+key}" x2=".2" y2="1"><stop stop-color="${c[0]}"/><stop offset=".54" stop-color="${c[1]}"/><stop offset="1" stop-color="${c[2]}"/></linearGradient>`).join('')
  }</defs>
  <g fill="currentColor" opacity=".24"><ellipse cx="93" cy="104" rx="61" ry="7"/>
  <path d="M35 100Q10 90 13 78Q30 81 35 100M44 100Q21 79 30 67Q43 77 44 100M144 103Q151 81 168 85Q163 98 144 103M134 103Q136 82 154 74Q155 88 134 103"/></g>
  <path fill="currentColor" opacity=".7" d="m33 29 2 7 6 2-6 2-2 7-2-7-6-2 6-2ZM145 16l2 9 7 2-7 2-2 9-2-9-7-2 7-2ZM156 55l1 4 4 2-4 1-1 5-1-5-4-1 4-2Z"/>
  <g stroke-linejoin="round" stroke-linecap="round" stroke-width="1.8">${contents.replaceAll('url(#','url(#'+id)}</g></svg>`;
}
function bag(){
  return scene('bag',`<g stroke="#623719" transform="translate(2 -2) rotate(5 88 64)">
  <path fill="none" stroke-width="6" d="M73 25C75 8 100 8 100 24"/>
  <path fill="url(#edge)" d="M64 34Q41 37 46 84Q47 100 70 99L121 91Q141 31 107 30Z"/>
  <path fill="url(#hide)" d="M62 32Q51 46 51 87Q51 98 61 102Q86 111 113 103Q124 100 122 82L117 47Q113 27 94 27Z"/>
  <path fill="url(#edge)" d="M60 41L60 99L54 98Q39 94 42 79L45 51Z"/>
  <path fill="url(#hide)" d="M38 70Q35 98 53 97L59 94L58 65Z"/>
  <path fill="#b6753c" d="M38 68L58 64V75L49 81L37 78Z"/>
  <circle fill="#ffce69" cx="48" cy="76" r="2.5"/>
  <path fill="url(#hide)" d="M115 70L129 65Q139 70 134 91L123 96Z"/>
  <path fill="url(#edge)" d="M69 68H107L112 93Q110 103 93 104L70 102Q62 95 69 68Z"/>
  <path fill="url(#hide)" d="M71 73H109Q117 99 106 100H76Q64 96 71 73Z"/>
  <path fill="#e49b51" d="M69 72Q85 69 109 72L112 83L95 88L70 84Z"/>
  <path fill="#754022" d="M89 84L97 85L96 94L92 96L88 94Z"/>
  <path fill="url(#hide)" d="M53 36Q62 27 101 31Q124 36 122 61L99 70Q89 74 60 65L55 55Z"/>
  <path fill="none" stroke="#ffcf80" stroke-width="1.3" stroke-dasharray="3 3" d="M61 46L64 61Q88 69 100 65L117 59"/>
  <path fill="url(#edge)" d="M85 37H99L98 73L92 79L86 74Z"/>
  <path fill="url(#gold)" d="M83 60H101V73H83Z"/><path fill="#8d5328" d="M87 64H97V69H87Z"/>
  <path fill="url(#fabric)" stroke="#304936" d="M54 23Q44 35 57 45L117 45Q132 43 127 26Q123 18 112 19Z"/>
  <ellipse fill="url(#fabric)" stroke="#304936" cx="56" cy="34" rx="10" ry="12"/>
  <path fill="none" stroke="#36583e" d="M58 43Q47 35 55 29Q60 26 61 33Q60 40 55 35"/>
  <path fill="url(#hide)" d="M69 22L76 21Q86 31 77 45L70 45Q77 34 69 22M104 20L111 19Q123 30 113 45H106Q115 32 104 20Z"/>
  <path fill="none" stroke="#ffdfa4" d="M66 50L79 51M75 76L84 76M88 61H96"/>
  </g>`);
}
function chest(shared) {
  const panel=shared?'steel':'wood', trim=shared?'blue':'edge', line=shared?'#223c53':'#643718', metal=shared?'#a6dbdb':'#ffda87';
  return scene(shared?'pub':'pri',`<g stroke="${line}">
  <path fill="url(#${trim})" d="M39 62L115 71L141 58L138 96L111 108L41 97Z"/>
  <path fill="url(#${panel})" d="M42 59L112 67L139 53L137 91L112 103L42 93Z"/>
  <path fill="none" opacity=".55" d="M42 73L112 83L137 70M42 83L112 93L137 80"/>
  <path fill="none" stroke="${metal}" stroke-width="1" d="M46 75L110 84M46 85L110 94"/>
  <path fill="#14222b" stroke="none" opacity=".19" d="M112 69L139 55L137 91L112 104Z"/>
  <path fill="url(#${panel})" d="M36 60Q31 32 60 25Q67 23 75 24L123 29Q144 30 143 56L113 70Z"/>
  <path fill="url(#${trim})" d="M113 70Q109 41 123 30Q144 30 143 56Z"/>
  <path fill="none" stroke="${line}" opacity=".5" d="M37 46L112 55M44 34L117 42M56 27L122 34"/>
  <path fill="none" stroke="${metal}" stroke-width="1.6" d="M40 47L109 56M45 35L113 43"/>
  <path fill="url(#${trim})" d="M43 93L41 60Q36 30 65 24L75 24Q47 34 52 63L54 96ZM100 103L99 68Q96 37 113 28L124 29Q107 39 111 69L111 105Z"/>
  <path fill="url(#gold)" d="M36 55L112 64L143 50V59L112 74L36 64Z"/>
  <path fill="none" stroke="#ffe99b" d="M40 57L109 66M115 65L139 54"/>
  <path fill="url(#gold)" d="M39 87L54 89V99L39 97ZM99 96L111 97L121 93V103L111 108L99 106ZM132 88L140 84V96L132 99Z"/>
  <g fill="${metal}" stroke-width="1"><circle cx="48" cy="72" r="2.4"/><circle cx="105" cy="80" r="2.4"/><circle cx="47" cy="50" r="2.4"/><circle cx="104" cy="57" r="2.4"/></g>
  ${shared?`<path fill="url(#gold)" d="M77 46L93 65L77 85L60 62Z"/><path fill="url(#jewel)" d="M77 53L87 65L77 78L66 63Z"/><path fill="#befffa" stroke="none" d="M77 55L77 65L68 63Z"/><path stroke="#fff7b6" fill="none" d="M77 49V37M70 41L73 47M83 48L86 42"/>`:`<path fill="url(#gold)" d="M65 53L86 56V74L75 80L65 72Z"/><path fill="#452914" stroke="none" d="M74 66A4 4 0 1 1 78 66L79 72H73Z"/><path fill="none" stroke="#ffef9e" d="M68 57L82 59"/>`}
  </g>`);
}
function gold(){
  const stack=(x,y,count)=>Array.from({length:count},(_,i)=>`
    <g transform="translate(${x} ${y-i*11})" stroke="#965821">
      <path d="M-29 0V9C-29 25 29 25 29 9V0Z" fill="url(#gold)"/>
      <path d="M-20 9v7M-10 12v6M0 13v6M10 12v6M20 9v7" stroke="#b16b26"/>
      <ellipse rx="29" ry="12" fill="#ffce57"/>
      <ellipse rx="22" ry="8" fill="#ea9f32" stroke="#fff193"/>
      <path d="M-12 0 0-6 12 0 0 6Z" fill="#ffed92" stroke="none"/>
    </g>`).join('');
  return scene('coin',stack(101,72,6)+stack(61,84,3)+`
    <g transform="rotate(-20 119 79)" stroke="#925722">
      <circle cx="119" cy="79" r="25" fill="url(#gold)"/>
      <circle cx="119" cy="79" r="19" stroke="#fff1a8" fill="#efa42b"/>
      <path d="M119 64 130 79 119 94 108 79Z" fill="#ffec92"/>
    </g><path fill="#ffffd7" d="M115 8l3 9 9 3-9 3-3 9-3-9-9-3 9-3Z"/> `);
}
export const art = { bag:bag(), personal:chest(false), shared:chest(true), gold:gold() };
