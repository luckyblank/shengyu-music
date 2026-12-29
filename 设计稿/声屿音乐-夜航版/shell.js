// 每个键对应一张设计稿，顺序同时用于导出和键盘切换。
const night=()=>document.documentElement.classList.contains('night')
const labels = {
  discover:'发现音乐', daily:'推荐', charts:'排行榜', radio:'电台',
  search:'搜索首页', suggest:'搜索浮层', results:'搜索结果', artist:'歌手主页',
  favorites:'我喜欢', recent:'最近播放', playlist:'歌单详情', library:'本地音乐',
  time:'时光机', report:'听歌报告', settings:'设置', now:'正在播放'
}
const songs = [
  ['水星记','郭顶','飞行器的执行周期','05:25',16],['平凡之路','朴树','猎户星座','05:01',13],
  ['奇妙能力歌','陈粒','如也','04:15',6],['蓝莲花','许巍','时光·漫步','04:30',0],
  ['云烟成雨','房东的猫','云烟成雨','04:00',10],['像我这样的人','毛不易','平凡的一天','03:27',7],
  ['我记得','赵雷','署前街少年','05:29',2],['小半','陈粒','小梦大半','04:57',1],
  ['花海','周杰伦','魔杰座','04:24',3],['夏夜晚风','伍佰 & China Blue','爱情的尽头','03:36',15],
  ['漠河舞厅','柳爽','1st. 星球','05:28',8],['慢慢喜欢你','莫文蔚','我们在中场相遇','03:41',11],
  ['起风了','买辣椒也用券','起风了','05:25',9],['海阔天空','Beyond','乐与怒','05:26',5],
  ['凄美地','郭顶','飞行器的执行周期','04:10',16],['保留','郭顶','飞行器的执行周期','04:30',16],
  ['想着你','郭顶','飞行器的执行周期','04:15',16],['我们俩','郭顶','微微','03:15',12],
  ['落地之前','郭顶','飞行器的执行周期','03:54',16],['在云端','郭顶','飞行器的执行周期','04:04',16]
]
Object.assign(paths,{
 compass:'<circle cx="12" cy="12" r="9.4"/><path d="M16.6 7.4l-3 6.2-6.2 3 3-6.2z"/>',
 stars:'<path d="M10 3c1 6 2.3 7.4 8 8.8-5.7 1.2-7.3 3-8 8.5-1-5.5-2.1-7.3-8-8.5C7.8 10.4 9 9 10 3zM19 2v6m-3-3h6"/>',
 wave:'<path d="M3 10v4m4.5-9v14M12 2v20m4.5-15v10m4.5-8v6" stroke-width="2.6"/>',
 calendar:'<rect x="3" y="5" width="18" height="16" rx="3"/><path d="M7 2v6M17 2v6M3 10h18m-13 5h1m3 0h1m3 0h.5"/>',
 radar:'<path d="M21 11a9 9 0 1 1-8-8m4 9a5 5 0 1 1-5-5m0 5 8-8"/><circle cx="12" cy="12" r="1.3"/>',
 chart:'<path d="M4 20v-8h4v8zm6 0V4h4v16zm6 0V8h4v12z"/>',
 broadcast:'<circle cx="12" cy="12" r="2.6"/><path d="M7.5 7.5a6.4 6.4 0 0 0 0 9M4.7 4.7a10.3 10.3 0 0 0 0 14.6M16.5 7.5a6.4 6.4 0 0 1 0 9m2.8-11.8a10.3 10.3 0 0 1 0 14.6"/>',
 coffee:'<path d="M3 9h14v5a6 6 0 0 1-6 6H9a6 6 0 0 1-6-6zM17 10h1a3 3 0 1 1 0 6h-1M6 3v2m4-2v2m4-2v2"/>',
 play:'<path fill="currentColor" stroke-linejoin="round" d="M6.7 4.5q0-1.5 1.4-.8l12.2 7.5q1.3.8 0 1.6L8.1 20.3q-1.4.7-1.4-.8z"/>',
 pause:'<path d="M8.4 5v14m7.2-14v14" stroke-width="4"/>',
 sunfill:'<circle cx="12" cy="12" r="4" fill="currentColor"/><path d="M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19M5 19l1.5-1.5m11-11L19 5"/>'
})
const icon=(key,size=18,fill=false)=>`<svg class="ic i-${key}" aria-hidden="true" viewBox="0 0 24 24" fill="${fill?'currentColor':'none'}" width="${size}" height="${size}" stroke="currentColor" stroke-linejoin="round" stroke-linecap="round" stroke-width="1.75">${paths[key]||''}</svg>`
const cover=(n,w=44)=>n>=16?`<span class="cover" style="width:${w}px;height:${w}px"><img alt="" src="assets/scenes.png" style="width:204%;height:204%;left:-${n%2*102+1}%;top:-${Math.floor((n-16)/2)*102+1}%"></span>`:`<span class="cover" style="width:${w}px;height:${w}px"><img alt="" src="assets/sleeves.png" style="left:${-n%4*101-0.5}%;top:${-Math.floor(n/4)*101-0.5}%"></span>`
const pad=n=>String(n).padStart(2,'0')
const link=(page,content,cls='',title='')=>`<button class="${cls}" ${page?'data-go="'+page+'"':''} ${title?'title="'+title+'" aria-label="'+title+'"':''}>${content}</button>`
const btn=(label,ic='',page='',cls='')=>link(page,(ic?icon(ic,16):'')+label,'btn '+cls)
const cta=(txt='播放全部',pg='now')=>btn(txt,'play',pg,'primary')
const more=(pg,txt='查看全部')=>link(pg,txt+icon('chevron-right',16),'more')
const heading=(name,pg,right='',extra='')=>`<div class="sectionLine"><h2>${name}${extra}</h2>${right||more(pg)}</div>`
const favorite=(on=false)=>`<button class="love ${on?'on':''}" aria-label="喜欢">${icon('heart',18,on)}</button>`
function sidebar(active){
 const item=([pg,key,count])=>link(pg,icon(key,19)+labels[pg]+(count?'<small>'+count+'</small>':''),'navitem '+(active===pg?'selected':''))
 const group=(title,items)=>`<div class="nTitle">${title}</div>${items.map(item).join('')}`
 return `<aside class="sidebar">
 ${link('discover','<img src="assets/icon.png" alt="">声屿音乐','brand')}
 ${group('在线音乐',[['discover','compass'],['daily','stars'],['charts','chart'],['radio','broadcast']])}
 ${group('我的音乐',[['favorites','heart',128],['recent','clock'],['time','rewind'],['library','folder',86],['report','equalizer']])}
 <div class="nTitle">我的歌单 ${icon('chevron-down',14)}<span>${icon('plus',17)}</span></div>
 ${['沿海公路电台','夜色缓缓降落','把周末还给自己'].map((t,i)=>link('playlist',cover([2,5,3][i],28)+t,'navitem pl '+(active==='playlist'&&!i?'selected':''))).join('')}
 <div class="navFoot">${item(['settings','settings'])}</div></aside>`
}
function topbar(pg){
 let key=pg==='results'?'郭顶':pg==='artist'?'郭顶':''
 return `<header class="topbar">
   <button data-step="-1" aria-label="上一张设计稿">${icon('chevron-left',21)}</button>
   <button data-step="1" aria-label="下一张设计稿">${icon('chevron-right',21)}</button>
   ${pg==='search'?'':link(pg==='suggest'?'results':'suggest',icon('search',19)+(key||'搜索歌曲、歌手、专辑或歌单')+(key||pg==='suggest'?icon('close',16):'<kbd>Ctrl K</kbd>'),'searchbar '+(pg==='suggest'?'focus':key?'filled':''))}
   <div class="topRight">${night()?'<span class="avatar">'+cover(13,32)+'</span>':'<img class="avatar" src="assets/avatar.jpg" alt="">'}聆听者 ${icon('chevron-down',15)}
   ${link('settings',icon('sliders',20),'','设置')}<button data-theme aria-label="切换主题" title="切换深浅两版设计">${icon(night()?'sun':'moon',20)}</button>
   <i></i>${icon('minimize',17)} ${icon('maximize',17)} ${icon('close',18)}</div></header>`
}
function player(full=false){
 return `<footer class="player ${full?'inverse':''}">
 <div class="current">${link(full?'discover':'now',(night()?disc(16,59):cover(16,56))+'<span>水星记<small>郭顶</small></span>','currentLink')}${favorite(true)}${icon('more',22)}</div>
 <div class="central"><div class="transport">${icon('shuffle',20)}${icon('previous',23,true)}
 <button class="pause" aria-label="暂停">${icon('pause',23)}</button>${icon('next',23,true)}${icon('repeat',20)}</div>
 <div class="progress">01:49<span class="seek"><i></i></span>05:25</div></div>
 <div class="tools">${icon('volume',20)}<span class="volume"></span>${link('settings',icon('sliders',19),'','均衡器')}${link('now','词','lyrics','歌词')}${icon('mini',20)}<span class="queue">${icon('queue',22)}<small>24</small></span></div>
 </footer>`
}