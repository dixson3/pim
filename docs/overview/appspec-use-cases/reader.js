// MIT — James Dixson (dixson3), 2026.
document.addEventListener('DOMContentLoaded', () => {
  const article = document.getElementById('article');
  const words = article.textContent.trim().split(/\s+/).length;
  document.getElementById('reading-time').textContent = `${Math.ceil(words / 220)} min read`;
  const progress = document.getElementById('reading-progress');
  const links = [...document.querySelectorAll('#TOC a')];
  const sections = [...article.querySelectorAll('h2[id]')];
  const updatePosition = () => {
    const range = document.documentElement.scrollHeight - window.innerHeight;
    progress.style.width = `${range > 0 ? Math.min(100, window.scrollY / range * 100) : 100}%`;
    const current = sections.findLast(section => section.getBoundingClientRect().top <= 120);
    for (const link of links) {
      if (current && link.hash === `#${current.id}`) link.setAttribute('aria-current', 'location');
      else link.removeAttribute('aria-current');
    }
  };
  window.addEventListener('scroll', updatePosition, {passive: true});
  window.addEventListener('resize', updatePosition);
  updatePosition();

  const dialog = document.createElement('dialog');
  dialog.className = 'diagram-dialog';
  dialog.setAttribute('aria-labelledby', 'diagram-title');
  dialog.innerHTML = `<div class="diagram-toolbar"><strong id="diagram-title">Diagram</strong><button type="button" data-action="out" aria-label="Zoom out">−</button><button type="button" data-action="in" aria-label="Zoom in">+</button><button type="button" data-action="fit">Fit width</button><button type="button" data-action="close">Close</button></div><div class="diagram-canvas"><img alt=""></div>`;
  document.body.append(dialog);
  const canvas = dialog.querySelector('.diagram-canvas');
  const expanded = dialog.querySelector('img');
  let scale = 1;
  const resizeImage = () => { expanded.style.width = `${Math.max(240, canvas.clientWidth - 48) * scale}px`; };
  const openDiagram = image => {
    expanded.src = image.src;
    expanded.alt = image.alt;
    document.getElementById('diagram-title').textContent = image.closest('figure').querySelector('figcaption')?.textContent || 'Diagram';
    scale = 1;
    dialog.showModal();
    resizeImage();
    canvas.scrollTo(0, 0);
  };
  dialog.addEventListener('click', event => {
    const action = event.target.closest('button')?.dataset.action;
    if (action === 'close') dialog.close();
    if (action === 'in') scale = Math.min(4, scale * 1.3);
    if (action === 'out') scale = Math.max(0.4, scale / 1.3);
    if (action === 'fit') scale = 1;
    if (action && action !== 'close') resizeImage();
  });
  window.addEventListener('resize', () => { if (dialog.open) resizeImage(); });
  for (const image of article.querySelectorAll('figure img')) {
    image.dataset.expandable = 'true';
    image.addEventListener('click', () => openDiagram(image));
    const button = document.createElement('button');
    button.type = 'button';
    button.className = 'figure-expand';
    button.textContent = 'Expand diagram ↗';
    button.addEventListener('click', () => openDiagram(image));
    image.closest('figure').append(button);
  }
});
