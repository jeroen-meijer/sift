import { mkdir } from "node:fs/promises";
import { dirname, join } from "node:path";

type Voice = "break" | "kick" | "snare" | "hat" | "bass" | "keys" | "pad" | "vocal" | "texture";

const samples: [string, Voice, number, number][] = [
  ["Drums/Loops/Afterhours Break Loop 132 BPM", "break", 132, 0],
  ["Drums/One-shots/Atlas Kick", "kick", 0, 0],
  ["Vocals/Phrases/Blue Hour Vocal Phrase 122 BPM Am", "vocal", 122, 57],
  ["Textures/City Rain Texture", "texture", 0, 48],
  ["Bass/Coastline Synth Bass Loop 124 BPM Fm", "bass", 124, 41],
  ["Drums/One-shots/Copper Closed Hat", "hat", 0, 0],
  ["Keys/Dawn Rhodes Chord Loop 112 BPM Dm", "keys", 112, 50],
  ["Drums/Loops/Downtown Percussion Loop 128 BPM", "break", 128, 0],
  ["Pads/Glass Horizon Pad Loop 110 BPM Cm", "pad", 110, 48],
  ["Vocals/Chops/Halo Vocal Chop", "vocal", 0, 62],
  ["Drums/One-shots/Juniper Snare", "snare", 0, 0],
  ["Bass/Late Night Sub Loop 126 BPM Gm", "bass", 126, 43],
  ["Pads/Low Tide Synth Pad Loop 116 BPM Em", "pad", 116, 52],
  ["Drums/One-shots/Midnight Tape Snare", "snare", 0, 0],
  ["Vocals/Chops/Neon Choir Chop", "vocal", 0, 65],
  ["Textures/Orbit Noise Riser", "texture", 0, 55],
  ["Keys/Paper Keys Pluck Loop 118 BPM Am", "keys", 118, 57],
  ["Drums/Loops/Side Street Drum Loop 136 BPM", "break", 136, 0],
  ["Pads/Soft Focus Pad Loop 120 BPM Gm", "pad", 120, 55],
  ["Vocals/Phrases/Velvet Vocal Phrase 124 BPM Dm", "vocal", 124, 62],
];

const sampleRate = 32_000;
const tau = Math.PI * 2;

function wave(voice: Voice, bpm: number, note: number, seed: number) {
  const beat = bpm > 0 ? 60 / bpm : 0.5;
  const duration = bpm > 0 ? 8 * beat : voice === "texture" ? 2.4 : 0.65;
  const frames = Math.round(duration * sampleRate);
  const audio = Buffer.alloc(44 + frames * 4);
  audio.write("RIFF", 0);
  audio.writeUInt32LE(audio.length - 8, 4);
  audio.write("WAVEfmt ", 8);
  audio.writeUInt32LE(16, 16);
  audio.writeUInt16LE(1, 20);
  audio.writeUInt16LE(2, 22);
  audio.writeUInt32LE(sampleRate, 24);
  audio.writeUInt32LE(sampleRate * 4, 28);
  audio.writeUInt16LE(4, 32);
  audio.writeUInt16LE(16, 34);
  audio.write("data", 36);
  audio.writeUInt32LE(frames * 4, 40);

  const frequency = 440 * 2 ** ((note - 69) / 12);
  for (let frame = 0; frame < frames; frame++) {
    const time = frame / sampleRate;
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
    const noise = seed / 0x80000000 - 1;
    const pulse = bpm > 0 ? time % beat : time;
    const subdivision = time % (beat / 2);
    const oscillator = (hz: number, phase = 0) => Math.sin(tau * hz * time + phase);
    const kick = Math.sin(tau * (52 * pulse + 4 * (1 - Math.exp(-32 * pulse)))) * Math.exp(-19 * pulse);
    const snare = (0.8 * noise + 0.2 * oscillator(175)) * Math.exp(-25 * pulse);
    const hat = noise * Math.exp(-66 * (bpm > 0 ? subdivision : time));
    const chord = oscillator(frequency) + 0.65 * oscillator(frequency * 1.1892)
      + 0.55 * oscillator(frequency * 1.4983);
    let value: number;
    switch (voice) {
      case "break":
        value = (Math.floor(time / beat) % 2 === 0 ? 0.72 * kick : 0.51 * snare)
          + 0.12 * hat + 0.08 * oscillator(73) * Math.exp(-10 * subdivision);
        break;
      case "kick": value = 0.85 * kick; break;
      case "snare": value = 0.72 * snare; break;
      case "hat": value = 0.64 * hat; break;
      case "bass":
        value = (oscillator(frequency) + 0.28 * oscillator(frequency * 2))
          * 0.45 * Math.exp(-4.5 * subdivision);
        break;
      case "keys": value = 0.27 * chord * Math.exp(-6 * pulse); break;
      case "pad": value = 0.21 * chord * Math.sin(Math.PI * time / duration) ** 2; break;
      case "vocal":
        value = (oscillator(frequency, 0.9 * oscillator(5)) + 0.32 * oscillator(frequency * 3))
          * 0.35 * Math.sin(Math.PI * pulse / beat) ** 2;
        break;
      case "texture":
        value = (0.12 * noise + 0.32 * oscillator(frequency)) * Math.sin(Math.PI * time / duration) ** 2;
        break;
    }
    const fade = Math.min(1, time * 220, (duration - time) * 90);
    const pan = 0.15 * oscillator(0.7);
    audio.writeInt16LE(Math.round(32767 * value * fade * (0.85 + pan)), 44 + frame * 4);
    audio.writeInt16LE(Math.round(32767 * value * fade * (0.85 - pan)), 46 + frame * 4);
  }
  return audio;
}

const scratch = process.argv[2];
if (!scratch) throw new Error("Usage: bun tool/screenshot-demo.ts <scratch-directory>");

for (const [index, [name, voice, bpm, note]] of samples.entries()) {
  const filename = join(scratch, "Sample Library", `${name}.wav`);
  await mkdir(dirname(filename), { recursive: true });
  await Bun.write(filename, wave(voice, bpm, note, index + 1));
}

const workspace = join(scratch, "home", "Library", "Application Support", "dev.jfk.Sift", "workspace.json");
await mkdir(dirname(workspace), { recursive: true });
await Bun.write(workspace, JSON.stringify({
  theme: "Cobalt",
  full_size: [1280, 800],
  sidebar_width: 220,
  waveform_height: 226,
  transport: { auto: false },
  columns: { full: { hidden: ["Source", "Folder", "Added", "Created"], widths: { Type: 70 } } },
}));
