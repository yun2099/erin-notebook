import {$,action,api,button,esc,icon,n,simpleTable,state} from './ui.js';
import {itemArt} from './items.js';
import {rates,variant} from './recipes.js';
import {compare} from './compare.js';
import {marketName,prices,priceLabel,quoteTime} from './market.js';

const label=r=>[r.name,variant(r)].filter(Boolean).join(' · ');
const item=name=>`<span class="pl-item"><span class="tile">${itemArt(name)}</span>${esc(name)}</span>`;
const option=(value,text)=>`<option value="${esc(value)}">${esc(text)}</option>`;
const note=text=>`<p class="warn">${esc(text)}</p>`;
function preferences(storageKey){
  try{return JSON.parse(localStorage.getItem(storageKey))??{};}catch{return {};}
}

function resultHTML(r){
  const raw=r.raw.length?simpleTable(['원재료','필요량','보유 차감','부족량','최저 단가','거래소'],r.raw.map((p,i)=>
    [`<button type="button" class="item" data-compare-raw="${i}" aria-label="${esc(p.name)} 시세">${item(p.name)}</button>`,
      n(p.needed),n(p.used),`<b class="pl-missing">${n(p.missing)}</b>`,`<span data-quote="${i}">—</span>`,
      `<button type="button" data-price-raw="${i}" aria-label="${esc(p.name)} 시세 상세">시세 상세</button>`])):
    `<div class="pl-ok">${icon('check')}추가로 구할 원재료가 없습니다.</div>`;
  const count=r.steps.reduce((sum,s)=>sum+BigInt(s.batches),0n);
  return `<section class="pl-summary">
    <div class="pl-goal"><span class="pl-goal-thumb">${itemArt(r.target)}</span><div><b>${esc(r.target)} × ${n(r.qty)}</b>
      <small>목표 품목 보유분 ${n(r.used)}개 차감 · ${n(r.qty-r.used)}개 추가 필요</small></div></div>
    <div class="pl-total"><small>전체 제작</small><strong>${n(count)}회</strong></div>
  </section>
  ${r.warnings.map(note).join('')}
  <section class="panel" id="planShortages"><header><h2>최종 부족 원재료 <span class="badge">${n(r.raw.length)}종</span></h2>
    <div class="actions" ${r.raw.length?'':'hidden'}>${button('planPrices','시세 일괄 조회','trend')}
      ${button('copyPlan','표 복사','copy','plain')}</div></header>
    <p id="planPriceNote" hidden role="status"></p>${raw}</section>
  <section class="panel" id="planSteps"><header><h2>단계별 제작 <span class="badge">${n(r.steps.length)}종</span></h2><small>총 ${n(count)}회</small></header>
    ${r.steps.length?r.steps.map((s,i)=>`<details class="pl-step" ${i===0?'open':''}>
      <summary><span class="pl-stage">${n(s.stage)}단계</span>${item(label(s))}
        <b>${n(s.batches)}회</b><span class="pl-output">${n(s.produced)}개 제작 · ${n(s.extra)}개 여분</span>${icon('down',15)}</summary>
      <div class="pl-desc">
        <p>총 필요 ${n(s.needed)}개 · 보유 차감 ${n(s.used)}개 · 추가 필요 ${n(s.missing)}개</p>
        <p><b>총 투입</b>　${s.inputs.map(m=>esc(m.name)+' × '+n(m.qty)).join(' · ')||'표시된 재료 없음'}</p>
        ${rates(s)?`<p>수집 당시 ${rates(s)}</p>`:''}
        <button type="button" data-compare-step="${i}">${n(s.missing)}개 시세 확인 ${icon('right',14)}</button>
      </div></details>`).join(''):'<div class="pl-ok">보유량으로 목표를 충족합니다.</div>'}
  </section>
  ${r.used_stock.length?`<details class="panel pl-used"><summary>차감한 보유 재료 ${n(r.used_stock.length)}종 ${icon('down',15)}</summary>
    ${simpleTable(['아이템','총 필요','보유 차감','추가 필요'],r.used_stock.map(p=>[item(p.name),n(p.needed),n(p.used),n(p.missing)]))}</details>`:''}
  <p class="pl-foot">공식 제작 레시피가 없는 재료는 원재료로 표시합니다. 제작 횟수는 1회 기본 산출량 기준이며 실패와 대성공은 반영하지 않습니다.</p>`;
}

export async function renderPlanner(initial,showWorks){
  $('#app').innerHTML=`<section id="plannerPage">
    <div class="titlebar"><div><h1>제작 계산기</h1><div class="subtitle">공식 제작 레시피에서 선택한 캐릭터의 가방과 두 보관함 수량을 차감합니다.</div></div>
      <div class="actions">${button('planWorks','가공 현황','clock')}<a class="btn" href="#recipes">${icon('sheet')}공식 목록</a></div></div>
    <div id="planBody"><p>제작 목록을 불러오고 있습니다.</p></div></section>`;
  action('#planWorks',showWorks);
  const body=$('#planBody');
  const characterId=state.id,preferenceKey='erin.plan.'+(characterId??'guest');
  const recipes=(await api('recipes')).recipes.filter(r=>r.kind==='craft');
  if(!body.isConnected||characterId!==state.id)return;
  if(!recipes.length){
    body.innerHTML=`<section class="panel pl-empty">${icon('sheet',44)}<h2>계산에 사용할 제작 레시피가 없습니다.</h2>
      <p>공식 목록에서 제작 레시피를 수집하세요. 가공 항목은 전체 투입 재료를 확인할 수 없습니다.</p>
      <a href="#recipes" class="btn primary">공식 목록 열기 ${icon('right',15)}</a></section>`;
    return;
  }
  const byId=new Map(),byName=new Map(),prefs=preferences(preferenceKey);
  for(const recipe of recipes){
    byId.set(recipe.id,recipe);
    if(!byName.has(recipe.name))byName.set(recipe.name,[]);
    byName.get(recipe.name).push(recipe);
  }
  const choices=new Map(Object.entries(prefs.choices||{}).filter(([name,id])=>byId.get(id)?.name===name));
  const start=byId.get(initial)||byId.get(prefs.recipe_id)||recipes[0];
  body.innerHTML=`<div class="pl-layout">
    <form id="planForm" class="panel">
      <h2>제작 목표</h2>
      <label>목표 아이템
        ${recipes.length>10?'<input id="planSearch" type="search" placeholder="아이템 검색" aria-label="목표 아이템 검색">':''}
        <select id="planTarget" required aria-label="목표 레시피"></select>
      </label>
      <div id="targetInfo"></div>
      <label>목표 보유 수량<input id="planQty" type="number" min="1" max="1000000000000" value="${esc(prefs.qty||1)}" required></label>
      <div id="plVariants"></div>
      <button type="submit" id="calculate" class="primary">${icon('grid')}다시 계산</button>
      <small class="pl-source">${state.id?'최근 저장된 재고 기준입니다. 실제 수량은 변하지 않습니다.':'캐릭터 미선택 · 보유량을 0으로 계산합니다.'}</small>
    </form>
    <div id="planResult" aria-live="polite"></div>
  </div>`;
  const form=$('#planForm'),target=$('#planTarget'),qty=$('#planQty'),result=$('#planResult');
  const search=$('#planSearch');
  function filter(){
    const previous=target.value||start.id;
    const list=recipes.filter(r=>!search?.value||label(r).toLowerCase().includes(search.value.trim().normalize().toLowerCase()));
    target.innerHTML=list.map(r=>option(r.id,label(r))).join('')||'<option value="">검색 결과 없음</option>';
    if(list.some(r=>r.id===previous))target.value=previous;
  }
  filter();
  let relevant=new Set(),request=0,timer;
  function configure(){
    relevant=new Set();
    const root=byId.get(target.value);
    const stack=root?[root]:[],seen=new Set();
    while(stack.length){
      const current=stack.pop();
      if(seen.has(current.name))continue;
      seen.add(current.name);
      for(const input of current.inputs){
        const list=byName.get(input.name);
        if(!list||input.name===root.name)continue;
        if(list.length>1)relevant.add(input.name);
        // Automatic choice follows the first official recipe in server order.
        stack.push(byId.get(choices.get(input.name))||list[0]);
      }
    }
    $('#targetInfo').textContent=root?['1회 '+n(root.yield_qty)+'개 산출',rates(root)].filter(Boolean).join(' · '):'';
    const variants=$('#plVariants'),names=[...relevant];
    variants.innerHTML=names.length?`<details open><summary>하위 레시피 선택</summary>${names.map(name=>`<label>${esc(name)}
      <select>${option('','자동 · '+label(byName.get(name)[0]))}${byName.get(name).map(r=>option(r.id,label(r))).join('')}</select></label>`).join('')}</details>`:'';
    variants.querySelectorAll('select').forEach((select,i)=>{
      const name=names[i];
      select.value=choices.get(name)||'';
      select.onchange=()=>{
        if(select.value)choices.set(name,select.value);else choices.delete(name);
        configure();calculate();
      };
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
      result.removeAttribute('aria-busy');
      result.innerHTML=note('목표 레시피와 수량을 확인하세요.');return;
    }
    const settings={recipe_id:target.value,qty:+qty.value,choices:Object.fromEntries(choices)};
    try{localStorage.setItem(preferenceKey,JSON.stringify(settings));}catch{/* Calculations also work without preferences. */}
    const payload={...settings,character_id:characterId,choices:Object.fromEntries([...choices].filter(([name])=>relevant.has(name)))};
    result.setAttribute('aria-busy','true');
    try{
      const data=await api('plan',payload);
      if(current!==request||!body.isConnected)return;
      result.innerHTML=resultHTML(data);
      linkPrices(data);
      const copy=$('#copyPlan');
      copy.onclick=async()=>{
        const text=['품목명\t필요량\t보유 차감\t부족량',...data.raw.map(r=>[r.name.replace(/^\s*[=+\-@]/,"'$&"),r.needed,r.used,r.missing].join('\t'))].join('\r\n');
        try{await navigator.clipboard.writeText(text);copy.textContent='복사 완료';}
        catch{copy.textContent='직접 선택해 복사하세요';}
      };
    }catch(e){
      if(current===request&&body.isConnected)result.innerHTML=`<div class="panel pl-error" role="alert">${icon('info')}<b>${esc(e.message)}</b><a href="#recipes">공식 목록 열기 ${icon('right',15)}</a></div>`;
    }finally{if(current===request)result.removeAttribute('aria-busy');}
  }
  target.onchange=()=>{configure();calculate();};
  if(search)search.oninput=()=>{filter();configure();queue();};
  qty.oninput=queue;
  form.onsubmit=e=>{e.preventDefault();calculate();};
  configure();await calculate();
}

// Cache reads never trigger the game CLI. Refresh only when explicitly requested.
function linkPrices(plan){
  const panel=$('#planShortages'),button=$('#planPrices'),message=$('#planPriceNote');
  const names=plan.raw.map(p=>p.name).filter(marketName);
  const updated=new Set();
  const status=text=>{message.textContent=text;message.hidden=!text;};
  function merge(entries,initial=false){
    if(!panel.isConnected)return;
    const byName=new Map(entries.map(e=>[e.name,e]));
    panel.querySelectorAll('[data-quote]').forEach(el=>{
      const entry=byName.get(plan.raw[+el.dataset.quote].name);
      if(!entry||(initial&&updated.has(entry.name)))return;
      if(!initial)updated.add(entry.name);
      const row=entry.rows[0];
      el.innerHTML=entry.rows.length>1?'여러 규격':`${priceLabel(row)}<small>${quoteTime(entry,row)}</small>`;
    });
  }
  panel.querySelectorAll('[data-compare-raw],[data-price-raw]').forEach(el=>el.onclick=()=>{
    compare(plan.raw[+(el.dataset.compareRaw??el.dataset.priceRaw)],merge);
  });
  document.querySelectorAll('#planSteps [data-compare-step]').forEach(el=>el.onclick=()=>compare(plan.steps[+el.dataset.compareStep],merge));
  if(!plan.raw.length)return;
  api('market').then(({entries})=>merge(entries,true)).catch(()=>status('저장된 시세를 읽지 못했습니다.'));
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
