/* SPDX-License-Identifier: MPL-2.0 */
(() => {
  const grid = document.getElementById("grid");
  const start = performance.now();
  const fragment = document.createDocumentFragment();
  for (let i = 0; i < 256; i++) {
    const cell = document.createElement("div");
    cell.className = "cell";
    cell.textContent = String(i);
    if (i < 16) {
      const image = document.createElement("img");
      image.src = "/asset/" + i;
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
  // Each case processes roughly 16 MiB of UTF-8 across repeated reads.
  const textCases = {};
  for (const [name, seed, repeats, reads] of [
    ["ascii4k", "abcd", 1024, 4096],
    ["mixed4k", "aé漢😀", 409, 4096],
    ["ascii64k", "abcd", 16384, 256],
    ["mixed64k", "aé漢😀", 6553, 256]
  ]) {
    const node = document.createTextNode(seed.repeat(repeats));
    let checksum = 0;
    const start = performance.now();
    for (let i = 0; i < reads; i++) checksum += node.length;
    textCases[name] = { reads, checksum, ms: performance.now() - start };
  }
  window.scorchResult = { domMs, layoutMs, computeMs, sum, width, color,
    cells: grid.children.length, textCases };
})();
