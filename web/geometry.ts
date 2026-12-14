export type XYZ = [number, number, number];
export const scene = ([x, y, z]: XYZ): XYZ => [x, z, -y];
export const field = ([x, y, z]: XYZ): XYZ => [x, -z, y];
export const project = ([x, y]: number[], height: number, scale: number) => [
  x * scale,
  (height - y) * scale,
];
export const inverse = ([x, y]: number[], height: number, scale: number) => [
  x / scale,
  height - y / scale,
];
export function axis(v: number) {
  return Math.abs(v) < 0.14
    ? 0
    : Math.sign(v) * Math.min(1, (Math.abs(v) - 0.14) / 0.86);
}
