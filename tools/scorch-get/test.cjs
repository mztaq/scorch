// SPDX-License-Identifier: MPL-2.0
// Only talks to loopback. No timeout or speed assumptions for the concurrency test.
const {test}=require('node:test')
const assert=require('node:assert/strict')
const http=require('node:http')
const fs=require('node:fs')
const os=require('node:os')
const path=require('node:path')
const {spawn}=require('node:child_process')
const binary=path.resolve(process.argv[2]||'scorch-get')
const bytes=Buffer.alloc(12*1024*1024+37)
for(let i=0;i<bytes.length;i++)bytes[i]=(i^(i>>13)^(i>>21))&255

async function fixture(t,options={}){
    const root=fs.mkdtempSync(path.join(os.tmpdir(),'scorch-test-'))
    const output=path.join(root,'saved file.bin')
    const requests=[]
    const held=[]
    const server=http.createServer((req,res)=>{
        if(options.redirect && req.url==='/file'){
            res.writeHead(302,{Location:'/final'})
            res.end()
            return
        }
        const range=req.headers.range
        if(range && options.mode!=='plain'){
            const [,lo,hi]=/^bytes=(\d+)-(\d+)$/.exec(range)
            const a=Number(lo),b=Number(hi),probe=range==='bytes=0-0'
            const headers={'Content-Length':b-a+1,'Content-Range':'bytes '+a+'-'+b+'/'+(options.total||bytes.length)}
            if(options.mode!=='no-tag')headers.ETag=options.etag||'"one"'
            if(!probe){
                requests.push({a,b,tag:req.headers['if-match'],port:req.socket.remotePort})
                if(options.total){res.writeHead(412);res.end();return}
                if(options.mode==='wrong-range')headers['Content-Range']='bytes 1-2/3'
                if(options.mode==='wrong-tag')headers.ETag='"other"'
                if(options.mode==='ignore'){res.writeHead(200);res.end('no range');return}
            }
            res.writeHead(206,headers)
            if(!probe && options.mode==='hold'){
                res.write(bytes.subarray(a,a+1400000))
                return
            }
            if(!probe && options.mode==='disconnect' && !options.dropped){
                options.dropped=true
                res.write(bytes.subarray(a,a+1400000),()=>res.destroy())
                return
            }
            if(!probe && options.mode==='parallel'){
                held.push(()=>res.end(bytes.subarray(a,b+1)))
                if(held.length===4)held.forEach(send=>send())
                return
            }
            res.end(bytes.subarray(a,b+1))
        }else{
            res.writeHead(200,{'Content-Length':bytes.length})
            res.end(bytes)
        }
    })
    await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve))
    const url='http://127.0.0.1:'+server.address().port+'/file'
    t.after(()=>{
        server.closeAllConnections()
        server.close()
        fs.rmSync(root,{recursive:true,force:true})
    })
    function run(arg=url,stop=false){
        return new Promise((resolve,reject)=>{
            const p=spawn(binary,[arg,output],{env:{...process.env,NO_PROXY:'*',no_proxy:'*'}})
            let log=''
            const deadline=setTimeout(()=>{p.kill('SIGKILL');reject(Error('Timeout '+log))},30000)
            p.stdout.on('data',buf=>{
                log+=buf
                if(stop&&/PART [0-3] \d+/.test(log))p.kill('SIGKILL')
            })
            p.stderr.on('data',buf=>log+=buf)
            p.once('error',reject)
            p.once('close',(code,signal)=>{clearTimeout(deadline);resolve({code,signal,log})})
            if(arg==='--stdin')p.stdin.end(url)
        })
    }
    return {requests,output,run}
}
function check(output){
    assert.ok(fs.readFileSync(output).equals(bytes),'file differs from source')
    for(const suffix of ['.part','.scorch'])assert.ok(!fs.existsSync(output+suffix))
}
test('four simultaneous connections, exact output and no overwrite',async t=>{
    const {run,requests,output}=await fixture(t,{mode:'parallel'})
    const result=await run('--stdin')
    assert.equal(result.code,0,result.log)
    assert.equal(new Set(requests.map(r=>r.port)).size,4)
    assert.ok(requests.every(r=>r.tag==='"one"'))
    check(output)
    assert.notEqual((await run()).code,0)
    check(output)
})
test('hard stop, changed resource refused, restart from checkpoint',async t=>{
    const options={mode:'hold'}
    const {run,requests,output}=await fixture(t,options)
    const stopped=await run(undefined,true)
    assert.match(stopped.log,/PART/)
    assert.equal(fs.existsSync(output),false)
    options.mode='normal'
    options.etag='"two"'
    assert.match((await run('--resume')).log,/changed/)
    requests.length=0
    options.etag='"one"'
    const result=await run('--resume')
    assert.equal(result.code,0,result.log)
    assert.ok(requests.some(r=>r.a%Math.floor(bytes.length/4)>0))
    check(output)
})
test('network drop retries the missing suffix',async t=>{
    const {run,requests,output}=await fixture(t,{mode:'disconnect'})
    const result=await run()
    assert.equal(result.code,0,result.log)
    assert.match(result.log,/RETRY/)
    assert.equal(requests.length,5)
    check(output)
})
for(const mode of ['plain','no-tag'])test('single-stream fallback '+mode,async t=>{
    const {run,output}=await fixture(t,{mode})
    const result=await run()
    assert.equal(result.code,0,result.log)
    assert.match(result.log,/START 1/)
    check(output)
})
for(const mode of ['wrong-range','wrong-tag','ignore'])test('reject '+mode,async t=>{
    const {run,output}=await fixture(t,{mode})
    const result=await run()
    assert.equal(result.code,1,result.log)
    assert.equal(fs.existsSync(output),false)
    assert.equal(fs.statSync(output+'.part').size,0)
})
test('HTTP redirects resolve before requesting ranges',async t=>{
    const {run,output}=await fixture(t,{redirect:true})
    const result=await run()
    assert.equal(result.code,0,result.log)
    check(output)
})
test('range math above 20 GiB without transferring the whole object',async t=>{
    const total=20*1024**3+137
    const {run,requests,output}=await fixture(t,{total})
    const result=await run()
    assert.equal(result.code,1,result.log)
    const span=Math.floor(total/4)
    assert.deepEqual(requests.sort((a,b)=>a.a-b.a).map(({a,b})=>[a,b]),
        [0,1,2,3].map(i=>[span*i,i===3?total-1:span*(i+1)-1]))
    assert.equal(fs.existsSync(output),false)
})
test('torn journal entries restart only the affected ranges',async t=>{
    const options={mode:'hold'}
    const {run,output,requests}=await fixture(t,options)
    const stopped=await run(undefined,true)
    const lane=Number(stopped.log.match(/PART (\d)/)[1])
    const journal=output+'.scorch'
    const map=fs.readFileSync(journal)
    map[17424+lane*16+8]^=1
    fs.writeFileSync(journal,map)
    options.mode='normal'
    requests.length=0
    const result=await run('--resume')
    assert.equal(result.code,0,result.log)
    assert.ok(requests.some(r=>r.a===lane*Math.floor(bytes.length/4)))
    check(output)
})
test('refuse linked partial files without changing their contents',async t=>{
    const options={mode:'hold'}
    const {run,output}=await fixture(t,options)
    await run(undefined,true)
    const victim=output+'.other'
    fs.writeFileSync(victim,'keep')
    fs.unlinkSync(output+'.part')
    fs.linkSync(victim,output+'.part')
    options.mode='normal'
    assert.equal((await run('--resume')).code,1)
    assert.equal(fs.readFileSync(victim,'utf8'),'keep')
    if(process.platform!=='win32'){
        fs.unlinkSync(output+'.part')
        fs.symlinkSync(victim,output+'.part')
        assert.equal((await run('--resume')).code,1)
        assert.equal(fs.readFileSync(victim,'utf8'),'keep')
    }
})
