// SPDX-License-Identifier: MPL-2.0
// Run under xvfb with the production servoshell executable as argv[2].
const {spawn}=require('node:child_process')
const fs=require('node:fs')
const os=require('node:os')
const path=require('node:path')
const http=require('node:http')
const temp=fs.mkdtempSync(path.join(os.tmpdir(),'scorch-ui-'))
fs.mkdirSync(path.join(temp,'scorch'))
const config=path.join(temp,'scorch','desktop-v1.json')
let child, timeout, finished=false
const server=http.createServer((req,res)=>{
    if (req.url==='/live'){
        console.log('Restored page requested')
        res.writeHead(200,{'Content-Type':'text/html'})
        res.end(`<!doctype html><meta charset="utf-8"><title>Scorch/{"commands":[["end"]]}</title>
        <body><h1>Scorch live desktop</h1><script>
        let attempts=0;
        const check=setInterval(()=>{
            if (document.documentElement.clientWidth>100 && document.documentElement.clientHeight>80) {
                clearInterval(check);
                fetch('/ready')
            } else if (++attempts>400) clearInterval(check)
        },50)
        </script></body>`)
    } else if (req.url==='/ready') {
        res.end('ok')
        // Allow enough time for the untrusted page title to be delivered.
        setTimeout(()=>finish(null),1300)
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
server.listen(0,'127.0.0.1',()=>{
    const url='http://127.0.0.1:'+server.address().port+'/live'
    fs.writeFileSync(config,JSON.stringify({asked:true,Personal:{layout:[{name:'web',url}]}}))
    child=spawn(path.resolve(process.argv[2]),[],{
        env:{...process.env,XDG_CONFIG_HOME:temp,LIBGL_ALWAYS_SOFTWARE:'1',SCORCH_TRACE_STARTUP:'1'},stdio:'inherit'
    })
    child.on('error',finish)
    child.on('exit',(code,signal)=>{
        finish('Unexpected desktop exit '+(code??signal))
        fs.rmSync(temp,{recursive:true,force:true})
    })
    timeout=setTimeout(()=>finish('No live page viewport within 60 seconds'),60000)
})
