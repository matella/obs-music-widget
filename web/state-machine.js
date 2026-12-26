/**
 * Pure state machine governing the OBS Music Widget lifecycle:
 *   hidden -> expanded (Hero, for expandMs) -> compact (Sleek Pill)
 *   any visible -> pause/stop -> grace wait (hideDelayMs) -> hidden
 *   song switch while visible -> re-expand (Hero, for expandMs) -> compact
 */
export function createWidgetController({
  expandMs = 5000,
  hideDelayMs = 1500,
  onStateChange = () => {},
  setTimer = (fn, ms) => setTimeout(fn, ms),
  clearTimer = (id) => clearTimeout(id),
} = {}) {
  let state = 'hidden';
  let currentTrackId = '';
  let currentTrack = null;
  let shrinkTimer = null;
  let hideTimer = null;

  function cancelShrink() {
    if (shrinkTimer !== null) {
      clearTimer(shrinkTimer);
      shrinkTimer = null;
    }
  }

  function cancelHide() {
    if (hideTimer !== null) {
      clearTimer(hideTimer);
      hideTimer = null;
    }
  }

  function enterExpanded(track, songChanged) {
    cancelShrink();
    cancelHide();
    state = 'expanded';
    currentTrack = track;
    currentTrackId = track.trackId || `${track.source}|${track.title}|${track.artist}`;
    onStateChange({ state, track, songChanged });

    shrinkTimer = setTimer(() => {
      shrinkTimer = null;
      if (state === 'expanded') {
        state = 'compact';
        onStateChange({ state, track: currentTrack, songChanged: false });
      }
    }, expandMs);
  }

  function enterHidden() {
    cancelShrink();
    cancelHide();
    if (state === 'hidden') return;
    state = 'hidden';
    onStateChange({ state, track: currentTrack, songChanged: false });
  }

  function onTrackEvent(snapshot) {
    const isPlaying = Boolean(snapshot && snapshot.playing && snapshot.title && snapshot.title.trim());

    if (isPlaying) {
      cancelHide();
      const nextId =
        snapshot.trackId || `${snapshot.source || ''}|${snapshot.title}|${snapshot.artist || ''}`;
      const wasHidden = state === 'hidden';
      const switchedTrack = currentTrackId !== '' && nextId !== currentTrackId;

      if (wasHidden || switchedTrack) {
        enterExpanded(snapshot, switchedTrack);
      } else {
        // Same track resumed during grace period or artwork arrived asynchronously
        const metaChanged =
          !currentTrack ||
          currentTrack.artworkUrl !== snapshot.artworkUrl ||
          currentTrack.hasArtwork !== snapshot.hasArtwork ||
          currentTrack.title !== snapshot.title ||
          currentTrack.artist !== snapshot.artist ||
          currentTrack.sourceLabel !== snapshot.sourceLabel;
        currentTrack = snapshot;
        if (metaChanged) {
          onStateChange({ state, track: currentTrack, songChanged: false });
        }
      }
      return;
    }

    // Not playing: hide after grace delay to prevent flicker during track skips
    if (state === 'hidden' || hideTimer !== null) {
      return;
    }

    if (hideDelayMs <= 0) {
      enterHidden();
    } else {
      hideTimer = setTimer(() => {
        hideTimer = null;
        enterHidden();
      }, hideDelayMs);
    }
  }

  function getState() {
    return { state, track: currentTrack, trackId: currentTrackId };
  }

  function destroy() {
    cancelShrink();
    cancelHide();
  }

  return { onTrackEvent, getState, destroy };
}
