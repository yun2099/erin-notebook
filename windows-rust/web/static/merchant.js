import {$,action,api,button,dialog,esc,field,icon,modal,n,run,state,when} from './ui.js';

export const kinds={trade:'물물교환',shop:'골드 상점',market:'거래소 시세'};
const period={daily:'일일',weekly:'주간',unlimited:'무제한'};
const scope={character:'캐릭터',server:'서버'};
export const days=['월','화','수','목','금','토','일'];
const number='min="1" max="1000000000" step="1" required';
const amount=(label,key,value=1)=>field(label,key,value,'number',number);
const text=(label,key,value,required=false)=>field(label,key,value,'text','maxlength="160"'+(required?' required':''));
const select=(label,key,entries,chosen)=>`<label>${label}<select name="${key}">${Object.entries(entries).map(([k,t])=>
  `<option value="${k}" ${k===String(chosen)?'selected':''}>${t}</option>`).join('')}</select></label>`;
export const seller=r=>[r.npc,r.region,r.variant].filter(Boolean).map(esc).join(' · ');
export const periodInfo=r=>r.period==='unlimited'?'무제한':
  `${period[r.period]} ${n(r.limit)}회 · ${r.remaining==null?'잔여 미확인':`${n(r.remaining)}회 남음`}`;
export function available(r){
  if(r.within_limit===false)return '<span class="tag">횟수 부족</span>';
  if(r.possible==null)return '<span class="sp-muted">가능 여부 미확인</span>';
  if(!r.possible)return `<span class="tag">${r.kind==='trade'?'재료':'골드'} 부족</span>`;
  return `<span class="badge">${r.kind==='trade'?'교환':'구매'} 가능</span>`;
}

// One in-flight write per dialog. A stale response must not close a newer dialog.
function writer(done){
  const owner=state.id,root=$('#dialog>section');
  let busy=false;
  return async(method,payload,message)=>{
    if(busy||!root.isConnected)return;
    if(owner!==state.id)throw Error('저장 대상이 변경되었습니다. 창을 닫고 다시 시도하세요.');
    busy=true;
    try{
      const result=await api('merchant/'+method,{...payload,character_id:owner});
      if(root.isConnected)dialog.close();
      done(result,message);
    }finally{busy=false;}
  };
}

export function settings(data,done){
  const week=Object.fromEntries(days.map((d,i)=>[i+1,d+'요일']));
  const hours=Array.from({length:24},(_,i)=>i+'시');
  modal('초기화 기준',`<form id="supplySettings">
    <p>한국 시간(KST)을 기준으로 모든 캐릭터의 교환·구매 기록에 적용합니다. 일일 제한은 매일, 주간 제한은 선택한 요일에 초기화됩니다.</p>
    <div class="fields">${select('초기화 시각','reset_hour',hours,data.reset_hour)}
    ${select('주간 초기화 요일','reset_day',week,data.reset_day)}</div>
    <p>기준을 바꾸면 기존 기록으로 잔여 횟수를 다시 계산합니다.</p>
    <div class="end"><button class="primary">기준 저장</button></div></form>`);
  const write=writer(done),form=$('#supplySettings');
  form.onsubmit=run(()=>write('settings',{reset_hour:+form.elements.reset_hour.value,reset_day:+form.elements.reset_day.value},'초기화 기준을 저장했습니다.'));
}

export function record(r,done){
  const actor=state.characters.find(c=>c.id===state.id);
  if(!actor)throw Error('재고 관리에서 저장 대상을 먼저 등록하세요.');
  const verb=r.kind==='trade'?'교환':'구매',disabled=r.remaining===0;
  const previous=r.last_record;
  modal(verb+' 기록',`<form id="supplyRecord">
    <b>${esc(r.name)} × ${n(r.qty)}</b> · ${seller(r)}
    <p>${esc(actor.character)} · ${esc(actor.server)} (${esc(actor.account)})<br>
      ${scope[r.scope]} 기준 · ${periodInfo(r)}${r.reset_at?' · 다음 초기화 '+when(r.reset_at):''}</p>
    <p>게임에서 이미 ${verb}한 횟수를 기록합니다. 저장된 보유 재료와 골드는 바뀌지 않습니다.</p>
    ${disabled?'<p class="warn">남은 횟수가 없습니다.</p>':`<div class="fields">
      <label>${verb} 횟수<input name="count" type="number" min="1" max="${r.remaining??1000000000}" step="1" required value="1"></label>
      <label>획득량<output id="obtained"></output></label></div>`}
    ${previous?`<p>이 캐릭터의 최근 기록 · ${when(previous.at)}에 ${n(previous.count)}회</p>`:''}
    <div class="end">
      ${previous?button('supplyUndo','최근 기록 취소','','plain danger'):''}
      ${button('supplyCancel','닫기')}
      ${disabled?'':`<button id="recordSave" class="primary">${verb} 기록</button>`}
    </div></form>`);
  const write=writer(done),form=$('#supplyRecord'),count=form.elements.count;
  action('#supplyCancel',()=>dialog.close());
  if(previous)action('#supplyUndo',()=>write('record',{id:r.id,undo_id:previous.id},'최근 기록을 취소했습니다.'));
  if(count){
    const update=()=>$('#obtained').textContent=count.validity.valid?`${n(BigInt(r.qty)*BigInt(+count.value))}개`:'—';
    count.oninput=update;update();
    form.onsubmit=run(()=>{
      if(r.reset_at&&Date.parse(r.reset_at)<=Date.now())throw Error('초기화 시각이 지났습니다. 새 잔여 횟수를 확인한 뒤 기록하세요.');
      return write('record',{id:r.id,count:+count.value},`${verb} 횟수를 기록했습니다.`);
    });
  }else form.onsubmit=e=>e.preventDefault();
}

function inputLine(row={}){
  return `<div class="rc-line">
    <input name="input_name" aria-label="요구 아이템" maxlength="160" required placeholder="아이템명" value="${esc(row.name)}">
    <input name="input_qty" aria-label="요구량" type="number" ${number} placeholder="수량" value="${esc(row.qty)}">
    <button type="button" class="plain" aria-label="재료 삭제" data-drop>${icon('close')}</button></div>`;
}
export function editor(kind,row,done){
  const trade=kind==='trade';
  const r=row||{inputs:[],period:'unlimited',scope:'character'};
  modal(kinds[kind]+(row?' 편집':' 추가'),`<form id="offerForm">
    <div class="fields">
      ${text(trade?'획득 아이템':'아이템명','name',r.name,true)}
      ${amount(trade?'1회 획득량':'1회 구매 수량','qty',r.qty)}
      ${text('NPC / 판매처','npc',r.npc)}
      ${text('지역','region',r.region)}
      ${text('구분 (선택)','variant',r.variant)}
      ${trade?'':amount('1회 구매 가격 (골드)','price',r.price??'')}
    </div>
    <p>NPC 또는 지역 중 하나를 입력하세요. 같은 곳의 여러 조건은 구분 칸에 적어 두세요.</p>
    ${trade?`<div class="rc-group"><h3>1회 요구 재료</h3>${button('supplyAddInput','재료 추가','plus','plain')}</div>
      <div id="supplyInputs">${(r.inputs.length?r.inputs:[{}]).map(inputLine).join('')}</div>`:
      '<p>한 번에 한 개씩 팔면 수량은 1, 가격은 개당 골드로 입력하세요. 묶음 상품은 묶음 전체 수량과 가격을 입력하세요.</p>'}
    <div class="fields">
      ${select('제한 주기','period',period,r.period)}
      ${amount('최대 횟수','limit',r.limit??1)}
      ${select('제한 범위','scope',scope,r.scope)}
    </div>
    <p id="scopeHint">서버 기준은 같은 계정과 서버의 모든 캐릭터가 횟수를 공유합니다.</p>
    <div class="end">${row?button('offerRemove','삭제','','plain danger'):''}
      ${button('offerCancel','취소')}<button id="offerSave" class="primary">저장</button></div>
    </form><div id="offerConfirm" hidden></div>`);
  const form=$('#offerForm'),el=form.elements,write=writer(done);
  const update=()=>{
    const unlimited=el.period.value==='unlimited';
    el.limit.disabled=el.scope.disabled=unlimited;
    $('#scopeHint').hidden=unlimited||el.scope.value!=='server';
  };
  el.period.onchange=el.scope.onchange=update;update();
  if(trade){
    const box=$('#supplyInputs');
    action('#supplyAddInput',()=>{
      box.insertAdjacentHTML('beforeend',inputLine());
      $('input',box.lastElementChild).focus();
    });
    box.onclick=e=>e.target.closest('[data-drop]')?.closest('.rc-line').remove();
  }
  action('#offerCancel',()=>dialog.close());
  form.onsubmit=run(()=>{
    const value=k=>el.namedItem(k).value.trim().normalize();
    const offer={kind,name:value('name'),qty:+value('qty'),npc:value('npc'),region:value('region'),variant:value('variant'),
      period:value('period'),scope:value('scope'),limit:el.limit.disabled?null:+value('limit'),price:trade?null:+value('price'),
      inputs:[...form.querySelectorAll('.rc-line')].map(line=>({name:$('[name=input_name]',line).value.trim().normalize(),qty:+$('[name=input_qty]',line).value}))};
    if(row)offer.id=row.id;
    if(!offer.npc&&!offer.region)throw Error('NPC 또는 지역을 입력하세요.');
    if(trade&&!offer.inputs.length)throw Error('요구 재료를 한 가지 이상 입력하세요.');
    return write('save',{offer},kinds[kind]+' 항목을 저장했습니다.');
  });
  if(row)action('#offerRemove',()=>{
    const confirm=$('#offerConfirm');
    form.hidden=true;confirm.hidden=false;
    confirm.innerHTML=`<b>${esc(r.name)} 항목을 삭제할까요?</b><p>같은 항목을 다시 등록하면 이전 횟수 기록이 반영됩니다.</p>
      <div class="end">${button('cancelOfferRemoval','취소')}${button('confirmOfferRemoval','삭제','','stop')}</div>`;
    action('#cancelOfferRemoval',()=>{confirm.hidden=true;form.hidden=false;});
    action('#confirmOfferRemoval',()=>write('remove',{id:r.id},'항목을 삭제했습니다.'));
    $('#cancelOfferRemoval').focus();
  });
}


const templates={
  trade:[
    ['획득 아이템','획득량','요구 아이템','요구량','NPC','지역','제한 주기','최대 횟수','구분','제한 범위'],
    ['가상 철광석',2,'가상 원목',3,'예시 상인','예시 마을','일일',5,'예시','캐릭터'],
    ['가상 철광석',2,'가상 석탄',1,'예시 상인','예시 마을','일일',5,'예시','캐릭터'],
    ['가상 원목',5,'가상 밀',3,'예시 상인','예시 마을','주간',4,'예시','서버']
  ],
  shop:[
    ['아이템명','획득량','골드','NPC','지역','제한 주기','최대 횟수','구분','제한 범위'],
    ['가상 철광석',1,350,'예시 상인','예시 마을','무제한','','예시','캐릭터'],
    ['가상 원목',1,200,'예시 상인','예시 마을','일일',10,'예시','캐릭터']
  ],
};
export function bulk(kind,done){
  const rows=templates[kind],trade=kind==='trade',sample=rows.map(r=>r.join('\t')).join('\r\n');
  modal(kinds[kind]+' 일괄 등록',`<div id="supplyBulk">
    <p>엑셀이나 구글 시트에서 열 이름과 데이터를 함께 복사해 붙여 넣으세요. 탭이나 쉼표로 열을 구분합니다.</p>
    <div class="sp-pair"><b>예제 표</b>${button('supplyExample','예제 불러오기','sheet','plain')}</div>
    <div class="scroll"><table><thead><tr>${rows[0].map(c=>`<th>${c}</th>`).join('')}</tr></thead>
      <tbody>${rows.slice(1).map(r=>`<tr>${r.map(c=>`<td>${c}</td>`).join('')}</tr>`).join('')}</tbody></table></div>
    <div class="sp-pair"><label class="file">파일 선택<input id="supplyFile" type="file" accept=".csv,.tsv,.txt"></label>
      ${button('supplyCopy','예제 표 복사','copy','plain')}</div>
    <textarea id="supplySheet" rows="6" wrap="off" spellcheck="false" aria-label="일괄 등록 표" placeholder="TSV 또는 CSV 표를 붙여 넣으세요."></textarea>
    <p>제한 주기는 일일, 주간, 무제한 중 하나입니다. 무제한이면 최대 횟수를 비워 두세요.
      ${trade?'요구 재료마다 한 줄씩 입력하고 나머지 열은 반복하세요.':'한 개씩 팔면 획득량은 1, 골드는 개당 가격입니다.'}</p>
    <p class="warn">품목명·NPC·지역·구분이 같은 항목은 입력한 표의 내용으로 교체합니다.</p>
    <div id="supplyChanges" aria-live="polite"></div>
    <div class="end">${button('supplyPreview','미리보기')}
      <button type="button" class="primary" id="supplyApply" disabled>일괄 등록</button></div></div>`);
  const sheet=$('#supplySheet'),file=$('#supplyFile'),preview=$('#supplyPreview'),example=$('#supplyExample');
  const apply=$('#supplyApply'),changes=$('#supplyChanges'),write=writer(done),owner=state.id;
  let reviewed=null,busy=false;
  function clear(){
    reviewed=null;apply.disabled=true;changes.replaceChildren();$('#err').hidden=true;
    example.disabled=!!sheet.value.trim();
  }
  sheet.oninput=()=>{clear();file.value='';};
  example.onclick=()=>{sheet.value=sample;sheet.oninput();sheet.focus();};
  action('#supplyCopy',async()=>{
    await navigator.clipboard.writeText(sample);
    $('#supplyCopy').textContent='복사 완료';
  });
  file.onchange=run(async()=>{
    const selected=file.files[0];
    if(!selected)return;
    sheet.value='';clear();
    const text=await selected.text();
    if(file.isConnected&&file.files[0]===selected){sheet.value=text;clear();}
  });
  function show(offers){
    const updates=offers.filter(r=>r.id!=null).length;
    changes.innerHTML=`<b>추가 ${n(offers.length-updates)}건 · 갱신 ${n(updates)}건</b>
      <div class="rc-preview">${offers.map(r=>`<div>
        <span class="badge">${r.id!=null?'갱신':'추가'}</span>
        <b>${esc(r.name)} × ${n(r.qty)}</b> ${seller(r)} · ${period[r.period]}${r.limit?' '+n(r.limit)+'회 · '+scope[r.scope]:''}
        <div class="rc-inputs">${trade?r.inputs.map(m=>`<span>${esc(m.name)} × ${n(m.qty)}</span>`).join(''):n(r.price)+' 골드'}</div>
      </div>`).join('')}</div>`;
    apply.scrollIntoView({block:'nearest'});
  }
  async function send(save){
    if(busy)return;
    const text=sheet.value;
    if(!text.trim())throw Error('표를 붙여 넣거나 파일을 선택하세요.');
    if(save&&reviewed!==text)throw Error('미리보기에서 변경 내용을 먼저 확인하세요.');
    if(!save)clear();
    sheet.readOnly=file.disabled=example.disabled=preview.disabled=apply.disabled=busy=true;
    try{
      const body={kind,text,apply:save};
      if(save)return await write('import',body,'표를 일괄 등록했습니다.');
      const {offers}=await api('merchant/import',{...body,character_id:owner});
      if(!sheet.isConnected||sheet.value!==text)return;
      if(!offers.length){changes.textContent='변경된 항목이 없습니다.';return;}
      show(offers);reviewed=text;
    }finally{
      sheet.readOnly=file.disabled=preview.disabled=busy=false;
      example.disabled=!!sheet.value.trim();
      apply.disabled=reviewed!==sheet.value;
    }
  }
  preview.onclick=()=>run(()=>send(false))();
  apply.onclick=()=>run(()=>send(true))();
  sheet.focus();
}
