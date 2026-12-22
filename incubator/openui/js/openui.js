// OpenUI optional behaviours (no dependencies)

export function setTheme(theme) {
  const root = document.documentElement;
  if (theme === 'system') root.removeAttribute('data-theme');
  else root.setAttribute('data-theme', theme);
}

export function currentTheme() {
  const t = document.documentElement.getAttribute('data-theme');
  if (t) return t;
  return matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
}

export function splitter(handle, target, { min = 120, max = 800, horizontal = false, side = 'before', onResize } = {}) {
  handle.setAttribute('role', 'separator');
  handle.setAttribute('aria-orientation', horizontal ? 'horizontal' : 'vertical');
  handle.tabIndex = 0;
  const size = () => (horizontal ? target.getBoundingClientRect().height : target.getBoundingClientRect().width);
  const apply = (px) => {
    const v = Math.max(min, Math.min(max, Math.round(px)));
    target.style.flex = `0 0 ${v}px`;
    handle.setAttribute('aria-valuenow', String(v));
    onResize?.(v);
  };
  handle.addEventListener('pointerdown', (e) => {
    e.preventDefault();
    const start = horizontal ? e.clientY : e.clientX;
    const base = size();
    const sign = side === 'before' ? 1 : -1;
    handle.setPointerCapture(e.pointerId);
    handle.classList.add('ou-dragging');
    const move = (ev) => apply(base + sign * ((horizontal ? ev.clientY : ev.clientX) - start));
    const up = () => {
      handle.classList.remove('ou-dragging');
      handle.removeEventListener('pointermove', move);
      handle.removeEventListener('pointerup', up);
    };
    handle.addEventListener('pointermove', move);
    handle.addEventListener('pointerup', up);
  });
  handle.addEventListener('keydown', (e) => {
    const step = e.shiftKey ? 40 : 10;
    const sign = side === 'before' ? 1 : -1;
    if (e.key === (horizontal ? 'ArrowDown' : 'ArrowRight')) { apply(size() + step * sign); e.preventDefault(); }
    if (e.key === (horizontal ? 'ArrowUp' : 'ArrowLeft')) { apply(size() - step * sign); e.preventDefault(); }
  });
}

export function tabs(list, onChange) {
  const items = [...list.querySelectorAll('[role="tab"]')];
  const select = (tab, focus) => {
    for (const t of items) {
      const on = t === tab;
      t.setAttribute('aria-selected', String(on));
      t.tabIndex = on ? 0 : -1;
      const panel = document.getElementById(t.getAttribute('aria-controls'));
      if (panel) panel.hidden = !on;
    }
    if (focus) tab.focus();
    onChange?.(tab);
  };
  for (const t of items) t.addEventListener('click', () => select(t));
  list.addEventListener('keydown', (e) => {
    const i = items.indexOf(document.activeElement);
    if (i < 0) return;
    if (e.key === 'ArrowRight') select(items[(i + 1) % items.length], true);
    else if (e.key === 'ArrowLeft') select(items[(i - 1 + items.length) % items.length], true);
    else if (e.key === 'Home') select(items[0], true);
    else if (e.key === 'End') select(items[items.length - 1], true);
    else return;
    e.preventDefault();
  });
  const sel = items.find((t) => t.getAttribute('aria-selected') === 'true') ?? items[0];
  if (sel) select(sel);
}

export function tree(root, onSelect) {
  const visible = () => [...root.querySelectorAll('[role="treeitem"]')].filter((el) => el.offsetParent !== null);
  const select = (item, focus = true) => {
    for (const el of root.querySelectorAll('[role="treeitem"]')) { el.setAttribute('aria-selected', 'false'); el.tabIndex = -1; }
    item.setAttribute('aria-selected', 'true');
    item.tabIndex = 0;
    if (focus) item.focus();
    onSelect?.(item);
  };
  const toggle = (item, open) => {
    if (!item.hasAttribute('aria-expanded')) return false;
    const next = open ?? item.getAttribute('aria-expanded') !== 'true';
    item.setAttribute('aria-expanded', String(next));
    return true;
  };
  root.addEventListener('click', (e) => {
    const row = e.target.closest('.ou-row');
    if (!row) return;
    const item = row.parentElement;
    if (e.target.closest('.ou-twisty')) toggle(item);
    select(item);
  });
  root.addEventListener('dblclick', (e) => { const row = e.target.closest('.ou-row'); if (row) toggle(row.parentElement); });
  root.addEventListener('keydown', (e) => {
    const cur = document.activeElement.closest('[role="treeitem"]');
    if (!cur) return;
    const list = visible();
    const i = list.indexOf(cur);
    if (e.key === 'ArrowDown' && list[i + 1]) select(list[i + 1]);
    else if (e.key === 'ArrowUp' && list[i - 1]) select(list[i - 1]);
    else if (e.key === 'ArrowRight') { if (cur.getAttribute('aria-expanded') === 'false') toggle(cur, true); else if (list[i + 1]) select(list[i + 1]); }
    else if (e.key === 'ArrowLeft') { if (cur.getAttribute('aria-expanded') === 'true') toggle(cur, false); else { const p = cur.parentElement.closest('[role="treeitem"]'); if (p) select(p); } }
    else if (e.key === 'Home') select(list[0]);
    else if (e.key === 'End') select(list[list.length - 1]);
    else if (e.key === 'Enter') toggle(cur);
    else return;
    e.preventDefault();
  });
  const first = root.querySelector('[role="treeitem"][aria-selected="true"]') ?? root.querySelector('[role="treeitem"]');
  if (first) first.tabIndex = 0;
}

export function sortableTable(table, rows, renderRow) {
  const heads = [...table.querySelectorAll('th[data-key]')];
  let key = null;
  let dir = 1;
  const draw = () => {
    const data = [...rows];
    if (key) data.sort((a, b) => (a[key] > b[key] ? dir : a[key] < b[key] ? -dir : 0));
    table.tBodies[0].replaceChildren(...data.map(renderRow));
  };
  for (const th of heads) {
    th.setAttribute('aria-sort', 'none');
    th.tabIndex = 0;
    const act = () => {
      dir = key === th.dataset.key ? -dir : 1;
      key = th.dataset.key;
      for (const h of heads) h.setAttribute('aria-sort', h === th ? (dir > 0 ? 'ascending' : 'descending') : 'none');
      draw();
    };
    th.addEventListener('click', act);
    th.addEventListener('keydown', (e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); act(); } });
  }
  draw();
}

export function menubar(bar, menus) {
  let open = null;
  const close = () => {
    if (!open) return;
    open.menu.remove();
    open.button.setAttribute('aria-expanded', 'false');
    open = null;
  };
  const show = (button, focusFirst) => {
    close();
    const items = menus[button.dataset.menu] ?? [];
    const menu = document.createElement('div');
    menu.className = 'ou-menu';
    menu.setAttribute('role', 'menu');
    for (const it of items) {
      if (it === '-') { menu.append(document.createElement('hr')); continue; }
      const b = document.createElement('button');
      b.setAttribute('role', 'menuitem');
      b.tabIndex = -1;
      b.textContent = it.label;
      if (it.disabled) b.setAttribute('aria-disabled', 'true');
      if (it.shortcut) { const k = document.createElement('kbd'); k.textContent = it.shortcut; b.append(k); }
      b.addEventListener('click', () => { if (it.disabled) return; close(); it.run?.(); });
      menu.append(b);
    }
    const r = button.getBoundingClientRect();
    menu.style.left = `${r.left}px`;
    menu.style.top = `${r.bottom + 2}px`;
    document.body.append(menu);
    button.setAttribute('aria-expanded', 'true');
    open = { button, menu };
    menu.addEventListener('keydown', (e) => {
      const list = [...menu.querySelectorAll('[role="menuitem"]')];
      const i = list.indexOf(document.activeElement);
      if (e.key === 'ArrowDown') list[(i + 1) % list.length].focus();
      else if (e.key === 'ArrowUp') list[(i - 1 + list.length) % list.length].focus();
      else if (e.key === 'Escape') { close(); button.focus(); }
      else if (e.key === 'ArrowRight' || e.key === 'ArrowLeft') {
        const bs = [...bar.querySelectorAll('button[data-menu]')];
        const j = bs.indexOf(button);
        const next = bs[(j + (e.key === 'ArrowRight' ? 1 : -1) + bs.length) % bs.length];
        show(next, true);
      } else return;
      e.preventDefault();
    });
    if (focusFirst) menu.querySelector('[role="menuitem"]')?.focus();
  };
  for (const b of bar.querySelectorAll('button[data-menu]')) {
    b.setAttribute('aria-haspopup', 'menu');
    b.setAttribute('aria-expanded', 'false');
    b.addEventListener('click', () => (open?.button === b ? close() : show(b, false)));
    b.addEventListener('mouseenter', () => { if (open && open.button !== b) show(b, false); });
    b.addEventListener('keydown', (e) => { if (e.key === 'ArrowDown' || e.key === 'Enter' || e.key === ' ') { e.preventDefault(); show(b, true); } });
  }
  document.addEventListener('pointerdown', (e) => { if (open && !open.menu.contains(e.target) && !bar.contains(e.target)) close(); });
  window.addEventListener('blur', close);
  return { close };
}

export function toast(container, { title, text = '', kind = 'info', timeout = 5000 }) {
  const el = document.createElement('div');
  el.className = `ou-toast ou-${kind}`;
  el.setAttribute('role', kind === 'error' ? 'alert' : 'status');
  const dot = document.createElement('span');
  dot.className = `ou-dot ou-${kind}`;
  dot.style.marginTop = '5px';
  const body = document.createElement('div');
  const b = document.createElement('b');
  b.textContent = title;
  body.append(b);
  if (text) { const p = document.createElement('p'); p.textContent = text; body.append(p); }
  const x = document.createElement('button');
  x.className = 'ou-icon-btn';
  x.setAttribute('aria-label', 'Close');
  x.textContent = '×';
  x.style.width = x.style.height = '20px';
  x.addEventListener('click', () => el.remove());
  el.append(dot, body, x);
  container.append(el);
  if (timeout) setTimeout(() => el.remove(), timeout);
  return el;
}

export function shortcuts(map) {
  const norm = (e) => [e.ctrlKey || e.metaKey ? 'Ctrl' : '', e.shiftKey ? 'Shift' : '', e.altKey ? 'Alt' : '', e.key.length === 1 ? e.key.toUpperCase() : e.key].filter(Boolean).join('+');
  const handler = (e) => {
    const fn = map[norm(e)];
    if (!fn) return;
    const t = e.target;
    if (!(e.ctrlKey || e.metaKey) && (t.isContentEditable || /INPUT|TEXTAREA|SELECT/.test(t.tagName))) return;
    e.preventDefault();
    fn(e);
  };
  window.addEventListener('keydown', handler);
  return () => window.removeEventListener('keydown', handler);
}
