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
const large=Buffer.alloc(32*1024*1024+37)
const standard=large.subarray(0,12*1024*1024+37)
for(let i=0;i<large.length;i++)large[i]=(i^(i>>13)^(i>>21))&255

async function fixture(t,options={}){
    const bytes=options.small?standard.subarray(0,524288):options.large?large:standard
    let started,live=0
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
                if(options.total){
                    held.push(()=>{res.writeHead(412);res.end()})
                    if(held.length===4)held.forEach(f=>f())
                    return
                }
                if(options.mode==='throttle'&&(!options.limited||
                    (options.twice&&!options.second&&Date.now()-options.limited>=940))){
                    if(options.limited)options.second=true
                    options.limited=Date.now()
                    res.writeHead(options.status,{'Retry-After':options.delay||'1'})
                    res.end('slow down')
                    return
                }
                if(options.limited && requests.length>4)options.retryAt??=Date.now()
                if(options.mode==='wrong-range')headers['Content-Range']='bytes 1-2/3'
                if(options.mode==='wrong-tag')headers.ETag='"other"'
                if(options.mode==='ignore'){res.writeHead(200);res.end('no range');return}
            }
            res.writeHead(206,headers)
            if(!probe && options.pace){
                started??=Date.now()
                live++
                options.peak=Math.max(options.peak||0,live)
                let offset=a
                const timer=setInterval(()=>{
                    if(res.destroyed)return
                    const elapsed=Date.now()-started
                    // Downshift tests need an extra window to confirm a slowdown.
                    if(elapsed>(options.pacedMs??2600)){
                        clearInterval(timer)
                        res.end(bytes.subarray(offset,b+1))
                        return
                    }
                    const size=options.pace(live,elapsed)
                    const end=Math.min(offset+size,b+1)
                    res.write(bytes.subarray(offset,end))
                    offset=end
                    if(offset>b){clearInterval(timer);res.end()}
                },50)
                res.on('close',()=>{live--;clearInterval(timer)})
                return
            }
            if(!probe && options.mode==='hold'){
                res.write(bytes.subarray(a,a+1400000))
                return
            }
            if(!probe && options.mode==='disconnect' && !options.dropped){
                options.dropped=true
                res.write(bytes.subarray(a,a+1400000),()=>setTimeout(()=>res.destroy(),50))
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
            const env={...process.env,NO_PROXY:'*',no_proxy:'*'}
            delete env.SCORCH_JOB
            if(options.managed)env.SCORCH_JOB=output+'.ticket'
            const p=spawn(binary,[arg,output],{env})
            let log=''
            const deadline=setTimeout(()=>{p.kill('SIGKILL');reject(Error('Timeout '+log))},30000)
            p.stdout.on('data',buf=>{
                log+=buf
                if(stop&&(stop instanceof RegExp?stop:/PART [0-7] \d+/).test(log))p.kill('SIGKILL')
            })
            p.stderr.on('data',buf=>log+=buf)
            p.once('error',reject)
            p.once('close',(code,signal)=>{clearTimeout(deadline);resolve({code,signal,log})})
            if(arg==='--stdin')p.stdin.end(url)
        })
    }
    return {requests,output,run}
}
function check(output,expected=standard){
    assert.ok(fs.readFileSync(output).equals(expected),'file differs from source')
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
    assert.ok(requests.some(r=>r.a%Math.floor(standard.length/4)>0))
    check(output)
})
test('network drop retries the missing suffix',async t=>{
    const {run,requests,output}=await fixture(t,{mode:'disconnect'})
    const result=await run()
    assert.equal(result.code,0,result.log)
    assert.match(result.log,/RETRY/)
    assert.match(result.log,/LIMIT 2/)
    const dropped=requests[0]
    assert.ok(requests.some(r=>r.b===dropped.b && r.a>dropped.a),'retry from a saved cursor')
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
    const span=Math.floor(total/8)
    assert.equal(new Set(requests.map(r=>r.a)).size,4)
    for(const {a,b} of requests){
        assert.equal(a%span,0)
        assert.ok(a<total && a/span<8)
        assert.equal(b,a===7*span?total-1:a+span-1)
    }
    assert.ok(requests.some(r=>r.a>2**32))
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
    assert.ok(requests.some(r=>r.a===lane*Math.floor(standard.length/4)))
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
test('keeps eight sockets when the extra four improve throughput',async t=>{
    const options={large:true,pace:()=>65536}
    const {run,requests,output}=await fixture(t,options)
    const result=await run()
    assert.equal(result.code,0,result.log)
    assert.match(result.log,/^START 4 \d+\r?\n/m)
    assert.match(result.log,/LIMIT 8/)
    assert.doesNotMatch(result.log,/LIMIT [124]/)
    assert.equal(options.peak,8)
    const span=Math.floor(large.length/8)
    assert.deepEqual(requests.sort((a,b)=>a.a-b.a).map(({a,b})=>[a,b]),
        Array.from({length:8},(_,i)=>[span*i,i===7?large.length-1:span*(i+1)-1]))
    check(output,large)
})
test('rolls eight back to four when the wider pool slows down',async t=>{
    const options={large:true,pace:n=>n>4?8192:65536}
    const {run,output}=await fixture(t,options)
    const result=await run()
    assert.equal(result.code,0,result.log)
    assert.match(result.log,/LIMIT 8[\s\S]*LIMIT 4/)
    assert.equal(options.peak,8)
    check(output,large)
})
test('a slow shared connection keeps a smaller pool',async t=>{
    const options={pacedMs:4000,pace:n=>Math.floor((n<=2?62000:48000)/n)}
    const {run,output}=await fixture(t,options)
    const result=await run()
    assert.equal(result.code,0,result.log)
    assert.match(result.log,/LIMIT 2/)
    assert.doesNotMatch(result.log,/LIMIT 4/)
    check(output)
})
for(const sustained of [false,true])test(sustained
    ? 'restores four connections when two stay slower'
    : 'keeps two connections through a temporary slowdown while sockets close',async t=>{
    // At 50 ms per tick, start near 960 kB/s. Stall part of the first
    // trial window, then either recover or stay below the original rate.
    const options={pacedMs:4000,pace:(n,ms)=>{
        const slow=ms>=1250 && (sustained || ms<1900)
        return Math.floor((slow?16000:48000)/n)
    }}
    const {run,output}=await fixture(t,options)
    const result=await run()
    assert.equal(result.code,0,result.log)
    assert.match(result.log,/LIMIT 2/)
    if(sustained)assert.match(result.log,/LIMIT 2[\s\S]*LIMIT 4/)
    else assert.doesNotMatch(result.log,/LIMIT 4/)
    check(output)
})
for(const status of [429,503])test('honors Retry-After and reduces concurrency on '+status,async t=>{
    const options={large:true,mode:'throttle',status}
    const {run,output}=await fixture(t,options)
    const result=await run()
    assert.equal(result.code,0,result.log)
    assert.match(result.log,/LIMIT 2/)
    assert.doesNotMatch(result.log,/LIMIT [48]/)
    assert.ok(options.retryAt-options.limited>=950)
    check(output,large)
})
test('restart after switching to eight reuses high range checkpoints',async t=>{
    const options={large:true,pace:()=>65536}
    const {run,requests,output}=await fixture(t,options)
    const stopped=await run(undefined,/LIMIT 8[\s\S]*PART [4-7] [1-9]/)
    assert.match(stopped.log,/LIMIT 8/)
    assert.match(stopped.log,/PART [4-7] [1-9]/)
    options.pace=null
    requests.length=0
    const result=await run('--resume')
    assert.equal(result.code,0,result.log)
    const span=Math.floor(large.length/8)
    assert.ok(requests.some(r=>r.a>=4*span && r.a%span>0))
    check(output,large)
})
test('small range-capable files use a single connection',async t=>{
    const {run,requests,output}=await fixture(t,{small:true})
    const result=await run()
    assert.equal(result.code,0,result.log)
    assert.match(result.log,/START 1 524288/)
    assert.equal(requests.length,1)
    check(output,standard.subarray(0,524288))
})
test('repeated server throttling reduces the limit to one',async t=>{
    const options={large:true,mode:'throttle',status:429,twice:true}
    const {run,output}=await fixture(t,options)
    const result=await run()
    assert.equal(result.code,0,result.log)
    assert.match(result.log,/LIMIT 2[\s\S]*LIMIT 1/)
    check(output,large)
})
test('long server delay leaves a resumable checkpoint',async t=>{
    const options={large:true,mode:'throttle',status:503,delay:'120'}
    const {run,output}=await fixture(t,options)
    assert.equal((await run()).code,1)
    assert.ok(fs.existsSync(output+'.scorch')&&!fs.existsSync(output))
    options.mode='normal'
    const result=await run('--resume')
    assert.equal(result.code,0,result.log)
    check(output,large)
})
test('legacy four-range checkpoints keep their boundaries on large files',async t=>{
    const options={large:true,mode:'hold'}
    const {run,requests,output}=await fixture(t,options)
    await run(undefined,true)
    // Construct the previous helper's v1 identity and one valid cursor pair.
    const map=fs.readFileSync(output+'.scorch').subarray(0,17424)
    map.writeBigUInt64LE(0x53434731n,17416)
    const cursor=Buffer.alloc(16)
    const saved=1048576
    cursor.writeBigUInt64LE(BigInt(saved))
    cursor.writeBigInt64LE(~BigInt(saved),8)
    fs.writeFileSync(output+'.scorch',Buffer.concat([map,cursor]))
    fs.writeFileSync(output+'.part',large.subarray(0,saved))
    requests.length=0
    options.mode='normal'
    const result=await run('--resume')
    assert.equal(result.code,0,result.log)
    assert.equal(requests.length,4)
    assert.ok(requests.some(r=>r.a===saved&&r.b===Math.floor(large.length/4)-1))
    check(output,large)
})
test('managed job restores after a kill and removes the completed ticket',async t=>{
    const options={managed:true,mode:'hold'}
    const {run,output,requests}=await fixture(t,options)
    assert.match((await run('--stdin',true)).log,/REGISTERED/)
    const ticket=fs.readFileSync(output+'.ticket')
    assert.equal(ticket.length,12320)
    assert.equal(ticket.subarray(0,ticket.indexOf(0)).toString(),output)
    options.mode='normal'
    requests.length=0
    const result=await run('--recover')
    assert.equal(result.code,0,result.log)
    assert.ok(requests.some(r=>r.a%Math.floor(standard.length/4)>0))
    assert.ok(!fs.existsSync(output+'.ticket'))
    check(output)
})
test('cancel checks ownership and leaves other files intact',async t=>{
    const options={managed:true,mode:'hold'}
    const {run,output,requests}=await fixture(t,options)
    await run('--stdin',true)
    requests.length=0
    fs.renameSync(output+'.part',output+'.mine')
    fs.writeFileSync(output+'.part','keep')
    assert.equal((await run('--recover')).code,1)
    assert.equal((await run('--cancel')).code,1)
    assert.equal(fs.readFileSync(output+'.part','utf8'),'keep')
    fs.unlinkSync(output+'.part')
    fs.renameSync(output+'.mine',output+'.part')
    const cancelled=await run('--cancel')
    assert.equal(cancelled.code,0,cancelled.log)
    assert.ok(!requests.length)
    for(const ext of ['','.part','.ticket','.scorch'])assert.ok(!fs.existsSync(output+ext))
})
test('a changed checkpoint URL is refused before reconnecting',async t=>{
    const options={managed:true,mode:'hold'}
    const {run,output}=await fixture(t,options)
    await run('--stdin',true)
    const journal=fs.readFileSync(output+'.scorch')
    journal[0]^=1
    fs.writeFileSync(output+'.scorch',journal)
    const attempt=await run('--recover')
    assert.equal(attempt.code,1)
    assert.doesNotMatch(attempt.log,/REGISTERED/)
})
test('three independent files finish concurrently and publish rate and ETA',async t=>{
    const jobs=await Promise.all([1,2,3].map(()=>fixture(t,{managed:true,pace:()=>65536})))
    await Promise.all(jobs.map(async({run,output})=>{
        const result=await run('--stdin')
        assert.equal(result.code,0,result.log)
        assert.match(result.log,/STATS [1-9]\d* 12582949 [1-9]\d* [1-9]\d*/)
        check(output)
    }))
})
