const fs = require('node:fs');
const path = require('node:path');

const output = __dirname;
const variants = [
  { id: 'numeral', name: '大字数值', lead: '百分比，一眼读清', note: '方点代表鼠标，圆点代表耳机', fit: '适合：最在意数字清晰度', letter: 'A' },
  { id: 'segments', name: '分段电池', lead: '熟悉的电池，清楚的层级', note: '横向代表鼠标，竖向代表耳机', fit: '适合：快速判断剩余电量', letter: 'B' },
  { id: 'device', name: '设备内填充', lead: '电量融入机身与耳罩，由下向上填充', note: '鼠标填充机身；耳机双侧耳罩同步显示同一电量', fit: '设备轮廓与电量合为一体', letter: 'C' },
];
// Inline SVGs share the document ID namespace, so every fill clip must be unique.
let nextIconId = 0;

function palette(theme, percent) {
  const dark = theme === 'dark';
  let accent = dark ? '#98a5b8' : '#748196';
  if (percent !== null) {
    if (percent >= 50) accent = dark ? '#74dfa8' : '#198456';
    else if (percent >= 20) accent = dark ? '#f1c77b' : '#a2690e';
    else accent = dark ? '#ff9297' : '#c44853';
  }
  return { accent, ink: dark ? '#edf2fa' : '#293548', track: dark ? '#535c6a' : '#c1c9d3' };
}

function svg(variant, device, percent, theme = 'dark', size = 16) {
  const { accent, ink, track } = palette(theme, percent);
  const level = percent === null ? 0 : Math.max(0, Math.min(100, percent)) / 100;
  const known = percent !== null;
  const title = `${device === 'mouse' ? 'G703' : 'K02BS'} ${known ? `${percent}%` : '未知'}`;
  let shapes = '';

  function statusBar() {
    const marker = device === 'mouse'
      ? `<rect x=".7" y="12.8" width="2.2" height="2.2" rx=".35" fill="${accent}"/>`
      : `<circle cx="1.8" cy="13.9" r="1.15" fill="${accent}"/>`;
    const fill = known
      ? `<rect x="4" y="13.2" width="${(11 * level).toFixed(3)}" height="1.5" rx=".65" fill="${accent}"/>`
      : `<rect x="8" y="13.2" width="3" height="1.5" rx=".65" fill="${accent}"/>`;
    return marker + `<rect x="4" y="13.2" width="11" height="1.5" rx=".65" fill="${track}" opacity=".65"/>` + fill;
  }

  if (variant === 'numeral') {
    const fontSize = percent === 100 ? 10.5 : 13;
    shapes = `<text x="7.6" y="10.9" text-anchor="middle" font-family="'Segoe UI',Arial,sans-serif" font-size="${known ? fontSize : 15}" font-weight="700" letter-spacing="-.5" fill="${ink}">${known ? percent : '–'}</text>${statusBar()}`;
  }

  if (variant === 'segments') {
    const horizontal = device === 'mouse';
    const body = horizontal
      ? `<rect x=".65" y="3.3" width="12.8" height="9.4" rx="1.8"/><path d="M15 6.1v3.8"/>`
      : `<rect x="3.3" y="2.65" width="9.4" height="12.7" rx="1.8"/><path d="M6.15 .9h3.7"/>`;
    shapes = `<g fill="none" stroke="${ink}" stroke-width="1.15" stroke-linecap="round">${body}</g>`;
    if (known) {
      // A partial segment remains partial, so 57% is not pictured as 75%.
      for (let i = 0; i < 4; i++) {
        const amount = Math.max(0, Math.min(1, level * 4 - i));
        const x = horizontal ? 2.2 + i * 2.6 : 5.15;
        const y = horizontal ? 5.15 : 11.8 - i * 2.6;
        const width = horizontal ? 1.4 : 5.7;
        const height = horizontal ? 5.7 : 1.4;
        shapes += `<rect x="${x}" y="${y}" width="${width}" height="${height}" rx=".35" fill="${track}" opacity=".55"/>`;
        if (amount > 0) {
          shapes += horizontal
            ? `<rect x="${x}" y="${y}" width="${(width * amount).toFixed(3)}" height="${height}" rx=".28" fill="${accent}"/>`
            : `<rect x="${x}" y="${(y + height * (1 - amount)).toFixed(3)}" width="${width}" height="${(height * amount).toFixed(3)}" rx=".28" fill="${accent}"/>`;
        }
      }
    } else {
      shapes += horizontal
        ? `<path d="M5.3 8h3.5" stroke="${accent}" stroke-width="1.4" stroke-linecap="round"/>`
        : `<path d="M6.25 9h3.5" stroke="${accent}" stroke-width="1.4" stroke-linecap="round"/>`;
    }
  }

  if (variant === 'device') {
    const clipId = `device-fill-${nextIconId++}`;
    const outline = known && percent < 20 ? accent : ink;
    if (device === 'mouse') {
      const inner = '<rect x="4.35" y="1.4" width="7.3" height="13.2" rx="3.65"/>';
      shapes = `<defs><clipPath id="${clipId}" clipPathUnits="userSpaceOnUse">${inner}</clipPath></defs><g clip-path="url(#${clipId})"><rect x="4.35" y="1.4" width="7.3" height="13.2" fill="${track}" opacity=".25"/>`;
      if (known && level > 0) {
        const fillHeight = 13.2 * level;
        shapes += `<rect x="4.35" y="${(14.6 - fillHeight).toFixed(3)}" width="7.3" height="${fillHeight.toFixed(3)}" fill="${accent}"/>`;
      }
      if (!known) shapes += `<path d="M6.5 9.5h3" stroke="${accent}" stroke-width="1.1" stroke-linecap="round"/>`;
      shapes += `</g><rect x="3.6" y=".65" width="8.8" height="14.7" rx="4.4" fill="none" stroke="${outline}" stroke-width="1.2"/><path d="M8 1.5v2.1" stroke="${ink}" stroke-width="1.05"/><rect x="7.35" y="3.3" width="1.3" height="2.5" rx=".65" fill="${ink}"/>`;
    } else {
      const inner = '<rect x="2.25" y="8.05" width="2.3" height="6" rx=".7"/><rect x="11.45" y="8.05" width="2.3" height="6" rx=".7"/>';
      shapes = `<defs><clipPath id="${clipId}" clipPathUnits="userSpaceOnUse">${inner}</clipPath></defs><g clip-path="url(#${clipId})"><rect x="1" y="8.05" width="14" height="6" fill="${track}" opacity=".25"/>`;
      if (known && level > 0) {
        const fillHeight = 6 * level;
        shapes += `<rect x="1" y="${(14.05 - fillHeight).toFixed(3)}" width="14" height="${fillHeight.toFixed(3)}" fill="${accent}"/>`;
      }
      if (!known) shapes += `<path d="M2.75 11.05h1.3m7.9 0h1.3" stroke="${accent}" stroke-width=".9" stroke-linecap="round"/>`;
      shapes += `</g><path d="M3.4 8.2V6.6a4.6 4.6 0 0 1 9.2 0v1.6" fill="none" stroke="${outline}" stroke-width="1.3" stroke-linecap="round"/><rect x="1.5" y="7.3" width="3.8" height="7.5" rx="1.4" fill="none" stroke="${outline}" stroke-width="1.1"/><rect x="10.7" y="7.3" width="3.8" height="7.5" rx="1.4" fill="none" stroke="${outline}" stroke-width="1.1"/>`;
    }
  }

  return `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" viewBox="0 0 16 16" role="img" aria-label="${title}"><title>${title}</title>${shapes}</svg>`;
}

function pair(variant, theme, size) {
  return `<div class="device-pair"><div>${svg(variant, 'mouse', 57, theme, size)}<span>G703 · 57%</span></div><div>${svg(variant, 'headset', null, theme, size)}<span>K02BS · 未知</span></div></div>`;
}

function card(variant) {
  const states = [57, 35, 12, 100, null];
  const headsetStates = variant.id === 'device'
    ? `<div class="section-label">电量状态 · K02BS（演示）</div><section class="states dark">${states.map(value => `<div>${svg(variant.id, 'headset', value, 'dark', 32)}<span>${value === null ? '未知' : `${value}%`}</span></div>`).join('')}</section>`
    : '';
  return `<article class="card">
    <header><span class="letter">${variant.letter}</span><h2>${variant.name}</h2></header>
    <p class="lead">${variant.lead}</p>
    <section class="surface dark"><div class="surface-label">深色任务栏 · 4× 放大</div>${pair(variant.id, 'dark', 64)}</section>
    <section class="surface light"><div class="surface-label">浅色任务栏 · 3× 放大</div>${pair(variant.id, 'light', 48)}</section>
    <div class="section-label">电量状态 · G703</div>
    <section class="states dark">${states.map(value => `<div>${svg(variant.id, 'mouse', value, 'dark', 32)}<span>${value === null ? '未知' : `${value}%`}</span></div>`).join('')}</section>
    ${headsetStates}
    <div class="section-label">实际尺寸 · 鼠标 / 耳机</div>
    <section class="actual dark">${[16,24,32].map(size => `<div><div class="actual-pair">${svg(variant.id, 'mouse', 57, 'dark', size)}${svg(variant.id, 'headset', null, 'dark', size)}</div><span>${size} px</span></div>`).join('')}</section>
    <p class="note">${variant.note}</p><footer>${variant.fit}</footer>
  </article>`;
}

const css = `
  *{box-sizing:border-box}html,body{margin:0}body{font-family:'Segoe UI','Microsoft YaHei UI',sans-serif;color:#202a3b;background:#f3f5f8;-webkit-font-smoothing:antialiased}
  main{width:1440px;padding:38px 40px 26px}.page-top{display:flex;align-items:center;justify-content:space-between}.kicker{font-size:12px;letter-spacing:2px;color:#748195;font-weight:650}.tag{font-size:12px;border:1px solid #d7dde6;border-radius:20px;padding:7px 12px;color:#526174}h1{font-size:32px;letter-spacing:-.7px;margin:12px 0 8px;font-weight:700}.intro{margin:0;color:#707d90;font-size:14px}.grid{display:grid;grid-template-columns:repeat(3,1fr);gap:22px;margin-top:26px}
  .card{background:#fff;border:1px solid #dfe5ed;border-radius:18px;padding:22px;overflow:hidden}.card header{display:flex;align-items:center;gap:10px}.letter{width:29px;height:29px;display:grid;place-items:center;border-radius:8px;background:#edf1f6;color:#526278;font-size:14px;font-weight:700}h2{font-size:22px;letter-spacing:-.4px;margin:0}.lead{color:#778396;font-size:13px;margin:9px 0 20px}.surface{border-radius:11px;padding:12px 16px;margin-bottom:12px}.dark{background:#222730;color:#eaf0f8}.light{background:#eef1f5;color:#354156}.surface-label{font-size:11px;letter-spacing:.3px;opacity:.62}.device-pair{display:flex;justify-content:space-around;padding:16px 4px 2px}.device-pair>div{display:flex;flex-direction:column;align-items:center;gap:10px;width:45%}svg{display:block;flex-shrink:0;overflow:visible}.device-pair span{font-size:11px;opacity:.72}.section-label{font-size:11px;color:#8792a3;margin:18px 0 10px}.states{display:flex;justify-content:space-around;padding:15px 8px;border-radius:10px}.states>div,.actual>div{display:flex;flex-direction:column;align-items:center;gap:8px}.states span,.actual span{font-size:10px;opacity:.65}.actual{display:flex;justify-content:space-around;align-items:flex-end;padding:15px 8px 12px;border-radius:10px}.actual-pair{height:32px;display:flex;align-items:center;gap:9px}.note{color:#7c8798;font-size:11px;line-height:1.6;margin:15px 0 13px}.card footer{font-size:12px;color:#44546b;border-top:1px solid #edf0f5;padding-top:13px;font-weight:600}.page-foot{font-size:11px;color:#8b95a5;display:flex;justify-content:space-between;line-height:1.8;margin-top:18px}.single main{width:460px;padding:18px}.single .grid{display:block;margin:0}.single .card{border-radius:14px}
`;

const board = `<!doctype html><html lang="zh-CN"><meta charset="UTF-8"><title>电量图标 · 新方向</title><style>${css}</style><main><div class="page-top"><span class="kicker">2.4G BATTERY VIEWER / ICON EXPLORATION 02</span><span class="tag">16 px 优先 · 深浅主题</span></div><h1>新的 3 个方向，各有侧重</h1><p class="intro">保留清楚的轮廓与留白，用普通字体和克制的状态色，让小图标更容易看懂。</p><div class="grid">${variants.map(card).join('')}</div><div class="page-foot"><span>绿色 ≥50% · 琥珀色 20–49% · 红色 &lt;20% · 灰色 未知</span><span>G703 数值为演示；K02BS 按当前“未知”展示。此页为设计预览。</span></div></main></html>`;
fs.writeFileSync(path.join(output, 'comparison.html'), board);

const assets = path.join(output, 'svg');
fs.mkdirSync(assets, { recursive: true });
for (const variant of variants) {
  fs.writeFileSync(path.join(output, `${variant.id}.html`), `<!doctype html><html lang="zh-CN" class="single"><meta charset="UTF-8"><style>${css}</style><main><div class="grid">${card(variant)}</div></main></html>`);
  const exportStates = variant.id === 'device' ? [57, 35, 12, 100, 0, null] : [57, 35, 12, 100, null];
  for (const theme of ['dark', 'light']) {
    for (const device of ['mouse', 'headset']) {
      for (const state of exportStates) {
        const name = `${variant.id}-${device}-${state === null ? 'unknown' : state}-${theme}.svg`;
        fs.writeFileSync(path.join(assets, name), svg(variant.id, device, state, theme, 16));
      }
    }
  }
}

const detailStates = [100, 57, 35, 12, 0, null];
const detailCss = `
  .detail main{width:980px;padding:30px 34px}.detail h1{font-size:28px;margin:10px 0}.detail .intro{font-size:13px}.theme-grid{display:grid;grid-template-columns:1fr 1fr;gap:18px;margin-top:22px}.detail .surface{margin:0;padding:15px 20px}.detail .device-pair{padding:15px 4px 4px}.detail .device-pair span{font-size:12px}.detail .states{padding:18px 12px}.detail .states span{font-size:11px}.detail .section-label{font-size:12px;margin-top:19px}.state-row-label{font-size:11px;opacity:.6;width:70px;align-self:center}.detail .actual{padding:17px 50px}.detail .actual span{font-size:11px}.detail .note{font-size:12px;margin-top:18px}.detail .page-foot{font-size:11px}
`;
const detailRows = ['mouse', 'headset'].map(device => `<div class="section-label">${device === 'mouse' ? '鼠标机身' : '耳机耳罩'} · 电量变化示例</div><section class="states dark">${detailStates.map(value => `<div>${svg('device', device, value, 'dark', 48)}<span>${value === null ? '未知' : `${value}%`}</span></div>`).join('')}</section>`).join('');
const detail = `<!doctype html><html lang="zh-CN" class="detail"><meta charset="UTF-8"><title>C · 设备内电量填充</title><style>${css}${detailCss}</style><main><div class="kicker">C / INTEGRATED BATTERY FILL</div><h1>把电量，放进设备本身</h1><p class="intro">鼠标机身与耳机耳罩直接作为电量容器，填充高度随电量由下向上变化。</p><div class="theme-grid"><section class="surface dark"><div class="surface-label">深色任务栏 · 5× 放大</div>${pair('device', 'dark', 80)}</section><section class="surface light"><div class="surface-label">浅色任务栏 · 5× 放大</div>${pair('device', 'light', 80)}</section></div>${detailRows}<div class="section-label">实际托盘尺寸 · 每组为鼠标 57% / 耳机 57%（演示）/ 耳机未知</div><section class="actual dark">${[16,24,32].map(size => `<div><div class="actual-pair">${svg('device', 'mouse', 57, 'dark', size)}${svg('device', 'headset', 57, 'dark', size)}${svg('device', 'headset', null, 'dark', size)}</div><span>${size} px</span></div>`).join('')}</section><p class="note">耳机两侧耳罩同步显示同一电量；未知时使用灰色与短横标记。</p><div class="page-foot"><span>绿色 ≥50% · 琥珀色 20–49% · 红色 &lt;20%</span><span>状态行为演示；K02BS 当前真实电量仍为未知。</span></div></main></html>`;
fs.writeFileSync(path.join(output, 'device-integrated.html'), detail);
console.log(`Generated ${variants.length} concepts and ${fs.readdirSync(assets).length} SVG assets in ${output}`);
