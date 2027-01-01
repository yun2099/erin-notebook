import {$,api,button,dialog,esc,icon,modal,n,when} from './ui.js';
import {itemArt} from './items.js';

export function duration(seconds){
  if(seconds==null)return '미정';
  const parts=[];
  for(const [unit,suffix] of [[86400,'일'],[3600,'시간'],[60,'분'],[1,'초']]){
    const amount=Math.floor(seconds/unit);
    if(amount>0)parts.push(n(amount)+suffix);
    seconds%=unit;
  }
  return parts.join(' ')||'0초';
}

export async function fillRealm(form){
  const input=form.elements.server;
  let changed=false;
  input.addEventListener('input',()=>{changed=true;},{once:true});
  input.placeholder='서버 확인 중…';
  try{
    const {server}=await api('cli/realm',{});
    if(!changed&&form.isConnected&&!input.value&&dialog.open)input.value=server;
  }catch{
    // Manual entry remains available even if the extra read is unsupported.
  }finally{input.placeholder='서버명';}
}

export function checkBag(cli,locked){
  const root=$('#bagWeight');
  if(!root)return;
  if(cli.state!=='connected'||!cli.weight_ready){
    root.hidden=true;
    delete root.dataset.active;
    return;
  }
  if(locked||root.dataset.active)return;
  root.dataset.active='yes';
  root.hidden=false;
  root.innerHTML=`<b>접속 캐릭터의 가방 무게</b><span id="weightValue"></span>
    <progress id="loadBar" aria-label="가방 무게" hidden></progress>
    <button type="button" class="plain" id="reloadWeight" aria-label="가방 무게 새로고침">${icon('sync',15)}</button>`;
  const load=$('#reloadWeight'),value=$('#weightValue'),bar=$('#loadBar');
  async function update(){
    load.disabled=true;
    value.textContent='조회 중…';
    bar.hidden=true;
    try{
      const result=await api('cli/weight',{});
      value.textContent=`${n(result.current)} / ${n(result.max)}`;
      bar.max=result.max;
      bar.value=result.current;
      bar.hidden=false;
      bar.classList.toggle('full',result.current>=result.max);
      root.title='게임에서 현재 접속한 캐릭터 기준 · '+when(new Date());
    }catch(e){value.textContent='조회 실패';root.title=e.message;}
    finally{load.disabled=false;}
  }
  load.onclick=update;
  update();
}

export function showWorks(){
  modal('가공 작업 현황',`<div class="work-head"><span id="workCount" role="status"></span>${button('refreshWorks','다시 조회','sync')}</div>
    <div id="workList"></div><p class="work-note">게임에 접속한 캐릭터의 작업입니다. 남은 시간은 조회 시점 기준이며 완료된 작업은 게임에서 직접 수령하세요.</p>`);
  const list=$('#workList'),count=$('#workCount'),refresh=$('#refreshWorks');
  async function load(){
    refresh.disabled=true;
    count.textContent='공식 CLI에서 조회 중…';
    list.replaceChildren();
    try{
      const {works,completed_count}=await api('cli/works',{});
      const at=new Date();
      count.textContent=`전체 ${n(works.length)}건 · 완료 ${n(completed_count)}건 · ${when(at)}`;
      const groups=new Map();
      for(const work of works){
        if(!groups.has(work.facility))groups.set(work.facility,[]);
        groups.get(work.facility).push(work);
      }
      list.innerHTML=[...groups].map(([name,group])=>`<section class="work-group"><h3>${esc(name)}</h3>
        ${group.map(w=>`<div class="work-row"><span class="tile">${itemArt(w.name)}</span><b>${esc(w.name)}</b>
          <span class="work-state ${w.completed?'ready':''}">${w.completed?'완료':w.state==='NotStarted'?'대기':'진행 중'}</span>
          <strong>${w.completed?'수령 가능':duration(w.remaining_sec)}</strong></div>`).join('')}</section>`).join('')||
        '<p class="work-empty">현재 가공 작업이 없습니다.</p>';
    }catch(e){count.textContent='조회하지 못했습니다.';list.textContent=e.message;}
    finally{refresh.disabled=false;}
  }
  refresh.onclick=load;
  load();
}
