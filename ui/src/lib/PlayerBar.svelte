<!-- Placeholder until media data and controls arrive (T-012, T-013). -->
<footer aria-label="Player">
  <div class="track">
    <div class="cover" aria-hidden="true"></div>
    <span class="title">Nothing playing</span>
  </div>

  <div class="controls">
    <button type="button" aria-label="Previous" title="Previous" disabled>
      <svg viewBox="0 0 24 24" width="20" height="20" fill="currentColor" aria-hidden="true">
        <path d="M6 5h2v14H6zM19 5v14L9 12z" />
      </svg>
    </button>
    <button type="button" aria-label="Play" title="Play" disabled>
      <svg viewBox="0 0 24 24" width="20" height="20" fill="currentColor" aria-hidden="true">
        <path d="M8 5l11 7-11 7z" />
      </svg>
    </button>
    <button type="button" aria-label="Next" title="Next" disabled>
      <svg viewBox="0 0 24 24" width="20" height="20" fill="currentColor" aria-hidden="true">
        <path d="M16 5h2v14h-2zM5 5l10 7-10 7z" />
      </svg>
    </button>
  </div>

  <div class="extra">
    <button type="button" class="eq" disabled>EQ</button>
  </div>
</footer>

<style>
  footer {
    height: 72px;
    flex: none;
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr);
    align-items: center;
    gap: 16px;
    padding: 0 16px;
    background: var(--surface);
    border-top: 1px solid var(--line);
  }

  .track {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
  }

  .cover {
    width: 44px;
    height: 44px;
    flex: none;
    border-radius: var(--radius);
    background: var(--raised);
  }

  .title {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    color: var(--fg-muted);
  }

  .controls {
    display: flex;
    gap: 4px;
  }

  .extra {
    justify-self: end;
  }

  button {
    width: 44px;
    height: 44px;
    display: grid;
    place-items: center;
    padding: 0;
    border: 0;
    border-radius: var(--radius);
    background: transparent;
    color: var(--fg);
    cursor: pointer;
  }

  .eq {
    border: 1px solid var(--line-strong);
  }

  button:disabled {
    opacity: 0.4;
    cursor: default;
  }
</style>
