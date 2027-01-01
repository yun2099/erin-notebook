import {$,api,esc,icon,modal,n,state,when} from './ui.js';
import {itemArt} from './items.js';
import {duration} from './life.js';
import {marketPanel} from './market.js';
import {available,periodInfo,seller} from './merchant.js';

const materials=list=>list.map(r=>`${esc(r.name)} × ${n(r.qty??r.missing)}`).join(' · ');
const modes={serial:'순차',facility:'시설별 병렬',slots:'사용자 지정 슬롯'};
function direct(plan){
  const goal=plan.steps.find(s=>s.name===plan.target);
  if(!goal)return '<p>추가로 가공할 수량이 없습니다.</p>';
  return `<div class="sp-method">
    <b>${modes[plan.mode]} · ${duration(plan.elapsed_sec)}</b>
    <span>${esc(goal.facility)}에서 ${n(goal.batches)}회 · 총 ${n(goal.produced)}개 생산</span>
    <small>투입 재료 · ${materials(goal.inputs)||'입력 필요'}</small>
    ${plan.raw.length?`<span>부족 원재료 · ${materials(plan.raw)}</span>`:plan.blocked.length?'':'<span>원재료 보유량 충분</span>'}
    ${plan.warnings.map(w=>`<small class="sp-caution">${esc(w)}</small>`).join('')}
  </div>`;
}
function merchantQuotes(rows,kind){
  if(!rows.length)return `<p>등록된 ${kind==='trade'?'교환처':'판매처'}가 없습니다.</p>`;
  return rows.map(r=>`<div class="sp-method">
    <div><b>${seller(r)}</b> ${available(r)}</div>
    <span>${n(r.batches)}회 필요 · ${periodInfo(r)}</span>
    ${kind==='shop'?`<b>총 ${n(r.cost)} 골드</b>
      <small>${n(r.qty)}개당 ${n(r.price)} 골드</small>`:
    `<small>1회 획득 ${n(r.qty)}개</small>${r.materials.map(m=>`<span>${esc(m.name)} × ${n(m.needed)}
      <small>${!state.id?'보유량 미확인':`보유 ${n(m.owned)}`+(m.missing&&r.affordable!==null?` · ${n(m.missing)}개 부족`:'')}</small></span>`).join('')}`}
    </div>`).join('');
}
function heading(title,symbol){return `<h3>${icon(symbol,18)}${title}</h3>`;}

export function compare(name,qty,settings={},changed){
  const character_id=state.id;
  modal('조달 방법 비교',`<div id="supplyCompare">
    <div class="sp-target"><span class="tile">${itemArt(name)}</span><div><small>추가로 필요한 수량</small><b>${esc(name)} × ${n(qty)}</b></div></div>
    <div class="sp-compare">
      <div>${heading('직접 가공·제작','clock')}<div id="spCraft">계산 중…</div></div>
      <div>${heading('물물교환','sync')}<div id="spTrade">확인 중…</div></div>
      <div>${heading('골드 상점','bag')}<div id="spShop">확인 중…</div></div>
      <div id="spMarket"><div class="sp-pair">${heading('거래소','trend')}
        <button type="button" id="compareMarket" data-refresh>시세 조회</button></div>
        <small role="status"></small><div data-quotes></div></div>
    </div>
    <p id="spOwnership"></p>
    <p>한 품목씩 현재 재고를 기준으로 비교합니다. 다른 품목의 조달에 쓸 재료는 따로 빼지 않습니다. 가공 시간은 원재료가 준비된 시점부터 계산합니다.</p>
  </div>`);
  const panel=$('#supplyCompare');
  const craft=$('#spCraft',panel),trade=$('#spTrade',panel),shop=$('#spShop',panel),ownership=$('#spOwnership',panel);
  const {mode,choices,levels,slots,facility_slots,shared_slots}=settings;
  api('plan',{name,qty,character_id,mode,choices,levels,slots,facility_slots,shared_slots})
    .then(data=>{craft.innerHTML=direct(data);})
    .catch(e=>{craft.textContent=e.message;});
  api('merchant/read',{character_id,needs:[{name,qty}]})
    .then(data=>{
      const offers=data.offers.filter(r=>r.name===name);
      trade.innerHTML=merchantQuotes(offers.filter(r=>r.kind==='trade'),'trade');
      shop.innerHTML=merchantQuotes(offers.filter(r=>r.kind==='shop'),'shop');
      ownership.textContent=character_id?
        (data.gold==null?'보유 골드 미조회':`보유 ${n(data.gold)} 골드 · ${when(data.gold_at)} 조회`)+(data.stock_partial?' · 일부 재고만 확인되었습니다.':''):
        '캐릭터를 선택하면 보유 재료와 골드를 대조할 수 있습니다.';
    })
    .catch(e=>{trade.textContent=shop.textContent=e.message;});
  marketPanel($('#spMarket',panel),name,qty,changed);
}
