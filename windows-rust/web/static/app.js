import {$,action,api,button,dialog,error,esc,icon,modal,state,toast} from './ui.js';
import {renderStock,resetFilters,syncDialog} from './stock.js';

let latest=0,revision=0,stopped=false,polling=false;
const port=window.location.port||'80';
const fallback=port!=='8000';
$('#port').textContent=(fallback?'대체 포트 ':'포트 ')+port;
$('#port').classList.toggle('fallback',fallback);

function renderProfile(){
  if(!state.id){
    $('#profile').innerHTML=`<button class="plain profile" id="connect"><span class="avatar">${icon('user',18)}</span>캐릭터 연결 ${icon('plus',16)}</button>`;
    action('#connect',()=>syncDialog(refresh));return;
  }
  $('#profile').innerHTML=`<label class="profile"><span class="avatar">${icon('user',18)}</span>
    <select aria-label="캐릭터 선택" id="character">${state.characters.map(c=>
      `<option value="${c.id}" ${c.id===state.id?'selected':''}>${esc(c.character)} · ${esc(c.server)} (${esc(c.account)})</option>`).join('')}
      <option value="new">＋ 다른 캐릭터 불러오기</option></select>${icon('down',16)}</label>`;
  $('#character').onchange=e=>{
    if(e.target.value==='new'){
      e.target.value=state.id;
      syncDialog(refresh,'json',true);
      return;
    }
    refresh(Number(e.target.value)).catch(err=>{renderProfile();error(err);});
  };
}

async function refresh(selected=state.id){
  if(stopped)return;
  const sequence=++revision;
  const session=await api('session');
  if(sequence!==revision)return;
  const id=session.characters.find(c=>c.id===(selected||Number(localStorage.character)))?.id||
    session.latest?.character_id||session.characters[0]?.id||null;
  const stock=id?await api('inventory?character_id='+id):null;
  if(sequence!==revision)return;
  if(state.id!==id)resetFilters();
  Object.assign(state,{id,stock,characters:session.characters,direct:session.direct,connected:session.connected});
  if(id)localStorage.character=id;
  latest=session.latest?.id||0;
  renderProfile();
  renderStock(refresh);
}

// Wait for external syncs without interrupting a search or an open import.
const poll=setInterval(async()=>{
  if(stopped||polling||document.hidden||dialog.open||document.activeElement?.id==='search')return;
  polling=true;
  try{
    const session=await api('session');
    if(stopped||dialog.open||document.activeElement?.id==='search')return;
    const changed=session.latest?.id && session.latest.id!==latest;
    if(changed||session.direct!==state.direct||session.connected!==state.connected){
      await refresh();
      if(changed&&!stopped)toast('새 동기화 기록이 있습니다.');
    }
  }catch{/* Preserve the visible snapshot if the local server goes away. */}
  finally{polling=false;}
},6000);

action('#connection',()=>syncDialog(refresh,'mcp'));
action('#shutdown',()=>{
  modal('에린 수첩을 종료할까요?',`
    <p>이 기기의 로컬 서버를 종료합니다. 저장한 재고와 동기화 기록은 다음 실행 때 다시 볼 수 있습니다.</p>
    <div class="end">${button('cancel','취소')}${button('stop','종료','','stop')}</div>`);
  action('#cancel',()=>dialog.close());
  action('#stop',async()=>{
    await api('shutdown',{});
    stopped=true;
    revision++;
    clearInterval(poll);
    dialog.close();
    $('.site-head').hidden=true;
    $('footer').hidden=true;
    $('#toast').hidden=true;
    $('#app').innerHTML=`<section class="panel stopped">
      ${icon('check',56)}
      <h1>에린 수첩을 종료했습니다</h1>
      <p>이 탭을 닫아도 됩니다. 다시 이용하려면 <b>erin-notebook.exe</b>를 실행하세요.</p>
    </section>`;
    document.title='에린 수첩 · 종료됨';
  });
});
refresh().catch(e=>{$('#app').textContent='로컬 앱을 불러오지 못했습니다. '+e.message;});
