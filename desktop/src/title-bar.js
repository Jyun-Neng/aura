// The Mac app has no title bar: the wallpaper runs behind the window buttons.
// This leaves room for them, and makes that strip move the window.
document.addEventListener('DOMContentLoaded', () => {
  const style = document.createElement('style');
  style.textContent = `
    body { padding-top: 34px !important; }
    #title-bar { position: fixed; inset: 0 0 auto; height: 34px; }
  `;
  document.head.append(style);

  const strip = document.createElement('div');
  strip.id = 'title-bar';
  strip.setAttribute('data-tauri-drag-region', '');
  document.body.append(strip);
});
