// Desktop diagnostic mode only. Count actual draws in animation callbacks.
// Keep live command and input polling on the same path as normal play.
import { invoke } from "@tauri-apps/api/core";
import type { Frame, Info } from "./types";
const call = <T>(op: string, data: unknown = null) =>
  invoke<T>("command", { op, data });

export class RenderProbe {
  private last = 0;
  private samples: number[] = [];
  private start = 0;
  private epoch = 0;
  private hidden = 0;
  private three = false;
  draw(now: number, three: boolean) {
    if (!this.start || this.three !== three) return;
    if (this.last && now > this.last) this.samples.push(now - this.last);
    this.last = now;
    if (document.hidden) this.hidden++;
  }
  async begin(epoch: number, three: boolean) {
    this.epoch = epoch;
    this.three = three;
    this.last = 0;
    this.samples = [];
    this.hidden = 0;
    await call("run");
    this.start = performance.now();
  }
  async finish(frame: Frame, three: boolean) {
    if (
      !this.start ||
      this.epoch !== frame.epoch ||
      frame.snap.fault ||
      !frame.snap.done ||
      this.three !== three
    )
      throw Error("Benchmark interrupted");
    const seconds = (performance.now() - this.start) / 1000;
    this.start = 0;
    const a = this.samples.sort((a, b) => a - b);
    const fps = (q: number) =>
      a.length ? 1000 / a[Math.floor(a.length * q)] : 0;
    return call<boolean>("measure", {
      view: three ? "3D" : "2D",
      seconds,
      frames: a.length,
      median_fps: fps(0.5),
      p01_fps: fps(0.99),
      mean_fps: a.length / seconds,
      hidden: this.hidden,
      pixel_ratio: devicePixelRatio,
      width: innerWidth,
      height: innerHeight,
    });
  }
}
export const probe = new RenderProbe();

export async function nextMatch(
  init: (v: Info) => void,
  setThree: (v: boolean) => void,
  three: boolean,
) {
  const info = await call<Info>("reset");
  init(info);
  setThree(three);
  await probe.begin(info.epoch, three);
}
