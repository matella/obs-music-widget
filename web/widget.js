import { createWidgetController } from '/assets/state-machine.js';

const params = new URLSearchParams(window.location.search);

const VALID_THEMES = ['generic', 'xmas', 'newyear', 'lunar', 'halloween', 'sakura'];
const rawTheme = (params.get('theme') || 'generic').toLowerCase();
const theme = VALID_THEMES.includes(rawTheme) ? rawTheme : 'generic';
const align = (params.get('align') || 'left').toLowerCase() === 'right' ? 'right' : 'left';
const vinylEnabled = params.get('vinyl') === '1' || params.get('vinyl') === 'true';
const expandSec = clampNumber(parseFloat(params.get('expand') ?? '5'), 1, 30, 5);
const hideDelaySec = clampNumber(parseFloat(params.get('hideDelay') ?? '1.5'), 0, 10, 1.5);
const isPreviewEmbed = params.get('preview') === '1';
const isDemo = params.get('demo') === '1';

const stage = document.getElementById('stage');
const anchor = document.getElementById('widgetAnchor');
const widgetCard = document.getElementById('widgetCard');
const artFrame = document.getElementById('artFrame');
const artImgA = document.getElementById('artImgA');
const artImgB = document.getElementById('artImgB');
const metaBox = document.getElementById('metaBox');
const sourceLabelEl = document.getElementById('sourceLabel');
const trackTitleEl = document.getElementById('trackTitle');
const trackArtistEl = document.getElementById('trackArtist');
const titleClip = document.getElementById('titleClip');
const titleTrack = document.getElementById('titleTrack');
const artistClip = document.getElementById('artistClip');
const artistTrack = document.getElementById('artistTrack');

stage.classList.toggle('align-right', align === 'right');
stage.classList.toggle('align-left', align !== 'right');
for (const t of VALID_THEMES) {
  anchor.classList.toggle(`theme-${t}`, theme === t);
}
anchor.classList.toggle('vinyl-enabled', vinylEnabled);

let activeImg = artImgA;
let standbyImg = artImgB;
let lastArtworkUrl = '';
let supportsDisplayTransition;

function clampNumber(val, min, max, fallback) {
  if (!Number.isFinite(val)) return fallback;
  return Math.min(max, Math.max(min, val));
}

function canTransitionDisplay() {
  if (supportsDisplayTransition !== undefined) return supportsDisplayTransition;
  if (!window.CSS?.supports?.('transition-behavior', 'allow-discrete') || !document.body) {
    supportsDisplayTransition = false;
    return false;
  }
  const probe = document.createElement('div');
  probe.style.cssText = 'transition: display 1s allow-discrete !important; display: block;';
  document.body.appendChild(probe);
  getComputedStyle(probe).display;
  probe.style.display = 'none';
  supportsDisplayTransition = getComputedStyle(probe).display === 'block';
  probe.remove();
  return supportsDisplayTransition;
}

function showAnchor() {
  anchor.removeAttribute('data-closing');
  anchor.hidden = false;
}

async function hideAnchor() {
  if (anchor.hidden) return;
  if (canTransitionDisplay()) {
    anchor.hidden = true;
    return;
  }
  anchor.setAttribute('data-closing', '');
  const animations = anchor.getAnimations();
  if (animations.length > 0) {
    await Promise.race([
      Promise.allSettled(animations.map((a) => a.finished)),
      new Promise((r) => setTimeout(r, 700)),
    ]);
  }
  if (anchor.hasAttribute('data-closing')) {
    anchor.removeAttribute('data-closing');
    anchor.hidden = true;
  }
}

function sourceAccentColor(source) {
  if (source === 'youtube_music') return '#ff2d55';
  if (source === 'spotify') return '#1db954';
  return '#38bdf8';
}

function applySourceTheme(source, label) {
  const accent = sourceAccentColor(source);
  document.documentElement.style.setProperty('--source-color', accent);
  sourceLabelEl.textContent = label || 'Music';
}

function extractGlowFromImage(img, fallbackHex) {
  try {
    const canvas = document.createElement('canvas');
    canvas.width = 16;
    canvas.height = 16;
    const ctx = canvas.getContext('2d', { willReadFrequently: true });
    if (!ctx) return;
    ctx.drawImage(img, 0, 0, 16, 16);
    const data = ctx.getImageData(0, 0, 16, 16).data;

    let rSum = 0;
    let gSum = 0;
    let bSum = 0;
    let weightSum = 0;

    for (let i = 0; i < data.length; i += 4) {
      const r = data[i];
      const g = data[i + 1];
      const b = data[i + 2];
      const max = Math.max(r, g, b);
      const min = Math.min(r, g, b);
      const sat = max === 0 ? 0 : (max - min) / max;
      const lum = (r + g + b) / 3;
      if (lum < 25 || lum > 240) continue;
      const weight = 0.25 + sat * 2.5;
      rSum += r * weight;
      gSum += g * weight;
      bSum += b * weight;
      weightSum += weight;
    }

    if (weightSum > 0) {
      const r = Math.round(rSum / weightSum);
      const g = Math.round(gSum / weightSum);
      const b = Math.round(bSum / weightSum);
      document.documentElement.style.setProperty('--glow-color', `rgba(${r}, ${g}, ${b}, 0.36)`);
      return;
    }
  } catch {
    // Canvas tainted or unavailable -> use source color fallback
  }
  document.documentElement.style.setProperty('--glow-color', hexToRgba(fallbackHex, 0.30));
}

function hexToRgba(hex, alpha) {
  const clean = hex.replace('#', '');
  const n = parseInt(clean, 16);
  const r = (n >> 16) & 255;
  const g = (n >> 8) & 255;
  const b = n & 255;
  return `rgba(${r}, ${g}, ${b}, ${alpha})`;
}

function updateArtwork(track) {
  const accent = sourceAccentColor(track.source);
  if (!track.hasArtwork || !track.artworkUrl) {
    lastArtworkUrl = '';
    artImgA.classList.remove('is-active');
    artImgB.classList.remove('is-active');
    artFrame.classList.add('show-fallback');
    document.documentElement.style.setProperty('--glow-color', hexToRgba(accent, 0.30));
    return;
  }

  if (track.artworkUrl === lastArtworkUrl) return;
  lastArtworkUrl = track.artworkUrl;

  const target = standbyImg;
  const previous = activeImg;
  target.onload = () => {
    artFrame.classList.remove('show-fallback');
    target.classList.add('is-active');
    previous.classList.remove('is-active');
    activeImg = target;
    standbyImg = previous;
    extractGlowFromImage(target, accent);
  };
  target.onerror = () => {
    artFrame.classList.add('show-fallback');
    document.documentElement.style.setProperty('--glow-color', hexToRgba(accent, 0.30));
  };
  target.src = track.artworkUrl;
}

function refreshMarquee(clipEl, trackEl) {
  clipEl.classList.remove('is-overflowing');
  clipEl.style.removeProperty('--marquee-dist');
  clipEl.style.removeProperty('--marquee-dur');

  const overflow = trackEl.scrollWidth - clipEl.clientWidth;
  if (overflow > 6) {
    const dist = overflow + 14;
    const dur = Math.max(7, Math.min(22, dist / 26 + 4));
    clipEl.style.setProperty('--marquee-dist', `${dist}px`);
    clipEl.style.setProperty('--marquee-dur', `${dur.toFixed(1)}s`);
    clipEl.classList.add('is-overflowing');
  }
}

function scheduleMarqueeCheck() {
  requestAnimationFrame(() => {
    refreshMarquee(titleClip, titleTrack);
    refreshMarquee(artistClip, artistTrack);
  });
  // Re-measure after expanded <-> compact width morph finishes
  setTimeout(() => {
    refreshMarquee(titleClip, titleTrack);
    refreshMarquee(artistClip, artistTrack);
  }, 660);
}

function triggerSongSwapAnimations() {
  metaBox.classList.remove('swap-anim');
  widgetCard.classList.remove('song-flash');
  void metaBox.offsetWidth;
  metaBox.classList.add('swap-anim');
  widgetCard.classList.add('song-flash');
}

const controller = createWidgetController({
  expandMs: expandSec * 1000,
  hideDelayMs: hideDelaySec * 1000,
  onStateChange: ({ state, track, songChanged }) => {
    if (state === 'hidden') {
      anchor.classList.remove('state-expanded', 'state-compact');
      anchor.classList.add('state-hidden');
      hideAnchor();
      return;
    }

    if (track) {
      applySourceTheme(track.source, track.sourceLabel);
      trackTitleEl.textContent = track.title || '';
      trackArtistEl.textContent = track.artist || '';
      updateArtwork(track);
    }

    anchor.classList.remove('state-hidden', 'state-expanded', 'state-compact');
    anchor.classList.add(state === 'expanded' ? 'state-expanded' : 'state-compact');
    showAnchor();

    if (songChanged) {
      triggerSongSwapAnimations();
    }

    scheduleMarqueeCheck();
  },
});

// ==========================================================================
// Live SSE Connection with Auto-Reconnect (for OBS Browser Source)
// ==========================================================================
let eventSource = null;
let reconnectTimer = null;
let manualSimulationActive = false;

async function fetchSnapshotOnce() {
  try {
    const res = await fetch('/api/now-playing', { cache: 'no-store' });
    if (res.ok && !manualSimulationActive) {
      const data = await res.json();
      controller.onTrackEvent(data);
    }
  } catch {
    // Server temporarily unreachable; SSE reconnect loop will retry
  }
}

function connectSse() {
  if (eventSource) {
    eventSource.close();
    eventSource = null;
  }
  if (reconnectTimer) {
    clearTimeout(reconnectTimer);
    reconnectTimer = null;
  }

  eventSource = new EventSource('/api/events');
  eventSource.addEventListener('track', (ev) => {
    if (manualSimulationActive) return;
    try {
      const data = JSON.parse(ev.data);
      controller.onTrackEvent(data);
    } catch {
      // Ignore malformed frame
    }
  });

  eventSource.onerror = () => {
    if (eventSource) {
      eventSource.close();
      eventSource = null;
    }
    reconnectTimer = setTimeout(connectSse, 2000);
  };
}

// ==========================================================================
// Preview / Demo Hooks (used by /preview page or ?demo=1)
// ==========================================================================
function svgDataUrl(svg) {
  return 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(svg);
}

const DEMO_TRACKS = [
  {
    playing: true,
    source: 'spotify',
    sourceLabel: 'Spotify',
    title: 'Midnight City',
    artist: 'M83',
    trackId: 'demo-1',
    hasArtwork: true,
    artworkUrl: svgDataUrl(
      '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 120"><defs><linearGradient id="a" x1="0" y1="0" x2="1" y2="1"><stop offset="0%" stop-color="#312e81"/><stop offset="55%" stop-color="#ec4899"/><stop offset="100%" stop-color="#0ea5e9"/></linearGradient></defs><rect width="120" height="120" fill="url(#a)"/><circle cx="60" cy="48" r="24" fill="#fde047" opacity="0.9"/><path d="M0 86 Q30 68 60 84 T120 80 L120 120 L0 120 Z" fill="#0f172a" opacity="0.86"/></svg>'
    ),
  },
  {
    playing: true,
    source: 'youtube_music',
    sourceLabel: 'YouTube Music',
    title: 'Last Christmas',
    artist: 'Wham!',
    trackId: 'demo-2',
    hasArtwork: true,
    artworkUrl: svgDataUrl(
      '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 120"><defs><linearGradient id="b" x1="0" y1="0" x2="1" y2="1"><stop offset="0%" stop-color="#991b1b"/><stop offset="100%" stop-color="#065f46"/></linearGradient></defs><rect width="120" height="120" fill="url(#b)"/><polygon points="60,20 88,68 32,68" fill="#10b981"/><polygon points="60,40 94,92 26,92" fill="#059669"/><circle cx="60" cy="18" r="6" fill="#fbbf24"/><rect x="53" y="92" width="14" height="15" fill="#78350f"/></svg>'
    ),
  },
  {
    playing: true,
    source: 'spotify',
    sourceLabel: 'Spotify',
    title: 'Instant Crush (feat. Julian Casablancas)',
    artist: 'Daft Punk',
    trackId: 'demo-3',
    hasArtwork: true,
    artworkUrl: svgDataUrl(
      '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 120"><defs><linearGradient id="c" x1="0" y1="0" x2="1" y2="1"><stop offset="0%" stop-color="#18181b"/><stop offset="100%" stop-color="#f59e0b"/></linearGradient></defs><rect width="120" height="120" fill="url(#c)"/><circle cx="60" cy="60" r="32" fill="none" stroke="#fef3c7" stroke-width="6"/><circle cx="60" cy="60" r="11" fill="#fef3c7"/></svg>'
    ),
  },
  {
    playing: true,
    source: 'youtube_music',
    sourceLabel: 'YouTube Music',
    title: 'Snowman',
    artist: 'Sia',
    trackId: 'demo-4',
    hasArtwork: true,
    artworkUrl: svgDataUrl(
      '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 120"><defs><linearGradient id="d" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#0284c7"/><stop offset="100%" stop-color="#1e293b"/></linearGradient></defs><rect width="120" height="120" fill="url(#d)"/><circle cx="60" cy="82" r="22" fill="#f8fafc"/><circle cx="60" cy="48" r="14" fill="#f8fafc"/><rect x="46" y="30" width="28" height="6" rx="2" fill="#ef4444"/></svg>'
    ),
  },
];

let demoIdx = 0;

if (isPreviewEmbed) {
  window.addEventListener('message', (ev) => {
    if (ev.origin !== window.location.origin) return;
    const msg = ev.data;
    if (!msg || typeof msg !== 'object') return;

    if (msg.type === 'simulate-track') {
      manualSimulationActive = true;
      const track = msg.track || DEMO_TRACKS[demoIdx++ % DEMO_TRACKS.length];
      controller.onTrackEvent(track);
    } else if (msg.type === 'simulate-pause') {
      manualSimulationActive = true;
      controller.onTrackEvent({ playing: false, title: '' });
    } else if (msg.type === 'simulate-resume') {
      manualSimulationActive = true;
      const cur = DEMO_TRACKS[(demoIdx === 0 ? 0 : demoIdx - 1) % DEMO_TRACKS.length];
      controller.onTrackEvent(cur);
    } else if (msg.type === 'use-live') {
      manualSimulationActive = false;
      fetchSnapshotOnce();
    }
  });
}

if (isDemo) {
  manualSimulationActive = true;
  controller.onTrackEvent(DEMO_TRACKS[0]);
  setInterval(() => {
    demoIdx = (demoIdx + 1) % DEMO_TRACKS.length;
    controller.onTrackEvent(DEMO_TRACKS[demoIdx]);
  }, (expandSec + 5) * 1000);
} else {
  fetchSnapshotOnce();
  connectSse();
}
