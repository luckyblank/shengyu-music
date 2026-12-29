const stage=document.getElementById('stage'), order=Object.keys(labels)
let current='', previous='discover'
function show(pg){
 if (!labels[pg]) pg='discover'
 if (current && current!==pg) previous=current
 current=pg
 stage.dataset.page=pg
 const views={discover,daily,charts:()=>charts(),radio:()=>radio(),results:()=>results(),search:()=>searchHome(),suggest:()=>discover(),favorites:()=>collection('favorites'),playlist:()=>collection('playlist'),recent:()=>collection('recent'),library:()=>collection('library'),artist:()=>collection('artist'),time:()=>timeMachine(),report:()=>report(),settings:()=>settings()}
 document.title=labels[pg]+' · 声屿音乐'
 stage.classList.remove("scrolled")
 stage.innerHTML=pg==='now'?now()+player(true):sidebar(pg==='suggest'?'discover':pg)+topbar(pg)+'<main>'+views[pg]()+'</main>'+player()+(pg==='suggest'?suggest():'')
 if(pg==='discover')stage.querySelector('main').onscroll=e=>stage.classList.toggle('scrolled',e.target.scrollTop>16)
 if(pg==='settings'){stage.querySelectorAll('.sg-ins-theme-picker>button').forEach((el,i)=>el.onclick=()=>{document.documentElement.classList.toggle('night',i===1||i===2&&matchMedia('(prefers-color-scheme: dark)').matches);show('settings')})}
}
function jump(pg){
 if(location.hash.slice(1)===pg)return show(pg)
 location.hash=pg
}
function step(n){jump(order[(order.indexOf(current)+n+order.length)%order.length])}
function fit(){stage.style.setProperty('--scale',Math.min(innerWidth/1440,innerHeight/960))}
addEventListener('resize',fit)
addEventListener('hashchange',()=>show(location.hash.slice(1)))
addEventListener('keydown',e=>{
 if(e.ctrlKey&&e.key.toLowerCase()==='k'){e.preventDefault();jump('suggest')}
 else if(e.key==='Enter'&&['suggest','search'].includes(current))jump('results')
 else if(e.key==='Escape')jump(['now','suggest'].includes(current)?previous:'discover')
 else if(e.key.toLowerCase()==='g'&&!e.ctrlKey)location.href='gallery.html'
 else if(e.key==='ArrowLeft')step(-1)
 else if(e.key==='ArrowRight')step(1)
})
stage.addEventListener('click',e=>{
 const b=e.target.closest('button,[data-go]')
 if(!b)return
 if(b.dataset.go)jump(b.dataset.go)
 else if(b.dataset.step)step(+b.dataset.step)
 else if(b.hasAttribute('data-theme')){document.documentElement.classList.toggle('night');show(current)}
 else if(b.classList.contains('choice')){b.parentNode.querySelectorAll('.choice').forEach(c=>c.classList.toggle('active',b===c))}
 else if(b.classList.contains('love'))b.innerHTML=icon('heart',18,b.classList.toggle('on'))
 else if(b.classList.contains('pause'))b.innerHTML=icon(b.classList.toggle('stopped')?'play':'pause',23)
})
fit();show(location.hash.slice(1))