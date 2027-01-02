import {$,api,button,esc,icon,n,state,toast} from './ui.js';
import {itemArt} from './items.js';
import {renderTrends} from './chart.js';
import {rateForm,rateHistory,importRates,observeForm,cancelObservation,stamp} from './stats-forms.js';

const fold=text=>text.trim().normalize().toLowerCase();
const pct=value=>value==null?'—':number(value)+'%';
function number(value){
  if(value!==0&&Math.abs(value)<0.000001)return value.toExponential(3);
  return value.toLocaleString('ko-KR',{maximumFractionDigits:value<0.01?8:4});
}
function identity(row){
  return `<div class="st-identity"><span class="tile">${itemArt(row.item)}</span>
    <div><b>${esc(row.item)}</b><small>${esc(row.activity)}${row.condition?' · '+esc(row.condition):''}</small></div></div>`;
}
function official(row,i){
  if(row.percent==null)return '<span class="muted">미등록</span>';
  return `<div class="st-official"><b>${pct(row.percent)}</b>
    <button type="button" class="plain" data-rate-history="${i}" aria-label="${esc(row.item)} 공식 확률 이력 보기">${icon('history',13)}이력 보기</button></div>
    ${row.source?`<small class="st-source" title="${esc(row.source)}">${esc(row.source)}</small>`:''}
    ${row.effective_date?`<small>${esc(row.effective_date)} 적용</small>`:''}`;
}
function interval(r){
  if(r.success_percent==null)return `<span class="muted">${r.sample_count?'성공 횟수 미입력':'—'}</span>`;
  const [lo,hi]=[r.ci_low_percent,r.ci_high_percent];
  const badge=r.within_ci==null?'':r.within_ci?
    '<span class="badge">공식 범위 내</span>':'<span class="tag">공식 범위 밖</span>';
  // All positions are percentages on a fixed scale. Render the interval only for success counts.
  return `<div class="st-outcome"><strong>${pct(r.success_percent)}</strong>${badge}</div>
    <svg class="st-ci" viewBox="-3 0 106 8" aria-hidden="true" focusable="false">
      <path d="M0 4H100" stroke="#e0e6de" stroke-width="2" stroke-linecap="round"/>
      <line x1="${lo}" y1="4" x2="${hi}" y2="4" stroke="#7cbba0" stroke-width="3" stroke-linecap="round"/>
      <circle cx="${r.success_percent}" cy="4" r="2.5" fill="#22664f"/>
      ${r.percent==null?'':`<line x1="${r.percent}" y1="0" x2="${r.percent}" y2="8" stroke="#ad681e" stroke-width="1.6"/>`}
    </svg><small>${pct(lo)} ~ ${pct(hi)}</small>`;
}

function summaryRows(rows,characterId){
  return `<table class="st-table st-summary"><thead><tr><th>아이템 · 활동</th><th>공식 확률</th><th>시도 수 · 기록</th>
    <th>총 획득 · 회당</th><th>실측 성공률 · 95% 신뢰구간</th><th>관리</th></tr></thead>
    <tbody>${rows.map((r,i)=>`<tr>
      <td>${identity(r)}</td>
      <td data-label="공식 확률"><div>${official(r,i)}</div></td>
      <td data-label="표본"><div><b>${n(r.attempts)}회</b><small>${n(r.sample_count)}건 기록${r.successes==null?'':' · '+n(r.successes)+'회 성공'}</small></div></td>
      <td data-label="총 획득 · 회당"><div><b>${n(r.quantity)}개</b>
        <small>${r.yield_per_attempt==null?'—':number(r.yield_per_attempt)+'개/회'}</small></div></td>
      <td data-label="실측 성공률 · 95% 신뢰구간"><div>${interval(r)}</div></td>
      <td><div class="st-controls"><button type="button" class="plain" data-rate-edit="${i}">${r.percent==null?'확률 추가':'확률 수정'}</button>
        ${characterId?`<button type="button" class="plain" data-observe="${i}">${icon('plus',14)}실측 기록</button>`:''}</div></td>
    </tr>`).join('')}</tbody></table>`;
}
function recentRows(rows){
  return `<table class="st-table st-recent"><thead><tr>
    <th>아이템 · 활동</th><th>캐릭터</th><th>시도 · 획득</th><th>기록 일시 · 메모</th><th>관리</th>
    </tr></thead><tbody>${rows.map((r,i)=>`<tr>
    <td>${identity(r)}</td>
    <td data-label="캐릭터"><div>${esc(r.character)}<small>${esc(r.server)} · ${esc(r.account)}</small></div></td>
    <td data-label="시도 · 획득"><div>${n(r.attempts)}회 · ${n(r.quantity)}개
      <small>${r.successes==null?'성공 횟수 미입력':n(r.successes)+'회 성공'}</small></div></td>
    <td data-label="기록 일시"><div>${stamp(r.recorded_at)}
      <small>${r.before_run==null?'직접 입력':`#${r.before_run} → #${r.after_run} · 순변동 ${r.raw_change>0?'+':''}${n(r.raw_change)}개`}</small>
      ${r.note?`<small>${esc(r.note)}</small>`:''}</div></td>
    <td><button type="button" class="plain st-cancel" data-cancel-observation="${i}">기록 취소</button></td>
    </tr>`).join('')}</tbody></table>`;
}

const pageSize=10;
function paged(root,rows,requested,render,move){
  const last=Math.ceil(rows.length/pageSize);
  const page=Math.min(last,requested);
  const shown=rows.slice((page-1)*pageSize,page*pageSize);
  root.innerHTML=render(shown)+(last>1?`<div class="pager">
    <button type="button" data-step="-1" aria-label="이전 페이지" ${page===1?'disabled':''}>${icon('left')}</button>${page} / ${last}
    <button type="button" data-step="1" aria-label="다음 페이지" ${page===last?'disabled':''}>${icon('right')}</button></div>`:'');
  root.querySelectorAll('[data-step]').forEach(el=>el.onclick=()=>{
    move(page+Number(el.dataset.step));
    root.parentElement.scrollIntoView({block:'start'});
  });
  return shown;
}

let tab='drops';
export async function renderStats(){
  $('#app').innerHTML=`<section id="statsPage">
    <div class="titlebar"><div><h1>확률·통계</h1><div id="statsSubtitle" class="subtitle"></div></div>
      <div class="tabs" role="group" aria-label="통계 메뉴">
        <button type="button" id="statsDrops">${icon('grid',16)}확률·드랍 통계</button>
        <button type="button" id="statsTrends">${icon('trend',16)}재고·골드 추이</button>
      </div></div>
    <div id="statsBody"></div>
  </section>`;
  const root=$('#statsPage'),holder=$('#statsBody'),drops=$('#statsDrops'),trends=$('#statsTrends');
  const owner=state.id;
  let scope='character',query='',filter='';
  async function show(next){
    tab=next;
    const rates=next==='drops';
    $('#statsSubtitle',root).textContent=rates?'활동과 조건별로 공식 확률과 직접 기록한 결과를 비교하세요.':'재고와 골드가 동기화할 때마다 어떻게 변했는지 확인하세요.';
    for(const btn of [drops,trends]){
      const active=(btn===drops)===rates;
      btn.classList.toggle('active',active);btn.setAttribute('aria-pressed',active);
    }
    const pane=document.createElement('div');
    holder.replaceChildren(pane);
    try{
      if(!rates)await renderTrends(pane);
      else await renderRates(pane);
    }catch(e){
      if(!pane.isConnected)return;
      pane.innerHTML=`<div class="st-empty panel"><b class="bad">${esc(e.message)}</b>${button('statsRetry','다시 시도','sync')}</div>`;
      $('#statsRetry',pane).onclick=()=>show(tab);
    }
  }
  drops.onclick=()=>show('drops');
  trends.onclick=()=>show('trends');

  async function renderRates(pane){
    const params={character_id:owner,scope};
    const active=()=>pane.isConnected&&state.id===owner;
    pane.innerHTML='<p role="status">통계를 불러오고 있습니다.</p>';
    let data=await api('stats/read',params);
    if(!active())return;
    pane.innerHTML=`<div class="st-tools">
      <label class="select">${icon('user',16)}<select aria-label="집계 범위" id="statsScope">
        <option value="character">선택 캐릭터</option><option value="all">전체 캐릭터 합산</option>
      </select>${icon('down',15)}</label>
      <div class="actions">${button('statsImport','일괄 등록','sheet')}
        ${button('statsRate','공식 확률 추가','plus')}${button('statsObserve','실측 기록','plus','primary')}</div>
    </div>
    ${owner?'':'<p class="warn">실측 기록은 <a href="#stock">재고 관리</a>에서 캐릭터를 등록하면 시작할 수 있습니다. 공식 확률은 모든 캐릭터가 공유합니다.</p>'}
    <section class="panel">
      <div class="bar"><h2>확률 비교 <span id="statsCount" class="badge"></span></h2>
        <div class="filters">
          <label class="search">${icon('search')}<input id="statsSearch" type="search" aria-label="확률 검색" placeholder="아이템, 활동, 조건 검색"></label>
          <label class="select">${icon('filter',16)}<select id="statsFilter" aria-label="표시 필터">
            <option value="">전체</option><option value="observed">실측 있음</option><option value="official">공식 확률 있음</option>
          </select>${icon('down',15)}</label>
          ${button('statsRefresh','','sync','plain')}
        </div>
      </div>
      <div id="statsSummary"></div>
      <div class="st-hint">${icon('info',16)}
        <span>회당 획득량은 총 획득 수를 시도 수로 나눈 값입니다. 모든 기록에 성공 횟수가 있어야 실측 성공률을 계산합니다.</span>
        <details><summary>95% Wilson 신뢰구간 읽기</summary>
          <p>가로 막대는 성공률의 95% Wilson 신뢰구간입니다. 초록 점은 실측 성공률, 갈색 선은 공식 확률입니다.
          공식 확률이 이 구간에 들어오는지를 배지로 표시합니다. 서로 다른 조건이나 적용 기간을 비교하려면 조건을 따로 등록하세요.</p></details>
      </div>
    </section>
    <section class="panel"><div class="bar"><h2>최근 실측 기록 <span class="badge" id="statsRecentCount"></span></h2>
      <small>최근 100건까지 표시 · 취소한 기록 제외</small></div>
      <div id="statsRecent"></div></section>`;

    const summary=$('#statsSummary',pane),recent=$('#statsRecent',pane);
    const range=$('#statsScope',pane),search=$('#statsSearch',pane),kind=$('#statsFilter',pane);
    range.value=scope;search.value=query;kind.value=filter;
    range.onchange=()=>{scope=range.value;show('drops');};
    const refresh=$('#statsRefresh',pane);
    refresh.setAttribute('aria-label','통계 새로고침');
    refresh.onclick=()=>show('drops');
    function updated(next,message){
      if(!active())return;
      data=next;
      draw();
      history();
      toast(message);
    }
    const context=()=>({params,data,updated});
    $('#statsRate',pane).onclick=()=>rateForm(context());
    $('#statsImport',pane).onclick=()=>importRates(context());
    const record=$('#statsObserve',pane);
    record.disabled=!owner;
    record.onclick=()=>observeForm(context());
    function draw(page=1){
      const text=fold(query);
      const rows=data.summary.filter(r=>
        (filter==='observed'?r.sample_count>0:filter==='official'?r.percent!=null:true)
        &&[r.item,r.activity,r.condition].some(s=>fold(s||'').includes(text)));
      $('#statsCount',pane).textContent=n(rows.length)+(rows.length===data.summary.length?'건':' / '+n(data.summary.length)+'건');
      if(!rows.length){
        summary.innerHTML=data.summary.length?`<div class="st-empty">${icon('search',28)}<b>조건에 맞는 항목이 없습니다.</b>
          ${button('statsReset','검색과 필터 초기화','','plain')}</div>`:
          `<div class="st-empty"><span class="tile">${icon('sheet',30)}</span><b>등록된 공식 확률과 실측 기록이 없습니다.</b>
          <span>공식 확률을 입력하거나 직접 측정한 결과를 기록하세요.</span></div>`;
        if(data.summary.length)$('#statsReset',pane).onclick=()=>{kind.value=search.value=query=filter='';draw();};
        return;
      }
      const shown=paged(summary,rows,page,list=>summaryRows(list,owner),draw);
      summary.querySelectorAll('[data-rate-history]').forEach(btn=>btn.onclick=()=>rateHistory(context(),shown[btn.dataset.rateHistory]));
      summary.querySelectorAll('[data-rate-edit]').forEach(btn=>btn.onclick=()=>rateForm(context(),shown[btn.dataset.rateEdit]));
      summary.querySelectorAll('[data-observe]').forEach(btn=>btn.onclick=()=>observeForm(context(),shown[btn.dataset.observe]));
    }
    function history(page=1){
      $('#statsRecentCount',pane).textContent=n(data.observations.length)+'건';
      if(!data.observations.length){
        recent.innerHTML='<div class="st-empty st-short">표시할 실측 기록이 없습니다.</div>';return;
      }
      const shown=paged(recent,data.observations,page,recentRows,history);
      recent.querySelectorAll('[data-cancel-observation]').forEach(btn=>
        btn.onclick=()=>cancelObservation(context(),shown[btn.dataset.cancelObservation]));
    }
    search.oninput=()=>{query=search.value;draw();};
    kind.onchange=()=>{filter=kind.value;draw();};
    draw();
    history();
  }
  await show(tab);
}
