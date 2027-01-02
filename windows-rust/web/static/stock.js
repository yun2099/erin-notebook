import {$,action,api,button,dialog,esc,field,filePicker,icon,keys,modal,n,places,readFile,run,simpleTable,source,state,title,toast,when} from './ui.js';
import {renderStockTrend} from './chart.js';
import {art} from './art.js';
import {itemArt} from './items.js';

let location='',query='',sort='subtotal',sign=-1,page=1;
const perPage=12;
const data=()=>state.stock?.rows||[];
const sum=(rows,k)=>rows.reduce((s,r)=>s+(r[k]||0),0);
function card(k){
  const info=state.stock?.locations[k], rows=data();
  const known=info?.captured_at;
  const qty=known?n(sum(rows,k)):'—';
  const hint=info?.status==='failed'?'조회 실패':known?`${n(rows.filter(r=>r[k]>0).length)}종`:'미조회';
  return `<button data-place="${k}" class="store ${k}" aria-pressed="false" title="${places[k]}에 있는 재료만 보기">
    <span class="card-text"><span class="store-name">${places[k]}</span><span class="store-qty ${size(qty)}">${qty}<small>개</small></span>
    <span class="store-meta">${hint}${info?.captured_at?' · '+when(info.captured_at):''}</span></span>${art[k]}</button>`;
}
const size=value=>value.length>10?'long':value.length>6?'medium':'';
function goldCard(){
  const amount=n(state.stock?.gold);
  return `<div class="store currency"><span class="card-text">
    <span class="store-name">보유 골드</span>
    <span class="store-qty ${size(amount)}"><span id="goldAmount">${amount}</span><small>G</small></span>
    <span class="store-meta" id="goldAt">${when(state.stock?.gold_at)}</span></span>${art.gold}</div>`;
}
function detail(row){
  const meta=state.stock?.locations;
  modal(row.name,`<div class="detail"><span class="tile">${itemArt(row.name)}</span><b>${row.total==null?'확인분':'총 보유량'} ${n(row.subtotal)}개</b>${esc(row.variant)} ${row.external_id?'ID '+esc(row.external_id):''}</div>
  ${simpleTable(['위치','수량','출처','마지막 조회'],keys.map(k=>[places[k],n(row[k]),source[meta[k].source]||'—',when(meta[k].captured_at)]))}
  ${keys.filter(k=>meta?.[k].error).map(k=>`<p class="warn">${places[k]} · ${esc(meta[k].error)}</p>`).join('')}
  <div id="stockTrend"></div>`);
  renderStockTrend($('#stockTrend'),row.item_id);
}
function ledger(){
  const rows=data().filter(r=>(!location||r[location]>0)&&[r.name,r.variant,r.external_id].some(v=>String(v??'').toLowerCase().includes(query.toLowerCase())));
  rows.sort((a,b)=>sign*(sort==='name'?a.name.localeCompare(b.name,'ko'):(a[sort]||0)-(b[sort]||0)));
  const last=Math.max(1,Math.ceil(rows.length/perPage));
  page=Math.min(page,last);
  const slice=rows.slice((page-1)*perPage,page*perPage);
  $('#count').textContent=rows.length+'종';
  const complete=keys.every(k=>state.stock?.locations[k]?.captured_at);
  const headers={name:'아이템명',...places,subtotal:complete?'총합':'확인분 소계'};
  $('#ledger').innerHTML=`<div class="scroll"><table class="inventory"><thead><tr>${Object.entries(headers).map(([k,label])=>
    `<th aria-sort="${sort!==k?'none':sign===1?'ascending':'descending'}"><button data-sort="${k}">${label}${icon(sort===k?(sign===1?'up':'down'):'sort',15)}</button></th>`).join('')}</tr></thead>
    <tbody>${slice.map((row,i)=>`<tr data-i="${i}"><td><button class="item"><span class="tile">${itemArt(row.name)}</span><span>${esc(row.name)}${row.variant||row.external_id?`<small>${esc(row.variant)} ${esc(row.external_id)}</small>`:''}</span></button></td>
    ${keys.map(k=>`<td class="${row[k]?'':'muted'}">${n(row[k])}</td>`).join('')}<td><strong>${n(row.subtotal)}</strong>${icon('right',16)}</td></tr>`).join('')||
    `<tr><td class="empty" colspan="5">${data().length?'조건에 맞는 재료가 없습니다.':state.id?'표시할 재료가 없습니다.':'<div class="empty-ledger">'+icon('box',32)+'<b>아직 저장된 재고가 없습니다.</b><span>게임에서 가방과 보관함을 조회하거나 파일을 가져오세요.</span></div>'}</td></tr>`}</tbody></table></div>
    ${last>1?`<div class="pager"><button id="prev" aria-label="이전 페이지" ${page===1?'disabled':''}>${icon('left')}</button>${page} / ${last}<button id="next" aria-label="다음 페이지" ${page===last?'disabled':''}>${icon('right')}</button></div>`:''}`;
  document.querySelectorAll('[data-sort]').forEach(el=>el.onclick=()=>{sign=sort===el.dataset.sort?-sign:el.dataset.sort==='name'?1:-1;sort=el.dataset.sort;page=1;ledger();});
  document.querySelectorAll('[data-i]').forEach(el=>el.onclick=()=>detail(slice[Number(el.dataset.i)]));
  document.querySelectorAll('[data-place]').forEach(el=>el.setAttribute('aria-pressed',String(el.dataset.place===location)));
  $('#loc').value=location;
  if(last>1){
    $('#prev').onclick=()=>{page--;ledger();};
    $('#next').onclick=()=>{page++;ledger();};
  }
}
async function history(){
  const id=state.id,runs=await api('history?character_id='+id);
  if(state.id!==id)return;
  const show=()=>{
    modal('동기화 기록',simpleTable(['조회 시각','출처',...Object.values(places)],runs.map((r,i)=>[
      button('run'+i,when(r.captured_at)+' · #'+r.run_id,'history','plain'),source[r.source]||'—',
      ...keys.map(k=>r.locations[k]?r.locations[k].status==='ok'?'완료':`<span class="bad">실패 · ${esc(r.locations[k].error)}</span>`:'—')
    ]))+'<p>조회 시각을 누르면 해당 시점까지 확인된 재고를 볼 수 있습니다.</p>');
    runs.forEach((r,i)=>action('#run'+i,async()=>{
      const snapshot=await api('inventory?character_id='+id+'&run_id='+r.run_id);
      if(!dialog.open||!$('#run'+i))return;
      modal('재고 이력 · '+when(r.captured_at),
        `<p>조회되지 않은 위치에는 이 시점까지의 마지막 정상 수량을 표시합니다.</p>
        ${snapshot.gold!=null?`<p>보유 골드 <b>${n(snapshot.gold)} G</b> · ${when(snapshot.gold_at)}</p>`:''}`+
        simpleTable(['아이템명',...Object.values(places),'확인분 소계'],snapshot.rows.map(row=>[
          [row.name,row.variant,row.external_id].filter(Boolean).map(esc).join(' · '),...keys.map(k=>n(row[k])),n(row.subtotal)
        ]))+`<div class="end">${button('back','동기화 기록','left')}</div>`);
      action('#back',show);
    }));
  };
  show();
}
export function renderStock(refresh){
  const locations=Object.values(state.stock?.locations||{}), last=locations.map(l=>l.captured_at).filter(Boolean).sort().at(-1);
  const sub=state.id?`${icon('clock',15)} 마지막 조회 ${when(last)} <button class="plain history" id="history">동기화 기록 ${icon('right',14)}</button>`:
    '보유 재료를 위치별로 확인하고 검색하세요.';
  let warn='';
  if(locations.some(l=>l.status==='failed'))warn='조회에 실패한 위치는 마지막으로 확인한 수량을 표시합니다.';
  if(locations.some(l=>!l.captured_at))warn+=' 미조회 위치는 합계에서 제외합니다.';
  if(new Set(locations.map(l=>l.run_id).filter(Boolean)).size>1)warn+=' 위치별 조회 시각이 다릅니다. 이동한 재료는 중복될 수 있습니다.';
  $('#app').innerHTML=title('stock',sub,
    button('importStock','가져오기','upload')+
    (state.id?`<a class="btn" href="/api/inventory.csv?character_id=${state.id}">${icon('download')}CSV 내보내기</a>`:
      `<button type="button" disabled title="저장한 재고가 있어야 내보낼 수 있습니다.">${icon('download')}CSV 내보내기</button>`)+
    button('sync','재고 동기화','sync','primary'))+
    `<section class="cli-note" id="cliNote" aria-label="공식 CLI 자료 수집">
      <div class="cli-intro"><span class="cli-file">${icon('user',22)}</span>
        <div><b id="targetLabel">공식 CLI 연동</b><p id="cliHint">연결 상태를 확인하고 있습니다.</p>
          <div id="targetActions" hidden>
            ${button('editTarget','저장 대상 편집','user','plain')}${button('newTarget','새 저장 대상','plus','plain')}
          </div>
        </div>
      </div>
      <div class="cli-links">
        <button type="button" id="showWorks" aria-haspopup="dialog">${icon('clock',17)}가공 현황</button>
        <button type="button" id="masterHelp" aria-haspopup="dialog">${icon('sheet',17)}마스터 데이터 1회 수집</button>
        <button type="button" class="plain" id="openBundle" aria-haspopup="dialog">${icon('download',16)}CLI 묶음 받기</button>
      </div>
    </section>
    <p id="syncWarning" class="warn" role="status" hidden></p>
    <div class="stores">${keys.map(card).join('')}${goldCard()}</div>
    <div id="bagWeight" hidden></div>
    ${warn?`<p class="warn">${warn}</p>`:''}
    <section class="panel"><div class="bar"><h2>보유 재료 <span id="count" class="badge"></span></h2>
    <div class="filters"><label class="search">${icon('search')}<input id="search" type="search" aria-label="아이템 검색" placeholder="아이템 검색" value="${esc(query)}"></label>
    <label class="select">${icon('filter',16)}<select id="loc" aria-label="보관 위치"><option value="">전체 위치</option>${keys.map(k=>`<option value="${k}">${places[k]}</option>`).join('')}</select>${icon('down',15)}</label></div></div>
    <div id="ledger"></div></section>`;
  $('#search').oninput=e=>{query=e.target.value.trim();page=1;ledger();};
  $('#loc').onchange=e=>{location=e.target.value;page=1;ledger();};
  document.querySelectorAll('[data-place]').forEach(el=>el.onclick=()=>{location=el.dataset.place===location?'':el.dataset.place;page=1;ledger();});
  if(state.id)action('#history',history);
  action('#importStock',()=>syncDialog(refresh));
  ledger();
}
export function resetFilters(){location='';query='';page=1;}

export function syncDialog(refresh,tab='json',newCharacter=false){
  const owner=!newCharacter&&state.characters.find(c=>c.id===state.id);
  const identity=['account','server','character'].map((k,i)=>field(['계정 별칭','서버','캐릭터'][i],k,owner?.[k]||'','text','required maxlength="160"')).join('');
  modal('재고 가져오기',`<div class="tabs">${Object.entries({json:'JSON 가져오기',csv:'CSV · 표 붙여넣기'}).map(([k,v])=>`<button data-tab="${k}" class="${tab===k?'active':''}">${v}</button>`).join('')}</div><div id="syncBody"></div>`);
  dialog.querySelectorAll('[data-tab]').forEach(el=>el.onclick=()=>syncDialog(refresh,el.dataset.tab,newCharacter));
  const done=async result=>{
    resetFilters();dialog.close();await refresh(result.character_id);
    toast(result.status==='ok'?'동기화 기록을 저장했습니다.':result.status==='partial'?'일부 위치를 조회하지 못했습니다.':'조회 실패 기록을 저장했습니다.');
  };
  const sample=JSON.stringify({account:'내 계정',server:'서버명',character:'캐릭터명',source:'manual',locations:{bag:{complete:true,items:[{name:'가상 철광석',qty:5}]}}},null,2);
  const url=window.location.origin+'/api/sync';
  const transfer=`<details><summary>로컬 전송 주소</summary>
    <p>이 PC에서 아래 주소로 재고 JSON을 보낼 수 있습니다. 위치별로 전체 목록을 받았을 때만 complete를 true로 지정하세요.</p>
    <div class="endpoint"><b>POST</b><input aria-label="동기화 주소" value="${esc(url)}" readonly id="syncUrl">
    ${button('copyUrl','주소 복사','copy')}</div><p id="copyResult" role="status" hidden></p>
    <h3>JSON 예시</h3><pre>${esc(sample)}</pre></details>`;
  const csv=tab==='csv';
  $('#syncBody').innerHTML=`<form id="syncForm">
    ${csv?`<div class="fields">${identity}</div><p>열 제목을 포함해 표를 붙여넣거나 CSV·TSV 파일을 선택하세요. 입력한 위치는 전체 목록이 교체됩니다. 미조회 위치의 열은 빼거나 통째로 비워 두고, 수량이 없는 재료는 0으로 입력하세요.</p>`:
      '<p>재고 JSON을 붙여넣거나 파일을 선택하세요. 보내지 않은 위치는 그대로 유지합니다.</p>'}
    ${filePicker(csv)}<textarea id="sheet" aria-label="재고 데이터" required rows="8" placeholder="${esc(csv?'아이템명\t가방\t개인보관함\t공용보관함\n가상 철광석\t20\t15\t8':sample)}"></textarea>
    <div id="preview"></div><div class="end"><button class="primary" id="apply">미리보기</button></div></form>${csv?'':transfer}`;
  if(!csv)action('#copyUrl',async()=>{
    const info=$('#copyResult'),input=$('#syncUrl');
    try{await navigator.clipboard.writeText(url);info.textContent='동기화 주소를 복사했습니다.';}
    catch{input.select();info.textContent='선택한 주소를 Ctrl+C로 복사하세요.';}
    info.hidden=false;
  });
  readFile();
  let pending=null, revision=0;
  $('#syncForm').oninput=()=>{revision++;pending=null;$('#preview').innerHTML='';$('#apply').textContent='미리보기';};
  $('#syncForm').onsubmit=run(async e=>{
    if(pending){await done(await api('sync',pending));return;}
    const text=$('#sheet').value, current=revision;
    const p=csv?await api('sync/csv',{...Object.fromEntries(new FormData(e.target)),text}):
      await api('sync/preview',JSON.parse(text.replace(/^\uFEFF/,'')));
    if(current!==revision||!e.target.isConnected)return;
    pending=p;
    $('#preview').innerHTML=`<h3>${esc(p.account)} · ${esc(p.server)} · ${esc(p.character)}</h3>${simpleTable(['위치','받은 수량','반영 방식'],keys.map(k=>{
      const x=p.locations[k];
      return [places[k],x?.complete?n(sum(x.items,'qty'))+'개':'—',!x?'유지':!x.complete?'조회 실패 · 유지':sum(x.items,'qty')?'목록 교체':'전체 비우기'];
    }))}`;
    $('#apply').textContent='재고 저장';
    $('#apply').scrollIntoView({block:'nearest'});
  });
}
