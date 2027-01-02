import {$,api,esc,icon,keys,n,places,simpleTable,state} from './ui.js';

// Item totals switch between confirmed subtotal and full balance. For locations,
// null breaks the line instead of implying an observation of zero.
const itemKeys=['subtotal',...keys];
const labels={subtotal:'총합/소계',...places,amount:'보유 골드'};
const colors={subtotal:'#34d399',bag:'#60a5fa',personal:'#c084fc',shared:'#fb923c',amount:'#f4c152'};
const stamp=new Intl.DateTimeFormat('ko-KR',{
  year:'numeric',month:'2-digit',day:'2-digit',hour:'2-digit',minute:'2-digit',second:'2-digit',hourCycle:'h23'
});
const time=p=>stamp.format(new Date(p.captured_at));
const periodLabels=[['7','7일'],['30','30일'],['all','전체']];
const periodControls=inline=>`<div class="tr-period" role="group" aria-label="조회 기간">
  ${periodLabels.map(([id,label])=>`<button type="button" data-days="${id}" aria-pressed="${id==='30'}">${inline||id==='all'?'':'최근 '}${label}</button>`).join('')}
</div>`;
const empty=message=>`<div class="tr-empty">${icon('trend',21)}${esc(message)}</div>`;
const labelFor=(key,p)=>key==='subtotal'?(p.total==null?'소계':'총합'):labels[key];

function kpis(series){
  return `<dl class="tr-kpis">${[['latest','최근'],['min','최소'],['max','최대'],['net_change','기간 순변동'],['count','기록 수']].map(([key,label])=>{
    const v=series[key],change=key==='net_change';
    const tone=change&&v?(v>0?'tr-up':'tr-down'):'';
    return `<div><dt>${label}</dt><dd class="${tone}">${change&&v>0?'+':''}${n(v)}${key==='count'?'건':''}</dd></div>`;
  }).join('')}</dl>`;
}

function axis(points,visible){
  let lo=Infinity,hi=-Infinity;
  for(const p of points){
    for(const key of visible){
      if(p[key]==null)continue;
      lo=Math.min(lo,p[key]);
      hi=Math.max(hi,p[key]);
    }
  }
  if(!Number.isFinite(lo))return null;
  // Four whole-number intervals, with enough precision for small
  // movements in a large gold balance. Constant series also have a nonzero range.
  if(hi===lo)lo=0;
  const step=Math.max(1,Math.ceil((hi-lo)/4));
  return {lo,step,y:value=>100-(value-lo)/step*25};
}

function plot(root,points,visible,title){
  if(!points.length){root.innerHTML=empty('선택한 기간에 저장된 기록이 없습니다.');return;}
  if(!visible.length){root.innerHTML=empty('표시할 항목을 하나 이상 선택하세요.');return;}
  const scale=axis(points,visible);
  if(!scale){root.innerHTML=empty('선택한 위치에 조회 기록이 없습니다.');return;}
  const {lo,step,y}=scale,last=points.length-1;
  // Observation index avoids collapsing multiple syncs with the same timestamp.
  const x=i=>last?100*i/last:50;
  const grid=[4,3,2,1,0];
  function curve(key){
    let path='',moves=true,markers='';
    for(let i=0;i<=last;i++){
      const value=points[i][key];
      if(value==null){moves=true;continue;}
      const cy=y(value);
      path+=`${moves?'M':'L'}${x(i)} ${cy}`;
      if(last<70||moves||i===last)markers+=`<circle cx="${x(i)}%" cy="${cy}%" r="${last?3:5}" fill="${colors[key]}" stroke="#141923" stroke-width="1.4"/>`;
      moves=false;
    }
    return `<svg viewBox="0 0 100 100" preserveAspectRatio="none" overflow="visible">
      <path d="${path}" vector-effect="non-scaling-stroke" stroke-linejoin="round" stroke="${colors[key]}" stroke-width="${key==='subtotal'||key==='amount'?2.6:2}" fill="none"/>
    </svg>${markers}`;
  }
  const firstDate=new Date(points[0].captured_at),lastDate=new Date(points[last].captured_at);
  const tickFormat=new Intl.DateTimeFormat('ko-KR',firstDate.toDateString()===lastDate.toDateString()
    ?{hour:'2-digit',minute:'2-digit',hourCycle:'h23'}
    :{year:firstDate.getFullYear()===lastDate.getFullYear()?undefined:'2-digit',month:'numeric',day:'numeric'});
  root.innerHTML=`<div class="tr-readout"><b></b><div>${visible.map(key=>
    `<span class="tr-${key}" data-legend="${key}"></span>`).join('')}</div></div>
    <div class="tr-area">
      <div class="tr-axis" aria-hidden="true">${grid.map(i=>`<span>${n(lo+step*i)}</span>`).join('')}</div>
      <div class="tr-field">
        <svg class="tr-graph" width="100%" height="100%" tabindex="0" role="slider" aria-label="${esc(title)} · 좌우 방향키로 시점 이동"
          aria-valuemin="1" aria-valuemax="${points.length}" aria-valuenow="${points.length}" aria-orientation="horizontal">
          <rect width="100%" height="100%" fill="transparent" class="tr-hit"/>
          ${grid.map(i=>`<line x1="0" x2="100%" y1="${i*25}%" y2="${i*25}%" stroke="rgba(255,255,255,0.08)" stroke-dasharray="${i===4?'none':'3 4'}"/>`).join('')}
          ${[...visible].reverse().map(curve).join('')}
          <g class="tr-cursor"></g>
        </svg>
        <div class="tr-ticks" aria-hidden="true">${last?
          `<span>${tickFormat.format(firstDate)}</span><span>${tickFormat.format(lastDate)}</span>`:''}</div>
      </div>
    </div>
    <small class="tr-hint">${last?'조회 순서대로 표시합니다. 그래프에 마우스를 올리거나 좌우 방향키를 누르면 시점별 수치를 볼 수 있습니다.':'기록이 1건입니다. 다음 기록부터 변화가 선으로 표시됩니다.'}</small>`;
  const svg=$('.tr-graph',root),stamp=$('.tr-readout b',root),cursor=$('.tr-cursor',root);
  const badges=[...root.querySelectorAll('[data-legend]')];
  let index;
  function show(i){
    i=Math.max(0,Math.min(i,last));
    if(index===i)return;
    index=i;
    const point=points[i];
    stamp.textContent=`${time(point)} · #${point.run_id}`;
    for(const badge of badges){
      const key=badge.dataset.legend;
      badge.textContent=`${labelFor(key,point)} ${n(point[key])}`;
    }
    svg.setAttribute('aria-valuenow',String(i+1));
    svg.setAttribute('aria-valuetext',[stamp.textContent,...badges.map(b=>b.textContent)].join(', '));
    cursor.innerHTML=`<line x1="${x(i)}%" x2="${x(i)}%" y1="0" y2="100%" stroke="#64748b" stroke-dasharray="3 3"/>
      ${visible.filter(k=>point[k]!=null).reverse().map(k=>`<circle cx="${x(i)}%" cy="${y(point[k])}%" r="5" fill="#0f131b" stroke="${colors[k]}" stroke-width="2.5"/>`).join('')}`;
  }
  svg.onpointermove=svg.onpointerdown=e=>{
    const rect=svg.getBoundingClientRect();
    if(rect.width)show(Math.round((e.clientX-rect.left)/rect.width*last));
  };
  svg.onkeydown=e=>{
    const to={Home:0,End:last,ArrowLeft:index-1,ArrowDown:index-1,ArrowRight:index+1,ArrowUp:index+1}[e.key];
    if(typeof to==='number'){e.preventDefault();show(to);}
  };
  show(last);
}

function values(root,points,gold){
  if(!points.length)return;
  const details=document.createElement('details');
  details.className='tr-values';
  details.innerHTML=`<summary>시점별 수치 표 · ${n(points.length)}건</summary>`;
  root.append(details);
  details.ontoggle=()=>{
    if(!details.open||$('.scroll',details))return;
    const head=gold?['보유 골드']:['총합','확인분 소계',...Object.values(places)];
    const fields=gold?['amount']:['total',...itemKeys];
    details.insertAdjacentHTML('beforeend',simpleTable(['조회 시각',...head],points.map(p=>
      [`${time(p)} · #${p.run_id}`,...fields.map(k=>n(p[k]))])));
  };
}

function drawCard(root,series,visible,gold=false,inline=false){
  const title=gold?'보유 골드':series.name+' 재고';
  const partial=!gold&&series.points.some(p=>p.total==null);
  root.innerHTML=`${inline?'':`<h2>${esc(title)}<span>단위 · ${gold?'골드':'개'}</span></h2>${kpis(series)}`}
    ${series.multiple_variants?'<p class="tr-notice">이름이 같은 품목을 구분 값과 관계없이 합산했습니다.</p>':''}
    ${partial?'<p class="tr-notice">세 위치를 모두 조회하기 전에는 확인한 수량의 소계로 계산합니다.</p>':''}
    <div class="tr-drawing"></div>`;
  plot($('.tr-drawing',root),series.points,visible,title);
  values(root,series.points,gold);
}

function period(root,update){
  const buttons=[...root.querySelectorAll('[data-days]')];
  for(const button of buttons)button.onclick=()=>{
    if(button.getAttribute('aria-pressed')==='true')return;
    buttons.forEach(el=>el.setAttribute('aria-pressed',String(el===button)));
    update(button.dataset.days);
  };
}
const get=(id,days,selector)=>api('trends?'+new URLSearchParams({
  character_id:id,...(days==='all'?{}:{days}),...selector
}));

export async function renderTrends(container){
  const id=state.id;
  if(!id){
    container.innerHTML=`<div class="panel tr-empty">등록된 캐릭터가 없습니다. <a href="#stock">재고 관리에서 동기화하기</a></div>`;
    return;
  }
  container.innerHTML=`<div id="trends">
    <div class="tr-controls panel">
      <label for="trendItem">품목</label>
      <input id="trendSearch" type="search" aria-label="이력 품목 검색" placeholder="품목 검색" hidden>
      <select id="trendItem" disabled><option>품목 불러오는 중…</option></select>
      ${periodControls(false)}
      <fieldset id="trendSeries"><legend>표시 항목</legend>${itemKeys.map(key=>
        `<label class="tr-${key}"><input type="checkbox" value="${key}" checked>${labels[key]}</label>`).join('')}</fieldset>
    </div>
    <div class="tr-message" role="status"></div>
    <div id="itemTrend" class="panel tr-card"></div>
    <div id="goldTrend" class="panel tr-card"></div>
    <p class="tr-notice">재고는 위치별 마지막 정상 수량을 이어서 표시합니다. 같은 계정·서버의 다른 캐릭터가 갱신한 공용보관함도 포함합니다. 골드는 선택한 캐릭터의 기록만 사용합니다.</p>
  </div>`;
  const root=$('#trends',container),select=$('#trendItem',root),msg=$('.tr-message',root);
  const item=$('#itemTrend',root),gold=$('#goldTrend',root),checks=$('#trendSeries',root);
  const search=$('#trendSearch',root);
  let days='30',chosen=state.stock?.rows?.[0]?.name,result,revision=0,names=[],matches=[];
  function filter(){
    const query=search.value.trim().toLowerCase();
    matches=names.filter(name=>name.toLowerCase().includes(query));
    const current=matches.includes(chosen);
    const hint=!names.length?'품목 없음':matches.length?`${n(matches.length)}개 중 선택`:'검색 결과 없음';
    select.innerHTML=(current?'':`<option value="" disabled selected>${hint}</option>`)+
      matches.map(name=>`<option value="${esc(name)}">${esc(name)}</option>`).join('');
    if(current)select.value=chosen;
    select.disabled=!matches.length;
  }
  function draw(){
    if(!result)return;
    if(result.item)drawCard(item,result.item,[...checks.querySelectorAll(':checked')].map(el=>el.value));
    else item.innerHTML=empty('재고 이력에 저장된 품목이 없습니다.');
  }
  async function reload(){
    const seq=++revision;
    const valid=()=>seq===revision&&root.isConnected&&id===state.id;
    result=null;
    item.hidden=gold.hidden=true;
    msg.textContent='기록을 불러오는 중입니다.';
    try{
      let data=await get(id,days,chosen?{item:chosen}:{});
      if(!valid())return;
      if(!chosen&&data.items.length){
        chosen=data.items[0];
        data=await get(id,days,{item:chosen});
        if(!valid())return;
      }
      result=data;
      names=data.items;
      search.hidden=names.length<=10;
      if(search.hidden)search.value='';
      checks.disabled=!names.length;
      filter();
      msg.textContent='';
      item.hidden=gold.hidden=false;
      draw();
      drawCard(gold,data.gold,['amount'],true);
    }catch(e){
      if(!valid())return;
      msg.textContent=e.message;
      msg.insertAdjacentHTML('beforeend',' <button type="button" class="plain">다시 시도</button>');
      $('button',msg).onclick=reload;
    }
  }
  checks.onchange=draw;
  search.oninput=filter;
  search.onkeydown=e=>{
    if(e.key!=='Enter'||e.isComposing)return;
    const match=matches.length===1?matches[0]:matches.find(name=>name===search.value.trim());
    if(match){chosen=match;reload();}
    else select.focus();
  };
  select.onchange=()=>{chosen=select.value;reload();};
  period(root,value=>{days=value;reload();});
  await reload();
}

export function renderStockTrend(root,itemId){
  const id=state.id;
  let revision=0;
  root.innerHTML=`<div class="tr-inset"><h3>재고 변화</h3>${periodControls(true)}</div><div class="tr-inline"></div>`;
  const content=$('.tr-inline',root);
  async function load(days){
    const seq=++revision;
    const valid=()=>seq===revision&&root.isConnected&&id===state.id;
    content.textContent='기록을 불러오는 중입니다.';
    try{
      const {item}=await get(id,days,{item_id:itemId});
      if(valid())drawCard(content,item,['subtotal'],false,true);
    }catch(e){if(valid())content.textContent=e.message;}
  }
  period(root,load);
  load('30');
}
