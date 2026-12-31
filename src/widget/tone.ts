const PEAK = 0.08;
const SECONDS = 0.6;

/** One soft tone, made without a file. No failure of audio ever reaches the caller. */
export class Tone {
  private context: AudioContext | null = null;

  /** Call it from a click: a webview may refuse sound that no user action asked for. */
  constructor() {
    try {
      this.context = new AudioContext();
      this.context.resume().catch(() => {});
    } catch {
      this.cancel();
    }
  }

  play(): void {
    const context = this.context;
    // A tone started in a context that is not running would sound whenever it wakes up.
    if (context?.state !== "running") return this.cancel();
    try {
      const start = context.currentTime;
      const volume = context.createGain();
      volume.gain.setValueAtTime(0, start);
      volume.gain.linearRampToValueAtTime(PEAK, start + 0.03);
      volume.gain.exponentialRampToValueAtTime(0.0001, start + SECONDS);
      volume.connect(context.destination);
      const sine = context.createOscillator();
      sine.frequency.value = 528;
      sine.connect(volume);
      sine.onended = () => close(context);
      sine.start(start);
      sine.stop(start + SECONDS);
      // From here it closes itself, so a later cancel does not cut it.
      this.context = null;
    } catch {
      this.cancel();
    }
  }

  cancel(): void {
    if (this.context) close(this.context);
    this.context = null;
  }
}

function close(context: AudioContext): void {
  try {
    context.close().catch(() => {});
  } catch {
    // Closed already.
  }
}
