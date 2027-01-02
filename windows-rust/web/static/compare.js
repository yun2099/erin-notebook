import {$,esc,icon,modal,n} from './ui.js';
import {itemArt} from './items.js';
import {marketPanel} from './market.js';

// Only a craft step has a full ingredient list. Reuse its calculated inputs
// so the planner never subtracts the same stock again from the shortage.
function direct(step){
  if(!step.id)return '';
  const inputs=step.inputs.map(m=>`${esc(m.name)} × ${n(m.qty)}`).join(' · ');
  return `<div class="mk-craft">
    <h3>${icon('sheet',17)}직접 제작</h3>
    <b>${n(step.batches)}회 · ${n(step.produced)}개 제작</b>
    <p>총 투입 재료　${inputs||'표시된 재료 없음'}</p>
  </div>`;
}

export function compare(item,changed){
  modal('거래소 시세',`<div id="marketCompare">
    <div class="mk-target">
      <span class="tile">${itemArt(item.name)}</span>
      <div><small>추가로 필요한 수량</small><b>${esc(item.name)} × ${n(item.missing)}</b></div>
      <button type="button" id="compareMarket" data-refresh>${icon('trend',16)}시세 조회</button>
    </div>
    <small role="status"></small>
    <div data-quotes></div>
    ${direct(item)}
  </div>`);
  marketPanel($('#marketCompare'),item.name,item.missing,changed);
}
