import {$,action,api,button,dialog,esc,field,icon,modal,n,run,toast} from './ui.js';
import {itemArt} from './items.js';

const kinds={alter:'가공',craft:'제작'};
const header='종류\t산출물\t산출량\t재료명\t재료량\t시설\t기본시간(초)\t레벨별단축(초)\t변형';
const example=header+'\n가공\t가상 철괴\t2\t가상 철광석\t3\t가상 용광로\t120\t2:10|3:20\t\n가공\t가상 철괴\t2\t가상 석탄\t1\t가상 용광로\t120\t2:10|3:20\t';
const numberAttrs='min="1" max="1000000000000" step="1"';
const fold=value=>String(value??'').trim().normalize().toLowerCase();
const count=value=>Number.isFinite(value)?n(value):'—';
const source=r=>r.official?(r.edited?'공식 수정':'공식'):'직접 등록';
const incomplete=r=>!r.inputs.length||r.seconds==null;
const variant=r=>r.variant==null||r.variant===''?'':(r.variant_type==='number'?'숫자 ':'')+r.variant;
const identity=r=>JSON.stringify([r.kind,r.name,r.variant_type??'none',r.variant]);

function output(r){
  return `<span class="tile">${itemArt(r.name)}</span><span class="rc-output">
    <b>${esc(r.name)} <strong>× ${count(r.yield_qty)}</strong></b>
    <small>${[kinds[r.kind],variant(r),source(r)].filter(Boolean).map(esc).join(' · ')}</small></span>`;
}
function materials(r){
  return r.inputs.length?r.inputs.map(input=>`<span>${esc(input.name)} × ${count(input.qty)}</span>`).join(''):
    '<span class="tag">재료 미정</span>';
}
function timing(r){
  const base=r.seconds==null?'<span class="tag">시간 미정</span>':count(r.seconds)+'초';
  return base+(r.levels.length?`<details><summary>레벨별 단축 ${r.levels.length}개</summary>
    ${r.levels.map(l=>`<small>Lv. ${count(l.level)} · ${count(l.reduction_sec)}초 단축</small>`).join('')}</details>`:'');
}

export async function renderRecipes({openMaster,openPlanner}){
  $('#app').innerHTML=`<section id="recipePage">
    <div class="titlebar">
      <div><h1>레시피 관리</h1><div class="subtitle">제작과 가공 1회에 필요한 재료와 시간을 관리하세요.</div></div>
      <div class="actions">${button('recipeMaster','공식 목록 수집','sync')}${button('recipeImport','일괄 등록','sheet')}${button('recipeAdd','레시피 추가','plus','primary')}</div>
    </div>
    <section class="panel">
      <div class="bar"><h2>레시피 목록 <span id="recipeCount" class="badge"></span></h2>
        <div class="filters">
          <label class="search">${icon('search')}<input id="recipeSearch" type="search" aria-label="레시피 검색" placeholder="산출물, 재료, 시설 검색"></label>
          <label class="select">${icon('filter',16)}<select id="recipeKind" aria-label="레시피 종류">
            <option value="">전체 종류</option><option value="alter">가공</option><option value="craft">제작</option>
          </select>${icon('down',15)}</label>
          <label class="select">${icon('filter',16)}<select id="recipeStatus" aria-label="레시피 상태">
            <option value="">전체 상태</option><option value="incomplete">미완성</option><option value="materials">재료 미정</option>
            <option value="time">시간 미정</option><option value="ready">입력 완료</option>
            <option value="official">공식 전체</option><option value="edited">공식 수정</option><option value="manual">직접 등록</option>
          </select>${icon('down',15)}</label>
        </div>
      </div>
      <div id="recipeList"><p class="rc-empty">레시피를 불러오는 중입니다.</p></div>
    </section>
    <p class="rc-tip">${icon('info',16)} 공식 가공 목록의 부족 재료만으로는 전체 투입량을 알 수 없습니다. 재료 또는 시간이 미정인 항목은 편집에서 보완하세요.</p>
  </section>`;
  const root=$('#recipePage'), list=$('#recipeList'),search=$('#recipeSearch');
  const collator=new Intl.Collator('ko',{numeric:true});
  const kind=$('#recipeKind'),status=$('#recipeStatus'),pageSize=12;
  let rows=[], page=1,revision=0;
  const filters={
    incomplete,materials:r=>!r.inputs.length,time:r=>r.seconds==null,
    ready:r=>!incomplete(r),official:r=>r.official,edited:r=>r.official&&r.edited,manual:r=>!r.official,
  };
  function draw(){
    const query=fold(search.value);
    const matches=rows.filter(r=>(!kind.value||r.kind===kind.value)&&
      (!status.value||filters[status.value](r))&&(!query||
        [r.name,r.variant,r.facility,...r.inputs.map(i=>i.name)].some(value=>fold(value).includes(query))));
    $('#recipeCount',root).textContent=matches.length===rows.length?n(rows.length)+'종':n(matches.length)+' / '+n(rows.length);
    if(!matches.length){
      list.innerHTML=`<div class="rc-empty">${icon(rows.length?'search':'sheet',30)}
        <b>${rows.length?'조건에 맞는 레시피가 없습니다.':'아직 등록된 레시피가 없습니다.'}</b>
        ${rows.length?button('recipeReset','검색과 필터 초기화','','plain'):'공식 목록을 수집하거나 레시피를 직접 추가하세요.'}</div>`;
      if(rows.length)action('#recipeReset',reset);
      return;
    }
    const last=Math.ceil(matches.length/pageSize);
    page=Math.min(page,last);
    const shown=matches.slice((page-1)*pageSize,page*pageSize);
    list.innerHTML=`<table class="rc-table"><thead><tr>
      <th>산출물</th><th>1회 투입 재료</th><th>시설</th><th>기본 시간</th><th>관리</th>
    </tr></thead><tbody>${shown.map((r,i)=>`<tr>
      <td><button type="button" data-edit="${i}" class="item">${output(r)}</button></td>
      <td data-label="재료"><div class="rc-inputs">${materials(r)}</div></td>
      <td data-label="시설">${esc(r.facility)||'—'}</td>
      <td data-label="시간">${timing(r)}</td>
      <td><div class="actions">
        <button type="button" data-edit="${i}" class="plain">편집</button>
        <button type="button" data-plan="${i}">계산기 ${icon('right',14)}</button>
      </div></td></tr>`).join('')}</tbody></table>
      ${last>1?`<div class="pager">
        <button id="recipePrev" aria-label="이전 페이지" ${page===1?'disabled':''}>${icon('left')}</button>
        ${page} / ${last}
        <button id="recipeNext" aria-label="다음 페이지" ${page===last?'disabled':''}>${icon('right')}</button></div>`:''}`;
    list.querySelectorAll('[data-edit]').forEach(el=>el.onclick=()=>editor(shown[Number(el.dataset.edit)],done));
    list.querySelectorAll('[data-plan]').forEach(el=>el.onclick=run(()=>openPlanner(shown[Number(el.dataset.plan)].id)));
    if(last>1){
      const move=offset=>{page+=offset;draw();root.scrollIntoView({block:'start'});};
      $('#recipePrev').onclick=()=>move(-1);
      $('#recipeNext').onclick=()=>move(1);
    }
  }
  function reset(){kind.value=status.value=search.value='';page=1;draw();}
  function update(data){
    rows=[...data.recipes].sort((a,b)=>collator.compare(a.name,b.name)||collator.compare(a.kind,b.kind)||collator.compare(variant(a),variant(b)));
    draw();
  }
  async function reload(){
    const sequence=++revision;
    try{
      const data=await api('recipes');
      if(root.isConnected&&revision===sequence)update(data);
    }catch(e){
      if(!root.isConnected||revision!==sequence)return;
      list.innerHTML=`<div class="rc-empty"><span class="bad">${esc(e.message)}</span>${button('recipeRetry','다시 불러오기','sync')}</div>`;
      action('#recipeRetry',reload);
    }
  }
  function done(data,message){
    if(!root.isConnected)return;
    revision++;
    update(data);
    toast(message);
  }
  function filter(){page=1;draw();}
  kind.onchange=status.onchange=search.oninput=filter;
  action('#recipeAdd',()=>editor(null,done));
  action('#recipeImport',()=>bulkEditor(rows,done));
  action('#recipeMaster',async()=>{
    await openMaster();
    if(dialog.open)dialog.addEventListener('close',()=>{if(root.isConnected)reload();},{once:true});
    else if(root.isConnected)await reload();
  });
  await reload();
}

function inputLine(row={}){
  return `<div class="rc-line" data-material>
    <input name="input_name" aria-label="재료명" maxlength="160" placeholder="재료명" value="${esc(row.name)}">
    <input name="input_qty" aria-label="재료량" type="number" ${numberAttrs} placeholder="수량" value="${esc(row.qty)}">
    <button type="button" class="plain" aria-label="재료 삭제" data-drop>${icon('close')}</button></div>`;
}
function levelLine(row={}){
  return `<div class="rc-line" data-level>
    <input name="level" aria-label="시설 레벨" type="number" min="1" max="100" step="1" placeholder="레벨 1~100" value="${esc(row.level)}">
    <input name="reduction_sec" aria-label="단축 시간(초)" type="number" min="0" step="1" placeholder="단축 초" value="${esc(row.reduction_sec)}">
    <button type="button" class="plain" aria-label="단축 시간 삭제" data-drop>${icon('close')}</button></div>`;
}
function readRows(root,selector,level=false){
  const entries=[];
  const seen=new Set();
  for(const row of root.querySelectorAll(selector)){
    const [first,second]=row.querySelectorAll('input');
    const value=first.value.trim().normalize();
    if(!value&&!second.value)continue;
    if(!value||!second.value)throw Error(level?'시설 레벨과 단축 초를 함께 입력하세요.':'재료명과 수량을 함께 입력하세요.');
    const key=level?Number(value):value;
    if(seen.has(key))throw Error(level?'같은 레벨은 한 번만 등록하세요.':'같은 재료는 수량을 합쳐 한 번만 입력하세요.');
    seen.add(key);
    entries.push(level?{level:key,reduction_sec:Number(second.value)}:{name:key,qty:Number(second.value)});
  }
  return entries;
}

function editor(row,done){
  const r=row||{kind:'alter',yield_qty:1,inputs:[],levels:[]};
  const fixed=r.official?'readonly':'';
  const remove=r.official?'공식값 복원':'레시피 삭제';
  modal(row?'레시피 편집':'레시피 추가',`
    <form id="recipeForm">
      ${r.official?'<p>공식 항목의 종류, 산출물과 변형은 고정됩니다. 나머지 값은 이 기기에서 수정할 수 있습니다.</p>':''}
      <div class="fields">
        <label>종류<select name="kind" ${r.official?'disabled':''}>${Object.entries(kinds).map(([key,label])=>
          `<option value="${key}" ${r.kind===key?'selected':''}>${label}</option>`).join('')}</select></label>
        ${field('산출물','name',r.name,'text',`required maxlength="160" ${fixed}`)}
        ${field('변형 (선택)','variant',r.variant,'text',`maxlength="160" ${fixed}`)}
        ${field('1회 산출량','yield_qty',r.yield_qty,'number',numberAttrs+' required')}
        ${field('시설 (선택)','facility',r.facility,'text','maxlength="160"')}
        ${field('기본 시간(초)','seconds',r.seconds,'number','min="0" max="1000000000000" step="1" placeholder="미정"')}
      </div>
      <div class="rc-group"><h3>1회 투입 재료</h3>${button('recipeAddInput','재료 추가','plus','plain')}</div>
      <div id="recipeInputs">${(r.inputs.length?r.inputs:[{}]).map(inputLine).join('')}</div>
      <p>필요한 재료 전체를 입력하세요. 재료가 없거나 기본 시간이 비어 있으면 미완성으로 저장합니다. 0초는 즉시 완료입니다.</p>
      <div class="rc-group"><h3>시설 레벨별 단축 시간</h3>${button('recipeAddLevel','레벨 추가','plus','plain')}</div>
      <div id="recipeLevels">${r.levels.map(levelLine).join('')}</div>
      <p>레벨마다 기본 시간에서 줄어드는 초를 입력하세요.</p>
      <div class="end">
        ${row&&(!r.official||r.edited)?button('recipeRemove',remove,'','plain danger'):''}
        ${button('recipeCancel','취소')}<button type="submit" id="recipeSave" class="primary">저장</button>
      </div>
    </form>
    <div id="recipeConfirm" hidden></div>`);
  const form=$('#recipeForm');
  const append=(selector,html)=>{
    const list=$(selector,form);
    list.insertAdjacentHTML('beforeend',html);
    $('input',list.lastElementChild).focus();
  };
  action('#recipeAddInput',()=>append('#recipeInputs',inputLine()));
  action('#recipeAddLevel',()=>append('#recipeLevels',levelLine()));
  form.onclick=e=>e.target.closest('[data-drop]')?.closest('.rc-line').remove();
  action('#recipeCancel',()=>dialog.close());
  const value=key=>$('[name="'+key+'"]',form).value.trim();
  form.onsubmit=run(async()=>{
    const seconds=value('seconds')===''?null:Number(value('seconds'));
    const inputs=readRows(form,'[data-material]');
    const levels=readRows(form,'[data-level]',true);
    if(levels.length&&seconds===null)throw Error('단축 시간을 등록하려면 기본 시간을 입력하세요.');
    if(levels.some(l=>l.reduction_sec>seconds))throw Error('단축 시간은 기본 시간 이하여야 합니다.');
    const record={kind:value('kind'),name:value('name'),variant:value('variant'),facility:value('facility'),
      yield_qty:Number(value('yield_qty')),seconds,inputs,levels};
    if(row)record.id=row.id;
    // Another tab might have collected newer official values while this form was open.
    if(r.official){
      if(record.yield_qty===r.yield_qty)delete record.yield_qty;
      if(inputs.length===r.inputs.length&&inputs.every((x,i)=>
          x.name===r.inputs[i].name&&x.qty===r.inputs[i].qty))delete record.inputs;
    }
    const data=await api('recipes/save',record);
    if(form.isConnected)dialog.close();
    done(data,'레시피를 저장했습니다.');
  });
  if($('#recipeRemove'))action('#recipeRemove',()=>{
    form.hidden=true;
    const confirmation=$('#recipeConfirm');
    confirmation.hidden=false;
    confirmation.innerHTML=`<p><b>${esc(r.name)} ${esc(variant(r))}</b> ${r.official?'항목을 공식값으로 복원할까요? 직접 수정한 내용은 사라집니다.':'레시피를 삭제할까요? 삭제한 레시피는 복구할 수 없습니다.'}</p>
      <div class="end">${button('cancelRemove','취소')}${button('confirmRemove',remove,'','stop')}</div>`;
    action('#cancelRemove',()=>{confirmation.hidden=true;form.hidden=false;});
    action('#confirmRemove',async()=>{
      const data=await api('recipes/remove',{id:r.id});
      if(form.isConnected)dialog.close();
      done(data,r.official?'공식값을 복원했습니다.':'레시피를 삭제했습니다.');
    });
    $('#cancelRemove').focus();
  });
}

function bulkEditor(rows,done){
  modal('레시피 일괄 등록',`
    <div id="recipeBulk">
      <p>구글 시트나 엑셀에서 첫 줄의 열 이름까지 복사해 붙여 넣으세요. 재료마다 한 줄씩, 종류는 가공 또는 제작으로 적습니다.</p>
      <div class="rc-group"><b>표 양식</b>${button('recipeCopy','열 이름 복사','copy','plain')}</div>
      <code id="recipeHeader">${header.replaceAll('\t',' · ')}</code>
      <details><summary>입력 예시와 규칙</summary>
        <pre>${example.replaceAll('\t',',')}</pre>
        <p>같은 종류·산출물·변형은 하나의 레시피입니다. 신규 등록은 산출량이 필요합니다. 수정할 때 비워 둔 항목은 기존 값을 유지합니다.</p>
        <p>레벨별 단축은 <code>2:10|3:20</code>처럼 입력합니다. 2레벨은 10초, 3레벨은 20초 단축됩니다. 숫자와 문자가 같은 변형은 <code>숫자:1</code>과 <code>문자:1</code>로 구분합니다.</p>
      </details>
      <label class="file">UTF-8 파일 선택<input id="recipeFile" type="file" accept=".csv,.tsv,.txt"></label>
      <textarea id="recipeSheet" rows="5" wrap="off" spellcheck="false" aria-label="일괄 등록할 레시피 표" placeholder="CSV 또는 탭으로 구분한 표를 붙여 넣으세요."></textarea>
      <p class="warn">기존 레시피에 재료를 입력하면 전체 재료 목록을 표에 적은 재료로 교체합니다.</p>
      <div id="recipeChanges" aria-live="polite"></div>
      <div class="end">
        ${button('recipePreview','미리보기')}
        <button type="button" class="primary" id="recipeApply" disabled>일괄 등록</button>
      </div>
    </div>`);
  const sheet=$('#recipeSheet'),file=$('#recipeFile'),preview=$('#recipePreview');
  const apply=$('#recipeApply'),changes=$('#recipeChanges');
  let reviewed=null,busy=false;
  function clear(){
    reviewed=null;
    apply.disabled=true;
    changes.replaceChildren();
    $('#err').hidden=true;
  }
  sheet.oninput=()=>{clear();file.value='';};
  action('#recipeCopy',async()=>{
    try{await navigator.clipboard.writeText(header);$('#recipeCopy').textContent='복사 완료';}
    catch{
      const el=$('#recipeHeader');
      el.textContent=header;
      window.getSelection().selectAllChildren(el);
      $('#recipeCopy').textContent='선택한 열 이름을 복사하세요';
    }
  });
  file.onchange=run(async()=>{
    const selected=file.files[0];
    if(!selected)return;
    clear();
    sheet.value='';
    const text=await selected.text();
    if(file.files[0]===selected)sheet.value=text;
  });
  const existing=new Set(rows.map(identity)),ids=new Set(rows.map(r=>r.id));
  function show(items){
    const found=r=>ids.has(r.id)||existing.has(identity(r));
    const updates=items.filter(found).length;
    changes.innerHTML=`<b>추가 ${n(items.length-updates)}건 · 갱신 ${n(updates)}건</b>
      <div class="rc-preview">${items.map(r=>`<div>
        <span class="badge">${found(r)?'갱신':'추가'}</span>
        <b>${esc(r.name)} × ${count(r.yield_qty)}</b>
        <span>${[kinds[r.kind],variant(r),r.facility].filter(Boolean).map(esc).join(' · ')}</span>
        <div class="rc-inputs">${materials(r)}</div>
        <div>기본 시간 ${timing(r)}</div>
      </div>`).join('')}</div>`;
    apply.scrollIntoView({block:'nearest'});
  }
  async function submit(save){
    if(busy)return;
    const text=sheet.value;
    if(!text.trim())throw Error('표를 붙여 넣거나 파일을 선택하세요.');
    if(save&&reviewed!==text)throw Error('변경한 내용을 먼저 미리보기로 확인하세요.');
    if(!save)clear();
    sheet.readOnly=file.disabled=preview.disabled=apply.disabled=busy=true;
    try{
      const data=await api('recipes/import',{text,apply:save});
      if(save){
        if(sheet.isConnected)dialog.close();
        done(data,'레시피를 일괄 등록했습니다.');
      }else if(sheet.isConnected&&sheet.value===text){
        if(!data.recipes.length){
          changes.textContent='현재 레시피와 비교해 바뀌는 항목이 없습니다.';
          return;
        }
        show(data.recipes);
        reviewed=text;
      }
    }finally{
      sheet.readOnly=file.disabled=preview.disabled=busy=false;
      apply.disabled=reviewed!==sheet.value;
    }
  }
  preview.onclick=()=>run(()=>submit(false))();
  apply.onclick=()=>run(()=>submit(true))();
  sheet.focus();
}
