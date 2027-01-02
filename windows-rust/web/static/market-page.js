import {$,api,button,esc,icon,n,state} from './ui.js';
import {itemArt} from './items.js';
import {attributes,priceLabel,prices,quotes,quoteTime,tiersHTML} from './market.js';

const fold=s=>String(s??'').normalize().toLowerCase().replace(/\s+/g,'');

function marketRows(list,busy){
  return `<table class="mk-table"><thead><tr>
    <th>거래소 품목</th><th>최저 단가</th><th>매물</th><th>가격대별 수량</th><th>마지막 조회</th><th>조회</th>
  </tr></thead><tbody>${list.map(({entry,row},i)=>`<tr>
    <td><span class="item"><span class="tile">${itemArt(entry.name)}</span>
      <span>${esc(entry.name)}<small>${attributes(row)}</small></span></span></td>
    <td data-label="최저 단가"><b class="mk-deka">${row?.in_stock?priceLabel(row):'—'}</b></td>
    <td data-label="매물">${row?.in_stock?'<span class="badge">매물 있음</span>':`<span class="tag">${priceLabel(row)}</span>`}</td>
    <td data-label="가격대별 수량">${row?.tiers.length?tiersHTML(row):row?.in_stock?'<small>상세 미조회</small>':'—'}</td>
    <td data-label="마지막 조회">${quoteTime(entry,row)}</td>
    <td><div class="actions">
      ${row?`<button type="button" data-tier="${i}" aria-label="${esc(entry.name)} 가격대 조회" ${busy?'disabled':''}>${row.detail_at?'상세 갱신':'가격대 조회'}</button>`:''}
      <button type="button" data-price="${i}" class="plain" aria-label="${esc(entry.name)} 최저가 갱신" title="최저가 갱신" ${busy?'disabled':''}>${icon('sync',16)}</button>
    </div></td>
  </tr>`).join('')}</tbody></table>`;
}

export async function renderMarket(){
  $('#app').innerHTML=`<section id="marketPage">
    <div class="titlebar"><div><h1>거래소 시세</h1>
      <div class="subtitle">최저 단가와 매물 유무를 확인하고 가격대별 수량을 최대 3단계까지 조회하세요.</div>
    </div></div>
    <form id="marketForm" class="panel">
      <label class="mk-title" for="marketName">${icon('trend',20)}거래소 검색</label>
      <label class="search">${icon('search')}<input id="marketName" type="search" placeholder="품목명 두 글자 이상" required list="marketItems"></label>
      <datalist id="marketItems"></datalist>
      <label class="mk-exact"><input type="checkbox" id="marketExact">정확 검색</label>
      <button type="submit" id="marketLookup" class="primary">시세 조회</button>
    </form>
    <section class="panel" id="marketPanel">
      <div class="bar"><h2><span id="marketTitle">저장된 시세</span><span class="badge" id="marketCount"></span></h2>
        <div class="filters">
          <label class="search">${icon('search')}<input id="marketSearch" type="search" aria-label="목록 필터" placeholder="목록에서 찾기"></label>
          ${button('marketCache','저장된 시세 전체','history','plain')}
        </div>
      </div>
      <div id="marketNotice" role="status" hidden></div>
      <div id="marketList"></div>
    </section>
    <p class="rc-tip">${icon('info',16)} 이 기기에 저장한 마지막 조회 결과입니다. 최저가를 다시 조회하면 이전 가격대별 수량은 초기화됩니다.</p>
  </section>`;
  const root=$('#marketPage'),list=$('#marketList'),search=$('#marketSearch'),notice=$('#marketNotice');
  const name=$('#marketName'),exact=$('#marketExact'),lookup=$('#marketLookup'),cache=$('#marketCache');
  let entries=[],selection=null,page=1,busy=false;
  function message(text='',warn=false){
    notice.textContent=text;
    notice.hidden=!text;
    notice.classList.toggle('bad',warn);
  }
  function draw(){
    const suggestions=new Set([...(state.stock?.rows||[]).map(r=>r.name),...entries.map(r=>r.name)]);
    $('#marketItems',root).innerHTML=[...suggestions].map(s=>`<option value="${esc(s)}"></option>`).join('');
    $('#marketTitle',root).textContent=selection?'시세 조회 결과':'저장된 시세';
    cache.innerHTML=selection?icon('history',16)+'저장된 시세 전체':icon('sync',16)+'저장 목록 새로고침';
    const query=fold(search.value);
    const all=quotes(selection||entries);
    const rows=all.filter(({entry,row})=>!query||[entry.name,row?.rarity,row?.season].some(s=>fold(s).includes(query)));
    $('#marketCount',root).textContent=rows.length===all.length?n(rows.length)+'건':n(rows.length)+' / '+n(all.length);
    const pageSize=12,last=Math.max(1,Math.ceil(rows.length/pageSize));
    page=Math.min(last,page);
    const shown=rows.slice((page-1)*pageSize,page*pageSize);
    const empty=all.length?'필터와 일치하는 항목이 없습니다.':selection?'해당 이름의 거래소 품목이 없습니다.':'아직 조회한 시세가 없습니다.';
    list.innerHTML=(rows.length?marketRows(shown,busy):
      `<div class="rc-empty">${icon('trend',32)}<b>${empty}</b>${all.length?button('marketClear','목록 필터 초기화','','plain'):'위에서 품목명을 입력하고 시세를 조회하세요.'}</div>`)+
      (last>1?`<div class="pager">
        <button id="marketPrev" aria-label="이전 페이지" ${page===1?'disabled':''}>${icon('left')}</button>${page} / ${last}
        <button id="marketNext" aria-label="다음 페이지" ${page===last?'disabled':''}>${icon('right')}</button></div>`:'');
    if(all.length&&!rows.length)$('#marketClear',root).onclick=()=>{search.value='';filter();};
    if(last>1){
      const move=offset=>{page+=offset;draw();$('#marketPanel',root).scrollIntoView({block:'start'});};
      $('#marketPrev',root).onclick=()=>move(-1);
      $('#marketNext',root).onclick=()=>move(1);
    }
    list.querySelectorAll('[data-price]').forEach(el=>el.onclick=()=>lookupPrice(shown[+el.dataset.price].entry.name,true));
    list.querySelectorAll('[data-tier]').forEach(el=>el.onclick=()=>lookupPrice(shown[+el.dataset.tier].entry.name,true,shown[+el.dataset.tier].row));
  }
  function filter(){page=1;draw();}
  async function request(operation,loading){
    if(busy)return;
    busy=lookup.disabled=cache.disabled=true;
    list.querySelectorAll('[data-tier],[data-price]').forEach(el=>el.disabled=true);
    message(loading);
    try{await operation();}
    catch(e){message(e.message,true);}
    finally{
      busy=lookup.disabled=cache.disabled=false;
      if(root.isConnected)draw();
    }
  }
  function reload(){
    return request(async()=>{
      entries=(await api('market')).entries;
      selection=null;page=1;search.value='';message();
    },'저장된 시세를 읽고 있습니다.');
  }
  function lookupPrice(query,isExact,row,fromForm=false){
    return request(async()=>{
      const result=row?await api('market/detail',{id:row.id}):await prices([query],isExact);
      const updates=new Map(result.entries.map(entry=>[entry.name,entry]));
      const merge=entry=>updates.get(entry.name)||entry;
      if(fromForm){
        page=1;search.value='';selection=result.entries;
        message(`“${query}” ${isExact?'정확 검색':'검색'} 결과입니다.`);
      }else{
        if(selection)selection=selection.map(merge);
        message(`“${query}” ${row?'가격대별 수량':'최저 단가'} 조회를 마쳤습니다.`);
      }
      const known=new Set(entries.map(entry=>entry.name));
      entries=[...result.entries.filter(entry=>!known.has(entry.name)),...entries.map(merge)];
    },'거래소에서 조회하고 있습니다.');
  }
  search.oninput=filter;
  $('#marketForm').onsubmit=e=>{
    e.preventDefault();
    lookupPrice(name.value.trim().normalize(),exact.checked,null,true);
  };
  cache.onclick=reload;
  await reload();
}
