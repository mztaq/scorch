// SPDX-License-Identifier: MPL-2.0
// Run under xvfb with the production servoshell executable as argv[2].
const {spawn}=require('node:child_process')
const {once}=require('node:events')
const fs=require('node:fs')
const os=require('node:os')
const path=require('node:path')
const http=require('node:http')
const temp=fs.mkdtempSync(path.join(os.tmpdir(),'scorch-ui-'))
fs.mkdirSync(path.join(temp,'scorch'))
const config=path.join(temp,'scorch','desktop-v1.json')
let child, timeout, finished=false, checkingPrivate=true
let preparing=true, offered=false
const output=path.join(temp,'running.bin')
const server=http.createServer((req,res)=>{
    if(req.url==='/running'||req.url==='/paused'){
        if(preparing)return // kill while waiting for the probe
        if(checkingPrivate||req.url==='/paused')finish('Unexpected automatic recovery')
        res.writeHead(200,{'Content-Length':'6'})
        res.end('resume')
        return
    }
    if(req.url==='/attachment'){
        res.writeHead(200,{'Content-Disposition':'attachment; filename="probe.txt"','Content-Type':'text/plain'})
        res.end('fixture')
        return
    }
    if (req.url==='/live'){
        if(checkingPrivate){
            res.end()
            finish('Private window restored a regular tab')
            return
        }
        console.log('Restored page requested')
        res.writeHead(200,{'Content-Type':'text/html'})
        res.end(`<!doctype html><meta charset="utf-8"><title>Scorch/{"commands":[["end"]]}</title>
        <body><h1>Scorch live desktop</h1><script>
        let attempts=0;
        const check=setInterval(()=>{
            if (document.documentElement.clientWidth>100 && document.documentElement.clientHeight>80) {
                clearInterval(check);
                fetch('/ready').then(()=>location.assign('/attachment'))
            } else if (++attempts>400) clearInterval(check)
        },50)
        </script></body>`)
    } else if (req.url==='/ready') {
        res.end('ok')
        // Allow enough time for the untrusted page title to be delivered.
        setTimeout(()=>{
            if(!offered)return finish('Attachment was not offered to Downloads')
            if(!fs.existsSync(output)||fs.readFileSync(output,'utf8')!=='resume')return finish('Active download was not restored')
            finish(null)
        },3500)
    } else {res.writeHead(404);res.end()}
})
function finish(error){
    if(finished)return
    finished=true
    clearTimeout(timeout)
    if(!error && !child?.killed){
        const saved=JSON.parse(fs.readFileSync(config,'utf8'))
        if(saved.Personal?.theme!=='Ember') error='Shell settings did not round-trip'
    }
    if(error){console.error(error);process.exitCode=1}
    else console.log('Desktop shell, isolated page, viewport and settings passed')
    child?.kill()
    server.close()
}
async function prepare(binary,env,state){
    const folder=path.join(temp,'scorch','jobs','job-'+state)
    fs.mkdirSync(folder,{recursive:true})
    const job=path.join(folder,state)
    const helper=path.join(path.dirname(binary),'scorch-get')
    const proc=spawn(helper,['http://127.0.0.1:'+server.address().port+'/'+state,path.join(temp,state+'.bin')],
        {env:{...env,SCORCH_JOB:job},stdio:['ignore','pipe','inherit']})
    const exited=once(proc,'close')
    const deadline=setTimeout(()=>proc.kill('SIGKILL'),10000)
    let log=''
    proc.stdout.on('data',chunk=>{log+=chunk;if(log.includes('REGISTERED'))proc.kill('SIGKILL')})
    await exited
    clearTimeout(deadline)
    if(!log.includes('REGISTERED'))throw Error('Failed to seed '+state+' job: '+log)
}
server.listen(0,'127.0.0.1',async()=>{
    const url='http://127.0.0.1:'+server.address().port+'/live'
    fs.writeFileSync(config,JSON.stringify({asked:true,Personal:{layout:[{name:'web',url}]}}))
    const before=fs.readFileSync(config,'utf8')
    const binary=path.resolve(process.argv[2])
    const env={...process.env,NO_PROXY:'*',no_proxy:'*',XDG_CONFIG_HOME:temp,LIBGL_ALWAYS_SOFTWARE:'1',SCORCH_TRACE_STARTUP:'1'}
    try{
        for(const state of ['running','paused'])await prepare(binary,env,state)
    }catch(error){
        finish(error)
        fs.rmSync(temp,{recursive:true,force:true})
        return
    }
    preparing=false
    child=spawn(binary,['--temporary-storage','--config-dir',path.join(temp,'private')],{
        env,stdio:['ignore','inherit','pipe']
    })
    let trace='',ready=false
    child.stderr.on('data',chunk=>{
        process.stderr.write(chunk)
        trace=(trace+chunk).slice(-8192)
        if(!ready && trace.includes('Scorch desktop: private shell ready')){
            ready=true
            setTimeout(()=>{if(checkingPrivate&&!finished)child.kill()},1200)
        }
    })
    child.on('error',finish)
    timeout=setTimeout(()=>finish('Private window did not initialize'),60000)
    child.on('exit',()=>{
        clearTimeout(timeout)
        if(!ready || !child.killed || fs.readFileSync(config,'utf8')!==before){
            finish('Private window failed to start cleanly or changed regular settings')
        }
        if(finished){fs.rmSync(temp,{recursive:true,force:true});return}
        checkingPrivate=false
        checkRegularWindow(binary,env)
    })
})
function checkRegularWindow(binary,env){
    child=spawn(binary,[],{
        env,stdio:['ignore','inherit','pipe']
    })
    let trace=''
    child.stderr.on('data',chunk=>{
        process.stderr.write(chunk)
        trace=(trace+chunk).slice(-8192)
        if(trace.includes('Scorch desktop: download offered'))offered=true
    })
    child.on('error',finish)
    child.on('exit',(code,signal)=>{
        finish('Unexpected desktop exit '+(code??signal))
        fs.rmSync(temp,{recursive:true,force:true})
    })
    timeout=setTimeout(()=>finish('No live page viewport within 60 seconds'),60000)
}
