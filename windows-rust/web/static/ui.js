export const $=(selector,root=document)=>root.querySelector(selector);
export const esc=value=>String(value??'').replace(/[&<>"']/g, x=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[x]));
export const n=value=>value==null?'—':value.toLocaleString('ko-KR',{maximumFractionDigits:6});
export const when=value=>value?new Date(value).toLocaleString('ko-KR',{month:'numeric',day:'numeric',hour:'2-digit',minute:'2-digit',hour12:false}):'미조회';
const names={stock:'재고 관리'};
export const places={bag:'가방',personal:'개인보관함',shared:'공용보관함'};
export const keys=Object.keys(places);
export const source={cli:'공식 CLI',mcp:'MCP',manual:'직접 입력',csv:'표 가져오기'};
const paths={
  down:'M6 9l6 6 6-6',left:'M15 18l-6-6 6-6',right:'M9 18l6-6-6-6',close:'M6 6l12 12M6 18 18 6',
  search:'M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0M15 15l6 6',
  sync:'M3 11a9 9 0 0 1 15.7-5L21 9M21 3v6h-6M21 13a9 9 0 0 1-15.7 5L3 15M3 21v-6h6',
  download:'M12 3v12M7 10l5 5 5-5M3 15v4a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-4',
  upload:'M12 15V3M7 8l5-5 5 5M3 15v4a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-4',
  info:'M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0M12 11v5m0-9v.25',
  history:'M3 4v6h6M3 10a9 9 0 1 1 2 8M12 7v6l3 2',
  trend:'M4 18l6-7 4 4 7-9M15 6h6v6', plus:'M5 12h14M12 5v14',
  sheet:'M8 4H6a2 2 0 0 0-2 2v14a1 1 0 0 0 1 1h14a1 1 0 0 0 1-1V6a2 2 0 0 0-2-2h-2M8 3h8v4H8ZM8 12h8M8 16h6',
  copy:'M9 9h12v12H9z M5 15H3V3h12v2',
  sort:'M8 9l4-4 4 4M8 15l4 4 4-4',up:'M6 15l6-6 6 6',
  clock:'M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0M12 7v5l3 2',
  bag:'M4 8h16l1 13H3ZM8 10V7a4 4 0 1 1 8 0v3',
  user:'M16 7a4 4 0 1 1-8 0 4 4 0 1 1 8 0M4 21v-2a8 6 0 0 1 16 0v2',
  grid:'M4 4h6v6H4ZM14 4h6v6h-6ZM4 14h6v6H4ZM14 14h6v6h-6Z',
  check:'M4 12l5 5L20 6',box:'M3 7l9-5 9 5v10l-9 5-9-5ZM3 7l9 5 9-5M12 12v10M7 5l9 5',
  filter:'M3 6h6m4 0h8M3 18h11m4 0h3M9 4v4M17 16v4M3 12h2m5 0h11M7 10v4',
};
export const icon=(name,size=18)=>`<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${paths[name]}"/></svg>`;
export const button=(id,label,symbol='',cls='')=>`<button type="button" id="${id}" class="${cls}">${symbol?icon(symbol):''}${label}</button>`;
export function title(page,subtitle,actions,tag=''){
  return `<section class="titlebar"><div><h1>${names[page]}${tag}</h1><div class="subtitle">${subtitle}</div></div><div class="actions">${actions}</div></section>`;
}
export function field(label,name,value='',type='text',attrs=''){
  return `<label>${label}<input name="${name}" type="${type}" value="${esc(value)}" ${attrs}></label>`;
}
export function simpleTable(headers,rows,empty='등록된 항목이 없습니다.'){
  return `<div class="scroll"><table><thead><tr>${headers.map(h=>`<th>${h}</th>`).join('')}</tr></thead><tbody>${rows.map(row=>`<tr>${row.map(cell=>`<td>${cell}</td>`).join('')}</tr>`).join('')||`<tr><td class="empty" colspan="${headers.length}">${empty}</td></tr>`}</tbody></table></div>`;
}
export async function api(url,data){
  const res=await fetch('/api/'+url,data===undefined?{}:{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(data)})
    .catch(()=>{throw Error('로컬 서버에 연결할 수 없습니다. 에린 수첩이 실행 중인지 확인하세요.');});
  const result=await res.json().catch(()=>null);
  if(!res.ok)throw Error(result?.detail||result?.error||'요청을 처리할 수 없습니다. 로컬 서버를 확인하세요.');
  return result;
}
let timer;
export function toast(text){
  const el=$('#toast');
  el.textContent=text;
  el.hidden=false;
  clearTimeout(timer);
  timer=setTimeout(()=>el.hidden=true,3800);
}
export const dialog=$('#dialog');
export function modal(heading,html){
  dialog.innerHTML=`<header><h2 id="dialogTitle">${esc(heading)}</h2><button aria-label="닫기" class="plain" id="close">${icon('close',21)}</button></header><section>${html}<div id="err" role="alert" hidden></div></section>`;
  $('#close').onclick=()=>dialog.close();
  if(!dialog.open)dialog.showModal();
  dialog.scrollTop=0;
}
export function error(e){
  const msg=e instanceof SyntaxError?'JSON 형식이 올바르지 않습니다. 따옴표와 쉼표를 확인하세요.':e.message;
  if(dialog.open){$('#err').hidden=false;$('#err').textContent=msg;$('#err').scrollIntoView({block:'nearest'});}
  else toast(msg);
}
export function run(fn){
  return async e=>{
    e?.preventDefault();
    const btn=e?.submitter||e?.currentTarget;
    if(btn instanceof HTMLButtonElement)btn.disabled=true;
    if(dialog.open)$('#err').hidden=true;
    try{await fn(e);}catch(err){error(err);}
    finally{if(btn instanceof HTMLButtonElement)btn.disabled=false;}
  };
}
export const action=(selector,fn)=>$(selector).onclick=run(fn);
export function filePicker(csv){
  return `<label class="file">불러올 파일 선택<input id="file" type="file" accept="${csv?'.csv,.tsv,.txt':'.json,.txt'}"></label>`;
}
export function readFile(){
  $('#file').onchange=run(async e=>{
    const file=e.target.files[0]; if(!file)return;
    const box=$('#sheet');
    box.value=await file.text();
    box.dispatchEvent(new Event('input'));
  });
}
export const state={id:null,characters:[],stock:null};
