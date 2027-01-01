import {$,action,api,button,esc,icon,n,simpleTable,state} from './ui.js';
import {itemArt} from './items.js';
import {duration} from './life.js';
import {compare} from './compare.js';
import {marketName,prices,priceLabel,quoteTime} from './market.js';

const modes={serial:'순차',facility:'시설별 병렬',slots:'사용자 지정 슬롯'};
const modeNote={
  serial:'한 번에 한 작업씩 처리합니다.',
  facility:'시설마다 한 칸씩 사용합니다. 서로 다른 시설은 동시에 작업합니다.',
  slots:'동시에 처리할 수 있는 작업 수를 지정합니다. 대기열 길이와 구분하세요.'
};
const label=r=>[r.name,r.kind==='craft'?'제작':'가공',r.variant?((r.variant_type==='number'?'숫자 ':'')+r.variant):''].filter(Boolean).join(' · ');
const item=name=>`<span class="pl-item"><span class="tile">${itemArt(name)}</span>${esc(name)}</span>`;
const option=(value,text)=>`<option value="${esc(value)}">${esc(text)}</option>`;
const note=text=>`<p class="warn">${esc(text)}</p>`;
const facilityOf=r=>r.facility||'미지정';
const key=()=> 'erin.plan.'+(state.id??'guest');
function preferences(storageKey){
  try{return JSON.parse(localStorage.getItem(storageKey))??{};}catch{return {};}
}
function measure(t){return t==null?'미정':duration(t);}

function resultHTML(r){
  const raw=r.raw.length?simpleTable(['원재료','필요량','보유 차감','부족량','최저 단가','조달 방법'],r.raw.map((p,i)=>
    [item(p.name),n(p.needed),n(p.used),`<b class="pl-missing">${n(p.missing)}</b>`,`<span data-quote="${i}">—</span>`,
      `<button type="button" data-compare-raw="${i}" aria-label="${esc(p.name)} 조달 비교">조달 비교</button>`])):
    `<div class="pl-ok">${icon(r.blocked.length?'info':'check')}${r.blocked.length?'확인된 경로에는 부족한 원재료가 없습니다.':'추가로 구할 원재료가 없습니다.'}</div>`;
  const count=r.steps.reduce((sum,s)=>sum+s.batches,0);
  const info=r.elapsed_sec==null?`시간이 확인된 작업 합계 ${duration(r.known_work_sec)}`:`누적 작업 시간 ${duration(r.work_sec)}`;
  return `<section class="pl-summary">
    <div class="pl-hero">
      <div><div class="pl-result-label">${icon('clock',17)} 예상 가공 시간 · ${modes[r.mode]}</div>
        <strong id="planElapsed">${measure(r.elapsed_sec)}</strong><small>${info}</small></div>
      <div class="pl-goal"><span class="pl-goal-thumb">${itemArt(r.target)}</span><div><b>${esc(r.target)} × ${n(r.qty)}</b>
        <small>보유 ${n(r.used)}개 사용 · ${n(r.qty-r.used)}개 필요</small></div></div>
    </div>
    <div class="pl-compare">${Object.entries(modes).map(([mode,title])=>`<button type="button" data-mode="${mode}" aria-pressed="${mode===r.mode}"><small>${title}</small><b>${measure(r.times[mode])}</b></button>`).join('')}</div>
  </section>
  ${r.warnings.map(note).join('')}
  ${r.blocked.length?`<section class="panel pl-blocked"><header><h2>재료 보완 필요</h2><a href="#recipes">레시피 관리 ${icon('right',15)}</a></header>
    <p>${r.blocked.map(p=>esc(p.name)+' × '+n(p.missing)).join(' · ')}</p></section>`:''}
  <section class="panel" id="planShortages"><header><h2>${r.blocked.length?'확인된 부족 원재료':'최종 부족 원재료'} <span class="badge">${r.raw.length}종</span></h2>
    <div class="actions" ${r.raw.length?'':'hidden'}>${button('planPrices','시세 조회','trend')}
    <button type="button" class="plain" id="copyPlan" ${r.raw.length?'':'hidden'}>${icon('copy',15)}표 복사</button></div></header><p id="planPriceNote" hidden role="status"></p>${raw}</section>
  <section class="panel" id="planSteps"><header><h2>단계별 작업 <span class="badge">${r.steps.length}종</span></h2><small>총 ${n(count)}회</small></header>
    ${r.steps.length?r.steps.map((s,i)=>`<details class="pl-step">
      <summary><span class="pl-stage">${s.stage}단계</span>${item(s.name)}
        <b>${n(s.batches)}회</b><span class="pl-range">${s.start_sec==null?'시간 미정':duration(s.start_sec)+' → '+duration(s.end_sec)}</span>${icon('down',15)}</summary>
      <div class="pl-desc">
        <b>${esc(s.facility)} Lv. ${s.level} · ${s.kind==='craft'?'제작':'가공'}${s.variant?' · '+esc(s.variant):''}</b>
        <p>총 필요 ${n(s.needed)}개 · 보유 차감 ${n(s.used)}개 · 생산 ${n(s.produced)}개 · 잉여 ${n(s.extra)}개</p>
        <p>1회 ${measure(s.unit_sec)}${s.reduction_sec?' ('+duration(s.reduction_sec)+' 단축)':''} · 누적 ${measure(s.work_sec)}</p>
        <p>총 투입　${s.inputs.map(m=>esc(m.name)+' × '+n(m.qty)).join(' · ')||'재료 정보 미입력'}</p>
        <button type="button" data-compare-step="${i}">${n(s.missing)}개 조달 비교 ${icon('right',14)}</button>
      </div></details>`).join(''):'<div class="pl-ok">보유량으로 목표를 충족합니다.</div>'}
  </section>
  ${r.used_stock.length?`<details class="panel pl-used"><summary>차감한 보유 재료 ${n(r.used_stock.length)}종 ${icon('down',15)}</summary>
    ${simpleTable(['아이템','총 필요','보유 차감','추가 필요'],r.used_stock.map(p=>[item(p.name),n(p.needed),n(p.used),n(p.missing)]))}</details>`:''}
  <p class="pl-foot">필요한 원재료가 준비된 시점부터 계산합니다. 하위 품목의 생산이 모두 끝나면 다음 작업을 시작합니다. 제작은 매회 성공한다고 가정하며 이동, 수령, 기존 작업의 대기 시간은 제외합니다.</p>`;
}

export async function renderPlanner(initial,showWorks){
  $('#app').innerHTML=`<section id="plannerPage">
    <div class="titlebar"><div><h1>가공 계산기</h1><div class="subtitle">선택한 캐릭터의 가방과 두 보관함 수량을 차감합니다.</div></div>
      <div class="actions">${button('planWorks','가공 현황','clock')}<a class="btn" href="#recipes">${icon('sheet')}레시피 관리</a></div></div>
    <div id="planBody"><p>레시피를 불러오고 있습니다.</p></div></section>`;
  action('#planWorks',showWorks);
  const body=$('#planBody');
  const characterId=state.id,preferenceKey=key();
  const {recipes}=await api('recipes');
  if(!body.isConnected||characterId!==state.id)return;
  if(!recipes.length){
    body.innerHTML=`<section class="panel pl-empty">${icon('sheet',44)}<h2>계산에 사용할 레시피가 없습니다.</h2>
      <p>공식 목록을 수집하거나 직접 레시피를 등록하세요.</p><a href="#recipes" class="btn primary">레시피 관리 열기 ${icon('right',15)}</a></section>`;
    return;
  }
  const byId=new Map(),byName=new Map(),prefs=preferences(preferenceKey);
  for(const recipe of recipes){
    byId.set(recipe.id,recipe);
    if(!byName.has(recipe.name))byName.set(recipe.name,[]);
    byName.get(recipe.name).push(recipe);
  }
  const levels=new Map(Object.entries(prefs.levels||{})),counts=new Map(Object.entries(prefs.facility_slots||{}));
  const choices=new Map(Object.entries(prefs.choices||{}));
  const start=byId.get(initial)||byId.get(prefs.recipe_id)||recipes.find(r=>r.inputs.length&&r.seconds!=null)||recipes[0];
  body.innerHTML=`<div class="pl-layout">
    <form id="planForm" class="panel">
      <h2>생산 목표</h2>
      <label>목표 아이템
        ${recipes.length>10?'<input id="planSearch" type="search" placeholder="아이템 검색" aria-label="목표 아이템 검색">':''}
        <select id="planTarget" required aria-label="목표 레시피"></select>
      </label>
      <div id="targetInfo"></div>
      <label>목표 보유 수량<input id="planQty" type="number" min="1" max="1000000000000" value="${esc(prefs.qty||1)}" required></label>
      <div id="plVariants"></div>
      <fieldset><legend>시간 계산 방식</legend>
        <select id="planMode" aria-label="시간 계산 방식">${Object.entries(modes).map(([v,t])=>option(v,t)).join('')}</select>
        <small id="modeHelp"></small>
        <div id="slotOptions"><label>기본 슬롯 수<input id="planSlots" type="number" min="1" max="64" value="${esc(prefs.slots||2)}" required></label>
          <label class="pl-switch"><input type="checkbox" id="sharedSlots" ${prefs.shared_slots?'checked':''}>모든 시설에서 슬롯 공유</label></div>
      </fieldset>
      <div id="plFacilities"></div>
      <button type="submit" id="calculate" class="primary">${icon('grid')}다시 계산</button>
      <small class="pl-source">${state.id?'최근 저장된 재고를 사용합니다. 재고 수량은 변하지 않습니다.':'캐릭터 미선택 · 보유량을 0으로 계산합니다.'}</small>
    </form>
    <div id="planResult" aria-live="polite"></div>
  </div>`;
  const form=$('#planForm'),target=$('#planTarget'),mode=$('#planMode'),qty=$('#planQty'),slots=$('#planSlots'),shared=$('#sharedSlots'),result=$('#planResult');
  const search=$('#planSearch');
  const filter=()=>{
    const previous=target.value||start.id;
    const list=recipes.filter(r=>!search?.value||label(r).toLowerCase().includes(search.value.trim().toLowerCase()));
    target.innerHTML=list.map(r=>option(r.id,label(r))).join('')||'<option value="">검색 결과 없음</option>';
    if(list.some(r=>r.id===previous))target.value=previous;
  };
  filter();
  mode.value=Object.hasOwn(modes,prefs.mode)?prefs.mode:'serial';
  let relevant=new Map(),facilities=[],request=0,timer;
  function configure(){
    relevant=new Map();
    const root=byId.get(target.value);
    const stack=root?[root]:[],seen=new Set(),used=new Set();
    while(stack.length){
      const current=stack.pop();
      if(seen.has(current.name))continue;
      seen.add(current.name);
      used.add(facilityOf(current));
      for(const input of current.inputs){
        const list=byName.get(input.name);
        if(!list||input.name===root.name)continue;
        const selected=list.find(r=>r.id===choices.get(input.name))||list.find(r=>r.inputs.length)||list[0];
        if(list.length>1){relevant.set(input.name,selected.id);choices.set(input.name,selected.id);}
        stack.push(selected);
      }
    }
    $('#targetInfo').textContent=root?`1회 ${n(root.yield_qty)}개 산출 · ${facilityOf(root)}`:'';
    const variants=$('#plVariants');
    variants.innerHTML=relevant.size?`<details open><summary>하위 레시피 선택</summary>${[...relevant].map(([name])=>`<label>${esc(name)}<select>${byName.get(name).map(r=>option(r.id,label(r))).join('')}</select></label>`).join('')}</details>`:'';
    variants.querySelectorAll('select').forEach((select,i)=>{
      const name=[...relevant.keys()][i];
      select.value=choices.get(name);
      select.onchange=()=>{choices.set(name,select.value);configure();calculate();};
    });
    const custom=mode.value==='slots';
    slots.disabled=!custom;
    $('#slotOptions').hidden=!custom;
    $('#modeHelp').textContent=modeNote[mode.value];
    const specific=custom&&!shared.checked;
    facilities=[...used].sort((a,b)=>a.localeCompare(b,'ko'));
    const container=$('#plFacilities');
    container.innerHTML=facilities.length?`<details open><summary>시설 설정</summary>
      <div class="pl-facility ${specific?'with-slots':''}"><b>시설</b><b>레벨</b>${specific?'<b>슬롯</b>':''}
      ${facilities.map((name,i)=>`<span>${esc(name)}</span><input data-level="${i}" aria-label="${esc(name)} 레벨" type="number" min="1" max="100" required value="${esc(levels.get(name)||1)}">
        ${specific?`<input data-slots="${i}" aria-label="${esc(name)} 슬롯" type="number" min="1" max="64" placeholder="${esc(slots.value)}" value="${esc(counts.get(name)||'')}">`:''}`).join('')}</div>
      <small>선택한 레벨 이하에서 가장 높은 단계의 단축 시간을 적용합니다.${specific?' 빈 칸은 기본 슬롯 수를 따릅니다.':''}</small></details>`:'';
  }
  function update(){
    form.querySelectorAll('[data-level]').forEach(el=>{if(el.value&&el.validity.valid)levels.set(facilities[+el.dataset.level],+el.value);});
    form.querySelectorAll('[data-slots]').forEach(el=>{
      const name=facilities[+el.dataset.slots];el.placeholder=slots.value;
      if(el.value&&el.validity.valid)counts.set(name,+el.value);else counts.delete(name);
    });
  }
  function queue(){
    request++;
    clearTimeout(timer);
    result.classList.add('pl-busy');
    timer=setTimeout(calculate,180);
  }
  async function calculate(){
    clearTimeout(timer);
    if(!body.isConnected||characterId!==state.id)return;
    const current=++request;
    result.classList.remove('pl-busy');
    if(!form.checkValidity()||!byId.has(target.value)){
      result.innerHTML=note('목표 레시피와 수량, 시설 설정을 확인하세요.');return;
    }
    update();
    const settings={recipe_id:target.value,qty:+qty.value,mode:mode.value,slots:Number.isInteger(+slots.value)&&+slots.value>=1&&+slots.value<=64?+slots.value:2,
      shared_slots:shared.checked,levels:Object.fromEntries(levels),facility_slots:Object.fromEntries(counts),choices:Object.fromEntries(choices)};
    try{localStorage.setItem(preferenceKey,JSON.stringify(settings));}catch{/* Calculations also work without preferences. */}
    const payload={...settings,character_id:characterId,choices:Object.fromEntries(relevant)};
    result.setAttribute('aria-busy','true');
    try{
      const data=await api('plan',payload);
      if(current!==request||!body.isConnected)return;
      result.innerHTML=resultHTML(data);
      linkOffers(data,payload);
      result.querySelectorAll('[data-mode]').forEach(el=>el.onclick=()=>{mode.value=el.dataset.mode;configure();calculate();});
      $('#copyPlan').onclick=async()=>{
        const text=['품목명\t필요량\t보유 차감\t부족량',...data.raw.map(r=>[r.name.replace(/^[=+\-@]/,"'$&"),r.needed,r.used,r.missing].join('\t'))].join('\r\n');
        try{await navigator.clipboard.writeText(text);$('#copyPlan').textContent='복사 완료';}
        catch{$('#copyPlan').textContent='직접 선택해 복사하세요';}
      };
    }catch(e){
      if(current===request&&body.isConnected)result.innerHTML=`<div class="panel pl-error" role="alert">${icon('info')}<b>${esc(e.message)}</b><a href="#recipes">레시피 수정하기 ${icon('right',15)}</a></div>`;
    }finally{if(current===request)result.removeAttribute('aria-busy');}
  }
  target.onchange=mode.onchange=shared.onchange=()=>{configure();calculate();};
  if(search)search.oninput=()=>{filter();configure();queue();};
  form.oninput=e=>{if(e.target.type==='number'){update();queue();}};
  form.onsubmit=e=>{e.preventDefault();calculate();};
  configure();await calculate();
}

// Cache reads never trigger the game CLI. Refresh only when explicitly requested.
function linkOffers(plan,settings){
  const panel=$('#planShortages'),button=$('#planPrices'),message=$('#planPriceNote');
  const names=plan.raw.map(p=>p.name).filter(marketName);
  let version=0;
  const status=text=>{message.textContent=text;message.hidden=!text;};
  function merge(entries){
    if(!panel.isConnected)return;
    version++;
    const byName=new Map(entries.map(e=>[e.name,e]));
    panel.querySelectorAll('[data-quote]').forEach(el=>{
      const entry=byName.get(plan.raw[+el.dataset.quote].name);
      if(!entry)return;
      const row=entry.rows[0];
      el.innerHTML=entry.rows.length>1?'여러 규격':`${priceLabel(row)}<small>${quoteTime(entry,row)}</small>`;
    });
  }
  function open(row){
    const choices={...settings.choices};
    if(row.id)choices[row.name]=row.id;
    compare(row.name,row.missing,{...settings,choices},merge);
  }
  panel.querySelectorAll('[data-compare-raw]').forEach(el=>el.onclick=()=>open(plan.raw[+el.dataset.compareRaw]));
  document.querySelectorAll('#planSteps [data-compare-step]').forEach(el=>el.onclick=()=>open(plan.steps[+el.dataset.compareStep]));
  if(!plan.raw.length)return;
  api('market').then(({entries})=>{if(!version)merge(entries);}).catch(()=>status('저장된 시세를 읽지 못했습니다.'));
  if(!names.length){
    button.disabled=true;
    status('시세는 큰따옴표 없이 2~160자 품목만 조회할 수 있습니다.');
    return;
  }
  button.onclick=async()=>{
    button.disabled=true;
    let count=0;
    try{
      for(let i=0;i<names.length;i+=20){
        if(!panel.isConnected)return;
        status(`거래소 조회 중 · ${n(count)} / ${n(names.length)}종`);
        const batch=names.slice(i,i+20);
        merge((await prices(batch)).entries);
        count+=batch.length;
      }
      const skipped=plan.raw.length-count;
      status(`${n(count)}종 시세 조회 완료${skipped?' · 이름 조건에 맞지 않는 '+n(skipped)+'종 제외':''}`);
    }catch(e){
      status((count?n(count)+'종만 갱신했습니다. ':'')+e.message);
    }finally{button.disabled=false;}
  };
}
