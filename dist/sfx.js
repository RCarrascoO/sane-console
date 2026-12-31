// /home/sane/Proyectos/sane-console/dist/sfx.js
let audioCtx = null;
let lastMoveTime = 0;
const STORAGE_KEY = 'sane-sfx-muted';

function getAudioContext() {
  if (typeof window === 'undefined') return null;
  const AudioContextClass = window.AudioContext || window.webkitAudioContext;
  if (!AudioContextClass) return null;
  if (!audioCtx) {
    try {
      audioCtx = new AudioContextClass();
    } catch (e) {
      return null;
    }
  }
  if (audioCtx.state === 'suspended') {
    audioCtx.resume().catch(() => {});
  }
  return audioCtx;
}

function getMuted() {
  if (typeof window === 'undefined' || !window.localStorage) return false;
  return localStorage.getItem(STORAGE_KEY) === 'true';
}

function setMuted(val) {
  if (typeof window !== 'undefined' && window.localStorage) {
    localStorage.setItem(STORAGE_KEY, val ? 'true' : 'false');
  }
}

function playTone(freqs, duration, gainVal, type = 'sine') {
  if (getMuted()) return;
  const ctx = getAudioContext();
  if (!ctx) return;

  try {
    const now = ctx.currentTime;
    const masterGain = ctx.createGain();
    masterGain.gain.setValueAtTime(gainVal, now);
    masterGain.gain.exponentialRampToValueAtTime(0.0001, now + duration / 1000);
    masterGain.connect(ctx.destination);

    if (Array.isArray(freqs)) {
      freqs.forEach(f => {
        const osc = ctx.createOscillator();
        osc.type = type;
        osc.frequency.setValueAtTime(f, now);
        osc.connect(masterGain);
        osc.start(now);
        osc.stop(now + duration / 1000);
      });
    } else {
      const osc = ctx.createOscillator();
      osc.type = type;
      osc.frequency.setValueAtTime(freqs, now);
      osc.connect(masterGain);
      osc.start(now);
      osc.stop(now + duration / 1000);
    }
  } catch (e) {
    // Silent fail
  }
}

export const sfx = {
  move() {
    const now = Date.now();
    if (now - lastMoveTime < 45) return;
    lastMoveTime = now;
    
    if (getMuted()) return;
    const ctx = getAudioContext();
    if (!ctx) return;
    try {
      const t = ctx.currentTime;
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = 'sine';
      osc.frequency.setValueAtTime(680, t);
      osc.frequency.exponentialRampToValueAtTime(440, t + 0.028);
      gain.gain.setValueAtTime(0.055, t);
      gain.gain.exponentialRampToValueAtTime(0.0001, t + 0.028);
      osc.connect(gain);
      gain.connect(ctx.destination);
      osc.start(t);
      osc.stop(t + 0.028);
    } catch (e) {}
  },

  confirm() {
    if (getMuted()) return;
    const ctx = getAudioContext();
    if (!ctx) return;
    try {
      const t = ctx.currentTime;
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = 'triangle';
      osc.frequency.setValueAtTime(523.25, t);
      osc.frequency.setValueAtTime(783.99, t + 0.04);
      gain.gain.setValueAtTime(0.075, t);
      gain.gain.exponentialRampToValueAtTime(0.0001, t + 0.095);
      osc.connect(gain);
      gain.connect(ctx.destination);
      osc.start(t);
      osc.stop(t + 0.095);
    } catch (e) {}
  },

  back() {
    if (getMuted()) return;
    const ctx = getAudioContext();
    if (!ctx) return;
    try {
      const t = ctx.currentTime;
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = 'sine';
      osc.frequency.setValueAtTime(400, t);
      osc.frequency.exponentialRampToValueAtTime(220, t + 0.075);
      gain.gain.setValueAtTime(0.065, t);
      gain.gain.exponentialRampToValueAtTime(0.0001, t + 0.075);
      osc.connect(gain);
      gain.connect(ctx.destination);
      osc.start(t);
      osc.stop(t + 0.075);
    } catch (e) {}
  },

  tab() {
    playTone([500, 690], 70, 0.06, 'sine');
  },

  overlayOpen() {
    playTone([392, 587], 110, 0.07, 'triangle');
  },

  overlayClose() {
    playTone([523, 349], 95, 0.06, 'sine');
  },

  launch() {
    playTone([220, 330, 440], 260, 0.07, 'triangle');
  },

  toggleMute() {
    const next = !getMuted();
    setMuted(next);
    if (!next) {
      sfx.confirm();
    }
    return next;
  },

  isMuted() {
    return getMuted();
  },

  setMuted(val) {
    setMuted(Boolean(val));
  }
};
