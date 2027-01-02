import {$,action,api,button,dialog,esc,icon,modal,n,simpleTable,when} from './ui.js';
import {itemArt} from './items.js';

const reasons={
  queue_full:'대기열 가득 참',insufficient_facility_level:'시설 레벨 부족',
  insufficient_living_skill_level:'생활 스킬 레벨 부족',insufficient_decor_score:'장식 점수 부족',
  not_enough_ingredient:'재료 부족',ingredient_locked:'재료 잠김',insufficient_transfer_cost:'전송 비용 부족',
};
export const reasonText=reason=>Object.hasOwn(reasons,reason)?reasons[reason]:reason;
const qty=value=>Number.isFinite(value)?n(value):'—';
const rate=value=>Number.isFinite(value)?n(value)+'%':'미제공';
const ingredients=(row,craft)=>{
  const items=craft?row.Ingredients:row.MissingIngredients;
  return Array.isArray(items)?items:[];
};

function recipeDetail(row,craft){
  const name=esc(row.DisplayName||'이름 미제공');
  const variant=row.Variant!=null?`<small>${esc(row.Variant)}</small>`:'';
  const amount=qty(craft?row.ProducedPerCraft:row.ProducedPerWork);
  const inputs=ingredients(row,craft),canMake=craft?row.Craftable:row.Alterable;
  const reason=reasonText(row.Reason);
  const available=canMake===true?'가능':canMake===false?'불가':'미확인';
  return `<details class="recipe-detail">
    <summary><span class="tile">${itemArt(row.DisplayName)}</span>
      <span class="recipe-name">${name}${variant}</span><span class="output-qty">1회 ${amount}개</span>${icon('down',16)}</summary>
    <div class="recipe-body">
      <p>수집 당시 ${craft?'제작':'가공'} ${available}${reason?' · '+esc(reason):''}
      ${craft?`<br>성공률 ${rate(row.SuccessRate)} · 대성공률 ${rate(row.CriticalSuccessRate)}`:''}</p>
      ${simpleTable([craft?'1회 투입 재료':'부족한 재료만','필요 수량','당시 보유'],
        inputs.map(input=>[esc(input.DisplayName),qty(input.Required),qty(input.Owned)]),
        craft?'제공된 재료 정보가 없습니다.':'표시된 부족 재료가 없습니다. 전체 재료는 알 수 없습니다.')}
    </div>
  </details>`;
}

export function paintMaster(cli,operation){
  const locked=!!(operation||cli.busy);
  const ready=cli.state==='connected'&&cli.master_ready;
  $('#masterSync').disabled=locked||!ready;
  $('#masterSync').innerHTML=icon('sync')+(operation==='master'?'수집 중…':'공식 목록 수집');
  $('#masterCheck').disabled=locked;
  $('#masterCheck').hidden=!!ready;
  $('#masterState').textContent=ready?'이 PC의 모든 캐릭터가 수집 목록을 공유합니다.':
    cli.state==='connected'?'현재 명세에서 수집 가능한 제작·가공 명령을 확인하지 못했습니다.':
    cli.message||'게임 접속과 공식 CLI 연결을 확인하세요.';
}

export function openMaster(collect,check,openBundle,onCollected){
  modal('공식 목록',`<div id="masterPanel">
    <div class="master-actions"><span id="masterState"></span>
      ${button('masterCheck','다시 확인','sync')}${button('masterSync','공식 목록 수집','sync','primary')}</div>
    <div id="masterNotice" role="status">저장된 목록을 읽고 있습니다.</div>
    <div class="tabs">
      <button type="button" id="masterCraft">제작</button><button type="button" id="masterAlter">가공</button>
    </div>
    <div class="master-filters">
      <label class="search">${icon('search')}<input type="search" aria-label="공식 목록 검색" id="masterSearch" placeholder="산출물·재료 검색"></label>
      <small id="masterTime"></small>
    </div>
    <p id="masterHint"></p>
    <div id="masterList"></div>
    <p class="scope-info">공식 CLI가 제공하는 제작·가공 목록을 이 기기에 저장합니다. ${button('masterBundle','CLI 묶음 받기','download','plain')}</p>
  </div>`);
  const root=$('#masterPanel'),notice=$('#masterNotice');
  let data,kind='craft',page=1,sequence=0;
  const size=15;
  const match=value=>String(value??'').normalize().toLowerCase();
  function render(){
    if(!data)return;
    const craft=kind==='craft';
    for(const k of ['craft','alter']){
      const tab=$(k==='craft'?'#masterCraft':'#masterAlter');
      tab.textContent=(k==='craft'?'제작 ':'가공 ')+qty(data[k].count)+'종';
      tab.classList.toggle('active',kind===k);
      tab.setAttribute('aria-pressed',String(kind===k));
    }
    const records=data[kind];
    const search=match($('#masterSearch').value.trim());
    const items=records.items.filter(row=>!search||match(row.DisplayName).includes(search)||
      match(row.Variant).includes(search)||ingredients(row,craft).some(x=>match(x.DisplayName).includes(search)));
    const last=Math.max(1,Math.ceil(items.length/size));
    page=Math.min(page,last);
    $('#masterTime').textContent=records.updated_at?'수집 '+when(records.updated_at):'수집 기록 없음';
    $('#masterHint').textContent=craft?'항목을 열면 제작 1회에 필요한 재료와 수집 당시 성공률을 볼 수 있습니다.':
      '가공은 수집 당시 부족했던 재료만 제공됩니다. 전체 투입량은 알 수 없습니다.';
    $('#masterHint').classList.toggle('warn',!craft);
    $('#masterList').innerHTML=items.length?
      items.slice((page-1)*size,page*size).map(row=>recipeDetail(row,craft)).join('')+
      (last>1?`<div class="pager"><button type="button" id="prevMaster" aria-label="이전 페이지" ${page===1?'disabled':''}>${icon('left')}</button>${page} / ${last}<button type="button" id="nextMaster" aria-label="다음 페이지" ${page===last?'disabled':''}>${icon('right')}</button></div>`:''):
      `<p class="no-master">${search?'검색된 항목이 없습니다.':'저장된 항목이 없습니다.'}</p>`;
    const move=offset=>{page+=offset;render();$('#masterList').scrollIntoView({block:'start'});};
    if(last>1){
      $('#prevMaster').onclick=()=>move(-1);
      $('#nextMaster').onclick=()=>move(1);
    }
  }
  async function load(sync){
    const current=++sequence;
    notice.textContent=sync?'공식 CLI에서 목록을 수집하고 있습니다.':'저장된 목록을 읽고 있습니다.';
    try{
      const response=sync?await collect():await api('master');
      if(sync)onCollected?.();
      if(!root.isConnected||!dialog.open||current!==sequence)return;
      if(!Array.isArray(response?.craft?.items)||!Array.isArray(response?.alter?.items)){
        throw Error('제작·가공 목록의 형식을 확인할 수 없습니다.');
      }
      if(!response[kind].items.length)kind=response.craft.items.length?'craft':response.alter.items.length?'alter':kind;
      data=response;
      page=1;
      notice.innerHTML=(response.warnings||[]).map(w=>`<p class="warn">${esc(w)}</p>`).join('');
      if(sync&&!notice.textContent)notice.textContent='제작·가공 목록을 갱신했습니다.';
      render();
    }catch(e){
      if(!root.isConnected||!dialog.open||current!==sequence)return;
      notice.innerHTML=`<p class="bad">${esc(e.message)}</p>${button('retryMaster','저장 목록 다시 읽기','history','plain')}`;
      action('#retryMaster',()=>load(false));
    }
  }
  $('#masterSync').onclick=()=>load(true);
  $('#masterCheck').onclick=check;
  action('#masterBundle',openBundle);
  $('#masterCraft').onclick=()=>{kind='craft';page=1;render();};
  $('#masterAlter').onclick=()=>{kind='alter';page=1;render();};
  $('#masterSearch').oninput=()=>{page=1;render();};
  load(false);
}
