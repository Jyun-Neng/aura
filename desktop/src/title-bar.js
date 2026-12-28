// The Mac app has no title bar, and its window is the glass: the frame that a
// browser shows around it is gone. The sidebar leaves room for the window
// buttons, and a strip along the top moves the window.
document.addEventListener('DOMContentLoaded', () => {
  const style = document.createElement('style');
  style.textContent = `
    body { padding: 0; }
    .window { border-radius: 0; box-shadow: none; }
    .side { padding-top: 48px; }
    #title-bar { position: fixed; inset: 0 0 auto; height: 28px; }
    @media (max-width: 820px) { .side { padding-top: 34px; } }
  `;
  document.head.append(style);

  const strip = document.createElement('div');
  strip.id = 'title-bar';
  strip.setAttribute('data-tauri-drag-region', '');
  document.body.append(strip);
});
