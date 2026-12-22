/** The browser menu ("Reload", "Print") belongs to a web page. It stays only where copying and pasting is useful. */
export function limitContextMenu() {
  window.addEventListener("contextmenu", (event) => {
    const { target } = event;
    const inField = target instanceof Element && target.closest("input, textarea") !== null;
    const hasSelection = window.getSelection()?.isCollapsed === false;
    if (!inField && !hasSelection) event.preventDefault();
  });
}
