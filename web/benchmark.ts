// Draw intervals are sent with the next normal WebView poll. No sampling in normal play.
class RenderProbe {
  private enabled = false;
  private last = 0;
  private intervals: number[] = [];
  private hidden = 0;
  private three = false;
  private lost = 0;
  private meshFrames = 0;
  private lastPoll = 0;
  private ipc = 0;
  get active() {
    return this.enabled;
  }
  latency(ms: number) {
    this.ipc = ms;
  }
  begin() {
    if (!this.enabled) {
      for (const event of ["visibilitychange", "blur"])
        window.addEventListener(
          event,
          () => {
            if (document.hidden || !document.hasFocus()) this.hidden++;
          },
          true,
        );
    }
    this.enabled = true;
    this.lastPoll = performance.now();
    this.lost = this.meshFrames = this.ipc = 0;
    this.last = 0;
    this.intervals = [];
    this.hidden = 0;
  }
  draw(now: number, three: boolean, mesh = false) {
    if (!this.enabled) return;
    if (mesh) this.meshFrames++;
    if (this.intervals.length >= 512) this.lost++;
    if (
      this.last &&
      now > this.last &&
      this.three === three &&
      this.intervals.length < 512
    )
      this.intervals.push(Math.round((now - this.last) * 1000));
    this.last = now;
    this.three = three;
    if (document.hidden || !document.hasFocus()) this.hidden++;
  }
  drain() {
    if (!this.enabled) return null;
    const now = performance.now();
    const data = {
      lost: this.lost,
      mesh_frames: this.meshFrames,
      poll_ms: now - this.lastPoll,
      ipc_ms: this.ipc,
      intervals: this.intervals,
      hidden: this.hidden,
      three: this.three,
      width: innerWidth,
      height: innerHeight,
      pixel_ratio: devicePixelRatio,
    };
    this.intervals = [];
    this.hidden = 0;
    this.lastPoll = now;
    this.meshFrames = this.lost = 0;
    return data;
  }
}
export const probe = new RenderProbe();
