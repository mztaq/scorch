// SPDX-License-Identifier: MPL-2.0
// Exercise the embedded markup in a real DOM before the long Servo build.
// No external pages, accounts, browser extensions or npm dependencies.
const {spawnSync}=require('node:child_process')
const fs=require('node:fs')
const os=require('node:os')
const path=require('node:path')
const read=name=>fs.readFileSync(path.join(__dirname,name),'utf8')
const css=read('style.css')
    .replace('@manrope-regular@',read('manrope-regular.b64'))
    .replace('@manrope-bold@',read('manrope-bold.b64'))
const html=read('shell.html')
    .replace('@settings@','{}')
    .replace('@style@',()=>css)
    .replace('@shell@',()=>read('shell.js')+'\n'+read('host.js'))

function checkDesktop(){
    const find=s=>document.querySelector(s)
    const check=(ok,label)=>{if(!ok)throw Error(label)}
    const button=a=>find('[data-action="'+a+'"]')
    const click=a=>{check(button(a),a+' missing');button(a).click()}
    const visible=el=>{
        const r=el.getBoundingClientRect()
        return r.width>0 && r.height>0 && r.left>=0 && r.right<=innerWidth &&
            el.contains(document.elementFromPoint(r.left+r.width/2,r.top+r.height/2))
    }
    try{
        check(find('#popup h3')?.textContent==='Track screen time?','startup')
        click('decline')
        check(find('#popup').hidden,'first run dismissal')
        for (const name of ['min','full','end','new','menu','split','star']) {
            check(visible(button(name)),name+' hidden or clipped')
        }
        check(find('.wall').src.startsWith('data:image/'),'wallpaper')
        check(find('.time').textContent.length>0,'clock')
        check(find('.search input').placeholder.includes('Google'),'search')
        check(!find('.meter'),'old monitor')
        window.scorchReceive({downloadLink:'https://example.org/file'})
        check(find('#downloadUrl').value==='https://example.org/file','save link')
        check(visible(button('startDownload'))&&visible(button('resumeDownload')),'save and resume')
        const file={id:0,active:true,registered:true,name:'archive.zip',state:'Downloading',done:1024,total:2048,rate:1024,eta:1}
        window.scorchReceive({transfers:[file]})
        check(find('#job-0 progress').value===1024,'file progress')
        const pause=button('pauseDownload-0')
        window.scorchReceive({transfers:[{...file,done:1536}]})
        check(button('pauseDownload-0')===pause && find('#job-0 progress').value===1536,'stable transfer controls')
        click('cancelDownload-0')
        check(button('discardDownload-0'),'cancel confirmation')
        click('keepDownload-0')
        click('dismiss')
        click('menu')
        check(button('settings'),'settings link')
        click('settings')
        click('searches')
        check(find('#popup h3').textContent==='Search engines','settings navigation')
        click('dismiss')
        click('new')
        check(document.activeElement===find('.address input'),'new tab focus')
        click('split')
        check(document.querySelectorAll('.page').length===2,'split view')
        click('split')
        click('star')
        check(button('star').getAttribute('aria-pressed')==='true','bookmark')
        click('go-github')
        check(find('.surface') && find('.address input').value==='https://github.com/','web surface')
        window.scorchReceive({id:active.id,url:'https://github.com/',title:'<img src=x>'})
        check(find('.tab.on span').textContent==='<img src=x>'&&!find('.tab.on img'),'title as text')
        document.body.dataset.test='passed'
    }catch(e){document.body.dataset.test='failed '+e.message}
}
const temp=fs.mkdtempSync(path.join(os.tmpdir(),'scorch-browser-'))
try{
    const file=path.join(temp,'shell.html')
    fs.writeFileSync(file,html.replace('</body>',()=>'<script>('+checkDesktop+')()</script></body>'))
    for(const size of ['1440,900','1024,768','768,600','390,760']){
        const result=spawnSync(process.env.CHROME_BIN||'google-chrome',[
            '--headless','--disable-gpu','--no-first-run','--disable-background-networking',
            '--user-data-dir='+temp,'--window-size='+size,'--dump-dom','file://'+file
        ],{timeout:30000,encoding:'utf8',maxBuffer:16*1024*1024})
        const status=result.stdout?.match(/<body[^>]* data-test="([^"]+)"/)?.[1]
        if(result.status!==0 || status!=='passed'){
            throw Error(size+' '+(status||result.error||'no browser result')+' '+result.stderr?.slice(-1000))
        }
        console.log('Scorch browser checks passed at '+size)
    }
}finally{fs.rmSync(temp,{recursive:true,force:true})}
