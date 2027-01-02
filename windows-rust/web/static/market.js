import {api,esc,n,when} from './ui.js';

export const marketName=name=>{
  const length=Array.from(name.trim()).length;
  return length>=2&&length<=160&&!name.includes('"');
};

export async function prices(names,exact=true){
  if(!names.length||names.some(name=>!marketName(name)))throw Error('시세는 큰따옴표 없이 2~160자로 조회하세요.');
  if(names.length>20)throw Error('시세는 한 번에 20개 품목까지 조회할 수 있습니다.');
  return api('market/prices',{names,exact});
}

export const quoteTime=(entry,row)=>when(row?.detail_at||entry.checked_at);
export const quotes=entries=>entries.flatMap(entry=>entry.rows.length?entry.rows.map(row=>({entry,row})):[{entry,row:null}]);
export const attributes=row=>row?[row.rarity,row.star==null?'':`★${row.star}`,row.season,row.main_attribute_range]
  .filter(value=>value!==null&&value!==undefined&&value!=='').map(esc).join(' · '):'';
export const priceLabel=row=>!row?'일치 항목 없음':!row.in_stock?'품절':`${n(row.unit_price)} 데카`;
export const tiersHTML=row=>`<div class="mk-tiers">${row.tiers.map(t=>`<span>${n(t.unit_price)} 데카 × ${n(t.qty)}개</span>`).join('')}</div>`;

function cost(row,qty){
  if(!row.in_stock)return '';
  if(!row.tiers.length)return '<small>가격대 조회를 누르면 최대 3단계의 수량과 합계를 확인할 수 있습니다.</small>';
  let remaining=qty,total=0n;
  for(const t of row.tiers){
    const count=Math.min(t.qty,remaining);
    remaining-=count;
    total+=BigInt(count)*BigInt(t.unit_price);
  }
  return `<div class="mk-cost">
    ${tiersHTML(row)}
    <div>${n(qty-remaining)}개 ${remaining?'소계':'합계'} <b>${n(total)} 데카</b></div>
    ${remaining?`<small class="mk-caution">남은 ${n(remaining)}개의 가격은 확인되지 않았습니다.</small>`:''}
  </div>`;
}

function quoteHTML(entry,qty){
  if(!entry)return '<p>저장된 시세가 없습니다. 게임 접속 후 시세를 조회하세요.</p>';
  if(!entry.rows.length)return `<p>일치하는 거래소 품목 없음</p><small>${quoteTime(entry)} 조회</small>`;
  return entry.rows.map((row,i)=>`<div class="mk-quote">
    <div><b class="mk-deka">${priceLabel(row)}${row.in_stock?' / 개':''}</b> ${attributes(row)}
      <small>${quoteTime(entry,row)} 조회 · ${row.in_stock?'매물 있음':'품절'}</small></div>
    <button type="button" data-tier="${i}">${row.detail_at?'상세 갱신':'가격대 조회'}</button>
    ${cost(row,qty)}</div>`).join('');
}

// Only a click sends a game read. Always keep the last known entry on failure.
export function marketPanel(panel,name,qty,onChange){
  let current,sequence=0;
  const status=panel.querySelector('[role=status]'),refresh=panel.querySelector('[data-refresh]'),output=panel.querySelector('[data-quotes]');
  function draw(){
    output.innerHTML=quoteHTML(current,qty);
    output.querySelectorAll('[data-tier]').forEach(el=>el.onclick=()=>load(current.rows[+el.dataset.tier]));
  }
  async function load(row){
    const id=++sequence;
    const initial=row===undefined;
    if(!initial){
      refresh.disabled=true;
      output.querySelectorAll('button').forEach(el=>el.disabled=true);
    }
    status.textContent=initial?'저장된 시세를 확인하는 중입니다.':'거래소에서 조회 중입니다.';
    status.classList.remove('bad');
    try{
      const data=initial?await api('market'):row?await api('market/detail',{id:row.id}):await prices([name]);
      if(!initial)onChange?.(data.entries);
      if(!panel.isConnected||id!==sequence)return;
      current=data.entries.find(entry=>entry.name===name);
      status.textContent='';
    }catch(err){
      if(!panel.isConnected||id!==sequence)return;
      status.classList.add('bad');
      status.textContent=err.message;
    }finally{
      if(panel.isConnected&&id===sequence){
        refresh.disabled=false;
        draw();
      }
    }
  }
  refresh.onclick=()=>load(null);
  if(!marketName(name)){
    refresh.disabled=true;
    status.textContent='시세는 큰따옴표 없이 2~160자 품목만 조회할 수 있습니다.';
  }else load();
}
