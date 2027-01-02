import {$,action,api,button,esc,icon,n,run,when} from './ui.js';
import {itemArt} from './items.js';
import {reasonText} from './master.js';

const kinds={craft:'제작',alter:'가공'};
const fold=value=>String(value??'').trim().normalize().toLowerCase();
export const variant=r=>r.variant==null||r.variant===''?'':(r.variant_type==='number'?'숫자 ':'')+r.variant;
export function rates(r){
  return [Number.isFinite(r.success_rate)?'성공 '+n(r.success_rate)+'%':'',
    Number.isFinite(r.critical_success_rate)?'대성공 '+n(r.critical_success_rate)+'%':''].filter(Boolean).join(' · ');
}

function materials(r){
  if(r.kind==='craft')return r.inputs.map(m=>`<span>${esc(m.name)} × ${n(m.qty)}</span>`).join('')||'재료 목록 비어 있음';
  if(!r.missing_inputs.length)return '<small>표시된 부족 재료 없음</small>';
  return '<small>부족 재료만 표시</small>'+r.missing_inputs.map(m=>
    `<span>${esc(m.name)} <small>필요 ${n(m.qty)} · 당시 보유 ${n(m.owned)}</small></span>`).join('');
}

function recipeRow(r,i){
  const craft=r.kind==='craft',info=rates(r);
  return `<tr>
    <td><span class="item"><span class="tile">${itemArt(r.name)}</span><span>${esc(r.name)}
      <small>${kinds[r.kind]}${variant(r)?' · '+esc(variant(r)):''} · 1회 ${n(r.yield_qty)}개</small></span></span></td>
    <td data-label="재료"><div class="rc-inputs">${materials(r)}</div></td>
    <td data-label="수집 당시">
      <span class="${r.available?'badge':'tag'}">${kinds[r.kind]} ${r.available?'가능':'불가'}</span>
      ${r.reason?`<small>${esc(reasonText(r.reason))}</small>`:''}
      ${info?`<small>${info}</small>`:''}</td>
    <td data-label="수집 시각">${when(r.updated_at)}</td>
    <td>${craft?`<button type="button" data-plan="${i}" aria-label="${esc(r.name)} 계산기">계산기 ${icon('right',14)}</button>`:'<small>열람 전용</small>'}</td>
  </tr>`;
}

export async function renderRecipes({openMaster,openPlanner}){
  $('#app').innerHTML=`<section id="recipePage">
    <div class="titlebar">
      <div><h1>공식 목록</h1><div class="subtitle">제작은 1회 투입 재료를, 가공은 수집 당시 부족했던 재료만 표시합니다.</div></div>
      <div class="actions">${button('recipeMaster','공식 목록 수집','sync','primary')}</div>
    </div>
    <section class="panel">
      <div class="bar"><h2>제작·가공 <span id="recipeCount" class="badge"></span></h2>
        <div class="filters">
          <label class="search">${icon('search')}<input id="recipeSearch" type="search" aria-label="공식 목록 검색" placeholder="산출물, 변형, 재료 검색"></label>
          <label class="select">${icon('filter',16)}<select id="recipeKind" aria-label="종류">
            <option value="">전체 종류</option><option value="craft">제작</option><option value="alter">가공</option>
          </select>${icon('down',15)}</label>
        </div>
      </div>
      <div id="recipeList"><p class="rc-empty">공식 목록을 불러오는 중입니다.</p></div>
    </section>
    <p class="rc-tip">${icon('info',16)} 제작 가능 여부와 성공률은 수집 당시 캐릭터 기준입니다. 계산기는 선택한 캐릭터의 최신 저장 재고를 사용합니다.</p>
  </section>`;
  const root=$('#recipePage'),list=$('#recipeList'),search=$('#recipeSearch'),kind=$('#recipeKind');
  const collator=new Intl.Collator('ko',{numeric:true});
  const pageSize=12;
  let rows=[],page=1,revision=0;
  function draw(){
    const query=fold(search.value);
    const matches=rows.filter(r=>(!kind.value||r.kind===kind.value)&&(!query||
        [r.name,r.variant,...r.inputs.map(i=>i.name),...r.missing_inputs.map(i=>i.name)].some(v=>fold(v).includes(query))));
    $('#recipeCount',root).textContent=matches.length===rows.length?n(rows.length)+'건':n(matches.length)+' / '+n(rows.length);
    if(!matches.length){
      list.innerHTML=`<div class="rc-empty">${icon(rows.length?'search':'sheet',30)}
        <b>${rows.length?'조건에 맞는 항목이 없습니다.':'아직 수집된 항목이 없습니다.'}</b>
        ${rows.length?button('recipeReset','검색과 필터 초기화','','plain'):'게임에 접속한 뒤 공식 목록 수집을 눌러 주세요.'}</div>`;
      if(rows.length)action('#recipeReset',()=>{kind.value=search.value='';filter();});
      return;
    }
    const last=Math.ceil(matches.length/pageSize);
    page=Math.min(page,last);
    const shown=matches.slice((page-1)*pageSize,page*pageSize);
    list.innerHTML=`<table class="rc-table"><thead><tr>
      <th>산출물</th><th>재료</th><th>수집 당시 상태</th><th>수집 시각</th><th>제작 계산</th>
    </tr></thead><tbody>${shown.map(recipeRow).join('')}</tbody></table>
      ${last>1?`<div class="pager">
        <button id="recipePrev" aria-label="이전 페이지" ${page===1?'disabled':''}>${icon('left')}</button>
        ${page} / ${last}
        <button id="recipeNext" aria-label="다음 페이지" ${page===last?'disabled':''}>${icon('right')}</button></div>`:''}`;
    list.querySelectorAll('[data-plan]').forEach(el=>el.onclick=run(()=>openPlanner(shown[Number(el.dataset.plan)].id)));
    if(last>1){
      const move=offset=>{page+=offset;draw();root.scrollIntoView({block:'start'});};
      $('#recipePrev').onclick=()=>move(-1);
      $('#recipeNext').onclick=()=>move(1);
    }
  }
  async function reload(){
    if(!root.isConnected)return;
    const sequence=++revision;
    try{
      const data=await api('recipes');
      if(!root.isConnected||revision!==sequence)return;
      rows=data.recipes.sort((a,b)=>collator.compare(a.name,b.name)||collator.compare(a.kind,b.kind)||collator.compare(variant(a),variant(b)));
      draw();
    }catch(e){
      if(!root.isConnected||revision!==sequence)return;
      list.innerHTML=`<div class="rc-empty"><span class="bad">${esc(e.message)}</span>${button('recipeRetry','다시 불러오기','sync')}</div>`;
      action('#recipeRetry',reload);
    }
  }
  function filter(){page=1;draw();}
  kind.onchange=search.oninput=filter;
  action('#recipeMaster',()=>openMaster(reload));
  await reload();
}
