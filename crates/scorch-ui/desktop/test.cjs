// SPDX-License-Identifier: MPL-2.0
// Run with node --test. The native embedder compiles these same sources.
const fs = require('node:fs')
const path = require('node:path')
const vm = require('node:vm')
const assert = require('node:assert/strict')
const {test} = require('node:test')
const read = p => fs.readFileSync(path.join(__dirname,p),'utf8')
const js = read('shell.js')+'\n'+read('host.js')
const content = read('content.js')

function boot(saved={}) {
    const elements=new Map(), events={}
    function el(key){
        if(!elements.has(key))elements.set(key,{
            style:{setProperty(){}},classList:{toggle(){}},querySelector:el,
            dataset:{},textContent:'',value:'',hidden:true,innerHTML:'',
            setAttribute(){},focus(){},select(){},insertAdjacentHTML(){},scrollIntoView(){},
            getBoundingClientRect(){return {left:55,top:95,width:500,height:480,bottom:575,right:555}}
        })
        return elements.get(key)
    }
    const document={
        body:el('body'),querySelector:el,querySelectorAll(){return []},
        getElementById:el,visibilityState:'visible',
        createElement:()=>({getContext(){return new Proxy({}, {get(t,k){
            if(k==='getImageData')return ()=>({data:[]})
            return ()=>({addColorStop(){}})
        }})},toDataURL(){return 'data:'}}),
        addEventListener(k,f){(events[k]??=[]).push(f)}
    }
    const ctx=vm.createContext({
        saved, events, document, URL, performance, innerWidth:1440,
        window:{addEventListener(){}},matchMedia:()=>({matches:false}),
        ResizeObserver:class{disconnect(){}observe(){}},
        setTimeout(){},clearTimeout(){},setInterval(){}
    })
    vm.runInContext(js,ctx)
    return code=>vm.runInContext(code,ctx)
}

test('first use asks before counting, private features default off',()=>{
    const run=boot()
    assert.equal(run('menu'),'welcome')
    assert.ok(run('!prefs.screen && !prefs.autoFill && !prefs.passwords'))
    assert.ok(run("action('decline');saved.asked && !prefs.screen"))
    assert.ok(run("action('pref-screen'); prefs.screen"))
})
test('brand assets, pinned font licence and script boundaries',()=>{
    for (const name of ['bold','regular']) {
        const font=Buffer.from(read('manrope-'+name+'.b64'),'base64')
        assert.equal(font.readUInt32BE(0),65536)
    }
    assert.match(read('OFL.txt'),/SIL Open Font License/i)
    assert.match(read('shell.html'),/default-src 'none'/)
    assert.doesNotMatch(js,/<\/script/i)
    assert.doesNotMatch(content,/scorchReceive|document\.title\s*=|localStorage/)
    new vm.Script(content)
})
test('URLs, search overrides and scheme restrictions',()=>{
    const run=boot()
    assert.equal(run("resolveAddress('servo.org')"),'https://servo.org/')
    assert.equal(run("resolveAddress('localhost:8000')"),'http://localhost:8000/')
    assert.equal(run("resolveAddress('!w Ember Lake')"),'https://en.wikipedia.org/wiki/Special:Search?search=Ember%20Lake')
    assert.match(run("prefs.engine='d';resolveAddress('c++')"),/duckduckgo.com.*c%2B%2B/)
    for(const q of ['javascript:1','file:///tmp/a','data:text/plain,x','https://alice@host/','servo:newtab']){
        assert.equal(run('resolveAddress('+JSON.stringify(q)+')'),'')
    }
})
test('native layout and acknowledgment flow',()=>{
    const run=boot({asked:true})
    run("go('web','https://servo.org/');action('split');action('tab-2');action('pin-spotify');flush()")
    const packet=JSON.parse(run("document.title.slice(7)"))
    assert.equal(packet.layout.length,3)
    assert.equal(new Set(packet.layout.map(p=>p.id)).size,3)
    assert.ok(packet.layout.some(p=>p.url==='https://open.spotify.com/'))
    assert.ok(run("action('reload');flush();commands.length===1"))
    assert.ok(run("window.scorchReceive({ack:busy});flush();commands.length===0"))
    assert.equal(run("JSON.parse(document.title.slice(7)).commands[0][0]"),'reload')
    assert.ok(run("action('mute');liveViews().find(v=>v.id===active.id).policy.volume===0"))
    assert.ok(run("action('pref-gaming');prefs.gaming"))
    assert.ok(run("action('pref-dev');action('size-390x844');active.view.w===390"))
})
test('profile isolation of settings, pin, bookmark and restore',()=>{
    const run=boot({asked:true})
    run("go('web','https://example.org/');action('star');action('pinTab');action('theme-Frost');persist()")
    const config=JSON.parse(run('JSON.stringify(saved)'))
    assert.ok(run("action('profile-Work');!bookmarks.length&&theme!=='Frost'"))
    assert.ok(run("action('profile-Personal');active.pinned&&bookmarks[0]==='https://example.org/'"))
    const restored=boot(config)
    assert.ok(restored("active.pinned&&href(active)==='https://example.org/'&&theme==='Frost'"))
    assert.ok(restored("action('incognito');profile==='Personal'"))
})
test('web titles are text and never parsed as commands',()=>{
    const run=boot({asked:true})
    run("go('web','https://example.org/');window.scorchReceive({id:active.id,title:'<img onerror=bad()>',url:'https://example.org/a'})")
    assert.equal(run("href(active)"),'https://example.org/a')
    assert.ok(run("render();!$('.tabs').innerHTML.includes('onerror') && commands.length===0"))
    assert.ok(run("window.scorchReceive({id:active.id,url:'file:///tmp/x'}); href(active)==='https://example.org/a'"))
})
test('all panels render, split and sidebar state remain independent',()=>{
    const run=boot({asked:true})
    assert.ok(run("Object.keys(destinations).every(m=>{pop(m);return popup.innerHTML.length>40})"))
    assert.ok(run("action('split');action('pin-instagram');split && panel==='instagram'"))
    assert.ok(run("action('side');!side && !panel && split"))
    assert.ok(run("action('split');!split"))
})
test('address entry, tab focus and restored history use separate shell and site entries',()=>{
    const run=boot({asked:true})
    assert.equal(run("resolveAddress('localhost')"),'http://localhost/')
    assert.equal(run("resolveAddress('127.0.0.1:8080/a')"),'http://127.0.0.1:8080/a')
    assert.equal(run("resolveAddress('[::1]:8080')"),'http://[::1]:8080/')
    assert.equal(run("resolveAddress('!g '+ 'x'.repeat(8190))"),'')
    run("action('new');go('web','https://example.org/');go('web','https://servo.org/')")
    assert.equal(run('active.hist.length'),2)
    run("window.scorchReceive({id:active.id,url:'https://servo.org/',back:true});action('back')")
    assert.equal(run("commands.at(-1)[0]"),'back')
    run("window.scorchReceive({id:active.id,url:'https://example.org/',next:true});action('back')")
    assert.equal(run('key(active)'),'home')
    assert.equal(run("action('next');href(active)"),'https://example.org/')
})
test('the toolbar includes the menu, print and downloads on every render',()=>{
    const run=boot({asked:true})
    for(const a of ['new','split','theme-Frost','profile-Work']){
        run('action('+JSON.stringify(a)+')')
        const html=run("$('nav').innerHTML")
        for(const name of ['print','downloader','menu']) assert.equal(html.split('data-action="'+name+'"').length,2)
    }
})
test('the monitor is gone and Incognito requests a separate window',()=>{
    const run=boot({asked:true,Personal:{showMeter:true}})
    assert.doesNotMatch(run("by('top').innerHTML"),/meter|monitor|CPU/i)
    assert.ok(run("!destinations.monitor && !commandList().includes('Task manager')"))
    assert.ok(run("action('incognito');profile==='Personal'&&commands.at(-1)[0]==='incognito'"))
    assert.ok(run("window.scorchReceive({shortcut:'incognito'});commands.length===2&&commands[1][0]==='incognito'"))
    assert.ok(run("action('profile-Incognito');profile==='Personal'&&commands.at(-1)[0]==='incognito'"))
})
test('Incognito starts empty and sends no profile settings on close',()=>{
    const run=boot({privateWindow:true,Personal:{screen:true,layout:[{name:'web',url:'https://example.org/'}]}})
    assert.ok(run("privateMode()&&!menu&&!prefs.screen&&tabs.length===1&&!liveViews().length"))
    assert.ok(run("action('profile-Personal');privateMode()"))
    run("go('web','https://private.example/');action('star');action('close-'+active.id);flush()")
    const packet=JSON.parse(run('document.title.slice(7)'))
    assert.deepEqual(packet.commands.map(c=>c[0]),['end'])
    assert.ok(!packet.settings)
    assert.ok(run('!saved.Incognito'))
})
test('download links require confirmation and transfer details render as text',()=>{
    const run=boot({asked:true})
    const link='https://example.org/download?name=a&x=2'
    run('window.scorchReceive({downloadLink:'+JSON.stringify(link)+'})')
    assert.equal(run("by('downloadUrl').value"),link)
    assert.ok(run("menu==='downloader'&&commands.every(c=>c[0]==='downloadStatus')"))
    run("action('startDownload')")
    assert.equal(run("JSON.stringify(commands.at(-1))"),JSON.stringify(['download',link]))
    run("commands=[];by('downloadUrl').value='file:///fake';action('startDownload')")
    assert.equal(run('commands.length'),0)
    run("const first={id:0,registered:true,active:true,lanes:'4',name:'<img>',state:'Downloading',done:1048576,total:3145728,rate:1048576,eta:2};window.scorchReceive({transfers:[first]})")
    assert.match(run("by('transfer').innerHTML"),/&lt;img&gt;.*1.0 MiB\/s · 2s left.*4 connections.*pauseDownload-0/)
    run("window.scorchReceive({transfers:[{...first,lanes:'8'}]})")
    assert.match(run("by('job-0').querySelector('.stats').textContent"),/Up to 8 connections/)
    run("window.scorchReceive({transfers:[{...first,lanes:'1'}]})")
    assert.match(run("by('job-0').querySelector('.stats').textContent"),/Up to 1 connection$/)
    assert.ok(run("action('pauseDownload-0');action('resumeDownload');commands.map(c=>c[0]).join()==='pauseDownload,resumeDownload'"))
})
test('multi-file controls target only the selected job and confirm removal',()=>{
    const run=boot({asked:true})
    run("pop('downloader');const job={id:0,registered:true,active:false,state:'Paused',name:'test',done:0,total:0};window.scorchReceive({transfers:[job,{...job,id:1,active:true,state:'Connecting'}]})")
    const html=run("by('transfer').innerHTML")
    assert.match(html,/pauseDownload-1/)
    assert.match(html,/continueDownload-0/)
    run("action('cancelDownload-0');action('keepDownload-0');action('discardDownload-1');action('openFolder-99')")
    assert.ok(run('!commands.length'))
    run("action('continueDownload-0');action('cancelDownload-1');action('discardDownload-1');action('openFolder-0')")
    assert.equal(run('JSON.stringify(commands)'),JSON.stringify([['continueDownload',0],['cancelDownload',1],['openFolder',0]]))
    run("by('downloadUrl').value='https://chosen.example/';window.scorchReceive({downloadLink:'https://other.example/'})")
    assert.equal(run("by('downloadUrl').value"),'https://chosen.example/')
})
test('download buttons offer only user-clicked HTTP links',()=>{
    let click
    const offered=[]
    const ctx=vm.createContext({window:{location:{assign:v=>offered.push(v)}},URL,
        document:{body:{},head:{},baseURI:'https://example.org/',querySelectorAll:()=>[],
            createElement:()=>({}),addEventListener:(event,f)=>{if(event==='click')click=f}},
        MutationObserver:class{observe(){}}})
    vm.runInContext(content+'({})',ctx)
    function press(value,trusted){
        click({isTrusted:trusted,button:0,preventDefault(){},target:{closest:()=>({getAttribute:()=>value})}})
    }
    press('/file.zip',false)
    press('javascript:bad()',true)
    press('https://name@example.org/download',true)
    press('/file.zip?x=1&y=2',true)
    assert.deepEqual(offered,['about:blank#scorch-save=https://example.org/file.zip?x=1&y=2'])
})
