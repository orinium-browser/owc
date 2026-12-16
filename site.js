// Open the sidebar on wide screens and close it on narrow screens.
// The <details> element starts closed, so the main content is not pushed
// down on phones.
const sidebar = document.querySelector('.sidebar-details');
const wide = window.matchMedia('(min-width: 52.0625rem)');

if (sidebar) {
  sidebar.open = wide.matches;
  wide.addEventListener('change', (event) => {
    sidebar.open = event.matches;
  });
}

// Press "/" to focus the first visible search input, unless the user is
// already typing in a field.
document.addEventListener('keydown', (event) => {
  if (event.key !== '/' || event.ctrlKey || event.metaKey || event.altKey) {
    return;
  }
  const target = event.target;
  if (
    target instanceof HTMLElement &&
    (target.isContentEditable ||
      ['INPUT', 'TEXTAREA', 'SELECT'].includes(target.tagName))
  ) {
    return;
  }
  const searchInputs = Array.from(document.querySelectorAll('input[type="search"]')).filter(
    (element) => element.offsetParent !== null
  );
  const search =
    searchInputs.find((element) => element.closest('main')) ?? searchInputs[0];
  if (search) {
    event.preventDefault();
    search.focus();
  }
});
