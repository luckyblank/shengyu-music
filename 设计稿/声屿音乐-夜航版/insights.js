function sgInsightHeader(title, sub, controls = '') {
  return `<div class="sg-ins-head"><h1>${title}</h1>${controls}</div>`;
}

function sgInsightTabs(labels, active = 0) {
  return `<div class="sg-ins-tabs">${labels.map((x, i) => `<button class="${i === active ? 'is-active' : ''}">${x}</button>`).join('')}</div>`;
}

function sgToggle(on = true) {
  return `<button class="sg-ins-switch ${on ? 'is-on' : ''}" role="switch" aria-checked="${on}" aria-label="切换设置"><i></i></button>`;
}

function sgSettingRow(title, sub, on = true) {
  return `<div class="sg-ins-setting-row"><div><strong>${title}</strong><p>${sub}</p></div>${sgToggle(on)}</div>`;
}

function sgInsightHistory() {
  return Array.from({length:26},(_,w)=>Array.from({length:7},(_,d)=>w===25&&d===6?6:((w*11+d*7)%13<6?0:1+(w*3+d*2)%9)));
}

function report() {
  const bars = [9,7,4,3,3,4,12,25,38,31,24,28,39,48,34,26,29,45,58,78,94,84,51,27];
  const week = sgInsightHistory().at(-1);
  const listeningDays = week.filter(n=>n>0).length;
  const playCounts = [6,4,3,2,2,1];
  const heardTracks = songs.slice(0,6);
  const playTotal = week.reduce((a,b)=>a+b,0);
  const listeningHours = (heardTracks.reduce((sum,s,i)=>{const t=s[3].split(':').map(Number);return sum+(t[0]*60+t[1])*playCounts[i];},0)/3600).toFixed(1);
  const artistCount = new Set(heardTracks.map(s=>s[1])).size;
  const chart = `<div class="sg-ins-bars">${bars.map((v, i) => `<div class="sg-ins-bar" style="--bar:${v}%"><i class="${i > 18 && i < 23 ? 'is-peak' : ''}"></i></div>`).join('')}</div><div class="sg-ins-axis"><span>00:00</span><span>06:00</span><span>12:00</span><span>18:00</span><span>24:00</span></div>`;
  return `<section class="sg-ins sg-ins-report">
    ${sgInsightHeader('听歌报告', '每一个被音乐填满的时刻，都值得记住。', sgInsightTabs(['最近 7 天','最近 30 天','全部时间']))}
    <div class="sg-ins-story"><div><span class="sg-ins-eyebrow">WEEKLY RECAP</span><h2>本周听歌回顾</h2><p>最常听 ${songs[0][1]}，收听高峰在 21:00。</p></div><div class="sg-ins-story-art"><div class="sg-ins-stack">${cover(songs[0][4],74)}${cover(songs[1][4],74)}${cover(songs[2][4],74)}</div><span>06.15 — 06.21</span></div></div>
    <div class="sg-ins-metrics">${[[ 'headphones','听歌时长',listeningHours,'小时',`共 ${playTotal} 次播放`],['note','聆听歌曲',heardTracks.length,'首',`最常听《${songs[0][0]}》`],['user','聆听音乐人',artistCount,'位','按本周播放记录统计'],['clock','听歌天数',listeningDays,'天','6 月 15 日 — 6 月 21 日']].map(([ic,t,n,u,d])=>`<div class="sg-ins-metric"><span class="sg-ins-metric-label">${icon(ic,16)} ${t}</span><div><strong>${n}</strong><b>${u}</b></div><p>${d}</p></div>`).join('')}</div>
    <div class="sg-ins-chart-grid">
      <div class="sg-ins-card"><div class="sg-ins-card-head"><h3>你的音乐偏好</h3><span>按播放时长</span></div><div class="sg-ins-donut-layout"><div class="sg-ins-donut"><div><strong>独立流行</strong><span>最常听的风格</span></div></div><div class="sg-ins-legend">${[['#ed4b36','独立流行','39%'],['#ef9e77','民谣','27%'],['#e9c87d','电子','18%'],['#7d9b8d','爵士','10%'],['#d9ded8','其他','6%']].map(([c,t,v])=>`<div><i style="background:${c}"></i><span>${t}</span><b>${v}</b></div>`).join('')}</div></div></div>
      <div class="sg-ins-card"><div class="sg-ins-card-head"><h3>音乐陪伴的时段</h3><span>收听高峰 <b>21:00</b></span></div>${chart}<p class="sg-ins-chart-note"><i></i> 19:00 — 23:00 是你最常听歌的时段</p></div>
    </div>
    <div class="sg-ins-list-head"><h3>本周反复听</h3><button data-go="recent">查看全部 ${icon('arrow',15)}</button></div>
    <div class="sg-ins-fav-grid">${[0,1,2].map((n,i)=>`<button class="sg-ins-fav" data-go="now"><span class="sg-ins-fav-rank">0${i+1}</span>${cover(songs[n][4],64)}<span><strong>${songs[n][0]}</strong><small>${songs[n][1]}</small><em>播放 ${playCounts[i]} 次</em></span><i>${icon('play',19)}</i></button>`).join('')}</div>
  </section>`;
}

function timeMachine() {
  const weekLabels=['一','二','三','四','五','六','日'];
  const heatValues=sgInsightHistory();
  const loggedDays=heatValues.flat().filter(v=>v>0).length;
  const cells=heatValues.map((week,w)=>`<div>${week.map((v,d)=>`<i class="sg-ins-heat-${v===0?0:v<4?1:v<7?2:3}${w===25&&d===6?' is-today':''}" title="${v} 次播放"></i>`).join('')}</div>`).join('');
  const cal=Array.from({length:35},(_,i)=>{const d=i+1;const listened=d<=21&&heatValues[23+Math.floor((d-1)/7)][(d-1)%7]>0;return `<button class="${d>30?'is-out':''} ${d>21?'is-future':''} ${d===21?'is-selected':''} ${listened?'has-listen':''}">${d>30?d-30:d}</button>`}).join('');
  const minutes=Math.round(songs.slice(0,6).reduce((sum,s)=>{const t=s[3].split(':').map(Number);return sum+t[0]*60+t[1];},0)/60);
  return `<section class="sg-ins sg-ins-time">
    ${sgInsightHeader('时光机','', `<div class="sg-ins-date-range">${icon('rewind',16)} 过去 6 个月</div>`)}
    <div class="sg-ins-card sg-ins-heat-card"><div class="sg-ins-card-head"><h3>音乐足迹</h3><span>累计听歌 <b>${loggedDays}</b> 天</span></div><div class="sg-ins-heat-months">${['一月','二月','三月','四月','五月','六月'].map(x=>`<span>${x}</span>`).join('')}</div><div class="sg-ins-heat-layout"><div class="sg-ins-heat-week"><span>周一</span><span>周三</span><span>周五</span><span>周日</span></div><div class="sg-ins-heatmap">${cells}</div></div><div class="sg-ins-heat-footer"><span>截至 2026 年 6 月 21 日</span><div>少 <i class="sg-ins-heat-0"></i><i class="sg-ins-heat-1"></i><i class="sg-ins-heat-2"></i><i class="sg-ins-heat-3"></i> 多</div></div></div>
    <div class="sg-ins-time-grid"><div><div class="sg-ins-card sg-ins-calendar"><div class="sg-ins-card-head"><h3>2026 年 6 月</h3><div class="sg-ins-cal-arrows"><button>${icon('chevron-left',16)}</button><button>${icon('chevron-right',16)}</button></div></div><div class="sg-ins-cal-week">${weekLabels.map(x=>`<span>${x}</span>`).join('')}</div><div class="sg-ins-cal-days">${cal}</div><p class="sg-ins-cal-note"><i></i> 有听歌记录的日子</p></div><div class="sg-ins-memory"><span>${icon('disc',22)}</span><div><strong>回到某一天</strong><p>点击日历，让那天的音乐再响一次。</p></div></div></div>
    <div class="sg-ins-card sg-ins-day"><div class="sg-ins-day-title"><div><span class="sg-ins-eyebrow">6 月 21 日 · 星期日</span><h2>这一天的播放记录</h2><p>6 首歌曲 · 共 ${minutes} 分钟</p></div><button class="sg-ins-primary" data-go="now">${icon('play',16)} 回到这一天</button></div><div class="sg-ins-day-table"><div class="sg-ins-day-table-head"><span>歌曲</span><span>专辑</span><span>时长</span></div>${songs.slice(0,6).map((s,i)=>`<button class="sg-ins-day-row" data-go="now"><span class="sg-ins-day-song"><em>${String(i+1).padStart(2,'0')}</em>${cover(s[4],40)}<span><strong>${s[0]}</strong><small>${s[1]}</small></span></span><span>${s[2]}</span><span>${s[3]}</span></button>`).join('')}</div></div></div>
  </section>`;
}

function settings() {
  const equalizer=[46,37,56,48,33];
  const selectedTheme=typeof document!=='undefined'&&document.documentElement.classList.contains('night')?'dark':'light';
  return `<section class="sg-ins sg-ins-settings">
    ${sgInsightHeader('设置','')}
    <div class="sg-ins-settings-nav">${[['play','播放'],['sun','界面'],['lyrics','歌词'],['equalizer','音效'],['folder','下载'],['eye-off','隐私'],['keyboard','快捷键'],['info','关于']].map(([ic,t],i)=>`<button class="${i===0?'is-active':''}">${icon(ic,16)}${t}</button>`).join('')}</div>
    <div class="sg-ins-settings-grid">
      <div class="sg-ins-card sg-ins-settings-card"><h3>${icon('play',19)} 播放</h3>${sgSettingRow('恢复上次播放','重新打开时，保留歌曲与播放进度')}${sgSettingRow('自动播放下一首','让好音乐一直陪伴')}${sgSettingRow('播放淡入淡出','自然衔接每一次开始与结束',false)}${sgSettingRow('记住音量','沿用上一次的音量设置')}</div>
      <div class="sg-ins-card sg-ins-settings-card"><h3>${icon('sun',19)} 界面主题</h3><strong class="sg-ins-field-label">外观</strong><div class="sg-ins-theme-picker">${[['sun','浅色','light'],['moon','深色','dark'],['mini','跟随系统','system']].map(([ic,t,c])=>`<button data-sg-theme="${c}" aria-pressed="${c===selectedTheme}" class="${c===selectedTheme?'is-active':''}"><span class="sg-ins-theme-sample ${c}"><i></i><b></b><em></em></span><small>${icon(ic,13)} ${t}</small></button>`).join('')}</div><strong class="sg-ins-field-label">主题色</strong><div class="sg-ins-swatches">${['#ed4b36','#e8974b','#d3b55c','#7d9b8d','#4b85a4','#8e80a7'].map((c,i)=>`<button style="--swatch:${c}" class="${i===0?'is-active':''}" aria-label="选择主题色">${i===0?icon('check',14):''}</button>`).join('')}</div></div>
      <div class="sg-ins-card sg-ins-settings-card"><div class="sg-ins-card-head"><h3>${icon('equalizer',19)} 均衡器</h3>${sgToggle()}</div><p class="sg-ins-setting-caption">微调每一段频率，找到喜欢的听感。</p><div class="sg-ins-eq"><div class="sg-ins-eq-scale"><span>+12dB</span><span>0</span><span>−12dB</span></div>${equalizer.map((v,i)=>`<div class="sg-ins-eq-channel"><div class="sg-ins-eq-track"><i style="top:${v}%"></i></div><span>${['60Hz','250Hz','1kHz','4kHz','12kHz'][i]}</span></div>`).join('')}</div><div class="sg-ins-eq-presets"><button>原声</button><button class="is-active">流行</button><button>摇滚</button><button>人声</button><button>夜间</button></div></div>
      <div class="sg-ins-card sg-ins-settings-card sg-ins-settings-bottom"><h3>${icon('lyrics',19)} 歌词与桌面词</h3>${sgSettingRow('桌面歌词','在桌面显示当前播放内容')}<div class="sg-ins-inline-control"><span>歌词颜色</span><div class="sg-ins-mini-swatches"><i style="background:#212327"></i><i style="background:#ed4b36" class="is-active"></i><i style="background:#d3b55c"></i><i style="background:#7d9b8d"></i><i style="background:#4b85a4"></i></div></div><div class="sg-ins-inline-control"><span>字号</span><div class="sg-ins-range"><i style="width:38%"></i></div><b>16px</b></div><div class="sg-ins-inline-control"><span>不透明度</span><div class="sg-ins-range"><i style="width:70%"></i></div><b>70%</b></div></div>
      <div class="sg-ins-card sg-ins-settings-card sg-ins-settings-bottom"><h3>${icon('moon',19)} 睡眠定时</h3><p class="sg-ins-setting-caption">时间到了，音乐会轻轻停下。</p><div class="sg-ins-timer-options">${['15 分钟','30 分钟','60 分钟','90 分钟','播完当前歌曲','关闭'].map((x,i)=>`<button class="${i===1?'is-active':''}">${x}</button>`).join('')}</div><div class="sg-ins-timer-note">${icon('clock',15)} 30 分钟后停止播放 <button>取消</button></div></div>
      <div class="sg-ins-card sg-ins-settings-card sg-ins-settings-bottom"><h3>${icon('keyboard',19)} 快捷键</h3><div class="sg-ins-key-grid">${[['空格','播放 / 暂停'],['N','打开播放页'],['← / →','上一首 / 下一首'],['E','均衡器'],['↑ / ↓','调节音量'],['Esc','关闭浮层'],['L','收藏歌曲'],['Ctrl K','全局搜索'],['M','静音'],['Q','播放队列']].map(([k,t])=>`<div><kbd>${k}</kbd><span>${t}</span></div>`).join('')}</div></div>
    </div><div class="sg-ins-about"><div>${icon('disc',22)}<strong>声屿音乐</strong><span>版本 1.0.2</span></div><div><button>开源项目 ${icon('arrow',13)}</button><button>检查更新</button></div></div>
  </section>`;
}
