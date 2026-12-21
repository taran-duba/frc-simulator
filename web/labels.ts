/** Screen box [left, top, right, bottom] of a canvas label `width` px wide centred on (x, y). */
export function labelBox(width: number, x: number, y: number): number[] {
  const half = width / 2 + 3;
  return [x - half, y - 8, x + half, y + 8];
}
/** Whether two label boxes overlap. Boxes that only touch do not. */
export function overlaps(a: number[], b: number[]): boolean {
  return a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3];
}
