// SPDX-License-Identifier: MPL-2.0
const $=s=>document.querySelector(s),$$=s=>[...document.querySelectorAll(s)],by=id=>document.getElementById(id)
const paths={
panel:'M8 3v18 M3 6q0-3 3-3h12q3 0 3 3v12q0 3-3 3H6q-3 0-3-3Z',split:'M12 3v18 M3 6q0-3 3-3h12q3 0 3 3v12q0 3-3 3H6q-3 0-3-3Z',plus:'M12 5v14M5 12h14',close:'M6 6l12 12M6 18 18 6',back:'M20 12H4m7-7-7 7 7 7',next:'M4 12h16m-7-7 7 7-7 7',reload:'M20 11a8 8 0 1 0-2 7M20 4v7h-7',shield:'M12 2 3.8 5.5v6Q4 18 12 22q8-4 8.2-10.5v-6ZM8.8 12l2.2 2.2 4.6-5',star:'M12 2.8l3 6 6.7 1-4.85 4.7 1.15 6.6-6-3.1-6 3.1 1.15-6.6L2.3 9.8l6.7-1Z',search:'M17 10.5a6.5 6.5 0 1 1-13 0 6.5 6.5 0 1 1 13 0ZM16 16l5 5',pulse:'M2 12h5l3-9 4 18 3-9h5',more:'M5 12h.1M12 12h.1M19 12h.1',minus:'M5 12h14',square:'M5 5h14v14H5Z',sliders:'M3 7h4m5 0h9M3 17h9m5 0h4M12 7a2.5 2.5 0 1 0-5 0 2.5 2.5 0 1 0 5 0M17 17a2.5 2.5 0 1 0-5 0 2.5 2.5 0 1 0 5 0',mountain:'M2 19 9 6l7 13ZM13 12l3-5 6 12h-6M20 4h.1',game:'M8 6h8q4 0 5 6l1 5q-1 5-6-1H8q-5 6-6 1l1-5q1-6 5-6ZM6 11.5h4M8 9.5v4m7-1h.4m2-2h.4',note:'M5 3h14v18H5ZM8.5 8h7m-7 4h7m-7 4h4',down:'M12 3v12m-5-5 5 5 5-5M4 16v5h16v-5',palette:'M12 3a9 9 0 1 0 0 18c4 0-2-6 4-6 8 0 6-12-4-12ZM7 12h.1M9 8h.1M14 7h.1M17 10h.1',expand:'M4 10V4h6m4 0h6v6m0 4v6h-6m-4 0H4v-6',gear:'M10 2h4l.7 2.8 2.2 1.3 2.8-.8 2 3.5-2.1 2v2.4l2.1 2-2 3.5-2.8-.8-2.2 1.3L14 22h-4l-.7-2.8-2.2-1.3-2.8.8-2-3.5 2.1-2v-2.4l-2.1-2 2-3.5 2.8.8 2.2-1.3ZM15.5 12a3.5 3.5 0 1 0-7 0 3.5 3.5 0 1 0 7 0'}
const logos={
home:'<path fill="var(--a)" d="M15 0C16 6 6 8 10 14 10 10 16 10 18 5 26 17 16 24 10 23 3 22 0 15 5 9c-1 5 1 6 1 6C4 8 12 6 15 0"/>',
github:'<path fill="currentColor" d="M12 .7a11.5 11.5 0 0 0-3.64 22.4c.58.1.79-.25.79-.56v-2.18c-3.2.69-3.87-1.35-3.87-1.35-.52-1.32-1.28-1.67-1.28-1.67-1.04-.71.08-.7.08-.7 1.15.09 1.75 1.19 1.75 1.19 1.03 1.76 2.69 1.25 3.35.96.1-.74.4-1.25.73-1.54-2.56-.29-5.24-1.28-5.24-5.69 0-1.25.45-2.28 1.18-3.08-.12-.29-.51-1.46.11-3.04 0 0 .97-.31 3.17 1.18a11 11 0 0 1 5.76 0c2.2-1.49 3.17-1.18 3.17-1.18.62 1.58.23 2.75.11 3.04a4.43 4.43 0 0 1 1.18 3.08c0 4.42-2.69 5.39-5.25 5.68.41.36.78 1.06.78 2.14v3.16c0 .31.21.67.79.56A11.5 11.5 0 0 0 12 .7"/>',
spotify:'<circle cx="12" cy="12" r="11.6" fill="#1ed760"/><path d="M5 9Q12 6 19 10M6 12.6q6-2.6 12 1M7 16q5-2 10 .6" fill="none" stroke="#101413" stroke-width="1.9" stroke-linecap="round"/>',
instagram:'<defs><linearGradient id="ig" x1="0" x2=".65" y1="1" y2="0"><stop stop-color="#ffcd43"/><stop offset=".54" stop-color="#f83768"/><stop offset="1" stop-color="#b344ea"/></linearGradient></defs><rect width="22" height="22" x="1" y="1" rx="6.5" fill="url(#ig)"/><g stroke="white" stroke-width="1.7" fill="none"><rect x="5" y="5" width="14" height="14" rx="4.5"/><circle cx="12" cy="12" r="3.45"/></g><circle cx="16.5" cy="7.6" r="1" fill="white"/>',
facebook:'<circle cx="12" cy="12" r="11.5" fill="#2484ff"/><path fill="white" d="M10 23.4V14H7v-4h3V8q0-6 7-4v3q-3-.4-3 1.6V10h3l-.6 4H14v9.4Z"/>',
youtube:'<rect x=".6" y="4" width="22.8" height="16" rx="5" fill="#ff1741"/><path d="M10 8.5v7l6-3.5Z" fill="white"/>',
discord:'<path fill="#7e86ff" d="M5 5q2-1 4-1l.5 1q2.5-.5 5 0l.5-1q2 0 4 1 4 5 4 12-2 2-6 3l-1.1-2 2-1q-6 2-12 0l2 1L7 20q-4-1-6-3 0-7 4-12"/><g fill="#181827"><ellipse cx="8.5" cy="12.5" rx="1.8" ry="2.2"/><ellipse cx="15.5" cy="12.5" rx="1.8" ry="2.2"/></g>',
figma:'<path fill="#f24e1e" d="M12 0H8a4 4 0 0 0 0 8h4Z"/><path fill="#ff7262" d="M12 0h4a4 4 0 0 1 0 8h-4Z"/><path fill="#a259ff" d="M12 8H8a4 4 0 0 0 0 8h4Z"/><circle fill="#1abcfe" cx="16" cy="12" r="4"/><path fill="#0acf83" d="M12 16H8a4 4 0 1 0 4 4Z"/>'}
const icon=k=>'<svg viewBox="0 0 24 24" aria-hidden="true">'+(logos[k]||'<path stroke="currentColor" fill="none" stroke-linecap="round" stroke-linejoin="round" stroke-width="'+(k==='more'?3.2:1.7)+'" d="'+paths[k]+'"/>')+'</svg>'
const btn=(k,a,t,c='ico')=>'<button class="'+c+'" data-action="'+a+'" title="'+t+'" aria-label="'+t+'">'+icon(k)+'</button>'


const themes={Ember:['#171619','#ff8250',0],Obsidian:['#101013','#b9beca',0],Frost:['#e7eaf0','#4577d8',202],Midnight:['#0e1628','#76abff',214],Forest:['#10231d','#7ddbb6',122],Lavender:['#251e31','#c09afa',269]}
let theme='Ember',wallpaper,custom=['#171619','#ff8250',0],radius=17
function scene(){
const c=document.createElement('canvas'),w=1920,h=1080,H=774,sx=1355,sy=541;c.width=w;c.height=h
const g=c.getContext('2d');let seed=1879
const r=()=>((seed=Math.imul(seed,1664525)+1013904223>>>0)/4294967296)
const rect=(x,y,a,b,f)=>{g.fillStyle=f;g.fillRect(x,y,a,b)}
function grad(y,y2,stops){let G=g.createLinearGradient(0,y,0,y2);stops.forEach(([p,f])=>G.addColorStop(p,f));return G}
function glow(x,y,r,col){let G=g.createRadialGradient(x,y,0,x,y,r);G.addColorStop(0,col);G.addColorStop(1,'transparent');rect(x-r,y-r,2*r,2*r,G)}
function shape(pts,f){g.fillStyle=f;g.beginPath();for(const [x,y] of pts)g.lineTo(x,y);g.closePath();g.fill()}
rect(0,0,w,h,grad(0,H,[[0,'#111527'],[.27,'#37304b'],[.53,'#96505d'],[.72,'#fd8055'],[.89,'#ffb572'],[1,'#ffc983']]))
for(let i=0;i<950;i++){let x=r()*w,y=r()*475,l=r()**5*2+.45;g.globalAlpha=r()*(1-y/475);rect(x,y,l,l,'#ffe8ce')}
g.globalAlpha=1
glow(sx,sy,650,'#ff854bf0');glow(sx,sy,280,'#ffba57');glow(sx,sy,128,'#ffe193')
g.fillStyle=grad(sy-78,sy+78,[[0,'#fff5cf'],[1,'#ffc774']]);g.beginPath();g.arc(sx,sy,80,0,Math.PI*2);g.fill()
for(let i=0;i<104;i++){let x=r()*w,y=300+r()*318,l=r()**2*380;g.globalAlpha=.035+r()*.10;shape([[x,y],[x+l*.55,y-r()*6],[x+l,y-3],[x+l*.54,y+2]],'#ffccb5')}
g.globalAlpha=1
function tree(x,y,t,f){
let p=[[x,y-t]]
for(let i=1;i<=11;i++){let q=i/11;p.push([x-t*q*(.08+r()*.11),y-t+q*t*.91],[x-t*q*.05,y-t+q*t*.85])}
p.push([x-1,y],[x+1,y])
for(let i=11;i>0;i--){let q=i/11;p.push([x+t*q*(.07+r()*.1),y-t+q*t*.91],[x+t*q*.05,y-t+q*t*.8])}
shape(p,f)}
function ridge(points,f,a=1,t=0){
let pts=[]
function mid(x,y,X,Y,k){if(X-x<3){pts.push([x,y]);return}
let q=.38+r()*.24,m=x+(X-x)*q,n=y+(Y-y)*q+(r()-.5)*k;mid(x,y,m,n,k*.62);mid(m,n,X,Y,k*.62)}
for(let i=1;i<points.length;i++)mid(...points[i-1],...points[i],a*46)
let b=points.at(-1);shape([...pts,b,[b[0],h],[pts[0][0],h]],f)
if(t)for(let [x,y] of pts)tree(x,y+4,4+(r()**3*.8+.24)*t,f)
}
ridge([[0,329],[329,488],[438,463],[764,625],[973,565],[1080,581],[1230,514],[1368,597],[1660,450],[1920,500]],'#c76459')
ridge([[0,415],[400,559],[645,519],[789,584],[927,674],[1260,606],[1450,650],[1770,490],[1920,390]],'#9e4853')
ridge([[0,376],[400,560],[588,624],[759,609],[1040,692],[1330,663],[1500,607],[1690,560],[1920,459]],'#70374b',.75,8)
ridge([[0,490],[400,616],[565,669],[683,644],[955,729],[1213,741],[1495,679],[1740,600],[1920,625]],'#46273f',.55,13)
ridge([[0,580],[460,670],[680,725],[1030,782],[1260,772],[1420,740],[1650,668],[1920,552]],'#2d2034',.3,19)
rect(0,H,w,h-H,grad(H,h,[[0,'#ed885e'],[.25,'#ae5359'],[1,'#37223f']]))
for(let y=H;y<h;y++){
let d=(y-H)/(h-H),m=d*1.6,dx=(r()-.5)*35*d
g.globalAlpha=.68-d*.32;g.drawImage(c,0,H-1-Math.floor((y-H)*.89),w,1,dx,y,w,1)
for(let j=0;j<23;j++){let x=r()*w;g.globalAlpha=r()*.27;rect(x,y,r()*(36+m*64),1+d*2,(r()>.6?'#ffaf79':'#2d1935'))}
g.globalAlpha=r()*.72;rect(sx-(r()*.6+.4)*(36+105*d),y,r()*150+47*d,1,'#ffb767')}
g.globalAlpha=1
ridge([[0,437],[225,600],[462,694],[615,733],[915,784],[0,792]],'#1c172a',.45,38)
ridge([[1920,476],[1830,593],[1680,677],[1500,780],[1920,792]],'#191628',.4,36)
ridge([[0,542],[360,752],[668,842],[827,868],[314,904],[0,938]],'#110f1d',.5,48)
ridge([[1920,595],[1730,774],[1510,832],[1300,866],[1920,905]],'#131220',.42,41)
for(let i=0;i<80;i++){let x=r()*403;tree(x,745+x*.24,40+r()**2*(360-x*.72),'#110f1d');tree(w-x,803+x*.16,44+r()**2*(340-x*.82),'#131220')}
ridge([[0,702],[306,858],[639,997],[990,1100],[1350,1040],[1710,895],[1920,775]],'#0b0c15',.7,68)
for(let i=0;i<50;i++){let x=r()*340;tree(x,990+x*.14,100+r()**1.4*(490-x),'#0b0c15');tree(w-x,1020,100+r()**1.2*(390-x),'#0b0c15')}
for(let i=0;i<8;i++){let x=395+r()*214,y=364+r()*80,b=4+r()*10;shape([[x-b,y-b*.34],[x-b*.4,y-b*.33],[x,y],[x+b*.4,y-b*.45],[x+b,y-b*.66],[x+b*.3,y-b*.27],[x,y+b*.22]],'#312036')}
let img=g.getImageData(0,0,w,h),pix=img.data
for(let i=0;i<pix.length;i+=4){let n=(r()-.5)*8;pix[i]+=n;pix[i+1]+=n;pix[i+2]+=n}
g.putImageData(img,0,0);return c.toDataURL('image/jpeg',.94)}
try { wallpaper=scene() } catch { wallpaper='data:,' }
const titles={home:'New tab',github:'GitHub',note:'Notes',instagram:'Instagram',spotify:'Spotify',facebook:'Facebook',discord:'Discord',figma:'Figma',youtube:'YouTube',game:'Scorch Rush',search:'Search'}
const apps=['instagram','spotify','facebook','discord','youtube','github','figma','note','game']
let shortcuts=['github','youtube','spotify','discord','figma'],pins=apps.slice(0,4),bookmarks=[],notes='',id=0,side=true,panel='',menu='',split=false,ratio=50,shield=true,ad=true,tracker=true,clock=true,showMeter=true
const make=key=>({id:++id,hist:[{key}],n:0})
let tabs=[],left,right,active
const current=t=>t.hist[t.n],key=t=>current(t).key
const esc=s=>String(s).replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;').replaceAll('"','&quot;')
const act=(a,label,cl='soft')=>'<button class="'+cl+'" data-action="'+a+'">'+label+'</button>'
const line=(a,k,label)=>act(a,icon(k)+label,'line')
const popup=by('popup')
let timeout
function toast(s){let t=$('.toast');t.textContent=s;t.hidden=false;clearTimeout(timeout);timeout=setTimeout(()=>t.hidden=true,2500)}
function setTheme(n){
theme=n;let [bg,a,h]=themes[n]||custom
let lum=[1,3,5].map(i=>parseInt(bg.slice(i,i+2),16)),light=lum[0]*.3+lum[1]*.59+lum[2]*.11>145
for(let [k,v] of Object.entries({bg,a,fg:light?'#191924':'#f5f4f8',radius:radius+'px'}))document.body.style.setProperty('--'+k,v)
$$('.wall,.appart img').forEach(e=>e.style.filter=n==='Obsidian'?'grayscale(1)':'hue-rotate('+h+'deg)')
}
function drawChrome(){
$('.word').innerHTML=icon('home')+'SCORCH'
by('sidebtn').innerHTML=btn('panel','side','Toggle sidebar')
by('new').innerHTML=btn('plus','new','New tab')
by('top').innerHTML=(showMeter?act('monitor',icon('pulse')+'<span>Tabs · '+tabs.length+'</span>','meter'):'')+btn('palette','theme','Themes')+'<div class="flex window"><div class="sep"></div>'+btn('minus','min','Minimize')+btn('square','full','Maximize or restore')+btn('close','end','Close window')+'</div>'
$('.meter')?.setAttribute('title','Tab manager')
$('.tabs').innerHTML=tabs.map(t=>'<div role="button" tabindex="0" title="'+titles[key(t)]+'" data-action="tab-'+t.id+'" class="tab '+(t===active?'on':split&&(t===left||t===right)?'other':'')+'">'+icon(key(t))+'<span>'+titles[key(t)]+'</span>'+btn('close','close-'+t.id,'Close '+titles[key(t)])+'</div>').join('')
$('.tab.on')?.scrollIntoView({inline:'nearest',block:'nearest'})
const k=key(active)
$('nav').innerHTML=btn('back','back','Back')+btn('next','next','Forward','ico optional')+btn('reload','reload','Reload')+'<form class="address">'+icon('search')+'<input aria-label="Address bar" placeholder="Search or enter address" autocomplete="off" value="'+(k==='home'?'':k==='search'?esc(current(active).q):'scorch://'+k)+'">'+btn('star','star','Bookmark this page',bookmarks.includes(bookmark(active))?'ico accent':'ico')+'</form>'+btn('shield','shield','Scorch Shield',shield?'ico accent':'ico')+btn('split','split',split?'Exit split view':'Split view',split?'ico sel':'ico')+
    btn('down','downloader','Downloads')+btn('print','print','Print tab','ico optional')+btn('more','menu','Settings and more')
$$('.address button').forEach(b=>b.type='button')
$('[data-action=back]').disabled=!active.n;$('[data-action=next]').disabled=active.n>=active.hist.length-1
$('main').classList.toggle('hide',!side)
$('aside').innerHTML=btn('home','home','New tab page','ico mini')+'<hr>'+pins.map(k=>btn(k,'pin-'+k,titles[k],panel===k?'ico sel':'ico')).join('')+btn('plus','pins','Edit sidebar','ico mini')+'<div class="grow"></div>'+btn('game','game','Scorch Rush')+btn('star','bookmarks','Bookmarks','ico mini')+btn('gear','menu','Settings','ico mini')
}
function tick(){
const d=new Date()
$$('.time').forEach(e=>e.textContent=d.toLocaleTimeString('en-GB',{hour:'2-digit',minute:'2-digit'}))
$$('.date').forEach(e=>e.textContent=d.toLocaleDateString('en-US',{weekday:'long',month:'long',day:'numeric'}))
}
setInterval(tick,5000)
function content(k,q='',small=false){
if(k==='home')return '<img class="wall" alt="" draggable="false"><div class="home">'+(clock?'<div class="time"></div><div class="date"></div>':'')+'<form class="search">'+icon('search')+'<input aria-label="Search" placeholder="Search or enter address" autocomplete="off"><button class="ico" aria-label="Go">'+icon('next')+'</button></form><div class="launch">'+shortcuts.map(s=>btn(s,'go-'+s,titles[s],'shortcut')).join('')+btn('plus','shortcuts','Edit shortcuts','shortcut')+'</div></div><div class="caption flex">'+icon('mountain')+'Ember Lake</div>'+act('theme',icon('sliders')+'<span>Customize</span>','corner glass')
let body='<div class="content"><div class="brand">'+icon(k)+titles[k]+'</div>'
if(k==='reader')return article()
if(k==='note')body+='<h1>Scratchpad</h1><textarea placeholder="Write a note here…" aria-label="Notes">'+esc(notes)+'</textarea>'
else if(k==='game')body+='<h1>Scorch Rush</h1><canvas class="game" width="800" height="400"></canvas><p>Tap to jump over the rocks. Press Space on desktop.</p>'+act('play','Start run','primary')
else if(k==='web'||sites[k])body='<div class="surface">'
return body+'</div>'
}
function render(){
drawChrome()
by('drawer').hidden=!panel
by('drawer').innerHTML=panel?'<div class="row" style="padding:9px 10px 0">'+btn('expand','openPanel','Open in tab')+'<span class="siteName">'+titles[panel]+'</span>'+btn('close','drawer','Close sidebar panel')+'</div><div class="surface"></div>':''
const pane=t=>'<section data-id="'+t.id+'" class="page '+(split&&active===t?'active':'')+'">'+wrap(t)+'</section>'
by('views').className=split?'split':''
by('views').innerHTML=pane(left)+(split?'<div class="grip" title="Resize panes"></div>'+pane(right):'')
$$('.wall,.appart img').forEach(img=>img.src=wallpaper)
$$('.game').forEach(game)
resize();setTheme(theme);tick();extras()
}
function resize(){schedule();if(split)$$('.page').forEach((e,i)=>e.style.flex=i?100-ratio:ratio)}
function focusTab(t){
if(!t)return
if(!split)left=t;else if(t!==left&&t!==right){if(active===left)left=t;else right=t}
active=t;render()
}
function go(k,q=''){
    // Servo owns history between consecutive websites. The shell tracks
    // transitions to and from internal pages, which have no live WebView.
    const replaceSite = href(active) && (k==='web' || sites[k])
    active.rev=(active.rev||0)+1
    active.title=''
    active.back=active.next=active.reader=false
    if(!replaceSite) active.n++
    active.hist.splice(active.n,Infinity,{key:k,q})
    render()
}
function newTab(k='home'){let t=make(k);tabs.push(t);focusTab(t);if(k==='home')focusAddress()}
function closeTab(t){
const i=tabs.indexOf(t);if(i<0)return;tabs.splice(i,1)
if(!tabs.length)tabs.push(make('home'))
if(split&&(t===left||t===right)){split=false;active=t===left?right:left}
if(active===t)active=tabs[Math.min(i,tabs.length-1)]
left=split?left:active;render()
}
function selectPane(p){if(!p)return;active=tabs.find(t=>t.id===+p.dataset.id);$$('.page').forEach(e=>e.classList.toggle('active',split&&e===p));drawChrome();modeUI();persist()}



function toggle(k,t,b){return '<div class="row settings">'+t+'<button data-action="'+k+'" class="switch" role="switch" aria-checked="'+b+'" aria-label="'+t+'"></button></div>'}
function pop(m){
schedule()
if(menu==='welcome'&&m!=='welcome')writeData('asked',true)
if(m!=='shortkeys')recordKey=''
let scroll=menu===m?popup.scrollTop:0
popup.classList.toggle('wide',m==='monitor'||m==='commands')
popup.classList.toggle('center',m==='welcome'||m==='commands')
menu=m;popup.hidden=!m;if(!m)return
if(buildPanel(m)){popup.scrollTop=scroll;return}
let title='',body=''
if(m==='theme'){
title='Appearance'
body='<div class="choices">'+Object.entries({...themes,Custom:custom}).map(([name,[bg,a,h]])=>act('theme-'+name,'<i style="background:linear-gradient(140deg,'+bg+' 47%,'+a+' 48%)"></i>'+name,'swatch '+(theme===name?'selected':''))).join('')+'</div>'
body+='<div class="row settings">Custom colours <label>Frame <input aria-label="Frame color" type="color" id="bg" value="'+custom[0]+'"></label><label>Accent <input aria-label="Accent color" type="color" id="ac" value="'+custom[1]+'"></label></div><label class="row settings">Wallpaper hue<input type="range" id="hue" max="360" value="'+custom[2]+'"></label><label class="row settings">Corner radius<input type="range" id="round" min="0" max="30" value="'+radius+'"></label>'+toggle('clock','Show clock',clock)+toggle('side','Show sidebar',side)+toggle('meter','Show monitor',showMeter)
}
if(m==='import'){title='Import bookmarks';body='<p>Paste one HTTP or HTTPS address per line. Only valid links will be added to this profile.</p><textarea class="field" rows="5" id="importLinks" aria-label="Bookmark URLs"></textarea>'+act('importLinks','Import links','primary')}
if(m==='bookmarks'){title='Bookmarks';body=bookmarks.map((u,i)=>line('saved-'+i,'star',esc(u))).join('')+line('import','down','Import bookmarks')}
if(m==='pins'||m==='shortcuts'){title=m==='pins'?'Sidebar apps':'New tab shortcuts';const list=m==='pins'?pins:shortcuts;body='<p>Choose up to five.</p>'+apps.slice(0,m==='pins'?7:9).map(k=>'<div class="row">'+icon(k)+'<span class="grow">'+titles[k]+'</span><button class="switch" role="switch" aria-label="'+titles[k]+'" aria-checked="'+list.includes(k)+'" data-action="pick-'+k+'"></button></div>').join('<div style="height:15px"></div>')}

popup.innerHTML='<div class="row"><h3>'+title+'</h3>'+btn('close','dismiss','Close panel')+'</div>'+body
}
function action(a,target){
if(hostAction(a,target))return
if(a==='importLinks'){
const before=bookmarks.length
bookmarks=[...new Set(bookmarks.concat(by('importLinks').value.split(/\n/).map(x=>safeAddress(x.trim())).filter(Boolean)))].slice(0,500)
persist();pop('bookmarks');toast((bookmarks.length-before)+' bookmarks added');return
}
if(extraAction(a,target,menu))return
const old=menu;let [cmd,k]=a.split('-')
if(['menu','theme','monitor','shield','bookmarks','pins','shortcuts','import','end','min'].includes(a))return pop(old===a?'':a)
if(cmd==='theme'){setTheme(k);persist();return pop('theme')}
if(cmd==='pick'){let l=old==='pins'?pins:shortcuts;if(l.includes(k))l.splice(l.indexOf(k),1);else if(l.length<5)l.push(k);else return toast('Remove one to add another');if(!pins.includes(panel))panel='';render();return pop(old)}
pop('')
switch(cmd){
case 'tab':return focusTab(tabs.find(t=>t.id===+k))
case 'close':return closeTab(tabs.find(t=>t.id===+k))
case 'new':return newTab()
case 'home':return go('home')
case 'go':if(target.closest('#drawer')){panel='';return newTab(k)}return go(k)
case 'pin':panel=panel===k?'':k;break
case 'drawer':panel='';break
case 'game':return newTab('game')
case 'play':return target.closest('.content').querySelector('canvas').jump()
case 'side':side=!side;panel='';if(old==='theme')pop(old);break
case 'clock':clock=!clock;pop(old);break
case 'meter':showMeter=!showMeter;pop(old);break
case 'ad':ad=!ad;pop(old);break
case 'tracker':tracker=!tracker;pop(old);break
case 'shieldToggle':shield=!shield;pop(old);break


case 'split':if(split){split=false;left=active}else{split=true;left=active;right=tabs.find(t=>t!==left&&key(t)==='note')||tabs.find(t=>t!==left);if(!right){right=make('note');tabs.push(right)}ratio=50}break
case 'back':active.rev=(active.rev||0)+1;active.title='';active.back=active.next=false;active.reader=false;if(active.n)active.n--;break
case 'next':active.rev=(active.rev||0)+1;active.title='';active.back=active.next=false;active.reader=false;if(active.n+1<active.hist.length)active.n++;break
case 'reload':break

default:return
}
render()
}
document.addEventListener('click',e=>{
let b=e.target.closest('[data-action]')
if(b)action(b.dataset.action,b)
else if(!e.target.closest('#popup'))pop('')
})
document.addEventListener('submit',e=>{
e.preventDefault();let q=e.target.querySelector('input').value.trim();if(!q)return
if(e.target.closest('.page'))selectPane(e.target.closest('.page'))
pop('')
const route= /^scorch:\/\/(home|game|note|reader)$/.exec(q)
if(route)return go(route[1])
const dest=resolveAddress(q)
if(!dest){toast('Enter an HTTP or HTTPS address');return}
go('web',dest)
})
document.addEventListener('input',e=>{
let t=e.target
if(t.tagName==='TEXTAREA' && t.closest('.page')){notes=t.value;$$('.page textarea').forEach(x=>{if(t!==x)x.value=notes})}
if(t.id==='round'){radius=+t.value;setTheme(theme);persist()}
if(['bg','ac','hue'].includes(t.id)){custom=[by('bg').value,by('ac').value,+by('hue').value];setTheme('Custom');persist();$$('.swatch').forEach(b=>b.classList.toggle('selected',b.dataset.action==='theme-Custom'));$('.swatch.selected i').style.background='linear-gradient(140deg,'+custom[0]+' 47%,'+custom[1]+' 48%)'}
})
let moving=false
document.addEventListener('focusin',e=>{const p=e.target.closest('.page');if(p&&+p.dataset.id!==active.id)selectPane(p)})
document.addEventListener('pointerdown',e=>{
if(e.target.closest('.grip')){moving=true;e.target.setPointerCapture(e.pointerId);e.preventDefault();return}
let p=e.target.closest('.page');if(p&&+p.dataset.id!==active.id)selectPane(p)
})
document.addEventListener('pointermove',e=>{if(!moving)return;let r=by('views').getBoundingClientRect(),v=innerWidth<=690?(e.clientY-r.y)/r.height:(e.clientX-r.x)/r.width;ratio=Math.max(25,Math.min(75,v*100));resize()})
document.onpointerup=document.onpointercancel=()=>moving=false
document.addEventListener('keydown',e=>{
if(keyboard(e))return
if(e.key==='Escape'){if(menu)pop('');else if(panel){panel='';render()}else if(e.target.matches('.address input')){e.target.blur();updateLabels()}return}
if((e.key==='Enter'||e.key===' ')&&e.target.matches('.tab')){e.preventDefault();e.target.click();return}
if((e.ctrlKey||e.metaKey)&&e.key==='l'){e.preventDefault();focusAddress()}
if(e.code==='Space'&&!e.target.closest('input,textarea,button,select,.tab')&&key(active)==='game'){e.preventDefault();$('.page[data-id="'+active.id+'"] canvas').jump()}
})
function game(c){
const g=c.getContext('2d'),button=c.parentElement.querySelector('button');let y=0,v=0,x=800,score=0,run=false,prev=0
function draw(){
g.fillStyle='#1a1625';g.fillRect(0,0,800,400)
for(let i=0;i<6;i++){g.fillStyle='#432339';g.beginPath();g.moveTo(i*190-150,310);g.lineTo(i*190,115+Math.sin(i)*52);g.lineTo(i*190+140,310);g.fill()}
g.fillStyle='#ff7b45';g.fillRect(0,310,800,5);g.fillStyle='#a64d4d';g.fillRect(x,256,37,54)
g.fillStyle='#ffa238';g.beginPath();g.arc(118,288-y,22,0,7);g.fill();g.beginPath();g.moveTo(98,293-y);g.lineTo(64,265-y);g.lineTo(118,267-y);g.fill();g.fillStyle='white';g.fillRect(125,280-y,6,6);g.font='bold 25px Manrope';g.fillText('Score  '+score,27,40)
}
function frame(t){if(!c.isConnected)return;let dt=Math.min((t-prev)/1000,.033);prev=t;x-=(360+Math.min(300,score*14))*dt;v-=1730*dt;y=Math.max(0,y+v*dt);if(x<136&&x+37>99&&y<51){run=false;button.textContent='Try again';return}if(x< -40){x=810+Math.random()*280;score++}draw();requestAnimationFrame(frame)}
c.jump=()=>{if(!run){run=true;x=760;y=v=score=0;button.textContent='Jump';prev=performance.now();requestAnimationFrame(frame)}else if(!y)v=725};c.onclick=c.jump;draw()
}
Object.assign(paths,{print:'M6 8V3h12v5M6 17H3V8h18v9h-3M6 14h12v7H6zM17 11h1',reader:'M12 6Q6 3 2 5v14q5-2 10 1 5-3 10-1V5q-5-2-10 1v14',person:'M16 8a4 4 0 1 1-8 0 4 4 0 1 1 8 0M4 21v-2q0-5 8-5t8 5v2',volume:'M3 9h4l5-5v16l-5-5H3zM16 8q4 4 0 8M19 5q7 7 0 14',pin:'M8 3h8v7l3 4H5l3-4zM12 14v7',dev:'M7 7l-5 5 5 5M17 7l5 5-5 5M14 3l-4 18',timer:'M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0M12 6v6l4 3'})
titles.reader='Reading list'
const engines={g:'Google',d:'DuckDuckGo',b:'Bing',w:'Wikipedia',y:'YouTube'}
const profileNames=['Personal','Work','Gaming'],space='scorch.design.v2.',sessions={}
let profile='Personal',storeOK=true,recordKey='',previous='',lastTick=performance.now(),scaled=null,downloadTime=performance.now()
function defaults(name){
return {gaming:name==='Gaming',hotspot:false,privateCookies:true,autoFill:false,passwords:false,dev:false,spoilers:'Scorch Rush',hideSpoilers:true,large:false,reduce:matchMedia('(prefers-reduced-motion: reduce)').matches,screen:false,elapsed:0,engine:'g',font:'Manrope',spacing:'1.8',paper:'Sepia',sites:{},restore:true,
keys:{commands:'Ctrl+K',print:'Ctrl+P',downloader:'Ctrl+J',mute:'Ctrl+M',gaming:'Alt+G',reader:'Alt+R'},
theme:name==='Gaming'?'Midnight':name==='Work'?'Forest':'Ember'}
}
let prefs=defaults(profile)
const siteKey=()=>key(active),privateMode=()=>profile==='Incognito'

function persist(){
if(privateMode())return
const layout=tabs.map(t=>({name:key(t),url:href(t),pinned:!!t.pinned,volume:t.volume??100}))
Object.assign(prefs,{bookmarks,shortcuts,pins,theme,custom,radius,side,showMeter,clock,shield,ad,tracker,layout:prefs.restore?layout:layout.filter(t=>t.pinned),focus:tabs.indexOf(active)})
writeData(profile,prefs)
}
function switchProfile(name){
if(name===profile)return
persist()
if(!privateMode())sessions[profile]={tabs,active,notes,prefs}
previous=privateMode()?previous:profile;loadProfile(name);pop('');render()
}
function loadProfile(name){
profile=name
let old=sessions[name]
prefs=old?.prefs||Object.assign(defaults(name),privateMode()?{}:readData(name))
let layout=prefs.layout
tabs=old?.tabs||(layout?.length?layout.filter(t=>Object.hasOwn(titles,t.name)).map(t=>({...make(t.name),hist:[{key:t.name,q:t.url||''}],pinned:t.pinned,volume:t.volume})):[make('home'),...(!privateMode()?[make('github'),make('note')]:[])])
if(!tabs.length)tabs.push(make('home'))
active=old?.active||tabs[prefs.focus]||tabs[0];left=active;right=null;split=false;panel='';notes=old?.notes||'';ratio=50
bookmarks=prefs.bookmarks||[];shortcuts=prefs.shortcuts||['github','youtube','spotify','discord','figma'];pins=prefs.pins||apps.slice(0,4)
theme=prefs.theme;custom=prefs.custom||['#171619','#ff8250',0];radius=prefs.radius??17
side=prefs.side??true;showMeter=prefs.showMeter??true;clock=prefs.clock??true;shield=prefs.shield??true;ad=prefs.ad??true;tracker=prefs.tracker??true
lastTick=downloadTime=performance.now()
}
function modeUI(){
updateLabels();schedule()
for(let c of ['large','reduce','gaming'])document.body.classList.toggle(c,prefs[c])
document.body.classList.toggle('private',privateMode())
if(privateMode())$('.word').textContent='INCOGNITO'
by('top').insertAdjacentHTML('afterbegin',btn('game','gaming','Gaming Mode',prefs.gaming?'ico sel':'ico'))
by('top').insertAdjacentHTML('beforeend',act('profiles',profile[0],'avatar'))
$('.avatar').setAttribute('aria-label','Profiles · '+profile);$('.avatar').title=profile
$$('.tab').forEach((el,i)=>{if(tabs[i].pinned)el.querySelector('button').outerHTML=btn('pin','pinTab-'+tabs[i].id,'Unpin','accent')})
$('.address input').placeholder='Search '+engines[prefs.engine]+' or enter address'
}
function extras(){
modeUI()
$$('.search input').forEach(e=>e.placeholder='Search '+engines[prefs.engine]+' or enter address')
if(scaled)scaled.disconnect()
if(typeof ResizeObserver==='undefined'){persist();return}
scaled=new ResizeObserver(entries=>{for(const {target:e} of entries){let d=e.firstChild;schedule();d.style.transform='translate(-50%,-50%) scale('+Math.min(1,(e.clientWidth-20)/d.offsetWidth,(e.clientHeight-20)/d.offsetHeight)+')'}})
$$('.deviceHolder').forEach(e=>scaled.observe(e))
persist()
}
function wrap(t){
let contentHTML=t.reader&&!href(t)?article():content(key(t),current(t).q||'')
let d=t.view
return d&&prefs.dev?'<div class="deviceHolder"><div class="device" style="width:'+Number(d.w)+'px;height:'+Number(d.h)+'px">'+contentHTML+'</div></div>':contentHTML
}
function article(){
let [background,ink]={Sepia:['#f6ecd7','#302820'],Light:['#fff','#151515'],Dark:['#1c1c21','#e7e6ed']}[prefs.paper]
return '<article class="content reader" style="--paper:'+background+';--ink:'+ink+';font-family:'+prefs.font+';line-height:'+prefs.spacing+'">'+act('reader','Reading preferences')+'<h1>After sunset at Ember Lake</h1><p>The last strip of daylight often stays on the water long after the trees have gone dark. At Ember Lake, a small bend in the trail gives you a clear view across the valley.</p><p>Follow the shoreline past the two tallest pines. Look west for the ridge reflected in the water. When the breeze drops, even the gaps between the trees appear in the reflection.</p><p>Stay until the first stars come out. The trail leads back through the woods to a clearing with a view of the northern sky.</p>'+act('leaveReader','Exit reader')+'</article>'
}
let controls={gaming:'Gaming Mode',hotspot:'Hotspot data saver',autoFill:'Autofill',passwords:'Offer to save passwords',privateCookies:'Block third-party tracking cookies',large:'Larger text',reduce:'Reduced motion',screen:'Track screen time',restore:'Restore open tabs',dev:'Developer mode',hideSpoilers:'Hide matching posts'}
const pref=k=>toggle('pref-'+k,controls[k],prefs[k])
const drop=(id,label,opts,value)=>'<label class="settings row">'+label+'<select data-setting="'+id+'">'+Object.entries(opts).map(([k,v])=>'<option value="'+esc(k)+'" '+(k==value?'selected':'')+'>'+esc(v)+'</option>').join('')+'</select></label>'
const options=(...values)=>Object.fromEntries(values.map(x=>[x,x]))
const destinations={commands:['search','Command bar'],profiles:['person','Profiles'],gaming:['game','Gaming Mode'],downloader:['down','Downloads'],monitor:['pulse','Task manager'],shield:['shield','Privacy'],tabtools:['volume','Tab controls'],theme:['palette','Appearance'],reader:['reader','Reader'],device:['dev','Developer'],screen:['timer','Screen time'],searches:['search','Search engines'],shortkeys:['sliders','Shortcuts'],access:['gear','Accessibility'],spoiler:['shield','Spoiler shield'],permissions:['shield','Site permissions'],vault:['person','Autofill and passwords'],bookmarks:['star','Bookmarks'],import:['down','Import browser data']}
const actions={print:['print','Print'],mute:['volume','Mute or unmute tab'],clearSite:['close','Clear site data'],incognito:['person','Incognito'],pinTab:['pin','Pin or unpin tab'],split:['split','Split view'],game:['game','Play Scorch Rush'],full:['expand','Maximize or restore'],new:['plus','New tab']}
const shortcutName=k=>(destinations[k]||actions[k])[1]
const links=names=>names.split(' ').map(k=>line(k,...(destinations[k]||actions[k]))).join('')
const pageLinks=()=>'<div class="tiles">'+links('gaming profiles downloader tabtools monitor reader')+'</div>'
function commandList(q=''){
return Object.keys({...destinations,...actions}).filter(k=>k!=='commands'&&(shortcutName(k)+' '+k).toLowerCase().includes(q.toLowerCase())).map(k=>line(k,(destinations[k]||actions[k])[0],shortcutName(k)+(prefs.keys[k]?'<span class="key">'+esc(prefs.keys[k])+'</span>':''))).join('')||'<p>No matching actions</p>'
}
function elapsed(){const t=Math.floor(prefs.elapsed/1000);return Math.floor(t/3600)+'h '+Math.floor(t/60)%60+'m '+t%60+'s'}
function updateTime(){
let now=performance.now()
if(prefs.screen&&!privateMode()&&document.visibilityState==='visible'&&window.scorchFocused!==false)prefs.elapsed+=Math.min(1500,now-lastTick)
lastTick=now
if(by('timeSpent'))by('timeSpent').textContent=elapsed()
}
setInterval(updateTime,500)
setInterval(()=>{if(prefs.screen)persist()},5000)
window.addEventListener('pagehide',()=>{updateTime();persist()})
function deviceFields(){let d=active.view||{w:390,h:844}
return '<div class="tiles">'+[['390x844','iPhone'],['360x800','Android'],['768x1024','Tablet']].map(([v,n])=>act('size-'+v,icon('dev')+n,'')).join('')+'</div><div class="row"><input class="field" id="width" type="number" min="240" max="3840" aria-label="Width" value="'+d.w+'"> × <input class="field" id="height" type="number" min="240" max="3840" aria-label="Height" value="'+d.h+'">'+act('dimensions','Apply','primary')+'</div><div class="row">'+act('rotate','Rotate')+act('resetView','Reset')+'</div><p>CSS viewport preview in pixels. This does not emulate Safari or phone hardware.</p>'
}
function buildPanel(m){
let title=destinations[m]?.[1],body=''
switch(m){
case 'menu':title='Scorch';body=line('commands','search','Find an action <span class="key">'+esc(prefs.keys.commands)+'</span>')+pageLinks()+links('split print incognito bookmarks theme shield searches device')+line('settings','gear','All settings')+line('close-'+active.id,'close','Close current tab')+'<p>Experimental desktop · '+(storeOK?'Settings stay in this browser when storage is available.':'Settings last for this session.')+'</p>';break
case 'settings':title='Settings';body='<h4>General</h4>'+links('profiles theme searches shortkeys access import')+pref('restore')+'<h4>Privacy and sites</h4>'+links('shield permissions vault screen spoiler')+'<h4>Tools</h4>'+links('gaming monitor downloader device reader full game')+'<p>Manrope · SIL Open Font License 1.1</p>';break
case 'welcome':title='Track screen time?';body='<p>Scorch measures your time in the focused window. The total stays in your personal profile.</p><div class="row">'+act('decline','Keep off')+act('accept','Enable','primary')+'</div><p>Change this later in Settings → Screen time.</p>';break
case 'profiles':body='<p>Each profile has separate tabs, bookmarks and settings.</p>'+[...profileNames,'Incognito'].map(n=>act('profile-'+n,icon('person')+'<span class="grow" style="text-align:left">'+n+'</span>'+(n===profile?'<b>Active</b>':''),'choice '+(n===profile?'picked':''))).join('')+'<p>Site cookies are shared. Incognito is unavailable until network sessions are isolated.</p>';break
case 'commands':body='<input id="command" class="command" placeholder="Find a command…" aria-label="Find a command"><div id="results">'+commandList()+'</div>';break
case 'gaming':body=pref('gaming')+'<div class="chip"><b>'+(prefs.gaming?'Gaming Mode on':'Gaming Mode off')+'</b><p>Pause background HTML audio and video when you switch tabs.</p>'+line('game','game','Play Scorch Rush')+'</div>'+pref('hotspot')+'<p>Disable media autoplay and preload on loaded pages.</p>'+links('spoiler monitor');break
case 'monitor':body='<p>Open tabs · CPU, RAM and network counters are unavailable.</p>'+tabs.map(t=>line('manage-'+t.id,key(t),esc(label(t)))).join('')+toggle('meter','Show in toolbar',showMeter);break
case 'tabtools':body='<p>Active tab · '+esc(label(active))+'</p><label class="row">Volume <input id="vol" type="range" value="'+(active.volume??100)+'" min="0" max="100"><b id="percent">'+(active.volume??100)+'%</b></label><p>Applies to HTML audio and video.</p>'+line('mute','volume',active.volume===0?'Unmute tab':'Mute tab')+line('pinTab','pin',active.pinned?'Unpin tab':'Pin tab')+links('print split')+pref('restore')+'<h4>Open tabs</h4>'+tabs.map(t=>line('tab-'+t.id,key(t),esc(label(t))+(t.pinned?' · Pinned':''))).join('');break
case 'shield':body='<p>Blocks requests to a small list of known ad and tracker domains. Cookie filtering is unavailable.</p>'+toggle('shieldToggle','Scorch Shield',shield)+(shield?toggle('ad','Block known ad domains',ad)+toggle('tracker','Block known trackers',tracker):'')+links('permissions spoiler');break
case 'permissions':body='<p>Website permissions are denied in this build. Clearing cookies and local and session storage applies to the whole site across profiles.</p>'+(href(active)?act('clearSite','Clear site data · '+esc(new URL(href(active)).hostname)):'')+['Camera','Microphone','Location','Notifications','Clipboard'].map(n=>'<div class="row settings">'+n+'<b>Blocked</b></div>').join('');break
case 'vault':body='<p>Autofill and password storage are disabled until secure storage is connected.</p>';break
case 'screen':body=privateMode()?'<p>Screen time is off in Incognito.</p>':pref('screen')+'<div class="chip"><p>Focused time · '+profile+'</p><h2 id="timeSpent">'+elapsed()+'</h2>'+act('resetClock','Clear total')+'</div>';break
case 'downloader':body='<p>Downloads are unavailable in this experimental build.</p>';break
case 'device':body=pref('dev')+(prefs.dev?deviceFields()+toggle('cameraTest','Virtual camera preview',!!active.testPattern)+(active.testPattern?'<div class="colorbars" role="img" aria-label="Camera color bars"></div><p>Test pattern only. No camera hardware or system driver is used.</p>':''):'<p>Enable to test the active tab at different viewport sizes.</p>');break
case 'reader':body='<p>Show article text with fewer distractions.</p>'+act(active.reader?'leaveReader':'enterReader',active.reader?'Exit reader':'Open reader','primary')+drop('font','Font',options('Manrope','serif','monospace'),prefs.font)+drop('spacing','Line spacing',options('1.4','1.8','2.2'),prefs.spacing)+drop('paper','Background',options('Sepia','Light','Dark'),prefs.paper);break
case 'searches':body=drop('engine','Default engine',engines,prefs.engine)+'<p>Use a shortcut before your search. Try !w Saturn. The shortcut overrides your default engine for one search.</p>'+Object.entries(engines).map(([s,n])=>'<div class="row settings">'+n+'<span class="key">!'+s+'</span></div>').join('');break
case 'shortkeys':body='<p>Select a shortcut, then press Ctrl or Alt and a letter. Add Shift if needed.</p>'+Object.keys(prefs.keys).map(k=>'<div class="row settings">'+shortcutName(k)+act('record-'+k,recordKey===k?'Press keys…':esc(prefs.keys[k]),'key')+'</div>').join('')+act('resetKeys','Reset shortcuts');break
case 'access':body=pref('large')+pref('reduce')+'<p>Use Tab and Shift + Tab to move between controls, Enter to select and Escape to close a panel.</p>'+links('shortkeys');break
case 'spoiler':body=pref('hideSpoilers')+'<label>Game titles or keywords<input id="words" class="field" placeholder="Separate with commas" value="'+esc(prefs.spoilers)+'"></label><p>Matches stay hidden until you reveal them. Works on article and post elements.</p>';break
default:return false
}
popup.innerHTML='<div class="row">'+(m!=='welcome'&&m!=='menu'&&m!=='commands'?btn('back',m==='settings'?'menu':'settings','Back to settings'):'')+'<h3>'+title+'</h3>'+btn('close',m==='welcome'?'decline':'dismiss','Close panel')+'</div>'+body
if(m==='commands')by('command').focus()

return true
}
function extraAction(a,target,old){
let [cmd,k]=a.split('-')
if(Object.hasOwn(destinations,a)||['settings','menu','welcome'].includes(a)){
if(['theme','import','bookmarks'].includes(a))return false
pop(old===a?'':a);return true
}
let refresh=true,back=old
switch(cmd){
case 'accept':case 'decline':prefs.screen=a==='accept';lastTick=performance.now();writeData('asked',true);back='';break
case 'incognito':switchProfile(privateMode()?previous||'Personal':'Incognito');return true
case 'profile':switchProfile(k);pop('');return true
case 'pref':if(k==='screen')updateTime();prefs[k]=!prefs[k];if(k==='dev'&&!prefs.dev)tabs.forEach(t=>{delete t.view;delete t.testPattern});break


case 'resetClock':prefs.elapsed=0;lastTick=performance.now();break
case 'record':recordKey=k;pop('shortkeys');return true
case 'resetKeys':prefs.keys=defaults(profile).keys;recordKey='';break

case 'pinTab':{let t=k?tabs.find(x=>x.id===+k):active;t.pinned=!t.pinned;tabs.sort((a,b)=>Number(!!b.pinned)-Number(!!a.pinned));back='';break}
case 'manage':focusTab(tabs.find(t=>t.id===+k));back='tabtools';break
case 'mute':if(active.volume===0)active.volume=active.beforeMute||100;else{active.beforeMute=active.volume??100;active.volume=0}toast(active.volume?'Tab unmuted':'Tab muted');if(old!=='tabtools')back='';break
case 'size':{let [w,h]=k.split('x').map(Number);active.view={w,h};break}
case 'dimensions':case 'rotate':{let w=Number(by('width').value),h=Number(by('height').value);if(![w,h].every(n=>Number.isInteger(n)&&n>=240&&n<=3840)){toast('Enter 240 to 3840 pixels');return true}active.view=a==='rotate'?{w:h,h:w}:{w,h};break}
case 'cameraTest':active.testPattern=!active.testPattern;break
case 'resetView':delete active.view;break
case 'enterReader':case 'leaveReader':active.reader=a==='enterReader';back='';break
default:return false
}
if(refresh)render();else persist()
pop(back==='commands'?'':back)
return true
}
document.addEventListener('change',e=>{
let el=e.target,k=el.dataset.setting
if(!k)return
prefs[k]=el.value
render();pop(menu)
})
document.addEventListener('input',e=>{
let t=e.target
if(t.id==='command'){by('results').innerHTML=commandList(t.value);schedule()}
if(t.id==='words'){schedule();prefs.spoilers=t.value;render()}
if(t.id==='vol'){schedule();active.volume=+t.value;let b=popup.querySelector('[data-action=mute]');if(b)b.innerHTML=icon('volume')+(active.volume?'Mute tab':'Unmute tab');by('percent').textContent=t.value+'%';persist()}
})
function keyboard(e){
if(e.key==='Escape'){recordKey='';return false}
if(['Shift','Alt','Control','Meta'].includes(e.key))return false
let combo=[e.ctrlKey||e.metaKey?'Ctrl':'',e.altKey?'Alt':'',e.shiftKey?'Shift':'',e.key.toUpperCase()].filter(Boolean).join('+')
if(recordKey){
e.preventDefault()
if(!(e.ctrlKey||e.altKey||e.metaKey)||!/^[a-z]$/i.test(e.key)||['Ctrl+L','Ctrl+T','Ctrl+W','Ctrl+R'].includes(combo)||Object.entries(prefs.keys).some(([k,v])=>k!==recordKey&&v===combo)){toast('Choose an unused combination with a modifier and a letter');return true}
prefs.keys[recordKey]=combo;recordKey='';persist();pop('shortkeys');return true
}
if(menu==='commands' && ['ArrowDown','ArrowUp','Enter'].includes(e.key)){
    const results=$$('#results button')
    const index=results.indexOf(e.target)
    e.preventDefault()
    if(e.key==='Enter') (results[index]||results[0])?.click()
    else if(e.key==='ArrowUp') (index<0?results.at(-1):results[index-1]||by('command'))?.focus()
    else (results[index+1]||by('command')).focus()
    return true
}
const keyName=Object.keys(prefs.keys).find(k=>prefs.keys[k]===combo)
if(keyName){e.preventDefault();if(!e.repeat)action(keyName);return true}
return false
}
document.addEventListener('auxclick',e=>{
    const tab=e.target.closest('.tab')
    if(e.button===1&&tab){e.preventDefault();action('close-'+tab.dataset.action.slice(4))}
})
document.addEventListener('contextmenu',e=>{
const t=e.target.closest('.tab')
if(!t)return
e.preventDefault()
focusTab(tabs.find(tab=>tab.id===Number(t.dataset.action.split('-')[1])))
pop('tabtools')
})
