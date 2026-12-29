// SPDX-License-Identifier: MPL-2.0
// Linux opt-in end-to-end stress test. Run from a disk-backed scratch folder.
// Every byte crosses a real socket. The fixture reclaims only durable zero
// blocks after checking their contents. Every 128 MiB starts with a unique marker.
const assert=require('node:assert/strict')
const fs=require('node:fs')
const http=require('node:http')
const path=require('node:path')
const {spawn,execFileSync}=require('node:child_process')
const {once}=require('node:events')
const {createInterface}=require('node:readline')
const MiB=1024**2, total=21*1024*MiB, span=total/8
const zero=Buffer.alloc(MiB),extent=128*MiB
const mark=i=>{const b=Buffer.alloc(8); b.writeBigUInt64LE(BigInt(i+1));return b}
let transmitted=0
const server=http.createServer(async(req,res)=>{
    const [,lo,hi]=/^bytes=(\d+)-(\d+)$/.exec(req.headers.range)
    const start=+lo,end=+hi
    res.writeHead(206,{'Content-Length':end-start+1,ETag:'"large-v1"',
        'Content-Range':'bytes '+lo+'-'+hi+'/'+total})
    if(end===0)return res.end(mark(0).subarray(0,1))
    try{
        for(let pos=start;pos<=end;){
            const offset=pos%extent
            const buffer=offset<8?mark(Math.floor(pos/MiB)).subarray(offset):zero.subarray(0,Math.min(MiB,extent-offset))
            const block=buffer.subarray(0,end-pos+1)
            if(!res.write(block))await once(res,'drain')
            transmitted+=block.length
            pos+=block.length
        }
        res.end()
    }catch(err){res.destroy(err)}
})
async function main(){
    assert.equal(process.platform,'linux')
    const exe=path.resolve(process.argv[2])
    const folder=fs.mkdtempSync(path.resolve('.scorch-stress-'))
    const output=path.join(folder,'large.bin')
    const start=Date.now()
    const reclaimed=Array(8).fill(0)
    const scratch=Buffer.alloc(MiB),empty=Buffer.alloc(MiB)
    function verify(fd,offset){
        const i=offset/MiB
        empty.writeBigUInt64LE(offset%extent===0?BigInt(i+1):0n)
        assert.equal(fs.readSync(fd,scratch,0,MiB,offset),MiB)
        assert.ok(scratch.equals(empty),'Mismatch at MiB '+i+': '+scratch.readBigUInt64LE())
    }
    let peak=0,child
    try{
        server.listen(0,'127.0.0.1')
        await once(server,'listening')
        child=spawn(exe,['http://127.0.0.1:'+server.address().port+'/large',output],
            {env:{...process.env,NO_PROXY:'*',no_proxy:'*'},stdio:['ignore','pipe','inherit']})
        const exited=once(child,'close')
        let reported=0
        for await(const line of createInterface({input:child.stdout})){
            if(!line.startsWith('PART '))continue
            const [,i,done]=line.split(' ').map(Number)
            const length=Math.floor((done-reclaimed[i])/(128*MiB))*128*MiB
            if(!length)continue
            try{
                const status=fs.readFileSync('/proc/'+child.pid+'/status','utf8')
                peak=Math.max(peak,+status.match(/VmHWM:\s+(\d+)/)[1])
            }catch(err){if(err.code!=='ENOENT')throw err}
            const partial=output+'.part'
            // A hard link publishes the same inode on completion. Allow for
            // the last range to be published before its log line is read.
            if(done<span&&fs.existsSync(partial)){
                try{
                    const pos=i*span+reclaimed[i]
                    const fd=fs.openSync(partial,'r')
                    try{
                        for(let k=0;k<length;k+=MiB)verify(fd,pos+k)
                    }finally{fs.closeSync(fd)}
                    for(let k=0;k<length;k+=extent){
                        execFileSync('fallocate',['--punch-hole','--keep-size','-o',String(pos+k+4096),'-l',String(extent-4096),partial])
                    }
                }catch(err){if(err.code!=='ENOENT'||!fs.existsSync(output))throw err}
            }
            reclaimed[i]+=length
            const n=Math.floor(reclaimed.reduce((a,b)=>a+b,0)/1024/MiB)
            if(n>=reported+4){reported=n;console.log(n+' GiB synced, peak RSS '+peak+' KiB')}
        }
        assert.equal((await exited)[0],0)
        assert.ok(transmitted>=total,'fixture sent too few bytes')
        assert.equal(fs.statSync(output).size,total)
        const fd=fs.openSync(output,'r')
        try{
            for(let pos=0;pos<total;pos+=MiB)verify(fd,pos)
        }finally{fs.closeSync(fd)}
        console.log(JSON.stringify({verifiedBytes:total,serverBytes:transmitted,peakHelperKiB:peak,elapsedMs:Date.now()-start}))
        assert.ok(peak>0&&peak<128*1024)
    }finally{
        if(child&&child.exitCode===null){child.kill('SIGKILL');await once(child,'close')}
        server.closeAllConnections()
        server.close()
        fs.rmSync(folder,{recursive:true,force:true})
    }
}
main().catch(err=>{console.error(err);process.exitCode=1})
