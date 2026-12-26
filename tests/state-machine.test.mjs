import test from 'node:test';
import assert from 'node:assert/strict';
import { createWidgetController } from '../web/state-machine.js';

function createFakeClock() {
  let now = 0;
  let nextId = 1;
  const timers = new Map();

  return {
    setTimer(fn, ms) {
      const id = nextId++;
      timers.set(id, { at: now + ms, fn });
      return id;
    },
    clearTimer(id) {
      timers.delete(id);
    },
    advance(ms) {
      const target = now + ms;
      while (true) {
        let earliestId = null;
        let earliest = null;
        for (const [id, entry] of timers.entries()) {
          if (entry.at <= target && (!earliest || entry.at < earliest.at)) {
            earliest = entry;
            earliestId = id;
          }
        }
        if (!earliest) break;
        timers.delete(earliestId);
        now = earliest.at;
        earliest.fn();
      }
      now = target;
    },
  };
}

const songA = {
  playing: true,
  trackId: 'Spotify|midnight city|m83',
  source: 'spotify',
  sourceLabel: 'Spotify',
  title: 'Midnight City',
  artist: 'M83',
  hasArtwork: true,
  artworkUrl: '/api/artwork?v=1',
};

const songB = {
  playing: true,
  trackId: 'YoutubeMusic|last christmas|wham!',
  source: 'youtube_music',
  sourceLabel: 'YouTube Music',
  title: 'Last Christmas',
  artist: 'Wham!',
  hasArtwork: true,
  artworkUrl: '/api/artwork?v=2',
};

const pausedA = { ...songA, playing: false };

test('initial song expands for expandMs then shrinks to compact', () => {
  const clock = createFakeClock();
  const events = [];
  const ctrl = createWidgetController({
    expandMs: 5000,
    hideDelayMs: 1500,
    onStateChange: (e) => events.push(e),
    setTimer: clock.setTimer,
    clearTimer: clock.clearTimer,
  });

  ctrl.onTrackEvent(songA);
  assert.equal(ctrl.getState().state, 'expanded');
  assert.equal(events.length, 1);
  assert.equal(events[0].songChanged, false);

  clock.advance(4999);
  assert.equal(ctrl.getState().state, 'expanded');

  clock.advance(1);
  assert.equal(ctrl.getState().state, 'compact');
  assert.equal(events.length, 2);
});

test('switching songs while compact re-expands and shrinks again', () => {
  const clock = createFakeClock();
  const events = [];
  const ctrl = createWidgetController({
    expandMs: 4000,
    hideDelayMs: 1500,
    onStateChange: (e) => events.push(e),
    setTimer: clock.setTimer,
    clearTimer: clock.clearTimer,
  });

  ctrl.onTrackEvent(songA);
  clock.advance(4000);
  assert.equal(ctrl.getState().state, 'compact');

  ctrl.onTrackEvent(songB);
  assert.equal(ctrl.getState().state, 'expanded');
  assert.equal(events.at(-1).songChanged, true);
  assert.equal(events.at(-1).track.title, 'Last Christmas');

  clock.advance(4000);
  assert.equal(ctrl.getState().state, 'compact');
});

test('brief pause during track skip does not hide-flicker the widget', () => {
  const clock = createFakeClock();
  const states = [];
  const ctrl = createWidgetController({
    expandMs: 5000,
    hideDelayMs: 1500,
    onStateChange: (e) => states.push(e.state),
    setTimer: clock.setTimer,
    clearTimer: clock.clearTimer,
  });

  ctrl.onTrackEvent(songA);
  clock.advance(5000);
  assert.equal(ctrl.getState().state, 'compact');

  // Skip causes brief paused event for 600ms, then songB starts
  ctrl.onTrackEvent(pausedA);
  clock.advance(600);
  assert.equal(ctrl.getState().state, 'compact');

  ctrl.onTrackEvent(songB);
  assert.equal(ctrl.getState().state, 'expanded');
  assert.ok(!states.includes('hidden'), 'widget must never hide during a quick track skip');
});

test('pausing longer than hideDelayMs hides widget, resuming re-expands', () => {
  const clock = createFakeClock();
  const ctrl = createWidgetController({
    expandMs: 5000,
    hideDelayMs: 1500,
    setTimer: clock.setTimer,
    clearTimer: clock.clearTimer,
  });

  ctrl.onTrackEvent(songA);
  clock.advance(5000);
  assert.equal(ctrl.getState().state, 'compact');

  ctrl.onTrackEvent(pausedA);
  clock.advance(1499);
  assert.equal(ctrl.getState().state, 'compact');

  clock.advance(1);
  assert.equal(ctrl.getState().state, 'hidden');

  // Resuming after hidden pops back in expanded
  ctrl.onTrackEvent(songA);
  assert.equal(ctrl.getState().state, 'expanded');
});

test('same track resuming before hideDelayMs stays in compact without re-expanding', () => {
  const clock = createFakeClock();
  const ctrl = createWidgetController({
    expandMs: 5000,
    hideDelayMs: 1500,
    setTimer: clock.setTimer,
    clearTimer: clock.clearTimer,
  });

  ctrl.onTrackEvent(songA);
  clock.advance(5000);
  assert.equal(ctrl.getState().state, 'compact');

  ctrl.onTrackEvent(pausedA);
  clock.advance(500);
  ctrl.onTrackEvent(songA);
  assert.equal(ctrl.getState().state, 'compact');

  clock.advance(2000);
  assert.equal(ctrl.getState().state, 'compact');
});
