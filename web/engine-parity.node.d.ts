// Minimal types for the Node built-ins that engine-parity.test.ts uses. The repo has no
// @types/node, and this one test file does not justify adding it.
declare module "node:child_process" {
  export function spawnSync(command: string, args: string[], options: { encoding: "utf8" }): { status: number | null; stdout: string; stderr: string };
}
declare module "node:fs" {
  export function existsSync(path: string): boolean;
  export function mkdtempSync(prefix: string): string;
  export function rmSync(path: string, options: { recursive: boolean; force: boolean }): void;
  export function statSync(path: string): { mtimeMs: number };
  export function writeFileSync(path: string, data: string): void;
}
declare module "node:os" {
  export function tmpdir(): string;
}
declare module "node:path" {
  export function join(...parts: string[]): string;
}
