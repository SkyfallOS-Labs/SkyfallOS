type Box = { x: number; y: number; width: number; height: number };

export function captionPosition(
  frame: Box,
  width: number,
  height: number,
  viewport: { width: number; height: number },
  occupied: Box[],
): Box {
  const gap = 10;
  const { x, y } = frame;
  const candidates = [
    [x, y + frame.height + gap],
    [x, y - height - gap],
    [x + frame.width + gap, y],
    [x - width - gap, y],
  ].map(([left, top]) => ({
    x: Math.max(gap, Math.min(left, viewport.width - width - gap)),
    y: Math.max(gap, Math.min(top, viewport.height - height - gap)),
    width,
    height,
  }));
  const overlap = (a: Box) =>
    occupied.reduce((sum, b) => {
      const dx = Math.min(a.x + width, b.x + b.width) - Math.max(a.x, b.x);
      const dy = Math.min(a.y + height, b.y + b.height) - Math.max(a.y, b.y);
      return sum + Math.max(0, dx) * Math.max(0, dy);
    }, 0);
  return candidates.reduce((a, b) => (overlap(b) < overlap(a) ? b : a));
}
