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
  action('#openBundle',bundleDialog);
  action('#masterHelp',masterHelp);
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
    waiting?'재고 응답 형식 확인 대기 중입니다. 묶음으로 명세와 조회 결과를 확인하세요.':
    connected?'선택한 조회 명령의 응답과 명세를 원본 JSON 파일 하나로 받습니다.':
    help||'연결 상태를 확인하고 있습니다.';
  $('#connection').dataset.tone=tone;
  if($('#connectionLabel').textContent!==label)$('#connectionLabel').textContent=label;
  if($('#sync')){
    $('#cliNote').dataset.tone=tone;
    if($('#cliHint').textContent!==hint)$('#cliHint').textContent=hint;
    $('#sync').disabled=locked;
    const caption=operation==='read'?'조회 중…':'재고 동기화';
    if($('#sync').textContent!==caption)$('#sync').innerHTML=icon('sync')+caption;
    $('#importStock').disabled=operation==='read';
    if($('#character'))$('#character').disabled=operation==='read';
  }
  $('#shutdown').disabled=!!operation;
  if(!dialog.open||!$('#cliPanel'))return;
  $('#cliSummary').dataset.tone=tone;
  $('#cliName').textContent=label;
  $('#cliMessage').textContent=cli.message||help||(connected?'공식 CLI 연결을 확인했습니다.':'공식 CLI의 응답을 기다리고 있습니다.');
  $('#checkAgain').disabled=locked;
  $('#checkAgain').innerHTML=icon('sync')+(operation==='check'?'확인 중…':'다시 확인');
  const ready=connected&&cli.capabilities_ready;
  $('#capHint').hidden=ready;
  $('#capHint').textContent=listing?'명령 목록 확인 중':cli.state==='checking'?'연결 후 명령 목록을 불러옵니다.':'게임과 커넥터를 켠 뒤 다시 확인하세요.';
  const overview=$('#cliOverview');
  if(overview){
    if(!ready)overview.replaceChildren();
    else if(!overview.firstChild)loadOverview(overview);
    if($('#bundleFields'))$('#bundleFields').disabled=locked;
    if($('#getBundle'))$('#getBundle').disabled=locked;
    return;
  }
  $('#cliChecked').textContent=cli.checked_at?new Date(cli.checked_at).toLocaleString('ko-KR'):'아직 확인되지 않음';
  $('#cliInventory').textContent=listing?'명령 목록 확인 중':waiting?'재고 응답 형식 확인 대기':connected?'조회 가능':'연결 후 확인';
  $('#capButtons').hidden=!ready;
  if(!ready&&!$('#capData').hidden){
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
    if(version===statusVersion&&!stopped){
      cli=result;
      if(force)$('#cliOverview')?.replaceChildren();
    }
  }catch(e){
    if(version===statusVersion&&!stopped)cli={state:'error',message:e.message};
  }finally{
    if(version===statusVersion){statusPending=false;paintStatus();}
  }
}

function masterHelp(){
  modal('마스터 데이터 1회 수집',`
    <span class="tag">명세 확인 대기</span>
    <p>v0.2.1에서는 공식 CLI가 제공하는 명령과 조회 응답을 파일로 확인할 수 있습니다. 마스터 데이터의 자동 등록은 지원 범위를 확인한 뒤 추가할 예정입니다.</p>
    <dl class="scope-list">
      <dt>${icon('bag')}재고 동기화</dt>
      <dd>가방·개인보관함·공용보관함의 재료와 골드처럼 수시로 바뀌는 정보를 대상으로 합니다. 현재는 응답 형식이 확인된 재고만 동기화합니다.</dd>
      <dt>${icon('sheet')}마스터 데이터 1회 수집</dt>
      <dd>가공 레시피, 물물교환 조건, 골드 상점의 가격과 구매 한도가 대상입니다. 실제 조회 가능 여부는 CLI 명세와 응답에서 확인해야 합니다.</dd>
    </dl>
    <div class="end">${button('masterBundle','CLI 묶음 받기','download','primary')}</div>`);
  action('#masterBundle',bundleDialog);
}

function connectionDetails(){showCli(false);}
function bundleDialog(){showCli(true);}

function showCli(bundle){
  modal(bundle?'CLI 묶음 받기':'공식 CLI 자동 연결',`<div id="cliPanel">
    <div class="cli-summary" id="cliSummary"><b id="cliName"></b>${button('checkAgain','다시 확인','sync')}</div>
    <p id="cliMessage"></p>
    <p id="capHint"></p>
    ${bundle?'<div id="cliOverview"></div><p id="bundleResult" role="status" hidden></p>':`
      <dl class="cli-details"><dt>마지막 확인</dt><dd id="cliChecked"></dd><dt>재고 동기화</dt><dd id="cliInventory"></dd></dl>
      <h3>조회 명령과 원본 응답</h3>
      <p>조회할 명령을 고르면 CLI 명세와 응답을 파일 하나로 받을 수 있습니다.</p>
      ${button('bundleDetails','CLI 묶음 받기','download','primary')}
      <div id="capButtons" hidden>
        <h3>원본 명세</h3>
        <p>명세에 계정이나 캐릭터 정보가 포함될 수 있습니다. 공유 전에 개인 정보를 확인하세요.</p>
        <div class="actions">${button('viewCap','명령 명세 보기','sheet')}${button('saveCap','명세 파일 받기','download')}</div>
      </div>
      <pre id="capData" tabindex="0" aria-label="지원 명령 원본" hidden></pre>`}
  </div>`);
  $('#checkAgain').onclick=()=>requestCli('check');
  if(!bundle){
    action('#bundleDetails',bundleDialog);
    action('#viewCap',()=>capabilities(false));
    action('#saveCap',()=>capabilities(true));
  }
  paintStatus();
}

function commandGroups(groups){
  const seen=new Set();
  return groups.map(group=>{
    const commands=group.commands.filter(command=>{
      if(!command.id||typeof command.id!=='string'||seen.has(command.id))return false;
      seen.add(command.id);
      return true;
    });
    if(!commands.length)return '';
    return `<div class="command-group"><dt>${esc(group.label)}</dt><dd><ul>
      ${commands.map(c=>`<li><label><input type="checkbox" name="command" value="${esc(c.id)}" checked><code>${esc(c.name)}</code></label></li>`).join('')}
    </ul></dd></div>`;
  }).join('');
}

async function loadOverview(root){
  root.innerHTML='<p role="status">조회 명령을 불러오는 중입니다.</p>';
  const loading=root.firstChild;
  try{
    const overview=await api('cli/overview');
    // A new dialog or an explicit check supersedes any pending request.
    if(!loading.isConnected||!dialog.open||!cli.capabilities_ready)return;
    if(!overview||typeof overview.revision!=='string'||!Array.isArray(overview.groups)){
      throw Error('조회 명령 목록의 형식을 확인할 수 없습니다.');
    }
    const groups=commandGroups(overview.groups);
    root.innerHTML=`
      <fieldset id="bundleFields">
        <legend>조회 전용 명령</legend>
        <div class="bundle-picker">
          <span id="selectionCount" aria-live="polite"></span>
          ${groups?`<div>${button('selectAll','전체 선택','','plain')}${button('selectNone','전체 해제','','plain')}</div>`:''}
        </div>
        ${groups?`<div class="command-list"><dl>${groups}</dl></div>`:
          '<p>실행 가능한 조회 명령이 없습니다. 명령 명세만 받을 수 있습니다.</p>'}
      </fieldset>
      <p class="bundle-meta">목록에서 선택한 명령만 실행합니다. 실행 대상에서 제외된 명령은 ${esc(overview.skipped_count)}개입니다.</p>
      <div class="bundle-warning">${icon('info',18)}<span>
        <b>원본에 개인 식별값, 토큰, 실제 수량이 포함될 수 있습니다.</b>
        공유 전 파일을 열어 민감한 정보를 삭제하세요. 이 앱은 묶음을 서버에 따로 저장하거나 외부로 전송하지 않습니다.
      </span></div>
      <div class="end">${button('getBundle','cli-bundle.json 받기','download','primary')}</div>`;
    const fields=$('#bundleFields',root);
    const boxes=[...fields.querySelectorAll('input[name=command]')];
    const selected=()=>boxes.filter(box=>box.checked).map(box=>box.value);
    const update=()=>{
      const count=selected().length;
      $('#selectionCount',root).textContent=count?`${boxes.length}개 중 ${count}개 선택`:'0개 선택 · 명세만 받기';
      $('#bundleResult').hidden=true;
    };
    if(boxes.length){
      for(const [id,on] of [['#selectAll',true],['#selectNone',false]]){
        action(id,()=>{boxes.forEach(box=>box.checked=on);update();});
      }
    }
    fields.onchange=update;
    update();
    const save=$('#getBundle',root);
    fields.disabled=save.disabled=!!(operation||cli.busy);
    save.onclick=e=>{
      if(e.detail>1)return;
      return downloadBundle(save,{revision:overview.revision,ids:selected()});
    };
  }catch(e){
    if(!loading.isConnected||!dialog.open)return;
    loading.className='bad';
    loading.textContent=e.message;
    root.insertAdjacentHTML('beforeend',button('retryOverview','조회 명령 다시 불러오기','sync'));
    action('#retryOverview',()=>loadOverview(root));
  }
}

function saveJSON(blob,filename){
  const link=document.createElement('a');
  link.href=URL.createObjectURL(blob);
  link.download=filename;
  link.click();
  setTimeout(()=>URL.revokeObjectURL(link.href),30000);
}

async function downloadBundle(save,selection){
  if(operation||cli.busy||!cli.capabilities_ready||cli.state!=='connected')return;
  operation='bundle';
  // Don't let a stale status poll discard a selection while its response is in flight.
  statusVersion++;
  statusPending=false;
  const message=$('#bundleResult');
  message.hidden=true;
  $('#err').hidden=true;
  save.innerHTML=icon('clock')+'묶음을 준비하는 중…';
  paintStatus();
  try{
    const res=await fetch('/api/cli/bundle',{
      method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(selection)
    }).catch(()=>{throw Error('로컬 서버에 연결할 수 없습니다.');});
    if(!res.ok)throw Error((await res.json().catch(()=>null))?.detail||'CLI 묶음을 받지 못했습니다. 다시 확인해 주세요.');
    // Inspect only aggregate counts. The downloaded bytes are the server's original JSON.
    const file=await res.blob();
    const data=await file.text().then(JSON.parse).catch(()=>null);
    if(!data||!Object.hasOwn(data,'capabilities')||!Array.isArray(data.results)||!Array.isArray(data.skipped)){
      throw Error('CLI 묶음의 JSON 응답 형식을 확인할 수 없습니다.');
    }
    const succeeded=data.results.filter(r=>r?.ok===true).length;
    const failed=data.results.length-succeeded;
    saveJSON(file,'cli-bundle.json');
    message.className=failed?'bundle-partial':'bundle-saved';
    message.textContent=`다운로드 시작 · 조회 성공 ${succeeded}건 · 실패 ${failed}건 · 제외 ${data.skipped.length}건`;
  }catch(e){
    message.className='bad';
    message.textContent=e.message;
  }finally{
    operation='';
    message.hidden=false;
    if(dialog.open&&save.isConnected)message.scrollIntoView({block:'nearest'});
    else toast(message.textContent);
    save.innerHTML=icon('download')+'cli-bundle.json 받기';
    paintStatus();
    if(!stopped)readStatus();
  }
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
    saveJSON(blob,'cli-capabilities.json');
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
