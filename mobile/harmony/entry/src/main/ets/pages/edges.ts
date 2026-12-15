// Read only the computed background at the page edge. Normalize modern CSS
// colors (including oklch) with a synthetic 1x1 swatch, never page pixels.
export const edgeScript = `(() => {
  const ctx = document.createElement('canvas').getContext('2d');
  for (let el = document.elementFromPoint(2, 2) || document.body; el; el = el.parentElement) {
    ctx.fillStyle = getComputedStyle(el).backgroundColor;
    ctx.fillRect(0, 0, 1, 1);
    const [r,g,b,a] = ctx.getImageData(0, 0, 1, 1).data;
    if (a === 255) return '#' + ((1<<24) | (r<<16) | (g<<8) | b).toString(16).slice(1);
    ctx.clearRect(0, 0, 1, 1);
  }
  return '';
})()`;
