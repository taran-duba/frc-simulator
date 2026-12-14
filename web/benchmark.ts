// Draw intervals are sent with the next normal WebView poll. No sampling in normal play.
class RenderProbe {
  private enabled = false;
  private last = 0;
  private intervals: number[] = [];
  private hidden = 0;
  private three = false;
  begin() {
    this.enabled = true;
    this.last = 0;
    this.intervals = [];
    this.hidden = 0;
  }
  draw(now: number, three: boolean) {
    if (!this.enabled) return;
    if (
      this.last &&
      now > this.last &&
      this.three === three &&
      this.intervals.length < 512
    )
      this.intervals.push(Math.round((now - this.last) * 1000));
    this.last = now;
    this.three = three;
    if (document.hidden) this.hidden++;
  }
  drain() {
    if (!this.enabled) return null;
    const data = {
      intervals: this.intervals,
      hidden: this.hidden,
      three: this.three,
      width: innerWidth,
      height: innerHeight,
      pixel_ratio: devicePixelRatio,
    };
    this.intervals = [];
    this.hidden = 0;
    return data;
  }
}
export const probe = new RenderProbe();
