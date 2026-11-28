// Half-second mono loops from Sideways' three native pulse presets at 2800 rpm.
// The simulation supplies rpm and driver throttle every frame; no audio device
// is opened until a browser gesture permits it.
export class Engines {
  constructor() {
    this.muted = false;
    this.bufs = new Map();
    this.voices = [];
  }
  async unlock() {
    if (!this.ctx) {
      const AC = window.AudioContext || window.webkitAudioContext;
      if (!AC) return;
      this.ctx = new AC();
      this.master = this.ctx.createGain();
      this.master.gain.value = this.muted ? 0 : 0.19;
      this.master.connect(this.ctx.destination);
      for (const name of ["asti", "mv6", "toyama"]) {
        fetch(new URL("./audio/" + name + ".wav", import.meta.url))
          .then((r) => (r.ok ? r.arrayBuffer() : Promise.reject()))
          .then((b) => this.ctx.decodeAudioData(b))
          .then((b) => this.bufs.set(name, b))
          .catch(() => {});
      }
    }
    if (this.ctx.state === "suspended") await this.ctx.resume().catch(() => {});
  }
  reset() {
    for (const v of this.voices) {
      if (v) {
        v.source.stop();
        v.source.disconnect();
        v.gain.disconnect();
      }
    }
    this.voices = [];
  }
  mute(on) {
    this.muted = on;
    if (this.ctx) this.master.gain.setTargetAtTime(on ? 0 : 0.19, this.ctx.currentTime, 0.04);
  }
  update(cars, inputs, seats) {
    if (!this.ctx || this.ctx.state !== "running") return;
    cars.slice(0, seats).forEach((car, i) => {
      let v = this.voices[i];
      const model = this.bufs.has(car.model) ? car.model : "asti";
      if (!this.bufs.has(model)) return;
      if (!v || v.model !== model) {
        if (v) {
          v.source.stop();
          v.gain.disconnect();
        }
        const source = this.ctx.createBufferSource(),
          gain = this.ctx.createGain();
        source.buffer = this.bufs.get(model);
        source.loop = true;
        gain.gain.value = 0;
        source.connect(gain);
        gain.connect(this.master);
        source.start();
        v = this.voices[i] = { source, gain, model };
      }
      v.source.playbackRate.setTargetAtTime(
        Math.max(0.25, Math.min(3.7, car.rpm / 2800)),
        this.ctx.currentTime,
        0.04,
      );
      v.gain.gain.setTargetAtTime(
        (0.38 + 0.58 * (inputs[i]?.gas || 0)) / Math.sqrt(seats),
        this.ctx.currentTime,
        0.05,
      );
    });
  }
}
