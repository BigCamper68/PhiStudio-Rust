// Retain native value/binding semantics, replace Android's fullscreen picker.
export function choices(root: HTMLElement, restore: () => void) {
  let close: (() => void) | undefined;
  const dismiss = () => {
    if (!close) return false;
    close();
    return true;
  };
  function show(select: HTMLSelectElement) {
    if (select.disabled || !select.isConnected) return;
    dismiss();
    const sheet = document.createElement('div'),
      menu = document.createElement('div');
    sheet.className = 'choiceShade';
    menu.className = 'choices';
    menu.setAttribute('role', 'listbox');
    const rect = select.getBoundingClientRect();
    const below = innerHeight - rect.bottom > rect.top;
    const available = (below ? innerHeight - rect.bottom : rect.top) - 9;
    menu.style.maxHeight = Math.min(300, Math.max(80, available)) + 'px';
    menu.style.minWidth = Math.min(innerWidth - 16, Math.max(125, rect.width)) + 'px';
    sheet.append(menu);
    root.append(sheet);
    window.Phi.viewport(0, 0, 0, 0);
    close = () => {
      sheet.remove();
      close = undefined;
      restore();
      select.focus({ preventScroll: true });
    };
    sheet.onclick = (e) => {
      if (e.target === sheet) dismiss();
    };
    const buttons = Array.from(select.options, (o, index) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.textContent = o.label;
      b.disabled = o.disabled;
      b.setAttribute('role', 'option');
      b.setAttribute('aria-selected', String(o.selected));
      b.onclick = () => {
        dismiss();
        if (index === select.selectedIndex) return;
        select.selectedIndex = index;
        for (const name of ['input', 'change']) select.dispatchEvent(new Event(name, { bubbles: true }));
      };
      menu.append(b);
      return b;
    });
    menu.style.left = Math.max(8, Math.min(rect.left, innerWidth - menu.offsetWidth - 8)) + 'px';
    menu.style.top =
      Math.max(
        4,
        Math.min(
          innerHeight - menu.offsetHeight - 4,
          below ? rect.bottom + 3 : rect.top - menu.offsetHeight - 3
        )
      ) + 'px';
    const current = buttons[select.selectedIndex] ?? buttons[0];
    current?.focus({ preventScroll: true });
    current?.scrollIntoView({ block: 'nearest' });
  }
  let start: Touch | undefined;
  function handle(e: Event) {
    const s = e.target;
    if (!(s instanceof HTMLSelectElement)) return;
    if (e instanceof TouchEvent) {
      if (e.type === 'touchstart') {
        start = e.touches[0];
        return;
      }
      const end = e.changedTouches[0];
      if (
        !start ||
        start.identifier !== end.identifier ||
        Math.hypot(start.clientX - end.clientX, start.clientY - end.clientY) > 8
      )
        return;
    }
    if (e instanceof KeyboardEvent && !['Enter', ' ', 'ArrowDown', 'ArrowUp'].includes(e.key)) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.type !== 'mousedown') show(s);
  }
  function keyboard(e: KeyboardEvent) {
    if (!close) return;
    e.stopPropagation();
    if (e.key === 'Escape') {
      dismiss();
      return;
    }
    if (!['ArrowDown', 'ArrowUp', 'Tab'].includes(e.key)) return;
    e.preventDefault();
    const items = Array.from(root.querySelectorAll<HTMLButtonElement>('.choices button:enabled'));
    const at = items.indexOf(document.activeElement as HTMLButtonElement);
    items[(at + items.length + (e.key === 'ArrowUp' || e.shiftKey ? -1 : 1)) % items.length]?.focus();
  }
  window.addEventListener('keydown', keyboard, true);
  window.addEventListener('resize', dismiss);
  for (const name of ['mousedown', 'click', 'keydown', 'touchstart', 'touchend'])
    root.addEventListener(name, handle, { capture: true, passive: false });
  return {
    dismiss,
    destroy() {
      dismiss();
      window.removeEventListener('keydown', keyboard, true);
      window.removeEventListener('resize', dismiss);
      for (const name of ['mousedown', 'click', 'keydown', 'touchstart', 'touchend'])
        root.removeEventListener(name, handle, true);
    },
  };
}
