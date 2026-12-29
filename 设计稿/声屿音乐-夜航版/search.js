const searchTerms=['郭顶','平凡之路','陈粒','房东的猫','我记得','许巍','毛不易','水星记','赵雷','起风了']
const historyList=['水星记','我们俩','朴树','夏夜晚风','陈粒','蓝莲花']
const chips=(items,cls='')=>`<div class="chips ${cls}">${items.map(x=>link('results',x)).join('')}</div>`
function hotList(count=8){
 return `<div class="hotList">${searchTerms.slice(0,count).map((s,i)=>link('results',`<b>${pad(i+1)}</b>${s}${[0,2].includes(i)?'<em>热</em>':''}<small>${['356.8','298.1','276.4','233.6','217.9','198.4','182.1','164.5','152.7','148.6'][i]} 万</small>`)).join('')}</div>`
}
function rising(count=4){
 return `<div class="rising">${[0,6,2,13,5,8].slice(0,count).map((id,i)=>{
 let [t,a,,,c]=songs[id]
 return link('results',`<b>${pad(i+1)}</b>${cover(c,39)}<span>${t}<small>${a}</small></span><em>${icon('trend',16)} ${[320,287,245,198,175,146][i]}%</em>`)
 }).join('')}</div>`
}
const searchHead=(t,ic,trail='')=>`<div class="searchHead"><h3>${ic?icon(ic,18):''}${t}</h3>${trail}</div>`
function searchHome(){
 return `<div class="searchLanding"><div class="arrangement">${[15,1,16,3,10].map(n=>cover(n,100)).join('')}</div>
 <h1>今天想听什么？</h1>
 ${link('suggest',icon('search',23)+'搜索歌曲、歌手、专辑或歌单<span>搜索</span>','entry')}
 <div class="past"><span>最近搜索</span>${chips(historyList)}${icon('trash',16)}</div>
 <div class="duo"><div>${searchHead('热搜榜','fire',more('charts','完整榜单'))}${hotList()}</div>
 <div>${searchHead('飙升榜','trend',more('charts','完整榜单'))}${rising(5)}</div></div></div>`
}
function suggest(){
 return `<button class="veil" aria-label="关闭搜索" data-go="discover"></button><div class="suggestion">
 ${searchHead('最近搜索','clock',link('search',icon('trash',15)+'清空','sub'))}${chips(historyList)}
 ${searchHead('猜你想搜','stars',link('search',icon('refresh',15)+'换一批','sub'))}${chips(['郭顶','陈粒','房东的猫','周杰伦','毛不易','旅行音乐','华语民谣'])}
 <div class="duo"><div>${searchHead('热搜榜','fire',more('charts','全部'))}${hotList(6)}</div>
 <div>${searchHead('飙升榜','trend',more('charts','全部'))}${rising()}</div></div>
 <div class="suggMenu"><h3>搜索建议</h3>${menu(['单曲','歌手','专辑','歌单'])}</div>
 <div class="suggestSongs">${[0,4,1].map(id=>link('results',cover(songs[id][4],40)+'<span>'+songs[id][0]+'<small>'+songs[id][1]+'</small></span>')).join('')}</div>
 ${link('search','进入搜索首页 '+icon('arrow',15),'toSearch')}</div>`
}
function results(){
 return `${pageTitle('“郭顶” 的搜索结果','<div class="actions">'+btn('最相关','sliders')+btn('筛选','filter')+'</div>')}
 <div class="resultTabs">${menu(['综合','单曲','歌手','专辑','歌单','歌词'])}</div>
 <div class="resultBody"><div><section class="best">
 ${cover(16,166)}<div><div class="edition">${icon('stars',16)} 最佳匹配</div><h2>水星记</h2>
 <p>${link('artist','郭顶')}　 ·　 飞行器的执行周期　 ·　 05:25</p>
 <div class="actions">${cta('播放')}${btn('已喜欢','heart')}${btn('下一首播放','play-next')}${btn('查看专辑','disc','artist')}</div></div>
 </section>
 ${heading('单曲','artist',more('artist'),' <small>共 68 首</small>')}${table([0,14,17,15,16,19],'compact',56)}
 </div><div class="resultSide"><h3>相关歌手</h3>
 ${link('artist',cover(17,58)+'<span>郭顶<small>华语男歌手</small></span>'+icon('chevron-right',17),'artistLink')}
 <h3>相关搜索</h3>${chips(['水星记','凄美地','我们俩','保留','飞行器的执行周期','微微'])}
 ${searchHead('你可能喜欢','',link('daily',icon('refresh',15)+'换一换','sub'))}
 ${[...picks.slice(2,4),recs[5],picks[0]].map(([a,n,d])=>link('playlist',cover(a,54)+'<span>'+n+'<small>'+d+'</small></span>'+icon('play',15),'artistLink recLink')).join('')}
 </div></div>`
}
function now(){
 const queue=[8,1,13]
 return `<section class="listening">
 <div class="npBack">${cover(16,1560)}</div><div class="npSky"></div>
 <div class="npTop">${link('discover',icon('chevron-down',23)+'收起','')}<div class="edition">${icon('wave',17)} 正在播放</div><div class="actions">${icon('mini',22)}${icon('maximize',18)}${icon('close',20)}</div></div>
 <div class="npLayout">
 <div class="jacket"><div class="record"></div>${cover(16,438)}<div class="jacketText">飞行器的执行周期<small>THE SILENT STAR STONE</small></div></div>
 <div class="npInfo"><div class="edition">${icon('disc',18)} 飞行器的执行周期 <i></i> 2016</div><h1>水星记</h1>
 ${link('artist','郭顶 '+icon('chevron-right',17),'npArtist')}
 <div class="npControls">${favorite(true)}${icon('list-add',22)}${icon('image',20)}${icon('more',23)}</div>
 <div class="npBar"><strong>接下来播放</strong>${link('playlist','来自「沿海公路电台」 '+icon('chevron-right',16))}</div>
 ${queue.map(id=>{let [t,a,,d,c]=songs[id];return `<div class="npSong">${cover(c,44)}<b>${t}</b>${a}<span>${d}</span>${icon('more',19)}</div>`}).join('')}</div>
 </div></section>`
}