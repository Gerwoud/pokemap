// The music of the town or route you're zoomed in on, played from the game itself (api/{rom}/music,
// Red to Emerald). Off until you tick "Music" (and never turned on by a shared link); it fades from one place's song to the next and out
// when you zoom out. Each song is a WAV whose "smpl" chunk says where it starts over.
"use strict";

const MUSIC_ZOOM = -1;   // this far in (or more) and the place in the middle plays its song
const MUSIC_FADE = 1.2;  // seconds
const MUSIC_KEEP = 4;    // decoded songs kept for coming back

const music = {
  maps: {},          // map key -> song
  ctx: null,         // made on the first tick: browsers only let a click start sound
  out: null,         // the master volume
  playing: null,     // { song, src, gain }
  want: null,        // the song that should be playing (null: quiet)
  buffers: new Map(),
};

// What the current game plays where. A game without music (the server's Python reader, the GBA
// and DS games for now) answers 404, and the option hides.
async function loadMusic() {
  musicStop();
  music.maps = {};
  music.buffers.clear();
  const rom = state.rom.id;
  try {
    const r = await api(`api/${rom}/music`);
    if (state.rom.id === rom) music.maps = r.maps || {};
  } catch { /* no music for this game */ }
  document.body.classList.toggle("no-music", !Object.keys(music.maps).length);
  updateMusic();
}

function musicOn() {
  return $("#music-on").checked && Object.keys(music.maps).length > 0;
}

// The song of the map in the middle of the view; off the maps, whatever plays now goes on.
function musicForView() {
  if (!musicOn() || !state.world || document.hidden || map.getZoom() < MUSIC_ZOOM) return null;
  const c = map.getCenter();
  const hit = mapAt(c.lng, -c.lat);
  if (!hit) return music.want;
  return music.maps[hit.m.key] || null;
}

function updateMusic() {
  const song = musicForView();
  if (song === music.want) return;
  music.want = song;
  if (!song) return fadeOut();
  playSong(song);
}

// The loop in a WAV's "smpl" chunk, in sample frames.
function wavLoop(buf) {
  const v = new DataView(buf);
  for (let i = 12; i + 8 <= v.byteLength;) {
    const id = String.fromCharCode(v.getUint8(i), v.getUint8(i + 1), v.getUint8(i + 2), v.getUint8(i + 3));
    const len = v.getUint32(i + 4, true);
    if (id === "smpl" && v.getUint32(i + 8 + 28, true) > 0) {
      return { start: v.getUint32(i + 8 + 36 + 8, true), end: v.getUint32(i + 8 + 36 + 12, true) + 1 };
    }
    i += 8 + len + (len & 1);
  }
  return null;
}

async function songBuffer(song) {
  if (music.buffers.has(song)) {
    const b = music.buffers.get(song);
    music.buffers.delete(song); // most recent last
    music.buffers.set(song, b);
    return b;
  }
  const r = await fetch(`api/${state.rom.id}/music/${encodeURIComponent(song)}.wav`);
  if (!r.ok) throw new Error(`music ${song}: ${r.status}`);
  const raw = await r.arrayBuffer();
  const loop = wavLoop(raw);
  const rate = new DataView(raw).getUint32(24, true);
  const audio = await music.ctx.decodeAudioData(raw);
  const b = { audio, loop: loop && { start: loop.start / rate, end: loop.end / rate } };
  music.buffers.set(song, b);
  while (music.buffers.size > MUSIC_KEEP) music.buffers.delete(music.buffers.keys().next().value);
  return b;
}

async function playSong(song) {
  if (!music.ctx) {
    music.ctx = new AudioContext();
    music.out = music.ctx.createGain();
    music.out.gain.value = 0.6;
    music.out.connect(music.ctx.destination);
  }
  if (music.ctx.state === "suspended") music.ctx.resume();
  if (music.playing && music.playing.song === song) return fadeIn(music.playing);
  let b;
  try {
    b = await songBuffer(song);
  } catch (err) {
    console.warn(err);
    return;
  }
  if (music.want !== song) return; // moved on while it loaded
  fadeOut();
  const src = music.ctx.createBufferSource();
  src.buffer = b.audio;
  if (b.loop) Object.assign(src, { loop: true, loopStart: b.loop.start, loopEnd: b.loop.end });
  const gain = music.ctx.createGain();
  gain.gain.value = 0;
  src.connect(gain).connect(music.out);
  src.start();
  music.playing = { song, src, gain };
  fadeIn(music.playing);
}

function fadeIn(p) {
  const t = music.ctx.currentTime;
  p.gain.gain.cancelScheduledValues(t);
  p.gain.gain.setValueAtTime(p.gain.gain.value, t);
  p.gain.gain.linearRampToValueAtTime(1, t + MUSIC_FADE);
}

function fadeOut() {
  const p = music.playing;
  if (!p) return;
  music.playing = null;
  const t = music.ctx.currentTime;
  p.gain.gain.cancelScheduledValues(t);
  p.gain.gain.setValueAtTime(p.gain.gain.value, t);
  p.gain.gain.linearRampToValueAtTime(0, t + MUSIC_FADE);
  p.src.stop(t + MUSIC_FADE + 0.05);
}

function musicStop() {
  music.want = null;
  if (!music.playing) return;
  music.playing.src.stop();
  music.playing = null;
}

$("#music-on").addEventListener("change", updateMusic);
map.on("moveend zoomend", updateMusic);
document.addEventListener("visibilitychange", updateMusic); // quiet in a background tab
