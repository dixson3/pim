// Progressive enhancement: without this file, navigation remains ordinary anchors.
(() => {
  const tabs = [...document.querySelectorAll('#tabs a')];
  const sections = [...document.querySelectorAll('main > section')];
  const list = document.getElementById('tabs');
  if (!list || tabs.length !== sections.length) return;
  const activate = () => {
    let id;
    try { id = decodeURIComponent(location.hash.slice(1)); }
    catch { id = ''; }
    const target = document.getElementById(id);
    const section = target?.closest('main > section') || sections[0];
    sections.forEach((panel, i) => {
      const selected = panel === section;
      panel.hidden = !selected;
      tabs[i].setAttribute('aria-selected', String(selected));
      tabs[i].tabIndex = selected ? 0 : -1;
    });
    if (target?.tagName === 'DETAILS') target.open = true;
    if (target && target !== section && target.id !== 'main') {
      requestAnimationFrame(() => target.scrollIntoView({block:'start'}));
    }
  };
  list.setAttribute('role', 'tablist');
  list.setAttribute('aria-label', 'PIM overview sections');
  tabs.forEach((tab, i) => {
    tab.setAttribute('role', 'tab');
    tab.setAttribute('aria-controls', sections[i].id);
    sections[i].setAttribute('role', 'tabpanel');
    sections[i].setAttribute('aria-labelledby', tab.id);
    sections[i].tabIndex = 0;
    tab.addEventListener('click', event => {
      event.preventDefault();
      history.pushState(null, '', tab.hash);
      activate();
    });
    tab.addEventListener('keydown', event => {
      let next;
      if (event.key === 'ArrowRight') next = (i + 1) % tabs.length;
      if (event.key === 'ArrowLeft') next = (i + tabs.length - 1) % tabs.length;
      if (event.key === 'Home') next = 0;
      if (event.key === 'End') next = tabs.length - 1;
      if (event.key === ' ') next = i;
      if (next === undefined) return;
      event.preventDefault();
      tabs[next].focus();
      tabs[next].click();
    });
  });
  document.documentElement.classList.add('enhanced');
  addEventListener('hashchange', activate);
  addEventListener('popstate', activate);
  activate();
})();
