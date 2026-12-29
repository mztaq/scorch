// SPDX-License-Identifier: MPL-2.0
// Unprivileged DOM adjustments. No messages, paths or settings APIs are exposed.
(function applyScorchOptions(options) {
    if (!document.body) return
    const key = Symbol.for('scorch.page.settings')
    const previous = window[key]
    if (previous) previous()
    const cleanup = []
    window[key] = () => { for (const undo of cleanup) undo() }
    const style = document.createElement('style')
    const rules = []
    if (options.ads) rules.push('ins.adsbygoogle,iframe[src*="doubleclick.net/"],[data-ad-slot] { display:none!important }')
    if (options.trackers) rules.push('img[width="1"][height="1"] { visibility:hidden!important }')
    if (rules.length) {
        style.textContent = rules.join('\n')
        document.head?.append(style)
        cleanup.push(()=>style.remove())
    }
    // Explicit download controls may point at a URL with an inline MIME type.
    // A normal navigation response with Content-Disposition is handled by Servo.
    function offerDownload(event) {
        if (!event.isTrusted || event.defaultPrevented || event.button !== 0 ||
            event.ctrlKey || event.shiftKey || event.altKey || event.metaKey) return
        const link = event.target.closest?.('a[download][href],area[download][href],button[data-download-url]')
        if (!link) return
        const value = link.getAttribute('href') || link.getAttribute('data-download-url')
        if (!value) return
        let url
        try { url = new URL(value, document.baseURI) } catch { return }
        if (!['https:', 'http:'].includes(url.protocol) || url.username || url.password || url.href.length > 8191) return
        event.preventDefault()
        window.location.assign('about:blank#scorch-save=' + url.href)
    }
    document.addEventListener('click', offerDownload, true)
    cleanup.push(()=>document.removeEventListener('click', offerDownload, true))
    const handled = new WeakSet()
    function media(node) {
        if (handled.has(node)) return
        handled.add(node)
        if (node.volume !== options.volume) node.volume = options.volume
        if (options.pause) node.pause()
        if (options.dataSaver) {
            const {preload,autoplay} = node
            node.autoplay = false
            node.preload = 'none'
            cleanup.push(()=>{node.preload=preload;node.autoplay=autoplay})
        }
    }
    function post(node) {
        if (handled.has(node) || !options.keywords.length) return
        const text = node.textContent.toLowerCase()
        if (!options.keywords.some(word=>text.includes(word))) return
        handled.add(node)
        const button = document.createElement('button')
        button.type='button'
        button.textContent='Scorch · Reveal hidden post'
        const display = node.style.display
        node.style.display='none'
        node.before(button)
        const reveal=()=>{button.remove();node.style.display=display}
        button.addEventListener('click',reveal,{once:true})
        cleanup.push(reveal)
    }
    const select='video,audio,article,[role="article"]'
    function apply(element) {
        if (element.matches('video,audio')) media(element)
        else post(element)
    }
    document.querySelectorAll(select).forEach(apply)
    const observer = new MutationObserver(records=>{
        for (const rec of records) for (const n of rec.addedNodes) {
            if (n.nodeType!==1) continue
            if(n.matches(select)) apply(n)
            n.querySelectorAll(select).forEach(apply)
        }
    })
    observer.observe(document.body,{childList:true,subtree:true})
    cleanup.push(()=>observer.disconnect())
    if (!options.reader) return
    const source = document.querySelector('article,main,[role="main"]') || document.body
    const reader=document.createElement('div')
    const colors={Dark:['#171619','#eee'],Light:['white','#171619'],Sepia:['#f6ecd7','#302820']}
    const [bg,fg]=colors[options.paper]||colors.Light
    Object.assign(reader.style,{position:'fixed',inset:'0',overflow:'auto',zIndex:'2147483647',
        padding:'6vh max(6vw, (100vw - 680px)/2)',background:bg,color:fg,
        fontFamily:options.font,lineHeight:options.spacing,fontSize:'20px',whiteSpace:'pre-wrap'})
    reader.textContent=source.innerText||source.textContent
    document.body.append(reader)
    cleanup.push(()=>reader.remove())
})
