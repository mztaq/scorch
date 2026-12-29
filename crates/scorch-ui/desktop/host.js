// SPDX-License-Identifier: MPL-2.0
// Only the isolated desktop document executes this module.
const sites = {
    github: 'https://github.com/', spotify: 'https://open.spotify.com/',
    instagram: 'https://www.instagram.com/', facebook: 'https://www.facebook.com/',
    discord: 'https://discord.com/app', youtube: 'https://www.youtube.com/',
    figma: 'https://www.figma.com/'
}
const searchBase = {
    g: 'https://www.google.com/search?q=', d: 'https://duckduckgo.com/?q=',
    b: 'https://www.bing.com/search?q=', w: 'https://en.wikipedia.org/wiki/Special:Search?search=',
    y: 'https://www.youtube.com/results?search_query='
}
titles.web = 'Website'
paths.web = paths.search
let sidebarTab, queued = false, busy = 0, sequence = 0, dirty = false
let commands = [], lastLayout = '', lastSave = '', timer
function safeAddress(s) {
    try {
        const u = new URL(s)
        if (['https:', 'http:'].includes(u.protocol) && !u.username && !u.password && u.href.length <= 8192) return u.href
    } catch {}
    return ''
}
function resolveAddress(input) {
    const q = input.trim()
    if (!q || q.length>8192) return ''
    const shortcut = q.match(/^!([gdbwy])\s+(.+)$/i)
    if (shortcut) return safeAddress(searchBase[shortcut[1].toLowerCase()] + encodeURIComponent(shortcut[2]))
    if (/^https?:\/\//i.test(q)) return safeAddress(q)
    if (/^(localhost|[^\s/:]+\.[^\s/:]+|\[[0-9a-f:]+\])(:\d+)?([/?#]|$)/i.test(q)) {
        return safeAddress((/^(localhost|127\.0\.0\.1|\[::1\])([:/?#]|$)/i.test(q) ? 'http://' : 'https://')+q)
    }
    if (/^[a-z][a-z0-9+.-]*:/i.test(q)) return ''
    return safeAddress(searchBase[prefs.engine]+encodeURIComponent(q))
}
function href(t) {
    return key(t)==='web' ? safeAddress(current(t).q) : (sites[key(t)] || '')
}
function bookmark(t) { return href(t) || 'scorch://'+key(t) }
function label(t) { return t.title || (href(t) ? new URL(href(t)).host : titles[key(t)]) }
function schedule() {
    if (queued) return
    queued = true
    setTimeout(flush, 0)
}
function send(op, id=active.id) {
    commands.push([op,id])
    schedule()
}
function readData(k) { return saved[k] || null }
function writeData(k, v) {
    if (privateMode()) return
    saved[k] = v
    clearTimeout(timer)
    timer = setTimeout(()=>{dirty=true;schedule()},350)
}
function measure(el) {
    if (!el) return null
    const r = el.getBoundingClientRect()
    let width = r.width
    if (!popup.hidden) {
        const p = popup.getBoundingClientRect()
        if (p.bottom>r.top && p.top<r.bottom && p.left<r.right && p.right>r.left) width = p.left-r.left-10
    }
    if (width<50 || r.height<30) return null
    return [r.left,r.top,width,r.height].map(Math.round)
}
function liveViews() {
    let views = tabs.filter(href)
    if (!panel || !sites[panel]) sidebarTab=null
    else {
        if (!sidebarTab || key(sidebarTab)!==panel) sidebarTab=make(panel)
        views = views.concat(sidebarTab)
    }
    return views.map(t=>{
        const remote=t===sidebarTab
        const el=remote?$('#drawer .surface'):$('[data-id="'+t.id+'"] .surface')
        const box=!remote && panel && innerWidth<=690 ? null : measure(el)
        const policy={
            volume:(t.volume??100)/100, pause:!box && prefs.gaming,
            reader:!!t.reader, font:prefs.font, spacing:prefs.spacing, paper:prefs.paper,
            keywords:prefs.hideSpoilers?prefs.spoilers.split(',').map(w=>w.trim().toLowerCase()).filter(Boolean).slice(0,40):[],
            dataSaver:prefs.hotspot, ads:shield&&ad, trackers:shield&&tracker
        }
        return {id:t.id,url:href(t),box,rev:t.rev||0,policy}
    })
}
// The shell-specific delegate consumes a single acknowledged batch. Navigating
// a site or changing a site title never sends a desktop command.
function flush() {
    queued=false
    if (busy) return
    const packet={}
    const layout=liveViews(), signature=JSON.stringify(layout)
    if (signature!==lastLayout) {packet.layout=layout;lastLayout=signature}
    if (dirty && !privateMode()) {
        const text=JSON.stringify(saved)
        if (text!==lastSave && text.length<120000) {packet.settings=saved;lastSave=text}
        if (text.length>=120000) toast('Session exceeds the local settings limit')
        dirty=false
    }
    if(commands.length) packet.commands=commands.splice(0)
    if (!Object.keys(packet).length) return
    packet.seq=++sequence
    busy=packet.seq
    document.title='Scorch/'+JSON.stringify(packet).replace(/\s/g,c=>'\\u'+c.charCodeAt(0).toString(16).padStart(4,'0'))
}
function focusAddress(){
    pop('')
    const field=$('.address input')
    field.focus()
    field.select()
}
function updateLabels(){
    $$('.tab').forEach((el,i)=>{
        const t=tabs[i]
        el.title=label(t)+(t.volume===0?' · Muted':'')
        el.querySelector('span').textContent=label(t)
    })
    const field=$('.address input')
    if (document.activeElement!==field) field.value=key(active)==='home'?'':bookmark(active)
    const star=$('.address [data-action=star]')
    const marked=bookmarks.includes(bookmark(active))
    star.classList.toggle('accent',marked)
    star.setAttribute('aria-pressed',String(marked))
    star.title=marked?'Remove bookmark':'Bookmark this page'
    star.setAttribute('aria-label',star.title)
    if(href(active)){
        $('[data-action=back]').disabled=!active.back&&!active.n
        $('[data-action=next]').disabled=!active.next&&active.n+1>=active.hist.length
    }
}
let transfers=[],cancelId=null
function bytesLabel(n){
    if(n<1024)return n+' B'
    const unit=Math.min(4,Math.floor(Math.log2(n)/10))
    return (n/1024**unit).toFixed(1)+' '+['B','KiB','MiB','GiB','TiB'][unit]
}
function remaining(seconds){
    if(seconds<60)return seconds+'s left'
    if(seconds<3600)return Math.floor(seconds/60)+'m '+seconds%60+'s left'
    return Math.floor(seconds/3600)+'h '+Math.floor(seconds/60)%60+'m left'
}
function progressText(job){
    const {state,active,done,total,lanes,rate,eta}=job
    const info=[state]
    if(active||state==='Paused'||state==='Stopped'){
        info.push(bytesLabel(done)+(total?' / '+bytesLabel(total):''))
    }
    if(active&&rate>0&&state==='Downloading'){
        info.push(bytesLabel(rate)+'/s')
        if(eta>=0)info.push(remaining(eta))
    }
    if(active&&lanes)info.push('Up to '+lanes+(lanes==='1'?' connection':' connections'))
    return info.join(' · ')
}
function transferCard(job){
    const {name,id,state,active,registered,done,total,resumable}=job
    const button=(op,label)=>act(op+'-'+id,label)
    const controls=[]
    if(registered&&cancelId===id){
        controls.push(button('discardDownload','Delete partial file'),button('keepDownload','Keep'))
    }else{
        if(registered){
            controls.push(active?button('pauseDownload','Pause'):button('continueDownload',resumable===false?'Restart':'Resume'))
            controls.push(button('cancelDownload','Cancel'))
        }
        if(state!=='Cancelled')controls.push(button('openFolder','Open folder'))
    }
    return '<section class="chip" id="job-'+id+'"><b>'+esc(name)+'</b>'+
        '<p class="stats">'+esc(progressText(job))+'</p>'+
        (active?'<progress aria-label="Download progress" '+(total?'value="'+done+'" max="'+total+'"':'')+'></progress>':'')+
        (resumable===false&&registered?'<p>Restarting this file starts from zero.</p>':'')+
        (state==='Stopped'&&!registered?'<p>Check the save location and choose a new filename.</p>':'')+
        '<div class="fileActions">'+controls.join('')+'</div></section>'
}
function cards(){return transfers.slice().reverse().map(transferCard).join('')}
function drawTransfers(next){
    const shape=items=>JSON.stringify(items.map(j=>[j.id,j.active,j.state,j.registered,j.resumable,j.total]))
    const rebuild=shape(transfers)!==shape(next)
    transfers=next
    if(menu!=='downloader')return
    if(rebuild){
        by('transfer').innerHTML=cards()
        schedule()
    }else{
        // Keep the buttons focused while the numbers change.
        for(const job of transfers){
            const row=by('job-'+job.id)
            if(!row)continue
            row.querySelector('.stats').textContent=progressText(job)
            const bar=row.querySelector('progress')
            if(bar&&job.total)bar.value=job.done
        }
    }
}
function downloadPanel(){
    cancelId=null
    return '<label>Direct link<input id="downloadUrl" type="url" class="field" placeholder="https://" value="'+esc(href(active))+'"></label>'+
        '<div class="row">'+act('startDownload','Save as…','primary')+act('resumeDownload','Resume file…')+'</div>'+
        '<div id="transfer">'+cards()+'</div>'+
        '<p>Public links only. Browser cookies stay in Scorch.</p>'+
        (privateMode()?'<p>Incognito leaves files and checkpoints on disk. Resume them manually.</p>':
        '<p>Running downloads resume on startup. Paused files stay paused.</p>')+
        '<p>Checkpoints contain links. Only open your own .scorch files.</p>'
}
window.scorchReceive=function(msg){
    if(msg.notice)toast(msg.notice)
    if(msg.downloadLink&&safeAddress(msg.downloadLink)&&menu!=='downloader'){
        pop('downloader')
        by('downloadUrl').value=safeAddress(msg.downloadLink)
        send('downloadStatus')
    }
    if(Array.isArray(msg.transfers))drawTransfers(msg.transfers)
    if (msg.ack===busy){busy=0;schedule()}
    if (msg.cleared) toast('Cleared site data for '+msg.cleared)
    if (msg.storageError) {storeOK=false;toast('Settings could not be saved')}
    if (msg.shortcut) {
        const code=msg.shortcut
        if(code==='l'){focusAddress();return}
        if(code==='incognito'){action('incognito');return}
        const a={t:'new',w:'close-'+active.id,r:'reload'}[code] ||
            Object.keys(prefs.keys).find(k=>prefs.keys[k]==='Ctrl+'+code.toUpperCase())
        if(a) action(a)
    }
    if(msg.focus){
        const el=$('[data-id="'+msg.focus+'"]')
        if(el&&active.id!==msg.focus)selectPane(el)
        if(menu)pop('')
    }
    const t=tabs.find(x=>x.id===msg.id) || (sidebarTab?.id===msg.id?sidebarTab:null)
    if(!t||!msg.id||!safeAddress(msg.url)||!href(t))return
    t.title=msg.title
    t.back=msg.back
    t.next=msg.next
    if(t===sidebarTab){
        const name=$('#drawer .siteName')
        if(name)name.textContent=new URL(msg.url).host
        t.address=msg.url
    }else{
        if(href(t)!==msg.url){current(t).key='web';current(t).q=msg.url}
        updateLabels()
        persist()
    }
}
function hostAction(a,target){
    if(a==='downloader'&&menu!=='downloader')send('downloadStatus')
    if(a==='startDownload'){
        const url=safeAddress(by('downloadUrl')?.value)
        if(url)send('download',url)
        else toast('Enter a direct HTTP or HTTPS link')
        return true
    }
    if(a==='resumeDownload'){send(a);return true}
    const control=/^(continueDownload|pauseDownload|cancelDownload|discardDownload|keepDownload|openFolder)-(\d+)$/.exec(a)
    if(control){
        const op=control[1],id=Number(control[2])
        if(!transfers.some(job=>job.id===id))return true
        if(op==='cancelDownload'||op==='keepDownload'||op==='discardDownload'){
            if(op==='discardDownload'&&cancelId===id)send('cancelDownload',id)
            cancelId=op==='cancelDownload'?id:null
            by('transfer').innerHTML=cards()
            schedule()
        }else send(op,id)
        return true
    }
    if(['min','end','full'].includes(a)){
        if(a==='end'&&!privateMode()){persist();dirty=true}
        pop('');send(a);return true
    }
    if(['back','next','reload'].includes(a)&&href(active)&&(a==='reload'||active[a])){
        pop('');send(a);return true
    }
    if(a==='star'){
        const url=bookmark(active)
        if(bookmarks.includes(url)){bookmarks=bookmarks.filter(x=>x!==url);toast('Bookmark removed')}
        else{bookmarks.push(url);toast('Bookmark saved')}
        pop('');render();return true
    }
    if(a.startsWith('saved-')){
        const url=bookmarks[Number(a.slice(6))]
        pop('')
        if(safeAddress(url))go('web',url)
        else if(['scorch://home','scorch://game','scorch://note','scorch://reader'].includes(url))go(url.slice(9))
        return true
    }
    if(a==='openPanel'&&sidebarTab){
        const addr=sidebarTab.address||href(sidebarTab)
        panel='';newTab();go('web',addr);return true
    }
    if(a==='incognito'||a==='profile-Incognito'){
        pop('');send('incognito');return true
    }
    if(a==='print'){
        pop('');if(href(active))send('print');else toast('Open a website to request printing')
        return true
    }
    if(a==='clearSite'){
        pop('')
        if(href(active)){commands.push(['clearSite',active.id,new URL(href(active)).hostname]);schedule()}
        else toast('Open a website to clear its data')
        return true
    }
    return false
}
window.addEventListener('resize',schedule)
document.addEventListener('pointerdown',e=>{
    if(e.button===0&&e.target.matches('.edge')){
        e.preventDefault()
        send('resize',e.target.classList.item(1))
        return
    }
    if(e.button===0&&e.target.closest('header')&&!e.target.closest('button,.tab'))send('drag')
})
document.addEventListener('dblclick',e=>{
    if(e.target.closest('header')&&!e.target.closest('button,.tab'))send('full')
})
loadProfile(saved.privateWindow===true?'Incognito':'Personal')
render()
if(!privateMode()&&!readData('asked')){pop('welcome');popup.querySelector('[data-action=decline]').focus()}
