import {api,esc,icon,n,when} from './ui.js';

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

function cost(row,qty){
  if(!row?.in_stock)return '';
  const estimate=BigInt(row.unit_price)*BigInt(qty);
  if(!row.detail_at)return `<div class="sp-quote-sum">최저가 기준 <b>약 ${n(estimate)} 데카</b></div>
    <small>${n(row.unit_price)} × ${n(qty)}개 · 최저가 매물 수량 미확인</small>`;
  if(!row.tiers?.length)return '<span>가격대별 매물 수량 미확인</span>';
  let remaining=qty,total=0n;
  const tiers=row.tiers.map(t=>{
    const count=Math.min(t.qty,remaining);
    remaining-=count;
    total+=BigInt(count)*BigInt(t.unit_price);
    return `<span>${n(t.unit_price)} 데카 × ${n(t.qty)}개</span>`;
  });
  return `<div class="sp-quote-sum">${remaining?'확인된 소계':'가격대별 합계'} <b>${n(total)} 데카</b></div>
    <div class="sp-tiers">${tiers.join('')}</div>
    ${remaining?`<small class="sp-caution">${n(qty-remaining)}개 가격만 확인 · 남은 ${n(remaining)}개 비용 미정</small>`:''}`;
}

export function quoteHTML(entry,qty){
  if(!entry)return '<p class="sp-muted">저장된 시세가 없습니다. 게임 접속 후 시세를 조회하세요.</p>';
  if(!entry.rows.length)return `<span>일치하는 거래소 품목 없음</span><small>${quoteTime(entry)} 조회</small>`;
  return entry.rows.map((row,i)=>`<div class="sp-quote">
    <div><b>${priceLabel(row)}${row.in_stock?' / 개':''}</b> ${attributes(row)}
      <small>${quoteTime(entry,row)} 조회 · ${row.in_stock?'매물 있음':'품절'}</small></div>
    <button type="button" data-tier="${i}">${row.detail_at?'상세 갱신':'가격대 조회'}</button>
    <div class="sp-cost">${cost(row,qty)}</div></div>`).join('');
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
