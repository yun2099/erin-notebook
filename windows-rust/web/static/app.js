import {$,action,api,button,dialog,error,esc,icon,modal,state,toast} from './ui.js';
import {renderStock,resetFilters,syncDialog} from './stock.js';

let latest=0,revision=0,stopped=false,polling=false;
const port=window.location.port||'80';
const fallback=port!=='8000';
$('#port').textContent=(fallback?'대체 포트 ':'포트 ')+port;
$('#port').classList.toggle('fallback',fallback);

function renderProfile(){
  if(!state.id){
    $('#profile').innerHTML='';
    return;
  }
  $('#profile').innerHTML=`<label class="profile"><span class="avatar">${icon('user',18)}</span>
    <select aria-label="캐릭터 선택" id="character">${state.characters.map(c=>
      `<option value="${c.id}" ${c.id===state.id?'selected':''}>${esc(c.character)} · ${esc(c.server)} (${esc(c.account)})</option>`).join('')}
      <option value="new">＋ 다른 캐릭터 가져오기</option></select>${icon('down',16)}</label>`;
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
  Object.assign(state,{id,stock,characters:session.characters});
  if(id)localStorage.character=id;
  latest=session.latest?.id||0;
  renderProfile();
  renderStock(refresh);
  $('#sync').onclick=()=>requestCli('read');
  action('#cliMore',connectionDetails);
  paintStatus();
}

// Wait for external syncs without interrupting a search or an open import.
const poll=setInterval(async()=>{
  if(stopped||operation||polling||document.hidden||dialog.open||document.activeElement?.id==='search')return;
  polling=true;
  try{
    const session=await api('session');
    if(stopped||operation||dialog.open||document.activeElement?.id==='search')return;
    const changed=session.latest?.id && session.latest.id!==latest;
    if(changed){
      await refresh();
      if(changed&&!stopped)toast('새 동기화 기록이 있습니다.');
    }
  }catch{/* Preserve the visible snapshot if the local server goes away. */}
  finally{polling=false;}
},6000);

const statuses={
  checking:['연결 확인 중','neutral',''],
  connected:['공식 CLI 연결됨','ok',''],
  game_off:['게임 미실행','warn','게임을 실행한 뒤 캐릭터로 접속하세요.'],
  connector_off:['AI 커넥터 꺼짐','warn','게임 환경 설정의 AI 제어에서 AI 커넥터를 켜세요.'],
  unavailable:['게임 또는 커넥터 꺼짐','warn','게임 접속과 커넥터 활성화 여부를 모두 확인하세요.'],
  not_found:['공식 CLI 없음','warn','이 PC에서 공식 CLI를 찾을 수 없습니다. 게임 설치와 커넥터 설정을 확인하세요.'],
  error:['연결 오류','error','연결 상태에서 오류 내용을 확인하고 다시 시도하세요.'],
};
let cli={state:'checking'},statusVersion=0,statusPending=false,operation='',readAfter=0;

function paintStatus(){
  if(stopped)return;
  const [label,tone,help]=statuses[cli.state]||statuses.error;
  const connected=cli.state==='connected',locked=!!(operation||cli.busy);
  const listing=connected&&!cli.capabilities_ready;
  const waiting=connected&&!listing&&!cli.inventory_ready;
  const hint=listing?(cli.message||'명령 목록 확인 중'):
    waiting?'공식 CLI에 연결했습니다. 재고 응답 형식이 확인될 때까지 자동 조회는 대기 중입니다.':help;
  $('#connection').dataset.tone=tone;
  if($('#connectionLabel').textContent!==label)$('#connectionLabel').textContent=label;
  if($('#sync')){
    $('#cliNote').hidden=!hint;
    $('#cliNote').dataset.tone=tone;
    if($('#cliHint').textContent!==hint)$('#cliHint').textContent=hint;
    $('#sync').disabled=locked;
    const caption=operation==='read'?'조회 중…':locked?'확인 중…':'가방·보관함 조회';
    if($('#sync').textContent!==caption)$('#sync').innerHTML=icon('sync')+caption;
    $('#importStock').disabled=operation==='read';
    if($('#character'))$('#character').disabled=operation==='read';
  }
  $('#shutdown').disabled=!!operation;
  if(!dialog.open||!$('#cliPanel'))return;
  $('#cliSummary').dataset.tone=tone;
  $('#cliName').textContent=label;
  $('#cliMessage').textContent=cli.message||help||(connected?'공식 CLI 연결을 확인했습니다.':'공식 CLI의 응답을 기다리고 있습니다.');
  $('#cliChecked').textContent=cli.checked_at?new Date(cli.checked_at).toLocaleString('ko-KR'):'아직 확인되지 않음';
  $('#cliInventory').textContent=listing?'명령 목록 확인 중':waiting?'재고 응답 형식 확인 대기':connected?'조회 가능':'연결 후 확인';
  $('#checkAgain').disabled=locked;
  $('#checkAgain').innerHTML=icon('sync')+(locked?'확인 중…':'다시 확인');
  $('#capHint').hidden=!!cli.capabilities_ready;
  $('#capHint').textContent=listing?'명령 목록 확인 중':'아직 저장된 명세가 없습니다. 게임과 커넥터를 켠 뒤 다시 확인하세요.';
  $('#capButtons').hidden=!cli.capabilities_ready;
  if(!cli.capabilities_ready&&!$('#capData').hidden){
    $('#capData').hidden=true;
    $('#capData').textContent='';
    $('#viewCap').innerHTML=icon('sheet')+'명령 명세 보기';
  }
}

// Polls only read the server's cached status. Explicit checks supersede older GETs.
async function readStatus(force=false){
  const version=++statusVersion;
  statusPending=true;
  try{
    const result=force?await api('cli/check',{}):await api('cli/status');
    if(version===statusVersion&&!stopped)cli=result;
  }catch(e){
    if(version===statusVersion&&!stopped)cli={state:'error',message:e.message};
  }finally{
    if(version===statusVersion){statusPending=false;paintStatus();}
  }
}

function connectionDetails(){
  modal('공식 CLI 자동 연결',`<div id="cliPanel">
    <div class="cli-summary" id="cliSummary"><b id="cliName"></b>${button('checkAgain','다시 확인','sync')}</div>
    <p id="cliMessage"></p>
    <dl class="cli-details"><dt>마지막 확인</dt><dd id="cliChecked"></dd><dt>가방·보관함 조회</dt><dd id="cliInventory"></dd></dl>
    <h3>지원 명령 명세</h3>
    <p id="capHint"></p>
    <div id="capButtons" hidden>
      <p>마지막으로 받은 원본 JSON에는 게임 계정이나 캐릭터 정보가 포함될 수 있습니다. 공유 전에 개인 정보를 확인하세요.</p>
      <div class="actions">${button('viewCap','명령 명세 보기','sheet')}${button('saveCap','JSON 파일 받기','download')}</div>
    </div>
    <pre id="capData" tabindex="0" aria-label="지원 명령 원본" hidden></pre>
  </div>`);
  $('#checkAgain').onclick=()=>requestCli('check');
  action('#viewCap',()=>capabilities(false));
  action('#saveCap',()=>capabilities(true));
  paintStatus();
}

async function capabilities(download){
  const box=$('#capData');
  if(!download&&!box.hidden){
    box.hidden=true;
    $('#viewCap').innerHTML=icon('sheet')+'명령 명세 보기';
    return;
  }
  const res=await fetch('/api/cli/capabilities',{cache:'no-store'});
  if(!box.isConnected||!dialog.open)return;
  if(!res.ok)throw Error((await res.json().catch(()=>null))?.detail||'지원 명령 명세를 읽지 못했습니다.');
  const blob=await res.blob();
  if(!box.isConnected||!dialog.open||!cli.capabilities_ready)return;
  if(download){
    const link=document.createElement('a');
    link.href=URL.createObjectURL(blob);
    link.download='cli-capabilities.json';
    link.click();
    setTimeout(()=>URL.revokeObjectURL(link.href),30000);
  }else{
    box.textContent=await blob.text();
    if(!box.isConnected||!dialog.open||!cli.capabilities_ready)return;
    box.hidden=false;
    $('#viewCap').innerHTML=icon('sheet')+'명령 명세 닫기';
    box.focus();
  }
}

async function requestCli(kind){
  if(stopped||operation||cli.busy||(kind==='read'&&Date.now()<readAfter))return;
  operation=kind;
  if(dialog.open)$('#err').hidden=true;
  paintStatus();
  try{
    if(kind==='check'||cli.state!=='connected'||!cli.capabilities_ready||!cli.inventory_ready)await readStatus(true);
    if(kind==='check'||stopped)return;
    if(cli.state!=='connected'||!cli.capabilities_ready||!cli.inventory_ready||cli.busy){
      if(!dialog.open)connectionDetails();
      return;
    }
    readAfter=Date.now()+500;
    const result=await api('sync/cli',{});
    resetFilters();
    await refresh(result.character_id);
    toast(result.status==='ok'?'재고를 조회하고 저장했습니다.':result.status==='partial'?'일부 위치의 조회가 실패했습니다.':'조회에 실패해 기존 재고를 유지했습니다.');
  }catch(e){
    if(!dialog.open)connectionDetails();
    error(e);
  }finally{
    operation='';
    paintStatus();
    if(kind==='read'&&!stopped)readStatus();
  }
}

const statusPoll=setInterval(()=>{
  if(!stopped&&!operation&&!statusPending&&!document.hidden)readStatus();
},4000);
readStatus();
action('#connection',connectionDetails);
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
    clearInterval(statusPoll);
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
