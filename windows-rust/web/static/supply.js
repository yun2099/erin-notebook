import {$,action,api,button,esc,icon,n,run,state,toast,when} from './ui.js';
import {itemArt} from './items.js';
import {available,bulk,days,editor,kinds,periodInfo,record,seller,settings} from './merchant.js';
import {attributes,priceLabel,prices,quotes,quoteTime} from './market.js';
import {compare} from './compare.js';

let kind='trade';
const collator=new Intl.Collator('ko',{numeric:true});
const fold=s=>String(s||'').normalize().toLowerCase().replace(/\s+/g,'');
const item=(name,sub)=>`<span class="item"><span class="tile">${itemArt(name)}</span><span>${esc(name)}<small>${sub}</small></span></span>`;
const edit=(i)=>`<button type="button" class="plain" data-offer-edit="${i}">편집</button>`;
const compareButton=i=>`<button type="button" class="plain" data-compare="${i}">조달 비교 ${icon('right',13)}</button>`;

// A null remaining count means either an unlimited offer or no known profile.
// Never treat it as zero, or infer an unused daily limit from the game.
function matchesStatus(r,status){
  switch(status){
    case 'available':return r.possible===true;
    case 'remaining':return r.remaining!=null&&r.remaining>0;
    case 'exhausted':return r.remaining===0;
    case 'insufficient':return r.affordable===false;
    default:return true;
  }
}

function offerRows(list,trade){
  return `<table class="sp-table"><thead><tr><th>${trade?'획득 아이템':'상품'}</th>
    <th>${trade?'1회 요구 재료':'구매 가격'}</th><th>1회 가능 여부</th><th>이용 한도</th><th>관리</th></tr></thead>
    <tbody>${list.map((r,i)=>`<tr>
      <td>${item(r.name+' × '+n(r.qty),seller(r))}</td>
      <td data-label="${trade?'재료':'가격'}">${trade?
        r.materials.map(m=>`<div>${esc(m.name)} × ${n(m.qty)}<small>${state.id?'보유 '+n(m.owned):'보유량 미확인'}</small></div>`).join(''):
        `<b class="sp-gold">${n(r.price)} 골드</b><small>${r.qty>1?`${n(r.qty)}개 묶음`:'개당 가격'}</small>`}</td>
      <td data-label="상태">${r.remaining===0?`<span class="sp-finished">${icon('check',14)}횟수 소진</span>${r.affordable===false?`<small>${trade?'재료':'골드'} 부족</small>`:''}`:available(r)}<div>${compareButton(i)}</div></td>
      <td data-label="한도">${periodInfo(r)}
        <small>${r.scope==='server'?'서버':'캐릭터'} · ${!state.id?'캐릭터 미선택':n(r.used)+'회 이용'}</small></td>
      <td><div class="actions">${edit(i)}<button type="button" data-offer-log="${i}"
        ${state.id?'':'disabled title="재고 관리에서 캐릭터를 등록하세요."'}>${trade?'교환':'구매'} 기록</button></div></td>
      </tr>`).join('')}</tbody></table>`;
}

function marketRows(list){
  return `<table class="sp-table"><thead><tr><th>거래소 품목</th><th>최저 단가</th><th>매물</th><th>마지막 조회</th><th>관리</th></tr></thead>
    <tbody>${list.map(({entry,row},i)=>`<tr>
      <td>${item(entry.name,attributes(row))}</td>
      <td data-label="단가"><b class="sp-deka">${row?.in_stock?priceLabel(row):'—'}</b></td>
      <td data-label="매물">${row?.in_stock?'<span class="badge">매물 있음</span>':`<span class="tag">${priceLabel(row)}</span>`}
        ${row?.detail_at&&row.tiers.length?`<small>최저가 ${n(row.tiers[0].qty)}개</small>`:''}</td>
      <td data-label="조회">${quoteTime(entry,row)}</td>
      <td><div class="actions">${compareButton(i)}
        <button type="button" data-price="${i}" aria-label="${esc(entry.name)} 시세 갱신">${icon('sync',15)}갱신</button></div></td>
    </tr>`).join('')}</tbody></table>`;
}

export async function renderSupply(){
  const character_id=state.id;
  $('#app').innerHTML=`<section id="supplyPage">
    <div class="titlebar"><div><h1>조달 관리</h1><div class="subtitle">교환·구매 한도를 기록하고 재료를 구하는 방법을 비교하세요.</div></div>
      <div id="spGold"></div></div>
    <form id="supplyQuick" class="panel">
      <div class="sp-query-label">${icon('trend',20)}<b>재료 찾기</b></div>
      <label class="search">${icon('search')}<input id="supplyName" aria-label="찾을 아이템" type="search" placeholder="아이템명 입력" maxlength="160" required list="spItems"></label>
      <datalist id="spItems"></datalist>
      <label class="sp-qty">필요 수량<input id="supplyQty" aria-label="필요 수량" type="number" min="1" step="1" max="1000000000" value="1" required></label>
      <button type="submit" id="supplyCompareButton">${icon('grid')}조달 비교</button>
      ${button('supplyPrices','거래소 시세 조회','trend','primary')}
      <small>조달 비교는 정확한 이름으로, 시세는 두 글자 이상으로 검색하세요. 가격대별 수량은 조달 비교에서 확인할 수 있습니다.</small>
    </form>
    <div class="sp-toolbar">
      <div class="tabs" aria-label="조달 항목">${Object.entries(kinds).map(([key,label])=>
        `<button type="button" data-supply-tab="${key}">${label}</button>`).join('')}</div>
      <div class="actions" id="spControls">
        ${button('supplyConfig','초기화 기준','clock','plain')}
        ${button('supplyImport','일괄 등록','sheet')}
        ${button('supplyAdd','항목 추가','plus','primary')}
      </div>
    </div>
    <section class="panel" id="spPanel">
      <div class="bar"><h2><span id="supplyTitle"></span><span class="badge" id="supplyCount"></span></h2>
        <div class="filters">
          <label class="search">${icon('search')}<input id="supplySearch" type="search" aria-label="조달 목록 필터"></label>
          <label class="select" id="periodFilter">${icon('filter',15)}
            <select id="supplyPeriod" aria-label="제한 주기"><option value="">전체 주기</option><option value="daily">일일</option>
              <option value="weekly">주간</option><option value="unlimited">무제한</option></select>${icon('down',14)}
          </label>
          <label class="select" id="statusFilter">${icon('filter',15)}
            <select id="supplyStatus" aria-label="조달 상태"><option value="">전체 상태</option>
              <option value="available">이용 가능</option><option value="remaining">횟수 남음</option>
              <option value="exhausted">횟수 소진 (완료)</option><option value="insufficient">재료·골드 부족</option>
            </select>${icon('down',14)}
          </label>
          <button type="button" id="supplyReload" class="plain" aria-label="저장된 목록 새로고침">${icon('sync',17)}</button>
        </div>
      </div>
      <div id="supplyLimits" role="status" hidden></div>
      <div id="supplyNotice" role="status" hidden></div>
      <div id="supplyList"></div>
    </section>
    <p id="supplyNote"></p>
  </section>`;
  const root=$('#supplyPage'),list=$('#supplyList'),search=$('#supplySearch'),period=$('#supplyPeriod');
  const status=$('#supplyStatus'),limits=$('#supplyLimits');
  const name=$('#supplyName'),qty=$('#supplyQty'),notice=$('#supplyNotice'),lookup=$('#supplyPrices');
  const mounted=()=>root.isConnected&&state.id===character_id;
  let data=null,entries=[],selection=null,page=1,revision=0,marketRequest=0;
  const hasMarket=()=>kind==='market';
  function message(text='',warn=false){
    notice.textContent=text;notice.hidden=!text;notice.classList.toggle('bad',warn);
  }
  function controls(){
    root.querySelectorAll('[data-supply-tab]').forEach(btn=>{
      const active=btn.dataset.supplyTab===kind;
      btn.classList.toggle('active',active);btn.setAttribute('aria-pressed',active);
    });
    $('#spControls',root).hidden=$('#periodFilter',root).hidden=$('#statusFilter',root).hidden=hasMarket();
    status.disabled=!character_id;
    $('#supplyConfig',root).disabled=!data;
    $('#supplyAdd',root).innerHTML=icon('plus')+(kind==='trade'?'교환 추가':'상품 추가');
    $('#supplyTitle',root).textContent=hasMarket()?(selection?'시세 조회 결과':'마지막 조회 시세'):kinds[kind]+' 목록';
    search.placeholder=hasMarket()?'조회한 품목 검색':'아이템, NPC, 지역 검색';
  }
  function draw(){
    if(!mounted())return;
    controls();
    const suggestions=new Set([...(state.stock?.rows||[]).map(r=>r.name),...(data?.offers||[]).map(r=>r.name),...entries.map(r=>r.name)]);
    $('#spItems',root).innerHTML=[...suggestions].map(s=>`<option value="${esc(s)}"></option>`).join('');
    $('#spGold',root).innerHTML=`<span>보유 골드<small>${when(data?.gold_at)}</small></span><b>${n(data?.gold)} <span>G</span></b>`;
    const note=$('#supplyNote',root);
    if(hasMarket())note.textContent='마지막으로 연결한 거래소의 조회 결과입니다. 게임 내 시세는 최대 5초 간격으로 갱신되며 실제 구매 가격은 매물 수량에 따라 달라집니다.';
    else if(data){
      const info=!character_id?'재고 관리에서 캐릭터를 등록하면 이용 횟수를 기록할 수 있습니다.':data.stock_partial?'일부 재고만 확인되었습니다.':'기록은 보유 재료와 골드 수량을 바꾸지 않습니다.';
      note.textContent=`매일 ${data.reset_hour}시 · 매주 ${days[data.reset_day-1]}요일 ${data.reset_hour}시 초기화 (한국 시간) · ${info}`;
    }
    const h=hasMarket(),q=fold(search.value);
    const all=h?quotes(selection||entries):(data?.offers||[]).filter(r=>r.kind===kind);
    const limited=!h&&character_id?all.filter(r=>r.period!=='unlimited'&&r.remaining!=null):[];
    limits.hidden=!limited.length;
    if(limited.length){
      const used=limited.filter(r=>r.remaining===0).length;
      limits.innerHTML=`<span>${icon('history',16)}직접 기록 기준</span>
        <span>일일·주간 제한 <b>${n(limited.length)}건</b> 중</span>
        <span>횟수 소진 <b>${n(used)}건</b></span><span>잔여 있음 <b>${n(limited.length-used)}건</b></span>
        <small>이 탭 전체 · 게임 내 완료 여부는 자동 조회되지 않습니다.</small>`;
    }else limits.replaceChildren();
    const rows=all.filter(r=>{
      if(!h&&period.value&&period.value!==r.period)return false;
      if(!h&&!matchesStatus(r,status.value))return false;
      const values=h?[r.entry.name,r.row?.rarity,r.row?.season]:[r.name,r.npc,r.region,r.variant,...r.inputs.map(i=>i.name)];
      return !q||values.some(s=>fold(s).includes(q));
    });
    if(!h)rows.sort((a,b)=>collator.compare(a.name,b.name)||collator.compare(a.npc,b.npc));
    $('#supplyCount',root).textContent=rows.length===all.length?n(rows.length)+'건':n(rows.length)+' / '+n(all.length);
    const pageSize=12,last=Math.max(1,Math.ceil(rows.length/pageSize));
    page=Math.min(last,page);
    const shown=rows.slice((page-1)*pageSize,page*pageSize);
    const empty=all.length?'조건에 맞는 항목이 없습니다.':h?(selection?'조회한 이름과 일치하는 거래소 품목이 없습니다.':'아직 조회한 시세가 없습니다.'):
      data?'아직 등록한 항목이 없습니다.':'목록을 확인하고 있습니다.';
    list.innerHTML=(rows.length?(h?marketRows(shown):offerRows(shown,kind==='trade')):
      `<div class="rc-empty">${icon(h?'trend':'sheet',32)}<b>${empty}</b>${!all.length?
        h?'위에서 아이템명을 입력하고 거래소 시세를 조회하세요.':data?'직접 추가하거나 일괄 등록에서 예제 표를 확인하세요.':'':button('supplyClear','필터 초기화','','plain')}</div>`)+
      (last>1?`<div class="pager">
        <button id="spPrev" aria-label="이전 페이지" ${page===1?'disabled':''}>${icon('left')}</button>${page} / ${last}
        <button id="spNext" aria-label="다음 페이지" ${page===last?'disabled':''}>${icon('right')}</button></div>`:'');
    if($('#supplyClear',root))action('#supplyClear',reset);
    if(last>1){
      const move=offset=>{page+=offset;draw();$('#spPanel',root).scrollIntoView({block:'start'});};
      $('#spPrev',root).onclick=()=>move(-1);$('#spNext',root).onclick=()=>move(1);
    }
    list.querySelectorAll('[data-offer-edit]').forEach(el=>el.onclick=()=>editor(kind,shown[+el.dataset.offerEdit],done));
    list.querySelectorAll('[data-offer-log]').forEach(el=>el.onclick=run(()=>record(shown[+el.dataset.offerLog],done)));
    list.querySelectorAll('[data-price]').forEach(el=>el.onclick=run(()=>lookupPrices(shown[+el.dataset.price].entry.name,true)));
    list.querySelectorAll('[data-compare]').forEach(el=>el.onclick=()=>{
      if(!qty.reportValidity())return;
      const row=shown[+el.dataset.compare];
      name.value=h?row.entry.name:row.name;
      compare(name.value,+qty.value,{},merge);
    });
  }
  function filter(){page=1;draw();}
  function reset(){search.value=period.value=status.value='';filter();}
  function switchTab(tab){
    kind=tab;selection=null;message();reset();
  }
  function done(book,hint){
    if(!mounted())return;
    revision++;data=book;message();draw();toast(hint);
  }
  function merge(updated){
    if(!mounted())return;
    const grouped=new Map(updated.map(e=>[e.name,e]));
    entries=[...updated,...entries.filter(e=>!grouped.has(e.name))];
    if(selection)selection=selection.map(e=>grouped.get(e.name)||e);
    draw();
  }
  async function reload(){
    const seq=++revision;
    try{
      const [book,cache]=await Promise.all([api('merchant/read',{character_id}),api('market')]);
      if(!mounted()||revision!==seq)return;
      data=book;entries=cache.entries;
      if(selection)selection=selection.map(e=>entries.find(r=>r.name===e.name)||e);
      draw();
    }catch(e){if(mounted()&&revision===seq)message(e.message,true);}
  }
  async function lookupPrices(query,exact=false){
    if(!query.trim())throw Error('시세를 조회할 품목명을 입력하세요.');
    const id=++marketRequest;
    lookup.disabled=true;lookup.textContent='조회 중…';
    try{
      const result=await prices([query.trim().normalize()],exact);
      if(!mounted()||marketRequest!==id)return;
      merge(result.entries);
      if(!exact){
        switchTab('market');selection=result.entries;draw();
        message(`“${query}” 시세를 조회했습니다. 저장된 전체 목록은 거래소 시세 탭을 다시 누르면 볼 수 있습니다.`);
      }else message('현재 시세로 갱신했습니다.');
    }finally{
      if(mounted()&&marketRequest===id){
        lookup.disabled=false;
        lookup.innerHTML=icon('trend')+'거래소 시세 조회';
      }
    }
  }
  root.querySelectorAll('[data-supply-tab]').forEach(btn=>btn.onclick=()=>{
    switchTab(btn.dataset.supplyTab);reload();
  });
  search.oninput=period.onchange=status.onchange=filter;
  $('#supplyQuick').onsubmit=run(()=>{
    if(!name.value.trim())throw Error('비교할 품목을 입력하세요.');
    compare(name.value.trim().normalize(),+qty.value,{},merge);
  });
  lookup.onclick=()=>run(()=>lookupPrices(name.value))();
  action('#supplyReload',()=>{selection=null;message();return reload();});
  action('#supplyAdd',()=>editor(kind,null,done));
  action('#supplyImport',()=>bulk(kind,done));
  action('#supplyConfig',()=>settings(data,done));
  draw();
  await reload();
  // Re-read the current period when a reset passes, including after sleep.
  const resetPoll=setInterval(()=>{
    if(!mounted()){clearInterval(resetPoll);return;}
    if(!document.hidden&&data?.offers.some(r=>r.reset_at&&Date.parse(r.reset_at)<=Date.now()))reload();
  },10000);
}
