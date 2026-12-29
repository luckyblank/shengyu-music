const menu=(items,sel=0,cls='tabs')=>`<div class="${cls}">${items.map((n,i)=>link('',n,'choice '+(i===sel?'active':''))).join('')}</div>`
const pageTitle=(title,right='',desc='')=>`<div class="pageTitle"><h1>${title}${desc?'<small>'+desc+'</small>':''}</h1>${right}</div>`
const film=(n)=>`<img class="pano" alt="" src="assets/${night()?'cinema':'panos'}.png" style="top:-${n*101+.5}%">`
const scenes=()=>menu(['全部','放松','治愈','专注','通勤','夜晚','运动','更多 '+icon('chevron-down',13)],0,'pills')
const picks=[
 [1,'落日收藏家','陈粒 · 莫文蔚','62.2万'],[0,'追浪的人','许巍 · 朴树','28.5万'],[6,'把周末还给自己','陈粒 · 房东的猫','41.8万'],
 [2,'沿海公路电台','公路 · 落日飞车','98.3万'],[8,'午夜蓝调俱乐部','爵士 · 萨克斯','16.2万'],[10,'山野来信','纯音乐 · 自然','32.9万']]
const recs=[[3,'清晨的柠檬树','根据你的收藏'],[14,'独立女声','和陈粒相似'],[4,'通勤随身听','工作日常听'],[13,'风吹过山坡','你喜欢的民谣'],[12,'复古放映厅','探索新风格'],[5,'夜色缓缓降落','为深夜准备']]
function shelf(list){
 return `<div class="shelf">${list.map(([art,t,tag,count])=>link('playlist',cover(art,174)+
 (count?'<span class="counter">'+icon('headphones',13)+count+'</span>':'')+
 '<b>'+t+'</b><small>'+tag+'</small><i class="hoverPlay">'+icon('play',16)+'</i>','album')).join('')}</div>`
}
function tracks(ids){
 return `<div class="miniTracks">${ids.map(n=>{
 const [t,a,al,d,c]=songs[n]
 return `<div>${link('now',cover(c,46)+'<span>'+t+'<small>'+a+'</small></span>','miniSong')}<small>${d}</small>${favorite([0,2,4,6,8,9,17].includes(n))}${icon('more',19)}</div>`}).join('')}</div>`
}
function discover(){
 const quick=[['calendar','每日推荐','今天的 20 首','daily'],['radar','私人雷达','探索相似好歌','daily'],['heart','猜你喜欢','常听的旋律','favorites'],['coffee','心情歌单','随此刻心情','playlist'],['disc','新歌速递','发现新声音','charts']]
 if(night()) return premiere(quick)
 return `${pageTitle('发现音乐',scenes())}
 <section class="hero coast"><div class="heroText"><div class="edition">${icon('wave',16)} 声屿精选 <i></i> VOL. 06</div>
 <h1>风从海上来</h1><p>午后好，和许巍、朴树一起听海。</p>
 ${cta('立即播放')}</div>
 <div class="slider"><b></b><i></i><i></i></div></section>
 <div class="quick">${quick.map(([ic,t,sub,pg],i)=>link(pg,`<span class="stamp s${i}">${icon(ic,24)}</span><span>${t}<small>${sub}</small></span>`)).join('')}</div>
 ${heading('热门歌单','playlist')}${shelf(picks)}
 <div class="latest">${heading('华语精选','charts')}${tracks([1,0,2])}</div>`
}
function daily(){
 return `${pageTitle('推荐','<div class="actions">'+btn('个性化推荐','sliders','settings')+btn('换一批','refresh')+'</div>')}
 <section class="hero cat">${film(0)}<div class="heroText"><div class="edition">${icon('calendar',16)} 每日推荐 <i></i> 06 / 21</div><h1>${night()?'日落时，听见你':'午后的慢拍'}</h1><p>你最近常听陈粒，今天选了 20 首轻柔的歌。</p>${cta()}</div></section>
 <div class="dailyLine"><h2>为你精选</h2>${scenes()}</div>${shelf(recs)}
 <div class="moreMusic"><div class="sectionLine"><h2>发现更多</h2>${menu(['华语精选','热门歌单','排行榜','电台'])}${more('charts')}</div>${tracks([6,8,4,11,1,12])}</div>`
}
const trendNums=[3,1,-2,0,4,-1,'新',2,0,-3]
const rankHeat=['123.4','98.7','89.4','86.2','72.9','68.8','65.2','60.1','49.3','48.8']
const when=['正在播放','6 分钟前','12 分钟前','18 分钟前','26 分钟前','34 分钟前','40 分钟前','1 小时前','2 小时前','3 小时前']
function table(ids,kind='',height=62){
 const charts=kind==='charts',compact=kind==='compact',lib=kind==='library'
 const extra={charts:'热度',library:'格式',recent:'播放时间',favorites:'收藏时间',artist:'热度'}[kind]
 return `<div class="songGrid ${kind} ${extra?'extra':''}" style="--rh:${height}px"><div class="tableHead">
 <span>${charts?'排名':'#'}</span><span>歌曲</span><span>歌手</span><span>专辑</span>${extra?'<span>'+extra+' '+icon('chevron-down',13)+'</span>':''}<span>时长</span><span>操作</span></div>
 ${ids.map((id,i)=>{
  const [t,a,album,d,art]=songs[id],up=trendNums[i],active=id===0
  const heat=`<div class="heat"><i style="width:${Math.round(+rankHeat[i]*.55)}px"></i></div>`
  const info={charts:heat+rankHeat[i]+' 万',artist:heat+rankHeat[i]+' 万',library:['FLAC','MP3','FLAC','WAV','MP3','FLAC','WAV','MP3','FLAC','WAV'][i],recent:when[i],favorites:'06 月 '+pad(21-i)+' 日'}[kind]
  const trend=up==='新'?'<em>新</em>':up===0?'<small>—</small>':'<small class="'+(up>0?'up':'down')+'">'+(up>0?'↑ ':'↓ ')+Math.abs(up)+'</small>'
  return `<div class="songLine ${active?'currentRow':''}">
    <span class="rankNum">${active&&!charts?icon('wave',16):pad(i+1)}${charts?trend:''}</span>
    ${link('now',cover(art,Math.min(42,height-14))+'<b>'+t+'</b>'+(charts&&active?icon('wave',16):''),'trackTitle')}
    ${link(a==='郭顶'?'artist':'',a,'textLink')}<span>${album}</span>
    ${info?'<span class="detail">'+info+'</span>':''}
    <span class="duration">${d}</span><span class="rowActions">${favorite(kind==='favorites'||[0,2,4,6,8,9,17].includes(id))}${icon('more',20)}</span></div>`
 }).join('')}</div>`
}
function charts(){
 const cats=[['飙升榜',1,'RISING'],['热歌榜',19,'HOT 100'],['新歌榜',13,'NEW'],['原创榜',8,'INDIE']]
 return `${pageTitle('排行榜','<span class="rowFlex sub">'+icon('refresh',15)+' 06 月 21 日更新</span>')}
 <div class="chartShelf">${cats.map(([n,a,tag],i)=>`<button class="chartBox ch${i}">${cover(a,184)}<span><small>${tag}</small><strong>${n}</strong></span><i>${icon('play',15)}</i></button>`).join('')}</div>
 <div class="chartStrip"><h2>飙升榜</h2>${menu(['全部','华语','欧美','日韩','民谣','摇滚','更多 '+icon('chevron-down',13)])}${cta()}</div>
 ${table([0,1,4,7,5,3,6,2],'charts',60)}`
}
function collection(kind){
 const lib=kind==='library',recent=kind==='recent',fav=kind==='favorites',artist=kind==='artist'
 if(lib||recent){
 const tools=lib?btn('扫描文件夹','folder-open')+btn('导入音乐','plus','','primary'):btn('清空记录','trash')
 const tabs=lib?['全部歌曲','歌手','专辑','文件夹']:['全部','今天','昨天','最近 7 天','最近 30 天']
 const order=lib?[6,9,8,4,10,13,0,3,11,1]:[0,3,6,4,12,8,2,5,1,11]
 return `${pageTitle(labels[kind],'<div class="actions">'+tools+'</div>',lib?'86 首歌曲':'最近听过的 100 首')}
 <div class="barMenu">${menu(tabs)}<div class="actions">${icon('search',18)}${btn(lib?'最近导入':'按时间排序','sliders')}${cta()}</div></div>
 ${table(order,kind,60)}`
 }
 const list=artist?[0,14,17,15,19,16,18]:fav?[0,2,4,6,8,9,17]:[6,3,9,0,8,1,13]
 const title=fav?'我喜欢的音乐':artist?'郭顶':'沿海公路电台'
 const info=fav?'128 首歌曲　 ·　 8 小时 46 分钟':artist?'歌手　 /　 词曲作者　 /　 音乐制作人':'聆听者 创建　 ·　 36 首歌曲　 ·　 2 小时 24 分钟'
 const details=fav?'我的收藏':artist?'华语音乐人':'自建歌单'
 const art=fav?`<span class="favArt">${cover(1,182)}${icon('heart',70,true)}</span>`:cover(artist?17:2,182)
 return `<section class="collectionHeader ${kind}">${art}<div class="colText"><div class="edition">${icon(artist?'user':fav?'heart':'disc',16)} ${details}</div><h1>${title}</h1><p>${info}</p><div class="actions">${cta()}${artist?btn('关注','plus'):btn('随机播放','shuffle')}${btn('','more')}</div></div>
 ${night()&&fav?'<div class="collectionVinyl">'+disc(1,394)+'</div>':''}${night()&&artist?'<div class="artistArt">'+cover(17,535)+'</div>':''}${!artist&&!fav?'<div class="road">'+film(2)+'</div>':''}${artist&&!night()?'<div class="artistAlbums"><small>代表专辑</small><div>'+cover(16,62)+cover(12,62)+'</div></div>':''}
 </section>
 <div class="barMenu">${menu(artist?['热门歌曲','专辑','歌手介绍']:fav?['歌曲','歌单','专辑','歌手']:['歌曲列表','歌单介绍'])}
 <div class="actions sub">${icon('search',18)} ${btn(artist?'按热度排序':fav?'最近收藏':'默认顺序','sliders')}</div></div>
 ${table(list,kind,61)}`
}
function radio(){
 const stations=[['Deep Space One',5,'氛围电子',398],['Groove Salad',12,'轻松电子',816],['Sonic Universe',8,'先锋爵士',276],['The Dark Zone',19,'暗黑氛围',86]]
 const lineup=[['19:00','沿海慢车','轻松民谣'],['20:00','城市夜航','氛围电子'],['22:00','月光来信','华语流行'],['00:00','蓝调午夜','爵士乐'],['02:00','无人之境','环境音乐']]
 return `${pageTitle('电台','<div class="rowFlex"><span class="red">'+icon('wave',19)+'　7,984</span> 人正在收听</div>','46 个频道')}
 <div class="radioNav">${menu(['全部 46','氛围 11','电子 10','休闲 3','独立 3','爵士 1','民谣 1','复古 2','更多 '+icon('chevron-down',13)],0,'pills')}</div>
 <div class="broadcast"><div><section class="hero fm">${film(1)}<div class="heroText"><div class="edition">${icon('broadcast',16)} 声屿 FM <i></i> ON AIR</div><h1>城市夜航</h1><p>陪你穿过灯火渐暗的街道</p>${cta('立即收听')}</div></section>
 ${heading('正在直播','radio',more('radio','全部频道'))}
 <div class="stations">${stations.map(([name,art,genre,c])=>link('now',cover(art,186)+'<span class="live">'+icon('wave',11)+' 直播</span><b>'+name+'</b><small>'+genre+'<span>'+icon('headphones',13)+' '+c+'</span></small>','station')).join('')}</div>
 ${heading('场景电台','radio',btn('换一批','refresh'))}
 <div class="scenes">${['早高峰','咖啡馆','午后小憩','傍晚散步','深夜放松'].map((n,i)=>link('now',cover([15,18,11,2,10][i],148)+'<b>'+n+'</b>')).join('')}</div>
 </div>
 <div class="schedule"><div class="sectionLine"><h2>今日节目单</h2><span>06 / 21</span></div>
 ${lineup.map(([t,n,tag],i)=>`<div class="lineup ${i===1?'liveNow':''}">${t}<div><b>${n}</b><p>${tag}</p></div>${i===1?icon('wave',18):''}</div>`).join('')}
 <hr><h3>热门主播</h3>${['SomaFM','夜航员','独立音乐台'].map((n,i)=>`<div class="host">${cover([4,17,14][i],37)}${n}<button>${icon('plus',14)} 关注</button></div>`).join('')}</div></div>`
}
function disc(art,size){
 return `<span class="vinyl" style="width:${size}px;height:${size}px">${cover(art,Math.round(size*.59))}</span>`
}
function premiere(quick){
 return `<div class="feature">
  <div class="featureText">
   <div class="edition">${icon('wave',17)} 声屿精选 <i></i> VOL. 06</div>
   <div class="featureTitle"><h1>水星记</h1><span>Mercury</span></div>
   <p>${link('artist','郭顶')}<i></i>飞行器的执行周期</p>
   <div class="actions">${cta('立即播放')} ${favorite(true)} ${btn('','more')}</div>
  </div>
  <div class="featureNext"><b>01</b><i></i>04 ${link('daily',icon('chevron-right',17),'','下一张')}</div>
 </div>
 <div class="discList">${quick.map(([ic,t,sub,pg],i)=>link(pg,`${disc([2,4,14,13,12][i],62)}<span>${t}<small>${sub}</small></span>`)).join('')}</div>
 <div class="featuredAlbums"><div class="sectionLine"><h2>热门歌单</h2>${scenes()}${more('playlist')}</div>${shelf(picks)}</div>
 <div class="belowFold">${heading('华语精选','charts')}${tracks([1,0,2,6,4,3])}</div>`
}