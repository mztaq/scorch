/* SPDX-License-Identifier: MPL-2.0 */
(() => {
  const grid = document.getElementById("grid");
  const flowFixture = new URLSearchParams(location.search).has("flow");
  const start = performance.now();
  let imageLoads = 0;
  const fragment = document.createDocumentFragment();
  for (let i = 0; i < 256; i++) {
    const cell = document.createElement("div");
    cell.className = "cell";
    cell.textContent = String(i);
    if (i < 16) {
      const image = document.createElement("img");
      if (flowFixture) image.addEventListener("load", () => {
        imageLoads++;
        if (imageLoads === 16) window.scorchResult.flowImageMs = performance.now() - start;
      });
      image.src = flowFixture
        ? (i < 4 ? "/flow-redirect/" : "/asset/") + i + "?flow=1"
        : "/asset/" + i;
      cell.appendChild(image);
    }
    fragment.appendChild(cell);
  }
  grid.appendChild(fragment);
  const domMs = performance.now() - start;
  const layoutStart = performance.now();
  const width = grid.firstElementChild.getBoundingClientRect().width;
  const color = getComputedStyle(grid.firstElementChild).color;
  const layoutMs = performance.now() - layoutStart;
  // Deterministic integer workload with a separately computed expected value.
  const computeStart = performance.now();
  let sum = 0;
  for (let i = 0; i < 200000; i++) sum += i % 97;
  const computeMs = performance.now() - computeStart;
  // Detached text nodes isolate the real DOM CharacterData.length getter.
  // CharacterData.length is [Pure] in Servo's WebIDL. Repeated reads of
  // one unchanged receiver can be hoisted by SpiderMonkey. Vary the
  // receiver and its length, and invoke the real accessor explicitly.
  const textCases = {};
  for (const [name, seed, repeats, initialReads] of flowFixture ? [] : [
    ["ascii4k", "abcd", 1024, 4096],
    ["mixed4k", "aé漢😀", 409, 4096],
    ["ascii64k", "abcd", 16384, 256],
    ["mixed64k", "aé漢😀", 6553, 256]
  ]) {
    const base = seed.repeat(repeats);
    const nodes = Array.from({ length: 8 }, (_, i) =>
      document.createTextNode(base + "x".repeat(i * 16)));
    const getter = Object.getOwnPropertyDescriptor(CharacterData.prototype, "length").get;
    let reads = 0;
    let checksum = 0;
    let batch = initialReads;
    let ms = 0;
    const minMs = 100;
    const maxReads = 16777216;
    const started = performance.now();
    while (ms < minMs && reads < maxReads) {
      batch = Math.min(batch, maxReads - reads);
      // Each group of eight visits all eight distinct lengths, with
      // a rotating permutation so the same receiver isn't loop invariant.
      for (let i = reads; i < reads + batch; i++) {
        checksum += getter.call(nodes[(i * 5 + (i >>> 3)) & 7]);
      }
      reads += batch;
      ms = performance.now() - started;
      batch *= 2;
    }
    textCases[name] = { reads, checksum, ms };
  }
  window.scorchResult = { domMs, layoutMs, computeMs, sum, width, color,
    cells: grid.children.length, flowFixture, textCases };
})();
