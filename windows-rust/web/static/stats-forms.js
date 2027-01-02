import {$,action,api,button,dialog,esc,field,icon,keys,modal,n,places,run,simpleTable,state} from './ui.js';

const clock=new Intl.DateTimeFormat('ko-KR',{year:'numeric',month:'2-digit',day:'2-digit',
  hour:'2-digit',minute:'2-digit',second:'2-digit',hour12:false});
export const stamp=iso=>clock.format(new Date(iso));
const opened=root=>root.isConnected&&dialog.open;
const target=({activity,condition,item})=>({activity,condition,item});
const label=r=>esc([r.item,r.activity,r.condition].filter(Boolean).join(' · '));
const person=r=>esc(`${r.character} · ${r.server} (${r.account})`);
const call=({params},op,body)=>api('stats/'+op,{...params,...body});

async function save(context,root,op,body,message){
  if(state.id!==context.params.character_id)throw Error('캐릭터가 변경되었습니다. 화면을 새로고침해 주세요.');
  const result=await call(context,op,body);
  if(opened(root))dialog.close();
  context.updated(result,message);
}

function options(id,names){
  return `<datalist id="${id}">${[...new Set(names.filter(Boolean))].sort((a,b)=>a.localeCompare(b,'ko'))
    .map(name=>`<option value="${esc(name)}"></option>`).join('')}</datalist>`;
}
function targetInputs({activities,summary},row,locked=false){
  const lock=locked?'readonly':'';
  return `<div class="fields st-target">
    ${field('활동','activity',row.activity,'text',`required maxlength="160" list="stActivities" ${lock}`)}
    ${field('조건 (선택)','condition',row.condition,'text',`maxlength="200" list="stConditions" ${lock}`)}
    ${field('아이템','item',row.item,'text',`required maxlength="160" list="stItems" ${lock}`)}
    </div>${options('stActivities',activities)}
    ${options('stConditions',summary.map(s=>s.condition))}
    ${options('stItems',summary.map(s=>s.item).concat((state.stock?.rows||[]).map(r=>r.name)))}`;
}
function submit(id,text){
  return `<div class="end"><button type="submit" id="${id}" class="primary">${icon('check')}${text}</button></div>`;
}

export function rateForm(context,row={}){
  modal(row.percent==null?'공식 확률 추가':'공식 확률 수정',`<form id="rateForm" class="st-form">
    <p>모든 캐릭터가 공유합니다. 같은 활동·조건·아이템에 새 값을 저장하면 이전 값은 이력에 남습니다.</p>
    ${targetInputs(context.data,row,!!row.item)}
    <div class="fields">
      ${field('공식 확률 (%)','percent',row.percent,'number','required step="any" min="0" max="100"')}
      ${field('적용일 (선택)','effective_date',row.effective_date,'date','max="9999-12-31"')}
    </div>
    <div class="fields">${field('출처 (선택)','source',row.source,'text','maxlength="1000" placeholder="공지 제목이나 주소"')}</div>
    ${submit('rateSave','확률 저장')}</form>`);
  const form=$('#rateForm');
  form.onsubmit=run(async()=>{
    const data=Object.fromEntries(new FormData(form));
    await save(context,form,'rate',{...data,percent:Number(data.percent)},'공식 확률을 저장했습니다.');
  });
}

export async function rateHistory(context,row){
  modal('공식 확률 변경 이력',`<div class="st-form"><p><b>${label(row)}</b></p>
    <div id="rateHistory" role="status">이력을 불러오고 있습니다.</div></div>`);
  const root=$('#rateHistory');
  try{
    const {history}=await call(context,'rate-history',target(row));
    if(!opened(root))return;
    root.innerHTML=simpleTable(['공식 확률','출처','적용일','저장 일시'],history.map((r,i)=>[
      `<b>${r.percent}%</b> ${i===0?'<span class="badge">최신</span>':''}`,esc(r.source||'—'),
      esc(r.effective_date||'—'),stamp(r.recorded_at)]));
  }catch(e){root.textContent=e.message;}
}

const example=[
  '활동\t조건\t아이템\t공식 확률(%)\t출처\t적용일',
  '가상 채집\t예시 도구\t가상 원목\t25%\t예시 출처\t2026-01-01',
  '가상 채집\t예시 도구\t가상 잎사귀\t12.5\t예시 출처\t2026-01-01'
].join('\n');

export function importRates(context){
  modal('공식 확률 일괄 등록',`<div class="st-form" id="statsBulk">
    <p>첫 행에 <b>활동, 조건, 아이템, 공식 확률(%), 출처, 적용일</b>을 넣어 주세요.
      조건·출처·적용일 열은 생략할 수 있습니다. 적용일은 YYYY-MM-DD 형식으로 입력하세요.</p>
    <div class="actions">${button('statsExample','예제 불러오기','sheet')}${button('statsCopy','예제 복사','copy')}</div>
    <p class="st-help">예제는 가상 품목과 가상 수치입니다. 적용하면 예제도 DB에 저장됩니다.</p>
    <label class="file">UTF-8 파일 선택<input type="file" id="statsFile" accept=".csv,.tsv,.txt"></label>
    <div class="fields"><label>표 붙여넣기 (TSV / CSV)
      <textarea id="statsSheet" rows="5" spellcheck="false" placeholder="엑셀이나 구글 시트에서 복사한 표를 붙여넣으세요."></textarea>
    </label></div>
    <div id="statsChanges" role="status"></div>
    <div class="end">${button('statsPreview','미리보기','search')}
      <button type="button" id="statsApply" class="primary" disabled>${icon('check')}적용</button></div></div>`);
  const root=$('#statsBulk'),box=$('#statsSheet'),preview=$('#statsChanges'),apply=$('#statsApply');
  let checked=null,revision=0;
  function reset(){
    revision++;
    checked=null;
    apply.disabled=true;
    preview.replaceChildren();
    $('#err').hidden=true;
  }
  box.oninput=reset;
  $('#statsExample').onclick=()=>{box.value=example;reset();};
  action('#statsCopy',async()=>{
    try{await navigator.clipboard.writeText(example);}
    catch{throw Error('복사 권한이 없습니다. 예제를 불러온 뒤 직접 복사하세요.');}
    if(opened(root))$('#statsCopy').textContent='복사 완료';
  });
  $('#statsFile').onchange=run(async e=>{
    const file=e.target.files[0];
    if(!file)return;
    e.target.value='';
    reset();
    const current=revision;
    const text=await file.text();
    if(opened(root)&&current===revision){box.value=text;reset();}
  });
  action('#statsPreview',async()=>{
    reset();
    const current=revision,text=box.value;
    const {rates}=await call(context,'import',{text,apply:false});
    if(!opened(root)||current!==revision)return;
    const added=rates.filter(r=>r.change==='add').length;
    preview.innerHTML=rates.length?`<p><b>추가 ${n(added)}건 · 갱신 ${n(rates.length-added)}건</b> · 변경되는 항목만 표시합니다.</p>`+
      simpleTable(['구분','아이템 · 활동 · 조건','공식 확률','출처','적용일'],rates.map(r=>[
        r.change==='add'?'추가':'갱신',label(r),r.percent+'%',esc(r.source||'—'),esc(r.effective_date||'—')])):
      '변경되는 항목이 없습니다.';
    if(rates.length){checked=text;apply.disabled=false;}
    preview.scrollIntoView({block:'nearest'});
  });
  action('#statsApply',async()=>{
    if(checked==null||checked!==box.value)throw Error('등록할 표를 다시 미리보기 해 주세요.');
    await save(context,root,'import',{text:checked,apply:true},'표에서 변경된 공식 확률을 저장했습니다.');
  });
}

export function observeForm(context,row={}){
  const owner=state.characters.find(c=>c.id===context.params.character_id);
  if(!owner)return;
  modal('실측 기록',`<form id="observeForm" class="st-form">
    <p>기록할 캐릭터 <b>${person(owner)}</b></p>
    <div class="tabs" role="group" aria-label="입력 방식">
      ${button('statsDirect','직접 입력','','active')}${button('statsSnapshot','전후 스냅샷 비교','history')}</div>
    <div id="statsPair" hidden>
      <div class="fields">
        <label>활동 전<select name="before_run"></select></label>
        <label>활동 후<select name="after_run"></select></label>
      </div>
      <div id="statsDiff" role="status"></div>
    </div>
    ${targetInputs(context.data,row)}
    <div id="statsDelta" role="status" hidden></div>
    <div class="fields">
      ${field('시도 수 (회)','attempts','','number','min="1" max="1000000000" required')}
      ${field('획득 수 (개)','quantity','','number','min="0" max="1000000000000" required')}
      ${field('성공 횟수 (선택)','successes','','number','min="0" max="1000000000"')}
    </div>
    <p class="st-help">성공 횟수는 한 개 이상 획득한 시도 수입니다. 모르면 비워 두세요.
      이 경우 회당 획득량만 계산합니다.</p>
    <div class="fields">${field('메모 (선택)','note',row.note,'text','maxlength="300"')}</div>
    <label class="st-confirm" hidden><input type="checkbox" name="confirmed">
      이동·소비·다른 보상을 제외하고 실제 획득 수를 확인했습니다.</label>
    ${submit('observeSave','실측 저장')}</form>`);
  const form=$('#observeForm'),mode=snapshotMode(context,form);
  form.onsubmit=run(async()=>{
    const d=Object.fromEntries(new FormData(form));
    await save(context,form,'observe',{...target(d),attempts:Number(d.attempts),quantity:Number(d.quantity),
      successes:d.successes===''?null:Number(d.successes),note:d.note,...mode()},'실측 기록을 저장했습니다.');
  });
}

const signature=r=>keys.filter(k=>r.locations[k]?.status==='ok').join(',');
const signed=v=>(v>0?'+':'')+n(v);

function snapshotMode(context,form){
  const direct=$('#statsDirect'),compare=$('#statsSnapshot'),pair=$('#statsPair');
  const before=$('[name=before_run]',form),after=$('[name=after_run]',form);
  const item=$('[name=item]',form),qty=$('[name=quantity]',form),confirm=$('[name=confirmed]',form);
  const diff=$('#statsDiff'),delta=$('#statsDelta'),submit=$('#observeSave');
  const ids=()=>({before_run:Number(before.value),after_run:Number(after.value)});
  let selected=false,ready=false,comparison=null,generation=0,delay,originalQuantity='',originalItem='';
  const active=token=>token===generation&&opened(form)&&selected;

  function reset(){
    generation++;
    clearTimeout(delay);
    ready=false;
    submit.disabled=confirm.disabled=true;
    confirm.checked=false;
    qty.value='';
    qty.readOnly=true;
    delta.hidden=true;
    $('#err').hidden=true;
  }
  function choose(){
    if(!selected||!comparison)return;
    reset();
    const name=item.value.trim(),token=generation;
    let change;
    diff.querySelectorAll('[data-change]').forEach(btn=>{
      const current=comparison.changed[btn.dataset.change];
      btn.setAttribute('aria-pressed',current.item===name);
      if(current.item===name)change=current;
    });
    if(!name)return;
    delta.hidden=false;
    function show(r){
      delta.innerHTML=`<b>${n(r.before)}개 → ${n(r.after)}개 · 순변동 ${signed(r.change)}개</b>
        <span>실제 획득 수와 다르면 아래에서 수정하세요.</span>`;
      if(r.change>=0)qty.value=String(r.change);
      qty.readOnly=submit.disabled=confirm.disabled=false;
      ready=true;
    }
    if(change){show(change);return;}
    // Unchanged items may still have drops. Resolve totals without guessing based on the change list.
    delta.textContent='해당 품목의 수량을 확인하고 있습니다.';
    delay=setTimeout(async()=>{
      if(!active(token))return;
      try{
        const result=await call(context,'delta',{...ids(),item:name});
        if(active(token))show(result);
      }catch(e){if(active(token))delta.textContent=e.message;}
    },220);
  }
  async function loadDelta(){
    reset();
    comparison=null;
    const token=generation;
    diff.textContent='스냅샷을 비교하고 있습니다.';
    try{
      const result=await call(context,'delta',ids());
      if(!active(token))return;
      comparison=result;
      const {changed,ambiguous,locations}=result;
      diff.innerHTML=`<b>${locations.map(k=>places[k]).join(' · ')} 변동 ${n(changed.length)}종</b>
        <div class="st-chips">${changed.map((r,i)=>
          `<button type="button" data-change="${i}">${esc(r.item)} <b>${signed(r.change)}</b></button>`).join('')}</div>
        <small>변동 품목을 누르거나 아래에 아이템을 입력하세요.</small>
        ${ambiguous.length?`<p class="warn">같은 이름의 품목은 구분해 직접 입력하세요. ${esc(ambiguous.join(', '))}</p>`:''}`;
      diff.querySelectorAll('[data-change]').forEach(btn=>btn.onclick=()=>{
        item.value=changed[btn.dataset.change].item;
        choose();
      });
      choose();
    }catch(e){if(active(token))diff.textContent=e.message;}
  }
  async function loadRuns(){
    reset();
    comparison=null;
    const token=generation;
    before.disabled=after.disabled=true;
    diff.textContent='동기화 이력을 불러오고 있습니다.';
    try{
      const history=await api('history?character_id='+context.params.character_id);
      if(!active(token))return;
      const runs=history.filter(r=>r.status==='ok'&&signature(r));
      before.innerHTML=after.innerHTML=runs.map(r=>`<option value="${r.run_id}">
        #${r.run_id} · ${stamp(r.captured_at)} · ${signature(r).split(',').map(k=>places[k]).join(', ')}</option>`).join('');
      // History is newest first. Select the most recent comparable pair by default.
      const oldest=new Map(runs.map(r=>[signature(r),r.captured_at]));
      const end=runs.find(r=>oldest.get(signature(r))<r.captured_at);
      if(!end){
        diff.textContent='같은 위치를 서로 다른 시각에 정상 동기화한 기록 두 건이 필요합니다. 재고 관리에서 동기화하거나 직접 입력해 주세요.';
        return;
      }
      before.value=runs.find(r=>signature(r)===signature(end)&&r.captured_at<end.captured_at).run_id;
      after.value=end.run_id;
      before.disabled=after.disabled=false;
      await loadDelta();
    }catch(e){if(active(token))diff.textContent=e.message;}
  }
  function switchMode(on){
    selected=on;
    pair.hidden=confirm.parentElement.hidden=!on;
    confirm.required=on;
    for(const btn of [direct,compare]){
      const current=on===(btn===compare);
      btn.classList.toggle('active',current);
      btn.setAttribute('aria-pressed',current);
    }
    if(on){originalQuantity=qty.value;originalItem=item.value;loadRuns();}
    else{
      reset();
      qty.value=originalItem===item.value?originalQuantity:'';
      qty.readOnly=submit.disabled=false;
    }
  }
  before.onchange=after.onchange=loadDelta;
  direct.onclick=()=>{if(selected)switchMode(false);};
  compare.onclick=()=>{if(!selected)switchMode(true);};
  item.oninput=choose;
  qty.oninput=()=>{confirm.checked=false;};
  switchMode(false);
  return ()=>{
    if(!selected)return {};
    if(!ready||!confirm.checked)throw Error('재고 변동과 실제 획득 수를 확인해 주세요.');
    return {...ids(),confirmed:true};
  };
}

export function cancelObservation(context,row){
  modal('실측 기록 취소',`<div class="st-form">
    <p><b>${person(row)}</b><br>${label(row)}<br>${stamp(row.recorded_at)} · 시도 ${n(row.attempts)}회 · 획득 ${n(row.quantity)}개</p>
    <p>이 기록을 취소할까요? 원본은 보존하고 통계에서 제외합니다.</p>
    <div class="end">${button('statsBack','돌아가기')}${button('cancelObservation','기록 취소','','stop')}</div>
    </div>`);
  const root=$('#cancelObservation');
  $('#statsBack').onclick=()=>dialog.close();
  action('#cancelObservation',()=>save(context,root,'cancel',{observation_id:row.id},'실측 기록을 취소했습니다.'));
}
