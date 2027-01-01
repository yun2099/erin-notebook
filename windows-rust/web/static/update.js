import {$,api,toast,icon} from './ui.js';

export function setupUpdates({idle,lock,restarting}){
  const check=$('#checkUpdate'),line=$('#updateLine'),message=$('#updateMessage');
  const install=$('#installUpdate'),manual=$('#manualUpdate');
  const title='업데이트 확인';
  let version=null;
  check.innerHTML=icon('download',15)+'<span>'+title+'</span>';
  check.setAttribute('aria-label',title);
  async function inspect(force=false){
    check.disabled=true;
    install.disabled=true;
    try{
      const info=force?await api('update/check',{}):await api('update');
      $('#appVersion').textContent='v'+info.current;
      check.hidden=!info.supported;
      check.title=title+' · 현재 v'+info.current;
      if(!info.supported||!info.checked)return;
      version=info.available?info.version:null;
      line.hidden=!version;
      manual.hidden=true;
      if(version) message.textContent='새 버전 '+version+' 있음';
      else if(force)toast('현재 최신 버전입니다. v'+info.current);
    }catch{/* Updates are optional. Keep the local app usable offline. */}
    finally{check.disabled=install.disabled=false;}
  }
  check.onclick=()=>inspect(true);
  install.onclick=async()=>{
    if(!version||install.disabled)return;
    if(!idle()){toast('진행 중인 작업이 끝나면 다시 시도하세요.');return;}
    install.disabled=check.disabled=true;
    manual.hidden=true;
    lock(true);
    $('#app').inert=true;
    $('.topbar').inert=true;
    message.textContent=version+' 다운로드 및 무결성 확인 중 · 창을 닫지 마세요.';
    install.textContent='업데이트 중…';
    try{
      await api('update/install',{version});
      restarting();
    }catch(e){
      lock(false);
      $('.topbar').inert=$('#app').inert=false;
      message.textContent=e.message;
      manual.hidden=false;
      install.disabled=check.disabled=false;
      install.textContent='다시 시도';
    }
  };
  inspect();
}
