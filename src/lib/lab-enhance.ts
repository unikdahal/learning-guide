// Shared accessibility, keyboard navigation, and reduced-motion-safe playback enhancer for interactive visual labs.

export interface LabEnhancerHandle {
  stop: () => void;
  updateProgress?: (fraction: number) => void;
}

export function enhanceLab(root: HTMLElement): LabEnhancerHandle {
  if (root.dataset.enhanced === 'true') {
    return { stop: () => {} };
  }
  root.dataset.enhanced = 'true';

  const prev = root.querySelector<HTMLButtonElement>('[data-prev]');
  const next = root.querySelector<HTMLButtonElement>('[data-next]');
  const reset = root.querySelector<HTMLButtonElement>('[data-reset]');
  const finish = root.querySelector<HTMLButtonElement>('[data-finish]');
  const reducedMotion =
    typeof window !== 'undefined' &&
    typeof window.matchMedia === 'function' &&
    window.matchMedia('(prefers-reduced-motion: reduce)').matches;

  let timer: number | null = null;
  let playBtn: HTMLButtonElement | null = null;

  const stop = () => {
    if (timer !== null) {
      window.clearInterval(timer);
      timer = null;
    }
    if (playBtn) {
      playBtn.textContent = 'Play';
      playBtn.setAttribute('aria-pressed', 'false');
    }
  };

  if (prev && next) {
    if (!root.hasAttribute('tabindex')) root.tabIndex = 0;

    // Inject reduced-motion-safe Play/Pause button next to Next button
    if (!reducedMotion && !root.querySelector('[data-play]')) {
      playBtn = document.createElement('button');
      playBtn.type = 'button';
      playBtn.dataset.play = '';
      playBtn.className = next.className ? `${next.className} qe-play-btn` : 'qe-lab-btn quiet qe-play-btn';
      playBtn.textContent = 'Play';
      playBtn.setAttribute('aria-pressed', 'false');
      playBtn.setAttribute('aria-label', 'Play or pause step-through animation');
      next.insertAdjacentElement('afterend', playBtn);

      playBtn.addEventListener('click', () => {
        if (timer !== null) {
          stop();
          return;
        }
        if (next.disabled && reset) reset.click();
        playBtn!.textContent = 'Pause';
        playBtn!.setAttribute('aria-pressed', 'true');
        timer = window.setInterval(() => {
          if (!root.isConnected || next.disabled) {
            stop();
            return;
          }
          next.click();
        }, 1400);
      });
    }

    // Stop auto-play on any manual control interaction
    const stopOnManual = (e: Event) => {
      if (e.isTrusted && e.target !== playBtn) stop();
    };
    root.addEventListener('click', stopOnManual, true);
    root.addEventListener('change', stopOnManual, true);

    // Keyboard shortcuts: ArrowLeft / ArrowRight / Home / End
    root.addEventListener('keydown', (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      if (target && /^(INPUT|SELECT|TEXTAREA)$/.test(target.tagName)) return;
      if (e.key === 'ArrowRight') {
        e.preventDefault();
        stop();
        if (!next.disabled) next.click();
      } else if (e.key === 'ArrowLeft') {
        e.preventDefault();
        stop();
        if (!prev.disabled) prev.click();
      } else if (e.key === 'Home' && reset) {
        e.preventDefault();
        stop();
        reset.click();
      } else if (e.key === 'End' && finish) {
        e.preventDefault();
        stop();
        finish.click();
      }
    });

    // Subtle keyboard hint for screen-reader and keyboard users
    const controls = root.querySelector<HTMLElement>('[data-controls]');
    if (controls && !controls.querySelector('.qe-kbd-hint')) {
      const hint = document.createElement('p');
      hint.className = 'qe-kbd-hint';
      hint.textContent = 'Tip: Focus this lab and use ← / → keys to step, or Home to reset.';
      controls.append(hint);
    }
  } else {
    // Chip / toggle group keyboard roving support
    const chipGroups = root.querySelectorAll<HTMLElement>('.qe-lab-chips, [role="tablist"], [role="radiogroup"]');
    chipGroups.forEach((group) => {
      group.addEventListener('keydown', (e: KeyboardEvent) => {
        const buttons = [...group.querySelectorAll<HTMLButtonElement>('button:not(:disabled)')];
        if (buttons.length < 2) return;
        const idx = buttons.indexOf(document.activeElement as HTMLButtonElement);
        if (idx === -1) return;
        let nextIdx = -1;
        if (e.key === 'ArrowRight' || e.key === 'ArrowDown') nextIdx = (idx + 1) % buttons.length;
        else if (e.key === 'ArrowLeft' || e.key === 'ArrowUp') nextIdx = (idx - 1 + buttons.length) % buttons.length;
        else if (e.key === 'Home') nextIdx = 0;
        else if (e.key === 'End') nextIdx = buttons.length - 1;
        if (nextIdx !== -1) {
          e.preventDefault();
          buttons[nextIdx].focus();
          buttons[nextIdx].click();
        }
      });
    });
  }

  return { stop };
}
